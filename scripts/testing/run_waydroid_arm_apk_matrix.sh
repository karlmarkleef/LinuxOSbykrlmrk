#!/usr/bin/env bash
# Reproducible bare-metal Waydroid ARM32/ARM64 real-APK validation & diagnostics matrix
# for Mark Linux / MAI (physical AMD & Intel x86_64 hosts with /dev/binderfs + Waydroid LXC).
#
# Verifies:
#   1. Host CPU vendor/model/ISA flags, /dev/binderfs, Waydroid container state, and
#      `mark-arm-bridge status|detect|verify --json`.
#   2. Real APK install, primaryCpuAbi verification, cold & warm launch timing (`am start -W`),
#      `dumpsys meminfo`, `logcat` error/ANR scan, and `/data/tombstones` delta across:
#        - VLC-Android 3.7.1 (armeabi-v7a, arm64-v8a, x86_64 native control)
#        - Termux (arm32, arm64)
#        - Syncthing (arm32, arm64)
#        - KeePassDX
#        - NewPipe
#        - OpenCalculator
#   3. Waydroid container restart persistence (`systemctl restart waydroid-container.service`).
#   4. Optional multi-backend switching (`libndk` <-> `libhoudini` <-> `teto`) and
#      `mark-arm-bridge rollback` verification.
#
# Safety: Never formats disks, never touches Windows C:, never commits secrets.
set -uo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/../.." && pwd -P)"
APKS_DIR="${REPO_ROOT}/builds/arm-translation-cache/apks"
DOWNLOADS_DIR="${REPO_ROOT}/builds/arm-translation-cache/downloads"
OUT_DIR="${HOME}/mai-waydroid-apk-matrix-$(date -u +%Y%m%dT%H%M%SZ)"
TIMEOUT_SECS=45
DO_RESTART_TEST=1
DO_SWITCH_TEST=0
DO_ROLLBACK_TEST=0
DRY_RUN=0
SWITCH_BACKENDS="libndk,libhoudini,teto"

usage() {
  cat <<'EOF'
Usage: run_waydroid_arm_apk_matrix.sh [OPTIONS]

Options:
  --apks-dir DIR           Directory containing cached APKs (default: builds/arm-translation-cache/apks)
  --downloads-dir DIR      Directory containing cached bridge archives (default: builds/arm-translation-cache/downloads)
  --out-dir DIR            Output directory for logs and summary JSON
  --timeout SECS           Per-command timeout in seconds (default: 45)
  --skip-restart           Skip waydroid-container.service restart persistence test
  --test-backend-switch    Also test switching between backends (libndk <-> libhoudini <-> teto)
  --backends LIST          Comma-separated backends for --test-backend-switch (default: libndk,libhoudini,teto)
  --test-rollback          Also test mark-arm-bridge rollback after backend switch
  --dry-run                Print planned matrix and pre-flight checks without installing/mutating
  -h, --help               Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --apks-dir)
      APKS_DIR="${2:?--apks-dir requires a path}"
      shift 2
      ;;
    --downloads-dir)
      DOWNLOADS_DIR="${2:?--downloads-dir requires a path}"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="${2:?--out-dir requires a path}"
      shift 2
      ;;
    --timeout)
      TIMEOUT_SECS="${2:?--timeout requires seconds}"
      shift 2
      ;;
    --skip-restart)
      DO_RESTART_TEST=0
      shift
      ;;
    --test-backend-switch)
      DO_SWITCH_TEST=1
      shift
      ;;
    --backends)
      SWITCH_BACKENDS="${2:?--backends requires a comma-separated list}"
      shift 2
      ;;
    --test-rollback)
      DO_ROLLBACK_TEST=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

mkdir -p "$OUT_DIR/logs"
RESULTS_TSV="$OUT_DIR/apk_results.tsv"
SUMMARY_JSON="$OUT_DIR/waydroid-arm-apk-matrix.json"
printf "backend\tapk\tpackage\texpected_abi\tstatus\tprimary_abi\tcold_ms\twarm_ms\tpss_kb\tlogcat_errors\tnew_tombstones\tnotes\n" > "$RESULTS_TSV"

log() {
  printf '[%s] %s\n' "$(date -u +%H:%M:%SZ)" "$*"
}

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "ERROR: Required command not found on PATH: $1" >&2
    return 1
  fi
}

run_root() {
  if [[ "$(id -u)" -eq 0 ]]; then
    "$@"
  else
    sudo "$@"
  fi
}

wait_for_android_boot() {
  local deadline=$((SECONDS + 90))
  while (( SECONDS < deadline )); do
    local boot_done
    boot_done="$(timeout 5 waydroid shell getprop sys.boot_completed 2>/dev/null | tr -d '\r\n' || true)"
    if [[ "$boot_done" == "1" ]]; then
      return 0
    fi
    sleep 2
  done
  return 1
}

collect_host_preflight() {
  log "=== [1/5] Host CPU, BinderFS, Waydroid & mark-arm-bridge Pre-Flight ==="
  {
    echo "=== uname ==="
    uname -a
    echo "=== os-release ==="
    cat /etc/os-release 2>/dev/null || true
    echo "=== cpuinfo ==="
    head -n 35 /proc/cpuinfo
    echo "=== binderfs ==="
    ls -la /dev/binderfs /dev/binder* /dev/anbox-* 2>&1 || true
    grep -E "binder|binfmt_misc" /proc/self/mountinfo /proc/filesystems 2>&1 || true
    echo "=== binfmt_misc ==="
    ls -la /proc/sys/fs/binfmt_misc 2>&1 || true
  } > "$OUT_DIR/logs/preflight_host.log" 2>&1

  if [[ ! -d /dev/binderfs && ! -e /dev/binder && ! -e /dev/anbox-binder ]]; then
    log "WARNING: No /dev/binderfs or /dev/binder detected — bare-metal Android kernel binder is required."
    if [[ "$DRY_RUN" -eq 0 ]]; then
      echo "ERROR: /dev/binderfs is missing. Run this script on a bare-metal Mark Linux host with binderfs enabled." >&2
      exit 3
    fi
  fi

  if command -v waydroid >/dev/null 2>&1; then
    timeout "$TIMEOUT_SECS" waydroid status > "$OUT_DIR/logs/waydroid_status.log" 2>&1 || true
    if [[ "$DRY_RUN" -eq 0 ]] && ! grep -q "RUNNING" "$OUT_DIR/logs/waydroid_status.log" 2>/dev/null; then
      log "ERROR: Waydroid container is not RUNNING (see $OUT_DIR/logs/waydroid_status.log)."
      exit 4
    fi
  elif [[ "$DRY_RUN" -eq 0 ]]; then
    echo "ERROR: waydroid CLI not found." >&2
    exit 3
  fi

  local bridge_bin=""
  if command -v mark-arm-bridge >/dev/null 2>&1; then
    bridge_bin="$(command -v mark-arm-bridge)"
  elif [[ -x "${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge" ]]; then
    bridge_bin="${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge"
  fi

  if [[ -n "$bridge_bin" ]]; then
    PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" status --json > "$OUT_DIR/logs/bridge_status.json" 2>&1 || true
    PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" detect --json > "$OUT_DIR/logs/bridge_detect.json" 2>&1 || true
    PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" verify --json > "$OUT_DIR/logs/bridge_verify.json" 2>&1 || true
    log "Captured mark-arm-bridge status/detect/verify JSON."
  else
    log "WARNING: mark-arm-bridge CLI not found."
  fi
}

get_active_backend() {
  local bridge_bin=""
  if command -v mark-arm-bridge >/dev/null 2>&1; then
    bridge_bin="$(command -v mark-arm-bridge)"
  elif [[ -x "${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge" ]]; then
    bridge_bin="${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge"
  fi
  if [[ -n "$bridge_bin" ]]; then
    PYTHONDONTWRITEBYTECODE=1 python3 -B -c '
import json, subprocess, sys
cp = subprocess.run([sys.argv[1], "detect", "--json"], capture_output=True, text=True)
try:
    d = json.loads(cp.stdout)
    print(d.get("backend") or "none")
except Exception:
    print("unknown")
' "$bridge_bin" 2>/dev/null || echo "unknown"
  else
    echo "unknown"
  fi
}

# Matrix definition: apk_filename | package_name | launch_component_or_auto | expected_abi | needs_arm32
APK_MATRIX=(
  "VLC-Android-3.7.1-armeabi-v7a.apk|org.videolan.vlc|org.videolan.vlc/.StartActivity|armeabi-v7a|1"
  "VLC-Android-3.7.1-arm64-v8a.apk|org.videolan.vlc|org.videolan.vlc/.StartActivity|arm64-v8a|0"
  "VLC-Android-3.7.1-x86_64.apk|org.videolan.vlc|org.videolan.vlc/.StartActivity|x86_64|0"
  "termux-arm32.apk|com.termux|com.termux/.app.TermuxActivity|armeabi-v7a|1"
  "termux-arm64.apk|com.termux|com.termux/.app.TermuxActivity|arm64-v8a|0"
  "syncthing-arm32.apk|com.nutomic.syncthingandroid|AUTO|armeabi-v7a|1"
  "syncthing-arm64.apk|com.nutomic.syncthingandroid|AUTO|arm64-v8a|0"
  "keepassdx.apk|com.kunzisoft.keepass.free|AUTO|multi|0"
  "newpipe.apk|org.schabi.newpipe|AUTO|multi|0"
  "opencalculator.apk|com.darkempire78.opencalculator|AUTO|noarch|0"
)

resolve_launcher_activity() {
  local pkg="$1"
  waydroid shell cmd package resolve-activity --brief -c android.intent.category.LAUNCHER "$pkg" 2>/dev/null \
    | tail -n 1 | tr -d '\r\n'
}

extract_am_total_time_ms() {
  local am_out="$1"
  local val
  val="$(printf '%s\n' "$am_out" | awk -F': ' '/TotalTime:/ {print $2; exit}' | tr -d '\r\n ')"
  if [[ -z "$val" ]]; then
    val="$(printf '%s\n' "$am_out" | awk -F': ' '/WaitTime:/ {print $2; exit}' | tr -d '\r\n ')"
  fi
  echo "${val:-NA}"
}

test_single_apk() {
  local backend="$1"
  local apk_file="$2"
  local pkg="$3"
  local component="$4"
  local expected_abi="$5"
  local needs_arm32="$6"
  local apk_path="${APKS_DIR}/${apk_file}"
  local tag="${backend}__${apk_file%.apk}"

  if [[ "$backend" == "teto" && "$needs_arm32" -eq 1 ]]; then
    log "SKIP  $apk_file ($pkg): teto is ARM64-only"
    printf "%s\t%s\t%s\t%s\tSKIPPED_ARM64_ONLY\tNA\tNA\tNA\tNA\t0\t0\tteto_no_arm32\n" \
      "$backend" "$apk_file" "$pkg" "$expected_abi" >> "$RESULTS_TSV"
    return 0
  fi

  if [[ ! -f "$apk_path" ]]; then
    log "MISS  $apk_file ($pkg): not found in $APKS_DIR"
    printf "%s\t%s\t%s\t%s\tMISSING_APK\tNA\tNA\tNA\tNA\t0\t0\tfile_not_found\n" \
      "$backend" "$apk_file" "$pkg" "$expected_abi" >> "$RESULTS_TSV"
    return 0
  fi

  if [[ "$DRY_RUN" -eq 1 ]]; then
    log "DRY   $apk_file -> pkg=$pkg expected_abi=$expected_abi component=$component"
    printf "%s\t%s\t%s\t%s\tDRY_RUN\tNA\tNA\tNA\tNA\t0\t0\tdry_run\n" \
      "$backend" "$apk_file" "$pkg" "$expected_abi" >> "$RESULTS_TSV"
    return 0
  fi

  log "TEST  [$backend] $apk_file ($pkg, expected_abi=$expected_abi)"

  # Clean uninstall previous variant (e.g. switching VLC arm32 -> arm64 -> x86_64)
  timeout "$TIMEOUT_SECS" waydroid app remove "$pkg" >/dev/null 2>&1 || true
  timeout 15 waydroid shell logcat -c >/dev/null 2>&1 || true

  local tomb_before tomb_after
  tomb_before="$(waydroid shell ls -1 /data/tombstones 2>/dev/null | sort || true)"

  # Install APK
  if ! timeout "$TIMEOUT_SECS" waydroid app install "$apk_path" > "$OUT_DIR/logs/${tag}_install.log" 2>&1; then
    log "FAIL  install failed for $apk_file"
    printf "%s\t%s\t%s\t%s\tINSTALL_FAILED\tNA\tNA\tNA\tNA\t0\t0\tsee_${tag}_install.log\n" \
      "$backend" "$apk_file" "$pkg" "$expected_abi" >> "$RESULTS_TSV"
    return 0
  fi

  # Inspect primaryCpuAbi
  local primary_abi
  primary_abi="$(waydroid shell dumpsys package "$pkg" 2>/dev/null \
    | awk -F'=' '/primaryCpuAbi=/ {print $2; exit}' | tr -d '\r\n ')"
  primary_abi="${primary_abi:-unknown}"

  # Resolve launcher component if AUTO
  if [[ "$component" == "AUTO" ]]; then
    component="$(resolve_launcher_activity "$pkg")"
  fi

  # Cold launch
  local cold_out cold_ms="NA"
  if [[ -n "$component" && "$component" != *"No activity found"* ]]; then
    cold_out="$(timeout "$TIMEOUT_SECS" waydroid shell am start -W -S -n "$component" 2>&1 || true)"
    printf '%s\n' "$cold_out" > "$OUT_DIR/logs/${tag}_cold_launch.log"
    cold_ms="$(extract_am_total_time_ms "$cold_out")"
  else
    timeout "$TIMEOUT_SECS" waydroid shell monkey -p "$pkg" -c android.intent.category.LAUNCHER 1 \
      > "$OUT_DIR/logs/${tag}_cold_launch.log" 2>&1 || true
  fi
  sleep 4

  # Verify process alive + collect dumpsys meminfo
  local pid_alive
  pid_alive="$(waydroid shell pidof "$pkg" 2>/dev/null | tr -d '\r\n' || true)"
  waydroid shell dumpsys meminfo "$pkg" > "$OUT_DIR/logs/${tag}_meminfo.log" 2>&1 || true
  local pss_kb
  pss_kb="$(awk '/TOTAL PSS:/ {print $3; exit} /TOTAL / {print $2; exit}' "$OUT_DIR/logs/${tag}_meminfo.log" 2>/dev/null || true)"
  pss_kb="${pss_kb:-NA}"

  # Warm launch (send Home, wait 2s, relaunch without -S)
  local warm_out warm_ms="NA"
  waydroid shell input keyevent 3 >/dev/null 2>&1 || true
  sleep 2
  if [[ -n "$component" && "$component" != *"No activity found"* ]]; then
    warm_out="$(timeout "$TIMEOUT_SECS" waydroid shell am start -W -n "$component" 2>&1 || true)"
    printf '%s\n' "$warm_out" > "$OUT_DIR/logs/${tag}_warm_launch.log"
    warm_ms="$(extract_am_total_time_ms "$warm_out")"
  fi
  sleep 2

  # Capture logcat errors / ANRs / translator crashes
  waydroid shell logcat -d -v time > "$OUT_DIR/logs/${tag}_logcat_full.log" 2>&1 || true
  grep -Ei "Fatal signal|ANR in|FATAL EXCEPTION|SIGSEGV|SIGABRT|SIGTRAP|ndk_translation|houdini|berberis|NativeBridge|${pkg}" \
    "$OUT_DIR/logs/${tag}_logcat_full.log" > "$OUT_DIR/logs/${tag}_logcat_filtered.log" 2>&1 || true
  local fatal_hits
  fatal_hits="$(grep -Eic "Fatal signal|ANR in|FATAL EXCEPTION" "$OUT_DIR/logs/${tag}_logcat_filtered.log" 2>/dev/null || true)"
  fatal_hits="${fatal_hits:-0}"

  # Tombstone delta
  tomb_after="$(waydroid shell ls -1 /data/tombstones 2>/dev/null | sort || true)"
  local new_tombs
  new_tombs="$(comm -13 <(printf '%s\n' "$tomb_before") <(printf '%s\n' "$tomb_after") | sed '/^$/d' | wc -l | tr -d ' ')"

  local status="PASS"
  local notes="ok"
  if [[ -z "$pid_alive" ]]; then
    status="PROCESS_NOT_RUNNING"
    notes="pidof_empty_after_launch"
  elif [[ "$fatal_hits" -gt 0 || "$new_tombs" -gt 0 ]]; then
    status="CRASH_OR_ANR"
    notes="fatal_hits=${fatal_hits},new_tombstones=${new_tombs}"
  elif [[ "$expected_abi" != "multi" && "$expected_abi" != "noarch" && "$primary_abi" != "$expected_abi" ]]; then
    status="ABI_MISMATCH"
    notes="expected=${expected_abi},got=${primary_abi}"
  fi

  log "DONE  [$backend] $apk_file -> status=$status primary_abi=$primary_abi cold=${cold_ms}ms warm=${warm_ms}ms pss=${pss_kb}kB fatals=$fatal_hits tombs=$new_tombs"
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$backend" "$apk_file" "$pkg" "$expected_abi" "$status" "$primary_abi" \
    "$cold_ms" "$warm_ms" "$pss_kb" "$fatal_hits" "$new_tombs" "$notes" >> "$RESULTS_TSV"

  # Force-stop & uninstall cleanly so next ABI variant starts clean
  waydroid shell am force-stop "$pkg" >/dev/null 2>&1 || true
  timeout "$TIMEOUT_SECS" waydroid app remove "$pkg" >/dev/null 2>&1 || true
}

run_matrix_for_backend() {
  local backend="$1"
  log "=== [2/5] Running Real APK Matrix for Active Backend: $backend ==="
  for entry in "${APK_MATRIX[@]}"; do
    IFS='|' read -r apk_file pkg comp exp_abi needs32 <<< "$entry"
    test_single_apk "$backend" "$apk_file" "$pkg" "$comp" "$exp_abi" "$needs32"
  done
}

test_waydroid_restart_persistence() {
  log "=== [3/5] Testing Waydroid Container Restart Persistence ==="
  if [[ "$DRY_RUN" -eq 1 ]]; then
    log "DRY   Would restart waydroid-container.service and re-verify mark-arm-bridge."
    return 0
  fi
  local before_backend after_backend
  before_backend="$(get_active_backend)"
  run_root systemctl restart waydroid-container.service
  if ! wait_for_android_boot; then
    log "FAIL  Waydroid did not reach sys.boot_completed=1 within 90s after restart."
    echo "RESTART_FAILED" > "$OUT_DIR/logs/restart_persistence.txt"
    return 1
  fi
  after_backend="$(get_active_backend)"
  if command -v mark-arm-bridge >/dev/null 2>&1; then
    PYTHONDONTWRITEBYTECODE=1 mark-arm-bridge verify --json > "$OUT_DIR/logs/bridge_verify_post_restart.json" 2>&1 || true
  fi
  if [[ "$before_backend" == "$after_backend" ]]; then
    log "PASS  Backend persisted across container restart: $after_backend"
    echo "PASS:$after_backend" > "$OUT_DIR/logs/restart_persistence.txt"
  else
    log "FAIL  Backend drifted across restart: before=$before_backend after=$after_backend"
    echo "DRIFT:${before_backend}->${after_backend}" > "$OUT_DIR/logs/restart_persistence.txt"
    return 1
  fi
}

switch_backend_and_verify() {
  local target="$1"
  local bridge_bin
  bridge_bin="$(command -v mark-arm-bridge || echo "${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge")"
  local zip_arg=()
  case "$target" in
    libndk)
      if [[ -f "${DOWNLOADS_DIR}/libndk-android13-68734c52.zip" ]]; then
        zip_arg=(--zip "${DOWNLOADS_DIR}/libndk-android13-68734c52.zip" --expected-sha256 "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0" --safe-translator-mode)
      else
        zip_arg=(--download --safe-translator-mode)
      fi
      ;;
    libhoudini)
      if [[ -f "${DOWNLOADS_DIR}/libhoudini-android13-2f8f0886.zip" ]]; then
        zip_arg=(--zip "${DOWNLOADS_DIR}/libhoudini-android13-2f8f0886.zip" --expected-sha256 "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5")
      else
        zip_arg=(--download)
      fi
      ;;
    teto)
      if [[ -f "${DOWNLOADS_DIR}/teto-a13-files-v1.0.0.zip" ]]; then
        zip_arg=(--zip "${DOWNLOADS_DIR}/teto-a13-files-v1.0.0.zip" --expected-sha256 "8a70cd0129ab9a6fedc3c53088ae031e9e3db0797df41e99990463080b085030")
      else
        zip_arg=(--download)
      fi
      ;;
    *)
      echo "Unsupported backend: $target" >&2
      return 2
      ;;
  esac

  log "Switching Waydroid ARM bridge -> $target ..."
  if [[ "$DRY_RUN" -eq 1 ]]; then
    log "DRY   run_root $bridge_bin switch-backend --backend $target --android-version 13 ${zip_arg[*]} --restart --yes"
    return 0
  fi
  run_root env PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" switch-backend \
    --backend "$target" \
    --android-version 13 \
    "${zip_arg[@]}" \
    --restart \
    --yes > "$OUT_DIR/logs/switch_${target}.log" 2>&1
  wait_for_android_boot
  PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" verify --json > "$OUT_DIR/logs/verify_${target}.json" 2>&1 || true
}

build_summary_json() {
  log "=== [5/5] Writing Structured JSON Report -> $SUMMARY_JSON ==="
  PYTHONDONTWRITEBYTECODE=1 python3 -B - "$RESULTS_TSV" "$OUT_DIR" "$SUMMARY_JSON" <<'PYEOF'
import csv, json, os, pathlib, sys, time

tsv_path = pathlib.Path(sys.argv[1])
out_dir = pathlib.Path(sys.argv[2])
summary_path = pathlib.Path(sys.argv[3])

cpu = {}
try:
    txt = pathlib.Path("/proc/cpuinfo").read_text(encoding="utf-8", errors="replace")
    flags = set()
    for line in txt.splitlines():
        if ":" not in line:
            continue
        k, v = [x.strip() for x in line.split(":", 1)]
        if k in ("vendor_id", "model name", "cpu family", "model", "stepping") and k not in cpu:
            cpu[k.replace(" ", "_")] = v
        elif k == "flags" and not flags:
            flags = set(v.split())
    cpu["hypervisor"] = "hypervisor" in flags
    cpu["isa_flags"] = {
        f: (f in flags)
        for f in ("ssse3", "sse4_1", "sse4_2", "popcnt", "movbe", "avx", "avx2", "fma", "f16c", "bmi1", "bmi2", "aes", "pclmulqdq", "sha_ni", "abm", "lzcnt")
    }
except Exception as exc:
    cpu["error"] = str(exc)

rows = []
with tsv_path.open("r", encoding="utf-8") as fh:
    for r in csv.DictReader(fh, delimiter="\t"):
        rows.append(r)

restart_file = out_dir / "logs/restart_persistence.txt"
rollback_file = out_dir / "logs/rollback_result.txt"

report = {
    "schema_version": 1,
    "script": "scripts/testing/run_waydroid_arm_apk_matrix.sh",
    "generated_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "kernel": os.uname().release,
    "host_cpu": cpu,
    "restart_persistence": restart_file.read_text(encoding="utf-8").strip() if restart_file.is_file() else "not_run",
    "rollback_test": rollback_file.read_text(encoding="utf-8").strip() if rollback_file.is_file() else "not_run",
    "counts": {
        "total": len(rows),
        "pass": sum(1 for r in rows if r["status"] == "PASS"),
        "failed": sum(1 for r in rows if r["status"] not in ("PASS", "SKIPPED_ARM64_ONLY", "MISSING_APK", "DRY_RUN")),
        "skipped": sum(1 for r in rows if r["status"] in ("SKIPPED_ARM64_ONLY", "MISSING_APK", "DRY_RUN")),
    },
    "results": rows,
}
summary_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
print(f"Summary written to {summary_path} (total={report['counts']['total']} pass={report['counts']['pass']} failed={report['counts']['failed']})")
PYEOF
}

main() {
  collect_host_preflight
  local initial_backend
  initial_backend="$(get_active_backend)"
  log "Active ARM translation backend detected: $initial_backend"

  run_matrix_for_backend "$initial_backend"

  if [[ "$DO_RESTART_TEST" -eq 1 ]]; then
    test_waydroid_restart_persistence || true
  fi

  if [[ "$DO_SWITCH_TEST" -eq 1 ]]; then
    log "=== [4/5] Multi-Backend Switch Matrix ($SWITCH_BACKENDS) ==="
    IFS=',' read -ra backend_list <<< "$SWITCH_BACKENDS"
    for b in "${backend_list[@]}"; do
      b="$(echo "$b" | tr -d ' ')"
      [[ -z "$b" ]] && continue
      if [[ "$b" != "$initial_backend" ]]; then
        switch_backend_and_verify "$b"
        run_matrix_for_backend "$b"
      fi
    done
  fi

  if [[ "$DO_ROLLBACK_TEST" -eq 1 ]]; then
    log "Testing mark-arm-bridge rollback ..."
    if [[ "$DRY_RUN" -eq 1 ]]; then
      log "DRY   Would run mark-arm-bridge rollback --restart --yes"
      echo "DRY_RUN" > "$OUT_DIR/logs/rollback_result.txt"
    else
      local bridge_bin
      bridge_bin="$(command -v mark-arm-bridge || echo "${REPO_ROOT}/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge")"
      if run_root env PYTHONDONTWRITEBYTECODE=1 "$bridge_bin" rollback --restart --yes > "$OUT_DIR/logs/rollback.log" 2>&1; then
        wait_for_android_boot || true
        echo "PASS:$(get_active_backend)" > "$OUT_DIR/logs/rollback_result.txt"
      else
        echo "FAILED" > "$OUT_DIR/logs/rollback_result.txt"
      fi
    fi
  fi

  build_summary_json
  log "All logs and evidence stored in: $OUT_DIR"
}

main "$@"
