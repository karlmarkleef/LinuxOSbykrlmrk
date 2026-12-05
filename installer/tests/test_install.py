from __future__ import annotations

import io
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch


ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "installer/core"))

from install import (  # noqa: E402
    InstallConfig,
    Installer,
    main as installer_main,
    partition_path,
    render_fstab,
    sgdisk_commands,
    validate_install_config,
)
from partition import FilesystemType, calculate_erase_disk_layout  # noqa: E402


class InstallHelpersTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.temp_root = pathlib.Path(self.temporary.name)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def test_partition_path_handles_common_disk_names(self) -> None:
        self.assertEqual(partition_path("/dev/sda", 1), "/dev/sda1")
        self.assertEqual(partition_path("/dev/vda", 2), "/dev/vda2")
        self.assertEqual(partition_path("/dev/nvme0n1", 3), "/dev/nvme0n1p3")
        self.assertEqual(partition_path("/dev/mmcblk0", 4), "/dev/mmcblk0p4")

    def test_fstab_uses_uuid_entries(self) -> None:
        text = render_fstab("root-id", "esp-id", "ext4", "swap-id")
        self.assertIn("UUID=root-id\t/\text4\tdefaults,noatime", text)
        self.assertIn("UUID=esp-id\t/boot\tvfat", text)
        self.assertIn("UUID=swap-id\tnone\tswap", text)

    def test_sgdisk_plan_contains_bios_boot_and_verification(self) -> None:
        layout = calculate_erase_disk_layout(
            "/dev/vda", 40 * 1024**3, memory_bytes=16 * 1024**3,
            filesystem=FilesystemType.EXT4, include_swap=False,
            include_bios_boot=True,
        )
        commands = sgdisk_commands(layout)
        self.assertEqual(commands[0], ["wipefs", "-a", "/dev/vda"])
        self.assertTrue(any(
            any("MarkLinux-BIOS" in argument for argument in command)
            for command in commands
        ))
        self.assertEqual(commands[-2], ["sgdisk", "-v", "/dev/vda"])

    def test_validation_rejects_bad_installer_values(self) -> None:
        valid = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        with self.assertRaises(ValueError):
            validate_install_config(valid, pathlib.Path("/definitely/missing"))
        self.assertEqual(valid.username, "mark")

    def test_chroot_run_honours_check_keyword(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        runner = Mock()
        runner.run.return_value = subprocess.CompletedProcess(
            ["chroot", "/mnt", "/usr/bin/test"], 1, "", "missing",
        )
        installer = Installer(config, "secret", runner=runner)
        result = installer.chroot_run(["/usr/bin/test", "-s", "/boot/vmlinuz-linux"], check=False)
        self.assertEqual(result.returncode, 1)
        runner.run.assert_called_once_with(
            ["chroot", str(installer.target_root), "/usr/bin/test", "-s", "/boot/vmlinuz-linux"],
            check=False,
            input_text=None,
            capture=False,
        )

    def test_yes_flag_requires_confirmation_token(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        with patch("install.build_config_from_arguments", return_value=config):
            with patch("sys.stdin", io.StringIO("secret\n")):
                with patch("sys.stderr", io.StringIO()):
                    # Non-interactive --yes without a GUI token must refuse.
                    self.assertEqual(
                        installer_main(["--yes", "--password-stdin"]), 1
                    )

    def test_yes_flag_with_valid_token_proceeds(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        token = self.temp_root / "installer.confirm"
        token.write_text("ERASE\n", encoding="utf-8")
        with patch("install.build_config_from_arguments", return_value=config):
            with patch("install.Installer") as mock_installer:
                mock_installer.return_value.run.return_value = None
                with patch("sys.stdin", io.StringIO("secret\n")):
                    with patch("sys.stderr", io.StringIO()):
                        code = installer_main(
                            ["--yes", "--confirm-file", str(token), "--password-stdin"]
                        )
        self.assertEqual(code, 0)
        self.assertFalse(token.exists(), "one-time confirmation token must be consumed")

    def test_yes_flag_rejects_invalid_token(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        token = self.temp_root / "installer.confirm"
        token.write_text("NOT-ERASE\n", encoding="utf-8")
        with patch("install.build_config_from_arguments", return_value=config):
            with patch("sys.stdin", io.StringIO("secret\n")):
                with patch("sys.stderr", io.StringIO()):
                    self.assertEqual(
                        installer_main(["--yes", "--confirm-file", str(token), "--password-stdin"]),
                        1,
                    )
        self.assertTrue(token.exists(), "invalid token must not be consumed")


if __name__ == "__main__":
    unittest.main()
