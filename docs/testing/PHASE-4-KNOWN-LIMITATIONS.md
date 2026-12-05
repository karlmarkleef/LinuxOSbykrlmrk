# Phase 4 Known Limitations

**Project:** Mark Linux  
**Version:** `0.0.3_dev`  
**Build:** `021226_11911`  

---

## Categorized Limitations

### 1. Build & Test Environment

| Limitation | Description | Impact | Workaround |
|------------|-------------|--------|------------|
| **Windows Host** | Primary development on Windows; Linux tools (sgdisk, mkfs, grub-install, xorriso, qemu, restic, lvm2) unavailable | Cannot run real command tests, disposable disk tests, QEMU boot tests on Windows | Use Linux build host / CI runner for integration tests |
| **GTK4 Dependencies** | Desktop crates require GTK4 0.9 + system libraries (glib, gio, pango, cairo) | `cargo test --workspace` fails on Windows | Exclude desktop crates from workspace test runs |
| **No Hardware Lab** | No physical test hardware for HARDWARE VALIDATED status | Cannot claim HARDWARE VALIDATED | Document as NOT AVAILABLE |
| **No Network Test Lab** | No isolated network for NAS/remote repository testing | Restic network backup unvalidated | Use local restic repo for tests |

### 2. Secure Boot

| Limitation | Description | Impact | Status |
|------------|-------------|--------|--------|
| **Microsoft Signature** | Requires shim signed by Microsoft UEFI CA | Cannot boot on locked-down UEFI systems | NOT IMPLEMENTED |
| **MOK Enrollment** | Machine Owner Key enrollment required for custom GRUB | User must manually enroll key | NOT IMPLEMENTED |
| **SBAT Generation** | Secure Boot Advanced Targeting metadata not generated | Firmware may reject bootloader | NOT IMPLEMENTED |
| **Kernel Signing** | Kernel/initramfs not signed | Secure Boot chain broken at kernel | NOT IMPLEMENTED |

**Recommendation:** Document as NOT IMPLEMENTED. Implement when Microsoft signing infrastructure available.

### 3. Test Coverage Gaps

| Gap | Current | Required | Impact |
|-----|---------|----------|--------|
| **Real Command Tests** | 0% | 100% for critical paths | Unknown production behavior |
| **Disposable Disk Tests** | 0% | LVM, filesystem, GRUB on virtual disks | Unknown filesystem/boot behavior |
| **QEMU Boot Tests** | 0% | UEFI + BIOS boot validation | Unknown boot reliability |
| **Restic Integration** | Mocked only | Real restic operations | Backup/restore reliability unknown |
| **Network Backup** | Not tested | NAS/S3/remote repos | Remote backup unvalidated |
| **Multi-disk LVM** | Single disk only | Multi-disk VGs | Layout untested |
| **Power Loss Simulation** | Not tested | dm-flakey / VM kill | Rollback mid-operation unknown |
| **Hardware Variants** | Not tested | NVMe, RAID, HBA | Hardware compatibility unknown |

### 4. Code Quality (Warnings)

| Crate | Warning Count | Primary Issues |
|-------|---------------|----------------|
| mark-snapshot-manager | 47 | Unused imports (inventory, chrono, serde, HashMap, metadata, validation, MAI, etc.), unreachable patterns, unused variables |
| mark-backup | 22 | Unused imports (OutputFormat, PathBuf, Path, mark-system-backend, BackupSettings, CredentialProvider, async_process::Command, etc.), unused variables, must_use Results |
| mark-storage-backend | 9 | Unused imports (HashMap, Path, Context, MaiSizing, read_sysfs_line), unused variables, unnecessary parens |
| mark-thin-pool-monitor | 9 | Unused imports (HashMap, Stdio, Duration, Context, read_sysfs_line, tokio::Command), dead struct fields |
| mark-rollback-orchestrator | 9 | Unused imports (SnapshotHealth/Kind/Consistency, AuthorizationToken/DeviceIdentity/run_command, DateTime/Utc, Uuid, verify_authorization, RollbackOperation, SnapshotHealth/Kind/State, mark_system_backend) |
| mark-recovery | 4 | Unused OutputFormat/OutputHandler in commands |
| mark-recovery-usb | 20 | Unused imports (FilesystemConfig, debug, PartitionConfig, RecoveryUsbError, RecoveryConfig, Command, debug, calculate_sha256/compressed_sha256_path), unused variables |
| mark-lvm-allocation | 2 | Dead code (align_down, align_up) |
| mark-swap | 12 | Unused imports (HashMap, Stdio, Duration, Context, MaiSizing, read_sysfs_lines, tokio::Command), unused variables |

**Total Warnings:** ~134 across Phase 4 crates

**Recommendation:** Schedule cleanup sprint. Most are `#[allow(unused)]` candidates or dead code removal.

### 5. Functional Limitations

| Area | Limitation | Impact |
|------|------------|--------|
| **Single Disk Only** | LVM allocation assumes single physical disk | Multi-disk VGs not supported |
| **Fixed LV Names** | Hardcoded LV names (lv-root, lv-home, etc.) | No custom naming |
| **Fixed Partition Sizes** | EFI=100MB, Recovery=4GB defaults | Limited customization via CLI only |
| **Single Recovery LV** | No redundancy for recovery environment | Single point of failure |
| **No Encryption** | LUKS not integrated | Data at rest unencrypted |
| **No RAID** | mdadm/ZFS not integrated | No redundancy options |
| **Fixed MAI Size** | 2 GiB fixed for MAI data | Not configurable |
| **Single Restic Repo** | One repository per backup config | No multi-repo strategies |
| **No Parallel Backups** | Sequential only | Slow for large datasets |
| **No Deduplication Tuning** | Restic defaults only | Suboptimal for some workloads |

### 6. Safety & Security

| Limitation | Description | Risk |
|------------|-------------|------|
| **No Audit Trail** | No persistent log of destructive operations | Compliance gap |
| **No Rate Limiting** | CLI commands unlimited | DoS potential |
| **Credential in Env** | `RESTIC_PASSWORD` in env vars | Process list exposure |
| **No Integrity Verification** | No dm-verity / fsverity | Runtime tampering undetected |
| **No Secure Boot** | As documented above | Boot chain unverifiable |
| **Single Recovery LV** | No fallback if recovery LV corrupted | Recovery environment unavailable |
| **No Automatic Backup Verification** | Manual `restic check` required | Silent corruption possible |

### 6. Performance (Unvalidated)

| Metric | Current | Target | Status |
|--------|---------|--------|--------|
| Recovery Image Size | ~500 MB estimated | < 1 GB | UNKNOWN |
| Backup Throughput | Not measured | > 100 MB/s | UNKNOWN |
| Restore Throughput | Not measured | > 100 MB/s | UNKNOWN |
| Snapshot Creation | Not measured | < 5 s | UNKNOWN |
| Rollback Time | Not measured | < 30 s | UNKNOWN |
| Thin Pool Monitor Overhead | Not measured | < 1% CPU | UNKNOWN |
| Image Build Time | Not measured | < 10 min | UNKNOWN |

---

## Mitigation Status

| Limitation | Mitigation | Status |
|------------|------------|--------|
| Windows build host | Document Linux requirements; CI on Linux | DOCUMENTED |
| Secure Boot not implemented | Document as NOT IMPLEMENTED | DOCUMENTED |
| Zero real integration tests | Framework ready; need Linux CI | FRAMEWORK READY |
| 134 warnings | Schedule cleanup sprint | PLANNED |
| No hardware validation | Document as NOT AVAILABLE | DOCUMENTED |
| No network backup test | Add to test plan | PLANNED |
| No power loss simulation | Add dm-flakey to test plan | PLANNED |
| No audit trail | Add structured logging | PLANNED |

---

## Acceptance Criteria for Production

| Criterion | Current | Required |
|-----------|---------|----------|
| All unit tests pass | ✅ 209/209 | ✅ |
| All mocked integration tests pass | ✅ 8/8 suites | ✅ |
| Real command tests pass | ⏳ 0/10 | 10/10 |
| Disposable disk tests pass | ⏳ 0/5 | 5/5 |
| QEMU UEFI boot test pass | ⏳ 0/1 | 1/1 |
| QEMU BIOS boot test pass | ⏳ 0/1 | 1/1 |
| Secure Boot implemented | ❌ | When available |
| Warnings < 10 | 134 | < 10 |
| Hardware validated | ❌ | When lab available |

---

## Recommended Next Steps

1. **Immediate (Week 1):** Set up Linux CI runner (GitHub Actions / self-hosted)
2. **Week 2:** Run real integration tests on Linux, fix any issues
3. **Week 3:** Run QEMU UEFI/BIOS boot tests, fix boot issues
4. **Week 4:** Warning cleanup sprint (target < 10 warnings)
5. **Week 5:** Run `cargo fmt --check`, `cargo clippy --workspace`, fix all
6. **Week 6:** Security review, add audit logging
7. **Week 7:** Performance benchmarking on reference hardware
8. **Week 8:** Final release candidate build

---

## Sign-Off Requirements

| Role | Requirement | Status |
|-------|-------------|--------|
| Lead Engineer | Code review complete | ✅ |
| QA Lead | Test plan executed | ⏳ (needs Linux) |
| Security Officer | Security review | ✅ (no critical issues) |
| Release Manager | Release candidate approved | ⏳ (pending Linux tests) |
| Product Owner | Acceptance criteria met | ⏳ (pending Linux tests) |