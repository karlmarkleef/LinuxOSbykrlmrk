# Mark Linux `0.0.3_dev` — MAI Phase 4: Application Compatibility, Android CDD Readiness, CTS/VTS Feasibility & Lawful Compliance Audit

**Release Identity:** `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`  
**Phase 4 Status:** **`PARTIAL`**  
**Candidate ISO Evaluated:** [marklinux-0.0.3_dev_021226_11911-x86_64.iso](file:///mnt/h/LinuxOSbykrlmrk/builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso) (`SHA-256: 82e8b3e81137429872781efeb3c4d34c7fce8b5c69ca0100fb81e0a01d0daa0c`)  
**Candidate MAI Binary:** [mai-package-service-x86_64-unknown-linux-gnu](file:///mnt/h/LinuxOSbykrlmrk/builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu) (`SHA-256: 1c94fb2dc4056a4ab16e92ac64cfe80d6c3903bab043c1b291f5d0600fce6e48`)  
**Primary Live Evidence:**
- **Run 1 (Platform, HAL, Desktop Bridges, Binder Stress, CDD Audit):** [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) (`2026-12-22T16:48:59Z` – `2026-12-22T17:12:54Z`, `tcg_no_kvm_software_emulation`)
- **Run 2 (Dedicated 5-APK Lifecycle & Negative Gates):** [qemu-mai-apk-lifecycle-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.json) (`2026-12-22T18:06:41Z` – `2026-12-22T18:26:57Z`, `tcg_preloaded_ext4_fast_lifecycle`)

**Related Phase Reports:** [MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE3_ANDROID_PLATFORM_AND_HAL.md) | [MAI_PHASE5_SECURITY_AND_CERTIFICATION.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE5_SECURITY_AND_CERTIFICATION.md)

---

## 1. Honest Phase 4 Status Summary

**Overall Phase 4 Verdict: `PARTIAL`**

| Phase 4 Area | Verdict | Ground-Truth Summary |
|---|---|---|
| **5-APK Legal FOSS Inspection & Crypto Verification** | **PASS (Live QEMU + Offline Vectors)** | `5/5` real FOSS APKs inspected live (`4` `Verified`, `1` fail-closed `Unsupported`); `12/12` official Google `apksigner` + cached APK integration tests in [apksigner_vectors.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/tests/apksigner_vectors.rs) and `22/22` unit tests in [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs). |
| **Live Multi-APK Install, Launch, Lifecycle, Update & Negative Gates** | **PARTIAL (Live QEMU)** | Steps `5A`–`5G` **PASS** live (X.509 v3 & v1 reviewed installs, PM↔registry consistency, live PIDs `2346`/`2416`/`2537`/`2636`, `force_stop` & reopen, concurrent multi-app run `calc=2416 notes=2636`, v12→v13 signer-continuous update, v13→v12 downgrade rejection, unsupported APK fail-closed rejection). Step `5H` (`fossify-filemanager.apk` v17) installed into Android PM and proved fail-closed crash-recovery journal retention after hitting the `30s` broker timeout under TCG load, exiting `step_03.sh` (`rc=1`) before Steps `5I` (live uninstall) and `5J` (second-run `/sdcard/Documents` host readback) could run. |
| **Desktop Surface, Audio, Input, Clipboard & Storage Integration** | **PARTIAL (Live QEMU)** | Run 1 verified bidirectional clipboard (`PASS`), PipeWire + `media.audio_flinger` plumbing (`PARTIAL` — no audible PCM test), `InputFlinger` + `input keyevent` (`PASS`), and `/sdcard/Documents` ↔ host media readback (`PASS` in Run 1 Step `06C`; Run 2 Step `5J` not reached). Hyprland multi-window presentation under headless QEMU `virtio-vga` remains **unconfirmed** (`hyprctl clients -j` = `[]`, QMP `1280×800` framebuffer `0.067%` / `~0.1%` non-black). |
| **Android 13 (API 33) CDD Readiness Audit** | **COMPLETE (Audit) / GAPS IDENTIFIED** | Core runtime (`x86_64,x86`, API 33, Binder IPC `48/48` `0` errors, PackageManager `152` pkgs, SurfaceFlinger, Audio/Input/Clipboard) verified live; hard CDD security gaps documented honestly (`ANDROID_SELINUX=Disabled`, `ro.crypto.state=unsupported`, `ro.boot.verifiedbootstate=` empty, `userdebug/test-keys`, software Keymaster 4.0 / no TPM 2.0). |
| **Official AOSP CTS / VTS / STS Execution** | **NOT TESTED / BLOCKED** | Cannot execute meaningfully in WSL2 QEMU TCG without KVM/bare-metal `x86_64`, real GLES 3.2/Vulkan GPU, external Tradefed/media bundles, and enforcing security primitives. **Zero CTS/VTS pass is claimed.** |
| **Lawful GMS, Play Integrity & Anti-Cheat Compliance Boundary** | **COMPLETE (Policy & Audit)** | Hard-stop compliance policy codified: zero unauthorized GMS/GAPPS bundling, zero Play Integrity/fingerprint/attestation spoofing, zero anti-cheat/DRM bypass, zero proprietary ARM translation redistribution. |

---

## 2. Test Environment & Candidate Baseline

### 2.1 Verified Candidate Artifacts

All artifact hashes below were verified directly from [marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json](file:///mnt/h/LinuxOSbykrlmrk/builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.manifest.json), [mai-package-service-x86_64-unknown-linux-gnu.sha256](file:///mnt/h/LinuxOSbykrlmrk/builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu.sha256), and [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json):

| Artifact | Path | Exact Size (Bytes) | Verified SHA-256 Digest |
|---|---|---:|---|
| **Candidate Desktop ISO** | `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso` | `2,778,873,856` | `82e8b3e81137429872781efeb3c4d34c7fce8b5c69ca0100fb81e0a01d0daa0c` |
| **ISO `airootfs.erofs`** | `/marklinux/x86_64/airootfs.erofs` (inside ISO) | `2,660,069,376` | `77ec8cf4e10bbb1734d8ab17d726d979e76ca044f4e3ef527225f8f68eb7e5cc` |
| **Candidate `mai-package-service`** | `builds/artifacts/candidates/mai-rebuild/mai-package-service-x86_64-unknown-linux-gnu` | `3,137,440` | `1c94fb2dc4056a4ab16e92ac64cfe80d6c3903bab043c1b291f5d0600fce6e48` |
| **Pinned Android `system.img`** | `builds/cache/waydroid-images/system.img` | `1,827,717,120` | `30c87ee44412fee4f50173716a6bb7c6941d3021853f0adab4a249da8a9455ab` |
| **Pinned Android `vendor.img`** | `builds/cache/waydroid-images/vendor.img` | `562,388,992` | `c49c75c0e703bac7f1495e6db0e9232390a6539b3d732999dd601c63cb01bdd3` |

### 2.2 Virtual Machine & Runtime Baseline

Both live validation runs executed the identical candidate ISO inside isolated QEMU TCG software emulation (no `/dev/kvm` available in the WSL2 execution environment):

- **QEMU invocation**: `qemu-system-x86_64 -machine q35,accel=tcg -cpu max -smp 4 -m 6144 -device virtio-vga -device intel-hda -device hda-duplex,audiodev=snd0 -audiodev none,id=snd0 -display none -serial stdio`
- **Host OS & Kernel**: Mark Linux `0.0.3_dev` (`BUILD_ID=021226_11911`), Linux `7.3.9-zen1-1-zen` (`CONFIG_ANDROID_BINDER_IPC_RUST=y`), Hyprland Wayland session (`WAYLAND_DISPLAY=wayland-1`), unprivileged desktop account `UID=1000` (`mark`).
- **Graphics Probe**: `/dev/dri/renderD128` (`driver: virtio-pci`, `supported_hw_3d: false`), automatically configured by `mark-waydroid-configure --apply` to `gpu_mode: software_swiftshader` (`hardware_accelerated: false`, `ro.hardware.gralloc=default`, `ro.hardware.egl=swiftshader`); booted LineageOS 20.0 runtime resolved to `ro.hardware.egl=angle`, `ro.hardware.vulkan=pastel`, `ro.hardware.gralloc=default`.
- **Android Platform**: Android `13` (API `33`, `LineageOS 20.0` `VANILLA`, `waydroid_x86_64`, `ro.build.fingerprint=waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13/TQ3A.230901.001/eng.aleast.20260927.215901:userdebug/test-keys`, `ro.product.cpu.abilist=x86_64,x86`), container managed by Waydroid `1.6.3` (`Vendor type: MAINLINE`).
- **TPM 2.0**: Absent (`tpm2.present=false`, `/dev/tpm*` = `NONE`).

### 2.3 Two Complementary Live QEMU Runs

| Run | Evidence Artifact | Window (UTC) | QEMU Mode | Step Outcomes & Timings |
|---|---|---|---|---|
| **Run 1** | [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) ([log](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.log)) | `2026-12-22T16:48:59Z` – `17:12:54Z` (`23m 55s`) | `tcg_no_kvm_software_emulation` | `6/8` steps `rc=0`: `01_host_desktop_binder_broker_pyclip_probes` (`rc=0`, `21.64s`), `02_stage_images_verify_integrity_and_init_waydroid` (`rc=0`, `336.24s`), `03_start_waydroid_and_wait_android_boot` (`rc=0`, `554.33s`, poll `70`, `container_pid=1665`), `04_mai_package_service_uid1000_startup_and_inspect` (`rc=1`, `63.1s` — initial post-boot `30s` PM sync timeout), `05_mai_full_apk_lifecycle_and_negative_gates` (`rc=1`, `2.09s` — cascaded from Step 04), `06_desktop_clipboard_audio_input_filesharing` (`rc=0`, `54.45s`), `07_phase2_binder_stress_cgroup_broker_security_and_restart` (`rc=0`, `112.83s` — `48/48` ops `0` errors in `21.06s`, `owns_session=false` restart recovered `healthy: true`, `installed: 152`), `08_phase3_4_hal_cdd_probes_and_clean_shutdown` (`rc=0`, `153.11s`). |
| **Run 2** | [qemu-mai-apk-lifecycle-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.json) ([log](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.log)) | `2026-12-22T18:06:41Z` – `18:26:57Z` (`20m 16s`) | `tcg_preloaded_ext4_fast_lifecycle` | `2/3` steps `rc=0`: `01_fast_mount_init_and_boot_android` (`rc=0`, `632.17s`, poll `72`, `container_pid=1113`), `02_mai_service_uid1000_startup_and_inspect` (`rc=0`, `135.59s` — succeeded after one `15s` post-boot retry; `MAI_UNIT_ACTIVE=active`, `MAI_UNIT_MAINPID=4819`, `healthy: true`, `installed_packages: 152`, `launchable_packages: 11`, `5/5` APKs inspected), `03_full_5apk_lifecycle_and_negative_gates` (`rc=1`, `298.11s` — Steps `5A`–`5G` `PASS`, Step `5H` retained journal fail-closed after `30s` TCG timeout, Steps `5I`–`5J` not reached). |

---

## 3. 5-APK Legal FOSS Compatibility Matrix

### 3.1 Exact 5-APK Legal FOSS Inventory

All 5 APKs are legally sourced open-source F-Droid / FOSS applications stored in `builds/cache/waydroid-apks/` and verified in Run 2 Step `02` (`mark-apk inspect`):

| APK Filename | Size | APK File SHA-256 | Package Name | Version (`versionCode`) | SDK (`min` / `target`) | Cert & Signature Scheme (`mark-apk inspect`) | Signer Cert SHA-256 | Native ABIs | Inspected Launcher Activity |
|---|---:|---|---|---|---|---|---|---|---|
| `opencalculator.apk` | `2,359,134` B (`2.3M`) | `2642613868a8a80f0ce963a4863bc153e7281b97b3bbdf36ca92a99dded7134a` | `com.darkempire78.opencalculator` | `3.2.0` (`53`) | `21` / `34` | X.509 v3; **`Verified`** (`apk-v2/v3-webpki;scheme=v2+v3;algorithms=0x0103`) | `8c665588447d26aeb150e7f3fdc8417c0f44bfe30bc165dafd4c6176055dc54d` | `[]` *(pure DEX)* | `com.darkempire78.opencalculator.activities.MainActivity` |
| `fossify-notes-prev.apk` | `9,449,454` B (`9.1M`) | `7dd0d7188a57d9678dffa8d0742a3a493c4d779c8238ffaa7da999ab62172daf` | `org.fossify.notes` | `1.6.0` (`12`) | `26` / `36` | X.509 v1; **`Verified`** (`apk-v2/v3-webpki;scheme=v2;algorithms=0x0103`) | `affdb124d3f4720c2f98dbca9eacba0514fba4306e20a2786c861c3c0d6ff292` | `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` | `org.fossify.notes.activities.SplashActivity.Grey_black` *(PM active alias: `.Green`)* |
| `fossify-notes.apk` | `9,528,948` B (`9.1M`) | `5a56e0e39cc488e1f3b947d3801006d3b7450ec73c67f03195c64c5fd3b6bced` | `org.fossify.notes` | `1.7.0` (`13`) | `26` / `36` | X.509 v1; **`Verified`** (`apk-v2/v3-webpki;scheme=v2;algorithms=0x0103`) | `affdb124d3f4720c2f98dbca9eacba0514fba4306e20a2786c861c3c0d6ff292` | `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` | `org.fossify.notes.activities.SplashActivity.Grey_black` *(PM active alias: `.Green`)* |
| `fossify-filemanager.apk` | `10,033,818` B (`9.6 MiB`) | `ba653eade09420992b7d0168febf2bf2b7c0b5392c0c1199a5c2a752d20dc9f4` | `org.fossify.filemanager` | `1.6.5` (`17`) | *(not committed; timed out in `5H`)* | X.509 v1; **`Verified`** (`apk-v2/v3-webpki;scheme=v2;algorithms=0x0103`) | `affdb124d3f4720c2f98dbca9eacba0514fba4306e20a2786c861c3c0d6ff292` | `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` | `org.fossify.filemanager.activities.SplashActivity.Grey_black` |
| `opencalculator-prev.apk` | `2,350,886` B (`2.3M`) | `e8a2305969e7bef86859b7203b4cd0699f39133350c40fea81a63768d5831471` | `com.darkempire78.opencalculator` | `3.1.4` (`52`) | *(rejected pre-install)* | **`Unsupported`** (`signer: null`) *(harness label: v1-only; see note below)* | `null` | `[]` *(pure DEX)* | `com.darkempire78.opencalculator.activities.MainActivity` |

> [!NOTE]
> **Forensic accuracy note on `opencalculator-prev.apk` (Step `5G`):** While the live test harness labeled Step `5G` *"Unsupported v1-only APK rejection test (`opencalculator-prev.apk`)"*, binary inspection of `opencalculator-prev.apk` confirms it carries JAR v1 entries (`META-INF/7B7A71E2.{SF,RSA}`) **plus** APK Signing Block v2 (`0x7109871a`) and v3 (`0xf05368c0`) records signed with both RSA-PKCS1-SHA256 (`0x0103`) and Android fs-verity RSA-PKCS1-SHA256 (`0x0421`). Because [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs#L29) intentionally fails closed on unsupported Verity algorithm `0x0421`, `mark-apk inspect` returned `"sig": "Unsupported"` (`signer: null`) and MAI rejected installation fail-closed (`UNSUPPORTED_APK_RC=1`). Truly unsigned / v1-only (no signing block) rejection is separately proven offline in [apksigner_vectors.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/tests/apksigner_vectors.rs#L114-L118) (`unsigned.apk`) and [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs#L1516-L1520).

### 3.2 End-to-End Application Compatibility Matrix

| Dimension | `opencalculator.apk` (`v53`, X.509 v3) | `fossify-notes-prev.apk` (`v12`, X.509 v1) | `fossify-notes.apk` (`v13`, X.509 v1) | `fossify-filemanager.apk` (`v17`, X.509 v1, `x86_64`) | `opencalculator-prev.apk` (`v52`, unsupported) |
|---|---|---|---|---|---|
| **Inspect / Verify** | **PASS** (`v2+v3`, `0x0103`, signer `8c665588...54d`) | **PASS** (`v2`, `0x0103`, signer `affdb124...292`) | **PASS** (`v2`, `0x0103`, signer `affdb124...292`) | **PASS** (`v2`, `0x0103`, signer `affdb124...292`) | **PASS (Fail-Closed)** — `"sig": "Unsupported"`, `"signer": null` |
| **Install via MAI** | **PASS** (`5A`, `ok: true`, `install_state: installed`, 4 permissions approved) | **PASS** (`5D`, `ok: true`, `install_state: installed`, 6 permissions approved) | **PASS** (via `5E` in-place `update`) | **PARTIAL / TCG TIMEOUT** (`5H`: installed in Android PM, post-install PM registration hit `30s` timeout, journal retained fail-closed; see §3.3) | **PASS (Rejected)** (`5G`: `UNSUPPORTED_APK_RC=1`, refused unverified install) |
| **Verify Consistency (`mark-apk verify`)** | **PASS** (`5A`: `consistent: true`, `package_manager_installed: true`, `registry_installed: true`) | **PASS** (`5D`: `consistent: true`) | **PASS** (`5E`: `consistent: true`) | **NOT TESTED** *(not reached after `5H` exit)* | N/A *(never installed)* |
| **Launch & Live PID** | **PASS** (`5B`: `completion_confirmed: true`, `CALC_PID_1=2346`) | **PASS** (`5D`: `completion_confirmed: true`, `NOTES_V12_PID=2537`) | **PASS** (`5E`: `completion_confirmed: true`, `NOTES_V13_PID=2636`; concurrent `calc=2416 notes=2636`) | **NOT TESTED** *(not reached after `5H` exit)* | N/A |
| **Desktop Window Surface (Hyprland)** | **PARTIAL** — `SurfaceFlinger` + `am start -W` `completion_confirmed: true` + live PIDs `2346`/`2416`; however `HYPR_CLIENTS_CALC=[]` and headless QMP `1280×800` framebuffer was `0.067%` (`~0.1%`) non-black (`684 / 1,024,000` px) | **PARTIAL** — Android process live (`PID=2537`, `SplashActivity.Green`); Hyprland surface unconfirmed headless | **PARTIAL** — Android process live (`PID=2636`) concurrently with `calc=2416`; Hyprland multi-window surface unconfirmed headless | **NOT TESTED** *(`HYPR_CLIENTS_MULTI` not reached after `5H` exit)* | N/A |
| **Force-Stop & Reopen** | **PASS** (`5C`: broker `force_stop` `{"ok":true}`, `CALC_PID_AFTER_STOP=` empty, reopen `completion_confirmed: true`, `CALC_PID_REOPEN=2416`) | N/A *(upgraded in `5E`)* | N/A | **NOT TESTED** | N/A |
| **In-Place Update + Signer Continuity** | N/A | Base version (`v12`, `1.6.0`) | **PASS** (`5E`: v12→v13 `ok: true`, signer matched `affdb124...292`, preserved `installed_at=1797963827` & `launch_count=1`, updated `metadata_updated_at=1797963891`) | N/A | N/A |
| **Downgrade Rejection** | N/A | **PASS (Rejected)** (`5F`: v13→v12 `DOWNGRADE_RC=1`: `Downgrade not allowed: org.fossify.notes: installed version code 13, candidate 12`) | Protected against v12 downgrade (`5F`) | N/A | N/A |
| **Uninstall** | **NOT TESTED (Live)** *(Mock E2E `test_10`/`test_11` + unit tests PASS)* | N/A | **NOT TESTED (Live)** *(Mock E2E `test_10`/`test_11` + unit tests PASS)* | **NOT TESTED (Live)** — Step `5I` not reached after `5H` exit; **PASS** in `16/16` [test_mai_e2e.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_e2e.py#L765-L804) + Rust unit tests | N/A |

#### Subsystem-Level Compatibility Observations (Applies Across Matrix)

| Subsystem | Live QEMU Status | Exact Ground-Truth Evidence |
|---|---|---|
| **Graphics / Renderer** | **PARTIAL** (`software_swiftshader` **PASS**; `hardware_gbm_mesa` **UNTESTED LOCALLY**) | QEMU `virtio-vga` (`/dev/dri/renderD128`, `virtio-pci`, `supported_hw_3d: false`) ran software ANGLE (`ro.hardware.egl=angle`) + SwiftShader Vulkan (`ro.hardware.vulkan=pastel`) + `ro.hardware.gralloc=default`. Hardware Mesa/GBM (`i915`/`xe`/`amdgpu`/`radeon`/VirGL3D) has no local physical GPU in WSL2. Headless `1280×800` capture ([qemu-mai-apk-lifecycle-screen.ppm](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-screen.ppm)) showed `684` non-black pixels (`0.067%`), leaving visual multi-window rendering unconfirmed. |
| **Audio** | **PARTIAL** (Plumbing **PASS** in Run 1; live audible PCM **NOT TESTED**) | Run 1 Step `06B`: host `pipewire`, `pipewire-pulse`, `wireplumber` all `active`, sink `51 alsa_output.pci-0000_00_04.0.analog-stereo PipeWire s16le 2ch 48000Hz SUSPENDED`; Android `Service media.audio_flinger: found`, `vendor.audio-hal` `running` (`pid 81`), `waydroid.pulse_runtime_path=/run/xdg/pulse`. Caveat: `init.svc.audioserver` was transiently `stopping` (`pid 123`) in the snapshot and `-audiodev none` precluded real audio playback/capture testing. |
| **Input** | **PASS (Synthetic Keyevent in Run 1)** / Interactive Pointer **UNTESTED** | Run 1 Step `06D`: Android `input`, `input_method`, and `inputflinger` services registered; `ANDROID_TOP_RESUMED=ActivityRecord{563a47f u0 com.android.launcher3/.uioverrides.QuickstepLauncher} t7}`; `/system/bin/input keyevent` returned `ANDROID_INPUT_KEYEVENT=OK`. Interactive mouse/keyboard focus in Hyprland windows requires headed GPU/compositor session. |
| **Clipboard** | **PASS (Bidirectional Live in Run 1)** | Run 1 Step `06A`: `PYCLIP_IMPORT=OK: /usr/local/lib/marklinux-python/pyclip/__init__.py`, `SESSION_LOG_PYCLIP_ERRORS=0`, `Service waydroidclipboard: found`. Host→Android (`wl-copy` → `MARKLINUX_HOST_TO_ANDROID_2026` decoded in UTF-16LE Binder Parcel) and Android→Host (`ANDROID_TO_HOST_CLIP_2026` → `HOST_WL_PASTE_FROM_ANDROID=ANDROID_TO_HOST_CLIP_2026`) both verified. Plain text/bytes `<= 1 MiB` only. |
| **Shared Storage** | **PARTIAL** (Run 1 Step `06C` **PASS**; Run 2 Step `5J` **NOT TESTED**) | Run 1 Step `06C` verified `/sdcard/Documents/mai_share_probe.txt` ↔ `/home/mark/.local/share/waydroid/data/media/0/Documents/mai_share_probe.txt` (`HOST_READ_FROM_ANDROID=MARKLINUX_SHARED_FILE_OK`, `ANDROID_READ_BACK=MARKLINUX_SHARED_FILE_OK`; Android ownership `10121:1023` `media_rw` with POSIX ACLs). Run 2 Step `5J` was not reached after Step `5H` exited `rc=1`. |

---

### 3.3 Forensic Analysis of Step `5H` (`fossify-filemanager.apk`) — Live Fail-Closed Journal Retention Proof

In Run 2 Step `03` ([qemu-mai-apk-lifecycle-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-apk-lifecycle-live.json), `duration_sec: 298.11`, `rc: 1`), immediately after Steps `5A`–`5G` succeeded with **two Android applications concurrently active** inside software TCG emulation (`MULTI_APP_PIDS calc=2416 notes=2636`), Step `5H` invoked reviewed installation of the `9.6 MiB` native-`x86_64` APK `fossify-filemanager.apk` (`org.fossify.filemanager` v1.6.5, `versionCode: 17`):

- **Exact observed output:**
  ```text
  mai-package-service: MAI request failed: install the APK approved during MAI permission review: Transaction failed: Installation failed: Waydroid session not running: [ERR_RUNTIME_UNAVAILABLE] Command timed out after 30s; the package is now present in the package manager but registration did not complete, so the journal is retained for recovery
  ```
- **Root cause (exact code path):**
  1. `waydroid app install` successfully installed `org.fossify.filemanager` into Android's PackageManager inside the container.
  2. During post-install metadata/registration verification, the broker call (`pm_list_packages`) exceeded `mark-waydroid-brokerd`'s `30.0s` `COMMAND_TIMEOUT_SECS` under heavy non-KVM QEMU TCG CPU contention with both `com.darkempire78.opencalculator` (`PID 2416`) and `org.fossify.notes` (`PID 2636`) running in parallel (`[ERR_RUNTIME_UNAVAILABLE] Command timed out after 30s`).
  3. `PackageTransactionManager::handle_install_failure()` ([transaction.rs:1435-1456](file:///mnt/h/LinuxOSbykrlmrk/android/mai-package-manager/src/transaction.rs#L1435-L1456)) immediately probed `self.backend.is_installed("org.fossify.filemanager")` → returned `Ok(true)`, confirming the APK was present in Android PackageManager while MAI registry commit had not completed.
  4. Rather than silently marking the app installed or deleting the durable transaction journal (which would cause silent PM↔registry split-brain), MAI failed closed (`rc=1`), left the registry uncorrupted, and retained the durable transaction journal on disk for deterministic startup/reconcile recovery (tested end-to-end in [test_mai_e2e.py `test_13_startup_recovery_resolves_interrupted_journals_and_cleans_staging`](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_e2e.py#L838-L930)).
  5. Because `step_03.sh` runs under `set -euo pipefail`, the Step `5H` `rc=1` exit terminated the script before `org.fossify.filemanager` launch, Step `5I` (`mark-apk uninstall org.fossify.filemanager` + `mark-apk verify`), and Step `5J` (`/sdcard/Documents` host readback) executed.

---

### 3.4 Offline Cryptographic Vector Matrix (`mark-apk-inspector`)

Independent offline verification is enforced in [apksigner_vectors.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/tests/apksigner_vectors.rs) (**12/12 PASS**) against real fixtures generated by Google's official Android SDK `build-tools 36.1.0` `apksigner 0.9` ([manifest.json](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/testdata/apksigner/manifest.json)) plus real cached FOSS APKs, complemented by **22 unit tests** in [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs):

| Suite / File | Test Count | Verified Coverage |
|---|---:|---|
| [apksigner_vectors.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/tests/apksigner_vectors.rs) | **12 / 12** | 1. Official `apksigner` RSA v2-only (`rsa-v2.apk`, signer `66b6e107...997d`)<br>2. Official `apksigner` RSA v3-only (`rsa-v3.apk`)<br>3. Official `apksigner` RSA v2+v3 with stripping protection (`rsa-v2v3.apk`)<br>4. Official `apksigner` ECDSA P-256 v2+v3 (`ec-p256-v2v3.apk`, signer `c3c05eb8...aec3`)<br>5. Same-signer update (`rsa-v2v3-update-v2.apk`) vs. different-signer update (`rsa-v2v3-different-signer-v2.apk`, signer `33b3e03a...de34`)<br>6. Unsigned / no-v2-v3-block fixture (`unsigned.apk` → `ApkSignatureStatus::Unsigned`)<br>7. Post-signing content tamper (`classes.dex` byte flip → `Invalid` digest mismatch)<br>8. Corrupted RSA signature bytes in v2 block → `Invalid`<br>9. Stripped `V3_BLOCK_ID` caught by v2 stripping-protection attribute (`0xbeeff00d`) → `Invalid`<br>10. Non-zero trailing bytes in v2 `signed_data` → `Invalid`<br>11. Real cached `fossify-notes.apk` (X.509 v1, scheme v2, RSA-PKCS1-SHA256, signer `affdb124...292`)<br>12. Real cached `opencalculator.apk` (X.509 v3, scheme v2+v3, RSA-PKCS1-SHA256, signer `8c665588...54d`) |
| [signature.rs](file:///mnt/h/LinuxOSbykrlmrk/android/apk-installer/src/signature.rs) (`mod tests`) | **22 / 22** | Chunked SHA-256 golden vector; RSA-PKCS1-SHA256/SHA512 & RSA-PSS-SHA256; unsigned APK; content digest mismatch; bad signature/key/cert; **truncated signing block size** & `u64::MAX` length overflow without panic; **unsupported algorithm** / Verity / multiple signers / v3.1 block fail-closed (`Unsupported`); zero vs. non-zero `VERITY_PADDING_BLOCK_ID`; optional non-signature metadata block IDs; ASN.1 DER X.509 v1/v2/v3 parsing & malformed DER rejection; SPKI mismatch; v3 rotation stripping protection. |
| [test_mai_e2e.py](file:///mnt/h/LinuxOSbykrlmrk/tests/test_mai_e2e.py) | **16 / 16** | End-to-end mock pipeline against real `mai-package-service` binary + `apksigner` fixtures: Unicode/space install (`test_01`), cancel review (`test_02`), post-review TOCTOU tamper (`test_03`), unsigned/symlink/traversal rejection (`test_04`), service-down & IPC timeout (`test_05`–`test_06`), unconfirmed exit-0 rejection (`test_07`), same-signer update & signer-mismatch/downgrade preservation (`test_08`–`test_09`), **uninstall & absent-package verification (`test_10`–`test_11`)**, PM reconciliation (`test_12`), interrupted journal recovery (`test_13`), concurrent installs (`test_14`), single-instance lock & protocol abuse (`test_15`), launcher consistency (`test_16`). |

---

## 4. Android 13 (API 33) CDD Readiness Audit

Mapped against the Android 13 Compatibility Definition Document (CDD) using verbatim live probes from Run 1 (`08_phase3_4_hal_cdd_probes_and_clean_shutdown`, `06_*`, `07_*`) and Run 2 (`02_*`, `03_*`):

| Android 13 CDD Area | CDD Requirement Summary | Live Observed Posture (QEMU Candidate ISO) | Status |
|---|---|---|---|
| **§3.3 Native API / ABI** | Supported CPU ABI list exposed accurately (`ro.product.cpu.abilist`) | `ro.product.cpu.abilist=x86_64,x86`; pure DEX (`opencalculator`) & native `x86_64` (`fossify-notes`) executed natively; MAI fails closed on ARM-only APKs (`UnsupportedArchitecture`). | **PASS** *(x86_64/x86 scope)* |
| **§3.2 / §3.7 Soft API & ART Runtime** | API level 33 (`TIRAMISU`), Treble/VNDK 33, Zygote + ART execution | `ro.build.version.release=13`, `ro.build.version.sdk=33`, `ro.treble.enabled=true`, `ro.vndk.version=33`; `zygote` + `zygote_secondary` booted; multiple apps spawned live PIDs (`2346`, `2416`, `2537`, `2636`). | **PASS** |
| **§3.2 Binder IPC** | Reliable kernel Binder/HwBinder/VndBinder IPC across system & HALs | Host kernel `7.3.9-zen1-1-zen` Rust Binder (`CONFIG_ANDROID_BINDER_IPC_RUST=y`); single-mount `/dev/binderfs` (`stats=global`, `mount_count=1`); `48/48` concurrent stress ops completed with **`0` errors in `21.06s`** (`BC_TRANSACTION: 41217`). *(Transient `rust_binder` buffer/process-died `dmesg` logs during slow TCG churn.)* | **PASS** *(with TCG churn note)* |
| **§3.2.3 / §9.1 PackageManager & Permissions** | Authoritative `IPackageManager`, per-app UIDs, signer enforcement | `Service package: found`, `152` installed packages (`11` launchable in Run 2), `permission_grants_owner: "android_package_manager"`, live install/update/verify/downgrade-reject confirmed. | **PASS** |
| **§3.8 / §7.1 Display, SurfaceFlinger & WindowManager** | `SurfaceFlinger`, HWC, multi-window task management | `SurfaceFlinger` + `SurfaceFlingerAIDL` + `android.hardware.graphics.composer@2.1::IComposer/default` + `activity_task` + `window` registered (`Physical size: 640x400`, `density: 180`, `persist.waydroid.multi_windows=true`). Caveat: headless `hyprctl clients -j` = `[]`, `SurfaceFlinger` restarted transiently during TCG `dumpsys` (`ANDROID_GLES_INFO=` empty). | **PARTIAL** |
| **§7.1.4 2D/3D Graphics (GLES & Vulkan)** | Hardware-accelerated OpenGL ES 3.2 / Vulkan 1.1+ | QEMU `virtio-vga` ran software ANGLE (`ro.hardware.egl=angle`) + SwiftShader CPU Vulkan (`ro.hardware.vulkan=pastel`) + `gralloc=default` (`hardware_accelerated: false`). Hardware GBM/Mesa untested locally on physical GPU. | **PARTIAL** *(Software only locally)* |
| **§5.4 / §5.5 / §7.8 Audio HAL & Output** | AudioFlinger + Audio HAL `>= 4.0` playback/capture | `android.hardware.audio@4.0::IDevicesFactory/default`, `media.audio_flinger`, host PipeWire/WirePlumber ALSA sink (`48000Hz` stereo) active. Caveat: `init.svc.audioserver` transiently `stopping` in Step `06B`; no live PCM loopback or microphone latency test. | **PARTIAL** |
| **§5.1 / §5.2 Media Codecs & DRM** | Hardware video decode/encode & DRM HALs where claimed | Software Codec2 (`android.hardware.media.c2@1.{0,1,2}::IComponentStore/software`) + legacy `vendor.media.omx` + `vendor.cas-hal-1-2` only; **no hardware VA-API/NVDEC C2 codecs** and **no Widevine `IDrmFactory`/`ICryptoFactory`**. | **PARTIAL / GAP** |
| **§7.2 Input & Desktop Clipboard** | `InputManager` / `InputFlinger` + `IClipboard` | `input`, `input_method`, `inputflinger`, `clipboard`, and `waydroidclipboard` registered; `input keyevent` = `OK`; bidirectional clipboard verified (`<= 1 MiB` text/bytes). | **PASS** *(text clipboard)* |
| **§9.1 / §9.7 Security Model & SELinux** | **MUST** enforce SELinux in `Enforcing` mode (`getenforce == Enforcing`) | **`ANDROID_SELINUX=Disabled`** — shared Arch `linux-zen` kernel does not enable/mount SELinux; [selinux.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-security-manager/src/selinux.rs#L85-L100) honestly reports `Unavailable`. | **GAP / BLOCKED** |
| **§9.9 Data Storage Encryption (FBE)** | **MUST** support File-Based Encryption (`ro.crypto.state=encrypted`) | **`ro.crypto.state=unsupported`** — container `/data` resides on unencrypted host ext4 directory without Android FBE (host LUKS2 is separate and not yet TPM2-bound). | **GAP / BLOCKED** |
| **§9.10 Device Integrity & Verified Boot (AVB 2.0)** | **MUST** implement Verified Boot (`ro.boot.verifiedbootstate=green`), `dm-verity`, `user/release-keys` | **`ro.boot.verifiedbootstate=` (empty)**; upstream fingerprint is **`userdebug/test-keys`** (even though `ro.debuggable=0`, `ro.adb.secure=1`); `mark-waydroid-verify-images` checks local `SHA256SUMS` pre-start only (no detached sig, no runtime `dm-verity`, no UEFI Secure Boot). | **GAP / BLOCKED** |
| **§9.11 Keys, Keystore & StrongBox / TPM 2.0** | Hardware-backed KeyMint / TEE (or StrongBox) for key attestation | Software `vendor.keymaster-4-0` (`keymaster@4.0`) only; `vold` logged `keystore2 Keystore earlyBootEnded returned service specific error: -68`; host VM has **`tpm2.present=false`** (`/dev/tpm*` absent). | **GAP / BLOCKED** |

---

## 5. Official CTS / VTS / STS Feasibility Assessment

**Classification: `NOT TESTED / BLOCKED` in the current WSL2 QEMU TCG environment.**  
No official Android Compatibility Test Suite (CTS), Vendor Test Suite (VTS), or Security Test Suite (STS) run has been executed, and **zero CTS/VTS compliance is claimed**.

### 5.1 Technical & Infrastructure Prerequisites

Executing official AOSP CTS/VTS against `waydroid_x86_64` on Mark Linux requires all of the following prerequisites that are absent in the current local WSL2 environment:

1. **Hardware Virtualization (KVM) or Bare-Metal `x86_64` Test Host:**
   - Under non-KVM QEMU TCG (`accel=tcg`), Android boot alone takes `554s`–`632s` (`9`–`10.5 min`) and single `pm` calls hit `30s` timeouts under two-app load. Full Android 13 CTS executes hundreds of thousands of test cases across hundreds of modules; running CTS under software TCG is computationally infeasible and would systematically fail strict per-test timeouts.
   - Requires a dedicated bare-metal `x86_64` Linux host (or KVM-accelerated VM with nested/passthrough GPU), `>= 16` CPU threads, `>= 32 GiB` RAM, and `>= 100 GiB` free local NVMe storage for Tradefed logs and CTS media assets.
2. **Real Hardware GPU (OpenGL ES 3.2 + Vulkan 1.1+):**
   - `CtsDeqpTestCases`, `CtsSkQPTestCases`, `CtsGraphicsTestCases`, and `CtsMedia*` require genuine hardware GBM/Mesa rendering (`i915`/`xe`/`amdgpu`/`radeon`) rather than CPU SwiftShader (`pastel`) or headless `virtio-vga`.
3. **ADB Transport Bridge to `waydroid_x86_64`:**
   - Tradefed (`cts-tradefed` / `vts-tradefed`) requires a stable `adb` TCP/USB bridge to the Waydroid container IP (e.g., `192.168.240.112:5555`) with authorized RSA host keys satisfying `ro.adb.secure=1` and a non-freezing container (`persist.waydroid.suspend=false` during test runs).
4. **External Official Test Bundles & Multi-Hour Harness Window:**
   - Requires downloading Google's official Android 13 (`API 33`) `x86_64` CTS, VTS, STS, and `android-cts-media` archives (several gigabytes) plus JDK 11/17 and `aapt`/`adb` host tools, with multi-hour to multi-day unattended Tradefed execution and sharding.
5. **Mandatory CDD Security Baseline for Certification-Grade Pass:**
   - Even after hardware/Tradefed plumbing exists, `CtsSecurityHostTestCases`, `CtsKeystoreTestCases`, `CtsSelinux*`, and VTS Verified Boot/KeyMint modules will fail until the Phase 5 security gaps are closed: Mark Linux–built AOSP `user/release-keys` image, SELinux `Enforcing`, `dm-verity` / AVB 2.0, FBE (`ro.crypto.state=encrypted`), and hardware TPM 2.0 / KeyMint attestation.

---

## 6. Lawful Google Services (GMS), Play Integrity & Anti-Cheat Compliance Boundary

### 6.1 Non-Negotiable Legal & Technical Hard-Stop Policy

Mark Linux and MAI enforce four permanent, non-negotiable legal and engineering boundaries:

1. **NO Unauthorized GMS / GAPPS Bundling or Redistribution:**
   - Proprietary Google Mobile Services (GMS), Google Play Store, Google Play Services (`GmsCore`), and GAPPS packages are copyright-protected proprietary software owned by Google LLC. Mark Linux will **never** bundle, mirror, pre-stage, or provide automated downloader scripts for unauthorized GMS/GAPPS binaries in any Mark Linux ISO, package repository, or container image.
2. **NO Play Integrity, SafetyNet, Fingerprint, or Hardware Attestation Spoofing:**
   - Mark Linux will **never** ship, integrate, or document Magisk/Zygisk hooks, PlayIntegrityFix modules, leaked/forged hardware attestation keyboxes, fabricated `ro.boot.verifiedbootstate=green` properties, or cloned `ro.build.fingerprint` values copied from certified third-party devices.
3. **NO Bypassing Third-Party App Integrity, DRM, or Anti-Cheat Protections:**
   - Mark Linux will **never** tamper with kernel/userspace integrity checks, banking/enterprise attestation gates, Widevine DRM enforcement, or game anti-cheat subsystems. Applications that require certified Play Integrity (`MEETS_DEVICE_INTEGRITY` / `MEETS_STRONG_INTEGRITY`) or hardware Widevine L1 are honestly documented as unsupported on uncertified builds.
4. **NO Redistribution of Proprietary ARM Binary Translators:**
   - Proprietary Intel `libhoudini` and Google/ChromeOS `libndk_translation` binaries are not freely redistributable. Mark Linux ships strictly `x86_64,x86` (`ro.product.cpu.abilist=x86_64,x86`) and fails closed on ARM-only APKs rather than bundling unlicensed binary translation blobs.

### 6.2 The Only Lawful Path to GMS & Play Integrity

If Mark Linux later pursues commercial distribution with official Google Mobile Services and genuine Play Integrity attestation (`MEETS_DEVICE_INTEGRITY` / `MEETS_STRONG_INTEGRITY`), the **sole lawful and technically valid path** is:

1. **Custom Mark Linux AOSP `user/release-keys` Build:** Replace upstream LineageOS `userdebug/test-keys` container images with a Mark Linux–controlled AOSP `user` build signed with offline hardware-backed `release-keys`.
2. **Hardware-Rooted Security Closure:** Implement UEFI Secure Boot + signed UKI, kernel SELinux `Enforcing` (closing `ANDROID_SELINUX=Disabled`), runtime `dm-verity` + AVB 2.0 (`ro.boot.verifiedbootstate=green` derived genuinely from verified boot), File-Based Encryption (`ro.crypto.state=encrypted`), and a hardware-backed TPM 2.0 / TEE KeyMint HAL with Google-provisioned attestation keyboxes.
3. **Official Test Suite Certification:** Pass official **CTS**, **VTS**, **STS**, and **GTS** (Google Mobile Services Test Suite) on every certified hardware SKU/platform.
4. **Formal Google LLC OEM/ODM Licensing:** Execute an **Android Compatibility Commitment (ACC)** and **Mobile Application Distribution Agreement (MADA)** directly with Google LLC prior to any GMS/Play Store integration or distribution.

### 6.3 Recommended Lawful FOSS Ecosystem Path (Available Today)

For Mark Linux `0.0.3_dev` and uncertified open desktop deployments, users have a clean, fully lawful, privacy-preserving Android application workflow today:

- **F-Droid (`f-droid.org`)**: Reproducibly built, audited FOSS Android applications supporting native `x86_64` and pure-DEX builds.
- **Obtainium**: Direct, lawful release tracking from upstream open-source project repositories (GitHub, GitLab, Codeberg, F-Droid) with release signature verification.
- **User-Supplied Legal APKs via MAI Review Gate**: Any legally obtained `x86_64`/pure-DEX APK signed with APK Signature Scheme v2/v3 (X.509 v1, v2, or v3 certificates) can be inspected, permission-reviewed, TOCTOU-bound (`reviewed_sha256` + `reviewed_signer_sha256`), installed, updated with signer continuity, and audited through `mark-apk-review-install` / `mark-apk` / `mai-package-service` without root escalation or unauthorized proprietary blobs.
