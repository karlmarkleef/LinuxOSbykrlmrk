#!/usr/bin/env bash
set -Eeuo pipefail
project="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
export TMPDIR="$project/builds/tmp"
mkdir -p "$TMPDIR"
export MARKLINUX_PROFILE="$project/os/arch-base/profiles/desktop"
artifact="$project/builds/artifacts/mark-hardware-x86_64-unknown-linux-gnu"
staged_binary="$MARKLINUX_PROFILE/airootfs/usr/local/bin/mark-hardware"
default_mai_artifact="$project/builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu"
mai_artifact="${MAI_ARTIFACT_PATH:-$default_mai_artifact}"
if [[ "$mai_artifact" != /* ]]; then
  mai_artifact="$project/$mai_artifact"
fi
mai_manifest="$project/builds/artifacts/mai-release-manifest.json"
mai_staged_binary="$MARKLINUX_PROFILE/airootfs/usr/local/bin/mai-package-service"
default_mai_bt_artifact="$project/builds/artifacts/candidates/mai-remediation/mai-bluetooth-bridge-x86_64-unknown-linux-gnu"
mai_bt_artifact="${MAI_BT_ARTIFACT_PATH:-$default_mai_bt_artifact}"
if [[ "$mai_bt_artifact" != /* ]]; then
  mai_bt_artifact="$project/$mai_bt_artifact"
fi
mai_bt_staged_binary="$MARKLINUX_PROFILE/airootfs/usr/local/bin/mai-bluetooth-bridge"
mai_bt_staged=0
kernel_policy="$MARKLINUX_PROFILE/kernel-policy.json"
custom_manifest="$project/os/custom-repo/packages.json"
custom_repo_dir="$project/builds/custom-repo/x86_64"
custom_keyring_dir="$MARKLINUX_PROFILE/airootfs/usr/share/pacman/keyrings"
verify_gnupg_dir=""
staged=0
mai_staged=0
leos_bins=("leos-terminal" "leos-notepad" "leos-notification-center" "leos-paint" "leos-screenshot")
leos_staged=()
default_installer_ui_artifact="$project/builds/artifacts/candidates/mai-full-arm-translation-partition-fix/mark-installer-ui-x86_64-unknown-linux-gnu"
installer_ui_artifact="${MARKLINUX_INSTALLER_UI_ARTIFACT:-$default_installer_ui_artifact}"
if [[ "$installer_ui_artifact" != /* ]]; then
  installer_ui_artifact="$project/$installer_ui_artifact"
fi
installer_ui_staged_binary="$MARKLINUX_PROFILE/airootfs/usr/local/bin/mark-installer-ui"
installer_ui_staged=0
caelestia_bundle="$project/builds/artifacts/caelestia-shell-runtime-x86_64.tar.zst"
caelestia_staged=0

require_within_project() {
  local label="$1"
  local candidate="$2"
  case "$candidate" in
    "$project"/*) ;;
    *)
      echo "$label must stay inside repository root ($project): $candidate" >&2
      exit 2
      ;;
  esac
  case "/$candidate/" in
    */../*)
      echo "$label must not contain parent traversal: $candidate" >&2
      exit 2
      ;;
  esac
}

iso_output_dir="${MARKLINUX_ISO_OUTPUT_DIR:-$project/builds/iso}"
if [[ "$iso_output_dir" != /* ]]; then
  iso_output_dir="$project/$iso_output_dir"
fi
require_within_project "MAI artifact path" "$mai_artifact"
require_within_project "MAI Bluetooth Bridge artifact path" "$mai_bt_artifact"
require_within_project "Installer UI artifact path" "$installer_ui_artifact"
require_within_project "ISO output dir" "$iso_output_dir"
export MAI_ARTIFACT_PATH="$mai_artifact"
export MARKLINUX_ISO_OUTPUT_DIR="$iso_output_dir"

cleanup() {
  if [[ -n "$verify_gnupg_dir" && -d "$verify_gnupg_dir" ]]; then
    rm -rf -- "$verify_gnupg_dir"
  fi
  if (( staged )); then
    rm -f -- "$staged_binary"
    echo "Removed task-staged hardware scanner from the ArchISO source overlay."
  fi
  if (( mai_staged )); then
    rm -f -- "$mai_staged_binary"
    echo "Removed task-staged MAI package service from the ArchISO source overlay."
  fi
  if (( mai_bt_staged )); then
    rm -f -- "$mai_bt_staged_binary"
    echo "Removed task-staged MAI Bluetooth bridge from the ArchISO source overlay."
  fi
  for lbin in "${leos_staged[@]}"; do
    rm -f -- "$lbin"
  done
  if (( ${#leos_staged[@]} > 0 )); then
    echo "Removed ${#leos_staged[@]} task-staged LEOS app binaries from the ArchISO source overlay."
  fi
  if (( installer_ui_staged )); then
    rm -f -- "$installer_ui_staged_binary"
    echo "Removed task-staged Qt6/QML installer UI binary from the ArchISO source overlay."
  fi
  if (( caelestia_staged )); then
    rm -rf -- \
      "$MARKLINUX_PROFILE/airootfs/etc/xdg/quickshell/caelestia" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/qt6" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/caelestia" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/python3.14" \
      "$MARKLINUX_PROFILE/airootfs/usr/share/fish"
    rm -f -- \
      "$MARKLINUX_PROFILE/airootfs/usr/bin/caelestia" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/libcava.so" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/libcava.so.1" \
      "$MARKLINUX_PROFILE/airootfs/usr/lib/libcava.so.1.0.0"
    for empty_dir in \
      "$MARKLINUX_PROFILE/airootfs/etc/xdg/quickshell" \
      "$MARKLINUX_PROFILE/airootfs/etc/xdg" \
      "$MARKLINUX_PROFILE/airootfs/usr/bin"; do
      if [[ -d "$empty_dir" ]]; then
        rmdir --ignore-fail-on-non-empty -- "$empty_dir"
      fi
    done
    echo "Removed task-staged Caelestia runtime bundle from the ArchISO source overlay."
  fi
}
trap cleanup EXIT INT TERM

if [[ -e "$staged_binary" || -L "$staged_binary" ]]; then
  echo "Refusing to overwrite an existing desktop overlay file: $staged_binary" >&2
  exit 4
fi
if [[ -e "$mai_staged_binary" || -L "$mai_staged_binary" ]]; then
  echo "Refusing to overwrite an existing desktop overlay file: $mai_staged_binary" >&2
  exit 4
fi
if [[ -e "$mai_bt_staged_binary" || -L "$mai_bt_staged_binary" ]]; then
  echo "Refusing to overwrite an existing desktop overlay file: $mai_bt_staged_binary" >&2
  exit 4
fi
if [[ -e "$installer_ui_staged_binary" || -L "$installer_ui_staged_binary" ]]; then
  echo "Refusing to overwrite an existing desktop overlay file: $installer_ui_staged_binary" >&2
  exit 4
fi

if [[ "${MAI_REUSE_VERIFIED_ARTIFACT:-0}" == "1" ]]; then
  if [[ -L "$mai_artifact" || -L "$mai_artifact.sha256" || ! -s "$mai_artifact" || ! -s "$mai_artifact.sha256" ]]; then
    echo "MAI_REUSE_VERIFIED_ARTIFACT=1 requires real non-symlink artifact and checksum: $mai_artifact" >&2
    exit 5
  fi
  sha256sum --check "$mai_artifact.sha256"
  if [[ "$mai_artifact" == "$default_mai_artifact" && -f "$mai_manifest" ]]; then
    PYTHONDONTWRITEBYTECODE=1 python3 -B - "$mai_manifest" "$mai_artifact" <<'PY'
import hashlib, json, pathlib, sys
manifest = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
artifact = pathlib.Path(sys.argv[2])
digest = hashlib.sha256(artifact.read_bytes()).hexdigest()
expected = manifest["artifact"]["sha256"]
if digest != expected:
    raise SystemExit(f"MAI artifact SHA-256 ({digest}) does not match release manifest ({expected})")
PY
  fi
else
  bash "$project/scripts/build/build-mai-package-service.sh"
fi

if [[ -L "$mai_artifact" || ! -s "$mai_artifact" || ! -s "$mai_artifact.sha256" ]]; then
  echo "Verified MAI package-service artifact or checksum is missing: $mai_artifact" >&2
  exit 5
fi
sha256sum --check "$mai_artifact.sha256"
mai_staged=1
install -m 0755 -- "$mai_artifact" "$mai_staged_binary"

if [[ -L "$mai_bt_artifact" || -L "$mai_bt_artifact.sha256" || ! -s "$mai_bt_artifact" || ! -s "$mai_bt_artifact.sha256" ]]; then
  echo "Verified MAI Bluetooth bridge artifact or checksum is missing: $mai_bt_artifact" >&2
  exit 5
fi
sha256sum --check "$mai_bt_artifact.sha256"
mai_bt_staged=1
install -m 0755 -- "$mai_bt_artifact" "$mai_bt_staged_binary"

if [[ "${MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT:-0}" == "1" ]]; then
  if [[ -L "$artifact" || -L "$artifact.sha256" || ! -s "$artifact" || ! -s "$artifact.sha256" ]]; then
    echo "MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT=1 requires real non-symlink artifact and checksum: $artifact" >&2
    exit 5
  fi
  sha256sum --check "$artifact.sha256"
else
  bash "$project/scripts/build/build-hardware-detect.sh"
fi

if [[ -L "$artifact" || ! -s "$artifact" || ! -s "$artifact.sha256" ]]; then
  echo "Verified Linux hardware scanner artifact or checksum is missing: $artifact" >&2
  exit 5
fi
sha256sum --check "$artifact.sha256"
staged=1
install -m 0755 -- "$artifact" "$staged_binary"

# Verify and stage all 5 LEOS native GTK4/Rust app binaries (cleaned on EXIT).
for lname in "${leos_bins[@]}"; do
  lsrc="$project/builds/artifacts/${lname}-x86_64-unknown-linux-gnu"
  ldst="$MARKLINUX_PROFILE/airootfs/usr/local/bin/${lname}"
  if [[ -e "$ldst" || -L "$ldst" ]]; then
    echo "Refusing to overwrite an existing desktop overlay file: $ldst" >&2
    exit 4
  fi
  if [[ -L "$lsrc" || -L "${lsrc}.sha256" || ! -s "$lsrc" || ! -s "${lsrc}.sha256" ]]; then
    echo "Verified LEOS app artifact or checksum missing: $lsrc" >&2
    exit 5
  fi
  sha256sum --check "${lsrc}.sha256"
  install -m 0755 -- "$lsrc" "$ldst"
  leos_staged+=("$ldst")
done

# Verify and stage the Qt6/QML Mark Linux Installer UI binary (cleaned on EXIT).
if [[ -L "$installer_ui_artifact" || -L "${installer_ui_artifact}.sha256" || ! -s "$installer_ui_artifact" || ! -s "${installer_ui_artifact}.sha256" ]]; then
  echo "Verified Qt6/QML installer UI artifact or checksum missing: $installer_ui_artifact" >&2
  echo "Build the Dedicated OS Partition installer UI first: bash $project/scripts/build/build-installer-ui.sh" >&2
  exit 5
fi
(cd "$project" && sha256sum --check "${installer_ui_artifact}.sha256")
actual_installer_ui_sha="$(sha256sum "$installer_ui_artifact" | awk '{print $1}')"
recorded_installer_ui_sha="$(awk 'NR==1 {print $1}' "${installer_ui_artifact}.sha256")"
if [[ "$actual_installer_ui_sha" != "$recorded_installer_ui_sha" ]]; then
  echo "Installer UI SHA-256 mismatch against sidecar: actual=$actual_installer_ui_sha sidecar=$recorded_installer_ui_sha" >&2
  exit 5
fi

# Fail-closed Dedicated OS Partition capability gate: reject stale erase-only binaries.
installer_ui_sym_dump=""
if command -v nm >/dev/null 2>&1; then
  if installer_ui_sym_dump="$(nm -C "$installer_ui_artifact" 2>/dev/null)"; then
    :
  else
    installer_ui_sym_dump=""
  fi
fi
if [[ -z "$installer_ui_sym_dump" ]]; then
  installer_ui_sym_dump="$(strings "$installer_ui_artifact")"
fi
installer_ui_missing_syms=()
for req_inst_sym in \
  selectRootPartition \
  selectInstallMode \
  selectEfiPartition \
  modifiedPartitions \
  untouchedPartitions \
  parseStorageTopologyJson; do
  if ! grep -Fq -- "$req_inst_sym" <<< "$installer_ui_sym_dump"; then
    installer_ui_missing_syms+=("$req_inst_sym")
  fi
done
installer_ui_utf16_strings="$(strings -e l "$installer_ui_artifact")"
installer_ui_missing_markers=()
for req_inst_marker in existing_partition --inspect-storage; do
  if ! grep -Fq -- "$req_inst_marker" <<< "$installer_ui_utf16_strings"; then
    installer_ui_missing_markers+=("$req_inst_marker")
  fi
done
if (( ${#installer_ui_missing_syms[@]} > 0 || ${#installer_ui_missing_markers[@]} > 0 )); then
  echo "Dedicated OS Partition capability gate FAILED for installer UI binary: $installer_ui_artifact" >&2
  if (( ${#installer_ui_missing_syms[@]} > 0 )); then
    echo "  Missing required C++ symbols: ${installer_ui_missing_syms[*]}" >&2
  fi
  if (( ${#installer_ui_missing_markers[@]} > 0 )); then
    echo "  Missing required UTF-16LE markers: ${installer_ui_missing_markers[*]}" >&2
  fi
  echo "Refusing to stage a stale erase-only mark-installer-ui binary. Rebuild with: bash $project/scripts/build/build-installer-ui.sh" >&2
  exit 5
fi

installer_ui_staged=1
install -m 0755 -- "$installer_ui_artifact" "$installer_ui_staged_binary"

# Verify and stage Caelestia Shell + libcava + M3Shapes + caelestia-cli runtime bundle (cleaned on EXIT).
if [[ -L "$caelestia_bundle" || -L "${caelestia_bundle}.sha256" || ! -s "$caelestia_bundle" || ! -s "${caelestia_bundle}.sha256" ]]; then
  echo "Verified Caelestia runtime bundle or checksum missing: $caelestia_bundle" >&2
  exit 5
fi
sha256sum --check "${caelestia_bundle}.sha256"
for ccheck in \
  "$MARKLINUX_PROFILE/airootfs/etc/xdg/quickshell/caelestia" \
  "$MARKLINUX_PROFILE/airootfs/usr/bin/caelestia" \
  "$MARKLINUX_PROFILE/airootfs/usr/lib/caelestia" \
  "$MARKLINUX_PROFILE/airootfs/usr/lib/qt6"; do
  if [[ -e "$ccheck" || -L "$ccheck" ]]; then
    echo "Refusing to overwrite pre-existing Caelestia path in desktop overlay: $ccheck" >&2
    exit 4
  fi
done
if [[ -e "$MARKLINUX_PROFILE/airootfs/etc/skel/.config/quickshell/ii" ]]; then
  echo "Refusing build: competing legacy quickshell/ii config exists in desktop overlay." >&2
  exit 3
fi
for stale_bin in mark-settings mark-power-menu; do
  if [[ -e "$MARKLINUX_PROFILE/airootfs/usr/local/bin/$stale_bin" ]]; then
    echo "Refusing build: legacy excluded binary present in desktop overlay: $stale_bin" >&2
    exit 3
  fi
done
# Always verify required Caelestia runtime members inside the tarball before staging or dry-run exit.
caelestia_members="$(tar --zstd -tf "$caelestia_bundle")"
for req_member in \
  "./etc/xdg/quickshell/caelestia/shell.qml" \
  "./etc/xdg/quickshell/caelestia/assets/wrap_term_launch.sh" \
  "./usr/bin/caelestia" \
  "./usr/lib/caelestia/version" \
  "./usr/lib/libcava.so.1.0.0" \
  "./usr/lib/qt6/qml/Caelestia/qmldir" \
  "./usr/lib/qt6/qml/M3Shapes/qmldir"; do
  if ! grep -Fxq "$req_member" <<< "$caelestia_members"; then
    echo "Required member missing from Caelestia runtime bundle: $req_member" >&2
    exit 5
  fi
done

# Verify desktop profile identity matches VERSION and BUILD_ID.
expected_identity="$(tr -d '\r\n' < "$project/VERSION")_$(tr -d '\r\n' < "$project/BUILD_ID")"
if ! grep -qx "iso_version=\"$expected_identity\"" "$MARKLINUX_PROFILE/profiledef.sh"; then
  echo "Desktop profile iso_version does not match VERSION_BUILD_ID ($expected_identity)" >&2
  exit 3
fi

# Verify mandatory MAI, SDDM, and BinderFS desktop integration files exist in the overlay.
for rel in \
  "airootfs/usr/local/bin/mark-apk" \
  "airootfs/usr/local/bin/mark-apk-review-install" \
  "airootfs/usr/local/bin/mark-android-launch" \
  "airootfs/usr/local/bin/mark-android-manager" \
  "airootfs/usr/local/bin/mark-arm-bridge" \
  "airootfs/usr/local/bin/mark-binderfs-setup" \
  "airootfs/usr/local/bin/mark-pacman-keyring-repair" \
  "airootfs/usr/local/bin/mark-session" \
  "airootfs/usr/local/bin/mark-waydroid-configure" \
  "airootfs/usr/local/bin/mark-waydroid-net-check" \
  "airootfs/usr/local/bin/mark-waydroid-net-setup" \
  "airootfs/usr/local/bin/mark-waydroid-resize-daemon" \
  "airootfs/usr/local/bin/mark-waydroid-verify-images" \
  "airootfs/usr/local/bin/mai-arm-test" \
  "airootfs/usr/local/bin/mai-bluetooth-test" \
  "airootfs/usr/local/bin/mai-hardware-check" \
  "airootfs/usr/local/bin/mai-network-test" \
  "airootfs/usr/local/bin/marklinux-live-user" \
  "airootfs/usr/local/libexec/mark-waydroid-brokerd" \
  "airootfs/usr/share/marklinux/testing/mai_stability_runner.py" \
  "airootfs/usr/lib/systemd/user/mai-package-service.service" \
  "airootfs/etc/modules-load.d/marklinux-waydroid.conf" \
  "airootfs/etc/NetworkManager/conf.d/90-marklinux-waydroid-unmanaged.conf" \
  "airootfs/etc/NetworkManager/dispatcher.d/90-marklinux-waydroid-net" \
  "airootfs/etc/sysctl.d/90-marklinux-waydroid-net.conf" \
  "airootfs/etc/udev/rules.d/90-marklinux-waydroid-net.rules" \
  "airootfs/etc/pacman.d/mirrorlist" \
  "airootfs/etc/systemd/system/mark-binderfs.service" \
  "airootfs/etc/systemd/system/mark-waydroid-broker.service" \
  "airootfs/etc/systemd/system/mark-waydroid-net.service" \
  "airootfs/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf" \
  "airootfs/usr/lib/systemd/system-sleep/50-mark-waydroid" \
  "airootfs/etc/systemd/system/marklinux-live-user.service" \
  "airootfs/etc/systemd/system/pacman-init.service" \
  "airootfs/etc/systemd/system/systemd-firstboot.service.d/10-marklinux-no-prompt.conf" \
  "airootfs/etc/vconsole.conf" \
  "airootfs/etc/sddm.conf.d/10-marklinux.conf" \
  "airootfs/etc/sddm.conf.d/autologin.conf" \
  "airootfs/etc/pacman.d/hooks/97-marklinux-sddm-sessions.hook" \
  "airootfs/usr/share/marklinux/sddm/hyprland-uwsm.disabled.desktop" \
  "airootfs/usr/share/wayland-sessions/mark-hyprland.desktop" \
  "airootfs/usr/share/mime/packages/mark-apk.xml" \
  "airootfs/usr/share/applications/mark-apk-installer.desktop" \
  "airootfs/usr/share/applications/mark-android-apps.desktop" \
  "airootfs/usr/share/applications/mark-installer.desktop" \
  "airootfs/etc/polkit-1/rules.d/49-marklinux-installer.rules" \
  "airootfs/usr/share/applications/mimeapps.list" \
  "airootfs/etc/skel/.config/mimeapps.list"; do
  if [[ ! -f "$MARKLINUX_PROFILE/$rel" ]]; then
    echo "Required desktop overlay file is missing: $MARKLINUX_PROFILE/$rel" >&2
    exit 3
  fi
done

# Verify required systemd enablement symlinks point to valid units.
for link_spec in \
  "airootfs/etc/systemd/system/display-manager.service:/usr/lib/systemd/system/sddm.service" \
  "airootfs/etc/systemd/system/graphical.target.wants/display-manager.service:/usr/lib/systemd/system/sddm.service" \
  "airootfs/etc/systemd/system/multi-user.target.wants/mark-binderfs.service:/etc/systemd/system/mark-binderfs.service" \
  "airootfs/etc/systemd/system/multi-user.target.wants/mark-waydroid-broker.service:/etc/systemd/system/mark-waydroid-broker.service" \
  "airootfs/etc/systemd/system/multi-user.target.wants/mark-waydroid-net.service:/etc/systemd/system/mark-waydroid-net.service" \
  "airootfs/etc/systemd/system/network-online.target.wants/NetworkManager-wait-online.service:/usr/lib/systemd/system/NetworkManager-wait-online.service" \
  "airootfs/etc/systemd/system/bluetooth.target.wants/bluetooth.service:/usr/lib/systemd/system/bluetooth.service" \
  "airootfs/etc/systemd/system/dbus-org.bluez.service:/usr/lib/systemd/system/bluetooth.service" \
  "airootfs/etc/systemd/system/multi-user.target.wants/marklinux-live-user.service:/etc/systemd/system/marklinux-live-user.service" \
  "airootfs/etc/systemd/system/multi-user.target.wants/pacman-init.service:/etc/systemd/system/pacman-init.service" \
  "airootfs/etc/localtime:/usr/share/zoneinfo/UTC"; do
  rel_link="${link_spec%%:*}"
  want_target="${link_spec#*:}"
  if [[ ! -L "$MARKLINUX_PROFILE/$rel_link" ]]; then
    echo "Required systemd symlink missing: $rel_link" >&2
    exit 3
  fi
  actual_target="$(readlink "$MARKLINUX_PROFILE/$rel_link")"
  if [[ "$actual_target" != "$want_target" ]]; then
    echo "Systemd symlink mismatch for $rel_link: expected '$want_target', got '$actual_target'" >&2
    exit 3
  fi
done

# Verify installer core modules match desktop overlay copies byte-for-byte, and validate Python syntax without writing bytecode.
for inst_mod in install.py partition.py; do
  if ! cmp -s "$project/installer/core/$inst_mod" "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/$inst_mod"; then
    echo "Desktop overlay installer/$inst_mod diverged from installer/core/$inst_mod" >&2
    exit 3
  fi
done
for inst_overlay_py in install.py partition.py gui.py plan.py; do
  inst_overlay_path="$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/$inst_overlay_py"
  if [[ ! -f "$inst_overlay_path" ]]; then
    echo "Required desktop overlay installer module is missing: $inst_overlay_path" >&2
    exit 3
  fi
done
PYTHONDONTWRITEBYTECODE=1 python3 -B - \
  "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/install.py" \
  "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/partition.py" \
  "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/gui.py" \
  "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/installer/plan.py" <<'PY'
import ast, pathlib, sys
for arg in sys.argv[1:]:
    p = pathlib.Path(arg)
    ast.parse(p.read_text(encoding="utf-8"), filename=str(p))
PY
if ! cmp -s "$project/scripts/maintenance/repair-pacman-keyring.sh" "$MARKLINUX_PROFILE/airootfs/usr/local/bin/mark-pacman-keyring-repair"; then
  echo "Desktop overlay mark-pacman-keyring-repair diverged from scripts/maintenance/repair-pacman-keyring.sh" >&2
  exit 3
fi
if ! cmp -s "$project/scripts/testing/mai_stability_runner.py" "$MARKLINUX_PROFILE/airootfs/usr/share/marklinux/testing/mai_stability_runner.py"; then
  echo "Desktop overlay mai_stability_runner.py diverged from scripts/testing/mai_stability_runner.py" >&2
  exit 3
fi

# Never allow pre-initialized /etc/pacman.d/gnupg private key material in the source overlay.
if [[ -e "$MARKLINUX_PROFILE/airootfs/etc/pacman.d/gnupg" ]]; then
  echo "Pre-initialized /etc/pacman.d/gnupg must never exist inside ISO source overlay!" >&2
  exit 3
fi

# Fail closed on insecure pacman signature policies (including Package*/Database* prefixed forms).
pacman_conf="$MARKLINUX_PROFILE/pacman.conf"
if grep -Eq '^[[:space:]]*(LocalFile|RemoteFile)?SigLevel[[:space:]]*=.*\b(Package|Database)?(Never|TrustAll)\b' "$pacman_conf"; then
  echo "Insecure SigLevel (Never or TrustAll) is forbidden in $pacman_conf" >&2
  exit 3
fi
if ! grep -Eq '^[[:space:]]*SigLevel[[:space:]]*=[[:space:]]*Required[[:space:]]+DatabaseOptional[[:space:]]*$' "$pacman_conf"; then
  echo "Expected global 'SigLevel = Required DatabaseOptional' in $pacman_conf" >&2
  exit 3
fi
if ! grep -Eq '^[[:space:]]*\[marklinux-custom\][[:space:]]*$' "$pacman_conf"; then
  echo "Missing [marklinux-custom] repository section in $pacman_conf" >&2
  exit 3
fi

# Never allow private GPG key material inside the desktop overlay or custom-repo metadata.
if grep -rnq "BEGIN PGP PRIVATE KEY BLOCK" "$MARKLINUX_PROFILE/airootfs" "$project/os/custom-repo" 2>/dev/null; then
  echo "Private PGP key material detected inside repository or ISO overlay!" >&2
  exit 3
fi

# Verify package manifests: duplicate-free, synchronized, single Binder-enabled kernel, SDDM, Waydroid.
profile_packages() {
  awk '{ sub(/#.*/, ""); sub(/[[:space:]]+$/, ""); if (length) print }' "$1"
}

dups="$(profile_packages "$MARKLINUX_PROFILE/packages.x86_64" | LC_ALL=C sort | uniq -d)"
if [[ -n "$dups" ]]; then
  echo "Desktop profile package list contains duplicate entries:" >&2
  printf '%s\n' "$dups" >&2
  exit 3
fi

if ! diff -u \
  <(profile_packages "$project/os/packages/desktop.x86_64") \
  <(profile_packages "$MARKLINUX_PROFILE/packages.x86_64"); then
  echo "Desktop profile packages differ from os/packages/desktop.x86_64." >&2
  exit 3
fi

if ! diff -u \
  <((profile_packages "$project/os/packages/base.x86_64" | grep -vx 'linux'; profile_packages "$project/os/packages/desktop.x86_64") | LC_ALL=C sort -u) \
  <(profile_packages "$MARKLINUX_PROFILE/packages.x86_64" | LC_ALL=C sort -u); then
  echo "Desktop profile packages do not include all non-kernel base packages from os/packages/base.x86_64." >&2
  exit 3
fi

desktop_pkg_list="$(profile_packages "$MARKLINUX_PROFILE/packages.x86_64")"
for req_pkg in sddm linux-zen linux-zen-headers nvidia-open-dkms amd-ucode intel-ucode lxc waydroid shared-mime-info desktop-file-utils; do
  if ! grep -qx "$req_pkg" <<< "$desktop_pkg_list"; then
    echo "Required desktop package missing from packages.x86_64: $req_pkg" >&2
    exit 3
  fi
done

# Never allow competing LightDM configuration or unit files in the SDDM-only desktop overlay.
for forbidden_dm_path in \
  "$MARKLINUX_PROFILE/airootfs/etc/lightdm" \
  "$MARKLINUX_PROFILE/airootfs/etc/systemd/system/lightdm.service"; do
  if [[ -e "$forbidden_dm_path" || -L "$forbidden_dm_path" ]]; then
    echo "Refusing build: forbidden LightDM path exists in desktop overlay: $forbidden_dm_path" >&2
    exit 3
  fi
done

# Fail-closed anti-proprietary-ARM-translator leak gate:
# Proprietary Google libndk_translation / Intel libhoudini binaries and Waydroid
# runtime overlays must never leak into airootfs or packages.x86_64.
check_no_proprietary_arm_translators() {
  local forbidden_overlay_path
  for forbidden_overlay_path in \
    "$MARKLINUX_PROFILE/airootfs/var/lib/waydroid/overlay" \
    "$MARKLINUX_PROFILE/airootfs/usr/share/waydroid-extra/images"; do
    if [[ -e "$forbidden_overlay_path" || -L "$forbidden_overlay_path" ]]; then
      echo "Refusing build: forbidden proprietary ARM translator/Waydroid overlay path in desktop overlay: $forbidden_overlay_path" >&2
      exit 3
    fi
  done

  local leaked_translators
  leaked_translators="$(find "$MARKLINUX_PROFILE/airootfs" \
    \( \
      -iname 'libndk_translation.so' -o \
      -iname '*libndk_translation*' -o \
      -iname 'libhoudini.so' -o \
      -iname 'libhoudini*.so' -o \
      -iname '*libhoudini*' -o \
      -iname 'houdini' -o \
      -iname 'houdini64' -o \
      -iname 'ndk_translation_program_runner_binfmt_misc*' -o \
      -iname 'ndk_translation_program_runner*' \
    \) -print)"
  if [[ -n "$leaked_translators" ]]; then
    echo "Refusing build: forbidden proprietary ARM translator binary detected in $MARKLINUX_PROFILE/airootfs:" >&2
    printf '%s\n' "$leaked_translators" >&2
    exit 3
  fi

  local leaked_translator_pkgs
  if leaked_translator_pkgs="$(grep -iE '(libndk|ndk[_-]translation|libhoudini|\bhoudini(64)?\b)' <<< "$desktop_pkg_list")"; then
    echo "Refusing build: forbidden proprietary ARM translator package detected in $MARKLINUX_PROFILE/packages.x86_64:" >&2
    printf '%s\n' "$leaked_translator_pkgs" >&2
    exit 3
  fi
}

check_no_proprietary_arm_translators

for forbid_pkg in \
  linux nvidia-open gapps google-play-services android-emulator qemu-full \
  lightdm lightdm-gtk-greeter lightdm-slick-greeter gdm lxdm greetd xfce4-session \
  libndk-translation libndk_translation waydroid-libndk waydroid-libhoudini \
  libhoudini houdini houdini64; do
  if grep -qx "$forbid_pkg" <<< "$desktop_pkg_list"; then
    echo "Forbidden/conflicting package present in desktop packages.x86_64: $forbid_pkg" >&2
    exit 3
  fi
done

# Verify kernel Binder policy and all 4 boot configs match linux-zen + dual microcode.
if [[ ! -f "$kernel_policy" ]]; then
  echo "Kernel Binder policy file missing: $kernel_policy" >&2
  exit 3
fi
PYTHONDONTWRITEBYTECODE=1 python3 -B - "$kernel_policy" "$MARKLINUX_PROFILE/packages.x86_64" <<'PY'
import json, pathlib, sys
policy = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
desktop_pkgs = {
    line.split("#", 1)[0].strip()
    for line in pathlib.Path(sys.argv[2]).read_text(encoding="utf-8").splitlines()
    if line.split("#", 1)[0].strip()
}
assert policy.get("schema_version") == 1, "invalid kernel-policy schema_version"
assert policy["selected_kernel_package"] in desktop_pkgs, "selected kernel missing from packages.x86_64"
for forbidden in policy["forbidden_conflicting_packages"]:
    assert forbidden not in desktop_pkgs, f"conflicting kernel package present: {forbidden}"
syms = policy["audited_upstream_config"]["verified_symbols"]
rust_binder = syms.get("CONFIG_ANDROID_BINDER_IPC_RUST") == "y"
c_binder = syms.get("CONFIG_ANDROID_BINDER_IPC") == "y" and syms.get("CONFIG_ANDROID_BINDERFS") == "y"
assert rust_binder or c_binder, "kernel policy does not prove Binder IPC/binderfs support"
assert syms.get("CONFIG_USER_NS") == "y", "kernel policy missing CONFIG_USER_NS=y"
assert syms.get("CONFIG_PSI") == "y", "kernel policy missing CONFIG_PSI=y"
PY

for boot_cfg in \
  "$MARKLINUX_PROFILE/grub/grub.cfg" \
  "$MARKLINUX_PROFILE/grub/loopback.cfg" \
  "$MARKLINUX_PROFILE/syslinux/syslinux-linux.cfg" \
  "$MARKLINUX_PROFILE/efiboot/loader/entries/01-archiso-linux.conf"; do
  if ! grep -q '/vmlinuz-linux-zen' "$boot_cfg" || \
     ! grep -q '/initramfs-linux-zen.img' "$boot_cfg" || \
     ! grep -q '/boot/intel-ucode.img' "$boot_cfg" || \
     ! grep -q '/boot/amd-ucode.img' "$boot_cfg"; then
    echo "Boot configuration out of sync with linux-zen + dual microcode: $boot_cfg" >&2
    exit 3
  fi
  if grep -Eq 'vmlinuz-linux([^-[:alnum:]]|$)|initramfs-linux\.img' "$boot_cfg"; then
    echo "Stale stock linux kernel/initramfs path remains in: $boot_cfg" >&2
    exit 3
  fi
done

# Validate custom repository manifest structure and acyclic custom dependency graph.
if [[ ! -f "$custom_manifest" ]]; then
  echo "Custom repository manifest missing: $custom_manifest" >&2
  exit 3
fi
PYTHONDONTWRITEBYTECODE=1 python3 -B - "$custom_manifest" "$MARKLINUX_PROFILE/packages.x86_64" <<'PY'
import json, pathlib, re, sys
manifest = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
desktop_pkgs = {
    line.split("#", 1)[0].strip()
    for line in pathlib.Path(sys.argv[2]).read_text(encoding="utf-8").splitlines()
    if line.split("#", 1)[0].strip()
}
assert manifest.get("schema_version") == 1, "invalid custom-repo schema_version"
assert manifest.get("signature_policy") == "Required DatabaseRequired", "weak custom-repo signature_policy"
assert manifest["signing_key_policy"]["private_key_in_repo"] is False
assert manifest["signing_key_policy"]["private_key_in_iso"] is False
assert manifest["signing_key_policy"]["build_requires_non_root"] is True
custom_names = {pkg["name"] for pkg in manifest["packages"]}
adj = {}
for pkg in manifest["packages"]:
    name = pkg["name"]
    assert name in desktop_pkgs, f"custom repo pkg {name} not in desktop packages.x86_64"
    assert re.fullmatch(r"[0-9a-f]{40}", pkg["aur_commit"]), f"unpinned AUR commit for {name}"
    adj[name] = [d for d in pkg.get("runtime_depends", []) if d in custom_names]
# DFS cycle detection over custom packages
state = {}
def dfs(node):
    state[node] = 1
    for nxt in adj.get(node, []):
        if state.get(nxt) == 1:
            raise SystemExit(f"Custom package dependency cycle detected involving {node} -> {nxt}")
        if state.get(nxt, 0) == 0:
            dfs(nxt)
    state[node] = 2
for n in custom_names:
    if state.get(n, 0) == 0:
        dfs(n)
PY

if [[ "${MARKLINUX_ISO_DRY_RUN:-0}" == "1" ]]; then
  echo "Desktop ISO staging and profile preflight checks PASSED (MARKLINUX_ISO_DRY_RUN=1; skipping mkarchiso)."
  exit 0
fi

# Fail closed before invoking mkarchiso if signed [marklinux-custom] repo or public keyring is absent.
if [[ ! -s "$custom_repo_dir/marklinux-custom.db.tar.zst" || \
      ! -s "$custom_repo_dir/marklinux-custom.db.tar.zst.sig" || \
      ! -s "$custom_repo_dir/SHA256SUMS" || \
      ! -s "$custom_keyring_dir/marklinux.gpg" || \
      ! -s "$custom_keyring_dir/marklinux-trusted" ]]; then
  echo "Signed [marklinux-custom] repository or public keyring is missing." >&2
  echo "Build and sign custom packages first as a non-root Arch user:" >&2
  echo "  MARKLINUX_SIGNING_KEY_FPR=<40-hex-fpr> bash $project/scripts/build/build-custom-repo.sh" >&2
  echo "See $project/os/custom-repo/SIGNING_POLICY.md for trust bootstrap steps." >&2
  exit 8
fi

# Cryptographically verify [marklinux-custom] checksums, DB completeness, and GPG trust/revocation.
CUSTOM_REPO_MANIFEST="$custom_manifest" \
CUSTOM_REPO_DIR="$custom_repo_dir" \
CUSTOM_KEYRING_DIR="$custom_keyring_dir" \
  bash "$project/scripts/build/verify-custom-repo.sh"

# Extract Caelestia runtime bundle only after all profile, kernel, and custom-repo signature gates pass.
caelestia_staged=1
tar --zstd --no-same-owner -xf "$caelestia_bundle" -C "$MARKLINUX_PROFILE/airootfs"

# Re-verify after staging runtime bundles so nothing leaks into airootfs before mkarchiso.
check_no_proprietary_arm_translators

bash "$project/scripts/build/build-base-iso.sh"

# Post-ISO artifact verification gate: confirm checksum, linux-zen kernel, initramfs, microcode, and EROFS rootfs.
# shellcheck disable=SC2034
declare -A file_permissions=()
# shellcheck disable=SC1091
source "$MARKLINUX_PROFILE/profiledef.sh"
# shellcheck disable=SC2154
built_iso="$iso_output_dir/${iso_name}-${iso_version}-x86_64.iso"
built_sha="$built_iso.sha256"
if [[ ! -s "$built_iso" || ! -s "$built_sha" ]]; then
  echo "Post-ISO verification failed: expected ISO or SHA-256 missing: $built_iso" >&2
  exit 9
fi
sha256sum --check "$built_sha"
iso_listing="$(xorriso -indev "$built_iso" -find / -exec lsdl -- 2>/dev/null)"
# shellcheck disable=SC2154
for iso_member in \
  "/${install_dir}/boot/x86_64/vmlinuz-linux-zen" \
  "/${install_dir}/boot/x86_64/initramfs-linux-zen.img" \
  "/${install_dir}/boot/intel-ucode.img" \
  "/${install_dir}/boot/amd-ucode.img" \
  "/${install_dir}/x86_64/airootfs.${airootfs_image_type}"; do
  if ! member_line="$(grep -F "'$iso_member'" <<< "$iso_listing")"; then
    echo "Post-ISO verification failed: required boot/rootfs member missing from ISO: $iso_member" >&2
    exit 9
  fi
  member_size="$(awk '{print $5}' <<< "$member_line")"
  if [[ ! "$member_size" =~ ^[0-9]+$ || "$member_size" -le 0 ]]; then
    echo "Post-ISO verification failed: ISO member is empty ($member_size bytes): $iso_member" >&2
    exit 9
  fi
done
echo "Post-ISO artifact verification PASSED for: $built_iso"
