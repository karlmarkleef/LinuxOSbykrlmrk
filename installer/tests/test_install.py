from __future__ import annotations

import fcntl
import io
import json
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import unittest
from contextlib import nullcontext
from types import SimpleNamespace
from unittest.mock import Mock, patch


ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "installer/core"))

from install import (  # noqa: E402
    CONFIRM_TOKEN_DUALBOOT_CONTENT,
    CONFIRM_TOKEN_PARTITION_INSTALL,
    DEFAULT_ARCH_MIRRORLIST,
    FIRSTBOOT_DROPIN_CONTENT,
    SDDM_STATE_CONF_CONTENT,
    CommandRunner,
    InstallCancelledError,
    InstallConfig,
    InstallError,
    Installer,
    alongside_sgdisk_commands,
    build_config_from_arguments,
    grub_dualboot_efi_commands,
    grub_partition_efi_commands,
    main as installer_main,
    mkfs_root_command,
    partition_path,
    patch_hyprland_keyboard_config,
    probe_esp_for_windows_boot_manager,
    render_fstab,
    render_grub_default,
    render_locale_conf,
    render_locale_gen,
    render_regional_metadata_json,
    render_vconsole_conf,
    render_windows_grub_custom,
    render_xorg_keyboard_conf,
    resolve_console_keymap,
    sgdisk_commands,
    unallocated_sgdisk_commands,
    validate_install_config,
    validate_pacman_conf_siglevel,
)
from partition import (  # noqa: E402
    DiskInfo,
    FilesystemType,
    FreeSpaceRegion,
    GPT_TYPE_ESP,
    GPT_TYPE_LINUX_FS,
    GPT_TYPE_LINUX_ROOT_X86_64,
    GPT_TYPE_MS_BASIC_DATA,
    GPT_TYPE_MSR,
    InstallMode,
    PartitionInfo,
    PartitionInstallPlan,
    StorageTopology,
    WindowsBootInfo,
    calculate_erase_disk_layout,
)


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

    def test_mkinitcpio_preset_generation_supports_linux_zen(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="mark", full_name="Mark User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        installer = Installer(config, "secret")
        installer.target_root = self.temp_root
        (self.temp_root / "boot").mkdir(parents=True, exist_ok=True)
        (self.temp_root / "boot" / "vmlinuz-linux-zen").write_bytes(b"zen-kernel")
        (self.temp_root / "usr" / "lib" / "modules" / "7.3.8-zen1-1-zen").mkdir(
            parents=True, exist_ok=True
        )
        installer._ensure_mkinitcpio_presets()
        preset = self.temp_root / "etc" / "mkinitcpio.d" / "linux-zen.preset"
        self.assertTrue(preset.is_file())
        content = preset.read_text(encoding="utf-8")
        self.assertIn('ALL_kver="/boot/vmlinuz-linux-zen"', content)
        self.assertIn('default_image="/boot/initramfs-linux-zen.img"', content)
        self.assertIn('fallback_image="/boot/initramfs-linux-zen-fallback.img"', content)

    def _kernel_config(self) -> InstallConfig:
        return InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="alice", full_name="Alice User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )

    @staticmethod
    def _fake_bzimage(path: pathlib.Path, size: int = 2 * 1024 * 1024) -> None:
        data = bytearray(size)
        data[0x202:0x206] = b"HdrS"
        path.write_bytes(bytes(data))

    def _make_target_kernel(self, target: pathlib.Path, kver: str, pkgbase: str | None) -> pathlib.Path:
        moddir = target / "usr/lib/modules" / kver
        moddir.mkdir(parents=True)
        self._fake_bzimage(moddir / "vmlinuz")
        if pkgbase is not None:
            (moddir / "pkgbase").write_text(pkgbase + "\n", encoding="utf-8")
        return moddir / "vmlinuz"

    def _kernel_installer(self, target: pathlib.Path, running: str):
        runner = Mock()
        installer = Installer(self._kernel_config(), "secret", runner=runner)
        installer.target_root = target
        installer._running_kernel_release = lambda: running  # type: ignore[method-assign]
        return installer

    def test_copy_boot_artifacts_installs_target_kernel_without_live_medium(self) -> None:
        """Regression: Ventoy/copytoram leaves no /run/archiso/bootmnt and airootfs has no /boot."""
        target = self.temp_root / "target_nolive"
        (target / "boot").mkdir(parents=True)
        src = self._make_target_kernel(target, "7.3.9-zen1-1-zen", "linux-zen")
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        with patch.object(Installer, "_iso_microcode_dirs", return_value=[self.temp_root / "absent"]):
            installer._copy_boot_artifacts()
        dest = target / "boot" / "vmlinuz-linux-zen"
        self.assertTrue(dest.is_file())
        self.assertEqual(dest.read_bytes(), src.read_bytes())
        self.assertFalse((target / "boot" / "initramfs-linux-zen.img").exists())
        self.assertFalse((target / "boot" / ".vmlinuz-linux-zen.installing").exists())

    def test_copy_boot_artifacts_copies_microcode_from_discovered_medium(self) -> None:
        target = self.temp_root / "target_ucode"
        (target / "boot").mkdir(parents=True)
        self._make_target_kernel(target, "7.3.9-zen1-1-zen", "linux-zen")
        medium = self.temp_root / "ventoy_iso_mount/marklinux/boot"
        medium.mkdir(parents=True)
        (medium / "intel-ucode.img").write_bytes(b"intel")
        (medium / "amd-ucode.img").write_bytes(b"amd")
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        with patch.object(Installer, "_iso_microcode_dirs", return_value=[medium]):
            installer._copy_boot_artifacts()
        self.assertEqual((target / "boot" / "intel-ucode.img").read_bytes(), b"intel")
        self.assertEqual((target / "boot" / "amd-ucode.img").read_bytes(), b"amd")

    def test_iso_microcode_dirs_discovers_arbitrary_iso_mountpoint(self) -> None:
        mountinfo = (
            "36 25 11:0 / /mnt/ventoy-weird rw,relatime shared:1 - iso9660 /dev/mapper/ventoy ro\n"
            "37 25 0:5 / /run/archiso/airootfs ro - squashfs /dev/loop0 ro\n"
        )
        installer = self._kernel_installer(self.temp_root / "t", "x")
        real_read_text = pathlib.Path.read_text

        def fake_read_text(self_path, *a, **k):
            if str(self_path) == "/proc/self/mountinfo":
                return mountinfo
            return real_read_text(self_path, *a, **k)

        with patch.object(pathlib.Path, "read_text", fake_read_text):
            dirs = [str(d) for d in installer._iso_microcode_dirs()]
        self.assertIn("/mnt/ventoy-weird/marklinux/boot", dirs)
        self.assertIn("/run/archiso/airootfs/boot", dirs)

    def test_copy_boot_artifacts_prefers_running_kernel_and_uses_pkgbase(self) -> None:
        target = self.temp_root / "target_multi"
        (target / "boot").mkdir(parents=True)
        self._make_target_kernel(target, "6.9.1-arch1-1", "linux")
        self._make_target_kernel(target, "7.3.9-zen1-1-zen", "linux-zen")
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        with patch.object(Installer, "_iso_microcode_dirs", return_value=[]):
            installer._copy_boot_artifacts()
        self.assertTrue((target / "boot" / "vmlinuz-linux-zen").is_file())
        self.assertFalse((target / "boot" / "vmlinuz-linux").exists())

    def test_copy_boot_artifacts_rejects_ambiguous_kernel_selection(self) -> None:
        target = self.temp_root / "target_ambig"
        (target / "boot").mkdir(parents=True)
        self._make_target_kernel(target, "6.9.1-arch1-1", "linux")
        self._make_target_kernel(target, "7.3.9-zen1-1-zen", "linux-zen")
        installer = self._kernel_installer(target, "9.9.9-unrelated")
        with self.assertRaisesRegex(InstallError, "Ambiguous kernel selection"):
            installer._copy_boot_artifacts()

    def test_copy_boot_artifacts_fails_closed_with_diagnostics_when_no_kernel(self) -> None:
        target = self.temp_root / "target_nokernel"
        (target / "boot").mkdir(parents=True)
        (target / "usr/lib/modules/7.3.9-zen1-1-zen").mkdir(parents=True)
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        with self.assertRaises(InstallError) as ctx:
            installer._copy_boot_artifacts()
        message = str(ctx.exception)
        self.assertIn("No installable kernel", message)
        self.assertIn("7.3.9-zen1-1-zen (no vmlinuz)", message)
        self.assertNotIn("Could not find the live kernel", message)
        self.assertFalse(list((target / "boot").glob("vmlinuz*")))

    def test_copy_boot_artifacts_rejects_corrupt_kernel_image(self) -> None:
        target = self.temp_root / "target_corrupt"
        (target / "boot").mkdir(parents=True)
        moddir = target / "usr/lib/modules/7.3.9-zen1-1-zen"
        moddir.mkdir(parents=True)
        (moddir / "vmlinuz").write_bytes(b"truncated")
        (moddir / "pkgbase").write_text("linux-zen\n", encoding="utf-8")
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        with self.assertRaisesRegex(InstallError, "not a valid x86 bzImage"):
            installer._copy_boot_artifacts()
        self.assertFalse((target / "boot" / "vmlinuz-linux-zen").exists())

    def test_copy_boot_artifacts_never_writes_into_live_root(self) -> None:
        installer = self._kernel_installer(pathlib.Path("/"), "x")
        with self.assertRaisesRegex(InstallError, "live root filesystem"):
            installer._copy_boot_artifacts()

    def test_mkinitcpio_failure_is_reported_as_install_error_with_context(self) -> None:
        source = (pathlib.Path(__file__).resolve().parents[1] / "core" / "install.py").read_text(encoding="utf-8")
        self.assertIn("Target initramfs generation failed (mkinitcpio -P in the target chroot)", source)
        self.assertNotIn("Could not find the live kernel and initramfs", source)

    def test_chroot_mounts_binds_efivars_when_present(self) -> None:
        target = self.temp_root / "target_efivars"
        target.mkdir(parents=True)
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(argv, 0, "", ""))[1]
        installer = self._kernel_installer(target, "7.3.9-zen1-1-zen")
        installer._runner = runner

        real_is_dir = pathlib.Path.is_dir
        with patch.object(
            pathlib.Path,
            "is_dir",
            lambda p: True if str(p) == "/sys/firmware/efi/efivars" else real_is_dir(p),
        ):
            with installer.chroot_mounts():
                pass

        self.assertIn(
            ["mount", "--bind", "/sys/firmware/efi/efivars", str(target / "sys/firmware/efi/efivars")],
            calls,
        )
        self.assertIn(
            ["umount", str(target / "sys/firmware/efi/efivars")],
            calls,
        )

    def test_configure_installed_system_removes_live_autologin_and_enables_sddm_and_binderfs(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="alice", full_name="Alice User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=False, hostname="marklinux",
        )
        layout = calculate_erase_disk_layout(
            "/dev/vda", 40 * 1024**3, memory_bytes=16 * 1024**3,
            filesystem=FilesystemType.EXT4, include_swap=False,
            include_bios_boot=True,
        )
        target = self.temp_root / "installed"
        (target / "usr/lib/systemd/system").mkdir(parents=True)
        (target / "usr/lib/systemd/system/sddm.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/systemd/system").mkdir(parents=True)
        (target / "etc/systemd/system/mark-binderfs.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/sddm.conf.d").mkdir(parents=True)
        (target / "etc/sddm.conf.d/autologin.conf").write_text("[Autologin]\nUser=mark\n", encoding="utf-8")
        (target / "etc/mkinitcpio.conf.d").mkdir(parents=True)
        (target / "etc/mkinitcpio.conf.d/archiso.conf").write_text("HOOKS=(archiso)\n", encoding="utf-8")
        (target / "boot").mkdir(parents=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        (target / "usr/lib/modules/7.3.8-zen1-1-zen").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings/archlinux.gpg").write_bytes(b"pubring-data")
        (target / "usr/share/pacman/keyrings/archlinux-trusted").write_text(
            "2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E:4:\n", encoding="utf-8"
        )

        calls: list[list[str]] = []
        runner = Mock()
        def fake_run(argv, **kw):
            calls.append(list(argv))
            if argv[0] == "/usr/bin/blkid":
                return subprocess.CompletedProcess(argv, 0, "1111-2222\n", "")
            return subprocess.CompletedProcess(argv, 0, "", "")
        runner.run.side_effect = fake_run

        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        from contextlib import nullcontext
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._configure_installed_system(layout)

        # Must remove live-only autologin, archiso mkinitcpio hook, and live-user unit.
        removed_paths = [cmd[-1] for cmd in calls if cmd[0] == "/usr/bin/rm"]
        self.assertIn(str(target / "etc/sddm.conf.d/autologin.conf"), removed_paths)
        self.assertIn(str(target / "etc/mkinitcpio.conf.d/archiso.conf"), removed_paths)
        self.assertIn(str(target / "etc/systemd/system/marklinux-live-user.service"), removed_paths)
        # Must NOT create passwordless getty@tty1 autologin override.
        self.assertFalse((target / "etc/systemd/system/getty@tty1.service.d/autologin.conf").exists())
        # Must enable SDDM, graphical.target, and mark-binderfs.service.
        self.assertTrue(any("sddm.service" in cmd and "enable" in cmd for cmd in calls))
        self.assertTrue(any("mark-binderfs.service" in cmd and "enable" in cmd for cmd in calls))
        self.assertTrue(any("graphical.target" in cmd and "set-default" in cmd for cmd in calls))

    def test_mkfs_root_command_uses_filesystem_specific_force_flags(self) -> None:
        self.assertEqual(
            mkfs_root_command("btrfs", "/dev/vda3"),
            ["/usr/sbin/mkfs.btrfs", "-f", "-L", "MarkLinux-Root", "/dev/vda3"],
        )
        self.assertEqual(
            mkfs_root_command("ext4", "/dev/vda3"),
            ["/usr/sbin/mkfs.ext4", "-F", "-L", "MarkLinux-Root", "/dev/vda3"],
        )
        with self.assertRaises(ValueError):
            mkfs_root_command("xfs", "/dev/vda3")

    def test_validate_target_blocks_whole_disk_when_live_medium_is_a_partition(self) -> None:
        for disk_path, live_part in (("/dev/sda", "/dev/sda1"), ("/dev/nvme0n1", "/dev/nvme0n1p1")):
            config = InstallConfig(
                disk_path=disk_path, disk_size_bytes=40 * 1024**3,
                username="alice", full_name="Alice User", timezone="UTC",
                keyboard_layout="us", performance_profile="Balanced",
                filesystem="ext4", include_swap=True, hostname="marklinux",
            )
            installer = Installer(config, "secret")
            with patch("install.shutil.which", return_value="/usr/bin/fake"), \
                 patch.object(installer, "mounted_devices", return_value=set()), \
                 patch.object(installer, "_live_medium_source", return_value=live_part):
                with self.assertRaisesRegex(RuntimeError, "live installation medium"):
                    installer._validate_target()

        # Non-matching disk (including prefix-like /dev/sda vs /dev/sdaa1) must NOT falsely trigger.
        safe_config = InstallConfig(
            disk_path="/dev/sda", disk_size_bytes=40 * 1024**3,
            username="alice", full_name="Alice User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=True, hostname="marklinux",
        )
        safe_installer = Installer(safe_config, "secret")
        with patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(safe_installer, "mounted_devices", return_value=set()), \
             patch.object(safe_installer, "_live_medium_source", return_value="/dev/sdaa1"):
            safe_installer._validate_target()

    def test_desktop_gui_collect_settings_accepts_disk_without_name_error(self) -> None:
        gui_dir = ROOT / "os/arch-base/profiles/desktop/airootfs/usr/share/marklinux/installer"
        import importlib.util
        sys.path.insert(0, str(gui_dir))
        try:
            spec = importlib.util.spec_from_file_location("marklinux_gui_under_test", gui_dir / "gui.py")
            assert spec is not None and spec.loader is not None
            gui_mod = importlib.util.module_from_spec(spec)
            sys.modules["marklinux_gui_under_test"] = gui_mod
            spec.loader.exec_module(gui_mod)
            disk = {"path": "/dev/vda", "size": 40 * 1024**3, "model": "VirtIO"}
            with patch.object(
                gui_mod,
                "zenity",
                side_effect=["Alice User", "alice", "UTC", "us", "Balanced"],
            ):
                result = gui_mod.collect_settings(disk, "Balanced")
            self.assertEqual(result, ("alice", "Alice User", "UTC", "us", "Balanced"))
        finally:
            sys.modules.pop("marklinux_gui_under_test", None)
            if str(gui_dir) in sys.path:
                sys.path.remove(str(gui_dir))

    def _make_config(self, **overrides) -> InstallConfig:
        defaults = {
            "disk_path": "/dev/vda",
            "disk_size_bytes": 40 * 1024**3,
            "username": "alice",
            "full_name": "Alice User",
            "timezone": "Asia/Ho_Chi_Minh",
            "keyboard_layout": "vn",
            "performance_profile": "Balanced",
            "filesystem": "ext4",
            "include_swap": False,
            "hostname": "marklinux",
            "locale": "vi_VN.UTF-8",
            "region": "",
            "date_format": "24h-dmy",
            "keyboard_variant": "",
        }
        defaults.update(overrides)
        return InstallConfig(**defaults)

    def _make_zoneinfo_and_locales(self) -> tuple[pathlib.Path, pathlib.Path]:
        zoneinfo = self.temp_root / "zoneinfo"
        (zoneinfo / "Asia").mkdir(parents=True, exist_ok=True)
        (zoneinfo / "Asia" / "Ho_Chi_Minh").write_bytes(b"TZif2")
        (zoneinfo / "UTC").write_bytes(b"TZif2")
        supported = self.temp_root / "SUPPORTED"
        supported.write_text(
            "# Supported locales\n"
            "C.UTF-8 UTF-8\n"
            "en_US.UTF-8 UTF-8\n"
            "en_US ISO-8859-1\n"
            "vi_VN UTF-8\n"
            "de_DE.UTF-8 UTF-8\n"
            "ja_JP.UTF-8 UTF-8\n",
            encoding="utf-8",
        )
        return zoneinfo, supported

    def test_timezone_validation_accepts_ho_chi_minh_and_rejects_invalid(self) -> None:
        zoneinfo, supported = self._make_zoneinfo_and_locales()
        valid = self._make_config(timezone="Asia/Ho_Chi_Minh")
        validate_install_config(valid, zoneinfo_root=zoneinfo, supported_locales_path=supported)

        for bad_tz in ("Invalid/Zone", "../etc/passwd", "Asia/../UTC", "", "/UTC"):
            with self.subTest(timezone=bad_tz):
                bad = self._make_config(timezone=bad_tz)
                with self.assertRaises(ValueError):
                    validate_install_config(bad, zoneinfo_root=zoneinfo, supported_locales_path=supported)

    def test_locale_region_and_date_format_validation_and_rendering(self) -> None:
        zoneinfo, supported = self._make_zoneinfo_and_locales()

        for loc in ("vi_VN.UTF-8", "en_US.UTF-8", "C.UTF-8"):
            with self.subTest(locale=loc):
                cfg = self._make_config(locale=loc, region="vi_VN.UTF-8", date_format="24h-iso")
                validate_install_config(cfg, zoneinfo_root=zoneinfo, supported_locales_path=supported)

        # Explicitly listed `vi_VN.UTF-8 UTF-8` form in SUPPORTED must also validate.
        supported_alt = self.temp_root / "SUPPORTED_ALT"
        supported_alt.write_text("en_US.UTF-8 UTF-8\nvi_VN.UTF-8 UTF-8\n", encoding="utf-8")
        validate_install_config(
            self._make_config(locale="vi_VN.UTF-8"),
            zoneinfo_root=zoneinfo,
            supported_locales_path=supported_alt,
        )

        # Render locale.gen (always starts with en_US.UTF-8, deduplicated, skips C.UTF-8)
        self.assertEqual(render_locale_gen("en_US.UTF-8"), "en_US.UTF-8 UTF-8\n")
        self.assertEqual(render_locale_gen("C.UTF-8"), "en_US.UTF-8 UTF-8\n")
        self.assertEqual(
            render_locale_gen("vi_VN.UTF-8"),
            "en_US.UTF-8 UTF-8\nvi_VN.UTF-8 UTF-8\n",
        )
        self.assertEqual(
            render_locale_gen("vi_VN.UTF-8", "vi_VN.UTF-8"),
            "en_US.UTF-8 UTF-8\nvi_VN.UTF-8 UTF-8\n",
        )
        self.assertEqual(
            render_locale_gen("en_US.UTF-8", "vi_VN.UTF-8"),
            "en_US.UTF-8 UTF-8\nvi_VN.UTF-8 UTF-8\n",
        )
        self.assertEqual(
            render_locale_gen("de_DE.UTF-8", "ja_JP.UTF-8"),
            "en_US.UTF-8 UTF-8\nde_DE.UTF-8 UTF-8\nja_JP.UTF-8 UTF-8\n",
        )

        # Render locale.conf (LANG only when region empty or equal; LC_* overrides when distinct)
        self.assertEqual(render_locale_conf("vi_VN.UTF-8"), "LANG=vi_VN.UTF-8\n")
        self.assertEqual(render_locale_conf("vi_VN.UTF-8", "vi_VN.UTF-8"), "LANG=vi_VN.UTF-8\n")
        conf_split = render_locale_conf("en_US.UTF-8", "vi_VN.UTF-8")
        self.assertIn("LANG=en_US.UTF-8\n", conf_split)
        for category in (
            "LC_TIME", "LC_NUMERIC", "LC_MONETARY", "LC_MEASUREMENT",
            "LC_PAPER", "LC_ADDRESS", "LC_TELEPHONE",
        ):
            self.assertIn(f"{category}=vi_VN.UTF-8\n", conf_split)

        # Render regional.json metadata
        cfg_default_region = self._make_config(
            locale="vi_VN.UTF-8", region="", date_format="24h-dmy",
            timezone="Asia/Ho_Chi_Minh", keyboard_layout="vn", keyboard_variant="",
        )
        metadata = json.loads(render_regional_metadata_json(cfg_default_region))
        self.assertEqual(
            metadata,
            {
                "locale": "vi_VN.UTF-8",
                "region": "vi_VN.UTF-8",
                "date_format": "24h-dmy",
                "timezone": "Asia/Ho_Chi_Minh",
                "keyboard_layout": "vn",
                "keyboard_variant": "",
            },
        )
        cfg_custom_region = self._make_config(
            locale="en_US.UTF-8", region="vi_VN.UTF-8", date_format="12h-mdy",
            keyboard_layout="us", keyboard_variant="dvorak",
        )
        metadata_custom = json.loads(render_regional_metadata_json(cfg_custom_region))
        self.assertEqual(metadata_custom["locale"], "en_US.UTF-8")
        self.assertEqual(metadata_custom["region"], "vi_VN.UTF-8")
        self.assertEqual(metadata_custom["date_format"], "12h-mdy")
        self.assertEqual(metadata_custom["keyboard_variant"], "dvorak")

        # Invalid locale, region, and date format rejections
        for bad_locale in ("", "vi_VN", "en_US.ISO-8859-1", "xx_XX.UTF-8", "en_US.UTF-8;rm -rf /"):
            with self.subTest(bad_locale=bad_locale):
                with self.assertRaises(ValueError):
                    validate_install_config(
                        self._make_config(locale=bad_locale),
                        zoneinfo_root=zoneinfo,
                        supported_locales_path=supported,
                    )
        for bad_region in ("bad_REGION", "zz_ZZ.UTF-8", "en_US.ISO-8859-1"):
            with self.subTest(bad_region=bad_region):
                with self.assertRaises(ValueError):
                    validate_install_config(
                        self._make_config(region=bad_region),
                        zoneinfo_root=zoneinfo,
                        supported_locales_path=supported,
                    )
        for bad_date in ("", "dd/mm/yyyy", "24h", "iso"):
            with self.subTest(bad_date=bad_date):
                with self.assertRaises(ValueError):
                    validate_install_config(
                        self._make_config(date_format=bad_date),
                        zoneinfo_root=zoneinfo,
                        supported_locales_path=supported,
                    )

    def test_keyboard_layouts_variants_xorg_vconsole_and_hyprland_patching(self) -> None:
        zoneinfo, supported = self._make_zoneinfo_and_locales()

        expected_keymaps = [
            ("vn", "", "us"),
            ("us", "", "us"),
            ("de", "", "de-latin1"),
            ("gb", "", "uk"),
            ("jp", "", "jp106"),
            ("us", "dvorak", "dvorak"),
            ("us", "colemak", "colemak"),
            ("us", "intl", "us"),
        ]
        for layout, variant, console_keymap in expected_keymaps:
            with self.subTest(layout=layout, variant=variant):
                cfg = self._make_config(keyboard_layout=layout, keyboard_variant=variant)
                validate_install_config(cfg, zoneinfo_root=zoneinfo, supported_locales_path=supported)
                self.assertEqual(resolve_console_keymap(layout, variant), console_keymap)
                self.assertEqual(
                    render_vconsole_conf(layout, variant),
                    f"KEYMAP={console_keymap}\nFONT=lat9w-16\n",
                )
                xorg = render_xorg_keyboard_conf(layout, variant)
                self.assertIn('Section "InputClass"', xorg)
                self.assertIn(f'Option "XkbLayout" "{layout}"', xorg)
                if variant:
                    self.assertIn(f'Option "XkbVariant" "{variant}"', xorg)
                else:
                    self.assertNotIn("XkbVariant", xorg)

        # Invalid layout and variant rejections
        for bad_layout in ("xx", "us;reboot", ""):
            with self.subTest(bad_layout=bad_layout):
                with self.assertRaises(ValueError):
                    validate_install_config(
                        self._make_config(keyboard_layout=bad_layout),
                        zoneinfo_root=zoneinfo,
                        supported_locales_path=supported,
                    )
        for bad_variant in ("Dvorak", "../bad", "a b", "bad\"quote", "-dash"):
            with self.subTest(bad_variant=bad_variant):
                with self.assertRaises(ValueError):
                    validate_install_config(
                        self._make_config(keyboard_layout="us", keyboard_variant=bad_variant),
                        zoneinfo_root=zoneinfo,
                        supported_locales_path=supported,
                    )

        # Patch real hyprland.lua without corrupting any other line
        real_hypr = (
            ROOT / "os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua"
        ).read_text(encoding="utf-8")
        patched_vn = patch_hyprland_keyboard_config(real_hypr, "vn", "")
        self.assertIn(
            '  input = { kb_layout = "vn", follow_mouse = 1, sensitivity = 0, touchpad = { natural_scroll = false } },',
            patched_vn,
        )
        self.assertEqual(len(real_hypr.splitlines()), len(patched_vn.splitlines()))
        diff_lines = [
            (orig, new)
            for orig, new in zip(real_hypr.splitlines(), patched_vn.splitlines())
            if orig != new
        ]
        self.assertEqual(len(diff_lines), 1)

        # Add variant, update variant, and remove stale variant cleanly
        patched_dvorak = patch_hyprland_keyboard_config(real_hypr, "us", "dvorak")
        self.assertIn(
            '  input = { kb_layout = "us", kb_variant = "dvorak", follow_mouse = 1, sensitivity = 0, touchpad = { natural_scroll = false } },',
            patched_dvorak,
        )
        patched_colemak = patch_hyprland_keyboard_config(patched_dvorak, "us", "colemak")
        self.assertIn(
            '  input = { kb_layout = "us", kb_variant = "colemak", follow_mouse = 1, sensitivity = 0, touchpad = { natural_scroll = false } },',
            patched_colemak,
        )
        self.assertNotIn("dvorak", patched_colemak)
        patched_cleared = patch_hyprland_keyboard_config(patched_colemak, "de", "")
        self.assertIn(
            '  input = { kb_layout = "de", follow_mouse = 1, sensitivity = 0, touchpad = { natural_scroll = false } },',
            patched_cleared,
        )
        self.assertNotIn("kb_variant", patched_cleared)

    def test_configure_installed_system_writes_regional_keyboard_firstboot_and_patches_hyprland(self) -> None:
        config = self._make_config(
            timezone="Asia/Ho_Chi_Minh",
            locale="vi_VN.UTF-8",
            region="vi_VN.UTF-8",
            date_format="24h-dmy",
            keyboard_layout="vn",
            keyboard_variant="",
        )
        layout = calculate_erase_disk_layout(
            "/dev/vda", 40 * 1024**3, memory_bytes=16 * 1024**3,
            filesystem=FilesystemType.EXT4, include_swap=False,
            include_bios_boot=True,
        )
        target = self.temp_root / "installed_vn"
        (target / "usr/lib/systemd/system").mkdir(parents=True)
        (target / "usr/lib/systemd/system/sddm.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/systemd/system").mkdir(parents=True)
        (target / "etc/systemd/system/mark-binderfs.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/skel/.config/hypr").mkdir(parents=True)
        (target / "etc/skel/.config/hypr/hyprland.lua").write_text(
            'hl.config({\n'
            '  input = { kb_layout = "us", follow_mouse = 1, sensitivity = 0, touchpad = { natural_scroll = false } },\n'
            '})\n',
            encoding="utf-8",
        )
        (target / "boot").mkdir(parents=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        (target / "usr/lib/modules/7.3.8-zen1-1-zen").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings/archlinux.gpg").write_bytes(b"pubring-data")
        (target / "usr/share/pacman/keyrings/archlinux-trusted").write_text(
            "2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E:4:\n", encoding="utf-8"
        )

        calls: list[tuple[list[str], dict[str, object]]] = []
        hypr_patched_before_useradd: list[bool] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append((cmd, dict(kw)))
            if "/usr/bin/useradd" in cmd:
                hypr_now = (target / "etc/skel/.config/hypr/hyprland.lua").read_text(encoding="utf-8")
                hypr_patched_before_useradd.append('kb_layout = "vn"' in hypr_now)
            if cmd[0] == "/usr/bin/blkid":
                return subprocess.CompletedProcess(cmd, 0, "abcd-1234\n", "")
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run

        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._configure_installed_system(layout)

        # Timezone symlink and /etc/timezone
        localtime = target / "etc/localtime"
        self.assertTrue(localtime.is_symlink())
        self.assertEqual(os.readlink(localtime), "/usr/share/zoneinfo/Asia/Ho_Chi_Minh")
        self.assertEqual((target / "etc/timezone").read_text(encoding="utf-8"), "Asia/Ho_Chi_Minh\n")

        # Locale, vconsole, Xorg keyboard, first-boot drop-in, regional metadata, hyprland.lua
        self.assertEqual((target / "etc/locale.conf").read_text(encoding="utf-8"), "LANG=vi_VN.UTF-8\n")
        self.assertEqual(
            (target / "etc/locale.gen").read_text(encoding="utf-8"),
            "en_US.UTF-8 UTF-8\nvi_VN.UTF-8 UTF-8\n",
        )
        self.assertEqual(
            (target / "etc/vconsole.conf").read_text(encoding="utf-8"),
            "KEYMAP=us\nFONT=lat9w-16\n",
        )
        xorg_conf = (target / "etc/X11/xorg.conf.d/00-keyboard.conf").read_text(encoding="utf-8")
        self.assertIn('Option "XkbLayout" "vn"', xorg_conf)
        self.assertEqual(
            (target / "etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf").read_text(
                encoding="utf-8"
            ),
            FIRSTBOOT_DROPIN_CONTENT,
        )
        self.assertEqual(hypr_patched_before_useradd, [True])
        regional = json.loads((target / "etc/skel/.config/marklinux/regional.json").read_text(encoding="utf-8"))
        self.assertEqual(regional["timezone"], "Asia/Ho_Chi_Minh")
        self.assertEqual(regional["locale"], "vi_VN.UTF-8")
        self.assertEqual(regional["region"], "vi_VN.UTF-8")
        self.assertEqual(regional["date_format"], "24h-dmy")
        self.assertEqual(regional["keyboard_layout"], "vn")
        self.assertEqual(regional["keyboard_variant"], "")

        # Chroot commands: machine-id, locale-gen, hwclock (check=False), SDDM, binderfs, graphical.target
        cmd_lists = [cmd for cmd, _kw in calls]
        self.assertTrue(any("/usr/bin/systemd-machine-id-setup" in cmd for cmd in cmd_lists))
        self.assertTrue(any("/usr/bin/locale-gen" in cmd for cmd in cmd_lists))
        self.assertTrue(
            any("/usr/bin/hwclock" in cmd and "--systohc" in cmd and kw.get("check") is False for cmd, kw in calls)
        )
        self.assertTrue(any("sddm.service" in cmd and "enable" in cmd for cmd in cmd_lists))
        self.assertTrue(any("mark-binderfs.service" in cmd and "enable" in cmd for cmd in cmd_lists))
        self.assertTrue(any("graphical.target" in cmd and "set-default" in cmd for cmd in cmd_lists))

    def test_preflight_preserves_extended_regional_and_keyboard_fields(self) -> None:
        config = self._make_config(
            timezone="UTC",
            locale="vi_VN.UTF-8",
            region="de_DE.UTF-8",
            date_format="24h-dmy",
            keyboard_layout="us",
            keyboard_variant="dvorak",
        )
        runner = Mock()
        def fake_run(argv, **kw):
            if "--getsize64" in argv:
                return subprocess.CompletedProcess(argv, 0, str(50 * 1024**3) + "\n", "")
            if "--getro" in argv:
                return subprocess.CompletedProcess(argv, 0, "0\n", "")
            return subprocess.CompletedProcess(argv, 0, "", "")
        runner.run.side_effect = fake_run

        installer = Installer(config, "secret", runner=runner)
        with patch.object(installer, "_validate_target"):
            installer.preflight()

        self.assertEqual(installer.config.disk_size_bytes, 50 * 1024**3)
        self.assertEqual(installer.config.locale, "vi_VN.UTF-8")
        self.assertEqual(installer.config.region, "de_DE.UTF-8")
        self.assertEqual(installer.config.date_format, "24h-dmy")
        self.assertEqual(installer.config.keyboard_variant, "dvorak")

    def test_verify_checks_essential_etc_files(self) -> None:
        config = self._make_config()
        target = self.temp_root / "verify_target"
        (target / "boot" / "grub").mkdir(parents=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        (target / "boot/grub/grub.cfg").write_text(
            "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=root-1\n  initrd /boot/initramfs-linux-zen.img\n}\n",
            encoding="utf-8",
        )
        (target / "etc").mkdir(parents=True, exist_ok=True)
        (target / "etc/fstab").write_text("UUID=root-1\t/\text4\tdefaults\t0\t1\n", encoding="utf-8")

        seen: list[list[str]] = []
        runner = Mock()
        def fake_run(argv, **kw):
            cmd = list(argv)
            seen.append(cmd)
            return subprocess.CompletedProcess(cmd, 0, "", "")
        runner.run.side_effect = fake_run

        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._verify()

        checked_paths = [cmd[-1] for cmd in seen if "/usr/bin/test" in cmd]
        for expected in (
            "/etc/localtime",
            "/etc/locale.conf",
            "/etc/vconsole.conf",
            "/etc/hostname",
            "/etc/machine-id",
        ):
            self.assertIn(expected, checked_paths)

    def test_validate_only_cli_succeeds_and_rejects_invalid_without_password_or_confirmation(self) -> None:
        stdout = io.StringIO()
        stderr = io.StringIO()
        with patch("sys.stdout", stdout), patch("sys.stderr", stderr):
            code = installer_main([
                "--validate-only",
                "--disk", "/dev/vda",
                "--disk-size-bytes", str(40 * 1024**3),
                "--user", "alice",
                "--full-name", "Alice",
                "--timezone", "Asia/Ho_Chi_Minh",
                "--locale", "vi_VN.UTF-8",
                "--region", "vi_VN.UTF-8",
                "--date-format", "24h-dmy",
                "--keyboard-layout", "vn",
            ])
        self.assertEqual(code, 0, stderr.getvalue())
        self.assertEqual(stdout.getvalue().strip(), "VALID")

        invalid_cases = [
            ["--timezone", "Invalid/Zone"],
            ["--timezone", "../etc/passwd"],
            ["--locale", "xx_XX.UTF-8"],
            ["--locale", "not-a-locale"],
            ["--keyboard-variant", "Bad Variant!"],
            ["--keyboard-layout", "invalid"],
            ["--date-format", "unsupported"],
        ]
        for extra_args in invalid_cases:
            with self.subTest(extra_args=extra_args):
                err = io.StringIO()
                out = io.StringIO()
                with patch("sys.stdout", out), patch("sys.stderr", err):
                    rc = installer_main([
                        "--validate-only",
                        "--disk", "/dev/vda",
                        "--disk-size-bytes", str(40 * 1024**3),
                        "--user", "alice",
                        "--full-name", "Alice",
                        *extra_args,
                    ])
                self.assertEqual(rc, 1)
                self.assertEqual(out.getvalue().strip(), "")
                self.assertIn("validation failed", err.getvalue().lower())

    def test_build_config_from_arguments_remains_backward_compatible(self) -> None:
        cfg = build_config_from_arguments(
            disk="/dev/vda",
            disk_size_bytes=40 * 1024**3,
            user="alice",
            full_name="Alice",
            timezone="UTC",
            keyboard_layout="us",
            performance_profile="Balanced",
            filesystem="ext4",
            no_swap=False,
            hostname="marklinux",
        )
        self.assertEqual(cfg.locale, "en_US.UTF-8")
        self.assertEqual(cfg.region, "")
        self.assertEqual(cfg.date_format, "24h-iso")
        self.assertEqual(cfg.keyboard_variant, "")

    def test_airootfs_firstboot_defaults_match_installer_dropin(self) -> None:
        airootfs_etc = ROOT / "os/arch-base/profiles/desktop/airootfs/etc"
        localtime = airootfs_etc / "localtime"
        self.assertTrue(localtime.is_symlink())
        self.assertEqual(os.readlink(localtime), "/usr/share/zoneinfo/UTC")
        self.assertEqual(
            (airootfs_etc / "vconsole.conf").read_text(encoding="utf-8"),
            "KEYMAP=us\nFONT=lat9w-16\n",
        )
        dropin = (
            airootfs_etc
            / "systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf"
        )
        self.assertEqual(dropin.read_text(encoding="utf-8"), FIRSTBOOT_DROPIN_CONTENT)

    def test_validate_pacman_conf_siglevel_enforces_strict_signatures(self) -> None:
        valid = (
            "[options]\n"
            "SigLevel = Required DatabaseOptional\n"
            "LocalFileSigLevel = Optional\n"
            "[core]\n"
            "Include = /etc/pacman.d/mirrorlist\n"
            "[marklinux-custom]\n"
            "SigLevel = Required DatabaseRequired\n"
        )
        validate_pacman_conf_siglevel(valid)

        for bad_label, bad_conf in (
            ("never", "[options]\nSigLevel = Never\n"),
            ("trustall", "[options]\nSigLevel = Optional TrustAll\n"),
            ("pkg_trustall", "[options]\nSigLevel = Required PackageTrustAll\n"),
            ("db_trustall", "[options]\nSigLevel = Required DatabaseTrustAll\n"),
            ("pkg_never", "[options]\nSigLevel = Required PackageNever\n"),
            ("db_never", "[options]\nSigLevel = Required DatabaseNever\n"),
            ("local_never", "[options]\nSigLevel = Required DatabaseOptional\nLocalFileSigLevel = Never\n"),
            ("local_pkg_never", "[options]\nSigLevel = Required DatabaseOptional\nLocalFileSigLevel = PackageNever\n"),
            ("missing_required", "[options]\nSigLevel = Optional\n"),
            ("last_wins_downgrade", "[options]\nSigLevel = Required DatabaseOptional\nSigLevel = Optional\n"),
            ("repo_downgrade", "[options]\nSigLevel = Required DatabaseOptional\n[core]\nSigLevel = Optional\n"),
            ("weak_custom", "[options]\nSigLevel = Required DatabaseOptional\n[marklinux-custom]\nSigLevel = Required DatabaseOptional\n"),
            ("custom_pkg_trustall", "[options]\nSigLevel = Required DatabaseOptional\n[marklinux-custom]\nSigLevel = Required DatabaseRequired PackageTrustAll\n"),
        ):
            with self.subTest(bad_label=bad_label):
                with self.assertRaises(InstallError):
                    validate_pacman_conf_siglevel(bad_conf)

    def test_copy_rootfs_excludes_live_pacman_gnupg_directory(self) -> None:
        config = self._make_config()
        installer = Installer(config, "secret")
        installer.target_root = self.temp_root / "rootfs_target"
        installer.target_root.mkdir(parents=True)
        captured_cmds: list[list[str]] = []

        class FakeProc:
            def __init__(self, cmd: list[str]) -> None:
                captured_cmds.append(cmd)
                self.stdout = io.BytesIO(b"")
                self.stderr = io.BytesIO(b"")
                self.returncode = 0

            def communicate(self):
                return b"", b""

            def wait(self):
                return 0

        with patch("install.subprocess.Popen", side_effect=lambda cmd, **kw: FakeProc(list(cmd))):
            installer._copy_rootfs()

        self.assertEqual(len(captured_cmds), 2)
        producer_cmd = captured_cmds[0]
        # Verify BOTH ./etc/pacman.d/gnupg and ./etc/pacman.d/gnupg/* are preceded by --exclude.
        pairs = list(zip(producer_cmd, producer_cmd[1:]))
        self.assertIn(("--exclude", "./etc/pacman.d/gnupg"), pairs)
        self.assertIn(("--exclude", "./etc/pacman.d/gnupg/*"), pairs)

    def test_configure_installed_system_initializes_arch_and_marklinux_keyrings_and_timesyncd(self) -> None:
        config = self._make_config()
        layout = calculate_erase_disk_layout(
            "/dev/vda", 40 * 1024**3, memory_bytes=16 * 1024**3,
            filesystem=FilesystemType.EXT4, include_swap=False,
            include_bios_boot=True,
        )
        target = self.temp_root / "installed_keyring"
        (target / "usr/lib/systemd/system").mkdir(parents=True)
        (target / "usr/lib/systemd/system/sddm.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "usr/lib/systemd/system/systemd-timesyncd.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/systemd/system").mkdir(parents=True)
        (target / "etc/systemd/system/mark-binderfs.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/systemd/system/pacman-init.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc").mkdir(parents=True, exist_ok=True)
        (target / "etc/pacman.conf").write_text(
            "[options]\nSigLevel = Required DatabaseOptional\n[core]\nInclude = /etc/pacman.d/mirrorlist\n",
            encoding="utf-8",
        )
        (target / "boot").mkdir(parents=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        (target / "usr/lib/modules/7.3.9-zen1-1-zen").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings").mkdir(parents=True)
        (target / "usr/share/pacman/keyrings/archlinux.gpg").write_bytes(b"arch-pubring")
        (target / "usr/share/pacman/keyrings/archlinux-trusted").write_text(
            "2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E:4:\n", encoding="utf-8"
        )
        (target / "usr/share/pacman/keyrings/marklinux.gpg").write_bytes(b"marklinux-pubring")
        (target / "usr/share/pacman/keyrings/marklinux-trusted").write_text(
            "CBEFE99BB25746A8D6B19D7338E5507BA2570E73:4:\n", encoding="utf-8"
        )

        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                return subprocess.CompletedProcess(cmd, 0, "dead-beef\n", "")
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._configure_installed_system(layout)

        # Removes live /etc/pacman.d/gnupg before fresh per-machine init.
        self.assertIn(["/usr/bin/rm", "-rf", str(target / "etc/pacman.d/gnupg")], calls)
        self.assertEqual((target / "etc/pacman.d/mirrorlist").read_text(encoding="utf-8"), DEFAULT_ARCH_MIRRORLIST)
        # Enables systemd-timesyncd and pacman-init (never static wkd timer).
        self.assertTrue(any("systemd-timesyncd.service" in cmd and "enable" in cmd for cmd in calls))
        self.assertTrue(any("pacman-init.service" in cmd and "enable" in cmd for cmd in calls))
        self.assertFalse(any("archlinux-keyring-wkd-sync.timer" in cmd and "enable" in cmd for cmd in calls))
        # Initializes and populates both official Arch and independent Mark Linux keyrings, then kills gpg-agent.
        init_idx = next(i for i, c in enumerate(calls) if "/usr/bin/pacman-key" in c and "--init" in c)
        pop_arch_idx = next(i for i, c in enumerate(calls) if "/usr/bin/pacman-key" in c and "archlinux" in c)
        pop_ml_idx = next(i for i, c in enumerate(calls) if "/usr/bin/pacman-key" in c and "marklinux" in c)
        kill_idx = next(i for i, c in enumerate(calls) if "/usr/bin/gpgconf" in c and "--kill" in c)
        self.assertLess(init_idx, pop_arch_idx)
        self.assertLess(pop_arch_idx, pop_ml_idx)
        self.assertLess(pop_ml_idx, kill_idx)

    def test_initialize_pacman_keyring_fails_closed_on_missing_or_private_keyrings(self) -> None:
        config = self._make_config()
        runner = Mock()
        installer = Installer(config, "secret", runner=runner)

        # Missing archlinux.gpg
        t1 = self.temp_root / "missing_arch"
        (t1 / "usr/share/pacman/keyrings").mkdir(parents=True)
        installer.target_root = t1
        with self.assertRaisesRegex(InstallError, "Official Arch Linux keyring files are missing"):
            installer._initialize_pacman_keyring()

        # Partial Mark Linux keyring
        t2 = self.temp_root / "partial_ml"
        (t2 / "usr/share/pacman/keyrings").mkdir(parents=True)
        (t2 / "usr/share/pacman/keyrings/archlinux.gpg").write_bytes(b"pub")
        (t2 / "usr/share/pacman/keyrings/archlinux-trusted").write_text("2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E:4:\n", encoding="utf-8")
        (t2 / "usr/share/pacman/keyrings/marklinux.gpg").write_bytes(b"pub")
        installer.target_root = t2
        with self.assertRaisesRegex(InstallError, "Partial Mark Linux custom keyring"):
            installer._initialize_pacman_keyring()

        # Private key block inside marklinux.gpg
        (t2 / "usr/share/pacman/keyrings/marklinux-trusted").write_text("CBEFE99BB25746A8D6B19D7338E5507BA2570E73:4:\n", encoding="utf-8")
        (t2 / "usr/share/pacman/keyrings/marklinux.gpg").write_bytes(b"-----BEGIN PGP PRIVATE KEY BLOCK-----\n")
        with self.assertRaisesRegex(InstallError, "private PGP key"):
            installer._initialize_pacman_keyring()

        # Binary OpenPGP Tag-5 (Secret-Key) packet (0xC5 = new-format tag 5, length 4)
        (t2 / "usr/share/pacman/keyrings/marklinux.gpg").write_bytes(b"\xc5\x04ABCD")
        with self.assertRaisesRegex(InstallError, "secret-key packet"):
            installer._initialize_pacman_keyring()

    def test_verify_enforces_keyring_files_strict_siglevel_and_repair_verify(self) -> None:
        config = self._make_config()
        target = self.temp_root / "verify_keyring"
        (target / "boot" / "grub").mkdir(parents=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        (target / "boot/grub/grub.cfg").write_text(
            "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=root-1\n  initrd /boot/initramfs-linux-zen.img\n}\n",
            encoding="utf-8",
        )
        (target / "etc").mkdir(parents=True)
        (target / "etc/fstab").write_text("UUID=root-1\t/\text4\tdefaults\t0\t1\n", encoding="utf-8")
        (target / "etc/pacman.conf").write_text(
            "[options]\nSigLevel = Required DatabaseOptional\n", encoding="utf-8"
        )
        (target / "usr/local/bin").mkdir(parents=True)
        (target / "usr/local/bin/mark-pacman-keyring-repair").write_text("#!/bin/bash\n", encoding="utf-8")

        seen: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (seen.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]

        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._verify()

        checked_paths = [cmd[-1] for cmd in seen if "/usr/bin/test" in cmd]
        for req in ("/etc/pacman.d/mirrorlist", "/etc/pacman.d/gnupg/pubring.gpg", "/etc/pacman.d/gnupg/trustdb.gpg"):
            self.assertIn(req, checked_paths)
        self.assertTrue(any("/usr/local/bin/mark-pacman-keyring-repair" in cmd and "--verify-only" in cmd for cmd in seen))
        self.assertTrue(any("/usr/bin/gpgconf" in cmd and "--kill" in cmd for cmd in seen))

        # Failing keyring verification must fail closed AND still kill gpg-agent.
        seen.clear()
        def fail_verify(argv, **kw):
            cmd = list(argv)
            seen.append(cmd)
            if "/usr/local/bin/mark-pacman-keyring-repair" in cmd:
                return subprocess.CompletedProcess(cmd, 24, "", "trustdb invalid")
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fail_verify
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            with self.assertRaisesRegex(RuntimeError, "failed trust verification"):
                installer._verify()
        self.assertTrue(any("/usr/bin/gpgconf" in cmd and "--kill" in cmd for cmd in seen))

        # SigLevel = Never in target /etc/pacman.conf must fail closed immediately.
        (target / "etc/pacman.conf").write_text("[options]\nSigLevel = Never\n", encoding="utf-8")
        with self.assertRaises(InstallError):
            installer._verify()


class DualBootAndCleanupTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.temp_root = pathlib.Path(self.temporary.name)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def _prepare_target_skeleton(self, target: pathlib.Path, *, esp_mount: pathlib.Path | None = None) -> None:
        (target / "usr/lib/systemd/system").mkdir(parents=True, exist_ok=True)
        (target / "usr/lib/systemd/system/sddm.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "etc/systemd/system").mkdir(parents=True, exist_ok=True)
        (target / "etc/systemd/system/mark-binderfs.service").write_text("[Unit]\n", encoding="utf-8")
        (target / "boot").mkdir(parents=True, exist_ok=True)
        (target / "boot/vmlinuz-linux-zen").write_bytes(b"zen")
        efi_exe = target / "boot/efi/EFI/MarkLinux/grubx64.efi"
        efi_exe.parent.mkdir(parents=True, exist_ok=True)
        efi_exe.write_bytes(b"MARKLINUX-GRUBX64-EFI-STUB")
        (target / "usr/lib/modules/7.3.9-zen1-1-zen").mkdir(parents=True, exist_ok=True)
        (target / "usr/share/pacman/keyrings").mkdir(parents=True, exist_ok=True)
        (target / "usr/share/pacman/keyrings/archlinux.gpg").write_bytes(b"arch-pub")
        (target / "usr/share/pacman/keyrings/archlinux-trusted").write_text(
            "2AC0A42EFB0B5CBC7A0402ED4DC95B6D7BE9892E:4:\n", encoding="utf-8"
        )
        if esp_mount is not None:
            boot_dir = esp_mount / "EFI" / "Microsoft" / "Boot"
            boot_dir.mkdir(parents=True, exist_ok=True)
            (boot_dir / "bootmgfw.efi").write_bytes(b"WINDOWS-BOOTMGFW-BINARY-V1")

    def _make_dualboot_config(self, **overrides) -> InstallConfig:
        defaults = {
            "disk_path": "/dev/nvme0n1",
            "disk_size_bytes": 0,
            "username": "alice",
            "full_name": "Alice User",
            "timezone": "UTC",
            "keyboard_layout": "us",
            "performance_profile": "Balanced",
            "filesystem": "ext4",
            "include_swap": False,
            "hostname": "marklinux",
            "install_mode": InstallMode.ALONGSIDE,
        }
        defaults.update(overrides)
        return InstallConfig(**defaults)

    def _make_windows_single_disk_topology(
        self,
        *,
        with_existing_linux: bool = False,
        with_home_and_swap: bool = False,
        esp_mountpoint: str | None = None,
        extra_root_part: PartitionInfo | None = None,
        root_partuuid: str = "11111111-2222-3333-4444-555555555555",
        root_mounted: bool = False,
    ) -> StorageTopology:
        gib = 1024**3
        disk_size = 200 * gib
        esp = PartitionInfo(
            path="/dev/nvme0n1p1",
            parent_disk="/dev/nvme0n1",
            part_number=1,
            start_sector=2048,
            end_sector=1050623,
            size_bytes=512 * 1024 * 1024,
            fstype="vfat",
            parttype=GPT_TYPE_ESP,
            partuuid="esp-partuuid-1",
            uuid="A1B2-C3D4",
            label="SYSTEM",
            partlabel="EFI system partition",
            mountpoints=[esp_mountpoint] if esp_mountpoint else [],
            is_mounted=bool(esp_mountpoint),
            os_role="efi",
            is_protected=True,
            protection_reason="EFI System Partition",
            has_windows_boot_manager=True,
        )
        msr = PartitionInfo(
            path="/dev/nvme0n1p2",
            parent_disk="/dev/nvme0n1",
            part_number=2,
            start_sector=1050624,
            end_sector=1083391,
            size_bytes=16 * 1024 * 1024,
            fstype="",
            parttype=GPT_TYPE_MSR,
            partuuid="msr-partuuid-2",
            uuid="",
            label="",
            partlabel="Microsoft reserved partition",
            mountpoints=[],
            is_mounted=False,
            os_role="msr",
            is_protected=True,
            protection_reason="MSR",
        )
        win_c = PartitionInfo(
            path="/dev/nvme0n1p3",
            parent_disk="/dev/nvme0n1",
            part_number=3,
            start_sector=1083392,
            end_sector=209715199,
            size_bytes=(209715199 - 1083392 + 1) * 512,
            fstype="ntfs",
            parttype=GPT_TYPE_MS_BASIC_DATA,
            partuuid="win-partuuid-3",
            uuid="WIN-NTFS-UUID",
            label="Windows",
            partlabel="Basic data partition",
            mountpoints=[],
            is_mounted=False,
            os_role="windows",
            is_protected=True,
            protection_reason="Windows NTFS",
        )
        parts = [esp, msr, win_c]
        if with_existing_linux:
            parts.append(
                PartitionInfo(
                    path="/dev/nvme0n1p4",
                    parent_disk="/dev/nvme0n1",
                    part_number=4,
                    start_sector=209715200,
                    end_sector=314572799,
                    size_bytes=(314572799 - 209715200 + 1) * 512,
                    fstype="ext4",
                    parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                    partuuid=root_partuuid,
                    uuid="old-linux-uuid",
                    label="LinuxRoot",
                    partlabel="LinuxRoot",
                    mountpoints=["/media/old"] if root_mounted else [],
                    is_mounted=root_mounted,
                    os_role="linux",
                    is_protected=False,
                    protection_reason="",
                )
            )
        if with_home_and_swap:
            parts.append(
                PartitionInfo(
                    path="/dev/nvme0n1p5",
                    parent_disk="/dev/nvme0n1",
                    part_number=5,
                    start_sector=314572800,
                    end_sector=398458879,
                    size_bytes=(398458879 - 314572800 + 1) * 512,
                    fstype="ext4",
                    parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                    partuuid="home-partuuid-5",
                    uuid="home-fs-uuid",
                    label="Home",
                    partlabel="Home",
                    mountpoints=[],
                    is_mounted=False,
                    os_role="linux",
                    is_protected=False,
                    protection_reason="",
                )
            )
            parts.append(
                PartitionInfo(
                    path="/dev/nvme0n1p6",
                    parent_disk="/dev/nvme0n1",
                    part_number=6,
                    start_sector=398458880,
                    end_sector=406847487,
                    size_bytes=(406847487 - 398458880 + 1) * 512,
                    fstype="swap",
                    parttype="0657fd6d-a4ab-43c4-84e5-0933c84b4f4f",
                    partuuid="swap-partuuid-6",
                    uuid="swap-fs-uuid",
                    label="Swap",
                    partlabel="Swap",
                    mountpoints=[],
                    is_mounted=False,
                    os_role="swap",
                    is_protected=False,
                    protection_reason="",
                )
            )
        if extra_root_part is not None:
            parts.append(extra_root_part)

        disk = DiskInfo(
            path="/dev/nvme0n1",
            size_bytes=disk_size,
            model="NVMe SSD",
            pttype="gpt",
            is_read_only=False,
            is_live_medium=False,
            partitions=parts,
            free_regions=[],
        )
        win_boot = WindowsBootInfo(
            esp_path="/dev/nvme0n1p1",
            esp_disk="/dev/nvme0n1",
            esp_uuid="A1B2-C3D4",
        )
        return StorageTopology(
            firmware_mode="uefi",
            live_medium_disk="/dev/sdb",
            disks=[disk],
            windows_detected=True,
            windows_boot=win_boot,
            efi_partitions=[esp],
            shrink_guidance="Use Disk Management",
        )

    def _assert_no_forbidden_dualboot_commands(self, calls: list[list[str]]) -> None:
        for cmd in calls:
            joined = " ".join(cmd)
            self.assertNotIn("wipefs", joined, f"Forbidden wipefs in dual-boot: {cmd}")
            self.assertNotIn("--zap-all", joined, f"Forbidden sgdisk --zap-all in dual-boot: {cmd}")
            self.assertNotIn("mkfs.fat", joined, f"Forbidden mkfs.fat in dual-boot: {cmd}")
            self.assertNotIn("--target=i386-pc", joined, f"Forbidden BIOS GRUB in dual-boot: {cmd}")
            self.assertNotIn("--removable", joined, f"Forbidden --removable on shared ESP: {cmd}")

    def test_render_fstab_dualboot_and_render_grub_default_dualboot(self) -> None:
        fstab = render_fstab(
            "root-uuid",
            "A1B2-C3D4",
            "ext4",
            "swap-uuid",
            esp_mount_point="/boot/efi",
            home_uuid="home-uuid",
            home_filesystem="btrfs",
        )
        self.assertIn("UUID=root-uuid\t/\text4\tdefaults,noatime\t0\t1", fstab)
        self.assertIn("UUID=home-uuid\t/home\tbtrfs\tdefaults,noatime\t0\t2", fstab)
        self.assertIn("UUID=A1B2-C3D4\t/boot/efi\tvfat\tumask=0077,noatime\t0\t2", fstab)
        self.assertIn("UUID=swap-uuid\tnone\tswap\tsw\t0\t0", fstab)
        self.assertNotIn("\t/boot\t", fstab)

        grub_erase = render_grub_default(dual_boot=False)
        self.assertIn("GRUB_TIMEOUT=3", grub_erase)
        self.assertIn("GRUB_DISABLE_OS_PROBER=false", grub_erase)

        grub_dual = render_grub_default(dual_boot=True)
        self.assertIn("GRUB_TIMEOUT=5", grub_dual)
        self.assertIn("GRUB_DISABLE_OS_PROBER=true", grub_dual)

    def test_render_windows_grub_custom_and_injection_rejection(self) -> None:
        script = render_windows_grub_custom("A1B2-C3D4")
        self.assertTrue(script.startswith("#!/bin/sh\nexec tail -n +3 $0\n"))
        self.assertIn("menuentry 'Windows Boot Manager' --class windows --class os {", script)
        self.assertIn("search --no-floppy --fs-uuid --set=root A1B2-C3D4", script)
        self.assertIn("chainloader /EFI/Microsoft/Boot/bootmgfw.efi", script)

        for bad_uuid in ("", "A1B2;rm -rf /", "A1B2 C3D4", "A1B2$HOME", "../etc"):
            with self.subTest(bad_uuid=bad_uuid):
                with self.assertRaises(ValueError):
                    render_windows_grub_custom(bad_uuid)

        for bad_path in (
            "EFI/Microsoft/Boot/bootmgfw.efi",
            "/EFI/Microsoft/Boot/bootmgfw.efi;reboot",
            "/EFI/$(whoami)/bootmgfw.efi",
            "/EFI/../bootmgfw.efi",
            "/EFI/Microsoft/Boot/bootmgfw.efi'\"",
        ):
            with self.subTest(bad_path=bad_path):
                with self.assertRaises(ValueError):
                    render_windows_grub_custom("A1B2-C3D4", bad_path)

    def test_probe_esp_for_windows_boot_manager_case_insensitive(self) -> None:
        esp_dir = self.temp_root / "esp_mnt"
        (esp_dir / "efi" / "MICROSOFT" / "Boot").mkdir(parents=True)
        (esp_dir / "efi" / "MICROSOFT" / "Boot" / "BOOTMGFW.EFI").write_bytes(b"mz")

        found, rel = probe_esp_for_windows_boot_manager("/dev/nvme0n1p1", [str(esp_dir)])
        self.assertTrue(found)
        self.assertEqual(rel, "/EFI/Microsoft/Boot/bootmgfw.efi")

        empty_dir = self.temp_root / "esp_empty"
        empty_dir.mkdir()
        found_empty, rel_empty = probe_esp_for_windows_boot_manager("/dev/sda1", [str(empty_dir)])
        self.assertFalse(found_empty)
        self.assertIsNone(rel_empty)

    def test_inspect_storage_cli_and_dualboot_confirm_token(self) -> None:
        topo = self._make_windows_single_disk_topology()
        out = io.StringIO()
        err = io.StringIO()
        with patch("install.inspect_live_storage_topology", return_value=topo):
            with patch("sys.stdout", out), patch("sys.stderr", err):
                rc = installer_main(["--inspect-storage"])
        self.assertEqual(rc, 0, err.getvalue())
        parsed = json.loads(out.getvalue())
        self.assertEqual(parsed["firmware_mode"], "uefi")
        self.assertTrue(parsed["windows_detected"])
        self.assertEqual(parsed["windows_boot"]["esp_uuid"], "A1B2-C3D4")

        # Dual-boot --yes accepts INSTALL token and consumes it
        token = self.temp_root / "dualboot.confirm"
        token.write_text("INSTALL\n", encoding="utf-8")
        with patch("install.Installer") as mock_installer:
            mock_installer.return_value.run.return_value = {}
            with patch("sys.stdin", io.StringIO("secret\n")), patch("sys.stderr", io.StringIO()):
                rc_ok = installer_main([
                    "--install-mode", "existing_partition",
                    "--root-partition", "/dev/nvme0n1p4",
                    "--efi-partition", "/dev/nvme0n1p1",
                    "--yes", "--confirm-file", str(token), "--password-stdin",
                ])
        self.assertEqual(rc_ok, 0)
        self.assertFalse(token.exists())

        # Dual-boot --yes rejects invalid token
        bad_token = self.temp_root / "dualboot_bad.confirm"
        bad_token.write_text("NOPE\n", encoding="utf-8")
        with patch("sys.stdin", io.StringIO("secret\n")), patch("sys.stderr", io.StringIO()):
            rc_bad = installer_main([
                "--install-mode", "alongside",
                "--disk", "/dev/nvme0n1",
                "--yes", "--confirm-file", str(bad_token), "--password-stdin",
            ])
        self.assertEqual(rc_bad, 1)
        self.assertTrue(bad_token.exists())

    def test_dualboot_mode1_alongside_safe_execution(self) -> None:
        target = self.temp_root / "target_alongside"
        esp_mnt = target / "boot" / "efi"
        self._prepare_target_skeleton(target, esp_mount=esp_mnt)

        topo_before = self._make_windows_single_disk_topology(esp_mountpoint=str(esp_mnt))
        # Post-sgdisk topology adds the newly created root partition at sector 209715200
        created_root = PartitionInfo(
            path="/dev/nvme0n1p4",
            parent_disk="/dev/nvme0n1",
            part_number=4,
            start_sector=209715200,
            end_sector=(200 * 1024**3 // 512) - 34,
            size_bytes=((200 * 1024**3 // 512) - 34 - 209715200 + 1) * 512,
            fstype="",
            parttype=GPT_TYPE_LINUX_ROOT_X86_64,
            partuuid="new-root-partuuid",
            uuid="",
            label="",
            partlabel="MarkLinux-Root",
            mountpoints=[],
            is_mounted=False,
            os_role="linux",
            is_protected=False,
            protection_reason="",
        )
        topo_after = self._make_windows_single_disk_topology(
            esp_mountpoint=str(esp_mnt),
            extra_root_part=created_root,
        )

        config = self._make_dualboot_config(
            install_mode=InstallMode.ALONGSIDE,
            disk_path="/dev/nvme0n1",
            efi_partition="/dev/nvme0n1p1",
            expected_efi_uuid="A1B2-C3D4",
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                dev = cmd[-1]
                if dev == "/dev/nvme0n1p1":
                    return subprocess.CompletedProcess(cmd, 0, "A1B2-C3D4\n", "")
                return subprocess.CompletedProcess(cmd, 0, "new-root-uuid\n", "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=new-root-uuid\n  initrd /boot/initramfs-linux-zen.img\n}\n"
                    "menuentry 'Windows Boot Manager' {\n  chainloader /EFI/Microsoft/Boot/bootmgfw.efi\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        # _inspect_topology called: preflight, pre-sgdisk fingerprint, post-sgdisk discovery
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", side_effect=[topo_before, topo_before, topo_after]), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            result = installer.run()

        self.assertEqual(result["mode"], "alongside")
        self.assertEqual(result["root_partition"], "/dev/nvme0n1p4")
        self.assertEqual(result["efi_partition"], "/dev/nvme0n1p1")
        self._assert_no_forbidden_dualboot_commands(calls)

        # Additive sgdisk -n 0:... and sgdisk -v must run
        self.assertTrue(any(c[0] == "sgdisk" and "-n" in c and c[2].startswith("0:209715200:") for c in calls))
        self.assertTrue(any(c == ["sgdisk", "-v", "/dev/nvme0n1"] for c in calls))
        self.assertTrue(any(c == ["/usr/sbin/mkfs.ext4", "-F", "-L", "MarkLinux-Root", "/dev/nvme0n1p4"] for c in calls))
        # Shared ESP mounted at /boot/efi
        self.assertTrue(any(c[0] == "mount" and "/dev/nvme0n1p1" in c and str(esp_mnt) in c for c in calls))
        # 40_custom written executable with Windows Boot Manager
        custom_40 = target / "etc/grub.d/40_custom"
        self.assertTrue(custom_40.is_file())
        self.assertEqual(custom_40.stat().st_mode & 0o777, 0o755)
        self.assertIn("search --no-floppy --fs-uuid --set=root A1B2-C3D4", custom_40.read_text(encoding="utf-8"))
        self.assertIn("/boot/efi", (target / "etc/fstab").read_text(encoding="utf-8"))

    def test_dualboot_mode2_existing_partition_and_nvram_fallback(self) -> None:
        target = self.temp_root / "target_existing"
        esp_mnt = target / "boot" / "efi"
        self._prepare_target_skeleton(target, esp_mount=esp_mnt)

        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            esp_mountpoint=str(esp_mnt),
        )
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            expected_root_partuuid="11111111-2222-3333-4444-555555555555",
            expected_efi_uuid="A1B2-C3D4",
        )
        calls: list[list[str]] = []
        runner = Mock()
        nvram_attempts = {"count": 0}

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if "/usr/bin/grub-install" in cmd and "--no-nvram" not in cmd:
                nvram_attempts["count"] += 1
                raise InstallError("efibootmgr failed: read-only efivars")
            if cmd[0] == "/usr/bin/blkid":
                if cmd[-1] == "/dev/nvme0n1p1":
                    return subprocess.CompletedProcess(cmd, 0, "A1B2-C3D4\n", "")
                return subprocess.CompletedProcess(cmd, 0, "formatted-root-uuid\n", "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=formatted-root-uuid\n  initrd /boot/initramfs-linux-zen.img\n}\n"
                    "menuentry 'Windows Boot Manager' {\n  chainloader /EFI/Microsoft/Boot/bootmgfw.efi\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            result = installer.run()

        self.assertEqual(result["mode"], "existing_partition")
        self._assert_no_forbidden_dualboot_commands(calls)
        # Never invokes sgdisk in existing_partition mode
        self.assertFalse(any(c[0] == "sgdisk" for c in calls))
        # Tried NVRAM first, then fell back to --no-nvram (still without --removable)
        self.assertEqual(nvram_attempts["count"], 1)
        self.assertTrue(
            any("/usr/bin/grub-install" in c and "--no-nvram" in c and "--efi-directory=/boot/efi" in c for c in calls)
        )

    def test_dualboot_mode3_manual_with_preserved_home_and_swap(self) -> None:
        target = self.temp_root / "target_manual"
        esp_mnt = target / "boot" / "efi"
        self._prepare_target_skeleton(target, esp_mount=esp_mnt)

        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            with_home_and_swap=True,
            esp_mountpoint=str(esp_mnt),
        )
        config = self._make_dualboot_config(
            install_mode=InstallMode.MANUAL,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p5",
            format_home=False,
            swap_partition="/dev/nvme0n1p6",
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                if "-s" in cmd and "TYPE" in cmd:
                    return subprocess.CompletedProcess(cmd, 0, "btrfs\n", "")
                mapping = {
                    "/dev/nvme0n1p1": "A1B2-C3D4\n",
                    "/dev/nvme0n1p4": "root-uuid-4\n",
                    "/dev/nvme0n1p5": "home-uuid-5\n",
                    "/dev/nvme0n1p6": "swap-uuid-6\n",
                }
                return subprocess.CompletedProcess(cmd, 0, mapping.get(cmd[-1], "uuid\n"), "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=root-uuid-4\n  initrd /boot/initramfs-linux-zen.img\n}\n"
                    "menuentry 'Windows Boot Manager' {\n  chainloader /EFI/Microsoft/Boot/bootmgfw.efi\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            installer.run()

        self._assert_no_forbidden_dualboot_commands(calls)
        # Root formatted, /home NOT formatted, existing swap reused without destructive mkswap
        self.assertTrue(any("/usr/sbin/mkfs.ext4" in c and "/dev/nvme0n1p4" in c for c in calls))
        self.assertFalse(any("mkfs" in c[0] and "/dev/nvme0n1p5" in c for c in calls))
        self.assertFalse(any(c[0] == "/usr/sbin/mkswap" and "/dev/nvme0n1p6" in c for c in calls))
        fstab = (target / "etc/fstab").read_text(encoding="utf-8")
        self.assertIn("UUID=home-uuid-5\t/home\tbtrfs\tdefaults,noatime\t0\t2", fstab)
        self.assertIn("UUID=swap-uuid-6\tnone\tswap\tsw\t0\t0", fstab)
        self.assertIn("UUID=A1B2-C3D4\t/boot/efi\tvfat", fstab)

    def test_dualboot_two_disk_windows_and_linux(self) -> None:
        target = self.temp_root / "target_twodisk"
        win_esp_mnt = self.temp_root / "win_esp_ro"
        self._prepare_target_skeleton(target, esp_mount=win_esp_mnt)

        gib = 1024**3
        win_esp = PartitionInfo(
            path="/dev/nvme0n1p1", parent_disk="/dev/nvme0n1", part_number=1,
            start_sector=2048, end_sector=1050623, size_bytes=512 * 1024 * 1024,
            fstype="vfat", parttype=GPT_TYPE_ESP, partuuid="win-esp-pu", uuid="AAAA-1111",
            label="WIN-ESP", partlabel="EFI", mountpoints=[str(win_esp_mnt)], is_mounted=True,
            os_role="efi", is_protected=True, protection_reason="ESP", has_windows_boot_manager=True,
        )
        win_disk = DiskInfo(
            path="/dev/nvme0n1", size_bytes=200 * gib, model="Win SSD", pttype="gpt",
            is_read_only=False, is_live_medium=False, partitions=[win_esp], free_regions=[],
        )
        linux_esp = PartitionInfo(
            path="/dev/sda1", parent_disk="/dev/sda", part_number=1,
            start_sector=2048, end_sector=1050623, size_bytes=512 * 1024 * 1024,
            fstype="vfat", parttype=GPT_TYPE_ESP, partuuid="lin-esp-pu", uuid="BBBB-2222",
            label="LIN-ESP", partlabel="EFI", mountpoints=[], is_mounted=False,
            os_role="efi", is_protected=True, protection_reason="ESP", has_windows_boot_manager=False,
        )
        linux_root = PartitionInfo(
            path="/dev/sda2", parent_disk="/dev/sda", part_number=2,
            start_sector=1050624, end_sector=105908223, size_bytes=(105908223 - 1050624 + 1) * 512,
            fstype="ext4", parttype=GPT_TYPE_LINUX_ROOT_X86_64, partuuid="lin-root-pu", uuid="lin-root-u",
            label="Linux", partlabel="Linux", mountpoints=[], is_mounted=False,
            os_role="linux", is_protected=False, protection_reason="",
        )
        linux_disk = DiskInfo(
            path="/dev/sda", size_bytes=120 * gib, model="Linux SSD", pttype="gpt",
            is_read_only=False, is_live_medium=False, partitions=[linux_esp, linux_root], free_regions=[],
        )
        topo = StorageTopology(
            firmware_mode="uefi", live_medium_disk="/dev/sdb",
            disks=[win_disk, linux_disk], windows_detected=True,
            windows_boot=WindowsBootInfo(esp_path="/dev/nvme0n1p1", esp_disk="/dev/nvme0n1", esp_uuid="AAAA-1111"),
            efi_partitions=[win_esp, linux_esp], shrink_guidance="",
        )

        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/sda",
            root_partition="/dev/sda2",
            efi_partition="/dev/sda1",
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                if cmd[-1] == "/dev/sda1":
                    return subprocess.CompletedProcess(cmd, 0, "BBBB-2222\n", "")
                return subprocess.CompletedProcess(cmd, 0, "lin-root-new\n", "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=lin-root-new\n  initrd /boot/initramfs-linux-zen.img\n}\n"
                    "menuentry 'Windows Boot Manager' {\n  search --fs-uuid --set=root AAAA-1111\n  chainloader /EFI/Microsoft/Boot/bootmgfw.efi\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            installer.run()

        self._assert_no_forbidden_dualboot_commands(calls)
        fstab = (target / "etc/fstab").read_text(encoding="utf-8")
        self.assertIn("UUID=BBBB-2222\t/boot/efi\tvfat", fstab)
        custom_40 = (target / "etc/grub.d/40_custom").read_text(encoding="utf-8")
        self.assertIn("search --no-floppy --fs-uuid --set=root AAAA-1111", custom_40)

    def test_storage_fingerprint_drift_aborts_before_formatting(self) -> None:
        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            root_partuuid="11111111-2222-3333-4444-555555555555",
        )
        # Case 1: CLI --expected-root-partuuid mismatch aborts in preflight
        config_bad_pu = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            expected_root_partuuid="99999999-8888-7777-6666-555555555555",
        )
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(argv, 0, "", ""))[1]
        installer = Installer(config_bad_pu, "secret", runner=runner)

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo):
            with self.assertRaisesRegex(RuntimeError, "Storage fingerprint mismatch"):
                installer.run()
        self.assertEqual(calls, [], "No commands may run when fingerprint fails in preflight")

        # Case 2: Drift between preflight and format aborts before mkfs
        topo_drifted = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            root_partuuid="11111111-2222-3333-4444-555555555555",
            root_mounted=True,
        )
        config_ok = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
        )
        calls.clear()
        installer2 = Installer(config_ok, "secret", runner=runner)
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer2, "_inspect_topology", side_effect=[topo, topo_drifted]):
            with self.assertRaisesRegex(RuntimeError, "Storage fingerprint mismatch"):
                installer2.run()
        self.assertFalse(any("mkfs" in c[0] for c in calls), "mkfs must NEVER run after fingerprint drift")

    def test_installed_target_sddm_and_display_manager_cleanup(self) -> None:
        config = InstallConfig(
            disk_path="/dev/vda", disk_size_bytes=40 * 1024**3,
            username="alice", full_name="Alice User", timezone="UTC",
            keyboard_layout="us", performance_profile="Balanced",
            filesystem="ext4", include_swap=False, hostname="marklinux",
        )
        layout = calculate_erase_disk_layout(
            "/dev/vda", 40 * 1024**3, memory_bytes=16 * 1024**3,
            filesystem=FilesystemType.EXT4, include_swap=False,
            include_bios_boot=True,
        )
        target = self.temp_root / "installed_dm_cleanup"
        self._prepare_target_skeleton(target)
        # Preserve 10-marklinux.conf while removing autologin.conf
        (target / "etc/sddm.conf.d").mkdir(parents=True)
        (target / "etc/sddm.conf.d/10-marklinux.conf").write_text("[General]\nDisplayServer=wayland\n", encoding="utf-8")
        (target / "etc/sddm.conf.d/autologin.conf").write_text("[Autologin]\nUser=mark\n", encoding="utf-8")
        # Stray competing DM symlinks and unsupported sessions/autostart
        (target / "etc/systemd/system/graphical.target.wants").mkdir(parents=True)
        (target / "etc/systemd/system/lightdm.service").write_text("", encoding="utf-8")
        (target / "etc/systemd/system/graphical.target.wants/lightdm.service").write_text("", encoding="utf-8")
        (target / "usr/share/wayland-sessions").mkdir(parents=True)
        (target / "usr/share/wayland-sessions/hyprland-uwsm.desktop").write_text("[Desktop Entry]\n", encoding="utf-8")
        (target / "etc/skel/.config/autostart").mkdir(parents=True)
        (target / "etc/skel/.config/autostart/mark-linux-welcome.desktop").write_text("[Desktop Entry]\n", encoding="utf-8")

        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                return subprocess.CompletedProcess(cmd, 0, "1111-2222\n", "")
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._configure_installed_system(layout)

        removed_paths = [cmd[-1] for cmd in calls if cmd[0] == "/usr/bin/rm"]
        self.assertIn(str(target / "etc/sddm.conf.d/autologin.conf"), removed_paths)
        self.assertNotIn(str(target / "etc/sddm.conf.d/10-marklinux.conf"), removed_paths)
        self.assertTrue((target / "etc/sddm.conf.d/10-marklinux.conf").is_file())
        self.assertIn(str(target / "usr/share/wayland-sessions/hyprland-uwsm.desktop"), removed_paths)
        self.assertIn(str(target / "etc/skel/.config/autostart/mark-linux-welcome.desktop"), removed_paths)
        self.assertIn(str(target / "home/alice/.config/autostart/mark-linux-welcome.desktop"), removed_paths)
        for dm in ("lightdm.service", "gdm.service", "lxdm.service", "greetd.service"):
            self.assertIn(str(target / "etc/systemd/system" / dm), removed_paths)
            self.assertIn(str(target / "etc/systemd/system/graphical.target.wants" / dm), removed_paths)
        self.assertEqual(
            (target / "var/lib/sddm/state.conf").read_text(encoding="utf-8"),
            SDDM_STATE_CONF_CONTENT,
        )

    def _make_linux_only_data_topology(
        self,
        *,
        with_existing_os_part: bool = True,
        extra_root_part: PartitionInfo | None = None,
    ) -> StorageTopology:
        gib = 1024**3
        disk_size = 200 * gib
        esp = PartitionInfo(
            path="/dev/nvme0n1p1",
            parent_disk="/dev/nvme0n1",
            part_number=1,
            start_sector=2048,
            end_sector=1050623,
            size_bytes=512 * 1024 * 1024,
            fstype="vfat",
            parttype=GPT_TYPE_ESP,
            partuuid="linux-esp-partuuid-1",
            uuid="E1E2-F3F4",
            label="EFI",
            partlabel="EFI System Partition",
            mountpoints=[],
            is_mounted=False,
            os_role="efi",
            is_protected=True,
            protection_reason="EFI System Partition",
            has_windows_boot_manager=False,
        )
        data_part = PartitionInfo(
            path="/dev/nvme0n1p2",
            parent_disk="/dev/nvme0n1",
            part_number=2,
            start_sector=1050624,
            end_sector=209715199,
            size_bytes=(209715199 - 1050624 + 1) * 512,
            fstype="ext4",
            parttype=GPT_TYPE_LINUX_FS,
            partuuid="data-partuuid-2",
            uuid="DATA-UUID-2222",
            label="Data",
            partlabel="User Data",
            mountpoints=[],
            is_mounted=False,
            os_role="data",
            is_protected=False,
            protection_reason="",
            contains_existing_data=True,
        )
        parts: list[PartitionInfo] = [esp, data_part]
        if with_existing_os_part:
            parts.append(
                PartitionInfo(
                    path="/dev/nvme0n1p3",
                    parent_disk="/dev/nvme0n1",
                    part_number=3,
                    start_sector=209715200,
                    end_sector=335544319,
                    size_bytes=(335544319 - 209715200 + 1) * 512,
                    fstype="ext4",
                    parttype=GPT_TYPE_LINUX_ROOT_X86_64,
                    partuuid="33333333-4444-5555-6666-777777777777",
                    uuid="OLD-OS-UUID-3333",
                    label="MarkLinux",
                    partlabel="MarkLinux-Root",
                    mountpoints=[],
                    is_mounted=False,
                    os_role="linux",
                    is_protected=False,
                    protection_reason="",
                )
            )
        if extra_root_part is not None:
            parts.append(extra_root_part)

        disk = DiskInfo(
            path="/dev/nvme0n1",
            size_bytes=disk_size,
            model="NVMe SSD",
            pttype="gpt",
            is_read_only=False,
            is_live_medium=False,
            partitions=parts,
            free_regions=[],
        )
        return StorageTopology(
            firmware_mode="uefi",
            live_medium_disk="/dev/sdb",
            disks=[disk],
            windows_detected=False,
            windows_boot=None,
            efi_partitions=[esp],
            shrink_guidance="Prepare at least 20 GiB of unallocated GPT space.",
        )

    def test_linux_only_mode_a_existing_partition_preserves_data_and_esp_without_windows(self) -> None:
        self.assertEqual(CONFIRM_TOKEN_PARTITION_INSTALL, "INSTALL")
        self.assertEqual(CONFIRM_TOKEN_DUALBOOT_CONTENT, CONFIRM_TOKEN_PARTITION_INSTALL)
        self.assertIs(alongside_sgdisk_commands, unallocated_sgdisk_commands)
        self.assertIs(grub_dualboot_efi_commands, grub_partition_efi_commands)

        target = self.temp_root / "target_linux_only_mode_a"
        self._prepare_target_skeleton(target, esp_mount=None)

        topo = self._make_linux_only_data_topology(with_existing_os_part=True)
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p3",
            efi_partition="/dev/nvme0n1p1",
            expected_root_partuuid="33333333-4444-5555-6666-777777777777",
            expected_efi_uuid="E1E2-F3F4",
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                if cmd[-1] == "/dev/nvme0n1p1":
                    return subprocess.CompletedProcess(cmd, 0, "E1E2-F3F4\n", "")
                return subprocess.CompletedProcess(cmd, 0, "new-linux-root-uuid\n", "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=new-linux-root-uuid\n  initrd /boot/initramfs-linux-zen.img\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            result = installer.run()

        self.assertEqual(result["mode"], "existing_partition")
        self.assertEqual(result["root_partition"], "/dev/nvme0n1p3")
        self.assertEqual(result["efi_partition"], "/dev/nvme0n1p1")
        self.assertFalse(result["windows_detected"])
        self.assertIsInstance(installer.partition_install_plan, PartitionInstallPlan)
        self.assertIs(installer.dualboot_plan, installer.partition_install_plan)
        assert installer.partition_install_plan is not None
        untouched_paths = {p["path"] for p in installer.partition_install_plan.untouched_partitions}
        self.assertIn("/dev/nvme0n1p2", untouched_paths)

        self._assert_no_forbidden_dualboot_commands(calls)
        self.assertFalse(any(c[0] == "sgdisk" for c in calls))
        # Only /dev/nvme0n1p3 is formatted; Data (/dev/nvme0n1p2) and ESP (/dev/nvme0n1p1) are NEVER formatted.
        mkfs_calls = [c for c in calls if "mkfs" in c[0]]
        self.assertEqual(
            mkfs_calls,
            [["/usr/sbin/mkfs.ext4", "-F", "-L", "MarkLinux-Root", "/dev/nvme0n1p3"]],
        )
        # No Windows 40_custom entry written; standard GRUB_TIMEOUT=3 used.
        self.assertFalse((target / "etc/grub.d/40_custom").exists())
        grub_default = (target / "etc/default/grub").read_text(encoding="utf-8")
        self.assertIn("GRUB_TIMEOUT=3", grub_default)
        self.assertIn("GRUB_DISABLE_OS_PROBER=false", grub_default)
        # /boot/efi mounted and written to /etc/fstab.
        fstab = (target / "etc/fstab").read_text(encoding="utf-8")
        self.assertIn("UUID=E1E2-F3F4\t/boot/efi\tvfat\tumask=0077,noatime\t0\t2", fstab)
        self.assertTrue(
            any(
                "/usr/bin/grub-install" in c
                and "--target=x86_64-efi" in c
                and "--efi-directory=/boot/efi" in c
                and "--boot-directory=/boot" in c
                and "--bootloader-id=MarkLinux" in c
                and "--removable" not in c
                for c in calls
            )
        )
        self.assertTrue((target / "boot/grub/grub.cfg").is_file())

    def test_linux_only_mode_c_unallocated_additive_sgdisk_preserves_data_partition(self) -> None:
        # CLI --install-mode unallocated --validate-only succeeds.
        stdout = io.StringIO()
        stderr = io.StringIO()
        with patch("sys.stdout", stdout), patch("sys.stderr", stderr):
            rc = installer_main([
                "--validate-only",
                "--install-mode", "unallocated",
                "--disk", "/dev/nvme0n1",
                "--efi-partition", "/dev/nvme0n1p1",
                "--user", "alice",
                "--full-name", "Alice",
            ])
        self.assertEqual(rc, 0, stderr.getvalue())
        self.assertEqual(stdout.getvalue().strip(), "VALID")

        target = self.temp_root / "target_linux_only_mode_c"
        self._prepare_target_skeleton(target, esp_mount=None)

        topo_before = self._make_linux_only_data_topology(with_existing_os_part=False)
        created_root = PartitionInfo(
            path="/dev/nvme0n1p3",
            parent_disk="/dev/nvme0n1",
            part_number=3,
            start_sector=209715200,
            end_sector=(200 * 1024**3 // 512) - 34,
            size_bytes=((200 * 1024**3 // 512) - 34 - 209715200 + 1) * 512,
            fstype="",
            parttype=GPT_TYPE_LINUX_ROOT_X86_64,
            partuuid="new-unalloc-root-partuuid",
            uuid="",
            label="",
            partlabel="MarkLinux-Root",
            mountpoints=[],
            is_mounted=False,
            os_role="linux",
            is_protected=False,
            protection_reason="",
        )
        topo_after = self._make_linux_only_data_topology(
            with_existing_os_part=False,
            extra_root_part=created_root,
        )

        config = self._make_dualboot_config(
            install_mode=InstallMode.UNALLOCATED,
            disk_path="/dev/nvme0n1",
            efi_partition="/dev/nvme0n1p1",
            expected_efi_uuid="E1E2-F3F4",
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                if cmd[-1] == "/dev/nvme0n1p1":
                    return subprocess.CompletedProcess(cmd, 0, "E1E2-F3F4\n", "")
                return subprocess.CompletedProcess(cmd, 0, "unalloc-root-uuid\n", "")
            if "/usr/bin/grub-mkconfig" in cmd:
                grub_cfg = target / "boot" / "grub" / "grub.cfg"
                grub_cfg.parent.mkdir(parents=True, exist_ok=True)
                grub_cfg.write_text(
                    "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=unalloc-root-uuid\n  initrd /boot/initramfs-linux-zen.img\n}\n",
                    encoding="utf-8",
                )
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", side_effect=[topo_before, topo_before, topo_after]), \
             patch.object(installer, "_copy_rootfs"), \
             patch.object(installer, "_copy_boot_artifacts"), \
             patch.object(installer, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            result = installer.run()

        self.assertEqual(result["mode"], "unallocated")
        self.assertEqual(result["root_partition"], "/dev/nvme0n1p3")
        self.assertEqual(result["efi_partition"], "/dev/nvme0n1p1")
        self.assertFalse(result["windows_detected"])
        self._assert_no_forbidden_dualboot_commands(calls)

        # Additive sgdisk -n 0:... and sgdisk -v only.
        sgdisk_calls = [c for c in calls if c[0] == "sgdisk"]
        self.assertEqual(len(sgdisk_calls), 2)
        self.assertTrue(sgdisk_calls[0][1] == "-n" and sgdisk_calls[0][2].startswith("0:209715200:"))
        self.assertEqual(sgdisk_calls[1], ["sgdisk", "-v", "/dev/nvme0n1"])
        # Data partition (/dev/nvme0n1p2) and ESP (/dev/nvme0n1p1) are NEVER formatted.
        mkfs_calls = [c for c in calls if "mkfs" in c[0]]
        self.assertEqual(
            mkfs_calls,
            [["/usr/sbin/mkfs.ext4", "-F", "-L", "MarkLinux-Root", "/dev/nvme0n1p3"]],
        )
        self.assertFalse((target / "etc/grub.d/40_custom").exists())
        self.assertIn("GRUB_TIMEOUT=3", (target / "etc/default/grub").read_text(encoding="utf-8"))
        self.assertIn("UUID=E1E2-F3F4\t/boot/efi\tvfat", (target / "etc/fstab").read_text(encoding="utf-8"))


class Scenario6To15SafetyAndBootloaderTests(unittest.TestCase):
    """Comprehensive regression tests for Scenarios 3 and 7-15 in install.py."""

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.temp_root = pathlib.Path(self.temporary.name)
        self._helper = DualBootAndCleanupTests()
        self._helper.temp_root = self.temp_root

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def _prepare_target_skeleton(self, target: pathlib.Path, *, esp_mount: pathlib.Path | None = None) -> None:
        self._helper._prepare_target_skeleton(target, esp_mount=esp_mount)

    def _make_dualboot_config(self, **overrides) -> InstallConfig:
        return self._helper._make_dualboot_config(**overrides)

    def _make_windows_single_disk_topology(self, **kwargs) -> StorageTopology:
        return self._helper._make_windows_single_disk_topology(**kwargs)

    def _make_linux_only_data_topology(self, **kwargs) -> StorageTopology:
        return self._helper._make_linux_only_data_topology(**kwargs)

    def test_scenario_03_partition_path_loop_and_high_nvme(self) -> None:
        self.assertEqual(partition_path("/dev/loop0", 1), "/dev/loop0p1")
        self.assertEqual(partition_path("/dev/loop12", 3), "/dev/loop12p3")
        self.assertEqual(partition_path("/dev/nvme0n1", 12), "/dev/nvme0n1p12")

    def _prepare_valid_verify_target(
        self,
        target: pathlib.Path,
        *,
        root_uuid: str = "root-uuid-1234",
        with_windows: bool = False,
        erase_uefi: bool = False,
        with_bootx64: bool = False,
    ) -> None:
        (target / "boot" / "grub").mkdir(parents=True, exist_ok=True)
        (target / "boot" / "vmlinuz-linux-zen").write_bytes(b"zen")
        grub_cfg = (
            "menuentry 'Mark Linux' {\n"
            f"  linux /boot/vmlinuz-linux-zen root=UUID={root_uuid}\n"
            "  initrd /boot/initramfs-linux-zen.img\n"
            "}\n"
        )
        if with_windows:
            grub_cfg += (
                "menuentry 'Windows Boot Manager' {\n"
                "  chainloader /EFI/Microsoft/Boot/bootmgfw.efi\n"
                "}\n"
            )
        (target / "boot" / "grub" / "grub.cfg").write_text(grub_cfg, encoding="utf-8")
        (target / "etc").mkdir(parents=True, exist_ok=True)
        (target / "etc" / "fstab").write_text(
            f"UUID={root_uuid}\t/\text4\tdefaults,noatime\t0\t1\n",
            encoding="utf-8",
        )
        if erase_uefi:
            (target / "boot" / "EFI" / "MarkLinux").mkdir(parents=True, exist_ok=True)
            (target / "boot" / "EFI" / "MarkLinux" / "grubx64.efi").write_bytes(b"GRUBX64")
            (target / "boot" / "EFI" / "BOOT").mkdir(parents=True, exist_ok=True)
            (target / "boot" / "EFI" / "BOOT" / "BOOTX64.EFI").write_bytes(b"BOOTX64")
        else:
            (target / "boot" / "efi" / "EFI" / "MarkLinux").mkdir(parents=True, exist_ok=True)
            (target / "boot" / "efi" / "EFI" / "MarkLinux" / "grubx64.efi").write_bytes(b"GRUBX64")
            if with_bootx64:
                (target / "boot" / "efi" / "EFI" / "BOOT").mkdir(parents=True, exist_ok=True)
                (target / "boot" / "efi" / "EFI" / "BOOT" / "BOOTX64.EFI").write_bytes(b"ORIG-BOOTX64")
            if with_windows:
                (target / "boot" / "efi" / "EFI" / "Microsoft" / "Boot").mkdir(parents=True, exist_ok=True)
                (target / "boot" / "efi" / "EFI" / "Microsoft" / "Boot" / "bootmgfw.efi").write_bytes(b"ORIG-WIN-MGFW")

    def test_scenario_07_verify_rejects_modified_or_missing_bootmgfw_and_bootx64(self) -> None:
        target = self.temp_root / "verify_win_bootx64"
        esp_mnt = target / "boot" / "efi"
        self._prepare_valid_verify_target(target, with_windows=True, with_bootx64=True)

        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            esp_mountpoint=str(esp_mnt),
        )
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
        )
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: subprocess.CompletedProcess(list(argv), 0, "", "")
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target
        installer._target_root_uuid = "root-uuid-1234"
        with patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo):
            _, plan = installer.preflight_partition_install()
        installer._windows_bootmgfw_sha256 = installer._record_windows_bootmgfw_hash(topo, plan)
        installer._esp_bootx64_sha256 = installer._record_esp_bootx64_hash(topo, plan)
        self.assertIsNotNone(installer._windows_bootmgfw_sha256)
        self.assertIsNotNone(installer._esp_bootx64_sha256)

        # Unmodified passes
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._verify()

        # Tampered BOOTX64.EFI rejected
        bootx64 = esp_mnt / "EFI" / "BOOT" / "BOOTX64.EFI"
        bootx64.write_bytes(b"TAMPERED-BOOTX64")
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            with self.assertRaisesRegex(RuntimeError, "BOOTX64.EFI.*SHA-256 changed"):
                installer._verify()

        # Missing BOOTX64.EFI rejected
        bootx64.unlink()
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            with self.assertRaisesRegex(RuntimeError, "BOOTX64.EFI.*missing"):
                installer._verify()
        bootx64.write_bytes(b"ORIG-BOOTX64")

        # Tampered bootmgfw.efi rejected
        bootmgfw = esp_mnt / "EFI" / "Microsoft" / "Boot" / "bootmgfw.efi"
        bootmgfw.write_bytes(b"TAMPERED-WIN-MGFW")
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            with self.assertRaisesRegex(RuntimeError, "bootmgfw.efi.*SHA-256 changed"):
                installer._verify()

        # Missing bootmgfw.efi rejected
        bootmgfw.unlink()
        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            with self.assertRaisesRegex(RuntimeError, "bootmgfw.efi.*missing"):
                installer._verify()

    def test_scenario_08_preserved_home_userdel_omits_remove_flag(self) -> None:
        # CRITICAL regression: preserved /home (format_home=False) MUST NOT pass --remove to userdel
        target = self.temp_root / "target_preserve_home"
        esp_mnt = target / "boot" / "efi"
        self._prepare_target_skeleton(target, esp_mount=esp_mnt)
        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True,
            with_home_and_swap=True,
            esp_mountpoint=str(esp_mnt),
        )
        config_preserve = self._make_dualboot_config(
            install_mode=InstallMode.MANUAL,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p5",
            format_home=False,
        )
        calls: list[list[str]] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            calls.append(cmd)
            if cmd[0] == "/usr/bin/blkid":
                return subprocess.CompletedProcess(cmd, 0, "uuid-val\n", "")
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        installer = Installer(config_preserve, "secret", runner=runner)
        installer.target_root = target
        with patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo):
            _, plan = installer.preflight_partition_install()

        with patch.object(installer, "chroot_mounts", return_value=nullcontext(target)):
            installer._configure_installed_system(None, partition_install_plan=plan)

        userdel_calls = [c for c in calls if "/usr/bin/userdel" in c]
        self.assertEqual(len(userdel_calls), 1)
        self.assertEqual(userdel_calls[0], ["chroot", str(target), "/usr/bin/userdel", "--force", "mark"])
        self.assertNotIn("--remove", userdel_calls[0])

        # Contrast: when format_home=True, --remove IS passed
        calls.clear()
        config_format_home = self._make_dualboot_config(
            install_mode=InstallMode.MANUAL,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p5",
            format_home=True,
        )
        installer2 = Installer(config_format_home, "secret", runner=runner)
        installer2.target_root = target
        with patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer2, "_inspect_topology", return_value=topo):
            _, plan2 = installer2.preflight_partition_install()
        with patch.object(installer2, "chroot_mounts", return_value=nullcontext(target)):
            installer2._configure_installed_system(None, partition_install_plan=plan2)
        userdel_calls2 = [c for c in calls if "/usr/bin/userdel" in c]
        self.assertEqual(userdel_calls2[0], ["chroot", str(target), "/usr/bin/userdel", "--force", "--remove", "mark"])

    def test_scenario_09_missing_efi_aborts_with_zero_mutating_commands(self) -> None:
        topo = self._make_linux_only_data_topology(with_existing_os_part=True)
        # Strip ESP from disk and efi_partitions
        topo.disks[0].partitions = [p for p in topo.disks[0].partitions if p.os_role != "efi"]
        topo.efi_partitions = []

        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p3",
        )
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = self.temp_root / "no_efi_target"

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo):
            with self.assertRaisesRegex(ValueError, "No valid FAT32 EFI System Partition"):
                installer.run()
        self.assertEqual(calls, [], "Zero mutating commands may run when no EFI partition exists")

    def test_scenario_10_undersized_or_readonly_esp_aborts_before_formatting_root(self) -> None:
        # Case 1: ESP reports < 16 MiB free via fsavail_bytes
        topo_low = self._make_linux_only_data_topology(with_existing_os_part=True)
        topo_low.disks[0].partitions[0].fsavail_bytes = 4 * 1024 * 1024  # 4 MiB < 16 MiB
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p3",
            efi_partition="/dev/nvme0n1p1",
        )
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = self.temp_root / "low_esp_target"

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo_low):
            with self.assertRaisesRegex(InstallError, "insufficient free space"):
                installer.run()
        self.assertFalse(any("mkfs" in c[0] for c in calls), "Must abort before formatting /")

        # Case 2: Mounted ESP returns < 16 MiB free via statvfs
        esp_dir = self.temp_root / "mounted_esp_statvfs"
        esp_dir.mkdir(parents=True)
        topo_svfs = self._make_linux_only_data_topology(with_existing_os_part=True)
        topo_svfs.disks[0].partitions[0].mountpoints = [str(esp_dir)]
        calls.clear()
        fake_stat_low = SimpleNamespace(f_bavail=100, f_frsize=4096, f_bsize=4096, f_flag=0)
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch("install.os.statvfs", return_value=fake_stat_low), \
             patch.object(installer, "_inspect_topology", return_value=topo_svfs):
            with self.assertRaisesRegex(InstallError, "insufficient free space"):
                installer.run()
        self.assertFalse(any("mkfs" in c[0] for c in calls))

        # Case 3: Mounted ESP is read-only (ST_RDONLY)
        calls.clear()
        fake_stat_ro = SimpleNamespace(f_bavail=100000, f_frsize=4096, f_bsize=4096, f_flag=getattr(os, "ST_RDONLY", 1))
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch("install.os.statvfs", return_value=fake_stat_ro), \
             patch.object(installer, "_inspect_topology", return_value=topo_svfs):
            with self.assertRaisesRegex(InstallError, "read-only"):
                installer.run()
        self.assertFalse(any("mkfs" in c[0] for c in calls))

    def test_scenario_11_missing_disk_in_erase_mode_fails_closed_no_sdb_default(self) -> None:
        # --validate-only without --disk must fail closed
        err = io.StringIO()
        with patch("sys.stderr", err), patch("sys.stdout", io.StringIO()):
            rc = installer_main(["--validate-only", "--disk-size-bytes", str(40 * 1024**3)])
        self.assertEqual(rc, 1)
        self.assertNotIn("/dev/sdb", err.getvalue())

        # --dry-run without --disk must fail closed
        err2 = io.StringIO()
        with patch("sys.stdin", io.StringIO("secret\n")), patch("sys.stderr", err2), patch("sys.stdout", io.StringIO()):
            rc2 = installer_main(["--dry-run", "--password-stdin", "--disk-size-bytes", str(40 * 1024**3)])
        self.assertEqual(rc2, 1)
        self.assertIn("--disk", err2.getvalue())

        # --yes with valid token but omitted --disk must fail closed WITHOUT consuming token
        token = self.temp_root / "omit_disk.confirm"
        token.write_text("ERASE\n", encoding="utf-8")
        err3 = io.StringIO()
        with patch("sys.stdin", io.StringIO("secret\n")), patch("sys.stderr", err3):
            rc3 = installer_main(["--yes", "--confirm-file", str(token), "--password-stdin"])
        self.assertEqual(rc3, 1)
        self.assertIn("--disk", err3.getvalue())
        self.assertTrue(token.exists(), "Token must not be consumed when --disk is omitted")

    def test_scenario_11_mounted_devices_normalizes_symlinks_via_realpath(self) -> None:
        config = self._make_dualboot_config(install_mode=InstallMode.ERASE_DISK, disk_path="/dev/nvme0n1")
        installer = Installer(config, "secret")
        real_read = pathlib.Path.read_text

        def fake_read(self_path, *a, **k):
            if str(self_path) == "/proc/mounts":
                return "/dev/disk/by-uuid/ABCD-1234 /boot/efi vfat rw 0 0\n"
            if str(self_path) == "/proc/swaps":
                return "Filename Type Size Used Priority\n/dev/disk/by-partuuid/swap-pu partition 1024 0 -2\n"
            return real_read(self_path, *a, **k)

        def fake_realpath(p):
            return {
                "/dev/disk/by-uuid/ABCD-1234": "/dev/nvme0n1p1",
                "/dev/disk/by-partuuid/swap-pu": "/dev/sda2",
            }.get(p, p)

        with patch.object(pathlib.Path, "read_text", fake_read), \
             patch("install.os.path.realpath", side_effect=fake_realpath):
            mounted = installer.mounted_devices()
        self.assertIn("/dev/nvme0n1p1", mounted)
        self.assertIn("/dev/sda2", mounted)

    def test_scenario_12_device_disappearance_before_format_and_mid_install(self) -> None:
        # 1. Disk disappears between preflight and format -> 0 destructive commands
        topo_ok = self._make_linux_only_data_topology(with_existing_os_part=True)
        topo_gone = StorageTopology(
            firmware_mode="uefi", live_medium_disk="/dev/sdb", disks=[],
            windows_detected=False, windows_boot=None, efi_partitions=[], shrink_guidance="",
        )
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p3",
            efi_partition="/dev/nvme0n1p1",
        )
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = self.temp_root / "vanish_pre_fmt"

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", side_effect=[topo_ok, topo_gone]):
            with self.assertRaisesRegex(RuntimeError, "Device disappeared"):
                installer.run()
        self.assertFalse(any("mkfs" in c[0] or c[0] == "sgdisk" for c in calls))

        # 2. Disk disappears after sgdisk in unallocated mode -> fails cleanly and runs cleanup
        topo_unalloc = self._make_linux_only_data_topology(with_existing_os_part=False)
        config_u = self._make_dualboot_config(
            install_mode=InstallMode.UNALLOCATED,
            disk_path="/dev/nvme0n1",
            efi_partition="/dev/nvme0n1p1",
        )
        calls.clear()
        installer_u = Installer(config_u, "secret", runner=runner)
        installer_u.target_root = self.temp_root / "vanish_post_sgdisk"
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer_u, "_inspect_topology", side_effect=[topo_unalloc, topo_unalloc, topo_gone]):
            with self.assertRaisesRegex(InstallError, "disappeared after partitioning"):
                installer_u.run()
        self.assertTrue(any(c == ["/usr/bin/sync"] for c in calls), "_cleanup_mounts must run in finally")

        # 3. Device disappears mid-copy (_copy_rootfs fails) -> unmounts efi, home, root, swapoff
        topo_mid = self._make_windows_single_disk_topology(
            with_existing_linux=True, with_home_and_swap=True,
        )
        config_m = self._make_dualboot_config(
            install_mode=InstallMode.MANUAL,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p5",
            format_home=False,
            swap_partition="/dev/nvme0n1p6",
        )
        calls.clear()
        target_m = self.temp_root / "vanish_mid_copy"
        target_m.mkdir(parents=True)
        installer_m = Installer(config_m, "secret", runner=runner)
        installer_m.target_root = target_m
        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer_m, "_inspect_topology", return_value=topo_mid), \
             patch.object(installer_m, "_copy_rootfs", side_effect=RuntimeError("I/O error: device disappeared")):
            with self.assertRaisesRegex(RuntimeError, "device disappeared"):
                installer_m.run()
        self.assertIn(["swapoff", "/dev/nvme0n1p6"], calls)
        self.assertIn(["/usr/sbin/umount", str(target_m / "boot/efi")], calls)
        self.assertIn(["/usr/sbin/umount", str(target_m / "home")], calls)
        self.assertIn(["/usr/sbin/umount", str(target_m)], calls)

    def test_scenario_13_cancellation_sigterm_and_sigint_cleanup_and_exit_codes(self) -> None:
        target = self.temp_root / "cancel_target"
        target.mkdir(parents=True)
        token = self.temp_root / "cancel.confirm"
        token.write_text("INSTALL\n", encoding="utf-8")

        topo = self._make_windows_single_disk_topology(
            with_existing_linux=True, with_home_and_swap=True,
        )
        config = self._make_dualboot_config(
            install_mode=InstallMode.MANUAL,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p4",
            efi_partition="/dev/nvme0n1p1",
            home_partition="/dev/nvme0n1p5",
            format_home=False,
            swap_partition="/dev/nvme0n1p6",
        )
        calls: list[list[str]] = []
        runner = Mock()
        runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]

        orig_sigterm = signal.getsignal(signal.SIGTERM)
        orig_sigint = signal.getsignal(signal.SIGINT)

        installer = Installer(config, "secret", runner=runner, confirm_file=token)
        installer.target_root = target

        def trigger_sigterm_during_copy():
            os.kill(os.getpid(), signal.SIGTERM)

        with patch("install.os.geteuid", return_value=0), \
             patch("install.shutil.which", return_value="/usr/bin/fake"), \
             patch.object(installer, "_inspect_topology", return_value=topo), \
             patch.object(installer, "_copy_rootfs", side_effect=trigger_sigterm_during_copy):
            with self.assertRaises(InstallCancelledError) as ctx:
                installer.run()

        self.assertEqual(ctx.exception.signum, signal.SIGTERM)
        self.assertTrue(installer._cancelled)
        # Signal handlers restored
        self.assertEqual(signal.getsignal(signal.SIGTERM), orig_sigterm)
        self.assertEqual(signal.getsignal(signal.SIGINT), orig_sigint)
        # Cleanup ran: swapoff, efi, home, root unmounted, token deleted
        self.assertIn(["swapoff", "/dev/nvme0n1p6"], calls)
        self.assertIn(["/usr/sbin/umount", str(target / "boot/efi")], calls)
        self.assertIn(["/usr/sbin/umount", str(target / "home")], calls)
        self.assertIn(["/usr/sbin/umount", str(target)], calls)
        self.assertFalse(token.exists(), "Confirmation token must be cleaned up on cancellation")
        runner.terminate_active_process.assert_called()

        # Verify CLI exit codes: 130 for SIGINT, 143 for SIGTERM
        for sig, expected_rc in ((signal.SIGINT, 130), (signal.SIGTERM, 143)):
            tok = self.temp_root / f"sig_{expected_rc}.confirm"
            tok.write_text("ERASE\n", encoding="utf-8")
            with patch("install.Installer") as mock_cls:
                mock_cls.return_value.run.side_effect = InstallCancelledError("cancelled", signum=sig)
                with patch("sys.stdin", io.StringIO("secret\n")), patch("sys.stderr", io.StringIO()):
                    rc = installer_main([
                        "--disk", "/dev/vda", "--disk-size-bytes", str(40 * 1024**3),
                        "--yes", "--confirm-file", str(tok), "--password-stdin",
                    ])
            self.assertEqual(rc, expected_rc)

    def test_scenario_14_concurrent_flock_rejection_and_dry_run_skip(self) -> None:
        lock_file = self.temp_root / "installer.lock"
        # Hold exclusive flock from "another instance"
        fd = os.open(lock_file, os.O_CREAT | os.O_RDWR, 0o600)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

            config = self._make_dualboot_config(
                install_mode=InstallMode.EXISTING_PARTITION,
                disk_path="/dev/nvme0n1",
                root_partition="/dev/nvme0n1p3",
            )
            calls: list[list[str]] = []
            runner = Mock()
            runner.run.side_effect = lambda argv, **kw: (calls.append(list(argv)), subprocess.CompletedProcess(list(argv), 0, "", ""))[1]
            installer = Installer(config, "secret", runner=runner)

            with patch.dict(os.environ, {"MARK_INSTALL_LOCK_FILE": str(lock_file)}), \
                 patch("install.os.geteuid", return_value=0):
                with self.assertRaisesRegex(InstallError, "Another Mark Linux installer instance is already running"):
                    installer.run()
            self.assertEqual(calls, [])

            # --validate-only and --dry-run MUST NOT be blocked by the lock
            with patch.dict(os.environ, {"MARK_INSTALL_LOCK_FILE": str(lock_file)}), \
                 patch("sys.stdout", io.StringIO()), patch("sys.stderr", io.StringIO()):
                rc_val = installer_main([
                    "--validate-only", "--disk", "/dev/vda", "--disk-size-bytes", str(40 * 1024**3),
                ])
                with patch("sys.stdin", io.StringIO("secret\n")):
                    rc_dry = installer_main([
                        "--dry-run", "--password-stdin", "--disk", "/dev/vda", "--disk-size-bytes", str(40 * 1024**3),
                    ])
            self.assertEqual(rc_val, 0)
            self.assertEqual(rc_dry, 0)
        finally:
            fcntl.flock(fd, fcntl.LOCK_UN)
            os.close(fd)

    def test_scenario_14_stale_mount_cleanup_on_restart_and_busy_fail_closed(self) -> None:
        target = self.temp_root / "stale_target"
        target.mkdir(parents=True)
        tstr = str(target)

        # Case 1: Stale mounts cleaned in reverse depth order, then clean re-run succeeds
        stale_state = {
            "mounts": [
                ("/dev/nvme0n1p3", tstr, "ext4"),
                ("/dev/nvme0n1p1", f"{tstr}/boot/efi", "vfat"),
                ("/dev/nvme0n1p2", f"{tstr}/home", "ext4"),
                ("devtmpfs", f"{tstr}/dev", "devtmpfs"),
                ("efivarfs", f"{tstr}/sys/firmware/efi/efivars", "efivarfs"),
            ]
        }
        umount_order: list[str] = []
        runner = Mock()

        def fake_run(argv, **kw):
            cmd = list(argv)
            if cmd[0] == "/usr/sbin/umount":
                umount_order.append(cmd[1])
                stale_state["mounts"] = [m for m in stale_state["mounts"] if m[1] != cmd[1]]
            return subprocess.CompletedProcess(cmd, 0, "", "")

        runner.run.side_effect = fake_run
        config = self._make_dualboot_config(
            install_mode=InstallMode.EXISTING_PARTITION,
            disk_path="/dev/nvme0n1",
            root_partition="/dev/nvme0n1p3",
        )
        installer = Installer(config, "secret", runner=runner)
        installer.target_root = target

        with patch.object(installer, "_read_proc_mounts", side_effect=lambda: list(stale_state["mounts"])), \
             patch.object(installer, "_read_proc_swaps", return_value=[]):
            installer._recover_stale_target_mounts()

        # Deepest mountpoint unmounted first; target root unmounted last
        self.assertEqual(umount_order[0], f"{tstr}/sys/firmware/efi/efivars")
        self.assertEqual(umount_order[-1], tstr)
        self.assertEqual(len(umount_order), 5)

        # Case 2: Busy stale mount remains after umount -> fails closed BEFORE any disk ops
        busy_mounts = [("/dev/nvme0n1p3", tstr, "ext4")]
        calls_busy: list[list[str]] = []
        runner_busy = Mock()
        runner_busy.run.side_effect = lambda argv, **kw: (calls_busy.append(list(argv)), subprocess.CompletedProcess(list(argv), 1, "", "target is busy"))[1]
        installer_busy = Installer(config, "secret", runner=runner_busy)
        installer_busy.target_root = target

        with patch("install.os.geteuid", return_value=0), \
             patch.object(installer_busy, "_read_proc_mounts", return_value=busy_mounts), \
             patch.object(installer_busy, "_read_proc_swaps", return_value=[]):
            with self.assertRaisesRegex(InstallError, "active/busy stale mount"):
                installer_busy.run()
        self.assertFalse(any("mkfs" in c[0] or c[0] == "sgdisk" for c in calls_busy))

    def test_scenario_14_command_runner_log_fallback_on_permission_error(self) -> None:
        runner = CommandRunner()
        runner.log_path = self.temp_root / "primary.log"
        runner.fallback_log_path = self.temp_root / "fallback.log"
        real_open = os.open

        def fake_open(path, flags, mode=0o777):
            if pathlib.Path(path) == runner.log_path:
                raise PermissionError("Permission denied")
            return real_open(path, flags, mode)

        with patch("install.os.open", side_effect=fake_open):
            runner.log("fallback test line")
        self.assertTrue(runner.fallback_log_path.is_file())
        self.assertIn("fallback test line", runner.fallback_log_path.read_text(encoding="utf-8"))

    def test_scenario_15_verify_negative_bootloader_and_fstab_checks(self) -> None:
        base_config = self._make_dualboot_config(
            install_mode=InstallMode.ERASE_DISK,
            disk_path="/dev/vda",
            disk_size_bytes=40 * 1024**3,
        )

        # 1. grub-script-check syntax error fails _verify()
        t_syntax = self.temp_root / "verify_syntax"
        self._prepare_valid_verify_target(t_syntax, erase_uefi=True)
        (t_syntax / "usr" / "bin").mkdir(parents=True, exist_ok=True)
        (t_syntax / "usr" / "bin" / "grub-script-check").write_text("#!/bin/sh\n", encoding="utf-8")
        runner_syn = Mock()
        runner_syn.run.side_effect = lambda argv, **kw: subprocess.CompletedProcess(
            list(argv), 1 if "/usr/bin/grub-script-check" in argv else 0, "", "syntax error"
        )
        inst_syn = Installer(base_config, "secret", runner=runner_syn)
        inst_syn.target_root = t_syntax
        inst_syn._target_root_uuid = "root-uuid-1234"
        with patch.object(inst_syn, "chroot_mounts", return_value=nullcontext(t_syntax)), \
             patch("install.Path.is_dir", return_value=True):
            with self.assertRaisesRegex(RuntimeError, "grub-script-check"):
                inst_syn._verify()

        # 2. Missing Mark Linux menuentry / vmlinuz / initramfs / mismatched root UUID
        bad_grub_cases = [
            ("missing_menuentry", "linux /boot/vmlinuz-linux-zen root=UUID=root-uuid-1234\ninitrd /boot/initramfs-linux-zen.img\n", "Mark Linux menuentry"),
            ("missing_vmlinuz", "menuentry 'Mark Linux' {\n  root=UUID=root-uuid-1234\n  initrd /boot/initramfs-linux-zen.img\n}\n", "vmlinuz-"),
            ("missing_initramfs", "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=root-uuid-1234\n}\n", "initramfs-"),
            ("wrong_root_uuid", "menuentry 'Mark Linux' {\n  linux /boot/vmlinuz-linux-zen root=UUID=WRONG-UUID\n  initrd /boot/initramfs-linux-zen.img\n}\n", "root=UUID=root-uuid-1234"),
        ]
        ok_runner = Mock()
        ok_runner.run.side_effect = lambda argv, **kw: subprocess.CompletedProcess(list(argv), 0, "", "")
        for name, bad_cfg, expected_err in bad_grub_cases:
            with self.subTest(case=name):
                t = self.temp_root / f"verify_{name}"
                self._prepare_valid_verify_target(t, erase_uefi=True)
                (t / "boot" / "grub" / "grub.cfg").write_text(bad_cfg, encoding="utf-8")
                inst = Installer(base_config, "secret", runner=ok_runner)
                inst.target_root = t
                inst._target_root_uuid = "root-uuid-1234"
                with patch.object(inst, "chroot_mounts", return_value=nullcontext(t)):
                    with self.assertRaisesRegex(RuntimeError, expected_err):
                        inst._verify()

        # 3. Missing/mismatched /etc/fstab root UUID
        t_fstab = self.temp_root / "verify_bad_fstab"
        self._prepare_valid_verify_target(t_fstab, erase_uefi=True)
        (t_fstab / "etc" / "fstab").write_text("UUID=WRONG-UUID\t/\text4\tdefaults\t0\t1\n", encoding="utf-8")
        inst_fs = Installer(base_config, "secret", runner=ok_runner)
        inst_fs.target_root = t_fstab
        inst_fs._target_root_uuid = "root-uuid-1234"
        with patch.object(inst_fs, "chroot_mounts", return_value=nullcontext(t_fstab)):
            with self.assertRaisesRegex(RuntimeError, "fstab.*root-uuid-1234"):
                inst_fs._verify()

        # 4. erase_disk UEFI mode: missing grubx64.efi and missing BOOTX64.EFI fail
        t_uefi = self.temp_root / "verify_erase_uefi"
        self._prepare_valid_verify_target(t_uefi, erase_uefi=True)
        inst_uefi = Installer(base_config, "secret", runner=ok_runner)
        inst_uefi.target_root = t_uefi
        inst_uefi._target_root_uuid = "root-uuid-1234"
        real_is_dir = pathlib.Path.is_dir
        efi_dir_patch = patch.object(
            pathlib.Path,
            "is_dir",
            lambda p: True if str(p) == "/sys/firmware/efi" else real_is_dir(p),
        )
        with efi_dir_patch, patch.object(inst_uefi, "chroot_mounts", return_value=nullcontext(t_uefi)):
            # Both present -> passes
            inst_uefi._verify()
            # Missing BOOTX64.EFI -> fails
            (t_uefi / "boot" / "EFI" / "BOOT" / "BOOTX64.EFI").unlink()
            with self.assertRaisesRegex(RuntimeError, "BOOTX64.EFI"):
                inst_uefi._verify()
            # Missing grubx64.efi -> fails
            (t_uefi / "boot" / "EFI" / "MarkLinux" / "grubx64.efi").unlink()
            with self.assertRaisesRegex(RuntimeError, "grubx64.efi"):
                inst_uefi._verify()

    def test_scenario_15_multi_kernel_mkinitcpio_presets_and_no_nvram_warning(self) -> None:
        # Multi-kernel preset generation creates BOTH linux.preset and linux-zen.preset
        config = self._make_dualboot_config(
            install_mode=InstallMode.ERASE_DISK,
            disk_path="/dev/vda",
            disk_size_bytes=40 * 1024**3,
        )
        target = self.temp_root / "multi_kernel_presets"
        (target / "boot").mkdir(parents=True)
        (target / "boot" / "vmlinuz-linux").write_bytes(b"linux-kernel")
        (target / "boot" / "vmlinuz-linux-zen").write_bytes(b"zen-kernel")
        m1 = target / "usr" / "lib" / "modules" / "6.9.1-arch1-1"
        m2 = target / "usr" / "lib" / "modules" / "7.3.9-zen1-1-zen"
        m1.mkdir(parents=True)
        m2.mkdir(parents=True)
        (m1 / "pkgbase").write_text("linux\n", encoding="utf-8")
        (m2 / "pkgbase").write_text("linux-zen\n", encoding="utf-8")

        installer = Installer(config, "secret")
        installer.target_root = target
        installer._ensure_mkinitcpio_presets()

        p_linux = target / "etc" / "mkinitcpio.d" / "linux.preset"
        p_zen = target / "etc" / "mkinitcpio.d" / "linux-zen.preset"
        self.assertTrue(p_linux.is_file())
        self.assertTrue(p_zen.is_file())
        self.assertIn('ALL_kver="/boot/vmlinuz-linux"', p_linux.read_text(encoding="utf-8"))
        self.assertIn('default_image="/boot/initramfs-linux.img"', p_linux.read_text(encoding="utf-8"))
        self.assertIn('ALL_kver="/boot/vmlinuz-linux-zen"', p_zen.read_text(encoding="utf-8"))
        self.assertIn('default_image="/boot/initramfs-linux-zen.img"', p_zen.read_text(encoding="utf-8"))

        # --no-nvram fallback emits clear WARNING in both log and progress callback
        progress_messages: list[str] = []
        log_messages: list[str] = []
        runner = Mock()
        runner.log.side_effect = lambda msg: log_messages.append(msg)

        def fail_nvram(argv, **kw):
            if "/usr/bin/grub-install" in argv and "--target=x86_64-efi" in argv and "--no-nvram" not in argv:
                raise InstallError("efibootmgr: EFI variables not supported")
            return subprocess.CompletedProcess(list(argv), 0, "", "")

        runner.run.side_effect = fail_nvram
        inst_nv = Installer(
            config,
            "secret",
            progress=lambda msg, pct=None: progress_messages.append(msg),
            runner=runner,
        )
        inst_nv.target_root = target
        with patch.object(inst_nv, "chroot_mounts", return_value=nullcontext(target)), \
             patch("install.Path.is_dir", return_value=True):
            inst_nv._install_bootloader()

        self.assertTrue(any("WARNING" in m and "--no-nvram" in m for m in log_messages))
        self.assertTrue(any("WARNING" in m and "--no-nvram" in m for m in progress_messages))

    def test_scenario_13_cross_uid_cancel_file_aborts_and_cleans_up(self) -> None:
        config = self._make_dualboot_config()
        cancel_file = self.temp_root / "cross-uid.cancel"
        confirm_file = self.temp_root / "cross-uid.confirm"
        confirm_file.write_text("INSTALL\n", encoding="utf-8")
        cancel_file.write_text("CANCEL\n", encoding="utf-8")

        runner = Mock()
        runner.run.return_value = subprocess.CompletedProcess([], 0, "", "")
        installer = Installer(
            config,
            "secret",
            runner=runner,
            confirm_file=confirm_file,
            cancel_file=cancel_file,
            lock_file=self.temp_root / "cancel-file.lock",
        )
        with patch("install.os.geteuid", return_value=0):
            with self.assertRaises(InstallCancelledError) as ctx:
                installer.run()
        self.assertEqual(ctx.exception.signum, signal.SIGTERM)
        self.assertFalse(confirm_file.exists())
        self.assertFalse(cancel_file.exists())
        # Zero mutating commands executed when cancelled before preflight
        runner.run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
