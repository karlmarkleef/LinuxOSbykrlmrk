"""Read-only validation for checked-in Mark Linux source and profile data."""

from __future__ import annotations

import json
import ast
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib


ROOT = pathlib.Path(__file__).resolve().parents[1]
PROFILE_BASE = ROOT / "os/arch-base/profiles/base"
PROFILE_DESKTOP = ROOT / "os/arch-base/profiles/desktop"


def check(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)
    print(f"PASS {message}")


def manifest(path: pathlib.Path) -> list[str]:
    return [line.strip() for line in path.read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.lstrip().startswith("#")]


def shell_validator() -> pathlib.Path | None:
    git_bash = (pathlib.Path(r"C:\Program Files\Git\bin\bash.exe"),
                pathlib.Path(r"C:\Program Files (x86)\Git\bin\bash.exe"))
    for path in git_bash:
        if path.is_file():
            return path
    found = shutil.which("bash") or shutil.which("bash.exe")
    if not found:
        return None
    path = pathlib.Path(found)
    # Windows' system32 bash.exe is the WSL launcher, not a Bash interpreter.
    if "system32" in {part.casefold() for part in path.parts}:
        return None
    return path


def is_shell_script(path: pathlib.Path) -> bool:
    """Return whether a file has a shell interpreter in its shebang."""
    try:
        with path.open("rb") as stream:
            shebang = stream.readline(256).lower()
    except OSError:
        return False
    return shebang.startswith(b"#!") and (b"bash" in shebang or b"/sh" in shebang)


def main() -> int:
    version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    build_id = (ROOT / "BUILD_ID").read_text(encoding="utf-8").strip()
    expected_identity = f"{version}_{build_id}"

    for profile in (PROFILE_BASE, PROFILE_DESKTOP):
        definition = (profile / "profiledef.sh").read_text(encoding="utf-8")
        match = re.search(r'^iso_version="([^"]+)"$', definition, re.MULTILINE)
        check(match is not None and match.group(1) == expected_identity,
              f"{profile.name} ISO identity matches VERSION and BUILD_ID")
        etc_osrel = profile / "airootfs/etc/os-release"
        hook_osrel = profile / "airootfs/etc/pacman.d/hooks/99-marklinux-os-release.hook"
        static_lib_osrel = profile / "airootfs/usr/lib/os-release"
        check(etc_osrel.is_file() and hook_osrel.is_file() and not static_lib_osrel.exists(),
              f"{profile.name} overlay defines /etc/os-release and ALPM sync hook (no pacstrap conflict on /usr/lib/os-release)")
        etc_text = etc_osrel.read_text(encoding="utf-8")
        hook_text = hook_osrel.read_text(encoding="utf-8")
        check("/usr/bin/install -Dm644 /etc/os-release /usr/lib/os-release" in hook_text,
              f"{profile.name} ALPM hook syncs /etc/os-release to /usr/lib/os-release")
        check(
            f'PRETTY_NAME="Mark Linux {version}"' in etc_text
            and f'VERSION="{version}"' in etc_text
            and f'VERSION_ID="{version}"' in etc_text
            and f'BUILD_ID="{build_id}"' in etc_text
            and "ID=marklinux" in etc_text,
            f"{profile.name} os-release matches VERSION ({version}) and BUILD_ID ({build_id})",
        )

    desktop_lsb = (PROFILE_DESKTOP / "airootfs/etc/marklinux-lsb-release").read_text(encoding="utf-8")
    desktop_lsb_hook = (
        PROFILE_DESKTOP / "airootfs/etc/pacman.d/hooks/98-marklinux-lsb-release.hook"
    ).read_text(encoding="utf-8")
    check(
        "Target = lsb-release" in desktop_lsb_hook
        and "/usr/bin/install -Dm644 /etc/marklinux-lsb-release /etc/lsb-release" in desktop_lsb_hook,
        "desktop ALPM hook syncs /etc/marklinux-lsb-release to /etc/lsb-release",
    )
    check(
        not (PROFILE_DESKTOP / "airootfs/etc/lsb-release").exists(),
        "desktop overlay has no static /etc/lsb-release colliding with lsb-release package",
    )
    desktop_issue = (PROFILE_DESKTOP / "airootfs/etc/issue").read_text(encoding="utf-8")
    desktop_motd = (PROFILE_DESKTOP / "airootfs/etc/motd").read_text(encoding="utf-8")
    desktop_plan = (PROFILE_DESKTOP / "airootfs/usr/share/marklinux/installer/plan.py").read_text(encoding="utf-8")
    check(
        f'DISTRIB_RELEASE="{version}"' in desktop_lsb
        and f'DISTRIB_DESCRIPTION="Mark Linux {version}"' in desktop_lsb
        and f"Mark Linux {version}" in desktop_issue
        and f"Mark Linux {version} (build {build_id})" in desktop_motd,
        "desktop lsb-release, issue, and motd match VERSION and BUILD_ID",
    )
    check(
        "0.0.1_dev" not in desktop_plan
        and "0.0.2_dev" not in desktop_plan
        and "1101126_1" not in desktop_plan
        and "201126_021" not in desktop_plan,
        "desktop installer plan.py contains no stale 0.0.1_dev/0.0.2_dev version literals",
    )

    base_packages = manifest(ROOT / "os/packages/base.x86_64")
    desktop_packages = manifest(ROOT / "os/packages/desktop.x86_64")
    check(len(base_packages) == len(set(base_packages)), "base package manifest has no duplicates")
    check(len(desktop_packages) == len(set(desktop_packages)), "desktop add-on manifest has no duplicates")
    check(manifest(PROFILE_BASE / "packages.x86_64") == base_packages,
          "base ArchISO profile matches its package manifest")
    check(manifest(PROFILE_DESKTOP / "packages.x86_64") == desktop_packages,
          "desktop ArchISO profile matches desktop package manifest")
    check((set(base_packages) - {"linux"}) <= set(desktop_packages),
          "desktop ArchISO profile includes all non-kernel base packages")
    check("linux-zen" in desktop_packages and "linux" not in desktop_packages,
          "desktop ArchISO profile uses single Binder-enabled linux-zen kernel")
    check({"hyprland", "quickshell", "sddm", "hyprpaper", "linux-zen",
           "linux-zen-headers", "nvidia-open-dkms", "amd-ucode", "intel-ucode",
           "lxc", "waydroid", "unzip", "zip"}
          <= set(desktop_packages),
          "desktop set includes session, display manager, Binder kernel, microcode, Waydroid/LXC, and archive tools")
    boot_configs = [
        PROFILE_DESKTOP / "syslinux/syslinux-linux.cfg",
        PROFILE_DESKTOP / "grub/grub.cfg",
        PROFILE_DESKTOP / "grub/loopback.cfg",
        PROFILE_DESKTOP / "efiboot/loader/entries/01-archiso-linux.conf",
    ]
    check(all("/boot/amd-ucode.img" in path.read_text(encoding="utf-8")
              and "/boot/intel-ucode.img" in path.read_text(encoding="utf-8")
              and "/boot/%ARCH%/amd-ucode.img" not in path.read_text(encoding="utf-8")
              and "/vmlinuz-linux-zen" in path.read_text(encoding="utf-8")
              and "/initramfs-linux-zen.img" in path.read_text(encoding="utf-8")
              for path in boot_configs),
          "BIOS and UEFI configs use linux-zen and actual Intel/AMD microcode paths")

    rootfs = PROFILE_DESKTOP / "airootfs"
    generated_python_cache = list(rootfs.rglob("__pycache__")) + list(rootfs.rglob("*.pyc"))
    check(not generated_python_cache,
          "desktop ISO overlay contains no generated Python bytecode caches")
    python_files = [
        rootfs / "usr/share/marklinux/installer/plan.py",
        rootfs / "usr/share/marklinux/installer/gui.py",
        ROOT / "installer/core/install.py",
        ROOT / "installer/core/partition.py",
        ROOT / "installer/tests/test_plan.py",
        ROOT / "installer/tests/test_partition.py",
        ROOT / "installer/tests/test_install.py",
    ]
    for path in python_files:
        ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    check(all(path.is_file() for path in python_files),
          "installer Python sources parse")

    gui_tree = ast.parse((rootfs / "usr/share/marklinux/installer/gui.py").read_text(encoding="utf-8"))
    prompt_capture_flags = []
    for node in ast.walk(gui_tree):
        if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Name) or node.func.id != "zenity":
            continue
        if not node.args or not isinstance(node.args[0], ast.Constant):
            continue
        if node.args[0].value not in ("--entry", "--password"):
            continue
        prompt_capture_flags.append(any(
            keyword.arg == "capture"
            and isinstance(keyword.value, ast.Constant)
            and keyword.value.value is True
            for keyword in node.keywords
        ))
    check(prompt_capture_flags and all(prompt_capture_flags),
          "installer entry and password prompts capture their values")

    gui_text = (rootfs / "usr/share/marklinux/installer/gui.py").read_text(encoding="utf-8")
    backend_match = re.search(r'"pkexec",\s*"([^"]+)"', gui_text)
    check(backend_match is not None, "installer GUI invokes the privileged backend through pkexec")
    backend_path = backend_match.group(1)
    check((rootfs / backend_path.lstrip("/")).is_file(),
          f"installer backend exists in the live overlay: {backend_path}")
    polkit_text = (rootfs / "etc/polkit-1/rules.d/49-marklinux-installer.rules").read_text(encoding="utf-8")
    check(f'"{backend_path}"' in polkit_text,
          "polkit rule authorizes the exact installer backend path")

    install_source = (ROOT / "installer/core/install.py").read_text(encoding="utf-8")
    bootloader_source = install_source.split("def _install_bootloader", 1)[1].split("def _verify", 1)[0]
    check(
        bootloader_source.index('grub-install", "--target=i386-pc"')
        < bootloader_source.index('"/usr/bin/grub-mkconfig"'),
        "bootloader files are installed before grub-mkconfig runs",
    )

    json_files = sorted(rootfs.rglob("*.jsonc"))
    for path in json_files:
        json.loads(path.read_text(encoding="utf-8"))
    check(bool(json_files), f"{len(json_files)} JSON configuration file(s) parse")

    toml_files = sorted(rootfs.rglob("*.toml"))
    for path in toml_files:
        tomllib.loads(path.read_text(encoding="utf-8"))
    check(bool(toml_files), f"{len(toml_files)} TOML configuration file(s) parse")

    profiles_path = ROOT / "desktop/motion/performance-profiles.toml"
    profiles = tomllib.loads(profiles_path.read_text(encoding="utf-8"))
    required = {"animations_enabled", "blur_enabled", "shadow_enabled", "rounding",
                "gaps_in", "gaps_out", "active_opacity", "inactive_opacity", "animation_speed"}
    check(set(profiles["profiles"]) == {"ultra-lite", "balanced", "cinematic", "custom"},
          "four named motion profiles are defined")
    check(all(set(values) == required for values in profiles["profiles"].values()),
          "each motion profile defines all values consumed by mark-profile")

    compat_db_path = ROOT / "windows" / "compatibility-database" / "games.json"
    check(compat_db_path.is_file(), "game compatibility database file exists")
    compat_db = json.loads(compat_db_path.read_text(encoding="utf-8"))
    check(compat_db.get("schema_version") == 1, "game compatibility database declares schema version 1")
    check(isinstance(compat_db.get("entries"), list) and len(compat_db["entries"]) > 0,
          "game compatibility database defines entries")
    valid_statuses = {
        "supported",
        "partially_supported",
        "unsupported",
        "requires_official_developer_support",
    }
    for entry in compat_db["entries"]:
        check(entry.get("status") in valid_statuses,
              f"game compatibility database entry has a valid status: {entry.get('game_id')}")
        check(isinstance(entry.get("graphics"), dict),
              f"game compatibility database entry declares graphics: {entry.get('game_id')}")
        check(isinstance(entry["graphics"].get("vulkan"), bool),
              f"game compatibility database entry declares a Vulkan graphics layer: {entry.get('game_id')}")

    mcp_manifest = rootfs / "usr/share/marklinux/mcp/dependencies.json"
    check(mcp_manifest.is_file(), "desktop ISO overlay carries the MCP dependency manifest")
    mcp_manifest_data = json.loads(mcp_manifest.read_text(encoding="utf-8"))
    check(mcp_manifest_data.get("schema_version") == 1,
          "MCP dependency manifest declares schema version 1")
    check(isinstance(mcp_manifest_data.get("sets"), list) and len(mcp_manifest_data["sets"]) > 0,
          "MCP dependency manifest defines dependency sets")

    shadow = (rootfs / "etc/shadow").read_text(encoding="utf-8").splitlines()
    check(bool(shadow) and shadow[0].startswith("root:!:"), "desktop live root password is locked")
    check(all(len(line.split(":")) == 9 for line in shadow if line),
          "desktop live /etc/shadow entries have valid 9-field format")
    for name in ("mark-welcome", "mark-quick-settings", "mark-profile-menu",
                 "mark-profile", "mark-effects-toggle", "marklinux-live-user",
                 "mark-hardware-report", "mark-installer", "mark-pacman-keyring-repair",
                 "mark-windows-vm", "mark-windows-apps", "mark-android-launch",
                 "mark-adobe-compat"):
        check((rootfs / "usr/local/bin" / name).is_file(), f"desktop command exists: {name}")

    # mkarchiso copies the overlay with --no-preserve=mode, so commands not
    # listed in file_permissions end up non-executable in the ISO.
    profiledef_text = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
    listed_commands = set(re.findall(
        r'\["(/usr/local/bin/[^"]+)"\]="0:0:755"', profiledef_text))
    overlay_commands = {
        f"/usr/local/bin/{path.name}" for path in (rootfs / "usr/local/bin").iterdir()
        if path.is_file()
    }
    staged_commands = {
        "/usr/local/bin/mai-package-service",
        "/usr/local/bin/mai-bluetooth-bridge",
        "/usr/local/bin/mark-hardware",
        "/usr/local/bin/mark-runtime",
        "/usr/local/bin/mark-pe-inspect",
        "/usr/local/bin/mark-apk-inspect",
        "/usr/local/bin/mark-android-manager",
        "/usr/local/bin/mark-apk",
        "/usr/local/bin/leos-terminal",
        "/usr/local/bin/leos-notepad",
        "/usr/local/bin/leos-notification-center",
        "/usr/local/bin/leos-paint",
        "/usr/local/bin/leos-screenshot",
        "/usr/local/bin/mark-installer-ui",
    }
    missing_permissions = (overlay_commands | staged_commands) - listed_commands
    check(not missing_permissions,
          "desktop overlay and staged commands declare executable permissions"
          + (f": {sorted(missing_permissions)}" if missing_permissions else ""))

    # UI consistency checks: zero legacy 0.0.1_dev binaries, zero competing ii shell,
    # mark-welcome uses leos-terminal, and every .desktop Exec target exists or is staged.
    check(
        not (rootfs / "usr/local/bin/mark-settings").exists()
        and not (rootfs / "usr/local/bin/mark-power-menu").exists(),
        "desktop overlay contains no legacy excluded mark-settings or mark-power-menu binaries",
    )
    check(
        not (rootfs / "etc/skel/.config/quickshell/ii").exists(),
        "desktop overlay contains no competing quickshell/ii config (Caelestia is sole shell)",
    )
    welcome_src = (rootfs / "usr/local/bin/mark-welcome").read_text(encoding="utf-8")
    check("leos-terminal" in welcome_src and '"Terminal") foot' not in welcome_src,
          "mark-welcome launches leos-terminal instead of foot")
    installer_wrapper_src = (rootfs / "usr/local/bin/mark-installer").read_text(encoding="utf-8")
    check("/usr/local/bin/mark-installer-ui" in installer_wrapper_src,
          "mark-installer launches modern Qt6/QML mark-installer-ui frontend")
    localtime_link = rootfs / "etc/localtime"
    check(localtime_link.is_symlink() and str(localtime_link.readlink()) == "/usr/share/zoneinfo/UTC",
          "desktop live overlay defines /etc/localtime -> /usr/share/zoneinfo/UTC")
    vconsole_path = rootfs / "etc/vconsole.conf"
    check(vconsole_path.is_file() and "KEYMAP=us" in vconsole_path.read_text(encoding="utf-8"),
          "desktop live overlay defines /etc/vconsole.conf with KEYMAP=us")
    firstboot_dropin = rootfs / "etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf"
    firstboot_text = firstboot_dropin.read_text(encoding="utf-8") if firstboot_dropin.is_file() else ""
    firstboot_active = "\n".join(
        line.strip() for line in firstboot_text.splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    )
    check(
        firstboot_dropin.is_file()
        and "ExecStart=" in firstboot_active.splitlines()
        and "StandardInput=null" in firstboot_active
        and "--welcome=no" in firstboot_active
        and "--chrome=no" in firstboot_active
        and "--prompt-" not in firstboot_active,
        "desktop overlay suppresses interactive systemd-firstboot TUI non-interactively",
    )
    broken_desktop_entries = []
    available_execs = {p.name for p in (rootfs / "usr/local/bin").iterdir() if p.is_file()} | {
        p.rsplit("/", 1)[-1] for p in staged_commands
    }
    for desktop_file in sorted((rootfs / "usr/share/applications").glob("*.desktop")):
        for line in desktop_file.read_text(encoding="utf-8").splitlines():
            if line.startswith("Exec="):
                cmd = line.split("=", 1)[1].strip().split()[0]
                cmd_name = pathlib.Path(cmd).name
                if cmd_name not in available_execs:
                    broken_desktop_entries.append(f"{desktop_file.name}:{cmd}")
                break
    check(not broken_desktop_entries,
          "all desktop overlay .desktop entries resolve to valid overlay or staged executables"
          + (f": {broken_desktop_entries}" if broken_desktop_entries else ""))

    bash = shell_validator()
    if bash:
        shell_files = [PROFILE_BASE / "profiledef.sh", PROFILE_DESKTOP / "profiledef.sh"]
        shell_files += sorted((ROOT / "scripts/build").glob("*.sh"))
        shell_files += sorted(
            path for path in (rootfs / "usr/local/bin").glob("mark-*")
            if is_shell_script(path)
        )
        shell_files.append(rootfs / "usr/local/bin/marklinux-live-user")
        shell_files.append(rootfs / "etc/skel/.bash_profile")
        for path in shell_files:
            result = subprocess.run([str(bash), "-n", str(path)],
                                    capture_output=True, text=True, timeout=20)
            check(result.returncode == 0,
                  f"shell syntax passes: {path.relative_to(ROOT)}" if result.returncode == 0
                  else f"shell syntax failed: {path.relative_to(ROOT)}: {result.stderr.strip()}")
        mcp_scripts = [
            ROOT / "android/container-manager/mark-android-manager",
            ROOT / "android/package-manager/mark-apk",
        ]
        for path in mcp_scripts:
            check(path.is_file(), f"MCP script exists: {path.relative_to(ROOT)}")
            result = subprocess.run([str(bash), "-n", str(path)],
                                    capture_output=True, text=True, timeout=20)
            check(result.returncode == 0,
                  f"shell syntax passes: {path.relative_to(ROOT)}" if result.returncode == 0
                  else f"shell syntax failed: {path.relative_to(ROOT)}: {result.stderr.strip()}")
    else:
        print("SKIP bash syntax checks (Git Bash or bash is not installed)")

    if any(path.exists() for path in (ROOT / "builds/iso").glob("*.iso")):
        print("NOTE ISO artifacts are generated outputs and are validated separately.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (AssertionError, KeyError, json.JSONDecodeError, tomllib.TOMLDecodeError) as exc:
        print(f"FAIL {exc}", file=sys.stderr)
        sys.exit(1)
