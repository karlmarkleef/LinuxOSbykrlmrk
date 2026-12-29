#!/usr/bin/env bash
# Mark Linux Pacman GPG Keyring Bootstrap, Repair, and Verification Utility
#
# Permanently repairs and verifies the Pacman GPG trust chain using ONLY
# official distribution keyrings (/usr/share/pacman/keyrings/archlinux*) and
# the independent Mark Linux custom public keyring (/usr/share/pacman/keyrings/marklinux*).
#
# Security guarantees (fail-closed):
# - NEVER sets SigLevel = Never or TrustAll, and refuses to proceed if pacman.conf does.
# - NEVER invokes pacman with --skippgpcheck or bypasses signature verification.
# - NEVER blindly imports arbitrary keys from keyservers (--recv-keys).
# - NEVER locally signs unknown maintainer keys to silence trust errors.
# - NEVER accepts or writes private GPG key material into /usr/share/pacman/keyrings.
# - Keeps official Arch Linux trust and [marklinux-custom] trust cryptographically separate.
# - Cleans up ephemeral gpg-agent daemons on exit so chroot/mount teardown never hangs.
set -Eeuo pipefail

readonly DEFAULT_GPGDIR="/etc/pacman.d/gnupg"
readonly DEFAULT_PACMAN_CONF="/etc/pacman.conf"
readonly DEFAULT_KEYRINGS_DIR="/usr/share/pacman/keyrings"
readonly DEFAULT_MIRRORLIST="/etc/pacman.d/mirrorlist"
# 2026-01-01T00:00:00Z — protects against wildly skewed RTC clocks invalidating 2026 signatures.
readonly DEFAULT_MIN_EPOCH="1767225600"

mode="repair"
gpgdir="$DEFAULT_GPGDIR"
pacman_conf="$DEFAULT_PACMAN_CONF"
keyrings_dir="$DEFAULT_KEYRINGS_DIR"
mirrorlist="$DEFAULT_MIRRORLIST"
min_epoch="$DEFAULT_MIN_EPOCH"
force_reinit=0
refresh_keyring=0
skip_root_check=0
skip_clock_sync=0
gpg_touched=0

usage() {
  cat <<'EOF'
Usage: mark-pacman-keyring-repair [OPTIONS]

Modes:
  (default)             Initialize/populate and verify official Arch and Mark Linux keyrings.
  --boot-init           Idempotent boot initializer (fast no-op if keyring already verifies).
  --verify-only         Read-only fail-closed verification of SigLevel, clock, and trustdb.
  --refresh-keyring     Also refresh archlinux-keyring from official mirrors (with strict GPG)
                        and re-populate keyrings.
  --force-reinit        Safely reset a broken/uninitialized gpgdir before running --init.

Path & Testing Options:
  --gpgdir <dir>        Alternate Pacman GPG directory (default: /etc/pacman.d/gnupg)
  --pacman-conf <file>  Alternate pacman.conf (default: /etc/pacman.conf)
  --keyrings-dir <dir>  Alternate source keyrings dir (default: /usr/share/pacman/keyrings)
  --mirrorlist <file>   Alternate mirrorlist path (default: /etc/pacman.d/mirrorlist)
  --min-epoch <sec>     Minimum acceptable UTC Unix timestamp (default: 1767225600)
  --skip-root-check     Allowed ONLY when --gpgdir is not /etc/pacman.d/gnupg (isolated tests)
  --skip-clock-sync     Skip systemd-timesyncd activation attempt (still validates clock)
  -h, --help            Show this help message
EOF
}

log_info() {
  printf '[mark-pacman-keyring] %s\n' "$*"
}

log_err() {
  printf '[mark-pacman-keyring] ERROR: %s\n' "$*" >&2
}

cleanup_gpg_agent() {
  if (( gpg_touched )) && [[ -d "$gpgdir" ]] && command -v gpgconf >/dev/null 2>&1; then
    gpgconf --homedir "$gpgdir" --kill all >/dev/null 2>&1 || true
  fi
}
trap cleanup_gpg_agent EXIT INT TERM

while [[ $# -gt 0 ]]; do
  case "$1" in
    --boot-init)
      mode="boot-init"
      shift
      ;;
    --verify-only|--check)
      mode="verify-only"
      shift
      ;;
    --refresh-keyring)
      refresh_keyring=1
      shift
      ;;
    --force-reinit)
      force_reinit=1
      shift
      ;;
    --gpgdir)
      [[ $# -ge 2 ]] || { log_err "Missing value for $1"; exit 2; }
      gpgdir="$2"
      shift 2
      ;;
    --pacman-conf)
      [[ $# -ge 2 ]] || { log_err "Missing value for $1"; exit 2; }
      pacman_conf="$2"
      shift 2
      ;;
    --keyrings-dir)
      [[ $# -ge 2 ]] || { log_err "Missing value for $1"; exit 2; }
      keyrings_dir="$2"
      shift 2
      ;;
    --mirrorlist)
      [[ $# -ge 2 ]] || { log_err "Missing value for $1"; exit 2; }
      mirrorlist="$2"
      shift 2
      ;;
    --min-epoch)
      [[ $# -ge 2 ]] || { log_err "Missing value for $1"; exit 2; }
      min_epoch="$2"
      shift 2
      ;;
    --skip-root-check)
      skip_root_check=1
      shift
      ;;
    --skip-clock-sync)
      skip_clock_sync=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      log_err "Unknown option: $1"
      usage >&2
      exit 2
      ;;
  esac
done

if [[ -z "$gpgdir" || -z "$pacman_conf" || -z "$keyrings_dir" || -z "$mirrorlist" ]]; then
  log_err "Path options must be non-empty."
  exit 2
fi
if [[ ! "$min_epoch" =~ ^[0-9]+$ ]]; then
  log_err "--min-epoch must be a non-negative integer: $min_epoch"
  exit 2
fi
if [[ "$mode" == "verify-only" && ( "$force_reinit" -eq 1 || "$refresh_keyring" -eq 1 ) ]]; then
  log_err "--verify-only cannot be combined with --force-reinit or --refresh-keyring."
  exit 2
fi

check_privileges() {
  if [[ "$mode" == "verify-only" ]]; then
    return 0
  fi
  local norm_gpgdir
  norm_gpgdir="$(realpath -m -- "$gpgdir")"
  if (( EUID != 0 )); then
    if (( skip_root_check )) && [[ "$norm_gpgdir" != "$DEFAULT_GPGDIR" ]]; then
      return 0
    fi
    log_err "Repair/initialization of $gpgdir requires root privileges (use sudo)."
    exit 3
  fi
}

require_tools() {
  local tool
  for tool in gpg awk grep stat; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      log_err "Required tool missing: $tool"
      exit 4
    fi
  done
  if [[ "$mode" != "verify-only" ]]; then
    if ! command -v pacman-key >/dev/null 2>&1; then
      log_err "Required tool missing: pacman-key"
      exit 4
    fi
  fi
  if (( refresh_keyring )); then
    if ! command -v pacman >/dev/null 2>&1; then
      log_err "Required tool missing for --refresh-keyring: pacman"
      exit 4
    fi
  fi
}

# Enforce strict SigLevel policy in pacman.conf (fail-closed, exit 10).
# Rejects Never/TrustAll (including Package*/Database* prefixed forms), last-wins
# global downgrades, per-repository Optional/PackageOptional downgrades, and any
# weakened [marklinux-custom] policy.
audit_pacman_conf_siglevel() {
  if [[ ! -f "$pacman_conf" || ! -r "$pacman_conf" ]]; then
    log_err "pacman configuration not found or unreadable: $pacman_conf"
    exit 10
  fi

  local rc=0
  awk '
    BEGIN {
      section = ""
      global_siglevel = ""
      has_custom_section = 0
      custom_siglevel = ""
      bad = 0
    }
    {
      line = $0
      sub(/#.*/, "", line)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
      if (line == "") next
      if (line ~ /^\[[^]]+\]$/) {
        section = substr(line, 2, length(line) - 2)
        if (section == "marklinux-custom") has_custom_section = 1
        next
      }
      if (line ~ /^(LocalFile|RemoteFile)?SigLevel[[:space:]]*=/) {
        val = line
        sub(/^[^=]*=[[:space:]]*/, "", val)
        if (val ~ /(^|[[:space:]])(Package|Database)?(Never|TrustAll)([[:space:]]|$)/) {
          printf "Forbidden insecure SigLevel in [%s]: %s\n", section, line > "/dev/stderr"
          bad = 1
        }
        if (line ~ /^SigLevel[[:space:]]*=/) {
          if (section == "options") {
            global_siglevel = val
          } else if (section == "marklinux-custom") {
            custom_siglevel = val
          } else if (section != "") {
            repo_siglevel[section] = val
          }
        }
      }
    }
    END {
      if (bad) exit 10
      if (global_siglevel == "" ||
          global_siglevel !~ /(^|[[:space:]])(Package)?Required([[:space:]]|$)/ ||
          global_siglevel ~ /(^|[[:space:]])(Package)?Optional([[:space:]]|$)/) {
        print "Final global [options] SigLevel must enforce Required package signatures (never Optional/Never/TrustAll)." > "/dev/stderr"
        exit 10
      }
      for (r in repo_siglevel) {
        rv = repo_siglevel[r]
        if (rv ~ /(^|[[:space:]])(Package)?Optional([[:space:]]|$)/ ||
            rv !~ /(^|[[:space:]])(Package)?Required([[:space:]]|$)/) {
          printf "Repository [%s] weakens SigLevel: %s\n", r, rv > "/dev/stderr"
          exit 10
        }
      }
      if (has_custom_section) {
        if (custom_siglevel !~ /(^|[[:space:]])(Package)?Required([[:space:]]|$)/ ||
            custom_siglevel !~ /(^|[[:space:]])DatabaseRequired([[:space:]]|$)/ ||
            custom_siglevel ~ /(^|[[:space:]])(Package|Database)?Optional([[:space:]]|$)/) {
          print "[marklinux-custom] must enforce SigLevel = Required DatabaseRequired." > "/dev/stderr"
          exit 10
        }
      }
    }
  ' < "$pacman_conf" || rc=$?

  if (( rc != 0 )); then
    log_err "pacman.conf signature policy audit failed ($pacman_conf)."
    exit 10
  fi
}

# Verify system clock sanity before GPG verification (fail-closed, exit 11).
verify_system_clock() {
  if [[ "$mode" != "verify-only" ]] && (( ! skip_clock_sync )); then
    if [[ -d /run/systemd/system ]] && command -v systemctl >/dev/null 2>&1; then
      if systemctl list-unit-files systemd-timesyncd.service >/dev/null 2>&1; then
        if ! systemctl is-active --quiet systemd-timesyncd.service 2>/dev/null; then
          systemctl start systemd-timesyncd.service >/dev/null 2>&1 || true
        fi
      fi
    fi
  fi

  local now_epoch
  now_epoch="$(date -u +%s)"
  if [[ ! "$now_epoch" =~ ^[0-9]+$ ]] || (( now_epoch < min_epoch )); then
    log_err "System clock is severely skewed (UTC epoch=$now_epoch < minimum=$min_epoch). Synchronize time (NTP/RTC) before verifying PGP signatures."
    exit 11
  fi
}

# Parse active 40-hex uppercase fingerprints from a pacman *-trusted or *-revoked file.
parse_fpr_list() {
  local file="$1"
  if [[ ! -f "$file" ]]; then
    return 0
  fi
  awk -F: -v src="$file" '
    {
      line = $0
      sub(/#.*/, "", line)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
      if (line == "") next
      split(line, parts, ":")
      fpr = toupper(parts[1])
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", fpr)
      if (fpr !~ /^[0-9A-F]{40}$/) {
        printf "Invalid 40-hex fingerprint in %s: %s\n", src, line > "/dev/stderr"
        exit 12
      }
      print fpr
    }
  ' < "$file"
}

# Reject both ASCII-armored and binary OpenPGP secret-key packets in public keyring blobs.
assert_public_keyring_has_no_secret_packets() {
  local blob="$1"
  local packets
  if ! packets="$(gpg --batch --no-tty --list-packets -- "$blob" 2>/dev/null)"; then
    log_err "Unable to parse OpenPGP packets in public keyring: $blob"
    exit 13
  fi
  if grep -Eq '^:secret (sub )?key packet:' <<< "$packets"; then
    log_err "Binary OpenPGP secret key packet detected inside public keyring: $blob"
    exit 13
  fi
}

# Verify source distribution keyrings exist and contain ZERO private key material (exits 12/13).
audit_source_keyrings() {
  if [[ ! -d "$keyrings_dir" ]]; then
    log_err "Source keyrings directory not found: $keyrings_dir"
    exit 12
  fi
  if [[ ! -s "$keyrings_dir/archlinux.gpg" || ! -s "$keyrings_dir/archlinux-trusted" ]]; then
    log_err "Official Arch keyring files missing or empty in $keyrings_dir (need archlinux.gpg and archlinux-trusted)."
    exit 12
  fi

  # Reject any secret key files or ASCII-armored private key blocks in source keyrings.
  if [[ -e "$keyrings_dir/secring.gpg" || -e "$keyrings_dir/private-keys-v1.d" ]]; then
    log_err "Forbidden private key artifact found inside source keyrings directory: $keyrings_dir"
    exit 13
  fi
  local priv_marker="BEGIN PGP ""PRIVATE KEY BLOCK"
  if grep -rnq -- "$priv_marker" "$keyrings_dir" 2>/dev/null; then
    log_err "ASCII-armored private PGP key block detected inside $keyrings_dir!"
    exit 13
  fi
  assert_public_keyring_has_no_secret_packets "$keyrings_dir/archlinux.gpg"

  # Validate archlinux-trusted and archlinux-revoked fingerprint syntax.
  local arch_trusted_list
  arch_trusted_list="$(parse_fpr_list "$keyrings_dir/archlinux-trusted")" || exit 12
  if [[ -z "$arch_trusted_list" ]]; then
    log_err "No valid trusted master fingerprints found in $keyrings_dir/archlinux-trusted."
    exit 12
  fi
  if [[ -f "$keyrings_dir/archlinux-revoked" ]]; then
    parse_fpr_list "$keyrings_dir/archlinux-revoked" >/dev/null || exit 12
  fi

  # Validate optional Mark Linux custom public keyring consistency.
  local has_ml_gpg=0 has_ml_trusted=0
  [[ -s "$keyrings_dir/marklinux.gpg" ]] && has_ml_gpg=1
  [[ -s "$keyrings_dir/marklinux-trusted" ]] && has_ml_trusted=1
  if (( has_ml_gpg != has_ml_trusted )); then
    log_err "Partial Mark Linux custom keyring in $keyrings_dir: both marklinux.gpg and marklinux-trusted must be present together."
    exit 12
  fi
  if (( has_ml_gpg )); then
    assert_public_keyring_has_no_secret_packets "$keyrings_dir/marklinux.gpg"
    local ml_trusted_list
    ml_trusted_list="$(parse_fpr_list "$keyrings_dir/marklinux-trusted")" || exit 12
    if [[ -z "$ml_trusted_list" ]]; then
      log_err "No valid trusted fingerprints found in $keyrings_dir/marklinux-trusted."
      exit 12
    fi
    if [[ -f "$keyrings_dir/marklinux-revoked" ]]; then
      parse_fpr_list "$keyrings_dir/marklinux-revoked" >/dev/null || exit 12
    fi
    # Ensure Mark Linux custom fingerprints never overlap with official Arch master keys.
    local overlap
    overlap="$(comm -12 <(printf '%s\n' "$arch_trusted_list" | LC_ALL=C sort -u) <(printf '%s\n' "$ml_trusted_list" | LC_ALL=C sort -u))"
    if [[ -n "$overlap" ]]; then
      log_err "Trust domain violation: Mark Linux custom key overlaps Arch master key: $overlap"
      exit 13
    fi
  fi
}

has_local_secret_key() {
  [[ -d "$gpgdir" ]] || return 1
  gpg_touched=1
  local sec_out
  sec_out="$(gpg --homedir "$gpgdir" --batch --no-tty --with-colons --list-secret-keys 2>/dev/null || true)"
  grep -q '^sec:' <<< "$sec_out"
}

# Read-only fail-closed verification of $gpgdir trust state (exits 20..26 on failure).
verify_keyring() {
  if [[ ! -d "$gpgdir" ]]; then
    log_err "Pacman GPG directory does not exist: $gpgdir"
    return 20
  fi

  local perms world_digit norm_gpgdir fs_type
  norm_gpgdir="$(realpath -m -- "$gpgdir")"
  perms="$(stat -c '%a' "$gpgdir")"
  world_digit=$(( 8#${perms} & 8#002 ))
  if (( world_digit != 0 )); then
    fs_type="$(stat -f -c '%T' "$gpgdir" 2>/dev/null || true)"
    if (( skip_root_check )) && [[ "$norm_gpgdir" != "$DEFAULT_GPGDIR" ]] && [[ "$fs_type" == "v9fs" || "$fs_type" == "9p" || "$fs_type" == "fuseblk" ]]; then
      :
    else
      log_err "Pacman GPG directory is world-writable (mode $perms): $gpgdir"
      return 21
    fi
  fi

  if [[ ! -s "$gpgdir/pubring.gpg" && ! -s "$gpgdir/pubring.kbx" ]]; then
    log_err "Pacman public keyring (pubring.gpg/pubring.kbx) is missing or empty in $gpgdir"
    return 20
  fi
  if [[ ! -s "$gpgdir/trustdb.gpg" ]]; then
    log_err "Pacman trust database (trustdb.gpg) is missing or empty in $gpgdir"
    return 20
  fi

  if ! has_local_secret_key; then
    log_err "Pacman local signing master key is missing in $gpgdir (pacman-key --init has not completed)."
    return 22
  fi

  gpg_touched=1
  local pub_colons sec_colons
  pub_colons="$(gpg --homedir "$gpgdir" --batch --no-tty --with-colons --list-keys 2>/dev/null)" || {
    log_err "Failed to read public keys from $gpgdir"
    return 20
  }
  sec_colons="$(gpg --homedir "$gpgdir" --batch --no-tty --with-colons --list-secret-keys 2>/dev/null)" || {
    log_err "Failed to read local secret key metadata from $gpgdir"
    return 22
  }

  local arch_trusted_file="$keyrings_dir/archlinux-trusted"
  local arch_revoked_file="$keyrings_dir/archlinux-revoked"
  local ml_trusted_file="$keyrings_dir/marklinux-trusted"
  local ml_revoked_file="$keyrings_dir/marklinux-revoked"
  local has_marklinux=0
  if [[ -s "$keyrings_dir/marklinux.gpg" && -s "$ml_trusted_file" ]]; then
    has_marklinux=1
  fi

  # Verify:
  # 1) Every active Arch master key is present, not revoked/expired, locally trusted (f/u),
  #    and carries ownertrust (m/f/u).
  # 2) At least one Arch maintainer key (not a master key, not custom key, not local pacman key)
  #    has full computed Web-of-Trust validity (f) — proving trustdb is computed and not stale.
  # 3) Every active Mark Linux custom key (when present) is present, not revoked/expired,
  #    and has full validity (f/u), independent of Arch master keys.
  local verify_rc=0
  awk -v has_ml="$has_marklinux" \
      -v f_at="$arch_trusted_file" \
      -v f_ar="$arch_revoked_file" \
      -v f_mt="$ml_trusted_file" \
      -v f_mr="$ml_revoked_file" '
    function load_fprs(path, arr,    line, n, parts, fpr) {
      if (path == "") return
      while ((getline line < path) > 0) {
        sub(/#.*/, "", line)
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
        if (line == "") continue
        n = split(line, parts, ":")
        fpr = toupper(parts[1])
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", fpr)
        if (fpr ~ /^[0-9A-F]{40}$/) arr[fpr] = 1
      }
      close(path)
    }
    BEGIN {
      FS = ":"
      load_fprs(f_at, arch_trusted)
      load_fprs(f_ar, arch_revoked)
      if (has_ml == 1) {
        load_fprs(f_mt, ml_trusted)
        load_fprs(f_mr, ml_revoked)
      }
      section = "pub"
      need_fpr = 0
    }
    $0 == "__SEC_SPLIT__" {
      section = "sec"
      need_fpr = 0
      next
    }
    section == "pub" && $1 == "pub" {
      cur_val = $2
      cur_ot = $9
      need_fpr = 1
      next
    }
    section == "pub" && $1 == "fpr" && need_fpr == 1 {
      fpr = toupper($10)
      pub_present[fpr] = 1
      pub_val[fpr] = cur_val
      pub_ot[fpr] = cur_ot
      need_fpr = 0
      next
    }
    section == "sec" && $1 == "sec" {
      need_fpr = 1
      next
    }
    section == "sec" && $1 == "fpr" && need_fpr == 1 {
      local_sec[toupper($10)] = 1
      need_fpr = 0
      next
    }
    END {
      active_arch_masters = 0
      for (fpr in arch_trusted) {
        if (fpr in arch_revoked) continue
        active_arch_masters++
        if (!(fpr in pub_present)) {
          printf "Official Arch master key missing from keyring: %s\n", fpr > "/dev/stderr"
          exit 23
        }
        v = pub_val[fpr]
        ot = pub_ot[fpr]
        if (v == "r" || v == "e") {
          printf "Official Arch master key is revoked or expired (%s): %s\n", v, fpr > "/dev/stderr"
          exit 23
        }
        if (v != "f" && v != "u") {
          printf "Official Arch master key is not locally trusted (validity=%s): %s\n", v, fpr > "/dev/stderr"
          exit 23
        }
        if (ot != "m" && ot != "f" && ot != "u") {
          printf "Official Arch master key lacks ownertrust (ownertrust=%s): %s\n", ot, fpr > "/dev/stderr"
          exit 23
        }
      }
      if (active_arch_masters == 0) {
        print "No active official Arch master keys found." > "/dev/stderr"
        exit 23
      }

      # Verify Arch Web-of-Trust actually certifies official maintainer keys (validity=f).
      trusted_maintainers = 0
      for (fpr in pub_present) {
        if (fpr in local_sec) continue
        if (fpr in arch_trusted) continue
        if (fpr in ml_trusted) continue
        if (pub_val[fpr] == "f") {
          trusted_maintainers++
        }
      }
      if (trusted_maintainers < 1) {
        print "Trustdb has zero fully trusted Arch maintainer keys (keyring unpopulated or stale trustdb)." > "/dev/stderr"
        exit 24
      }

      # Independently verify Mark Linux custom repository public key trust when present.
      if (has_ml == 1) {
        active_ml = 0
        for (fpr in ml_trusted) {
          if (fpr in ml_revoked) continue
          active_ml++
          if (!(fpr in pub_present)) {
            printf "Mark Linux custom key missing from keyring: %s\n", fpr > "/dev/stderr"
            exit 25
          }
          v = pub_val[fpr]
          if (v == "r" || v == "e") {
            printf "Mark Linux custom key is revoked or expired (%s): %s\n", v, fpr > "/dev/stderr"
            exit 25
          }
          if (v != "f" && v != "u") {
            printf "Mark Linux custom key is not trusted (validity=%s): %s\n", v, fpr > "/dev/stderr"
            exit 25
          }
        }
        if (active_ml == 0) {
          print "No active non-revoked Mark Linux custom signing keys found." > "/dev/stderr"
          exit 25
        }
      }

      printf "TRUST_VERIFIED arch_masters=%d trusted_arch_maintainers=%d marklinux_enabled=%d\n", \
        active_arch_masters, trusted_maintainers, has_ml
    }
  ' <(printf '%s\n__SEC_SPLIT__\n%s\n' "$pub_colons" "$sec_colons") || verify_rc=$?

  if (( verify_rc != 0 )); then
    return "$verify_rc"
  fi

  # Verify cryptographic independence: Arch master keys do not certify Mark Linux custom keys.
  # Fail closed if gpg --list-sigs fails (even when called under `if verify_keyring`).
  if (( has_marklinux )); then
    local ml_fpr arch_master_ids raw_sigs sig_lines cross
    arch_master_ids="$(parse_fpr_list "$arch_trusted_file" | awk '{ print substr($1, 25, 16) }')" || return 26
    while IFS= read -r ml_fpr; do
      [[ -z "$ml_fpr" ]] && continue
      if [[ -s "$ml_revoked_file" ]] && grep -qi -- "^${ml_fpr}" "$ml_revoked_file"; then
        continue
      fi
      if ! raw_sigs="$(gpg --homedir "$gpgdir" --batch --no-tty --with-colons --list-sigs "$ml_fpr" 2>/dev/null)"; then
        log_err "Failed to inspect signatures on Mark Linux custom key $ml_fpr (fail-closed)."
        return 26
      fi
      sig_lines="$(awk -F: '$1 == "sig" { print toupper($5) }' <<< "$raw_sigs")"
      cross="$(comm -12 <(printf '%s\n' "$arch_master_ids" | LC_ALL=C sort -u) <(printf '%s\n' "$sig_lines" | LC_ALL=C sort -u))"
      if [[ -n "$cross" ]]; then
        log_err "Trust domain violation: Mark Linux custom key $ml_fpr is cross-signed by Arch master key ID(s): $cross"
        return 26
      fi
    done < <(parse_fpr_list "$ml_trusted_file")
  fi

  return 0
}

safe_reset_gpgdir() {
  if [[ -L "$gpgdir" ]]; then
    log_err "Refusing to reset symlink path: $gpgdir"
    exit 5
  fi
  local resolved
  resolved="$(realpath -m -- "$gpgdir")"
  case "$resolved" in
    /|/bin|/boot|/dev|/etc|/etc/pacman.d|/home|/lib|/lib64|/mnt|/opt|/proc|/root|/run|/sbin|/srv|/sys|/tmp|/usr|/var)
      log_err "Refusing to reset unsafe path: $resolved"
      exit 5
      ;;
  esac
  if [[ -e "$gpgdir" && ! -d "$gpgdir" ]]; then
    log_err "Refusing to reset non-directory path: $gpgdir"
    exit 5
  fi
  if [[ -d "$gpgdir" ]]; then
    if command -v gpgconf >/dev/null 2>&1; then
      gpgconf --homedir "$gpgdir" --kill all >/dev/null 2>&1 || true
    fi
    rm -rf -- "$gpgdir"
  fi
}

run_bootstrap_and_populate() {
  gpg_touched=1
  if (( force_reinit )); then
    log_info "Resetting Pacman GPG directory (--force-reinit): $gpgdir"
    safe_reset_gpgdir
  fi

  if ! has_local_secret_key || [[ ! -s "$gpgdir/trustdb.gpg" ]]; then
    log_info "Initializing Pacman keyring via pacman-key --init ($gpgdir)..."
    pacman-key --config "$pacman_conf" --gpgdir "$gpgdir" --init
  else
    log_info "Existing local Pacman master signing key detected in $gpgdir."
  fi

  log_info "Populating official Arch Linux keyring from $keyrings_dir..."
  pacman-key --config "$pacman_conf" --gpgdir "$gpgdir" --populate-from "$keyrings_dir" --populate archlinux

  if [[ -s "$keyrings_dir/marklinux.gpg" && -s "$keyrings_dir/marklinux-trusted" ]]; then
    log_info "Populating independent Mark Linux custom keyring from $keyrings_dir..."
    pacman-key --config "$pacman_conf" --gpgdir "$gpgdir" --populate-from "$keyrings_dir" --populate marklinux
  fi

  if (( refresh_keyring )); then
    if [[ ! -f "$mirrorlist" ]] || ! grep -Eq '^[[:space:]]*Server[[:space:]]*=' "$mirrorlist"; then
      log_err "Cannot refresh archlinux-keyring: no active mirrors in $mirrorlist"
      exit 14
    fi
    log_info "Refreshing archlinux-keyring from official mirrors (strict GPG verification active)..."
    pacman --config "$pacman_conf" --gpgdir "$gpgdir" -Sy --needed --noconfirm archlinux-keyring
    log_info "Re-populating official Arch Linux keyring after refresh..."
    pacman-key --config "$pacman_conf" --gpgdir "$gpgdir" --populate-from "$keyrings_dir" --populate archlinux
    if [[ -s "$keyrings_dir/marklinux.gpg" && -s "$keyrings_dir/marklinux-trusted" ]]; then
      log_info "Re-confirming independent Mark Linux custom keyring..."
      pacman-key --config "$pacman_conf" --gpgdir "$gpgdir" --populate-from "$keyrings_dir" --populate marklinux
    fi
  fi
}

main() {
  check_privileges
  require_tools
  audit_pacman_conf_siglevel
  verify_system_clock
  audit_source_keyrings

  case "$mode" in
    verify-only)
      verify_keyring
      log_info "PASS: Pacman GPG trust chain verified ($gpgdir)."
      ;;
    boot-init)
      if verify_keyring >/dev/null 2>&1; then
        log_info "Pacman keyring already initialized and verified ($gpgdir); skipping re-init."
        exit 0
      fi
      log_info "Boot-time Pacman keyring initialization required ($gpgdir)."
      run_bootstrap_and_populate
      verify_keyring
      log_info "PASS: Boot-time Pacman keyring initialization and verification complete."
      ;;
    repair)
      run_bootstrap_and_populate
      verify_keyring
      log_info "PASS: Pacman keyring repair and verification complete ($gpgdir)."
      ;;
  esac
}

main "$@"
