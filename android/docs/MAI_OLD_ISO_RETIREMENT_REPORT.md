# Mark Linux 0.0.3_dev — Old ISO Retirement Report

**Date:** 2026-12-28  
**Authorization:** Explicitly authorized under Mission Section 2.4 & Section 9 (retire obsolete previous `0.0.3_dev` release ISO artifacts only, using explicit file paths after full identity and SHA-256 verification; preserve all unrelated ISOs, Base ISO, and partition-fix candidate ISO).

---

## 1. Retired Obsolete `0.0.3_dev` Release Artifacts (Exact Paths & Original SHA-256)

No wildcard or recursive deletion was used. All 5 files below were removed by explicit path after verifying `marklinux-0.0.3_dev_021226_11911-x86_64.iso` against its `.sha256` sidecar (`OK`):

| Exact Retired Path | Size (Bytes) | Original Timestamp | Original SHA-256 | Reason Retired |
| :--- | ---: | :--- | :--- | :--- |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `2,778,873,856` | `2026-12-21 20:45:53` | `9a15ad2fccdb7d05d53b7fca840752dd0268ed6e62672afafc06a509cfe47818` | Superseded Dec 21 `0.0.3_dev` Desktop ISO (pre-partition-fix, pre-Teto-only, pre-resize-fix, pre-multitasking, stale Dec 15 `mai-package-service`, old kernel `7.3.9.zen1-1`) |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.sha256` | `144` | `2026-12-21 20:46:13` | `0a67c9500df3240a270285a7e9b215a56577e5a1538e3ef9cf9fc530f0a4d935` | Sidecar of retired Dec 21 Desktop ISO |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json` | `1,129` | `2026-12-21 20:49:14` | `4cb95f3278a277beaf6dc61f7d26fe32de3bda0f3fddec364d71e35fd05d84ac` | Manifest sidecar of retired Dec 21 Desktop ISO (`airootfs.erofs` SHA-256 `a551b463ab85e61bf528d35a7da175884c6e335e252db929610baf40319eb1a5`) |
| `builds/iso/marklinux-0.0.3_dev_021226_11911-x86_64.iso.manifest.json.sha256` | `135` | `2026-12-21 20:49:14` | `596eb0713ee10222bb9605eaf245a1c9bada4874ffb8f9a520a4e2637891301b` | Manifest checksum sidecar of retired Dec 21 Desktop ISO |
| `builds/iso/Mark-Linux-0.0.3_dev-021226_11911-M4.17.1-hotfix2.iso` | `2,170,415,104` | `2026-12-06 11:37:02` | `1fd343595233bc9ae4a3a743784bc24d7289010a89d8225a575e903cd59a7929` | Obsolete Dec 6 `M4.17.1-hotfix2` `0.0.3_dev` ISO |

**Disk space reclaimed on `H:`:** ~`4.61 GiB` (`60 GiB` available on `/mnt/h` after retirement).

---

## 2. Preserved ISO Artifacts (Verified Intact Post-Retirement)

| Preserved Path | Size (Bytes) | Verified SHA-256 | Post-Retirement Check |
| :--- | ---: | :--- | :---: |
| `builds/iso/base/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (+ sidecars) | `914,698,240` | `5b59593a34ae4107e004576696723fc74f93972d00e36118a6f9a1ff557b46a9` | `manifest.json.sha256: OK` |
| `builds/iso/candidates/mai-full-arm-translation-partition-fix/marklinux-0.0.3_dev_021226_11911-x86_64.iso` (+ sidecars) | `2,728,787,968` | `f182a84b867ae6527b727bb71b39a68b098ae8d6551e8a739dd9293971724124` | `manifest.json.sha256: OK` |

All build scripts, source trees, signed `[marklinux-custom]` packages, frozen baseline manifests, and logs remain completely intact.
