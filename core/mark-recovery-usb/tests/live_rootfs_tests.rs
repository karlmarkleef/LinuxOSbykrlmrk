//! Regression tests for the live rootfs account and graphical session.
//!
//! These tests inspect an extracted live rootfs (not Rust source strings).
//! Set `MARK_LIVE_ROOTFS_DIR` to the extracted airootfs directory to run them.

use std::fs;
use std::path::{Path, PathBuf};

fn rootfs() -> Option<PathBuf> {
    std::env::var_os("MARK_LIVE_ROOTFS_DIR").map(PathBuf::from)
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).expect("failed to read rootfs file")
}

fn read_link_target(root: &Path, relative: &str) -> PathBuf {
    // Read the link itself, never the target: unit enablement symlinks in the
    // rootfs are absolute and must not resolve against the build host.
    fs::read_link(root.join(relative))
        .unwrap_or_else(|error| panic!("expected symlink {relative} in rootfs: {error}"))
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .expect("expected path in rootfs")
        .permissions()
        .mode()
        & 0o7777
}

#[test]
fn live_account_is_provisioned_for_autologin() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    let passwd = read(root.join("etc/passwd"));
    let mark = passwd
        .lines()
        .find(|line| line.starts_with("mark:"))
        .expect("mark account missing from /etc/passwd");
    assert!(mark.contains(":1000:1000:"), "{mark}");
    assert!(mark.contains(":/home/mark:/bin/bash"), "{mark}");

    let shadow = read(root.join("etc/shadow"));
    let mark_shadow = shadow
        .lines()
        .find(|line| line.starts_with("mark:"))
        .expect("mark account missing from /etc/shadow");
    let password_field = mark_shadow.split(':').nth(1).unwrap_or("");
    assert!(
        password_field.is_empty() || password_field == "!",
        "live mark account must be passwordless/autologin, not password-locked"
    );

    assert!(root.join("home/mark").is_dir(), "home directory missing");
    assert!(
        root.join("home/mark/.config/hypr/hyprland.lua").is_file(),
        "live user Hyprland config missing"
    );
    assert!(root.join("usr/bin/Hyprland").is_file(), "Hyprland missing");
    assert!(
        root.join("usr/local/bin/mark-session").is_file(),
        "mark-session launcher missing"
    );
    assert!(
        root.join("usr/local/bin/mark-installer").is_file(),
        "installer entry point missing"
    );
}

#[test]
fn graphical_target_and_live_user_service_are_enabled() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    let default_target = read_link_target(&root, "etc/systemd/system/default.target");
    assert!(
        default_target
            .to_string_lossy()
            .contains("graphical.target"),
        "default target is {default_target:?}"
    );

    let service = read_link_target(
        &root,
        "etc/systemd/system/multi-user.target.wants/marklinux-live-user.service",
    );
    assert!(
        service
            .to_string_lossy()
            .contains("marklinux-live-user.service"),
        "live-user service is not enabled: {service:?}"
    );
}

#[test]
fn sddm_is_installed_and_autologins_into_mark_session() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    assert!(root.join("usr/bin/sddm").is_file(), "SDDM binary missing");
    assert!(
        root.join("usr/lib/systemd/system/sddm.service").is_file(),
        "SDDM service unit missing"
    );
    let display_manager = read_link_target(&root, "etc/systemd/system/display-manager.service");
    assert!(
        display_manager.to_string_lossy().contains("sddm.service"),
        "display-manager.service does not point at SDDM: {display_manager:?}"
    );
    let graphical_wants = read_link_target(
        &root,
        "etc/systemd/system/graphical.target.wants/display-manager.service",
    );
    assert!(
        graphical_wants.to_string_lossy().contains("sddm.service"),
        "SDDM is not wanted by graphical.target: {graphical_wants:?}"
    );

    let autologin = read(root.join("etc/sddm.conf.d/autologin.conf"));
    assert!(autologin.contains("User=mark"), "{autologin}");
    assert!(
        autologin.contains("Session=mark-hyprland.desktop"),
        "{autologin}"
    );
    assert!(autologin.contains("Relogin=false"), "{autologin}");

    // The default X11 greeter must be complete; the Qt6 greeter and Xorg are
    // the components SDDM actually uses with DisplayServer=x11.
    assert!(
        root.join("usr/bin/sddm-greeter-qt6").is_file(),
        "SDDM Qt6 greeter missing"
    );
    assert!(root.join("usr/bin/Xorg").is_file(), "Xorg missing");
    assert!(
        root.join("usr/lib/qt6/plugins/platforms/libqxcb.so")
            .is_file(),
        "Qt6 XCB platform plugin missing"
    );
    let default_conf = read(root.join("usr/lib/sddm/sddm.conf.d/default.conf"));
    assert!(
        default_conf.contains("DisplayServer=x11"),
        "SDDM is not configured for the X11 greeter"
    );
}

#[test]
fn hyprland_session_is_registered() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    let session = root.join("usr/share/wayland-sessions/mark-hyprland.desktop");
    assert!(session.is_file(), "Mark Hyprland wayland session missing");
    let contents = read(session);
    assert!(contents.contains("[Desktop Entry]"));
    assert!(contents.contains("Exec=/usr/local/bin/mark-session"));

    assert!(
        root.join("usr/share/wayland-sessions/hyprland.desktop")
            .is_file(),
        "packaged Hyprland session fallback missing"
    );
}

#[test]
fn live_user_service_is_executable_and_ordered_before_display_manager() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let script = root.join("usr/local/bin/marklinux-live-user");
    assert!(script.is_file());
    let contents = read(script);
    assert!(contents.contains("useradd"));
    assert!(contents.contains("passwd -d mark"));

    let unit = read(root.join("etc/systemd/system/marklinux-live-user.service"));
    assert!(
        unit.contains("Before=getty@tty1.service sddm.service"),
        "live-user service is not ordered before SDDM"
    );
}

#[test]
fn getty_autologin_does_not_race_the_display_manager() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    assert!(
        !root
            .join("etc/systemd/system/getty@tty1.service.d/autologin.conf")
            .exists(),
        "getty@tty1 autologin drop-in must not exist on the graphical live ISO"
    );
}

#[test]
fn live_account_has_sudo_for_the_installer() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let rule = root.join("etc/sudoers.d/10-live");
    let contents = read(rule.clone());
    assert!(
        contents.contains("mark ALL=(ALL:ALL) NOPASSWD: ALL"),
        "live sudo rule must grant passwordless elevation: {contents}"
    );
    assert!(
        contents.contains("installer removes this file"),
        "live sudo rule must document that the installer removes it: {contents}"
    );
    #[cfg(unix)]
    assert_eq!(mode(&rule), 0o440, "sudoers drop-in must be mode 0440");
}

#[cfg(unix)]
#[test]
fn privilege_transition_binaries_keep_setuid() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    // A recursive chown in the .14 build stripped every setuid/setgid bit.
    // These modes are required for sudo, su, passwd, mount, and polkit to work.
    for (path, expected) in [
        ("usr/bin/sudo", 0o4755),
        ("usr/bin/su", 0o4755),
        ("usr/bin/passwd", 0o4755),
        ("usr/bin/chfn", 0o4755),
        ("usr/bin/chsh", 0o4755),
        ("usr/bin/gpasswd", 0o4755),
        ("usr/bin/mount", 0o4755),
        ("usr/bin/umount", 0o4755),
        ("usr/bin/pkexec", 0o4755),
        ("usr/lib/dbus-daemon-launch-helper", 0o4110),
        ("usr/lib/Xorg.wrap", 0o4555),
    ] {
        let full = root.join(path);
        assert!(full.exists(), "{path} missing from rootfs");
        assert_eq!(mode(&full), expected, "{path} has the wrong mode");
    }
}

#[test]
fn mark_linux_identity_is_current_and_honest() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };

    let os_release = read(root.join("etc/os-release"));
    assert!(os_release.contains("NAME=\"Mark Linux\""), "{os_release}");
    assert!(
        os_release.contains("PRETTY_NAME=\"Mark Linux 0.0.3_dev\""),
        "{os_release}"
    );
    assert!(
        os_release.contains("VERSION_ID=\"0.0.3_dev\""),
        "{os_release}"
    );
    assert!(
        os_release.contains("BUILD_ID=\"021226_11911\""),
        "{os_release}"
    );
    assert!(
        !os_release.contains("Arch Linux"),
        "os-release must not present Arch Linux as the OS: {os_release}"
    );

    let issue = read(root.join("etc/issue"));
    assert!(issue.contains("Mark Linux 0.0.3_dev"), "{issue}");
    assert!(
        issue.contains("\\r"),
        "TTY banner must preserve the kernel release escape: {issue}"
    );
    assert!(!issue.contains("Arch Linux"), "{issue}");

    let motd = read(root.join("etc/motd"));
    assert!(motd.contains("Mark Linux 0.0.3_dev"), "{motd}");

    let lsb = read(root.join("etc/lsb-release"));
    assert!(lsb.contains("DISTRIB_ID=\"Mark Linux\""), "{lsb}");
    assert!(!lsb.contains("Arch Linux"), "{lsb}");
}

#[test]
fn apt_compatibility_layer_is_present_and_not_debian() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let apt = root.join("usr/local/bin/apt");
    assert!(apt.is_file(), "apt compatibility layer missing");
    #[cfg(unix)]
    assert_ne!(mode(&apt) & 0o111, 0, "apt wrapper must be executable");

    let contents = read(apt);
    assert!(contents.contains("pacman"), "apt must map to pacman");
    assert!(
        contents.contains("compatibility layer"),
        "apt must describe itself as a compatibility layer"
    );
    assert!(
        !contents.contains("dpkg"),
        "apt must not pretend to be Debian dpkg"
    );
    assert!(
        contents.contains("-Syu"),
        "apt upgrade must perform a full Arch system upgrade"
    );
    assert!(
        contents.contains("Debian .deb packages are not supported"),
        "apt must document that .deb packages are unsupported"
    );
}

#[test]
fn session_launcher_has_vmware_software_fallback() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let contents = read(root.join("usr/local/bin/mark-session"));
    assert!(contents.contains("vmware_guest"), "{contents}");
    assert!(contents.contains("LIBGL_ALWAYS_SOFTWARE=1"), "{contents}");
    assert!(contents.contains("GALLIUM_DRIVER=llvmpipe"), "{contents}");
}

#[test]
fn kernel_modules_match_the_iso_kernel() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let expected =
        std::env::var("MARK_EXPECTED_KERNEL").unwrap_or_else(|_| "7.3.6-arch1-1".to_string());
    let modules = root.join("usr/lib/modules");
    let mut found = Vec::new();
    for entry in fs::read_dir(&modules).expect("kernel modules directory missing") {
        let entry = entry.expect("failed to read kernel module entry");
        if entry.path().is_dir() {
            found.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    assert!(
        found.iter().any(|name| name == &expected),
        "rootfs modules {found:?} do not match ISO kernel {expected}"
    );
}

#[test]
fn mark_account_is_in_required_groups() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    let group = read(root.join("etc/group"));
    for name in [
        "wheel", "audio", "input", "optical", "render", "storage", "video",
    ] {
        let line = group
            .lines()
            .find(|line| line.starts_with(&format!("{name}:")))
            .unwrap_or_else(|| panic!("group {name} missing"));
        let members = line.rsplit(':').next().unwrap_or("");
        assert!(
            members.split(',').any(|member| member == "mark"),
            "mark is not a member of {name}: {line}"
        );
    }
}

#[test]
fn live_network_services_are_enabled() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    for (link, target) in [
        (
            "etc/systemd/system/multi-user.target.wants/NetworkManager.service",
            "NetworkManager.service",
        ),
        (
            "etc/systemd/system/multi-user.target.wants/systemd-resolved.service",
            "systemd-resolved.service",
        ),
    ] {
        let resolved = read_link_target(&root, link);
        assert!(
            resolved.to_string_lossy().contains(target),
            "{link} -> {resolved:?}"
        );
    }
    assert_eq!(
        read_link_target(&root, "etc/resolv.conf"),
        PathBuf::from("/run/systemd/resolve/stub-resolv.conf")
    );
}

#[test]
fn installer_runtime_tools_are_present() {
    let Some(root) = rootfs() else {
        eprintln!("Skipping: set MARK_LIVE_ROOTFS_DIR");
        return;
    };
    for tool in [
        "arch-chroot",
        "genfstab",
        "sgdisk",
        "parted",
        "mkfs.btrfs",
        "mkfs.ext4",
        "mkfs.fat",
        "mkswap",
        "wipefs",
        "rsync",
        "tar",
        "zenity",
        "pkexec",
        "grub-install",
        "grub-mkconfig",
        "mkinitcpio",
        "useradd",
        "chpasswd",
    ] {
        assert!(
            root.join("usr/bin").join(tool).exists() || root.join("usr/sbin").join(tool).exists(),
            "installer tool {tool} missing from live rootfs"
        );
    }
    assert!(root.join("usr/share/marklinux/installer/gui.py").is_file());
    assert!(
        root.join("usr/share/marklinux/installer/install.py")
            .is_file()
    );
    let polkit = read(root.join("etc/polkit-1/rules.d/49-marklinux-installer.rules"));
    assert!(polkit.contains("/usr/local/bin/mark-install"), "{polkit}");
}
