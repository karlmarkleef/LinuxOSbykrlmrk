#!/usr/bin/env python3
"""Automated validation suite for Mark Linux 0.0.3_dev Desktop ISO Profile readiness.

Covers Phase H invariants strictly inside the repository (no host modifications,
no mounts, no network calls, no /tmp writes):
- Package list parity, sorting, uniqueness, and single-kernel policy
- SDDM package, systemd symlinks, autologin, Hyprland session, live-user ordering
- pacman.conf signature policy (SigLevel = Required DatabaseOptional, zero Never/TrustAll)
- Audited custom repository manifest, pinned AUR commits, non-root builder guards
- Absence of private GPG keys in repository/overlay
- Kernel/initramfs/microcode consistency across GRUB, loopback, Syslinux, EFI, installer
- BinderFS boot service and idempotent setup helper
- Desktop dependency closure categories (SDDM, Hyprland, Quickshell, Qt6, PipeWire,
  Wayland, GTK, Fonts, Network, GPU, LXC, Waydroid, MIME, MAI)
- Build pipeline fail-closed staging and MAI binary/manifest/MIME/systemd parity
"""

from __future__ import annotations

import ast
import fnmatch
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[1]
PROFILE_BASE = ROOT / "os/arch-base/profiles/base"
PROFILE_DESKTOP = ROOT / "os/arch-base/profiles/desktop"
AIROOTFS = PROFILE_DESKTOP / "airootfs"
KERNEL_POLICY = PROFILE_DESKTOP / "kernel-policy.json"
CUSTOM_REPO_MANIFEST = ROOT / "os/custom-repo/packages.json"
CUSTOM_REPO_POLICY = ROOT / "os/custom-repo/SIGNING_POLICY.md"
REPO_TMP = ROOT / "builds/tmp"


def parse_manifest(path: pathlib.Path) -> list[str]:
    return [
        raw.split("#", 1)[0].strip()
        for raw in path.read_text(encoding="utf-8").splitlines()
        if raw.split("#", 1)[0].strip()
    ]


class DesktopIsoProfileReadinessTests(unittest.TestCase):
    def test_desktop_package_manifests_exact_parity_sorted_and_unique(self) -> None:
        base = parse_manifest(ROOT / "os/packages/base.x86_64")
        base_profile = parse_manifest(PROFILE_BASE / "packages.x86_64")
        desktop = parse_manifest(ROOT / "os/packages/desktop.x86_64")
        desktop_profile = parse_manifest(PROFILE_DESKTOP / "packages.x86_64")

        self.assertEqual(base, base_profile)
        self.assertEqual(desktop, desktop_profile)
        self.assertEqual(len(desktop), len(set(desktop)), "desktop manifest contains duplicates")
        self.assertEqual(desktop, sorted(desktop), "desktop manifest must stay LC_ALL=C sorted")
        self.assertTrue((set(base) - {"linux"}).issubset(set(desktop)))

    def test_single_binder_kernel_and_no_dual_kernel_regression(self) -> None:
        desktop = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))
        self.assertIn("linux-zen", desktop)
        self.assertIn("linux-zen-headers", desktop)
        self.assertIn("nvidia-open-dkms", desktop)
        # Stock linux and prebuilt nvidia-open (which hard-depends on linux) must be absent
        # so the desktop ISO never installs two kernels.
        self.assertNotIn("linux", desktop)
        self.assertNotIn("nvidia-open", desktop)

    def test_sddm_integration_package_symlinks_autologin_session_and_ordering(self) -> None:
        desktop = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))
        self.assertIn("sddm", desktop)

        for rel in (
            "etc/systemd/system/display-manager.service",
            "etc/systemd/system/graphical.target.wants/display-manager.service",
        ):
            link = AIROOTFS / rel
            self.assertTrue(link.is_symlink(), f"missing symlink {rel}")
            self.assertEqual(os.readlink(link), "/usr/lib/systemd/system/sddm.service")

        autologin = (AIROOTFS / "etc/sddm.conf.d/autologin.conf").read_text(encoding="utf-8")
        self.assertIn("[Autologin]", autologin)
        self.assertIn("User=mark", autologin)
        self.assertIn("Session=mark-hyprland.desktop", autologin)
        self.assertIn("Relogin=false", autologin)
        self.assertNotIn("Relogin=true", autologin)
        self.assertTrue(autologin.endswith("\n"))

        session_file = AIROOTFS / "usr/share/wayland-sessions/mark-hyprland.desktop"
        self.assertTrue(session_file.is_file())
        session_text = session_file.read_text(encoding="utf-8")
        self.assertIn("Exec=/usr/local/bin/mark-session", session_text)
        self.assertIn("DesktopNames=Hyprland", session_text)
        mark_session = (AIROOTFS / "usr/local/bin/mark-session").read_text(encoding="utf-8")
        self.assertIn("[[ -t 0 ]]", mark_session)

        live_user_unit = (AIROOTFS / "etc/systemd/system/marklinux-live-user.service").read_text(
            encoding="utf-8"
        )
        self.assertRegex(live_user_unit, r"(?m)^Before=.*sddm\.service\b")
        self.assertIn("ExecStart=/usr/local/bin/marklinux-live-user", live_user_unit)
        self.assertNotIn("KillMode=none", live_user_unit)

    def test_pacman_conf_signature_policy_forbids_siglevel_never_and_trustall(self) -> None:
        for profile in (PROFILE_BASE, PROFILE_DESKTOP):
            conf_text = (profile / "pacman.conf").read_text(encoding="utf-8")
            active_lines = [
                line.strip()
                for line in conf_text.splitlines()
                if line.strip() and not line.lstrip().startswith("#")
            ]
            for line in active_lines:
                if line.startswith("SigLevel"):
                    self.assertNotIn("Never", line, f"SigLevel=Never forbidden in {profile.name}")
                    self.assertNotIn("TrustAll", line, f"TrustAll forbidden in {profile.name}")
            self.assertTrue(
                any(
                    re.fullmatch(r"SigLevel\s*=\s*Required\s+DatabaseOptional", line)
                    for line in active_lines
                ),
                f"Expected global 'SigLevel = Required DatabaseOptional' in {profile.name}/pacman.conf",
            )

        desktop_conf = (PROFILE_DESKTOP / "pacman.conf").read_text(encoding="utf-8")
        self.assertRegex(
            desktop_conf,
            r"(?ms)^\[marklinux-custom\]\s*\nSigLevel\s*=\s*Required\s+DatabaseRequired\s*\nServer\s*=\s*file:///mnt/h/LinuxOSbykrlmrk/builds/custom-repo/\$arch\s*$",
        )

    def test_custom_repo_manifest_schema_pinned_commits_and_reclassified_official_packages(
        self,
    ) -> None:
        self.assertTrue(CUSTOM_REPO_MANIFEST.is_file())
        self.assertTrue(CUSTOM_REPO_POLICY.is_file())
        data = json.loads(CUSTOM_REPO_MANIFEST.read_text(encoding="utf-8"))
        desktop = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))

        self.assertEqual(data["schema_version"], 1)
        self.assertEqual(data["repository_name"], "marklinux-custom")
        self.assertEqual(data["signature_policy"], "Required DatabaseRequired")
        self.assertFalse(data["signing_key_policy"]["private_key_in_repo"])
        self.assertFalse(data["signing_key_policy"]["private_key_in_iso"])
        self.assertTrue(data["signing_key_policy"]["build_requires_non_root"])

        expected_aur = {"breeze-plus", "darkly", "ttf-readex-pro", "ttf-twemoji", "wlogout"}
        manifest_pkgs = {pkg["name"]: pkg for pkg in data["packages"]}
        self.assertEqual(set(manifest_pkgs), expected_aur)
        self.assertTrue(expected_aur.issubset(desktop))

        for name, pkg in manifest_pkgs.items():
            self.assertRegex(pkg["aur_commit"], r"^[0-9a-f]{40}$", f"unpinned commit for {name}")
            self.assertTrue(pkg["pkgver"])
            self.assertTrue(pkg["license"])
            self.assertTrue(pkg["checksums"])
            self.assertTrue(pkg["official_deps_verified"])
            self.assertIn("status", pkg["security_audit"])
            if pkg["checksum_type"] == "md5sums":
                self.assertTrue(
                    pkg["validpgpkeys"],
                    f"{name} uses md5sums and must enforce upstream validpgpkeys",
                )

        reclassified = {p["name"] for p in data["reclassified_official_extra"]}
        self.assertEqual(
            reclassified,
            {"quickshell", "songrec", "gpu-screen-recorder", "ttf-material-symbols-variable"},
        )
        self.assertTrue(reclassified.issubset(desktop))

    def test_no_private_signing_keys_in_repo_custom_repo_or_airootfs(self) -> None:
        forbidden_names = {"secring.gpg", "private-keys-v1.d"}
        for base_dir in (ROOT / "os/custom-repo", AIROOTFS):
            for path in base_dir.rglob("*"):
                self.assertNotIn(path.name, forbidden_names, f"forbidden key path: {path}")
                if path.is_file() and not path.is_symlink():
                    data = path.read_bytes()
                    self.assertNotIn(
                        b"BEGIN PGP PRIVATE KEY BLOCK",
                        data,
                        f"private PGP key found in {path}",
                    )

    def test_boot_configs_consistent_linux_zen_and_dual_microcode(self) -> None:
        boot_configs = [
            PROFILE_DESKTOP / "grub/grub.cfg",
            PROFILE_DESKTOP / "grub/loopback.cfg",
            PROFILE_DESKTOP / "syslinux/syslinux-linux.cfg",
            PROFILE_DESKTOP / "efiboot/loader/entries/01-archiso-linux.conf",
        ]
        for cfg in boot_configs:
            text = cfg.read_text(encoding="utf-8")
            self.assertIn("/%INSTALL_DIR%/boot/%ARCH%/vmlinuz-linux-zen", text, str(cfg))
            self.assertIn("/%INSTALL_DIR%/boot/%ARCH%/initramfs-linux-zen.img", text, str(cfg))
            self.assertIn("/%INSTALL_DIR%/boot/intel-ucode.img", text, str(cfg))
            self.assertIn("/%INSTALL_DIR%/boot/amd-ucode.img", text, str(cfg))
            self.assertNotRegex(text, r"vmlinuz-linux([^-\w]|$)", f"stale linux path in {cfg}")
            self.assertNotIn("initramfs-linux.img", text, f"stale initramfs path in {cfg}")

        # systemd-boot requires one initrd directive per line.
        efi_lines = [
            line.strip()
            for line in (PROFILE_DESKTOP / "efiboot/loader/entries/01-archiso-linux.conf")
            .read_text(encoding="utf-8")
            .splitlines()
            if line.strip().startswith("initrd")
        ]
        self.assertEqual(len(efi_lines), 3, f"expected 3 separate initrd lines, got {efi_lines}")
        for line in efi_lines:
            self.assertEqual(len(line.split()), 2, f"multi-path initrd line invalid in systemd-boot: {line}")

    def test_binderfs_boot_service_and_idempotent_setup_script(self) -> None:
        script = AIROOTFS / "usr/local/bin/mark-binderfs-setup"
        unit = AIROOTFS / "etc/systemd/system/mark-binderfs.service"
        wants_link = AIROOTFS / "etc/systemd/system/multi-user.target.wants/mark-binderfs.service"

        self.assertTrue(script.is_file())
        self.assertTrue(unit.is_file())
        self.assertTrue(wants_link.is_symlink())
        self.assertEqual(os.readlink(wants_link), "/etc/systemd/system/mark-binderfs.service")

        syntax = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

        script_text = script.read_text(encoding="utf-8")
        script_code = "\n".join(
            line for line in script_text.splitlines() if not line.lstrip().startswith("#")
        )
        self.assertIn("/proc/filesystems", script_code)
        self.assertIn("mountpoint -q /dev/binderfs", script_code)
        self.assertIn("mount -t binder -o stats=global binder /dev/binderfs", script_code)
        self.assertIn("mount -t binder binder /dev/binderfs", script_code)
        self.assertNotIn("mode=", script_code, "Linux binderfs rejects mode= with EINVAL")
        self.assertIn("/dev/binderfs/binder-control", script_code)
        self.assertNotIn("mknod", script_code)

        unit_text = unit.read_text(encoding="utf-8")
        self.assertIn("ConditionVirtualization=!container", unit_text)
        self.assertIn("ExecStart=/usr/local/bin/mark-binderfs-setup", unit_text)
        self.assertIn("Before=waydroid-container.service", unit_text)

        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        self.assertIn('["/usr/local/bin/mark-binderfs-setup"]="0:0:755"', profiledef)

    def test_desktop_dependency_closure_categories_present(self) -> None:
        pkgs = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))
        category_requirements = {
            "sddm": {"sddm"},
            "hyprland": {"hyprland", "hyprpaper", "hyprlock", "hypridle", "xdg-desktop-portal-hyprland"},
            "quickshell": {"quickshell"},
            "qt_qml": {"qt6-base", "qt6-declarative", "qt6-wayland", "qt6-svg"},
            "pipewire_audio": {"pipewire", "pipewire-pulse", "pipewire-alsa", "wireplumber"},
            "gtk": {"adw-gtk-theme", "gtksourceview5", "xdg-desktop-portal-gtk", "zenity"},
            "fonts": {"noto-fonts", "noto-fonts-emoji", "inter-font", "ttf-material-symbols-variable", "ttf-readex-pro"},
            "network": {"networkmanager"},
            "gpu_userspace": {"mesa", "nvidia-open-dkms", "vulkan-intel", "vulkan-radeon"},
            "microcode": {"amd-ucode", "intel-ucode"},
            "lxc_waydroid": {"lxc", "waydroid"},
            "mai_mime_desktop": {"python", "zenity", "libnotify", "wl-clipboard", "xdg-desktop-portal", "shared-mime-info", "desktop-file-utils", "xdg-utils"},
        }
        for category, required in category_requirements.items():
            missing = required - pkgs
            self.assertFalse(missing, f"category {category} missing packages: {sorted(missing)}")

        for forbidden in ("gapps", "google-play-services", "android-emulator", "qemu-full"):
            self.assertNotIn(forbidden, pkgs)

    def test_base_and_desktop_profile_identity_match_version_and_build_id(self) -> None:
        version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
        build_id = (ROOT / "BUILD_ID").read_text(encoding="utf-8").strip()
        expected = f'iso_version="{version}_{build_id}"'
        for profile in (PROFILE_BASE, PROFILE_DESKTOP):
            text = (profile / "profiledef.sh").read_text(encoding="utf-8")
            self.assertIn(expected, text, f"{profile.name}/profiledef.sh out of sync")

    def test_installer_overlay_matches_canonical_core_and_supports_linux_zen(self) -> None:
        core_install = ROOT / "installer/core/install.py"
        overlay_install = AIROOTFS / "usr/share/marklinux/installer/install.py"
        self.assertEqual(
            core_install.read_bytes(),
            overlay_install.read_bytes(),
            "desktop overlay install.py diverged from installer/core/install.py",
        )
        text = core_install.read_text(encoding="utf-8")
        self.assertIn("vmlinuz-linux-zen", text)
        self.assertIn("initramfs-{flavor}.img", text)

    def test_build_custom_repo_script_syntax_and_security_guards(self) -> None:
        script = ROOT / "scripts/build/build-custom-repo.sh"
        self.assertTrue(script.is_file())
        syntax = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

        text = script.read_text(encoding="utf-8")
        self.assertIn("EUID", text)
        self.assertIn("--sign", text)
        self.assertIn("repo-add --sign --verify", text)
        self.assertNotIn("makepkg --skipchecksums", text)
        self.assertNotIn("makepkg --skippgpcheck", text)
        self.assertNotIn("|| true", text)

        # Executing on this host (root or missing Arch tools/key) must fail closed.
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        env.pop("MARKLINUX_SIGNING_KEY_FPR", None)
        proc = subprocess.run(
            ["bash", str(script)],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(proc.returncode, 0)
        if os.geteuid() == 0:
            self.assertEqual(proc.returncode, 2)
            self.assertIn("Refusing to execute AUR PKGBUILDs or makepkg as root", proc.stderr)

    def test_build_desktop_iso_dry_run_and_zero_hidden_failures(self) -> None:
        for script_rel in (
            "scripts/build/build-installer-ui.sh",
            "scripts/build/build-desktop-iso.sh",
            "scripts/build/verify-desktop-iso-deep.sh",
            "scripts/build/verify-desktop-iso-preflight.sh",
            "scripts/build/build-custom-repo.sh",
            "scripts/build/verify-custom-repo.sh",
        ):
            text = (ROOT / script_rel).read_text(encoding="utf-8")
            self.assertNotIn("|| true", text, f"hidden failure '|| true' found in {script_rel}")
            syntax = subprocess.run(
                ["bash", "-n", str(ROOT / script_rel)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(syntax.returncode, 0, f"{script_rel}: {syntax.stderr}")

        active_candidate = ROOT / (
            "builds/artifacts/candidates/mai-full-arm-translation-partition-fix/"
            "mark-installer-ui-x86_64-unknown-linux-gnu"
        )
        fallback_partition_ui = ROOT / (
            "builds/artifacts/candidates/partition-sddm/"
            "mark-installer-ui-x86_64-unknown-linux-gnu"
        )

        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        env["MAI_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARKLINUX_ISO_DRY_RUN"] = "1"
        env.pop("MARKLINUX_INSTALLER_UI_ARTIFACT", None)
        if not active_candidate.is_file():
            self.assertTrue(
                fallback_partition_ui.is_file(),
                "partition-sddm fallback installer UI artifact missing before Wave 3 candidate build",
            )
            env["MARKLINUX_INSTALLER_UI_ARTIFACT"] = str(fallback_partition_ui)
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
        self.assertIn("PASSED (MARKLINUX_ISO_DRY_RUN=1", proc.stdout)

        # Passing the frozen Dec 21 erase-only binary MUST fail closed at the Dedicated OS Partition gate.
        stale_env = os.environ.copy()
        stale_env["TMPDIR"] = str(REPO_TMP)
        stale_env["MAI_REUSE_VERIFIED_ARTIFACT"] = "1"
        stale_env["MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT"] = "1"
        stale_env["MARKLINUX_ISO_DRY_RUN"] = "1"
        stale_env["MARKLINUX_INSTALLER_UI_ARTIFACT"] = str(
            ROOT / "builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu"
        )
        stale_proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
            env=stale_env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(
            stale_proc.returncode,
            0,
            "build-desktop-iso.sh must reject the stale Dec 21 erase-only mark-installer-ui binary",
        )
        self.assertIn("Dedicated OS Partition capability gate FAILED", stale_proc.stderr)

        # Trap must clean up all staged binaries cleanly (MAI, hardware, installer UI, and all 5 LEOS apps).
        for staged_name in (
            "mai-package-service",
            "mark-hardware",
            "mark-installer-ui",
            "leos-terminal",
            "leos-notepad",
            "leos-notification-center",
            "leos-paint",
            "leos-screenshot",
        ):
            self.assertFalse((AIROOTFS / "usr/local/bin" / staged_name).exists())
        self.assertFalse((AIROOTFS / "etc/xdg/quickshell/caelestia").exists())
        # Legacy excluded binaries and competing quickshell/ii must stay absent.
        self.assertFalse((AIROOTFS / "usr/local/bin/mark-settings").exists())
        self.assertFalse((AIROOTFS / "usr/local/bin/mark-power-menu").exists())
        self.assertFalse((AIROOTFS / "etc/skel/.config/quickshell/ii").exists())

    def test_mai_binary_checksum_manifest_mime_and_systemd_unit_consistency(self) -> None:
        mai_bin = ROOT / "builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu"
        manifest = json.loads(
            (ROOT / "builds/artifacts/mai-release-manifest.json").read_text(encoding="utf-8")
        )
        digest = hashlib.sha256(mai_bin.read_bytes()).hexdigest()
        self.assertEqual(digest, manifest["artifact"]["sha256"])
        self.assertEqual(mai_bin.stat().st_size, manifest["artifact"]["size_bytes"])

        mime_xml = (AIROOTFS / "usr/share/mime/packages/mark-apk.xml").read_text(encoding="utf-8")
        self.assertIn("application/vnd.android.package-archive", mime_xml)
        self.assertIn('pattern="*.apk"', mime_xml)

        unit = (AIROOTFS / "usr/lib/systemd/user/mai-package-service.service").read_text(
            encoding="utf-8"
        )
        self.assertIn("ExecStart=/usr/local/bin/mai-package-service", unit)
        self.assertIn("UMask=0077", unit)

        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        self.assertIn('["/usr/share/pacman/keyrings/marklinux.gpg"]="0:0:644"', profiledef)
        self.assertIn('["/usr/share/pacman/keyrings/marklinux-trusted"]="0:0:644"', profiledef)

    def test_kernel_policy_binder_config_and_leos_m4_18_9d_reference_consistency(self) -> None:
        self.assertTrue(KERNEL_POLICY.is_file())
        policy = json.loads(KERNEL_POLICY.read_text(encoding="utf-8"))
        desktop = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))

        self.assertEqual(policy["schema_version"], 1)
        self.assertEqual(policy["selected_kernel_package"], "linux-zen")
        self.assertIn(policy["selected_kernel_package"], desktop)
        self.assertIn(policy["selected_headers_package"], desktop)
        self.assertIn(policy["selected_gpu_dkms_package"], desktop)
        for forbidden in policy["forbidden_conflicting_packages"]:
            self.assertNotIn(forbidden, desktop)

        syms = policy["audited_upstream_config"]["verified_symbols"]
        rust_binder = syms.get("CONFIG_ANDROID_BINDER_IPC_RUST") == "y"
        c_binder = syms.get("CONFIG_ANDROID_BINDER_IPC") == "y" and syms.get("CONFIG_ANDROID_BINDERFS") == "y"
        self.assertTrue(rust_binder or c_binder, "selected kernel must prove Binder/binderfs support")
        self.assertEqual(syms.get("CONFIG_USER_NS"), "y")
        self.assertEqual(syms.get("CONFIG_USER_NS_UNPRIVILEGED"), "y")
        self.assertEqual(syms.get("CONFIG_PSI"), "y")
        self.assertEqual(syms.get("CONFIG_EROFS_FS_ZIP_LZMA"), "y")
        self.assertRegex(policy["audited_upstream_config"]["config_sha256"], r"^[0-9a-f]{64}$")
        self.assertEqual(
            policy["audited_binary_package"]["extracted_ikconfig_sha256"],
            policy["audited_upstream_config"]["config_sha256"],
        )
        self.assertTrue(policy["audited_binary_package"]["ikconfig_matches_gitlab_config_byte_for_byte"])
        self.assertEqual(
            policy["audited_upstream_config"]["rust_binder_runtime_status"],
            "NOT RUNTIME VERIFIED",
        )
        self.assertTrue(policy["nvidia_dkms_audit"]["modeset_default_compiled_in"])
        self.assertEqual(policy["nvidia_dkms_audit"]["dkms_build_status"], "BUILD VERIFIED")
        dkms_ev = policy["nvidia_dkms_audit"]["dkms_build_verification_evidence"]
        self.assertEqual(dkms_ev["dkms_status_line"], "nvidia/620.85.02, 7.3.8-zen1-1-zen, x86_64: installed")
        self.assertEqual(len(dkms_ev["compiled_modules"]), 5)
        self.assertFalse(dkms_ev["runtime_gpu_verified"])

        # Verify evaluated Option B reference exists and confirms CONFIG_PSI gap.
        opt_b_cfg = ROOT / policy["evaluated_alternative_option_b"]["validated_config_path"]
        self.assertTrue(opt_b_cfg.is_file())
        opt_b_text = opt_b_cfg.read_text(encoding="utf-8", errors="replace")
        self.assertIn("CONFIG_ANDROID_BINDER_IPC=y", opt_b_text)
        self.assertIn("CONFIG_ANDROID_BINDERFS=y", opt_b_text)
        self.assertIn("# CONFIG_PSI is not set", opt_b_text)

    def test_custom_repo_dependency_graph_is_acyclic_and_no_unnecessary_dev_packages(self) -> None:
        data = json.loads(CUSTOM_REPO_MANIFEST.read_text(encoding="utf-8"))
        custom_names = {pkg["name"] for pkg in data["packages"]}
        adj = {
            pkg["name"]: [d for d in pkg.get("runtime_depends", []) if d in custom_names]
            for pkg in data["packages"]
        }
        state: dict[str, int] = {}

        def dfs(node: str) -> None:
            state[node] = 1
            for nxt in adj[node]:
                self.assertNotEqual(state.get(nxt), 1, f"custom repo cycle: {node} -> {nxt}")
                if state.get(nxt, 0) == 0:
                    dfs(nxt)
            state[node] = 2

        for name in custom_names:
            if state.get(name, 0) == 0:
                dfs(name)

        # No unnecessary development/compiler packages in direct desktop manifest
        # (linux-zen-headers is explicitly required for nvidia-open-dkms).
        desktop = parse_manifest(PROFILE_DESKTOP / "packages.x86_64")
        dev_pattern = re.compile(
            r"(-dev$|-devel$|-headers$|^gcc$|^clang$|^cmake$|^meson$|^ninja$|^make$|^base-devel$|^gdb$|^rust$|^cargo$)"
        )
        found_dev = [p for p in desktop if dev_pattern.search(p)]
        self.assertEqual(found_dev, ["linux-zen-headers"])

    def test_grub_syslinux_and_mkinitcpio_configs_have_valid_structure(self) -> None:
        syslinux_main = (PROFILE_DESKTOP / "syslinux/syslinux.cfg").read_text(encoding="utf-8")
        self.assertIn("DEFAULT marklinux", syslinux_main)
        self.assertIn("INCLUDE syslinux-linux.cfg", syslinux_main)

        syslinux_linux = (PROFILE_DESKTOP / "syslinux/syslinux-linux.cfg").read_text(encoding="utf-8")
        self.assertIn("LABEL marklinux", syslinux_linux)
        self.assertIn(
            "INITRD /%INSTALL_DIR%/boot/intel-ucode.img,/%INSTALL_DIR%/boot/amd-ucode.img,/%INSTALL_DIR%/boot/%ARCH%/initramfs-linux-zen.img",
            syslinux_linux,
        )

        grub_cfg = (PROFILE_DESKTOP / "grub/grub.cfg").read_text(encoding="utf-8")
        self.assertIn("default=marklinux", grub_cfg)
        self.assertIn("--id 'marklinux'", grub_cfg)
        self.assertIn("archisobasedir=%INSTALL_DIR% archisosearchuuid=%ARCHISO_UUID%", grub_cfg)

        loopback_cfg = (PROFILE_DESKTOP / "grub/loopback.cfg").read_text(encoding="utf-8")
        self.assertIn('img_loop="${iso_path}"', loopback_cfg)

        mkinitcpio_archiso = (AIROOTFS / "etc/mkinitcpio.conf.d/archiso.conf").read_text(
            encoding="utf-8"
        )
        self.assertRegex(mkinitcpio_archiso, r"HOOKS=\([^)]*\barchiso\b[^)]*\)")

    def test_freedesktop_mime_database_compiles_cleanly_in_repo_tmp(self) -> None:
        update_mime = shutil.which("update-mime-database")
        if not update_mime:
            self.skipTest("update-mime-database not available on host")
        mime_dir = REPO_TMP / f"test-desktop-profile-mime-{os.getpid()}"
        if mime_dir.exists():
            shutil.rmtree(mime_dir)
        try:
            (mime_dir / "packages").mkdir(parents=True, exist_ok=True)
            shutil.copy2(
                AIROOTFS / "usr/share/mime/packages/mark-apk.xml",
                mime_dir / "packages/mark-apk.xml",
            )
            env = os.environ.copy()
            env["TMPDIR"] = str(REPO_TMP)
            proc = subprocess.run(
                [update_mime, str(mime_dir)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            globs2 = (mime_dir / "globs2").read_text(encoding="utf-8")
            self.assertIn("50:application/vnd.android.package-archive:*.apk", globs2)
        finally:
            if mime_dir.exists():
                shutil.rmtree(mime_dir)

    def test_systemd_unit_files_pass_static_verification(self) -> None:
        unit_files = [
            AIROOTFS / "usr/lib/systemd/user/mai-package-service.service",
            AIROOTFS / "etc/systemd/system/mark-binderfs.service",
            AIROOTFS / "etc/systemd/system/marklinux-live-user.service",
            AIROOTFS / "etc/systemd/system/pacman-init.service",
            PROFILE_BASE / "airootfs/etc/systemd/system/pacman-init.service",
        ]
        for unit in unit_files:
            self.assertTrue(unit.is_file(), f"missing unit: {unit}")
            text = unit.read_text(encoding="utf-8")
            self.assertIn("[Unit]", text)
            self.assertIn("[Service]", text)
            self.assertIn("ExecStart=", text)

        systemd_analyze = shutil.which("systemd-analyze")
        if systemd_analyze:
            env = os.environ.copy()
            env["TMPDIR"] = str(REPO_TMP)
            for unit in unit_files:
                proc = subprocess.run(
                    [systemd_analyze, "verify", "--man=no", str(unit)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                combined = proc.stdout + proc.stderr
                # systemd-analyze warns about overlay-only ExecStart binaries not installed on host,
                # but must never report unit syntax/assignment/section parse errors.
                self.assertNotIn("Unknown key name", combined, f"{unit}: {combined}")
                self.assertNotIn("Unknown section", combined, f"{unit}: {combined}")
                self.assertNotIn("Failed to parse", combined, f"{unit}: {combined}")

    def test_build_desktop_iso_fails_closed_when_custom_repo_missing_in_non_dry_run(self) -> None:
        custom_db = ROOT / "builds/custom-repo/x86_64/marklinux-custom.db.tar.zst"
        if custom_db.exists():
            self.skipTest("signed [marklinux-custom] repository is already provisioned")

        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        env["MAI_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARKLINUX_ISO_DRY_RUN"] = "0"
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 8, proc.stderr + proc.stdout)
        self.assertIn("Signed [marklinux-custom] repository or public keyring is missing", proc.stderr)
        # Trap must still clean up both transient staged binaries after fail-closed exit.
        self.assertFalse((AIROOTFS / "usr/local/bin/mai-package-service").exists())
        self.assertFalse((AIROOTFS / "usr/local/bin/mark-hardware").exists())

    def test_waydroid_apk_install_desktop_bypass_is_removed_from_mimeapps(self) -> None:
        for rel in (
            "usr/share/applications/mimeapps.list",
            "etc/skel/.config/mimeapps.list",
        ):
            text = (AIROOTFS / rel).read_text(encoding="utf-8")
            self.assertIn("[Removed Associations]", text, rel)
            self.assertIn(
                "application/vnd.android.package-archive=waydroid.app.install.desktop;",
                text,
                rel,
            )

    def test_verify_custom_repo_script_fail_closed_negative_cases(self) -> None:
        script = ROOT / "scripts/build/verify-custom-repo.sh"
        work = REPO_TMP / f"test-verify-custom-repo-{os.getpid()}"
        if work.exists():
            shutil.rmtree(work)
        try:
            repo = work / "repo"
            keyring = work / "keyring"
            repo.mkdir(parents=True)
            keyring.mkdir(parents=True)

            def run_verifier(extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
                env = os.environ.copy()
                env["TMPDIR"] = str(REPO_TMP)
                env["CUSTOM_REPO_MANIFEST"] = str(CUSTOM_REPO_MANIFEST)
                env["CUSTOM_REPO_DIR"] = str(repo)
                env["CUSTOM_KEYRING_DIR"] = str(keyring)
                if extra_env:
                    env.update(extra_env)
                return subprocess.run(
                    ["bash", str(script)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )

            # 1. Path outside repository must fail closed (exit 2).
            outside = run_verifier({"CUSTOM_REPO_DIR": "/tmp/outside-repo"})
            self.assertEqual(outside.returncode, 2)

            # 2. Missing artifacts must fail closed (exit 8).
            missing = run_verifier()
            self.assertEqual(missing.returncode, 8)

            # 3. Private PGP key block inside keyring dir must fail closed (exit 9).
            (repo / "marklinux-custom.db.tar.zst").write_bytes(b"not-a-db")
            (repo / "marklinux-custom.db.tar.zst.sig").write_bytes(b"bad-sig")
            (repo / "marklinux-custom.db").symlink_to("marklinux-custom.db.tar.zst")
            (repo / "marklinux-custom.db.sig").symlink_to("marklinux-custom.db.tar.zst.sig")
            (repo / "SHA256SUMS").write_text("0" * 64 + "  marklinux-custom.db.tar.zst\n", encoding="utf-8")
            (keyring / "marklinux.gpg").write_text("-----BEGIN PGP PRIVATE KEY BLOCK-----\n", encoding="utf-8")
            (keyring / "marklinux-trusted").write_text("A" * 40 + ":4:\n", encoding="utf-8")
            priv_key = run_verifier()
            self.assertEqual(priv_key.returncode, 9)
            self.assertIn("Private PGP key block", priv_key.stderr)

            # 4. Tampered SHA256SUMS / DB mismatch must fail closed.
            (keyring / "marklinux.gpg").write_bytes(b"not-a-valid-key-or-empty-public-data")
            tampered_sha = run_verifier()
            self.assertNotEqual(tampered_sha.returncode, 0)

            # 5. Valid SHA256SUMS with tampered/empty DB archive and invalid signature must fail closed.
            db_bytes = (repo / "marklinux-custom.db.tar.zst").read_bytes()
            sig_bytes = (repo / "marklinux-custom.db.tar.zst.sig").read_bytes()
            (repo / "SHA256SUMS").write_text(
                f"{hashlib.sha256(db_bytes).hexdigest()}  marklinux-custom.db.tar.zst\n"
                f"{hashlib.sha256(sig_bytes).hexdigest()}  marklinux-custom.db.tar.zst.sig\n",
                encoding="utf-8",
            )
            bad_db_sig = run_verifier()
            self.assertNotEqual(bad_db_sig.returncode, 0)

            # 6. All trusted keys revoked must fail closed.
            (keyring / "marklinux-revoked").write_text("A" * 40 + "\n", encoding="utf-8")
            revoked = run_verifier()
            self.assertNotEqual(revoked.returncode, 0)
        finally:
            if work.exists():
                shutil.rmtree(work)

    def test_legacy_initial_setup_tui_is_suppressed_non_interactively(self) -> None:
        # Live overlay must supply /etc/localtime and /etc/vconsole.conf plus a
        # non-interactive systemd-firstboot drop-in so boot never hangs on the
        # blue console timezone prompt before SDDM/Hyprland.
        localtime = AIROOTFS / "etc/localtime"
        self.assertTrue(localtime.is_symlink(), "missing /etc/localtime symlink")
        self.assertEqual(os.readlink(localtime), "/usr/share/zoneinfo/UTC")

        vconsole = AIROOTFS / "etc/vconsole.conf"
        self.assertTrue(vconsole.is_file(), "missing /etc/vconsole.conf")
        self.assertIn("KEYMAP=us", vconsole.read_text(encoding="utf-8"))

        dropin = AIROOTFS / "etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf"
        self.assertTrue(dropin.is_file(), "missing systemd-firstboot no-prompt drop-in")
        dropin_text = dropin.read_text(encoding="utf-8")
        dropin_active_lines = [
            line.strip() for line in dropin_text.splitlines()
            if line.strip() and not line.lstrip().startswith("#")
        ]
        dropin_active = "\n".join(dropin_active_lines)
        self.assertIn("[Unit]", dropin_active)
        self.assertIn("[Service]", dropin_active)
        self.assertIn("ExecStart=", dropin_active_lines)
        self.assertIn("StandardInput=null", dropin_active)
        self.assertIn("--welcome=no", dropin_active)
        self.assertIn("--chrome=no", dropin_active)
        self.assertNotIn("--prompt-", dropin_active)
        self.assertNotIn("--force", dropin_active)
        # systemd-firstboot rejects --setup-machine-id unless --root=/--image= is passed.
        self.assertNotIn("--setup-machine-id", dropin_active)

        hyprland_lua = (AIROOTFS / "etc/skel/.config/hypr/hyprland.lua").read_text(encoding="utf-8")
        self.assertIn('name = "mark-waydroid-float"', hyprland_lua)
        self.assertIn("float = true", hyprland_lua)

        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        self.assertIn(
            '["/etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf"]="0:0:644"',
            profiledef,
        )
        self.assertIn('["/etc/vconsole.conf"]="0:0:644"', profiledef)
        self.assertIn('["/etc/pacman.d/mirrorlist"]="0:0:644"', profiledef)
        self.assertIn('["/etc/systemd/system/pacman-init.service"]="0:0:644"', profiledef)
        self.assertIn('["/usr/local/bin/mark-pacman-keyring-repair"]="0:0:755"', profiledef)

        # Live overlay must initialize Pacman keyring at boot without baking private keys.
        self.assertFalse((AIROOTFS / "etc/pacman.d/gnupg").exists())
        pacman_init = AIROOTFS / "etc/systemd/system/pacman-init.service"
        self.assertTrue(pacman_init.is_file())
        pacman_init_link = AIROOTFS / "etc/systemd/system/multi-user.target.wants/pacman-init.service"
        self.assertTrue(pacman_init_link.is_symlink())
        self.assertEqual(os.readlink(pacman_init_link), "/etc/systemd/system/pacman-init.service")
        self.assertIn("/usr/local/bin/mark-pacman-keyring-repair --boot-init", pacman_init.read_text(encoding="utf-8"))
        mirrorlist = (AIROOTFS / "etc/pacman.d/mirrorlist").read_text(encoding="utf-8")
        self.assertRegex(mirrorlist, r"(?m)^Server\s*=\s*https://geo\.mirror\.pkgbuild\.com/")

    def test_modern_qt6_installer_ui_is_staged_and_wired_cleanly(self) -> None:
        wrapper = (AIROOTFS / "usr/local/bin/mark-installer").read_text(encoding="utf-8")
        self.assertIn("/usr/local/bin/mark-installer-ui", wrapper)
        self.assertIn("QT_QUICK_CONTROLS_STYLE", wrapper)

        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        self.assertIn('["/usr/local/bin/mark-installer-ui"]="0:0:755"', profiledef)

        # Transient staged binary must NOT be left in the source overlay.
        self.assertFalse((AIROOTFS / "usr/local/bin/mark-installer-ui").exists())

        artifact = ROOT / "builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu"
        checksum = ROOT / "builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu.sha256"
        self.assertTrue(artifact.is_file() and artifact.stat().st_size > 0)
        self.assertTrue(checksum.is_file() and checksum.stat().st_size > 0)
        recorded_sha = checksum.read_text(encoding="utf-8").split()[0]
        actual_sha = hashlib.sha256(artifact.read_bytes()).hexdigest()
        self.assertEqual(actual_sha, recorded_sha)

        # Qt6/QML installer source tree must contain all 7 wizard steps + progress view + tests.
        qt_dir = ROOT / "installer-qt"
        for rel in (
            "CMakeLists.txt",
            "src/main.cpp",
            "src/InstallerController.cpp",
            "src/SystemCatalog.cpp",
            "qml/Theme.qml",
            "qml/Main.qml",
            "qml/steps/WelcomeStep.qml",
            "qml/steps/RegionStep.qml",
            "qml/steps/TimezoneStep.qml",
            "qml/steps/KeyboardStep.qml",
            "qml/steps/IdentityStep.qml",
            "qml/steps/StorageStep.qml",
            "qml/steps/ReviewStep.qml",
            "qml/steps/InstallProgressStep.qml",
            "tests/tst_installer_controller.cpp",
        ):
            self.assertTrue((qt_dir / rel).is_file(), f"missing installer-qt file: {rel}")

        # installer-qt sources must implement all 4 installation modes and mode-aware review confirmation.
        controller_cpp = (qt_dir / "src/InstallerController.cpp").read_text(encoding="utf-8")
        storage_qml = (qt_dir / "qml/steps/StorageStep.qml").read_text(encoding="utf-8")
        review_qml = (qt_dir / "qml/steps/ReviewStep.qml").read_text(encoding="utf-8")
        for mode_tok in ("existing_partition", "manual", "unallocated", "erase_disk"):
            self.assertIn(mode_tok, controller_cpp, f"missing mode {mode_tok!r} in InstallerController.cpp")
            self.assertIn(mode_tok, storage_qml, f"missing mode {mode_tok!r} in StorageStep.qml")
        self.assertIn("isFullDiskErase", review_qml)
        self.assertIn("existing_partition", review_qml)
        self.assertIn("modifiedPartitions", controller_cpp)
        self.assertIn("untouchedPartitions", controller_cpp)

        # Reproducible Qt6/QML installer UI builder must exist, be executable, and pass bash -n.
        build_ui_script = ROOT / "scripts/build/build-installer-ui.sh"
        self.assertTrue(build_ui_script.is_file(), "missing scripts/build/build-installer-ui.sh")
        self.assertTrue(os.access(build_ui_script, os.X_OK), "build-installer-ui.sh must be executable")
        build_ui_syntax = subprocess.run(
            ["bash", "-n", str(build_ui_script)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(build_ui_syntax.returncode, 0, build_ui_syntax.stderr)
        build_ui_text = build_ui_script.read_text(encoding="utf-8")
        self.assertIn("INSTALLER_UI_DEDICATED_PARTITION_GATE", build_ui_text)
        self.assertIn("Refusing to modify frozen Dec 21 baseline", build_ui_text)

        # Build, deep-verify, and preflight scripts must NOT default to the stale Dec 21 erase-only artifact
        # and MUST enforce the fail-closed Dedicated OS Partition capability gate.
        expected_candidate_rel = (
            "builds/artifacts/candidates/mai-full-arm-translation-partition-fix/"
            "mark-installer-ui-x86_64-unknown-linux-gnu"
        )
        build_iso_text = (ROOT / "scripts/build/build-desktop-iso.sh").read_text(encoding="utf-8")
        deep_verify_text = (ROOT / "scripts/build/verify-desktop-iso-deep.sh").read_text(encoding="utf-8")
        preflight_text = (ROOT / "scripts/build/verify-desktop-iso-preflight.sh").read_text(encoding="utf-8")

        self.assertIn(
            f'default_installer_ui_artifact="$project/{expected_candidate_rel}"',
            build_iso_text,
        )
        self.assertNotIn(
            'default_installer_ui_artifact="$project/builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu"',
            build_iso_text,
        )
        self.assertIn(
            f'installer_ui_artifact_path="${{MARKLINUX_INSTALLER_UI_ARTIFACT:-$project/{expected_candidate_rel}}}"',
            deep_verify_text,
        )
        self.assertNotIn(
            'installer_ui_artifact_path="${MARKLINUX_INSTALLER_UI_ARTIFACT:-$project/builds/artifacts/mark-installer-ui-x86_64-unknown-linux-gnu}"',
            deep_verify_text,
        )
        self.assertIn(
            f'installer_ui_artifact="${{MARKLINUX_INSTALLER_UI_ARTIFACT:-$project/{expected_candidate_rel}}}"',
            preflight_text,
        )

        for script_name, script_body in (
            ("build-desktop-iso.sh", build_iso_text),
            ("verify-desktop-iso-deep.sh", deep_verify_text),
            ("verify-desktop-iso-preflight.sh", preflight_text),
        ):
            for required_sym in (
                "selectRootPartition",
                "selectInstallMode",
                "selectEfiPartition",
                "modifiedPartitions",
                "untouchedPartitions",
                "parseStorageTopologyJson",
                "existing_partition",
                "--inspect-storage",
            ):
                self.assertIn(
                    required_sym,
                    script_body,
                    f"{script_name} missing Dedicated OS Partition gate marker: {required_sym}",
                )

        # Deep ISO verifier must record installer UI + backend hashes in .manifest.json and verify launcher + polkit rule.
        for req_deep_tok in (
            "INSTALLER_UI_DEDICATED_PARTITION_GATE=PASS",
            '"installer_ui_sha256"',
            '"installer_backend_install_py_sha256"',
            '"installer_backend_partition_py_sha256"',
            "/usr/share/applications/mark-installer.desktop",
            "/etc/polkit-1/rules.d/49-marklinux-installer.rules",
        ):
            self.assertIn(req_deep_tok, deep_verify_text)

        # If the active Dedicated OS Partition candidate artifact has been compiled on disk,
        # verify its SHA-256 sidecar and Dedicated OS Partition ELF symbols + UTF-16LE markers.
        active_candidate = ROOT / expected_candidate_rel
        if active_candidate.is_file():
            active_sha_file = ROOT / f"{expected_candidate_rel}.sha256"
            self.assertTrue(active_sha_file.is_file() and active_sha_file.stat().st_size > 0)
            active_bytes = active_candidate.read_bytes()
            self.assertEqual(
                hashlib.sha256(active_bytes).hexdigest(),
                active_sha_file.read_text(encoding="utf-8").split()[0],
            )
            nm_bin = shutil.which("nm")
            sym_text = ""
            if nm_bin:
                nm_proc = subprocess.run(
                    [nm_bin, "-C", str(active_candidate)],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if nm_proc.returncode == 0 and nm_proc.stdout:
                    sym_text = nm_proc.stdout
            for sym in (
                "selectRootPartition",
                "selectInstallMode",
                "selectEfiPartition",
                "modifiedPartitions",
                "untouchedPartitions",
                "parseStorageTopologyJson",
            ):
                if sym_text:
                    self.assertIn(sym, sym_text)
                else:
                    self.assertIn(sym.encode("ascii"), active_bytes)
            for marker in ("existing_partition", "--inspect-storage"):
                self.assertIn(marker.encode("utf-16le"), active_bytes)

    def test_sddm_only_display_manager_cleanup_and_uwsm_suppression(self) -> None:
        desktop = set(parse_manifest(PROFILE_DESKTOP / "packages.x86_64"))
        self.assertIn("sddm", desktop)
        for forbidden_dm_pkg in (
            "lightdm",
            "lightdm-gtk-greeter",
            "lightdm-slick-greeter",
            "gdm",
            "lxdm",
            "greetd",
            "xfce4-session",
        ):
            self.assertNotIn(
                forbidden_dm_pkg,
                desktop,
                f"competing display manager / session package must not appear in desktop packages.x86_64: {forbidden_dm_pkg}",
            )

        sddm_conf_path = AIROOTFS / "etc/sddm.conf.d/10-marklinux.conf"
        self.assertTrue(sddm_conf_path.is_file(), "missing etc/sddm.conf.d/10-marklinux.conf")
        sddm_conf = sddm_conf_path.read_text(encoding="utf-8")
        self.assertIn("Current=maya", sddm_conf)
        self.assertIn("SessionDir=/usr/share/wayland-sessions", sddm_conf)
        self.assertTrue(sddm_conf.endswith("\n"))

        uwsm_hook = AIROOTFS / "etc/pacman.d/hooks/97-marklinux-sddm-sessions.hook"
        self.assertTrue(uwsm_hook.is_file(), "missing etc/pacman.d/hooks/97-marklinux-sddm-sessions.hook")
        self.assertIn("hyprland-uwsm.desktop", uwsm_hook.read_text(encoding="utf-8"))

        uwsm_path = AIROOTFS / "usr/share/marklinux/sddm/hyprland-uwsm.disabled.desktop"
        self.assertTrue(uwsm_path.is_file(), "missing usr/share/marklinux/sddm/hyprland-uwsm.disabled.desktop")
        uwsm_text = uwsm_path.read_text(encoding="utf-8")
        self.assertIn("Hidden=true", uwsm_text)
        self.assertIn("NoDisplay=true", uwsm_text)
        self.assertTrue(uwsm_text.endswith("\n"))
        self.assertFalse(
            (AIROOTFS / "usr/share/wayland-sessions/hyprland-uwsm.desktop").exists(),
            "airootfs must not collide directly with hyprland package's hyprland-uwsm.desktop; use ALPM hook",
        )

        for rel in (
            "etc/systemd/system/display-manager.service",
            "etc/systemd/system/graphical.target.wants/display-manager.service",
        ):
            link = AIROOTFS / rel
            self.assertTrue(link.is_symlink(), f"missing symlink {rel}")
            self.assertEqual(os.readlink(link), "/usr/lib/systemd/system/sddm.service")

        # No LightDM unit or configuration may exist anywhere in airootfs/.
        lightdm_paths = [
            p for p in AIROOTFS.rglob("*") if "lightdm" in p.name.lower()
        ]
        self.assertEqual(
            lightdm_paths,
            [],
            f"unexpected LightDM files/dirs found in airootfs/: {lightdm_paths}",
        )

    def test_no_proprietary_arm_translators_in_profile_or_build_gates(self) -> None:
        # (a) Zero proprietary ARM translator binaries or Waydroid runtime overlays may exist
        # anywhere under desktop airootfs/ or os/custom-repo/.
        forbidden_globs = (
            "*libndk_translation*",
            "*libhoudini*",
            "houdini",
            "houdini64",
            "ndk_translation_program_runner*",
        )
        for forbidden_overlay in (
            AIROOTFS / "var/lib/waydroid/overlay",
            AIROOTFS / "usr/share/waydroid-extra/images",
        ):
            self.assertFalse(
                forbidden_overlay.exists() or forbidden_overlay.is_symlink(),
                f"forbidden Waydroid overlay/images path found in airootfs: {forbidden_overlay}",
            )

        leaked_files: list[str] = []
        for scan_root in (AIROOTFS, ROOT / "os/custom-repo"):
            for path in scan_root.rglob("*"):
                lower_name = path.name.lower()
                if any(fnmatch.fnmatch(lower_name, pat) for pat in forbidden_globs):
                    leaked_files.append(str(path.relative_to(ROOT)))
        self.assertEqual(
            leaked_files,
            [],
            f"forbidden proprietary ARM translator artifacts found in repo/profile: {leaked_files}",
        )

        desktop_pkgs = parse_manifest(PROFILE_DESKTOP / "packages.x86_64")
        leaked_pkgs = [
            pkg
            for pkg in desktop_pkgs
            if re.search(r"(libndk|ndk[_-]translation|libhoudini|\bhoudini(64)?\b)", pkg, re.IGNORECASE)
        ]
        self.assertEqual(
            leaked_pkgs,
            [],
            f"forbidden proprietary ARM translator packages found in packages.x86_64: {leaked_pkgs}",
        )

        # (b) Both build-desktop-iso.sh and verify-desktop-iso-deep.sh must contain fail-closed
        # proprietary ARM translator leak guards.
        build_iso_text = (ROOT / "scripts/build/build-desktop-iso.sh").read_text(encoding="utf-8")
        for req_build_tok in (
            "check_no_proprietary_arm_translators",
            "libndk_translation.so",
            "libhoudini.so",
            "libhoudini*.so",
            "houdini",
            "houdini64",
            "ndk_translation_program_runner_binfmt_misc*",
            "/var/lib/waydroid/overlay",
        ):
            self.assertIn(
                req_build_tok,
                build_iso_text,
                f"build-desktop-iso.sh missing proprietary ARM translator leak guard marker: {req_build_tok}",
            )

        deep_verify_text = (ROOT / "scripts/build/verify-desktop-iso-deep.sh").read_text(encoding="utf-8")
        for req_deep_tok in (
            "/var/lib/waydroid/overlay",
            "/usr/lib/libndk_translation.so",
            "/usr/lib/libhoudini.so",
            "/usr/local/bin/houdini",
            "/usr/local/bin/houdini64",
            "/usr/share/waydroid-extra/images",
            '"proprietary_arm_translators_absent"',
        ):
            self.assertIn(
                req_deep_tok,
                deep_verify_text,
                f"verify-desktop-iso-deep.sh missing proprietary ARM translator EROFS probe/gate: {req_deep_tok}",
            )

        # (c) mark-arm-bridge must be staged cleanly as a Python management tool (0:0:755 in profiledef.sh)
        # without embedding any proprietary translator blobs.
        arm_bridge = AIROOTFS / "usr/local/bin/mark-arm-bridge"
        self.assertTrue(arm_bridge.is_file() and not arm_bridge.is_symlink(), "missing usr/local/bin/mark-arm-bridge")
        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        self.assertIn('["/usr/local/bin/mark-arm-bridge"]="0:0:755"', profiledef)
        self.assertIn('"airootfs/usr/local/bin/mark-arm-bridge"', build_iso_text)

        arm_bridge_bytes = arm_bridge.read_bytes()
        self.assertFalse(
            arm_bridge_bytes.startswith(b"\x7fELF"),
            "mark-arm-bridge must be a clean management script, not a compiled/embedded binary blob",
        )
        self.assertFalse(
            arm_bridge_bytes.startswith((b"PK\x03\x04", b"\x1f\x8b", b"\x28\xb5\x2f\xfd")),
            "mark-arm-bridge must not be or embed a compressed archive blob",
        )
        arm_bridge_text = arm_bridge_bytes.decode("utf-8")
        self.assertTrue(arm_bridge_text.startswith("#!/usr/bin/env python3"))
        ast.parse(arm_bridge_text, filename=str(arm_bridge))
        self.assertIn('"redistributable": False', arm_bridge_text)


if __name__ == "__main__":
    unittest.main()
