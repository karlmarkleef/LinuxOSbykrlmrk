from __future__ import annotations

import json
import os
import pathlib
import sys
import tempfile
import unittest
from unittest.mock import patch


ROOT = pathlib.Path(__file__).resolve().parents[2]
PLANNER = (
    ROOT / "os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer"
)
sys.path.insert(0, str(PLANNER))

from plan import build_plan, save_plan  # noqa: E402
import gui  # noqa: E402


class InstallPlanTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.temp_root = pathlib.Path(self.temporary.name)
        self.zoneinfo = self.temp_root / "zoneinfo"
        (self.zoneinfo / "America").mkdir(parents=True)
        (self.zoneinfo / "America/Los_Angeles").write_text("fixture", encoding="utf-8")
        self.payload = {
            "disk_path": "/dev/nvme0n1",
            "disk_size_bytes": 512_110_190_592,
            "disk_model": "Fixture SSD",
            "username": "mark_user",
            "timezone": "America/Los_Angeles",
            "keyboard_layout": "us",
            "performance_profile": "Balanced",
        }

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def test_builds_explicit_plan_only_without_credentials(self) -> None:
        plan = build_plan(self.payload, self.zoneinfo)
        expected_version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
        expected_build = (ROOT / "BUILD_ID").read_text(encoding="utf-8").strip()
        self.assertEqual(plan["mode"], "plan-only")
        self.assertEqual(plan["system"]["name"], "Mark Linux")
        self.assertEqual(plan["system"]["version"], expected_version)
        self.assertEqual(plan["system"]["build"], expected_build)
        self.assertEqual(plan["target"]["planned_action"], "erase-selected-disk-and-install")
        self.assertEqual(plan["target"]["device_path"], "/dev/nvme0n1")
        self.assertEqual(plan["desktop"]["performance_profile"], "Balanced")
        self.assertNotIn("password", plan["account"])
        self.assertIn("does not partition", plan["warnings"][0])

    def test_rejects_partition_paths_and_small_disks(self) -> None:
        for bad_path in ("/dev/sda1", "/dev/mapper/root", "/dev/../sda"):
            with self.subTest(path=bad_path):
                payload = dict(self.payload, disk_path=bad_path)
                with self.assertRaises(ValueError):
                    build_plan(payload, self.zoneinfo)
        payload = dict(self.payload, disk_size_bytes=1)
        with self.assertRaises(ValueError):
            build_plan(payload, self.zoneinfo)

    def test_rejects_invalid_identity_locale_and_unknown_fields(self) -> None:
        invalid_values = (
            ("username", "Root"),
            ("username", "root"),
            ("timezone", "../../etc/passwd"),
            ("timezone", "Pacific/NotAZone"),
            ("keyboard_layout", "../../bin/sh"),
            ("performance_profile", "Erase Disk"),
        )
        for field, value in invalid_values:
            with self.subTest(field=field, value=value):
                payload = dict(self.payload, **{field: value})
                with self.assertRaises(ValueError):
                    build_plan(payload, self.zoneinfo)
        with self.assertRaises(ValueError):
            build_plan(dict(self.payload, password="secret"), self.zoneinfo)

    def test_saves_private_new_file_and_refuses_overwrite(self) -> None:
        plan = build_plan(self.payload, self.zoneinfo)
        destination = self.temp_root / "plan.json"
        save_plan(destination, plan)
        self.assertEqual(json.loads(destination.read_text(encoding="utf-8")), plan)
        if os.name == "posix":
            self.assertEqual(destination.stat().st_mode & 0o777, 0o600)
        with self.assertRaises(FileExistsError):
            save_plan(destination, plan)

    @patch("gui.subprocess.run")
    def test_gui_disk_query_is_read_only_and_filters_partitions(self, run) -> None:
        run.return_value.stdout = json.dumps({
            "blockdevices": [
                {"path": "/dev/sda", "size": 100_000_000_000, "model": "Disk A", "type": "disk", "ro": False},
                {"path": "/dev/sda1", "size": 50_000_000_000, "model": "Disk A", "type": "part", "ro": False},
                {"path": "/dev/sdb", "size": 100_000_000_000, "model": "Read only", "type": "disk", "ro": True},
                {"path": "/dev/sdc", "size": 1_000_000_000, "model": "Small", "type": "disk", "ro": False},
                {"path": "/dev/sr0", "size": 100_000_000_000, "model": "ISO", "type": "rom", "ro": True},
            ]
        })
        disks = gui.eligible_disks()
        self.assertEqual([disk["path"] for disk in disks], ["/dev/sda"])
        arguments = run.call_args.args[0]
        self.assertEqual(arguments[0], "lsblk")
        self.assertIn("--nodeps", arguments)
        self.assertNotIn("--output-all", arguments)
        self.assertIs(run.call_args.kwargs["check"], True)

    def test_gui_requires_explicit_erase_before_disk_writer(self) -> None:
        source = (PLANNER / "gui.py").read_text(encoding="utf-8").casefold()
        self.assertIn("pkexec", source)
        self.assertIn("erase", source)

    def test_gui_drives_real_installer_backend(self) -> None:
        source = (PLANNER / "gui.py").read_text(encoding="utf-8")
        self.assertIn("install_backend.InstallConfig", source)
        self.assertIn('"pkexec"', source)
        self.assertIn('"ERASE"', source)

    @patch("gui.subprocess.run")
    def test_detects_recommended_profile_from_hardware_tool(self, run) -> None:
        run.return_value.returncode = 0
        run.return_value.stdout = "Cinematic\n"
        self.assertEqual(gui.detect_recommended_profile(), "Cinematic")

        run.side_effect = FileNotFoundError
        self.assertEqual(gui.detect_recommended_profile(), "Balanced")

    def test_scenario_06_gui_progress_parser_handles_percent_and_message(self) -> None:
        self.assertEqual(
            gui.parse_progress_line("45% Copying system files..."),
            ["45", "# Copying system files..."],
        )
        self.assertEqual(
            gui.parse_progress_line("100% Installation finished"),
            ["100", "# Installation finished"],
        )
        self.assertEqual(gui.parse_progress_line("0% Starting"), ["0", "# Starting"])
        self.assertEqual(gui.parse_progress_line("150% Clamped"), ["100", "# Clamped"])
        self.assertEqual(gui.parse_progress_line("# Legacy comment"), ["# Legacy comment"])
        self.assertEqual(gui.parse_progress_line("72"), ["72"])
        self.assertEqual(gui.parse_progress_line("   "), [])

    @patch("gui.install_backend.detect_live_medium_disks", return_value=["/dev/sdb", "/dev/sdc"])
    @patch("gui.subprocess.run")
    def test_scenario_06_gui_eligible_disks_filters_live_medium_disks(self, run, _mock_live) -> None:
        run.return_value.stdout = json.dumps({
            "blockdevices": [
                {"path": "/dev/sda", "size": 100_000_000_000, "model": "Target SSD", "type": "disk", "ro": False},
                {"path": "/dev/sdb", "size": 64_000_000_000, "model": "Live USB 1", "type": "disk", "ro": False},
                {"path": "/dev/sdc", "size": 64_000_000_000, "model": "Live USB 2", "type": "disk", "ro": False},
            ]
        })
        disks = gui.eligible_disks()
        self.assertEqual([disk["path"] for disk in disks], ["/dev/sda"])


if __name__ == "__main__":
    unittest.main()
