#!/usr/bin/env bash
set -Eeuo pipefail

project="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)"
manifest="$project/android/Cargo.toml"
target_dir="$project/builds/artifacts/mai-package-service-target"
artifact="${MAI_ARTIFACT_PATH:-$project/builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu}"
cargo_home="${MAI_CARGO_HOME:-$project/builds/mai-cargo-home}"
toolchain="${MAI_TOOLCHAIN_DIR:-$project/builds/toolchains/rust-1.89.0}"
tmp_dir="$project/builds/tmp"
libseccomp_root="$project/builds/dependencies/libseccomp"
libseccomp_pc="$libseccomp_root/usr/lib/x86_64-linux-gnu/pkgconfig"
libseccomp_lib="$libseccomp_root/usr/lib/x86_64-linux-gnu"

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

require_within_project "MAI artifact path" "$artifact"
require_within_project "MAI Cargo home" "$cargo_home"
require_within_project "MAI Rust toolchain" "$toolchain"

cargo="$toolchain/bin/cargo"
rustc="$toolchain/bin/rustc"

if [[ ! -f "$manifest" ]]; then
  echo "MAI Cargo workspace is missing: $manifest" >&2
  exit 2
fi
if [[ -e "$artifact" || -L "$artifact" || -e "$artifact.sha256" || -L "$artifact.sha256" ]]; then
  echo "Refusing to overwrite existing MAI service artifact or checksum: $artifact" >&2
  exit 4
fi
if [[ ! -x "$cargo" || ! -x "$rustc" || ! -x "$toolchain/bin/rustfmt" || ! -x "$toolchain/bin/rustdoc" || ! -x "$toolchain/bin/clippy-driver" ]]; then
  echo "The approved Rust 1.89.0 toolchain is missing under the repository: $toolchain" >&2
  exit 2
fi
rustc_version="$("$rustc" --version)"
if ! grep -q '^rustc 1\.89\.0 ' <<< "$rustc_version"; then
  echo "The in-repository rustc is not version 1.89.0; build will not switch toolchains." >&2
  exit 2
fi
if [[ ! -d "$cargo_home/registry/src" || ! -d "$cargo_home/registry/index" ]]; then
  echo "The approved in-repository offline Cargo cache is missing: $cargo_home" >&2
  exit 2
fi

mkdir -p \
  "$project/builds/artifacts" \
  "$tmp_dir" \
  "$tmp_dir/rustup-home" \
  "$tmp_dir/xdg-cache" \
  "$tmp_dir/xdg-config" \
  "$tmp_dir/xdg-data"

export CARGO_HOME="$cargo_home"
export CARGO_TARGET_DIR="$target_dir"
export CARGO_NET_OFFLINE=true
export RUSTC="$rustc"
export RUSTDOC="$toolchain/bin/rustdoc"
export RUSTUP_HOME="$tmp_dir/rustup-home"
export TMPDIR="$tmp_dir"
export XDG_CACHE_HOME="$tmp_dir/xdg-cache"
export XDG_CONFIG_HOME="$tmp_dir/xdg-config"
export XDG_DATA_HOME="$tmp_dir/xdg-data"
export PATH="$toolchain/bin:$PATH"
if [[ -d "$libseccomp_pc" ]]; then
  export PKG_CONFIG_PATH="$libseccomp_pc${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
fi
if [[ -d "$libseccomp_lib" ]]; then
  export LD_LIBRARY_PATH="$libseccomp_lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
bash -n \
  "$project/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-apk" \
  "$project/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-android-launch" \
  "$project/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-android-manager" \
  "$project/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-compat-center" \
  "$project/android/package-manager/mark-apk" \
  "$project/android/container-manager/mark-android-manager" \
  "$project/scripts/build/build-mai-package-service.sh" \
  "$project/scripts/build/build-desktop-iso.sh"
env -u MAI_ARTIFACT_PATH PYTHONDONTWRITEBYTECODE=1 TMPDIR="$tmp_dir" python3 -B "$project/tests/test_mai_apk_review_install.py"

"$cargo" fmt --manifest-path "$manifest" --all -- --check
"$cargo" check --manifest-path "$manifest" --workspace --all-targets --locked --offline
TMPDIR="$tmp_dir" "$cargo" test --manifest-path "$manifest" --workspace --all-targets --locked --offline
TMPDIR="$tmp_dir" "$cargo" test --manifest-path "$manifest" --workspace --doc --locked --offline
"$cargo" clippy --manifest-path "$manifest" --workspace --all-targets --locked --offline
"$cargo" build --manifest-path "$manifest" -p mai-package-manager --bin mai-package-service --release --locked --offline

built="$target_dir/release/mai-package-service"
if [[ ! -s "$built" ]]; then
  echo "Cargo did not produce the MAI service executable: $built" >&2
  exit 5
fi
PYTHONDONTWRITEBYTECODE=1 TMPDIR="$tmp_dir" \
  MAI_E2E_SERVICE_BIN="$built" \
  python3 -B "$project/tests/test_mai_e2e.py"
install -m 0755 -- "$built" "$artifact"
sha256sum "$artifact" | tee "$artifact.sha256"
echo "Offline MAI package service artifact built: $artifact"
