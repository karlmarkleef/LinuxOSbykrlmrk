# `android/arm-translation`

## Purpose

Documentation and entry-point reference for **ARM32 / ARM64 Native Bridge translation** in **Mark Android Integration (MAI)** on Mark Linux (`x86_64` Waydroid running LineageOS 20 / Android 13, API 33).

Mark Linux **never** bundles or redistributes proprietary Google (`libndk_translation`) or Intel (`libhoudini`) binaries in the Git repository or Desktop ISO. ARM translation is installed opt-in by the user via the audited `mark-arm-bridge` CLI and verified against pinned cryptographic digests.

## Current Status

- **Tooling & Core Native Execution (`x86_64` AMD Ryzen 5 5600X + Android 13 OverlayFS + Bionic):** **VERIFIED** across `libndk` (`libndk-13`), `libhoudini` (`houdini-hpe14`), and FOSS Apache-2.0 `teto` (`teto-a13-v1.0.0`, ARM64-only).
- **Full Bare-Metal Waydroid LXC + `/dev/binderfs` + Hyprland GUI & Physical Intel x86_64 CPU:** **PENDING PHYSICAL HARDWARE** (run `scripts/testing/run_waydroid_arm_apk_matrix.sh` on bare metal).

## Supported Backends (Mutually Exclusive)

| Backend | Bridge Library | ABIs | License | ISO Redistribution | Notes |
| --- | --- | --- | --- | --- | --- |
| `libndk` (`libndk-13`) | `libndk_translation.so` | `arm64-v8a`, `armeabi-v7a`, `armeabi` | Proprietary (`ARM_TO_AMD_DBT_LICENSE.txt`) | **Forbidden** | AMD-only license; use safe mode `ndk_translation.mode=interpret-only`; Go 1.27 standalone ELFs hit `SIGSEGV` (`fault addr 0x2`). |
| `libhoudini` (`houdini-hpe14`) | `libhoudini.so` | `arm64-v8a`, `armeabi-v7a`, `armeabi` | Proprietary (Intel, no `LICENSE` file) | **Forbidden** | Preferred Houdini variant (`2f8f0886`); passes ARM32/ARM64 NativeBridge and Go 1.27 `syncthing` on AMD Ryzen 5 5600X; contains `ibt_get_expire_date` warning markers. |
| `teto` (`teto-a13-v1.0.0`) | `libberberis_arm64.so` | `arm64-v8a` only | Apache-2.0 (FOSS) | Permitted after `NOTICE` remediation (not currently bundled) | ARM64-only; no `binfmt_misc` runner (`exec=0`, `exec64=0`); requires `ro.berberis.flags=android-mmap-noreserve`. |

## Key Tooling & Reports

- **Multi-Backend Native Bridge CLI:** [mark-arm-bridge](../../os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge) (`status`, `detect`, `plan`, `verify`, `install`, `install-from-zip`, `switch-backend`, `repair`, `set-translator-mode`, `uninstall`, `rollback`)
- **Full Engineering & Verification Report (14 Deliverables):** [MAI_FULL_ARM_NATIVE_BRIDGE_REPORT.md](../docs/MAI_FULL_ARM_NATIVE_BRIDGE_REPORT.md)
- **Machine-Readable Payload & APK Provenance Manifest:** [MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json](../docs/MAI_ARM_PAYLOAD_PROVENANCE_MANIFEST.json)
- **Physical Hardware Runbook:** [MAI_PHYSICAL_HARDWARE_VALIDATION.md](../docs/MAI_PHYSICAL_HARDWARE_VALIDATION.md)
- **Native OverlayFS + Bionic Validation Harness:** [test_arm_translation_native.py](../../scripts/testing/test_arm_translation_native.py)
- **Bare-Metal Waydroid Real-APK Matrix Script:** [run_waydroid_arm_apk_matrix.sh](../../scripts/testing/run_waydroid_arm_apk_matrix.sh)
- **MAI Stability Runner & Unit Tests:** [mai_stability_runner.py](../../scripts/testing/mai_stability_runner.py), [test_mark_arm_bridge.py](../../tests/test_mark_arm_bridge.py)

## Quick Usage

```bash
# Inspect pinned variants, digests, host CPU ISA readiness, and license notices
mark-arm-bridge plan
mark-arm-bridge status --json

# Install a verified local payload (opt-in; never shipped in ISO)
sudo mark-arm-bridge install-from-zip --yes --backend libndk --android-version 13 \
  --zip /path/to/libndk-android13-68734c52.zip --safe-translator-mode

# Switch cleanly between backends or roll back atomically
sudo mark-arm-bridge switch-backend --yes --backend teto --zip /path/to/teto-a13-files-v1.0.0.zip
sudo mark-arm-bridge rollback --yes
```
