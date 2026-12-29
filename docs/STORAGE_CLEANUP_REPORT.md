# Mark Linux `0.0.3_dev` — Phase 1 Deep Storage Cleanup Report

**Status**: **`STORAGE CLEANUP: PASS`**
**Repository**: `/mnt/h/LinuxOSbykrlmrk` (`main` @ `9718e29918c74126348dea7b0d939dce3a088e07`, `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`)
**Scope**: Strictly inside `/mnt/h/LinuxOSbykrlmrk` (zero changes outside repository on `H:`, zero changes on `N:`, zero access to `C:`).

---

## 1. Before vs. After Summary

| Metric | Before Cleanup | After Cleanup | Delta / Reclaimed |
|---|---:|---:|---:|
| Drive `H:\` Total / Used / Free | `462 GiB` / `423 GiB` / **`39 GiB`** (`92%`) | `462 GiB` / `304 GiB` / **`159 GiB`** (`66%`) | **`+120 GiB` OS-reported free** (`123.22 GiB` apparent file bytes reclaimed) |
| Repository Logical Size | `388.63 GiB` (`417,289,363,944` bytes) | `265.41 GiB` (`284,987,054,935` bytes) | **`-123.22 GiB`** (`-132,302,309,009` bytes) |
| Repository Files | `727,091` | `454,770` | **`-272,321` files** |
| Repository Directories | `106,413` | `61,218` | **`-45,195` directories** |
| Git Dirty Inventory (`git status --porcelain=v1`) | `276` entries | `276` entries (`GIT_STATUS_DELTA=ZERO`) | `0` tracked or source files affected |
| Historical Docs (`docs/M3.7`–`docs/M3.20`) | `0` diffs | `0` diffs (`M3_DIFF_COUNT=0`) | Strictly preserved |

---

## 2. Pre-Cleanup Inventory Highlights

- **Top Level-1 Directories (Before)**:
  1. `tools/`: `204.98 GiB` (`23` files — dominated by protected `tools/wsl-build/ext4.vhdx` `204.98 GiB`)
  2. `android/`: `55.22 GiB` (`156,341` files — `55.22 GiB` in obsolete `android/target/`)
  3. `aosp-minimal/`: `35.70 GiB` (`214,641` files — `prebuilts/` `24.41 GiB`, `.repo/` `8.05 GiB`, `frameworks/` `1.69 GiB`)
  4. `build/`: `31.16 GiB` (`3,074` files — `recovery-usb/` `13.05 GiB`, `forensics/` `10.10 GiB`, `mark-recovery-build-final/` `8.00 GiB`)
  5. `target/`: `27.63 GiB` (`62,486` files — root Cargo `target/debug` `25.04 GiB`, `target/release` `2.59 GiB`)
  6. `builds/`: `11.12 GiB` (`34,860` files — `artifacts/` `6.11 GiB`, `iso/` `2.02 GiB`, `cache/` `1.54 GiB`, `toolchains/` `816 MiB`, `logs/` `255 MiB`, `mai-cargo-home/` `249 MiB`, `work/` `104 MiB`)
  7. `kernel/`: `9.10 GiB` (`194,222` files — `linux/` `6.00 GiB`, `linux-gregkh/` `2.20 GiB`, `linux-source-6.12/` `856 MiB`, `build/` `71 MiB`)
  8. `desktop/`: `5.28 GiB` (`11,416` files — 5 per-crate Cargo `target/` directories)
  9. `.git/`: `5.00 GiB` (`2,269` files)
  10. `temp/`: `1.68 GiB` (`30,652` files — `m41433210-inspect/` `939 MiB`, `arch-repackage/` `778 MiB`)
  11. `installer-gui/`: `930.43 MiB` (`3,550` files — `installer-gui/target/`)
  12. `core/`: `736.28 MiB` (`3,470` files — per-crate Cargo `target/` directories)
- **Top Extensions (Before)**: `.vhdx` (`204.98 GiB`, `2`), `<no-ext>` (`40.97 GiB`, `92,951`), `.rlib` (`34.38 GiB`, `9,321`), `.img` (`19.47 GiB`, `9`), `.rmeta` (`16.50 GiB`, `15,212`), `.bin` (`13.89 GiB`, `6,264`), `.pack` (`10.85 GiB`, `61`), `.so` (`9.93 GiB`, `2,665`), `.iso` (`9.71 GiB`, `6`), `.sfs` (`6.09 GiB`, `4`).
- **SHA-256 Duplicates (`>= 1 MiB`, excluding `.git`)**: `1,408` duplicate groups wasting `19.53 GiB` (led by duplicate `1.62 GiB` `mark-recovery.iso` `ff5cec8f2bb8`, 4x–8x duplicated `libgtk4`/`libgio`/`libglib`/`libash`/`libspa-sys`/`pipewire-sys` `.rlib`/`.rmeta` across `android/target/f9..f13-verify` and `desktop/*/target`).

---

## 3. Deleted Groups (100% Untracked, Reference-Audited, Regeneratable / Obsolete)

Every removed group was verified `git ls-files == 0` and checked against `scripts/`, `tests/`, `os/`, `installer/`, `.github/`, and `Cargo.toml` before deletion:

| Group | Category | Paths Removed | Reclaimed | Files | Dirs | Justification |
|---|---|---|---:|---:|---:|---|
| `C4_android_obsolete_target` | C (Regeneratable Cache) | `android/target` (`f9/f11/f12/f13-verify`, old `debug/`, `x86_64-pc-windows-gnu/`, `doc/`, `tmp/`) | `55.22 GiB` (`59,289,816,933` B) | `155,917` | `22,756` | `0` refs; active MAI builds use `builds/artifacts/mai-package-service-target` (preserved) |
| `C3_root_cargo_target` | C (Regeneratable Cache) | `target` (`debug/`, `release/`, `flycheck0/`, `tmp/`) | `27.63 GiB` (`29,664,599,965` B) | `62,486` | `15,010` | `0` tracked; 13x duplicate `libgtk4` `.rlib`; regeneratable from `Cargo.lock` |
| `D2_obsolete_recovery_images` | D (Obsolete / Duplicate) | `build/mark-recovery-build-final`, `build/recovery-usb` | `21.05 GiB` (`22,604,509,244` B) | `5` | `2` | Nov 24–Dec 5 recovery `.img`/`.iso` outputs; `build_and_check.sh`/`build_debug.sh` recreate them; `mark-recovery.iso` duplicated in `forensics` |
| `D1_forensics_obsolete_images` | D (Obsolete / Duplicate) | 6 obsolete `.sfs`/`.iso` dumps in `build/forensics/M4.16.{10,13}` & `M4.17.1` | `10.01 GiB` (`10,752,266,240` B) | `6` | `0` | `0` refs; all forensic text logs and scripts under `build/forensics/` were **preserved** |
| `C1_per_crate_targets` | C (Regeneratable Cache) | `desktop/*/target` (5 crates), `installer-gui/target`, `core/*/target` (6 crates), `shared/*/target` (2 crates) | `6.93 GiB` (`7,441,175,775` B) | `18,714` | `5,557` | `0` tracked; 4x–5x duplicate GTK4/GIO/GLib `.rlib`/`.rmeta`; regeneratable |
| `D3_temp_unpacked_and_old_work` | D (Obsolete Temp) | `temp/arch-repackage`, `temp/m41433210-inspect`, `builds/work/m4.18.9e-phase2` | `1.78 GiB` (`1,909,061,960` B) | `30,673` | `1,409` | `0` refs; `temp/repackage_tar.py` and `temp/setup_mirror.sh` preserved |
| `C2_old_builds_artifacts_targets` | C (Regeneratable Cache) | `builds/artifacts/{arch-rust-baseline,windows-rust-baseline,hardware-detect,mark-hardware-target,mark-mcp-mark-*-target}` | `0.60 GiB` (`640,796,169` B) | `4,516` | `458` | Final compiled binaries + `.sha256` at `builds/artifacts/*` preserved 100% |
| `C0_python_bytecode_caches` | C (Regeneratable Cache) | `installer/core/__pycache__`, `scripts/check/__pycache__`, `builds/tmp/__pycache__` | `80.8 KiB` (`82,723` B) | `4` | `3` | Pure bytecode cache |
| **Total Reclaimed** | — | — | **`123.22 GiB`** (`132,302,309,009` B) | **`272,321`** | **`45,195`** | **`0` source or active artifact loss** |

---

## 4. Large Retained Areas & Reasons

| Path | Size | Category | Reason Kept |
|---|---:|---|---|
| `tools/wsl-build/ext4.vhdx` | `204.98 GiB` | B (Protected) | Existing WSL VHDX — explicitly protected from deletion or compaction |
| `aosp-minimal/` | `35.70 GiB` | A (Source/Repo) | Large AOSP checkout (`prebuilts/` + `.repo/` + `frameworks/`); retained conservatively to avoid deleting unverified source trees since `159 GiB` free on `H:` already exceeds the Phase 2 budget |
| `kernel/` (`linux`, `linux-gregkh`, `linux-source-6.12`, `build`) | `9.10 GiB` | A (Source) | `kernel/build/m4.18.9d/config.validated` asserted by `test_desktop_iso_profile.py`; `kernel/linux-gregkh` referenced by `scripts/kernel/validate-m4.18.9d-config.sh`; kernel source trees preserved |
| `builds/artifacts/mai-package-service-target/` | `5.10 GiB` | B (Active Cache) | Warm offline Cargo target for active `android/` MAI workspace (`cargo test`/`clippy` runs in ~15s) |
| `.git/` | `5.00 GiB` | A (Git History) | Full Git repository object store — never mutated destructively |
| `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso` | `2.02 GiB` | B (Protected Artifact) | Preserved existing ISO artifact |
| `builds/cache/` (`archlinux-2026.11.01-x86_64.iso`, `archlinux-bootstrap-2026.11.01-x86_64.tar.zst`, `gnupg/`, `packages/`, `toolchains/`) | `1.54 GiB` | B (Active Offline Cache) | PGP-verified official Arch bootstrap (`Pierre Schmitz`) and offline dependency caches used in Phase 2 & Rust builds |
| `builds/toolchains/rust-1.89.0/` & `builds/mai-cargo-home/` | `1.04 GiB` | B (Active Toolchain) | Repo-local Rust `1.89.0` toolchain and offline Cargo registry required for `--locked --offline` builds |
| `builds/logs/` | `255.05 MiB` | B (Audit Logs) | Historical build and verification logs |

---

## 5. Uncleaned Areas (Intentionally Left Untouched)

- `aosp-minimal/` (`35.70 GiB`) and `kernel/linux/.git/objects/pack/tmp_pack_7sbPvT` (`2.12 GiB`) — left untouched by conservative preservation rule (reclaiming `123.22 GiB` already yielded `159 GiB` free on `H:`).
- `tools/wsl-build/ext4.vhdx` (`204.98 GiB`) — strictly protected existing VHDX.
- `.git/objects/` (`5.00 GiB`) — no `git gc --prune` or history rewrite performed.
- All files outside `/mnt/h/LinuxOSbykrlmrk` on `H:` and all of `N:`.

---

## 6. Post-Cleanup Acceptance Verification (`PASS`)

- `diff -u phase1-git-status-before.txt phase1-git-status-after.txt` → **`GIT_STATUS_DELTA=ZERO`** (`276` entries unchanged).
- `git diff --check` → **`PASS`**; `M3_DIFF_COUNT=0`.
- `sha256sum --check builds/artifacts/*.sha256` → **5/5 `OK`** (`mai-package-service`, `mark-hardware`, `mark-apk-inspect`, `mark-pe-inspect`, `mark-runtime`).
- `android/Cargo.lock` (`338fb9a3444f80b4048899454fe84944fa2c4a9330aa694325afbaf22e0e3c77`) & root `Cargo.lock` (`293e6fec987a53aa29883c02585bf98fe81163804b49cf49d328c2e6705d2bd4`) → **intact**.
- `cargo check --workspace --all-targets --locked --offline` & `cargo test --workspace --all-targets --locked --offline` (`android/`) → **`309 passed, 0 failed, 2 ignored`** (`10/10` Google `apksigner` vectors).
- `tests/validate_source.py` → **`PASS`**.
- `scripts/build/verify-native-arch-handoff.sh` → **`PASS`**.
- `tests/test_desktop_iso_profile.py` (`22/22 OK`), `tests/test_custom_repo.py` (`12/12 OK`), `installer/tests/test_install.py` (`11/11 OK`) → **`PASS`**.
