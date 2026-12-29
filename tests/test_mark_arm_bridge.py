"""Unit tests for os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge."""

from __future__ import annotations

import configparser
import importlib.util
from importlib.machinery import SourceFileLoader
import io
import json
import os
import stat
import struct
import sys
import tempfile
import unittest
import unittest.mock
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT_PATH = (
    ROOT
    / "os"
    / "arch-base"
    / "profiles"
    / "desktop"
    / "airootfs"
    / "usr"
    / "local"
    / "bin"
    / "mark-arm-bridge"
)

sys.dont_write_bytecode = True
LOADER = SourceFileLoader("mark_arm_bridge", str(SCRIPT_PATH))
SPEC = importlib.util.spec_from_loader("mark_arm_bridge", LOADER)
assert SPEC and SPEC.loader
arm_mod = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = arm_mod
SPEC.loader.exec_module(arm_mod)


def _make_elf_bytes(ei_class: int, e_machine: int, e_type: int = 3, payload: bytes = b"") -> bytes:
    """Build a minimal valid little-endian ELF header (>= 64 bytes) for testing."""
    ident = bytes([0x7F, ord("E"), ord("L"), ord("F"), ei_class, 1, 1, 0]) + (b"\x00" * 8)
    hdr = ident + struct.pack("<HHI", e_type, e_machine, 1)
    hdr = hdr.ljust(64, b"\x00")
    return hdr + payload


def _build_synthetic_houdini_zip(
    zip_path: Path,
    *,
    root_prefix: str = "vendor_intel_proprietary_houdini-test/prebuilts/",
    include_vendor_rc_bug: bool = True,
    include_expire_symbol: bool = True,
    corrupt_arm64_so_arch: bool = False,
) -> tuple[str, str]:
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        rc_body = (
            "on early-init\n"
            "    mount binfmt_misc binfmt_misc /proc/sys/fs/binfmt_misc\n\n"
            "on property:ro.enable.native.bridge.exec=1\n"
            "    copy /vendor/etc/binfmt_misc/arm_exe /proc/sys/fs/binfmt_misc/register\n"
            "    copy /vendor/etc/binfmt_misc/arm_dyn /proc/sys/fs/binfmt_misc/register\n\n"
            "on property:ro.enable.native.bridge.exec64=1\n"
            "    copy /vendor/etc/binfmt_misc/arm64_exe /proc/sys/fs/binfmt_misc/register\n"
            "    copy /vendor/etc/binfmt_misc/arm64_dyn /proc/sys/fs/binfmt_misc/register\n"
            if include_vendor_rc_bug
            else "on property:ro.enable.native.bridge.exec=1\n"
            "    copy /system/etc/binfmt_misc/arm_exe /proc/sys/fs/binfmt_misc/register\n"
            "on property:ro.enable.native.bridge.exec64=1\n"
            "    copy /system/etc/binfmt_misc/arm64_exe /proc/sys/fs/binfmt_misc/register\n"
        )
        expire_blob = b"\x00ibt_get_expire_date\x00expire_date\x00" if include_expire_symbol else b""
        arm64_so = _make_elf_bytes(2, 40 if corrupt_arm64_so_arch else 62, payload=expire_blob)
        files = {
            f"{root_prefix}bin/houdini": _make_elf_bytes(1, 3),
            f"{root_prefix}bin/houdini64": _make_elf_bytes(2, 62),
            f"{root_prefix}etc/init/houdini.rc": rc_body.encode("utf-8"),
            f"{root_prefix}etc/binfmt_misc/arm_exe": (
                b":arm_exe:M::\\x7f\\x45\\x4c\\x46\\x01\\x01\\x01\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x02\\x00\\x28::/system/bin/houdini:P\n"
            ),
            f"{root_prefix}etc/binfmt_misc/arm_dyn": (
                b":arm_dyn:M::\\x7f\\x45\\x4c\\x46\\x01\\x01\\x01\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x03\\x00\\x28::/system/bin/houdini:P\n"
            ),
            f"{root_prefix}etc/binfmt_misc/arm64_exe": (
                b":arm64_exe:M::\\x7f\\x45\\x4c\\x46\\x02\\x01\\x01\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x02\\x00\\xb7::/system/bin/houdini64:P\n"
            ),
            f"{root_prefix}etc/binfmt_misc/arm64_dyn": (
                b":arm64_dyn:M::\\x7f\\x45\\x4c\\x46\\x02\\x01\\x01\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x00\\x03\\x00\\xb7::/system/bin/houdini64:P\n"
            ),
            f"{root_prefix}lib/libhoudini.so": _make_elf_bytes(1, 3, payload=expire_blob),
            f"{root_prefix}lib/arm/libc.so": _make_elf_bytes(1, 40),
            f"{root_prefix}lib/arm/libtcb.so": _make_elf_bytes(1, 3),
            f"{root_prefix}lib/arm/cpuinfo": b"Processor\t: ARMv8 processor rev 1\n",
            f"{root_prefix}lib64/libhoudini.so": arm64_so,
            f"{root_prefix}lib64/arm64/libc.so": _make_elf_bytes(2, 183),
            f"{root_prefix}lib64/arm64/libtcb.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/arm64/cpuinfo": b"Processor\t: ARMv8 processor rev 1\n",
        }
        for name, data in files.items():
            zf.writestr(name, data)
    return arm_mod.compute_digests(zip_path)


def _build_synthetic_teto_zip(
    zip_path: Path,
    *,
    root_prefix: str = "teto-a13/system/",
    bad_linker_cfg: bool = False,
) -> tuple[str, str]:
    ld_cfg = (
        b"dir.system = /system\n[system]\nnamespace.default.visible = true\n"
        if bad_linker_cfg
        else b"dir.system = /system\n[system]\nnamespace.default.search.paths = /system/${LIB}/arm64\n"
    )
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        files = {
            f"{root_prefix}lib64/libberberis_arm64.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/libberberis_arm64_real.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/libberberis_exec_region.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/libberberis_proxy_libc.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/libcxx.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/libvk2.so": _make_elf_bytes(2, 62),
            f"{root_prefix}lib64/arm64/libc.so": _make_elf_bytes(2, 183),
            f"{root_prefix}bin/arm64/linker64": _make_elf_bytes(2, 183),
            f"{root_prefix}bin/arm64/app_process64": _make_elf_bytes(2, 183),
            f"{root_prefix}etc/ld.config.arm64.txt": ld_cfg,
            "teto-a13/README.md": b"Teto A13\n",
        }
        for name, data in files.items():
            zf.writestr(name, data)
    return arm_mod.compute_digests(zip_path)


def _add_zip_symlink(zf: zipfile.ZipFile, arcname: str, target: str) -> None:
    info = zipfile.ZipInfo(arcname)
    info.create_system = 3  # Unix
    info.external_attr = (stat.S_IFLNK | 0o777) << 16
    zf.writestr(info, target)


def _build_synthetic_libndk_zip(
    zip_path: Path,
    *,
    root_prefix: str = "libndk_translation-master/prebuilts/",
    include_resetprop_bug: bool = True,
    include_safe_symlink: bool = False,
) -> tuple[str, str]:
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        files = {
            f"{root_prefix}bin/arm/arm_helper": b"#!/bin/sh\necho arm\n",
            f"{root_prefix}bin/arm64/arm64_helper": b"#!/bin/sh\necho arm64\n",
            f"{root_prefix}bin/ndk_translation_program_runner_binfmt_misc": b"\x7fELF-runner-arm32",
            f"{root_prefix}bin/ndk_translation_program_runner_binfmt_misc_arm64": b"\x7fELF-runner-arm64",
            f"{root_prefix}etc/binfmt_misc/arm_exe": b":arm_exe:M::\\x7fELF::/system/bin/ndk_translation_program_runner_binfmt_misc:\n",
            f"{root_prefix}etc/ld.config.arm.txt": b"dir.system = /system/lib/arm\n",
            f"{root_prefix}etc/ld.config.arm64.txt": b"dir.system = /system/lib64/arm64\n",
            f"{root_prefix}etc/init/ndk_translation.rc": b"on boot\n",
            f"{root_prefix}lib/libndk_translation.so": b"\x7fELF-libndk-arm32",
            f"{root_prefix}lib/arm/libc.so": b"\x7fELF-arm32-libc",
            f"{root_prefix}lib64/libndk_translation.so": b"\x7fELF-libndk-arm64",
            f"{root_prefix}lib64/arm64/libc.so": b"\x7fELF-arm64-libc",
        }
        if include_resetprop_bug:
            files[f"{root_prefix}etc/init/resetprop.rc"] = (
                b"exec /system/bin/sh /system/bin/resetprop.sh"
            )
            files[f"{root_prefix}etc/resetprop.sh"] = b"#!/system/bin/sh\n"
        for name, data in files.items():
            zf.writestr(name, data)
        if include_safe_symlink:
            _add_zip_symlink(
                zf,
                f"{root_prefix}lib/arm/libndk_alias.so",
                "../libndk_translation.so",
            )
    return arm_mod.compute_digests(zip_path)


class MarkArmBridgeTests(unittest.TestCase):
    def test_status_reports_missing_bridge_and_tracks_abis_independently(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            wd = Path(tmp) / "waydroid"
            wd.mkdir()
            (wd / "waydroid_base.prop").write_text(
                "ro.build.version.release=13\nro.product.cpu.abilist=x86_64,x86,arm64-v8a\n",
                encoding="utf-8",
            )
            st = arm_mod.build_status(wd)
            self.assertEqual(st["android_version"], "13")
            self.assertTrue(st["compatible_with_libndk"])
            self.assertTrue(st["abis"]["arm64-v8a"])
            self.assertFalse(st["abis"]["armeabi-v7a"])
            self.assertFalse(st["abis"]["armeabi"])
            self.assertFalse(st["arm32_ready"])
            self.assertFalse(st["arm64_ready"])
            self.assertFalse(st["installed"])
            self.assertTrue(any("ro.dalvik.vm.native.bridge" in i for i in st["issues"]))

    def test_install_syncs_cfg_and_base_prop_fixes_resetprop_and_rolls_back_both(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            orig_cfg = "[waydroid]\nsystem_ota = lineage-20\n\n[properties]\nfoo = bar\n"
            orig_base_prop = "ro.build.version.release=13\nro.hardware.egl=mesa\n"
            (wd / "waydroid.cfg").write_text(orig_cfg, encoding="utf-8")
            (wd / "waydroid_base.prop").write_text(orig_base_prop, encoding="utf-8")

            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp, include_resetprop_bug=True)

            # Without --yes, CLI refuses mutation.
            self.assertEqual(
                arm_mod.main(["install-from-zip", "--waydroid-dir", str(wd), "--zip", str(zp)]),
                2,
            )

            # With --allow-custom-hash + matching SHA-256, explicit legacy libndk install succeeds.
            res = arm_mod.install_from_zip(
                waydroid_dir=wd,
                zip_path=zp,
                android_version="13",
                expected_sha256=sha_hex,
                backup_dir=bak,
                staging_parent=stage,
                allow_custom_hash=True,
                run_upgrade=False,
                backend="libndk",
            )
            self.assertEqual(res["status"], "INSTALLED")

            rc_text = (wd / "overlay/system/etc/init/resetprop.rc").read_text(encoding="utf-8")
            self.assertIn("/system/etc/resetprop.sh", rc_text)
            self.assertNotIn("/system/bin/resetprop.sh", rc_text)
            self.assertTrue(rc_text.endswith("\n"))

            # Verify mount_overlays = True and all LIBNDK_PROPS written to both waydroid.cfg & waydroid_base.prop.
            cfg = configparser.ConfigParser(interpolation=None)
            cfg.optionxform = str  # type: ignore[assignment]
            cfg.read(wd / "waydroid.cfg", encoding="utf-8")
            self.assertEqual(cfg.get("waydroid", "mount_overlays"), "True")
            self.assertEqual(cfg.get("properties", "ro.enable.native.bridge.exec64"), "1")
            self.assertEqual(cfg.get("properties", "persist.sys.nativebridge"), "1")

            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_props.get("ro.hardware.egl"), "mesa")
            for k, v in arm_mod.LIBNDK_PROPS.items():
                self.assertEqual(base_props.get(k), v, f"waydroid_base.prop missing/mismatch for {k}")

            # Verify safe permissions (no 0777) when filesystem supports Unix modes.
            bin_file = wd / "overlay/system/bin/ndk_translation_program_runner_binfmt_misc"
            resetprop_sh = wd / "overlay/system/etc/resetprop.sh"
            lib_file = wd / "overlay/system/lib/libndk_translation.so"
            if os.name == "posix" and not str(root).startswith("/mnt/"):
                self.assertEqual(stat.S_IMODE((wd / "overlay").stat().st_mode), 0o755)
                self.assertEqual(stat.S_IMODE((wd / "overlay/system").stat().st_mode), 0o755)
                self.assertEqual(stat.S_IMODE(bin_file.stat().st_mode), 0o755)
                self.assertEqual(stat.S_IMODE(resetprop_sh.stat().st_mode), 0o755)
                self.assertEqual(stat.S_IMODE(lib_file.stat().st_mode), 0o644)

            st_after = arm_mod.build_status(wd, "13")
            self.assertTrue(st_after["installed"])
            self.assertTrue(st_after["arm32_ready"])
            self.assertTrue(st_after["arm64_ready"])
            self.assertTrue(st_after["mount_overlays"])
            self.assertTrue(st_after["waydroid_base_prop_synced"])
            self.assertEqual(st_after["config_drift_keys"], [])
            self.assertTrue(st_after["abis"]["arm64-v8a"])
            self.assertTrue(st_after["abis"]["armeabi-v7a"])
            self.assertTrue(st_after["abis"]["armeabi"])

            # Verify rollback restores BOTH waydroid.cfg AND waydroid_base.prop and removes overlay files.
            rb = arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertEqual(rb["status"], "ROLLED_BACK")
            self.assertGreater(rb["files_removed"], 0)
            self.assertFalse(bin_file.exists())
            self.assertEqual((wd / "waydroid.cfg").read_text(encoding="utf-8"), orig_cfg)
            self.assertEqual((wd / "waydroid_base.prop").read_text(encoding="utf-8"), orig_base_prop)

    def test_rollback_without_backups_strips_libndk_props_from_both_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\ncustom.keep=yes\n", encoding="utf-8")
            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp)
            arm_mod.install_from_zip(
                wd, zp, "13", sha_hex, bak, stage,
                allow_custom_hash=True, safe_translator_mode=True, run_upgrade=False,
                backend="libndk",
            )
            # Delete backup copies to verify key-stripping fallback.
            (bak / "waydroid.cfg.bak").unlink()
            (bak / "waydroid_base.prop.bak").unlink()

            rb = arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertEqual(rb["status"], "ROLLED_BACK")
            base_after = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_after.get("custom.keep"), "yes")
            self.assertNotIn("ro.dalvik.vm.native.bridge", base_after)
            self.assertNotIn("ndk_translation.mode", base_after)
            self.assertEqual(base_after.get("ro.product.cpu.abilist"), "x86_64,x86")
            self.assertEqual(base_after.get("ro.product.cpu.abilist32"), "x86")
            self.assertEqual(base_after.get("ro.product.cpu.abilist64"), "x86_64")
            self.assertEqual(base_after.get("ro.odm.product.cpu.abilist"), "x86_64,x86")
            self.assertEqual(base_after.get("ro.odm.product.cpu.abilist32"), "x86")
            self.assertEqual(base_after.get("ro.odm.product.cpu.abilist64"), "x86_64")
            _, cfg_props = arm_mod.read_waydroid_cfg(wd)
            self.assertNotIn("ro.dalvik.vm.native.bridge", cfg_props)
            self.assertNotIn("ndk_translation.mode", cfg_props)
            self.assertEqual(cfg_props.get("ro.product.cpu.abilist"), "x86_64,x86")
            self.assertEqual(cfg_props.get("ro.odm.product.cpu.abilist"), "x86_64,x86")

    def test_detects_waydroid_base_prop_drift_and_mount_overlays_false(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp)
            arm_mod.install_from_zip(wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk")

            # Corrupt waydroid_base.prop by stripping ro.dalvik.vm.native.bridge -> drift detected!
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")
            st_drift = arm_mod.build_status(wd, "13")
            self.assertFalse(st_drift["waydroid_base_prop_synced"])
            self.assertFalse(st_drift["arm32_ready"])
            self.assertFalse(st_drift["arm64_ready"])
            self.assertFalse(st_drift["installed"])
            self.assertIn("ro.dalvik.vm.native.bridge", st_drift["config_drift_keys"])
            self.assertTrue(any("Config drift" in i for i in st_drift["issues"]))

            # Restore base prop, then flip mount_overlays = False -> not ready!
            arm_mod.install_from_zip(wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk")
            cfg_text = (wd / "waydroid.cfg").read_text(encoding="utf-8").replace(
                "mount_overlays = True", "mount_overlays = False"
            )
            (wd / "waydroid.cfg").write_text(cfg_text, encoding="utf-8")
            st_no_overlay = arm_mod.build_status(wd, "13")
            self.assertFalse(st_no_overlay["mount_overlays"])
            self.assertFalse(st_no_overlay["arm32_ready"])
            self.assertFalse(st_no_overlay["arm64_ready"])
            self.assertFalse(st_no_overlay["installed"])
            self.assertTrue(any("mount_overlays" in i for i in st_no_overlay["issues"]))

    def test_safe_internal_relative_symlink_allowed_and_escaping_or_absolute_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")

            # Safe internal relative symlink succeeds and is recreated via os.symlink.
            safe_zip = root / "safe_sym.zip"
            _, sha_hex = _build_synthetic_libndk_zip(safe_zip, include_safe_symlink=True)
            res = arm_mod.install_from_zip(
                wd, safe_zip, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk"
            )
            self.assertEqual(res["status"], "INSTALLED")
            installed_link = wd / "overlay/system/lib/arm/libndk_alias.so"
            self.assertTrue(installed_link.is_symlink())
            self.assertEqual(os.readlink(installed_link), "../libndk_translation.so")

            # Absolute symlink target rejected.
            abs_sym = root / "abs_sym.zip"
            with zipfile.ZipFile(abs_sym, "w") as zf:
                _add_zip_symlink(zf, "prebuilts/lib/link.so", "/etc/passwd")
            with self.assertRaisesRegex(ValueError, "Absolute or backslash symlink"):
                arm_mod.validate_zip_members(abs_sym)

            # Null byte in symlink target rejected.
            null_sym = root / "null_sym.zip"
            with zipfile.ZipFile(null_sym, "w") as zf:
                _add_zip_symlink(zf, "prebuilts/lib/link.so", "ok\x00evil")
            with self.assertRaisesRegex(ValueError, "Null byte in symlink"):
                arm_mod.validate_zip_members(null_sym)

            # Escaping archive root rejected.
            esc_archive = root / "esc_archive.zip"
            with zipfile.ZipFile(esc_archive, "w") as zf:
                _add_zip_symlink(zf, "prebuilts/lib/link.so", "../../../etc/passwd")
            with self.assertRaisesRegex(ValueError, "escapes archive root"):
                arm_mod.validate_zip_members(esc_archive)

            # Escaping payload root (stays inside archive root but escapes prebuilts/) rejected!
            esc_payload = root / "esc_payload.zip"
            with zipfile.ZipFile(esc_payload, "w") as zf:
                zf.writestr("top/outside.txt", b"secret")
                zf.writestr("top/prebuilts/lib/libndk_translation.so", b"\x7fELF")
                _add_zip_symlink(zf, "top/prebuilts/lib/escape.so", "../../outside.txt")
            _, esc_sha = arm_mod.compute_digests(esc_payload)
            with self.assertRaisesRegex(ValueError, "escapes payload root"):
                arm_mod.install_from_zip(
                    root / "wd_esc",
                    esc_payload,
                    "13",
                    esc_sha,
                    root / "bak_esc",
                    stage,
                    allow_custom_hash=True,
                    run_upgrade=False,
                    backend="libndk",
                )

    def test_supports_system_and_root_payload_layouts(self) -> None:
        for layout_name, prefix in (("system_dir", "archive/system/"), ("archive_root", "")):
            with self.subTest(layout=layout_name):
                with tempfile.TemporaryDirectory() as tmp:
                    root = Path(tmp)
                    wd = root / "waydroid"
                    bak = root / "backup"
                    stage = root / "stage"
                    wd.mkdir()
                    (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
                    zp = root / f"libndk-{layout_name}.zip"
                    _, sha_hex = _build_synthetic_libndk_zip(zp, root_prefix=prefix)
                    res = arm_mod.install_from_zip(
                        wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk"
                    )
                    self.assertEqual(res["status"], "INSTALLED")
                    st = arm_mod.build_status(wd, "13")
                    self.assertTrue(st["installed"], st["issues"])
                    self.assertTrue(st["arm32_ready"])
                    self.assertTrue(st["arm64_ready"])

    def test_rollback_rejects_path_traversal_and_absolute_paths_in_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            (wd / "overlay" / "system").mkdir(parents=True)
            bak.mkdir()
            victim = root / "victim.txt"
            victim.write_text("do-not-delete", encoding="utf-8")

            for bad_entry in (str(victim), "../../victim.txt", "a/../../victim.txt"):
                (bak / "installed_files.json").write_text(
                    json.dumps({"files": [bad_entry]}),
                    encoding="utf-8",
                )
                with self.assertRaises(ValueError):
                    arm_mod.rollback(wd, bak, run_upgrade=False)
                self.assertTrue(victim.exists())

    def test_rejects_conflicting_libhoudini_overlay(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            (wd / "overlay/system/lib64").mkdir(parents=True)
            (wd / "overlay/system/lib64/libhoudini.so").write_bytes(b"\x7fELF-houdini")
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp)
            with self.assertRaisesRegex(ValueError, "Conflicting libhoudini"):
                arm_mod.install_from_zip(
                    wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk"
                )

    def test_safe_translator_mode_writes_ndk_translation_mode_and_clears_amd_warning(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp)

            fake_cpuinfo = root / "cpuinfo"
            fake_cpuinfo.write_text(
                "vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel name\t: AMD Ryzen 5 5600X\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 movbe popcnt avx avx2 bmi1 bmi2\n",
                encoding="utf-8",
            )
            fake_fs = root / "filesystems"
            fake_fs.write_text("nodev\tbinfmt_misc\n", encoding="utf-8")
            fake_binfmt = root / "binfmt_misc"
            fake_binfmt.mkdir()
            (fake_binfmt / "status").write_text("enabled\n", encoding="utf-8")

            # Install WITHOUT --safe-translator-mode -> AMD Ryzen warning emitted.
            arm_mod.install_from_zip(
                wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True,
                safe_translator_mode=False, run_upgrade=False, backend="libndk",
            )
            st_default = arm_mod.build_status(
                wd, "13", cpuinfo_path=fake_cpuinfo, filesystems_path=fake_fs, binfmt_dir=fake_binfmt
            )
            self.assertIsNone(st_default["translator_mode"])
            self.assertTrue(any("AuthenticAMD" in w for w in st_default["warnings"]))

            # Install WITH --safe-translator-mode via CLI -> ndk_translation.mode set & warning cleared.
            buf = io.StringIO()
            old_stdout = sys.stdout
            try:
                sys.stdout = buf
                rc = arm_mod.main(
                    [
                        "install-from-zip",
                        "--backend", "libndk",
                        "--waydroid-dir", str(wd),
                        "--zip", str(zp),
                        "--android-version", "13",
                        "--expected-sha256", sha_hex,
                        "--backup-dir", str(bak),
                        "--staging-dir", str(stage),
                        "--allow-custom-hash",
                        "--safe-translator-mode",
                        "--no-upgrade",
                        "--yes",
                    ]
                )
            finally:
                sys.stdout = old_stdout
            self.assertEqual(rc, 0)
            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_props.get("ndk_translation.mode"), "interpret-only")
            _, cfg_props = arm_mod.read_waydroid_cfg(wd)
            self.assertEqual(cfg_props.get("ndk_translation.mode"), "interpret-only")

            st_safe = arm_mod.build_status(
                wd, "13", cpuinfo_path=fake_cpuinfo, filesystems_path=fake_fs, binfmt_dir=fake_binfmt
            )
            self.assertEqual(st_safe["translator_mode"], "interpret-only")
            self.assertFalse(any("AuthenticAMD" in w for w in st_safe["warnings"]))

            # Regression check: setting 64-bit-only 'light-translate-or-interpret' with ARM32 warns of SIGABRT!
            arm_mod.set_translator_mode(wd, "light-translate-or-interpret", run_upgrade=False)
            st_ltoi = arm_mod.build_status(
                wd, "13", cpuinfo_path=fake_cpuinfo, filesystems_path=fake_fs, binfmt_dir=fake_binfmt
            )
            self.assertTrue(any("SIGABRT" in w for w in st_ltoi["warnings"]))
            # Verify HPE-14 (2f8f0886) is preferred Android 13 default for libhoudini.
            self.assertEqual(arm_mod.PINNED_ARCHIVES["libhoudini"]["13"][0]["variant"], "houdini-hpe14")
            self.assertIn("2f8f088671182e17e67321e098e8411a3972a628", arm_mod.PINNED_ARCHIVES["libhoudini"]["13"][0]["url"])

            # Verify SIGILL fails via issues (not just warnings) and missing binfmt_misc warns.
            weak_cpu = root / "weak_cpuinfo"
            weak_cpu.write_text("vendor_id\t: GenuineIntel\nflags\t\t: fpu sse2\n", encoding="utf-8")
            no_binfmt_fs = root / "no_binfmt_fs"
            no_binfmt_fs.write_text("nodev\tbinder\n", encoding="utf-8")
            st_warn = arm_mod.build_status(
                wd, "13", cpuinfo_path=weak_cpu, filesystems_path=no_binfmt_fs, binfmt_dir=root / "absent"
            )
            self.assertFalse(st_warn["installed"])
            self.assertTrue(any("SIGILL" in i for i in st_warn["issues"]))
            self.assertTrue(any("binfmt_misc" in w for w in st_warn["warnings"]))

    def test_tracks_arm32_ready_and_arm64_ready_independently(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            zp = root / "libndk.zip"
            _, sha_hex = _build_synthetic_libndk_zip(zp)
            arm_mod.install_from_zip(
                wd, zp, "13", sha_hex, bak, stage, allow_custom_hash=True, run_upgrade=False, backend="libndk"
            )

            # Remove ARM32 core binary -> arm32_ready becomes False, arm64_ready stays True!
            arm32_lib = wd / "overlay/system/lib/libndk_translation.so"
            arm32_lib.unlink()
            st_no_arm32 = arm_mod.build_status(wd, "13")
            self.assertFalse(st_no_arm32["arm32_ready"])
            self.assertTrue(st_no_arm32["arm64_ready"])
            self.assertFalse(st_no_arm32["installed"])

            # Restore ARM32, remove ARM64 binfmt runner -> arm64_ready becomes False, arm32_ready stays True!
            arm32_lib.write_bytes(b"\x7fELF-libndk-arm32")
            arm64_runner = wd / "overlay/system/bin/ndk_translation_program_runner_binfmt_misc_arm64"
            arm64_runner.unlink()
            st_no_arm64 = arm_mod.build_status(wd, "13")
            self.assertTrue(st_no_arm64["arm32_ready"])
            self.assertFalse(st_no_arm64["arm64_ready"])
            self.assertFalse(st_no_arm64["installed"])

    def test_rejects_md5_and_sha256_mismatch(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            wd.mkdir()
            zp = root / "libndk.zip"
            _build_synthetic_libndk_zip(zp)
            with self.assertRaisesRegex(ValueError, "Upstream MD5 mismatch"):
                arm_mod.install_from_zip(
                    wd, zp, "13", None, root / "bak", root / "stage", run_upgrade=False, backend="libndk"
                )
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                arm_mod.install_from_zip(
                    wd, zp, "13", "0" * 64, root / "bak", root / "stage",
                    allow_custom_hash=True, run_upgrade=False, backend="libndk",
                )

    def test_rejects_zip_slip_entries(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slip = root / "slip.zip"
            with zipfile.ZipFile(slip, "w") as zf:
                zf.writestr("../evil.txt", "boom")
            with self.assertRaisesRegex(ValueError, "Path traversal"):
                arm_mod.validate_zip_members(slip)

    def test_rejects_unsupported_android_version(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            wd.mkdir()
            zp = root / "libndk.zip"
            _build_synthetic_libndk_zip(zp)
            with self.assertRaisesRegex(ValueError, "Unsupported Android version"):
                arm_mod.install_from_zip(wd, zp, "14", None, root / "bak", root / "stage", run_upgrade=False)

    def test_plan_cli_prints_proprietary_notice_and_zero_exit(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            buf = io.StringIO()
            old_stdout = sys.stdout
            try:
                sys.stdout = buf
                rc = arm_mod.main(["plan", "--waydroid-dir", tmp, "--json"])
            finally:
                sys.stdout = old_stdout
            self.assertEqual(rc, 0)
            payload = json.loads(buf.getvalue())
            self.assertEqual(payload["upstream_commit"], arm_mod.PINNED_UPSTREAM_COMMIT)
            self.assertIn("does not redistribute", payload["proprietary_notice"])
            self.assertIn("Digitalis", payload["digitalis_note"])
            self.assertEqual(set(payload["backends"].keys()), {"libndk", "libhoudini", "teto"})
            self.assertEqual(payload["backends"]["teto"]["supported_arm_abis"], ["arm64-v8a"])
            self.assertEqual(payload["backends"]["teto"]["license"]["kind"], "Apache-2.0")

    def test_libhoudini_install_fixes_houdini_rc_detects_expire_date_and_verifies_elfs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text(
                "ro.build.version.release=13\nro.ndk_translation.version=0.2.3\n"
                "ndk_translation.mode=light-translate-or-interpret\nro.berberis.flags=old\n",
                encoding="utf-8",
            )
            zp = root / "houdini.zip"
            _, sha_hex = _build_synthetic_houdini_zip(
                zp, include_vendor_rc_bug=True, include_expire_symbol=True
            )
            res = arm_mod.install_backend(
                wd,
                zp,
                backend="libhoudini",
                android_version="13",
                expected_sha256=sha_hex,
                backup_dir=bak,
                staging_parent=stage,
                allow_custom_hash=True,
                run_upgrade=False,
            )
            self.assertEqual(res["status"], "INSTALLED")
            self.assertEqual(res["backend"], "libhoudini")
            self.assertTrue(res["rc_fixes"]["houdini_rc_fixed"])
            self.assertTrue(res["expire_date_markers"])

            rc_text = (wd / "overlay/system/etc/init/houdini.rc").read_text(encoding="utf-8")
            self.assertNotIn("/vendor/etc/binfmt_misc/", rc_text)
            self.assertIn("/system/etc/binfmt_misc/arm_exe", rc_text)
            self.assertIn("/system/etc/binfmt_misc/arm64_dyn", rc_text)

            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_props.get("ro.dalvik.vm.native.bridge"), "libhoudini.so")
            self.assertEqual(base_props.get("ro.enable.native.bridge.exec"), "1")
            self.assertEqual(base_props.get("ro.enable.native.bridge.exec64"), "1")
            self.assertNotIn("ro.ndk_translation.version", base_props)
            self.assertNotIn("ndk_translation.mode", base_props)
            self.assertNotIn("ro.berberis.flags", base_props)

            st = arm_mod.build_status(wd, "13")
            self.assertEqual(st["backend"], "libhoudini")
            self.assertTrue(st["installed"], st["issues"])
            self.assertTrue(st["arm32_ready"])
            self.assertTrue(st["arm64_ready"])
            self.assertTrue(st["elf_validation"]["ok"])
            self.assertTrue(st["binfmt_config"]["ok"])
            self.assertTrue(st["rc_validation"]["houdini_rc_ok"])
            self.assertTrue(any("ibt_get_expire_date" in w for w in st["warnings"]))

    def test_libhoudini_pinned_a13_variants_and_a14_metadata(self) -> None:
        a13_entries = arm_mod.PINNED_ARCHIVES["libhoudini"]["13"]
        self.assertEqual(a13_entries[0]["variant"], "houdini-hpe14")
        variants = {e["variant"]: e for e in a13_entries}
        self.assertIn("houdini-chromeos-r130", variants)
        self.assertIn("houdini-hpe-ukw1-250103", variants)
        self.assertIn("houdini-hpe14", variants)
        self.assertNotIn("houdini-wsa13", variants)
        self.assertEqual(variants["houdini-chromeos-r130"]["md5"], "d4824c0c00e8fa9611e1db5124ec61f9")
        self.assertEqual(
            variants["houdini-chromeos-r130"]["sha256"],
            "a1503c46f4836ebaa7ae9b24752fcd0820d2d395ea181b14f75c9919cbae1413",
        )
        self.assertEqual(variants["houdini-hpe-ukw1-250103"]["md5"], "f8cf5db10e5fdb9b77e98e515a9b08c9")
        self.assertEqual(
            variants["houdini-hpe-ukw1-250103"]["sha256"],
            "2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84",
        )
        self.assertEqual(variants["houdini-hpe14"]["md5"], "37fe0899f1e4da7f9a724cca1c1ab1ea")
        self.assertEqual(
            variants["houdini-hpe14"]["sha256"],
            "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5",
        )
        hpe14 = arm_mod.PINNED_ARCHIVES["libhoudini"]["14"][0]
        self.assertEqual(hpe14["md5"], "37fe0899f1e4da7f9a724cca1c1ab1ea")
        self.assertEqual(
            hpe14["sha256"],
            "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5",
        )

    def test_teto_install_arm64_only_and_cleans_stale_props(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text(
                "[waydroid]\nsystem_ota = lineage-20\n\n[properties]\nro.dalvik.vm.isa.arm = x86\n"
                "persist.sys.nativebridge = 1\nro.ndk_translation.version = 0.2.3\n",
                encoding="utf-8",
            )
            (wd / "waydroid_base.prop").write_text(
                "ro.build.version.release=13\nro.dalvik.vm.isa.arm=x86\n"
                "ro.vendor.enable.native.bridge.exec=1\nro.vendor.enable.native.bridge.exec64=1\n"
                "persist.sys.nativebridge=1\nndk_translation.mode=light-translate-or-interpret\n",
                encoding="utf-8",
            )
            zp = root / "teto-a13-files.zip"
            _, sha_hex = _build_synthetic_teto_zip(zp)

            res = arm_mod.install_backend(
                wd,
                zp,
                backend="auto",
                android_version="13",
                expected_sha256=sha_hex,
                backup_dir=bak,
                staging_parent=stage,
                allow_custom_hash=True,
                run_upgrade=False,
            )
            self.assertEqual(res["backend"], "teto")
            self.assertEqual(res["supported_arm_abis"], ["arm64-v8a"])
            self.assertFalse((wd / "overlay/system/README.md").exists())
            self.assertTrue((wd / "overlay/system/lib64/libberberis_arm64.so").is_file())

            st = arm_mod.build_status(wd, "13")
            self.assertEqual(st["backend"], "teto")
            self.assertTrue(st["installed"], st["issues"])
            self.assertFalse(st["arm32_ready"])
            self.assertTrue(st["arm64_ready"])
            self.assertEqual(st["supported_arm_abis"], ["arm64-v8a"])
            self.assertFalse(st["abis"]["armeabi-v7a"])
            self.assertFalse(st["abis"]["armeabi"])
            self.assertTrue(st["abis"]["arm64-v8a"])
            self.assertEqual(st["license"]["kind"], "Apache-2.0")
            self.assertTrue(st["linker_config"]["ok"])
            self.assertTrue(st["elf_validation"]["ok"])

            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_props.get("ro.dalvik.vm.native.bridge"), "libberberis_arm64.so")
            self.assertEqual(base_props.get("ro.enable.native.bridge.exec"), "0")
            self.assertEqual(base_props.get("ro.enable.native.bridge.exec64"), "0")
            self.assertEqual(base_props.get("ro.berberis.flags"), "android-mmap-noreserve")
            for stale in (
                "ro.dalvik.vm.isa.arm",
                "ro.vendor.enable.native.bridge.exec",
                "ro.vendor.enable.native.bridge.exec64",
                "persist.sys.nativebridge",
                "ro.ndk_translation.version",
                "ndk_translation.mode",
            ):
                self.assertNotIn(stale, base_props)

    def test_switch_backend_and_rollback_restores_previous_backend_and_auto_rollback_on_failure(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            ndk_zip = root / "libndk.zip"
            _, ndk_sha = _build_synthetic_libndk_zip(ndk_zip, include_safe_symlink=True)
            teto_zip = root / "teto.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)

            arm_mod.install_backend(
                wd, ndk_zip, backend="libndk", android_version="13",
                expected_sha256=ndk_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            self.assertTrue((wd / "overlay/system/lib/libndk_translation.so").is_file())

            # Switch libndk -> teto cleanly
            sw = arm_mod.switch_backend(
                wd, "teto", teto_zip, android_version="13",
                expected_sha256=teto_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            self.assertEqual(sw["backend"], "teto")
            self.assertFalse((wd / "overlay/system/lib/libndk_translation.so").exists())
            self.assertFalse((wd / "overlay/system/etc/init/ndk_translation.rc").exists())
            self.assertTrue((wd / "overlay/system/lib64/libberberis_arm64.so").is_file())

            # Rollback after switch-backend restores libndk overlay + symlink + props!
            rb = arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertEqual(rb["status"], "ROLLED_BACK")
            self.assertGreater(rb["files_restored"], 0)
            self.assertFalse((wd / "overlay/system/lib64/libberberis_arm64.so").exists())
            self.assertTrue((wd / "overlay/system/lib/libndk_translation.so").is_file())
            self.assertTrue((wd / "overlay/system/lib/arm/libndk_alias.so").is_symlink())
            st_restored = arm_mod.build_status(wd, "13")
            self.assertEqual(st_restored["backend"], "libndk")
            self.assertTrue(st_restored["installed"])

            # Bad switch (missing required files) must fail BEFORE touching libndk!
            bad_zip = root / "incomplete_houdini.zip"
            with zipfile.ZipFile(bad_zip, "w") as zf:
                zf.writestr("prebuilts/lib/libhoudini.so", _make_elf_bytes(1, 3))
            _, bad_sha = arm_mod.compute_digests(bad_zip)
            with self.assertRaisesRegex(ValueError, "missing required paths"):
                arm_mod.switch_backend(
                    wd, "libhoudini", bad_zip, android_version="13",
                    expected_sha256=bad_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False,
                )
            self.assertEqual(arm_mod.build_status(wd, "13")["backend"], "libndk")

    def test_repair_fixes_houdini_rc_drift_orphans_and_permissions(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            zp = root / "houdini.zip"
            _, sha_hex = _build_synthetic_houdini_zip(zp, include_vendor_rc_bug=False)
            arm_mod.install_backend(
                wd, zp, backend="libhoudini", android_version="13",
                expected_sha256=sha_hex, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )

            # Inject bugs: broken houdini.rc, orphan libndk files, prop drift across cfg/base/waydroid.prop, mount_overlays=False
            (wd / "overlay/system/etc/init/houdini.rc").write_text(
                "on property:ro.enable.native.bridge.exec=1\n"
                "    copy /vendor/etc/binfmt_misc/arm_exe /proc/sys/fs/binfmt_misc/register\n"
                "on property:ro.enable.native.bridge.exec64=1\n"
                "    copy /vendor/etc/binfmt_misc/arm64_exe /proc/sys/fs/binfmt_misc/register\n",
                encoding="utf-8",
            )
            (wd / "overlay/system/lib/libndk_translation.so").write_bytes(_make_elf_bytes(1, 3))
            (wd / "overlay/system/etc/init/ndk_translation.rc").write_text("on boot\n", encoding="utf-8")
            cfg_txt = (wd / "waydroid.cfg").read_text(encoding="utf-8").replace("mount_overlays = True", "mount_overlays = False")
            (wd / "waydroid.cfg").write_text(cfg_txt, encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\nro.dalvik.vm.native.bridge=libhoudini.so\n", encoding="utf-8")
            (wd / "waydroid.prop").write_text("ro.dalvik.vm.native.bridge=libndk_translation.so\n", encoding="utf-8")

            st_broken = arm_mod.build_status(wd, "13")
            self.assertFalse(st_broken["installed"])
            self.assertEqual(st_broken["backend"], "conflict")

            rep = arm_mod.repair(wd, android_version="13", run_upgrade=False)
            self.assertEqual(rep["status"], "REPAIRED")
            self.assertEqual(rep["backend"], "libhoudini")
            self.assertGreaterEqual(rep["orphans_removed"], 2)
            self.assertTrue(rep["rc_fixes"]["houdini_rc_fixed"])
            self.assertTrue(rep["installed"], rep["issues"])
            self.assertFalse((wd / "overlay/system/lib/libndk_translation.so").exists())
            self.assertTrue((wd / "overlay/system/etc/binfmt_misc/arm_exe").exists())
            self.assertEqual(
                arm_mod.read_prop_file(wd / "waydroid.prop").get("ro.dalvik.vm.native.bridge"),
                "libhoudini.so",
            )

    def test_uninstall_removes_all_bridge_files_and_resets_abilist_and_rollback_restores(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\ncustom.user.prop=keepme\n", encoding="utf-8")
            (wd / "overlay/system/etc/custom.conf").parent.mkdir(parents=True, exist_ok=True)
            (wd / "overlay/system/etc/custom.conf").write_text("keep=1\n", encoding="utf-8")

            teto_zip = root / "teto.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)
            arm_mod.install_backend(
                wd, teto_zip, backend="teto", android_version="13",
                expected_sha256=teto_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )

            un = arm_mod.uninstall(wd, bak, run_upgrade=False)
            self.assertEqual(un["status"], "UNINSTALLED")
            self.assertGreater(un["files_removed"], 0)
            self.assertFalse((wd / "overlay/system/lib64/libberberis_arm64.so").exists())
            self.assertTrue((wd / "overlay/system/etc/custom.conf").is_file())

            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(base_props.get("custom.user.prop"), "keepme")
            self.assertEqual(base_props.get("ro.product.cpu.abilist"), "x86_64,x86")
            self.assertEqual(base_props.get("ro.product.cpu.abilist32"), "x86")
            self.assertEqual(base_props.get("ro.product.cpu.abilist64"), "x86_64")
            self.assertNotIn("ro.dalvik.vm.native.bridge", base_props)
            self.assertNotIn("ro.berberis.flags", base_props)

            # Rollback after uninstall restores teto!
            rb = arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertEqual(rb["status"], "ROLLED_BACK")
            self.assertTrue((wd / "overlay/system/lib64/libberberis_arm64.so").is_file())
            self.assertTrue(arm_mod.build_status(wd, "13")["installed"])

    def test_detect_elf_linker_binfmt_validation_and_custom_android_version_and_download(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "backup"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text(
                "ro.build.version.release=15\nro.build.version.sdk=35\n"
                "ro.vendor.build.fingerprint=mark/test:15/AP3A\n",
                encoding="utf-8",
            )
            fake_cpu = root / "cpuinfo"
            fake_cpu.write_text(
                "vendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel name\t: Intel Core Test\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 movbe popcnt avx avx2 fma f16c bmi1 bmi2 aes pclmulqdq sha_ni abm lzcnt\n",
                encoding="utf-8",
            )
            det = arm_mod.detect_system(wd, cpuinfo_path=fake_cpu)
            self.assertTrue(det["host_cpu"]["avx"])
            self.assertTrue(det["host_cpu"]["avx2"])
            self.assertEqual(det["host_cpu_vendor"], "GenuineIntel")
            self.assertEqual(det["waydroid_props"]["ro.build.version.sdk"], "35")
            self.assertEqual(det["waydroid_props"]["ro.vendor.build.fingerprint"], "mark/test:15/AP3A")

            # Install a known-good libndk first to verify pre-commit gates preserve prior live overlay
            good_ndk_zip = root / "good_ndk.zip"
            _, good_ndk_sha = _build_synthetic_libndk_zip(good_ndk_zip)
            arm_mod.install_backend(
                wd, good_ndk_zip, backend="libndk", android_version="13",
                expected_sha256=good_ndk_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False, cpuinfo_path=fake_cpu,
            )
            self.assertTrue((wd / "overlay/system/lib/libndk_translation.so").is_file())

            # Corrupt ELF architecture fails closed at staging BEFORE touching live overlay
            bad_elf_zip = root / "bad_elf_houdini.zip"
            _, bad_sha = _build_synthetic_houdini_zip(bad_elf_zip, corrupt_arm64_so_arch=True)
            with self.assertRaisesRegex(ValueError, "Staging ELF validation failed"):
                arm_mod.switch_backend(
                    wd, "libhoudini", bad_elf_zip, android_version="15",
                    expected_sha256=bad_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False, cpuinfo_path=fake_cpu,
                )
            # Prior working libndk overlay must remain 100% untouched
            st_preserved = arm_mod.build_status(wd, "13", cpuinfo_path=fake_cpu)
            self.assertEqual(st_preserved["backend"], "libndk")
            self.assertTrue(st_preserved["installed"], st_preserved["issues"])

            # Bad linker config fails closed at staging BEFORE touching live overlay
            bad_linker_zip = root / "bad_linker_teto.zip"
            _, bad_l_sha = _build_synthetic_teto_zip(bad_linker_zip, bad_linker_cfg=True)
            with self.assertRaisesRegex(ValueError, "Staging linker config validation failed"):
                arm_mod.switch_backend(
                    wd, "teto", bad_linker_zip, android_version="13",
                    expected_sha256=bad_l_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False, cpuinfo_path=fake_cpu,
                )
            self.assertEqual(arm_mod.build_status(wd, "13", cpuinfo_path=fake_cpu)["backend"], "libndk")

            # Direct on-disk corruption is also caught by build_status()
            (wd / "overlay/system/lib64/libndk_translation.so").write_bytes(_make_elf_bytes(2, 40))
            st_corrupt_disk = arm_mod.build_status(wd, "13", cpuinfo_path=fake_cpu)
            self.assertFalse(st_corrupt_disk["elf_validation"]["ok"])
            self.assertFalse(st_corrupt_disk["arm64_ready"])
            self.assertFalse(st_corrupt_disk["installed"])

            # Test --download path using mocked HTTPS opener and digest rejection before extraction
            teto_zip = root / "good_teto.zip"
            _build_synthetic_teto_zip(teto_zip)
            payload_bytes = teto_zip.read_bytes()

            class FakeResp(io.BytesIO):
                def __enter__(self):
                    return self
                def __exit__(self, *_):
                    self.close()

            with self.assertRaisesRegex(ValueError, "Archive digest mismatch"):
                arm_mod.install_backend(
                    wd, None, backend="teto", android_version="13",
                    backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=False, download=True, run_upgrade=False,
                    replace_existing=True,
                    url_opener=lambda _req, timeout=120.0: FakeResp(payload_bytes),
                )

            # With --allow-custom-hash and matching expected_sha256, mocked HTTPS download succeeds
            _, good_sha = arm_mod.compute_digests(teto_zip)
            dl_res = arm_mod.install_backend(
                wd, None, backend="teto", android_version="13",
                expected_sha256=good_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, download=True, run_upgrade=False,
                replace_existing=True,
                url_opener=lambda _req, timeout=120.0: FakeResp(payload_bytes),
            )
            self.assertEqual(dl_res["status"], "INSTALLED")
            self.assertTrue(dl_res["downloaded_url"].startswith("https://"))

    def test_refuses_symlink_overlay_and_intermediate_dirs_across_install_repair_and_rollback(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            victim = root / "victim_dir"
            victim.mkdir()
            victim_marker = victim / "keep.txt"
            victim_marker.write_text("untouched", encoding="utf-8")

            teto_zip = root / "teto.zip"
            _, sha_hex = _build_synthetic_teto_zip(teto_zip)

            # 1. Symlink at overlay/ itself refused on install_backend
            wd1 = root / "wd1"
            wd1.mkdir()
            (wd1 / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            os.symlink(victim, wd1 / "overlay")
            with self.assertRaisesRegex(ValueError, "Refusing symlink"):
                arm_mod.install_backend(
                    wd1, teto_zip, backend="teto", android_version="13",
                    expected_sha256=sha_hex, backup_dir=root / "bak1", staging_parent=root / "st1",
                    allow_custom_hash=True, run_upgrade=False,
                )
            self.assertFalse((victim / "system").exists())

            # 2. Symlink at intermediate overlay/system/lib64 refused on install_backend
            wd2 = root / "wd2"
            (wd2 / "overlay/system").mkdir(parents=True)
            (wd2 / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            os.symlink(victim, wd2 / "overlay/system/lib64")
            with self.assertRaisesRegex(ValueError, "Refusing symlink"):
                arm_mod.install_backend(
                    wd2, teto_zip, backend="teto", android_version="13",
                    expected_sha256=sha_hex, backup_dir=root / "bak2", staging_parent=root / "st2",
                    allow_custom_hash=True, run_upgrade=False,
                )
            self.assertEqual(victim_marker.read_text(encoding="utf-8"), "untouched")
            self.assertFalse((victim / "libberberis_arm64.so").exists())

            # 3. Symlink at overlay/system/lib64 refused on repair AND rollback
            wd3 = root / "wd3"
            bak3 = root / "bak3"
            wd3.mkdir()
            (wd3 / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd3 / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")
            arm_mod.install_backend(
                wd3, teto_zip, backend="teto", android_version="13",
                expected_sha256=sha_hex, backup_dir=bak3, staging_parent=root / "st3",
                allow_custom_hash=True, run_upgrade=False,
            )
            # Replace lib64 with a symlink to victim and verify repair refuses it
            import shutil
            shutil.rmtree(wd3 / "overlay/system/lib64")
            os.symlink(victim, wd3 / "overlay/system/lib64")
            with self.assertRaisesRegex(ValueError, "Refusing symlink"):
                arm_mod.repair(wd3, android_version="13", run_upgrade=False)

            # And verify uninstall + symlink injection before rollback refuses restore
            (wd3 / "overlay/system/lib64").unlink()
            arm_mod.uninstall(wd3, bak3, run_upgrade=False)
            # uninstall backed up empty lib64; let's reinstall, uninstall cleanly so bak3 has teto files, then plant symlink
            arm_mod.install_backend(
                wd3, teto_zip, backend="teto", android_version="13",
                expected_sha256=sha_hex, backup_dir=bak3, staging_parent=root / "st3",
                allow_custom_hash=True, run_upgrade=False,
            )
            arm_mod.uninstall(wd3, bak3, run_upgrade=False)
            (wd3 / "overlay/system").mkdir(parents=True, exist_ok=True)
            os.symlink(victim, wd3 / "overlay/system/lib64")
            with self.assertRaisesRegex(ValueError, "Refusing symlink"):
                arm_mod.rollback(wd3, bak3, run_upgrade=False)
            self.assertFalse((victim / "libberberis_arm64.so").exists())

    def test_rollback_restores_and_cleans_waydroid_prop(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")
            orig_wp = "ro.hardware.egl=mesa\nro.dalvik.vm.native.bridge=0\n"
            (wd / "waydroid.prop").write_text(orig_wp, encoding="utf-8")

            teto_zip = root / "teto.zip"
            _, sha_hex = _build_synthetic_teto_zip(teto_zip)
            arm_mod.install_backend(
                wd, teto_zip, backend="teto", android_version="13",
                expected_sha256=sha_hex, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            self.assertEqual(
                arm_mod.read_prop_file(wd / "waydroid.prop").get("ro.dalvik.vm.native.bridge"),
                "libberberis_arm64.so",
            )
            rb = arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertEqual(rb["status"], "ROLLED_BACK")
            self.assertEqual((wd / "waydroid.prop").read_text(encoding="utf-8"), orig_wp)

            # Case 2: waydroid.prop did NOT exist before install, appeared before rollback -> unlinked cleanly
            (wd / "waydroid.prop").unlink()
            arm_mod.install_backend(
                wd, teto_zip, backend="teto", android_version="13",
                expected_sha256=sha_hex, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            (wd / "waydroid.prop").write_text("ro.dalvik.vm.native.bridge=libberberis_arm64.so\n", encoding="utf-8")
            arm_mod.rollback(wd, bak, run_upgrade=False)
            self.assertFalse((wd / "waydroid.prop").exists())

    def test_offline_detect_android_version_via_system_img_and_live_prop_fallbacks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            img_dir = root / "images"
            wd.mkdir()
            img_dir.mkdir()
            # Stock 12-line offline `waydroid init -f` waydroid_base.prop (no ro.build.version.release)
            (wd / "waydroid_base.prop").write_text(
                "\n".join([
                    "sys.use_memfd=true",
                    "ro.adb.secure=1",
                    "ro.debuggable=0",
                    "gralloc.gbm.device=/dev/dri/renderD128",
                    "debug.stagefright.ccodec=0",
                    "ro.hardware.gralloc=gbm",
                    "ro.hardware.egl=mesa",
                    "ro.hardware.vulkan=radeon",
                    "ro.hardware.camera=v4l2",
                    "ro.opengles.version=196610",
                    "waydroid.system_ota=none",
                    "waydroid.vendor_ota=none",
                ]) + "\n",
                encoding="utf-8",
            )
            # waydroid.cfg without system_ota, with images_path pointing to mock system.img
            (wd / "waydroid.cfg").write_text(
                f"[waydroid]\narch = x86_64\nimages_path = {img_dir}\nmount_overlays = True\n",
                encoding="utf-8",
            )
            mock_img = img_dir / "system.img"
            mock_img.write_bytes(b"mock-ext4-image")

            def fake_debugfs_runner(argv, timeout):
                if argv[0] == "/usr/bin/debugfs" and "cat system/build.prop" in argv:
                    return (0, "ro.build.version.release=13\nro.build.version.sdk=33\n", "")
                return (1, "", "not found")

            ver = arm_mod.detect_android_version(
                wd,
                debugfs_bin="/usr/bin/debugfs",
                run_cmd=fake_debugfs_runner,
            )
            self.assertEqual(ver, "13")

            # Live fallback when system.img is absent -> uses `waydroid prop get`
            mock_img.unlink()

            def fake_live_runner(argv, timeout):
                if argv[:3] == ["/usr/bin/waydroid", "prop", "get"] and argv[3] == "ro.build.version.sdk":
                    return (0, "33\n", "")
                return (1, "", "stopped")

            ver_live = arm_mod.detect_android_version(
                wd,
                debugfs_bin="",
                waydroid_bin="/usr/bin/waydroid",
                run_cmd=fake_live_runner,
            )
            self.assertEqual(ver_live, "13")

    def test_binfmt_misc_unregistration_on_switch_uninstall_and_rollback(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            bf = root / "binfmt_misc"
            wd.mkdir()
            bf.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            def seed_binfmt(names=("arm_exe", "arm_dyn", "arm64_exe", "arm64_dyn")):
                for existing in bf.iterdir():
                    existing.unlink()
                for n in names:
                    (bf / n).write_text("enabled\n", encoding="utf-8")

            ndk_zip = root / "libndk.zip"
            _, ndk_sha = _build_synthetic_libndk_zip(ndk_zip)
            teto_zip = root / "teto.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)

            arm_mod.install_backend(
                wd, ndk_zip, backend="libndk", android_version="13",
                expected_sha256=ndk_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False, binfmt_dir=bf,
            )

            # 1. switch-backend unregisters existing binfmt entries and ignores missing ones
            seed_binfmt(("arm_exe", "arm64_dyn"))
            sw = arm_mod.switch_backend(
                wd, "teto", teto_zip, android_version="13",
                expected_sha256=teto_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False, binfmt_dir=bf,
            )
            self.assertEqual(sw["binfmt_unregistered"], ["arm_exe", "arm64_dyn"])
            self.assertEqual((bf / "arm_exe").read_text(encoding="utf-8"), "-1")
            self.assertEqual((bf / "arm64_dyn").read_text(encoding="utf-8"), "-1")

            # 2. uninstall unregisters all 4 entries
            seed_binfmt()
            un = arm_mod.uninstall(wd, bak, run_upgrade=False, binfmt_dir=bf)
            self.assertEqual(un["binfmt_unregistered"], ["arm_exe", "arm_dyn", "arm64_exe", "arm64_dyn"])
            for n in arm_mod.BINFMT_ARM_ENTRIES:
                self.assertEqual((bf / n).read_text(encoding="utf-8"), "-1")

            # 3. rollback unregisters existing entries
            seed_binfmt(("arm_dyn", "arm64_exe"))
            rb = arm_mod.rollback(wd, bak, run_upgrade=False, binfmt_dir=bf)
            self.assertEqual(rb["binfmt_unregistered"], ["arm_dyn", "arm64_exe"])
            self.assertEqual((bf / "arm_dyn").read_text(encoding="utf-8"), "-1")
            self.assertEqual((bf / "arm64_exe").read_text(encoding="utf-8"), "-1")

    def test_security_custom_hash_requires_sha256_https_redirect_blocked_and_no_silent_replace(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            ndk_zip = root / "libndk.zip"
            _, ndk_sha = _build_synthetic_libndk_zip(ndk_zip)
            teto_zip = root / "teto.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)

            # 1. --allow-custom-hash without --expected-sha256 MUST fail closed
            with self.assertRaisesRegex(ValueError, "requires a valid 64-character hex --expected-sha256"):
                arm_mod.install_backend(
                    wd, ndk_zip, backend="libndk", android_version="13",
                    expected_sha256=None, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False,
                )
            with self.assertRaisesRegex(ValueError, "Invalid --expected-sha256"):
                arm_mod.install_backend(
                    wd, ndk_zip, backend="libndk", android_version="13",
                    expected_sha256="not-a-sha256", backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False,
                )

            # 2. Local --zip symlink refused via O_NOFOLLOW staging
            sym_zip = root / "symlink_ndk.zip"
            os.symlink(ndk_zip, sym_zip)
            with self.assertRaisesRegex(ValueError, "refusing symlinks"):
                arm_mod.install_backend(
                    wd, sym_zip, backend="libndk", android_version="13",
                    expected_sha256=ndk_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False,
                )

            # 3. HTTPS->HTTP redirect downgrade rejected by _HttpsOnlyRedirectHandler
            handler = arm_mod._HttpsOnlyRedirectHandler()
            req = arm_mod.urllib.request.Request("https://github.com/example/archive.zip")
            with self.assertRaisesRegex(ValueError, "Refusing redirect to non-HTTPS URL"):
                handler.redirect_request(req, None, 302, "Found", {}, "http://evil.example/archive.zip")

            # 4. No silent replacement on `install` when a different backend is already installed
            arm_mod.install_backend(
                wd, ndk_zip, backend="libndk", android_version="13",
                expected_sha256=ndk_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            with self.assertRaisesRegex(ValueError, "--replace|switch-backend"):
                arm_mod.install_backend(
                    wd, teto_zip, backend="teto", android_version="13",
                    expected_sha256=teto_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False,
                )
            # CLI `install` without --replace also fails non-zero
            rc_no_rep = arm_mod.main([
                "install", "--waydroid-dir", str(wd), "--backend", "teto",
                "--zip", str(teto_zip), "--android-version", "13",
                "--expected-sha256", teto_sha, "--backup-dir", str(bak),
                "--staging-dir", str(stage), "--allow-custom-hash", "--no-upgrade", "--yes",
            ])
            self.assertEqual(rc_no_rep, 1)
            # With --replace it succeeds
            buf = io.StringIO()
            old_stdout = sys.stdout
            try:
                sys.stdout = buf
                rc_rep = arm_mod.main([
                    "install", "--waydroid-dir", str(wd), "--backend", "teto",
                    "--zip", str(teto_zip), "--android-version", "13",
                    "--expected-sha256", teto_sha, "--backup-dir", str(bak),
                    "--staging-dir", str(stage), "--allow-custom-hash",
                    "--no-upgrade", "--replace", "--yes",
                ])
            finally:
                sys.stdout = old_stdout
            self.assertEqual(rc_rep, 0)
            payload = json.loads(buf.getvalue())
            self.assertEqual(payload["backend"], "teto")
            self.assertIn("host_cpu_vendor", payload)
            self.assertIn("selection_reason", payload)
            self.assertIn("host_cpu_isa", payload)

    def test_repair_requires_backend_when_ambiguous_and_dynamic_manifest_cleanup(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            # Plant both libndk and teto markers with ro.dalvik.vm.native.bridge unset -> repair must refuse
            (wd / "overlay/system/lib").mkdir(parents=True)
            (wd / "overlay/system/lib64").mkdir(parents=True)
            (wd / "overlay/system/lib/libndk_translation.so").write_bytes(_make_elf_bytes(1, 3))
            (wd / "overlay/system/lib64/libberberis_arm64.so").write_bytes(_make_elf_bytes(2, 62))
            with self.assertRaisesRegex(ValueError, "specify --backend"):
                arm_mod.repair(wd, android_version="13", run_upgrade=False)

            # Dynamic manifest cleanup: extra file in installed_files.json removed on uninstall
            extra = wd / "overlay/system/etc/extra_dir/custom_bridge_asset.dat"
            extra.parent.mkdir(parents=True, exist_ok=True)
            extra.write_text("dynamic", encoding="utf-8")
            bak.mkdir(parents=True, exist_ok=True)
            (bak / "installed_files.json").write_text(
                json.dumps({"backend": "teto", "files": ["etc/extra_dir/custom_bridge_asset.dat"]}),
                encoding="utf-8",
            )
            un = arm_mod.uninstall(wd, bak, run_upgrade=False)
            self.assertIn("etc/extra_dir/custom_bridge_asset.dat", un["removed_paths"])
            self.assertFalse(extra.exists())
            self.assertFalse(extra.parent.exists())

    def test_isa_gates_vendor_warnings_exec_strictness_translator_drift_permissions_and_selinux(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")
            (wd / "waydroid.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            ndk_zip = root / "libndk.zip"
            _, ndk_sha = _build_synthetic_libndk_zip(ndk_zip)

            intel_cpu = root / "intel_cpuinfo"
            intel_cpu.write_text(
                "vendor_id\t: GenuineIntel\ncpu family\t: 6\nmodel name\t: Intel Core i7\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 movbe popcnt avx avx2 bmi2\n",
                encoding="utf-8",
            )
            no_sse41_cpu = root / "no_sse41_cpuinfo"
            no_sse41_cpu.write_text(
                "vendor_id\t: GenuineIntel\nflags\t\t: fpu ssse3 sse4_2 movbe popcnt\n",
                encoding="utf-8",
            )
            no_movbe_cpu = root / "no_movbe_cpuinfo"
            no_movbe_cpu.write_text(
                "vendor_id\t: AuthenticAMD\ncpu family\t: 23\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 popcnt bmi2\n",
                encoding="utf-8",
            )
            amd_zen3_cpu = root / "amd_zen3_cpuinfo"
            amd_zen3_cpu.write_text(
                "vendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel name\t: AMD Ryzen 5 5600X\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 movbe popcnt avx avx2 fma bmi1 bmi2 hypervisor\n",
                encoding="utf-8",
            )

            # 1. Installing libndk on GenuineIntel emits ARM_TO_AMD_DBT_LICENSE.txt warning + sets ro.odm.*
            res = arm_mod.install_backend(
                wd, ndk_zip, backend="libndk", android_version="13",
                expected_sha256=ndk_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False, cpuinfo_path=intel_cpu,
            )
            self.assertTrue(any("ARM_TO_AMD_DBT_LICENSE" in w for w in res["warnings"]))
            base_props = arm_mod.read_prop_file(wd / "waydroid_base.prop")
            self.assertEqual(
                base_props.get("ro.odm.product.cpu.abilist"),
                "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi",
            )
            self.assertEqual(base_props.get("ro.odm.product.cpu.abilist32"), "x86,armeabi-v7a,armeabi")
            self.assertEqual(base_props.get("ro.odm.product.cpu.abilist64"), "x86_64,arm64-v8a")

            # 2. set-translator-mode ALSO updates waydroid.prop -> zero config_drift_keys
            arm_mod.set_translator_mode(wd, "interpret-only", run_upgrade=False)
            self.assertEqual(
                arm_mod.read_prop_file(wd / "waydroid.prop").get("ndk_translation.mode"),
                "interpret-only",
            )
            st_sync = arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu)
            self.assertEqual(st_sync["config_drift_keys"], [])
            self.assertTrue(st_sync["host_cpu"]["teto_fast_bmi2"])
            self.assertTrue(st_sync["host_cpu"]["hypervisor"])

            # 3. Missing sse4_1 fails verify (issues + installed=False + CLI rc=1)
            st_no_sse41 = arm_mod.build_status(wd, "13", cpuinfo_path=no_sse41_cpu)
            self.assertFalse(st_no_sse41["installed"])
            self.assertTrue(any("sse4_1" in i for i in st_no_sse41["issues"]))
            rc_verify_fail = arm_mod.main([
                "verify", "--waydroid-dir", str(wd), "--android-version", "13",
                "--cpuinfo-path", str(no_sse41_cpu),
            ])
            self.assertEqual(rc_verify_fail, 1)

            # 4. Missing movbe fails verify for libndk ARM32 (arm32_ready=False, installed=False)
            st_no_movbe = arm_mod.build_status(wd, "13", cpuinfo_path=no_movbe_cpu)
            self.assertFalse(st_no_movbe["arm32_ready"])
            self.assertFalse(st_no_movbe["installed"])
            self.assertTrue(any("movbe" in i for i in st_no_movbe["issues"]))

            # 5. AuthenticAMD + AMD-failing libhoudini variant (740353bf / 7e21ea3f) warns clearly
            h_zip = root / "houdini.zip"
            _, h_sha = _build_synthetic_houdini_zip(h_zip)
            arm_mod.switch_backend(
                wd, "libhoudini", h_zip, android_version="13",
                expected_sha256=h_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=False, cpuinfo_path=amd_zen3_cpu,
            )
            for bad_variant in ("houdini-chromeos-r130", "houdini-hpe-ukw1-250103"):
                rec = json.loads((bak / "installed_files.json").read_text(encoding="utf-8"))
                rec["variant"] = bad_variant
                (bak / "installed_files.json").write_text(json.dumps(rec), encoding="utf-8")
                st_amd_h = arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu, backup_dir=bak)
                self.assertTrue(
                    any(bad_variant in w and "AuthenticAMD" in w for w in st_amd_h["warnings"]),
                    st_amd_h["warnings"],
                )

            # 6. vendor.exec alone MUST NOT satisfy exec32_enabled / arm32_ready
            arm_mod._update_waydroid_base_prop(
                wd,
                {"ro.enable.native.bridge.exec": "0", "ro.vendor.enable.native.bridge.exec": "1"},
            )
            arm_mod._update_waydroid_cfg(
                wd,
                {"ro.enable.native.bridge.exec": "0", "ro.vendor.enable.native.bridge.exec": "1"},
            )
            arm_mod._update_prop_file(
                wd / "waydroid.prop",
                {"ro.enable.native.bridge.exec": "0", "ro.vendor.enable.native.bridge.exec": "1"},
                create_if_missing=False,
            )
            st_vendor_only = arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu)
            self.assertFalse(st_vendor_only["exec32_enabled"])
            self.assertTrue(st_vendor_only["vendor_exec32_enabled"])
            self.assertFalse(st_vendor_only["arm32_ready"])
            self.assertFalse(st_vendor_only["installed"])

            # 7. Permission audit catches bad mode on POSIX non-/mnt/ and repair fixes it
            if os.name == "posix" and not str(root).startswith("/mnt/"):
                bad_lib = wd / "overlay/system/lib/libhoudini.so"
                os.chmod(bad_lib, 0o777)
                st_perm = arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu)
                self.assertFalse(st_perm["permission_audit"]["ok"])
                self.assertTrue(any("Permission error" in i for i in st_perm["issues"]))
                arm_mod.repair(wd, android_version="13", run_upgrade=False)
                st_repaired = arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu)
                self.assertTrue(st_repaired["permission_audit"]["ok"])

            # 8. SELinux label mapping helper accuracy & graceful EOPNOTSUPP handling
            self.assertEqual(
                arm_mod._selinux_context_for_relpath(Path("lib64/libndk_translation.so")),
                "u:object_r:system_lib_file:s0",
            )
            self.assertEqual(
                arm_mod._selinux_context_for_relpath(Path("bin/arm64/linker64")),
                "u:object_r:system_linker_exec:s0",
            )
            self.assertEqual(
                arm_mod._selinux_context_for_relpath(Path("bin/arm/app_process")),
                "u:object_r:zygote_exec:s0",
            )
            self.assertEqual(
                arm_mod._selinux_context_for_relpath(Path("etc/init/houdini.rc")),
                "u:object_r:system_file:s0",
            )

            # 9. Failed upgrade triggers rollback & non-zero exit code
            failing_bin = root / "fake_fail_waydroid.sh"
            failing_bin.write_text("#!/bin/sh\necho 'upgrade boom' >&2\nexit 1\n", encoding="utf-8")
            os.chmod(failing_bin, 0o755)
            teto_zip = root / "teto_fail_up.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)
            fail_res = arm_mod.switch_backend(
                wd, "teto", teto_zip, android_version="13",
                expected_sha256=teto_sha, backup_dir=bak, staging_parent=stage,
                allow_custom_hash=True, run_upgrade=True, waydroid_bin=str(failing_bin),
                cpuinfo_path=amd_zen3_cpu,
            )
            self.assertEqual(fail_res["status"], "FAILED")
            self.assertTrue(fail_res["rolled_back"])
            self.assertEqual(arm_mod._result_exit_code(fail_res), 1)
            # Previous libhoudini backend restored by rollback after failed upgrade!
            st_after = arm_mod.build_status(wd, "13", backup_dir=bak, cpuinfo_path=amd_zen3_cpu)
            self.assertEqual(st_after["backend"], "libhoudini")
            # Variant metadata must NOT return stale teto variant for libhoudini!
            self.assertIsNone(st_after["installed_variant"])

            # 10. CLI rollback --restart --yes succeeds cleanly without unrecognized argument error
            out_buf = io.StringIO()
            with unittest.mock.patch("sys.stdout", out_buf):
                rc_rb = arm_mod.main([
                    "rollback",
                    "--waydroid-dir", str(wd),
                    "--backup-dir", str(bak),
                    "--no-upgrade",
                    "--restart",
                    "--yes",
                ])
            self.assertEqual(rc_rb, 0)
            rb_payload = json.loads(out_buf.getvalue())
            self.assertEqual(rb_payload["status"], "ROLLED_BACK")
            self.assertEqual(rb_payload["restart"]["reason"], "non_default_waydroid_dir")

            # 10. Pre-commit bad binfmt_misc config rejected BEFORE touching live overlay
            bad_bf_zip = root / "bad_binfmt_ndk.zip"
            with zipfile.ZipFile(bad_bf_zip, "w", compression=zipfile.ZIP_DEFLATED) as zf:
                zf.writestr("prebuilts/bin/arm/arm_helper", b"#!/bin/sh\n")
                zf.writestr("prebuilts/bin/arm64/arm64_helper", b"#!/bin/sh\n")
                zf.writestr("prebuilts/bin/ndk_translation_program_runner_binfmt_misc", b"\x7fELF-r32")
                zf.writestr("prebuilts/bin/ndk_translation_program_runner_binfmt_misc_arm64", b"\x7fELF-r64")
                zf.writestr("prebuilts/etc/binfmt_misc/arm_exe", b"MALFORMED_BINFMT_LINE\n")
                zf.writestr("prebuilts/etc/ld.config.arm.txt", b"dir.system = /system/lib/arm\n")
                zf.writestr("prebuilts/etc/ld.config.arm64.txt", b"dir.system = /system/lib64/arm64\n")
                zf.writestr("prebuilts/etc/init/ndk_translation.rc", b"on boot\n")
                zf.writestr("prebuilts/lib/libndk_translation.so", b"\x7fELF-ndk32")
                zf.writestr("prebuilts/lib/arm/libc.so", b"\x7fELF-arm32")
                zf.writestr("prebuilts/lib64/libndk_translation.so", b"\x7fELF-ndk64")
                zf.writestr("prebuilts/lib64/arm64/libc.so", b"\x7fELF-arm64")
            _, bad_bf_sha = arm_mod.compute_digests(bad_bf_zip)
            with self.assertRaisesRegex(ValueError, "Staging binfmt_misc validation failed"):
                arm_mod.switch_backend(
                    wd, "libndk", bad_bf_zip, android_version="13",
                    expected_sha256=bad_bf_sha, backup_dir=bak, staging_parent=stage,
                    allow_custom_hash=True, run_upgrade=False, cpuinfo_path=amd_zen3_cpu,
                )
            # Live libhoudini overlay still untouched
            self.assertEqual(arm_mod.build_status(wd, "13", cpuinfo_path=amd_zen3_cpu)["backend"], "libhoudini")

            # 11. Atomic backup staging leaves no temp dirs behind
            leftover_tmp = [p.name for p in bak.iterdir() if ".new." in p.name or ".old." in p.name]
            self.assertEqual(leftover_tmp, [])

    def test_teto_arm64_first_default_and_independent_arm32_fallback(self) -> None:
        amd_cpu = {"vendor_id": "AuthenticAMD", "available": True}
        intel_cpu = {"vendor_id": "GenuineIntel", "available": True}

        rec_amd, compat_amd, reason_amd = arm_mod.recommend_backends_with_reason("13", amd_cpu)
        self.assertEqual(rec_amd, "teto")
        self.assertEqual(reason_amd, "teto_only_arm64_policy")
        self.assertEqual(compat_amd, ["teto"])

        rec_intel, compat_intel, reason_intel = arm_mod.recommend_backends_with_reason("13", intel_cpu)
        self.assertEqual(rec_intel, "teto")
        self.assertEqual(reason_intel, "teto_only_arm64_policy")
        self.assertEqual(compat_intel, ["teto"])

        fb_amd, fb_amd_reason = arm_mod.recommend_arm32_fallback("13", amd_cpu)
        fb_intel, fb_intel_reason = arm_mod.recommend_arm32_fallback("13", intel_cpu)
        self.assertIsNone(fb_amd)
        self.assertIsNone(fb_intel)
        self.assertEqual(fb_amd_reason, "arm32_unsupported_policy")
        self.assertEqual(fb_intel_reason, "arm32_unsupported_policy")

        # Non-A13 returns None under Teto-only policy (no libhoudini/libndk fallback)
        rec_a14, compat_a14, _ = arm_mod.recommend_backends_with_reason("14", amd_cpu)
        self.assertIsNone(rec_a14)
        self.assertEqual(compat_a14, [])

    def test_teto_only_defaults_eval_backend_and_warning_policy(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wd = root / "waydroid"
            bak = root / "bak"
            stage = root / "stage"
            wd.mkdir()
            (wd / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")

            # 1. When detected_backend == "none", eval_backend falls back to "teto" (not "libndk")
            st_empty = arm_mod.build_status(wd, "13")
            self.assertEqual(st_empty["backend"], "none")
            self.assertIn("lib64/libberberis_arm64.so", st_empty["overlay_files"])
            self.assertNotIn("lib/libndk_translation.so", st_empty["overlay_files"])

            # 2. install_from_zip defaults to backend="teto"
            teto_zip = root / "teto-default.zip"
            _, teto_sha = _build_synthetic_teto_zip(teto_zip)
            res = arm_mod.install_from_zip(
                wd, teto_zip, "13", teto_sha, bak, stage,
                allow_custom_hash=True, run_upgrade=False,
            )
            self.assertEqual(res["status"], "INSTALLED")
            self.assertEqual(res["backend"], "teto")

            # 3. CLI install-from-zip --backend defaults to "teto"
            wd2 = root / "waydroid2"
            wd2.mkdir()
            (wd2 / "waydroid.cfg").write_text("[waydroid]\nsystem_ota = lineage-20\n", encoding="utf-8")
            (wd2 / "waydroid_base.prop").write_text("ro.build.version.release=13\n", encoding="utf-8")
            buf = io.StringIO()
            with unittest.mock.patch("sys.stdout", buf):
                rc = arm_mod.main([
                    "install-from-zip",
                    "--waydroid-dir", str(wd2),
                    "--zip", str(teto_zip),
                    "--android-version", "13",
                    "--expected-sha256", teto_sha,
                    "--backup-dir", str(root / "bak2"),
                    "--staging-dir", str(stage),
                    "--allow-custom-hash",
                    "--no-upgrade",
                    "--yes",
                ])
            self.assertEqual(rc, 0)
            cli_payload = json.loads(buf.getvalue())
            self.assertEqual(cli_payload["backend"], "teto")

            # 4. Active warning strings align with strict Teto-only policy (never advise "prefer libhoudini")
            intel_warnings = arm_mod._vendor_variant_warnings(
                "libndk", {"available": True, "is_intel": True, "is_amd": False}
            )
            self.assertTrue(intel_warnings)
            self.assertTrue(all("prefer libhoudini" not in w.lower() for w in intel_warnings))
            self.assertTrue(any("teto" in w.lower() for w in intel_warnings))

            amd_warnings = arm_mod._vendor_variant_warnings(
                "libhoudini",
                {"available": True, "is_intel": False, "is_amd": True},
                variant="houdini-chromeos-r130",
            )
            self.assertTrue(amd_warnings)
            self.assertTrue(all("prefer libhoudini" not in w.lower() for w in amd_warnings))
            self.assertTrue(any("teto" in w.lower() for w in amd_warnings))
            self.assertNotIn("prefer libhoudini", SCRIPT_PATH.read_text(encoding="utf-8").lower())


if __name__ == "__main__":
    unittest.main()
