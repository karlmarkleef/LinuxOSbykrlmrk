# KNOWN ISSUES — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Last Updated**: 2026-11-23  
**Build ID**: 021226_11911  

---

## Critical Issues (Must Resolve Before Release)

| ID | Issue | Severity | Affected Component | Workaround | Status |
|----|-------|----------|-------------------|------------|--------|
| KI-001 | `mark-settings`: 6 GTK4 0.9 API errors | High | Desktop / Settings | REIMPLEMENT planned (DEC-004) | OPEN |
| KI-002 | `mark-power-menu`: 1 GTK4 0.9 API error | High | Desktop / Power Menu | REIMPLEMENT planned (DEC-004) | OPEN |
| KI-003 | `mark-welcome`: 8 GTK4 0.9 API errors | High | Desktop / Welcome | REIMPLEMENT planned (DEC-004) | OPEN |
| KI-004 | `installer-gui`: missing `app` module + `env_logger` dep | High | Installer Frontend | REIMPLEMENT planned (DEC-005b) | OPEN |
| KI-005 | No root `Cargo.toml` workspace | Medium | Build System | Independent crate builds only | OPEN (DEC-010) |
| KI-006 | 300+ warnings across codebase (unused, dead_code) | Medium | All Rust crates | Address during REIMPLEMENT/REFACTOR | OPEN |
| KI-007 | `bitflags` v0.7.0 future incompatibility | Low | All Rust crates | Upgrade to 2.x during cleanup | OPEN |
| KI-008 | No unified test suite across workspaces | Medium | All components | Individual `cargo test` per crate | OPEN |

## Medium Priority Issues

| ID | Issue | Severity | Affected Component | Status |
|----|-------|----------|-------------------|--------|
| KI-009 | `build-base-iso.sh` and `build-desktop-iso.sh` untested | Medium | Build System | INVESTIGATE |
| KI-010 | `verify-*.sh` scripts untested | Medium | Build System | INVESTIGATE |
| KI-011 | No CI/CD for desktop (only manual WSL testing) | Low | Desktop | PENDING |

## Low Priority Issues

| ID | Issue | Severity | Affected Component | Status |
|----|-------|----------|-------------------|--------|
| KI-012 | Windows compatibility crates compile but not integrated | Low | Windows / DEFERRED | DEFERRED per spec |
| KI-013 | Documentation gaps — architecture docs minimal | Low | Docs | PENDING |

## Issues Resolved in This Rebuild

| ID | Issue | Resolution | Date |
|----|-------|------------|------|
| — | VERSION was 0.0.2_dev | Updated to 0.0.3_dev | 2026-11-23 |
| — | BUILD_ID was 201126_2 | Updated to 021226_11911 | 2026-11-23 |

---

*Do not mark any issue as resolved without executing the required tests.*