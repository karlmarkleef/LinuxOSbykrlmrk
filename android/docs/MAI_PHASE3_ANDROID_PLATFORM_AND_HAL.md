# Mark Linux `0.0.3_dev` — MAI Phase 3: Android Platform Baseline, HAL Inventory, Graphics Contract & PC-Oriented Desktop API Specification

**Release Identity:** `VERSION=0.0.3_dev`, `BUILD_ID=021226_11911`  
**Phase 3 Status:** `PARTIAL` *(live Android 13 / LineageOS 20.0 platform baseline, HAL/Binder inventory, software graphics stack, and PC desktop APIs verified in QEMU; full custom AOSP source build from scratch and bare-metal GPU validation remain out of local scope — see [Section 5](#5-patch--custom-aosp-build-roadmap))*  
**Candidate ISO Audited:** `builds/iso/candidates/mai-rebuild/marklinux-0.0.3_dev_021226_11911-x86_64.iso`  
**Primary Live Evidence:** [qemu-mai-rebuild-live.json](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.json) (`2026-12-22T16:48:59Z` – `2026-12-22T17:12:54Z`, `qemu_mode: tcg_no_kvm_software_emulation`) & [qemu-mai-rebuild-live.log](file:///mnt/h/LinuxOSbykrlmrk/builds/logs/qemu-mai-rebuild-live.log)  
**Baseline Reference:** [MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md)

---

## 1. Reproducible Android 13 / LineageOS 20.0 Platform Baseline

MAI runs an unmodified, SHA-256-pinned **LineageOS 20.0 (Android 13 / API 33) `VANILLA`** Android userspace inside LXC managed by **Waydroid `1.6.3`** (`Vendor type: MAINLINE`), sharing the Mark Linux host kernel (`7.3.9-zen1-1-zen`, Arch `linux-zen` with built-in Rust Binder `CONFIG_ANDROID_BINDER_IPC_RUST=y`). No proprietary Google apps (`GAPPS`) or non-redistributable ARM binary translators (`libndk_translation`, `libhoudini`) are bundled.

### 1.1 Pinned Android Image Artifacts & Integrity Verification

Image hashes are locked in [SHA256SUMS](file:///mnt/h/LinuxOSbykrlmrk/builds/cache/waydroid-images/SHA256SUMS) and enforced fail-closed before Waydroid initialization by [mark-waydroid-verify-images](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-verify-images) (`O_NOFOLLOW`, regular-file/non-empty checks, constant-time `hmac.compare_digest` SHA-256 comparison).

| Image Artifact | Exact Size (Bytes) | Human Size | Verified SHA-256 Digest | Live QEMU Step 02 Gate |
|---|---:|---|---|---|
| `system.img` | `1,827,717,120` | `1.8 GiB` (`1.8G`) | `30c87ee44412fee4f50173716a6bb7c6941d3021853f0adab4a249da8a9455ab` | `verified: true` (`VERIFY_VALID_RC=0`) |
| `vendor.img` | `562,388,992` | `536.3 MiB` (`537M`) | `c49c75c0e703bac7f1495e6db0e9232390a6539b3d732999dd601c63cb01bdd3` | `verified: true` (`VERIFY_VALID_RC=0`) |
| Tamper negative check | `8` (synthetic) | `8 B` | `d121be3103007b41edf96f8262925f8c7d61894afe9a041843b631f69445bc57` | Fail-closed rejected (`VERIFY_TAMPER_RC=1`, 2 mismatch errors) |

### 1.2 Live Verified Android System Properties

Captured directly from the booted Android container in `qemu-mai-rebuild-live.json` (`08_phase3_4_hal_cdd_probes_and_clean_shutdown`, Step 8A):

| Android Property / Probe | Live Verified Value | Platform Significance |
|---|---|---|
| `ro.build.fingerprint` | `waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13/TQ3A.230901.001/eng.aleast.20260927.215901:userdebug/test-keys` | Upstream Waydroid LineageOS 20.0 `x86_64` snapshot (`TQ3A.230901.001`) |
| `ro.build.version.release` | `13` | Android 13 userspace release |
| `ro.build.version.sdk` | `33` | Android API level 33 (`TIRAMISU`) |
| `ro.product.cpu.abilist` | `x86_64,x86` | Native x86_64/x86 ABI support; pure DEX and x86/x86_64 APKs run natively; ARM-only APKs fail closed in MAI |
| `ro.treble.enabled` | `true` | Project Treble system/vendor split active |
| `ro.vndk.version` | `33` | Vendor Native Development Kit version 33 |
| `ro.debuggable` | `0` | Non-debuggable runtime property despite `userdebug/test-keys` build fingerprint string |
| `ro.adb.secure` | `1` | ADB host key authentication required |
| `ro.crypto.state` | `unsupported` | Container `/data` is backed by host Linux filesystem without Android FBE |
| `ro.boot.verifiedbootstate` | *(empty / unset)* | No Android Verified Boot (AVB) chain from container bootloader |
| `ANDROID_SELINUX` (`getenforce`) | `Disabled` | Shared Arch `linux-zen` host kernel does not enforce Android SELinux policy |
| `ANDROID_WM_SIZE` / `ANDROID_WM_DENSITY` | `Physical size: 640x400` / `Physical density: 180` | Observed virtual display geometry under headless QEMU `virtio-vga` output |

> [!NOTE]
> The upstream Waydroid image sets `ro.debuggable=0` and `ro.adb.secure=1` at runtime, but its fingerprint retains `userdebug/test-keys`, `ANDROID_SELINUX` is `Disabled`, `ro.crypto.state` is `unsupported`, and `ro.boot.verifiedbootstate` is empty. This baseline is verified for reproducible development/desktop integration, not production Android Verified Boot or CTS/Play Integrity certification.

### 1.3 Host Kernel, BinderFS & LXC Containment Baseline

Verified live across Steps 01, 02, 03, and 07 of `qemu-mai-rebuild-live.json`:

- **Host kernel & Rust Binder**: `uname -r` = `7.3.9-zen1-1-zen`; kernel `dmesg` confirms Rust Binder (`rust_binder`).
- **Single-mount BinderFS** ([mark-binderfs-setup](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-binderfs-setup) / [mark-binderfs.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/mark-binderfs.service)):
  - Mounts `/dev/binderfs` once with `stats=global` (`BINDER_MOUNT_COUNT_PRE=1`, `BINDER_MOUNT_COUNT_POST=1`, preserving `/dev/binderfs/binder_logs/stats`).
  - Pre-allocates `anbox-binder`, `anbox-vndbinder`, and `anbox-hwbinder` via `BINDER_CTL_ADD` ioctl (`0xC1086201`), preventing Waydroid from mounting a shadowing second `binderfs`.
  - Hardens `/dev/binderfs/binder-control` to `0:0` mode `0600` and exposes **only** `/dev/anbox-{binder,hwbinder,vndbinder}` symlinks (verified live: `/dev/binder-control` absent in `/dev`).
- **Waydroid LXC & systemd containment** ([10-marklinux.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf) & [mark-waydroid-configure](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-configure)):
  - Ordering & limits: `After=mark-binderfs.service`, `Wants=mark-binderfs.service`, `Delegate=yes`, `Restart=on-failure` (`RestartSec=5s`), `OOMPolicy=stop`, `MemoryHigh=55%` (live `3,409,596,416` B), `MemoryMax=70%` (live `4,339,486,720` B), `TasksMax=2048`.
  - LXC config verified post-configure: `images_path = /etc/waydroid-extra/images`, `binder = anbox-binder`, `vndbinder = anbox-vndbinder`, `hwbinder = anbox-hwbinder`, `lxc.mount.auto = cgroup:ro sys:ro proc`, and `lxc.hook.post-stop = /bin/true` (repaired from `/dev/null`).
- **Live boot convergence & observed container caveats**:
  - Under non-KVM QEMU TCG emulation (`Step 03`), Android reached `sys.boot_completed=1`, `Service SurfaceFlinger: found`, and `Service package: found` at poll 70 (`554.33s` step duration), with `WAYDROID_STATUS` reporting `Session: RUNNING`, `Container: RUNNING`, `IP address: 192.168.240.112`, `Session user: mark(1000)`, `Wayland display: wayland-1`, and `BROKER_PROBE_RUNTIME` returning all readiness flags `true` (`container_pid=1665`).
  - Because LXC mounts cgroups read-only (`lxc.mount.auto = cgroup:ro`), Android `init` (`libprocessgroup`) logs `Failed to make and chown /sys/fs/cgroup/uid_*: Read-only file system` and `failed to set task profiles` inside the container, while host-side cgroup v2 accounting and PSI telemetry on `/sys/fs/cgroup/system.slice/waydroid-container.service` remain active (`memory.current=27,521,024` B, `memory.peak=31,375,360` B, `pids.current=8`, `memory.pressure` all `0.00` in Step 07D).

---

## 2. Live Verified HAL & Binder Service Inventory

All interfaces below were queried directly inside the running LineageOS 20.0 container in `qemu-mai-rebuild-live.json` (`Step 08A`) via `lshal --neat -i` and `service list`.

### 2.1 Live HIDL HAL Interfaces (`lshal --neat -i` — 40 Registered Entries)

| Subsystem | Registered HIDL Interface & Instance | Android Daemon / Implementation Notes |
|---|---|---|
| **Graphics & Display** | `android.hardware.graphics.composer@2.1::IComposer/default` | `vendor.hwcomposer-2-1` — Waydroid Wayland HWC 2.1 compositor bridge |
| **Graphics & Display** | `android.hardware.graphics.allocator@2.0::IAllocator/default` | `vendor.gralloc-2-0` — `ro.hardware.gralloc=default` in QEMU (or `gbm` on supported Mesa GPUs) |
| **Graphics & Display** | `android.hardware.configstore@1.0::ISurfaceFlingerConfigs/default`<br>`android.hardware.configstore@1.1::ISurfaceFlingerConfigs/default` | `vendor.configstore-hal` — SurfaceFlinger build-time feature config |
| **Graphics & Display** | `android.frameworks.displayservice@1.0::IDisplayService/default` | Framework display service bridge |
| **Audio** | `android.hardware.audio@4.0::IDevicesFactory/default`<br>`android.hardware.audio.effect@4.0::IEffectsFactory/default` | `vendor.audio-hal` — bridges Android AudioFlinger to host PulseAudio/PipeWire socket (`/run/xdg/pulse`) |
| **Security & Crypto** | `android.hardware.keymaster@4.0::IKeymasterDevice/default` | `vendor.keymaster-4-0` — software-backed Keymaster 4.0 (no hardware TPM/TEE StrongBox; `vold` logged `earlyBootEnded` error `-68`) |
| **Security & Crypto** | `android.hardware.gatekeeper@1.0::IGatekeeper/default` | `vendor.gatekeeper-1-0` — software Gatekeeper credential verification |
| **Camera** | `android.hardware.camera.provider@2.4::ICameraProvider/external/0`<br>`android.hardware.camera.provider@2.5::ICameraProvider/external/0`<br>`android.hardware.camera.provider@2.6::ICameraProvider/external/0`<br>`android.hardware.camera.provider@2.7::ICameraProvider/external/0` | `vendor.camera-provider-2-7-ext` — external camera provider (2.4–2.7); framework bridge registered as `android.frameworks.cameraservice.service@2.{0,1,2}::ICameraService/default` |
| **Media & Codecs** | `android.hardware.media.c2@1.0::IComponentStore/software`<br>`android.hardware.media.c2@1.1::IComponentStore/software`<br>`android.hardware.media.c2@1.2::IComponentStore/software` | `media.swcodec` — Codec2 software codecs only (no hardware VA-API/NVDEC C2 store) |
| **Media & Codecs** | `android.hardware.media.omx@1.0::IOmx/default`<br>`android.hardware.media.omx@1.0::IOmxStore/default` | `vendor.media.omx` — legacy OpenMAX media interface |
| **Media & Codecs** | `android.hardware.cas@1.0::IMediaCasService/default`<br>`android.hardware.cas@1.1::IMediaCasService/default`<br>`android.hardware.cas@1.2::IMediaCasService/default` | `vendor.cas-hal-1-2` — Conditional Access System HAL |
| **Power, Sensors & Platform** | `android.hardware.health@2.0::IHealth/default`<br>`android.hardware.light@2.0::ILight/default`<br>`android.hardware.memtrack@1.0::IMemtrack/default`<br>`android.hardware.power@1.0::IPower/default`<br>`android.hardware.sensors@1.0::ISensors/default`<br>`android.hardware.vibrator@1.0::IVibrator/default` | `vendor.health-hal-2-0`, `vendor.light-hal-2-0`, `vendor.memtrack-hal-1-0`, `vendor.power-hal-1-0`, `vendor.sensors-hal-1-0`, `vendor.vibrator-1-0` (virtualized/container platform HALs) |
| **Framework HIDL Services** | `android.frameworks.schedulerservice@1.0::ISchedulingPolicyService/default`<br>`android.frameworks.sensorservice@1.0::ISensorManager/default`<br>`android.frameworks.stats@1.0::IStats/default` | Core Android framework HIDL bridges |
| **HIDL Core Infrastructure** | `android.hidl.allocator@1.0::IAllocator/ashmem`<br>`android.hidl.base@1.0::IBase/{ashmem,default,external/0,software}`<br>`android.hidl.manager@1.0::IServiceManager/default`<br>`android.hidl.manager@1.1::IServiceManager/default` | `hidl_memory` and `hwservicemanager` core HIDL runtime |

### 2.2 Live AIDL & Waydroid Binder Services (`service list` — 26 Audited Services)

| Service ID | Registered Service Name | Binder / AIDL Interface Descriptor | Role in MAI / Desktop Integration |
|---:|---|---|---|
| `1` | `SurfaceFlinger` | `android.ui.ISurfaceComposer` | Core Android display compositor; polled by `mark-waydroid-brokerd` (`probe_runtime`) |
| `2` | `SurfaceFlingerAIDL` | `android.gui.ISurfaceComposer` | AIDL SurfaceFlinger compositor interface |
| `5` | `activity` | `android.app.IActivityManager` | Activity/process lifecycle; invoked via `am start` / `am force-stop` |
| `6` | `activity_task` | `android.app.IActivityTaskManager` | Multi-window task stack management (`persist.waydroid.multi_windows=true`) |
| `13` | `android.security.authorization` | `android.security.authorization.IKeystoreAuthorization` | Keystore2 authorization service |
| `14` | `android.security.compat` | `android.security.compat.IKeystoreCompatService` | Keystore2 legacy compatibility bridge |
| `16` | `android.security.legacykeystore` | `android.security.legacykeystore.ILegacyKeystore` | Legacy keystore database |
| `17` | `android.security.maintenance` | `android.security.maintenance.IKeystoreMaintenance` | Keystore2 maintenance API |
| `18` | `android.security.metrics` | `android.security.metrics.IKeystoreMetrics` | Keystore2 metrics |
| `19` | `android.service.gatekeeper.IGateKeeperService` | `android.service.gatekeeper.IGateKeeperService` | Gatekeeper AIDL daemon (`gatekeeperd`) |
| `20` | `android.system.keystore2.IKeystoreService/default` | `android.system.keystore2.IKeystoreService` | Keystore2 primary service (`keystore2`), backed by `keymaster@4.0` |
| `29` | `audio` | `android.media.IAudioService` | Android framework audio manager |
| `43` | `clipboard` | `android.content.IClipboard` | Android framework clipboard manager |
| `82` | `input` | `android.hardware.input.IInputManager` | Framework input device & key dispatch manager |
| `83` | `input_method` | `com.android.internal.view.IInputMethodManager` | IME management |
| `84` | `inputflinger` | `android.os.IInputFlinger` | Native Android input pipeline (`InputFlinger`) |
| `105` | `media.audio_flinger` | `android.media.IAudioFlingerService` | Native audio mixing/output server |
| `106` | `media.audio_policy` | `android.media.IAudioPolicyService` | Audio routing & stream policy |
| `137` | `package` | `android.content.pm.IPackageManager` | Authoritative package/signer/permission-grant manager; polled by `probe_runtime` & `pm_*` |
| `138` | `package_native` | `android.content.pm.IPackageManagerNative` | Native package query interface |
| `222` | `waydroidclipboard` | `lineageos.waydroid.IClipboard` | Waydroid host↔Android clipboard Binder bridge (paired with host `pyclip`) |
| `223` | `waydroidhardware` | `lineageos.waydroid.IHardware` | Waydroid container hardware/power control bridge |
| `224` | `waydroidnotifications` | `lineageos.waydroid.INotifications` | Waydroid Android→host notification bridge |
| `225` | `waydroidplatform` | `lineageos.waydroid.IPlatform` | Waydroid platform app-launch & property/URI integration bridge |
| `226` | `waydroidusermonitor` | `lineageos.waydroid.IUserMonitor` | Waydroid user unlock / session state monitor |
| `231` | `window` | `android.view.IWindowManager` | Android WindowManager (`wm size` / `wm density` / freeform tasks) |

Additional running services confirmed in `dumpsys -l` (`ANDROID_HAL_SERVICES`) include `android.frameworks.stats.IStats/default`, `android.system.suspend.ISystemSuspend/default`, `adb`, `adbroot_service`, `appops`, `backup`, `battery`, `bluetooth_manager`, `connectivity`, `deviceidle`, and `display`.

### 2.3 Absent / Superseded HALs & Live Binder Stress Observations

- **Superseded vendor `.rc` entries (benign boot log warnings)**: Android `init` reported missing `/vendor/bin/hw/android.hardware.audio@2.0-service` (superseded by `vendor.audio-hal` serving `audio@4.0`) and `/vendor/bin/hw/android.hardware.camera.provider@2.4-service` (superseded by `vendor.camera-provider-2-7-ext` serving `2.4..2.7`).
- **Absent hardware HAL classes**: No `keymint` / StrongBox TEE, no Widevine `drm` (`IDrmFactory`/`ICryptoFactory`), no hardware `media.c2` video codecs (software only), no `gnss`/`wifi`/`bluetooth`/`radio`/`nfc`/`biometrics` hardware HALs, and no AIDL HWC3 / `gralloc@4.0`.
- **Live Binder IPC stability (`Step 07B–07C`)**:
  - 48 parallel broker/Binder calls (4 workers × 12 ops) completed with **0 errors in `21.06s`** (`BINDER_STRESS_RESULT total_ops=48 errors=0 duration_sec=21.06`), with global `binder_logs/stats` recording `BC_TRANSACTION: 41217`, `BC_REPLY: 32358`, `BC_FREE_BUFFER: 111811`, and `BR_TRANSACTION: 68544`.
  - Honest kernel audit note (`Step 07C`): `dmesg` recorded transient `rust_binder: Failed to allocate buffer` and `undelivered transaction ..., process died` warnings during container service churn (`vendor.gralloc-2-0`/`bootanim`/`zygote` restarts under slow TCG emulation); no host kernel panic or BinderFS mount loss occurred.

---

## 3. Graphics Stack Contract

Host GPU selection is automated by [mark-waydroid-configure](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-waydroid-configure), which inspects `/dev/dri/renderD*` and `/sys/class/drm/renderD*/device/uevent`, writes properties atomically (`O_NOFOLLOW`, `fsync`, `os.replace`) into `/var/lib/waydroid/waydroid.cfg` and `/var/lib/waydroid/waydroid_base.prop`, and guarantees fail-safe fallback to software rendering when hardware acceleration is absent or unsupported.

### 3.1 Verified Software Stack vs. Hardware GBM/Mesa Contract

| Property / Dimension | Profile A: `software_swiftshader` (Software ANGLE + Pastel) | Profile B: `hardware_gbm_mesa` (Hardware DRM GBM + Mesa) |
|---|---|---|
| **Selection trigger (`mark-waydroid-configure`)** | No supported 3D render node; `SOFTWARE_ONLY_DRIVERS` (`nvidia`, `nouveau`, `vmwgfx`, `bochs`, `bochs-drm`, `qxl`, `simpledrm`, `cirrus`, `vboxvideo`, `hyperv_drm`, `ast`, `mgag200`); or `virtio-pci`/`virtio_gpu` where `eglinfo -B` fails to confirm `"virgl"` without `"llvmpipe"`/`"softpipe"` | First sorted `/dev/dri/renderD*` matching `DIRECT_HW_DRIVERS` (`i915`, `xe`, `amdgpu`, `radeon`), OR `virtio-pci`/`virtio_gpu` with `eglinfo -B` confirming live `"virgl"` 3D |
| **Written to `waydroid.cfg` & `waydroid_base.prop`** | `ro.hardware.gralloc = default`<br>`ro.hardware.egl = swiftshader`<br>*(explicitly strips `gralloc.gbm.device` and `ro.hardware.vulkan`)* | `ro.hardware.gralloc = gbm`<br>`ro.hardware.egl = mesa`<br>`gralloc.gbm.device = /dev/dri/renderD<N>`<br>`ro.hardware.vulkan = intel` (`i915`/`xe`) or `radeon` (`amdgpu`/`radeon`); omitted for VirGL |
| **Observed live Android 13 container properties** | `ro.hardware.gralloc=default`<br>`ro.hardware.egl=angle`<br>`ro.hardware.vulkan=pastel`<br>`gralloc.gbm.device=` *(empty)* | **Not live-observed locally** *(expected: `gralloc=gbm`, `egl=mesa`, `gralloc.gbm.device=/dev/dri/renderD*`, `vulkan=intel\|radeon`)* |
| **Rendering mechanism** | Android 13 Waydroid maps `swiftshader` software mode onto **ANGLE** (`ro.hardware.egl=angle`) translating GLES onto SwiftShader's CPU Vulkan ICD (**`pastel`**) with shared-memory `default` gralloc | Hardware DRM/GBM buffer allocation (`gralloc@2.0` GBM) + Android Mesa Gallium/Vulkan (`iris`/`crocus`/`radeonsi`/`virgl`) presenting DMA-BUF buffers to Hyprland |
| **Verification Status** | **LIVE QEMU VERIFIED** (QEMU `virtio-vga` / `virtio-pci` on `/dev/dri/renderD128`, `supported_hw_3d: false`, `tcg_no_kvm_software_emulation`) | **UNTESTED ON PHYSICAL HARDWARE LOCALLY** *(probe & config writer logic verified only via unit/synthetic sysfs tests; no bare-metal Intel/AMD GPU or KVM+VirGL3D host available in local validation environment)* |

### 3.2 Honest Graphics Caveats & Boundaries

1. **Software `swiftshader` → Runtime `angle` + `pastel` translation**: `mark-waydroid-configure` intentionally emits `ro.hardware.egl=swiftshader` and strips `ro.hardware.vulkan` (standard Waydroid config convention), and LineageOS 20.0 / Android 13 initializes with `ro.hardware.egl=angle` + `ro.hardware.vulkan=pastel` + `ro.hardware.gralloc=default`. Both the host config (Step 02) and live runtime properties (Step 08A) are verified and consistent.
2. **NVIDIA hosts**: Proprietary `nvidia` and open `nouveau` drivers are explicitly classified in `SOFTWARE_ONLY_DRIVERS` (`mark-waydroid-configure` lines 69–82) because Waydroid's Android Mesa stack cannot directly consume NVIDIA GBM buffers; NVIDIA-only machines intentionally run software rendering rather than crashing `SurfaceFlinger`.
3. **TCG `SurfaceFlinger` restart fragility**: During Step 08A under slow software CPU emulation (`tcg_no_kvm_software_emulation`), `SurfaceFlinger` transiently restarted at `[1375.281900]` right when `dumpsys SurfaceFlinger` was invoked (yielding empty `ANDROID_GLES_INFO`), before re-registering both `SurfaceFlinger` and `SurfaceFlingerAIDL` cleanly in `service list`.
4. **Legacy `mai-graphics-bridge` crate**: `android/mai-graphics-bridge` is excluded from `android/Cargo.toml` and unintegrated; all graphics presentation uses Waydroid's `hwcomposer@2.1` + Wayland client directly.

---

## 4. Desktop Integration & PC-Oriented MAI API Specification

MAI separates **desktop UX/package lifecycle** from **privileged container queries** across two hardened local Unix domain socket APIs, while delegating display, clipboard, audio, input, and media storage to Waydroid's native Wayland/PipeWire/shared-folder subsystems (`desktop_bridges_integrated: false` in `mai-package-service diagnostics`; legacy `mai-{window,clipboard,audio,input,notification,graphics}-bridge` crates remain excluded from `android/Cargo.toml`).

### 4.1 Control-Plane IPC Architecture

| API Plane | Endpoint & Permissions | Peer Auth & Framing | Allowlisted Surface |
|---|---|---|---|
| **User Package & Lifecycle API** (`mai-package-service`, Protocol v1) | `$XDG_RUNTIME_DIR/mai/package-service.sock` (dir `0700`, sock/lock `0600`, systemd `Type=notify`, `TimeoutStartSec=180`) | `SO_PEERCRED` must match service `geteuid`; single-line JSON (`<= 64 KiB` req / `<= 4 MiB` resp); spec in [MAI_PACKAGE_SERVICE_PROTOCOL.md](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PACKAGE_SERVICE_PROTOCOL.md) | `status`, `diagnostics`, `inspect`, `install`, `update`, `uninstall`, `verify`, `launch`, `show_full_ui`, `list_installed`, `reconcile`, `shutdown` |
| **Root Allowlist Runtime Broker** ([mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd) / [mark-waydroid-broker.service](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/systemd/system/mark-waydroid-broker.service)) | `/run/mark-waydroid-broker/broker.sock` (`0666`, dir `0755`, systemd `ProtectHome=yes`, `PrivateTmp=yes`, `ProtectKernelModules=yes`, `ProtectKernelTunables=yes`, `RestrictAddressFamilies=AF_UNIX`) | `SO_PEERCRED` allows only UID `0` or real desktop accounts (`1000 <= uid < 65534`, `pw_name != "nobody"`); single-line JSON (`<= 4096 B` req, 10s read deadline, max 16 concurrent conns); `shell=False`, zero generic shell execution | Strictly 10 `ALLOWED_OPS`: `pm_list_packages`, `pm_list_launcher_activities`, `pm_package_signer`, `probe_runtime`, `get_prop` (25 allowlisted keys synchronized with `BROKER_GET_PROP_ALLOWLIST` in [broker.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/broker.rs)), `am_start`, `pidof`, `force_stop`, `cgroup_stats`, `binder_stats` |

Live UID `1000` negative security verification (`qemu-mai-rebuild-live.json`, Step 07A): arbitrary `{"op":"shell"}` → `ERR_UNSUPPORTED_OP`; non-allowlisted property `ro.debuggable` → `ERR_FORBIDDEN`; shell-injected package name → `ERR_INVALID_ARG`; activity traversal (`..`) → `ERR_INVALID_ARG`; malformed `pidof` package → `ERR_INVALID_ARG`.

### 4.2 Multi-Window Wayland Integration (Hyprland Compositor)

- **Android/Waydroid configuration**:
  - `mark-waydroid-configure --apply` writes `persist.waydroid.multi_windows = true` into `/var/lib/waydroid/waydroid.cfg` `[properties]` (verified live in Step 02).
  - [props.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/props.rs) targets the Waydroid 1.6.x plural key `persist.waydroid.multi_windows` (`keys::MULTI_WINDOWS`), and `mark-waydroid-brokerd` allowlists windowing properties `persist.waydroid.{multi_windows,width,height,width_padding,height_padding,cursor_on_subsurface}`.
- **Hyprland compositor contract** ([hyprland.lua](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/skel/.config/hypr/hyprland.lua)):
  - Hardcoded `WAYDROID_DISPLAY` was removed (`Step 01`: `ENV_WAYDROID_DISPLAY=UNSET`, `WAYLAND_DISPLAY=wayland-1`; `Step 03`: Waydroid dynamically bound `Wayland display: wayland-1`).
  - Line 66 enforces floating placement for Waydroid surfaces:
    ```lua
    hl.window_rule({ name = "mark-waydroid-float", match = { class = "^(Waydroid|waydroid\\..*)$" }, float = true })
    ```
    This prevents Hyprland's `dwindle` tiler from forcing a Display 0 hotplug resize that crashes LineageOS 20 `SurfaceFlinger`/`hwcomposer@2.1`.
  - Line 78 binds `SUPER + SHIFT + A` → `mark-android-launch` (which routes through `mark-apk` → `mai-package-service`).
- **Contract boundary**: `mai-package-service` `launch` and `show_full_ui` return `completion_confirmed: false` for compositor window creation; process start is verified via `am_start` + `pidof` (`broker.rs`/`cli.rs`), while surface mapping on Hyprland is asynchronous. (In headless TCG Step 06D, `HYPR_ACTIVE_WIN={}` while Android `QuickstepLauncher` was top-resumed inside the container.)

### 4.3 Bidirectional Clipboard Bridge (`pyclip` + `wl-clipboard` + `waydroidclipboard`)

- **Host implementation**: [pyclip/__init__.py](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/lib/marklinux-python/pyclip/__init__.py) provides a pure-Python Wayland `pyclip` module (`copy`, `paste`, `clear`, `ClipboardException`, `ClipboardSetupException`) without mutating frozen `packages.x86_64` or `dependency-lock.json`.
  - Exposed to Waydroid's Python runtime via [marklinux-pyclip.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/lib/tmpfiles.d/marklinux-pyclip.conf) (`L+ /usr/lib/python3.14/site-packages/marklinux-python.pth -> /usr/local/lib/marklinux-python/marklinux-python.pth`) and [20-marklinux-python.conf](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/etc/environment.d/20-marklinux-python.conf) (`PYTHONPATH=/usr/local/lib/marklinux-python`).
  - Security & stability guarantees: fixed-argv `shell=False` execution of `wl-copy` / `wl-paste --no-newline` / `wl-copy --clear`; hard **1 MiB** (`MAX_CLIPBOARD_BYTES = 1048576`) cap enforced on both write and bounded `select()`/`os.read()` reads (terminating `wl-paste` on overflow); **3.0s** monotonic timeout (`SUBPROCESS_TIMEOUT_SECS = 3.0`); `DEVNULL` stdout/stderr redirection on `wl-copy` so its forked selection-serving daemon never deadlocks callers; `paste(text=None)` returns UTF-8 `str` for Waydroid 1.6.3 `gbinder` `append_string16()` (`text=False` returns `bytes`).
- **Android-side service**: `222 waydroidclipboard: [lineageos.waydroid.IClipboard]` bridged to `43 clipboard: [android.content.IClipboard]`.
- **Live QEMU verification** (`Step 01`, `Step 03`, `Step 06A`):
  - `PYCLIP_IMPORT=OK: /usr/local/lib/marklinux-python/pyclip/__init__.py` and `SESSION_LOG_PYCLIP_ERRORS=0`.
  - `WAYDROID_CLIPBOARD_SVC=Service waydroidclipboard: found`.
  - **Host → Android**: `wl-copy` wrote `MARKLINUX_HOST_TO_ANDROID_2026`; Android `waydroidclipboard` returned a UTF-16LE Binder parcel decoding to `MARKLINUX_HOST_TO_ANDROID_2026`.
  - **Android → Host**: Android set `ANDROID_TO_HOST_CLIP_2026` (`Parcel(00000000)`); host `wl-paste` read back `HOST_WL_PASTE_FROM_ANDROID=ANDROID_TO_HOST_CLIP_2026`.
- **Scope limit**: Plain UTF-8 text / raw bytes (`<= 1 MiB`) only; rich MIME clipboard formats (HTML, PNG, URI lists) are not implemented.

### 4.4 Audio Routing (PipeWire + WirePlumber + `media.audio_flinger`)

- **Data path**:
  `Android App` → `audio` (`IAudioService`) / `media.audio_flinger` (`IAudioFlingerService`) → `vendor.audio-hal` (`android.hardware.audio@4.0::IDevicesFactory/default`) → PulseAudio socket at `waydroid.pulse_runtime_path=/run/xdg/pulse` → host `pipewire-pulse.service` → `pipewire.service` + `wireplumber.service` → host ALSA sink.
- **Live QEMU verification** (`Step 06B`):
  - Host PipeWire stack active: `pipewire.service`, `pipewire-pulse.service`, `wireplumber.service` all `active` (note: in the headless serial login before graphical audio activation in Step 01 they started `inactive` and activated on demand in Step 06B).
  - Host sink detected: `51 alsa_output.pci-0000_00_04.0.analog-stereo PipeWire s16le 2ch 48000Hz SUSPENDED`.
  - Android audio plumbing verified: `Service media.audio_flinger: found`, `[audio.deep_buffer.media]: [true]`, `[init.svc.vendor.audio-hal]: [running]` (`pid 81`), and `[waydroid.pulse_runtime_path]: [/run/xdg/pulse]`.
- **Honest limitations**:
  - In the Step 06B snapshot, `[init.svc.audioserver]: [stopping]` (`pid 123`) was observed alongside running `vendor.audio-hal`, and live audible PCM playback/microphone capture latency was not tested inside headless QEMU TCG.
  - [health.rs](file:///mnt/h/LinuxOSbykrlmrk/android/mai-waydroid-adapter/src/health.rs) intentionally reports `audio: ComponentHealth::NotApplicable` because Waydroid 1.6.x does not expose a `persist.waydroid.audio_mode` property.

### 4.5 Storage & Shared Media Boundary

- **Mapping & ownership contract**:
  - Host path `~/.local/share/waydroid/data/media/0/Documents` corresponds to Android `/sdcard/Documents` (`/storage/emulated/0/Documents` → `/data/media/0/Documents`).
  - Inside the Android filesystem namespace, `/data/media` is initialized under Android `media_rw` (**UID/GID `1023`**, confirmed in Step 03 boot log `createProcessGroup(1023, 59)` for `exec 9 (/system/bin/chattr +F /data/media)`), and shared subdirectories inherit GID `1023` (`media_rw`) alongside Android app/MediaProvider UID ownership (observed live in Step 06C: UID `10121`, GID `1023`, POSIX ACLs + setgid `drwxrws---+` / `-rw-rw----+`).
- **Live QEMU verification** (`Step 06C`):
  - `HOST_MEDIA_STAT`:
    - `drwxrws---+ 2 10121 1023 60 Dec 22 17:07 /home/mark/.local/share/waydroid/data/media/0/Documents`
    - `-rw-rw----+ 1 10121 1023 25 Dec 22 17:07 /home/mark/.local/share/waydroid/data/media/0/Documents/mai_share_probe.txt`
  - Read-back verified from both sides: `HOST_READ_FROM_ANDROID=MARKLINUX_SHARED_FILE_OK` and `ANDROID_READ_BACK=MARKLINUX_SHARED_FILE_OK`.
- **Security & ownership boundary**:
  - Unprivileged host user UID `1000` (`mark`) cannot directly `mkdir`/write into Android-owned `data/media/0` paths unless Waydroid session bind-mounts or explicit POSIX ACLs/ID-mapped mounts grant access (Android UID `10121` / GID `1023` `media_rw` boundary).
  - MAI APK installation intentionally does **not** use shared `/sdcard`; `mai-package-service` stages verified APK copies inside private `$XDG_STATE_HOME/mai/staging` (mode `0700` dir, `0600` file, RAII-cleaned) to prevent TOCTOU tampering by Android apps.

### 4.6 Power & Idle Lifecycle (`50-mark-waydroid` + Broker `FROZEN` Auto-Unfreeze)

- **Host suspend/hibernate hook** ([50-mark-waydroid](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/lib/systemd/system-sleep/50-mark-waydroid)):
  - Invoked by `systemd-sleep` (`pre` / `post`). Exits `0` immediately if `lxc-info` or `waydroid` is absent so host sleep is never blocked.
  - Queries `lxc-info -P /var/lib/waydroid/lxc -n waydroid -s`: on `pre`, freezes a `RUNNING` container (`waydroid container freeze`); on `post`, unfreezes a `FROZEN` container (`waydroid container unfreeze`).
  - *Verification note*: Installed and syntax-checked in the candidate ISO; real ACPI S3/S0ix suspend/resume cycles were not executed inside QEMU TCG.
- **Waydroid idle `FROZEN` auto-unfreeze** ([mark-waydroid-brokerd](file:///mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/local/libexec/mark-waydroid-brokerd), `_ensure_container_running`, lines 352–377):
  - Waydroid 1.6.3 automatically freezes its LXC container (`State: FROZEN`) while idle. To prevent direct native `lxc-attach` probes (`probe_runtime`, `get_prop`, `pidof`) from hanging inside a frozen cgroup, `_ensure_container_running()` inspects `lxc-info -P /var/lib/waydroid/lxc -n waydroid -s -p` and, if `FROZEN`, invokes `lxc-unfreeze -P /var/lib/waydroid/lxc -n waydroid` (5s timeout, matching upstream `waydroid shell`) before re-checking state.
  - **Live QEMU verification** (`Step 07B`, `Step 07E`, `Step 08B`):
    - Eliminated frozen-container timeouts during concurrent stress (`48/48` ops passed, `0` errors, `21.06s`).
    - Safe session-ownership lifecycle (`owns_session=false`): stopping and restarting `mai-package-service` kept Waydroid running (`Session: RUNNING`, `Container: RUNNING`) and produced `DIAG_POST_RESTART: {"healthy": true, "session": "running", "binder_ready": true, "android_booted": true, "sf_ready": true, "pm_ready": true, "installed": 152, "launchable": 1}`.
    - Clean container stop/restart confirmed (`CONTAINER_STOPPED=inactive`, `CONTAINER_RESTARTED=active`, `CLEAN_SHUTDOWN_DONE=YES`).
  - **Honest cold-start TCG caveat (`Step 04`)**: Under slow non-KVM TCG emulation, initial `mai-package-service` startup timed out once at the broker's 30s `pm_list_packages` command limit (`[ERR_RUNTIME_UNAVAILABLE] Command timed out after 30s`) while Android PM was waking from initial boot; the subsequent Step 07E restart succeeded cleanly (`healthy: true`).

### 4.7 Input & Activity Dispatch (`InputFlinger` + `am start` + `input keyevent`)

- **Android input services verified live**: `82 input: [android.hardware.input.IInputManager]`, `83 input_method: [com.android.internal.view.IInputMethodManager]`, and `84 inputflinger: [android.os.IInputFlinger]`.
- **Interactive desktop input**: Forwarded directly from Hyprland's Wayland seat into Waydroid's Wayland client and Android `InputFlinger` (with `persist.waydroid.fake_touch` and `persist.waydroid.cursor_on_subsurface` allowlisted for desktop pointer/touch tuning).
- **Controlled launch & synthetic input**:
  - `mark-waydroid-brokerd` `am_start` validates `package` (`PACKAGE_RE`) and optional `activity` (`ACTIVITY_RE`, forbidding `/`, `..`, control bytes) and runs fixed-argv `/system/bin/am start -W --user 0 -n <pkg>/<activity>` (or `/system/bin/monkey -p <pkg> -c android.intent.category.LAUNCHER 1`), followed by bounded `pidof` confirmation (4 retries × 0.25s in broker, plus 3 retries × 150ms in `cli.rs`).
  - Live Step 06D confirmed `ANDROID_TOP_RESUMED=ActivityRecord{563a47f u0 com.android.launcher3/.uioverrides.QuickstepLauncher} t7}` and `ANDROID_INPUT_KEYEVENT=OK` via Android's `/system/bin/input keyevent`.

---

## 5. Patch & Custom AOSP Build Roadmap

### 5.1 Honest Phase 3 Classification: `PARTIAL`

| Phase 3 Deliverable | Classification | Evidence / Honest Gap |
|---|---|---|
| Reproducible LineageOS 20.0 / Android 13 (`API 33`) pinned image baseline & fail-closed SHA-256 verifier | **VERIFIED (Live QEMU)** | Exact `system.img`/`vendor.img` digests verified (`VERIFY_VALID_RC=0`, tamper check `VERIFY_TAMPER_RC=1`); `ro.*` build props audited live |
| Live HIDL (`40`) & AIDL/Waydroid (`26`) HAL/Binder inventory | **VERIFIED (Live QEMU)** | Captured via `lshal --neat -i`, `service list`, `dumpsys -l`; 48-op concurrent Binder stress `0` errors |
| Software graphics contract (`angle` + `pastel` + `default` gralloc) & automated host GPU configurator | **VERIFIED (Live QEMU)** | Verified on QEMU `virtio-pci`; `hardware_gbm_mesa` (`i915`/`xe`/`amdgpu`/`radeon`) untested on physical GPU hardware locally |
| PC-oriented MAI desktop APIs (`mark-waydroid-brokerd`, `pyclip`, Hyprland float rule, PipeWire path, shared `Documents`, `50-mark-waydroid`, `FROZEN` auto-unfreeze, `am_start`/`InputFlinger`) | **VERIFIED (Live QEMU / Source)** | Live verified for clipboard, broker security/stress, shared media read-back, PipeWire/AudioFlinger plumbing, keyevent; real ACPI sleep & audible PCM hardware tests pending |
| Custom AOSP source tree build from scratch (`system.img` + `vendor.img` compiled from patched AOSP sources) | **OUT OF LOCAL SCOPE (UNBUILT)** | Requires dedicated AOSP CI host (`>= 250–350 GiB` native ext4/NVMe disk, `>= 32–64 GiB` RAM); local host has `14 GiB` available RAM and `67 GiB` free on 9P `/mnt/h` ([Phase 0 audit](file:///mnt/h/LinuxOSbykrlmrk/android/docs/MAI_PHASE0_FORENSICS_AND_TASK_GRAPH.md)). [android/aosp-integration/README.md](file:///mnt/h/LinuxOSbykrlmrk/android/aosp-integration/README.md) remains planned. |

### 5.2 Targeted Patch Queue (For Future Custom `marklinux_x86_64` AOSP / LineageOS Builds)

Rather than maintaining an invasive fork of Android Framework, Mark Linux's AOSP patch strategy stays minimal and upstream-aligned on top of Waydroid's LineageOS `x86_64` device tree:

1. **Desktop Freeform & Dynamic Resize (`hwcomposer@2.1` / `WindowManager`)**: Fix Display 0 hotplug resize handling under tiling Wayland compositors so Waydroid windows can eventually be tiled/resized in Hyprland without requiring the `mark-waydroid-float` float rule workaround, and propagate desktop HiDPI scale cleanly.
2. **ID-Mapped Shared Storage (`/data/media/0` ↔ Host User UID `1000`)**: Replace raw Android `10121:1023` (`media_rw`) ownership friction on host `~/.local/share/waydroid/data/media/0` with kernel ID-mapped bind mounts or scoped FUSE/portal mediation so desktop applications and Android apps share `Documents`/`Downloads` bidirectionally without manual ACL edits.
3. **Cgroup v2 Delegation & `task_profiles.json` Alignment**: Align Android `libprocessgroup` with a writable delegated sub-cgroup under `waydroid-container.service` (or patch container `task_profiles.json`) to eliminate `createProcessGroup` `EROFS` boot log noise and enable clean per-app memory/CPU throttling.
4. **Audio Stability & Native PipeWire Evaluation**: Root-cause the transient `audioserver` stopping state observed in Step 06B under heavy emulation, add automated PCM loopback audio testing, and evaluate migrating from PulseAudio socket bridging to a low-latency PipeWire-native audio HAL.
5. **Modernized Graphics & Bare-Metal GPU Validation**: Execute live hardware validation on Intel (`i915`/`xe`), AMD (`amdgpu`/`radeon`), and KVM+VirGL 3D hosts for `hardware_gbm_mesa`; track upstream Waydroid migration toward `gralloc@4.0` / AIDL allocator and HWC3 for DMA-BUF zero-copy presentation.
6. **Release-Key Signing & Verified Image Distribution**: Move from `userdebug/test-keys` to Mark Linux `user/release-keys` signed with offline release keys, publish pinned `repo` XML manifests, and pair `mark-waydroid-verify-images` with detached cryptographic signatures and read-only `dm-verity` image mounts.

### 5.3 Dedicated AOSP Build Infrastructure Prerequisites

Building custom `system.img` and `vendor.img` artifacts from AOSP/LineageOS source requires a dedicated native Linux CI build host (outside the local Windows/WSL2/9P environment):

- **Filesystem & Storage**: Native Linux ext4/xfs/btrfs volume with **`>= 250 GiB` free** (recommended **`350 GiB+`** NVMe for `repo` checkout, `ccache`, and Soong `out/`).
- **Compute & Memory**: `x86_64` Linux host with **`>= 16` CPU threads** and **`>= 32–64 GiB` RAM** (for Soong/Ninja/LLVM/ART link steps).
- **Reproducibility & Legal Guardrails**: Pinned `repo` manifest commit SHAs, deterministic `SHA256SUMS` output consumed by `mark-waydroid-verify-images`, strict **FOSS/AOSP-only** composition (zero unauthorized proprietary Google/GMS blobs, zero proprietary `libndk_translation`/`libhoudini` redistribution), and preserved LXC/Waydroid runtime architecture.
