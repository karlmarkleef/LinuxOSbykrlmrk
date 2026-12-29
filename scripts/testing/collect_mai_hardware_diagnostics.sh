#!/usr/bin/env bash
# Read-only physical-hardware diagnostic evidence collector for Mark Linux / MAI.
# Never mutates firewall rules, Waydroid images, app data, or Bluetooth pairings.
set -uo pipefail

OUT_DIR="${HOME}/mai-hw-evidence-$(date -u +%Y%m%dT%H%M%SZ)"
TIMEOUT_SECS=25

while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir)
      OUT_DIR="${2:?--out-dir requires a directory path}"
      shift 2
      ;;
    --timeout)
      TIMEOUT_SECS="${2:?--timeout requires seconds}"
      shift 2
      ;;
    -h|--help)
      echo "Usage: collect_mai_hardware_diagnostics.sh [--out-dir DIR] [--timeout SECS]"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

mkdir -p "$OUT_DIR"
echo "Collecting read-only MAI hardware diagnostics into: $OUT_DIR"

capture() {
  local name="$1"
  shift
  {
    echo "# CMD: $*"
    "$@"
    echo "# RC=$?"
  } > "${OUT_DIR}/${name}.log" 2>&1 || true
}

capture uname uname -a
capture os_release cat /etc/os-release
capture binder bash -c 'ls -la /dev/binder* /dev/anbox-* /dev/binderfs 2>&1 || true'
capture mountinfo_binder_binfmt bash -c 'grep -E "binder|binfmt_misc" /proc/self/mountinfo /proc/filesystems 2>&1 || true'
capture kernel_config bash -c 'if [ -r /proc/config.gz ]; then zcat /proc/config.gz | grep -E "BINDER|ANDROID|BINFMT_MISC|MEMCG|USER_NS|BRIDGE|VETH|NF_TABLES" || true; else echo "/proc/config.gz not readable"; fi'
capture cpuinfo head -n 40 /proc/cpuinfo
capture binfmt ls -la /proc/sys/fs/binfmt_misc
capture mem_and_uptime bash -c 'free -h; echo "---"; uptime'
capture network_state bash -c 'ip -br link; echo "---"; ip -br addr; echo "---"; ip route show; echo "---"; sysctl net.ipv4.ip_forward net.ipv4.conf.all.forwarding 2>&1 || true'
capture dri_and_bt_sysfs bash -c 'ls -la /dev/dri /sys/class/bluetooth 2>&1 || true'

if command -v lxc-checkconfig >/dev/null 2>&1; then
  capture lxc_checkconfig timeout "$TIMEOUT_SECS" lxc-checkconfig
fi
if command -v lxc-ls >/dev/null 2>&1; then
  capture lxc_ls timeout "$TIMEOUT_SECS" lxc-ls -f
fi
if command -v systemctl >/dev/null 2>&1; then
  capture systemd_system timeout "$TIMEOUT_SECS" systemctl status --no-pager \
    mark-binderfs.service waydroid-container.service mark-waydroid-net.service \
    mark-waydroid-broker.service bluetooth.service
  capture systemd_user timeout "$TIMEOUT_SECS" systemctl --user status --no-pager mai-package-service.service
fi
if command -v mai-hardware-check >/dev/null 2>&1; then
  mai-hardware-check --json-out "${OUT_DIR}/mai-hardware-check.json" > "${OUT_DIR}/mai-hardware-check.stdout" 2>&1 || true
fi
if command -v mark-waydroid-configure >/dev/null 2>&1; then
  timeout "$TIMEOUT_SECS" mark-waydroid-configure --probe-json > "${OUT_DIR}/mark-waydroid-configure-probe.json" 2>&1 || true
fi
if command -v mark-waydroid-verify-images >/dev/null 2>&1; then
  timeout "$TIMEOUT_SECS" mark-waydroid-verify-images > "${OUT_DIR}/mark-waydroid-verify-images.json" 2>&1 || true
fi
if command -v mark-waydroid-net-check >/dev/null 2>&1; then
  mark-waydroid-net-check --json-out "${OUT_DIR}/mark-waydroid-net-check.json" > "${OUT_DIR}/mark-waydroid-net-check.stdout" 2>&1 || true
fi
if command -v mai-bluetooth-test >/dev/null 2>&1; then
  timeout "$TIMEOUT_SECS" mai-bluetooth-test --timeout 8 > "${OUT_DIR}/mai-bluetooth-test.json" 2>&1 || true
fi
if command -v mai-bluetooth-bridge >/dev/null 2>&1; then
  capture bt_bridge_status timeout "$TIMEOUT_SECS" mai-bluetooth-bridge --status
  capture bt_bridge_devices timeout "$TIMEOUT_SECS" mai-bluetooth-bridge --list-devices
  capture bt_bridge_bonded timeout "$TIMEOUT_SECS" mai-bluetooth-bridge --list-bonded
fi
if command -v bluetoothctl >/dev/null 2>&1; then
  capture bluetoothctl timeout "$TIMEOUT_SECS" bash -c 'bluetoothctl show; echo "---"; bluetoothctl devices'
fi
if command -v pactl >/dev/null 2>&1; then
  capture pactl_sinks timeout "$TIMEOUT_SECS" pactl list short sinks
fi
if command -v mark-arm-bridge >/dev/null 2>&1; then
  mark-arm-bridge status --json > "${OUT_DIR}/mark-arm-bridge-status.json" 2>&1 || true
  mark-arm-bridge plan --json > "${OUT_DIR}/mark-arm-bridge-plan.json" 2>&1 || true
fi
if command -v waydroid >/dev/null 2>&1; then
  capture waydroid_status timeout "$TIMEOUT_SECS" waydroid status
  if timeout 5 waydroid status 2>/dev/null | grep -q "RUNNING"; then
    capture waydroid_props timeout "$TIMEOUT_SECS" bash -c 'for p in ro.build.version.release ro.product.cpu.abilist ro.product.cpu.abilist32 ro.product.cpu.abilist64 ro.dalvik.vm.native.bridge ndk_translation.mode; do echo "$p=$(waydroid prop get "$p" 2>/dev/null || true)"; done'
    capture waydroid_logcat_crash timeout "$TIMEOUT_SECS" waydroid shell -- logcat -b crash -d
  fi
fi
if command -v mai-arm-test >/dev/null 2>&1; then
  mai-arm-test --timeout "$TIMEOUT_SECS" --json-out "${OUT_DIR}/mai-arm-test.json" --text-out "${OUT_DIR}/mai-arm-test-split.txt" > /dev/null 2>&1 || true
fi
if command -v mai-package-service >/dev/null 2>&1; then
  timeout "$TIMEOUT_SECS" mai-package-service diagnostics > "${OUT_DIR}/mai-package-service-diagnostics.json" 2>&1 || true
fi

ls -lh "$OUT_DIR"
echo "Done (strictly read-only). Attach $OUT_DIR when reporting physical-hardware validation results."
