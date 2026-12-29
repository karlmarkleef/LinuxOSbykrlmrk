# MAI — Native Arch ISO Integration & Live Runtime Validation Report

**Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, dirty working tree)
**Project Identity**: `0.0.3_dev` (`BUILD_ID = 021226_11911`)
**Host Inspected**: `Debian GNU/Linux 13 (trixie)`, kernel `6.18.54.1-microsoft-standard-WSL2 x86_64`, `22 GiB` free on `/mnt/h`

---

## 1. Capability Classification Matrix

| Capability | Status | Evidence / Blocker |
|---|---|---|
| Rust source | **SOURCE IMPLEMENTED** | Active 5-crate `android/` workspace + desktop scripts + MIME/systemd overlay |
| Compilation | **COMPILED** | Offline `--locked --offline` release build with repo-local `rustc 1.89.0` (`9ed7bc57ce7d822aa60e87cac535fe930ce3a582037d784bcd5328b15b39a1bd`) |
| Unit tests | **UNIT TESTED** | `317 passed, 0 failed, 2 pre-existing ignored` (`309` unit/integration incl. `10/10` Google `apksigner` 36.1.0 vectors + `8` doctests) |
| Mock integration | **MOCK INTEGRATION TESTED** | `40/40` in `tests/test_mai_apk_review_install.py` + `verify-desktop-iso-preflight.sh` dry-run staging + `update-mime-database -V` |
| APK pipeline | **END-TO-END MOCK VERIFIED** | `16/16` in `tests/test_mai_e2e.py` against release `mai-package-service` binary + mock `waydroid`/Android PM |
| ISO profile | **SOURCE VERIFIED** | Desktop overlay, `profiledef.sh` `0:0:755` modes, `marklinux-live-user` MIME/desktop cache refresh, `build-desktop-iso.sh` dry-run staging verified; non-MAI desktop profile issues documented below |
| ISO build | **BLOCKED** *(not `ISO BUILT`)* | Current Debian 13 WSL2 host lacks `mkarchiso`, `pacman`, `pacstrap`, `arch-chroot`, `mkinitcpio`, `syslinux`, `bsdtar`; privileged mounts/`arch-chroot`/`pacstrap` on host are forbidden by safety boundaries and `/mnt/h` is 9P NTFS |
| ISO boot | **NOT TESTED** *(BLOCKED by ISO build & VM boundary)* | No new MAI-integrated desktop ISO built yet; VMware/VM modification forbidden |
| Binder | **BLOCKED** *(not `LIVE KERNEL VERIFIED`)* | Host WSL2 kernel has no `/dev/binder*` and no `binderfs` in `/proc/filesystems`; desktop ISO `packages.x86_64` currently selects stock Arch `linux` (lacks Binder) instead of `linux-zen` or packaged LEOS M4.18.9D kernel |
| Waydroid | **BLOCKED** *(not `LIVE RUNTIME VERIFIED`)* | `waydroid` not installed on host; host LXC / real Waydroid forbidden; not yet booted in target Arch ISO |
| Android PM | **BLOCKED** *(not `LIVE PACKAGE MANAGER VERIFIED`)* | Depends on live Waydroid + Binder-enabled kernel boot |
| APK installation | **NOT TESTED** *(not `LIVE APK INSTALL VERIFIED`)* | Depends on live Android PM readiness; 16-step live validation protocol documented below |
| Desktop lifecycle | **NOT TESTED** *(not `LIVE DESKTOP INTEGRATION VERIFIED`)* | Depends on live ISO boot (SDDM + Hyprland + Thunar + Waydroid) |

---

## 2. Live Runtime Dependency Chain Audit (Phase E)

| Layer | Requirement | Current State | Action Needed for Live ISO |
|---|---|---|---|
| 1. Kernel support | `CONFIG_ANDROID_BINDER_IPC=y`, `CONFIG_ANDROID_BINDERFS=y`, `CONFIG_ANDROID_BINDER_DEVICES="binder,hwbinder,vndbinder"`, `CONFIG_USER_NS=y`, `CONFIG_MEMCG=y`, `CONFIG_BRIDGE=y`, `CONFIG_VETH=y`, `CONFIG_OVERLAY_FS=y`, `CONFIG_EROFS_FS=y` | Desktop ISO `packages.x86_64` specifies stock Arch `linux` (does **not** enable Binder IPC/BinderFS). Custom LEOS kernel fragment `kernel/configs/leos-m4.18.9d.fragment` validates all required symbols on Linux 6.6.164 (`kernel/linux-gregkh`), but is not yet packaged into `packages.x86_64`. | Image-level change (with bootloader/profile authorization): either switch ISO kernel from `linux` to official Arch `linux-zen` (updating `grub.cfg`, `loopback.cfg`, `efiboot`, `syslinux`, and `nvidia-open` -> `nvidia-open-dkms`/`linux-zen-headers`) OR package the validated M4.18.9D LEOS kernel into a local Arch repo consumed by `pacman.conf`. |
| 2. Device availability | `/dev/binderfs` mounted or `/dev/binder`, `/dev/hwbinder`, `/dev/vndbinder` created by kernel/Waydroid | Absent on host (`NO_HOST_BINDER_DEVICES`, `NO_BINDERFS_IN_PROC_FILESYSTEMS`). | Automatically provided once booted on a Binder-enabled kernel (`linux-zen` or M4.18.9D LEOS kernel). |
| 3. LXC runtime | `lxc` package + unprivileged/container namespaces + bridge/veth | `lxc` not listed in `packages.x86_64` (optional runtime dependency alongside `waydroid` so missing Waydroid never blocks desktop boot). | Install `waydroid` + `lxc` on live/installed system (`sudo pacman -S waydroid lxc`) or include in an explicit MAI-runtime ISO variant. |
| 4. Waydroid initialization | `sudo waydroid init` (AOSP Vanilla `x86_64` image; no proprietary GAPPS) | Not executed (forbidden on host). | Run `sudo waydroid init` inside booted target Linux VM/hardware. |
| 5. Android framework boot | `waydroid-container.service` + `waydroid session start` (via `mai-package-service`) | Verified against mock CLI only (`END-TO-END MOCK VERIFIED`). | Verify `mai-package-service diagnostics` and `systemctl --user status mai-package-service.service` on live target. |
| 6. Android Package Manager readiness | `waydroid shell -- pm list packages --user 0 --show-versioncode` & `pm query-activities` | Verified against mock CLI only. | Verify authoritative PM responses and `AppRegistry` reconciliation on live target. |

---

## 3. Real APK Lifecycle Validation Protocol (Phase F — Ready for Live Target)

Once a real desktop ISO with a Binder-enabled kernel boots into Hyprland with Waydroid initialized (`sudo waydroid init`), execute all 16 live checks using an open-source, clean `x86_64`/pure-DEX APK (e.g., F-Droid client or a locally built open-source sample APK signed with v2/v3):

1. Confirm `xdg-mime query filetype sample.apk` returns `application/vnd.android.package-archive`.
2. Double-click `sample.apk` in Thunar; confirm `mark-apk-review-install` opens Zenity review modal.
3. Verify modal displays accurate package name, version, APK SHA-256, signer cert SHA-256, requested permissions, and Android PM grant disclaimer.
4. Click **Cancel**; confirm exit `130`, `waydroid shell -- pm list packages --user 0` unchanged, and `mark-apk list` unchanged.
5. Re-open and click **Install**; confirm `mai-package-service.service` starts on demand via `systemctl --user`.
6. Confirm Waydroid receives the private `0700`/`0600` staged APK copy.
7. Confirm Android PM reports `package:<pkg> versionCode:<vc>`.
8. Confirm `$XDG_STATE_HOME/mai/app_registry.json` records `install_state: "installed"` with matching version and signer SHA-256.
9. Confirm `mark-android-launch --list` displays the package.
10. Launch via `mark-android-launch --app <pkg>`; verify Android app window opens in Hyprland.
11. Verify window resize/focus/input lifecycle under Hyprland.
12. Close the app window; verify desktop/Hyprland/Quickshell remain stable.
13. Reopen via `mark-android-launch --app <pkg>`; verify clean relaunch.
14. Uninstall via `mark-apk uninstall <pkg>`.
15. Confirm `waydroid shell -- pm list packages --user 0` reports package absent.
16. Confirm `mark-apk list` and `mark-android-launch --list` no longer show the package and `mark-android-launch --app <pkg>` fails closed.

---

## 4. ARM Compatibility Assessment (Phase G)

| Target APK ABI | MAI / Waydroid Status | Technical & Legal Assessment |
|---|---|---|
| Pure Dalvik/ART (DEX-only, no `lib/` native `.so`) | **SUPPORTED (Source/Mock Verified)** | Architecture-independent; executes natively on x86_64 ART with zero translation overhead. |
| Native `x86_64` (and `x86`) | **PRIMARY SUPPORTED TARGET (Source/Mock Verified)** | Native execution inside x86_64 Waydroid AOSP image (`ro.product.cpu.abilist` includes `x86_64,x86`). |
| Native `arm64-v8a` / `armeabi-v7a` only | **UNSUPPORTED / NOT TESTED** | `mark-apk-inspector` flags `needs_arm_translation: true` in review UI; `WaydroidPackageBackend::install()` queries `ro.product.cpu.abilist` and **fails closed** (`UnsupportedArchitecture`) when the Android runtime does not advertise the APK's ABI. |

- **Redistributability**: `libndk_translation` (Google/ChromeOS) and `libhoudini` (Intel) are proprietary, non-redistributable binaries and **must not** be downloaded or embedded in the distributable Mark Linux ISO.
- **Performance & Scope**: No self-written ARM translator is permitted. Open-source dynamic translation layers are unintegrated in stock Waydroid and impose significant CPU/JNI/graphics overhead. Native `x86_64` and architecture-independent DEX APKs remain the priority baseline; ARM translation remains out of scope for the distributable ISO unless a legitimate redistributable component is separately evaluated and live-tested.
