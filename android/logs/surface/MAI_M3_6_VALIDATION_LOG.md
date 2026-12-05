# MAI M3.6 — Validation Log

**Date:** 2026-11-20 (UTC 04:20:58Z capture)  
**Source tree:** `H:\LinuxOSbykrlmrk\android` (`/mnt/h/LinuxOSbykrlmrk/android`)  
**Build tree:** `/home/workspace/android`  
**Distribution:** WSL2 Arch Linux (`MarkLinuxArchBuild`)

---

## 1. Environment

```text
uname -r:            6.18.54.1-microsoft-standard-WSL2
rustc:               1.99.1 (58cf8f9c3 2026-10-13) (Arch Linux rust 1:1.99.1-4)
cargo:               1.99.1 (5f94df478 2026-08-27)
WAYLAND_DISPLAY:     wayland-0
XDG_RUNTIME_DIR:     /mnt/wslg/runtime-dir
Wayland socket:      /mnt/wslg/runtime-dir/wayland-0
DRM driver:          /sys/bus/faux/drivers/faux_driver
GPU (user space):    NVIDIA GeForce RTX 2060 SUPER, 621.14
/dev/nvidia*:        absent
/proc/driver/nvidia/version: absent
/dev/dxg:            present (dxgkrnl)
/dev/uinput:         absent
/dev/snd:            absent
Waydroid / LXC:      absent
Hyprland:            absent
```

## 2. Build and Test Commands

### 2.1 `cargo check --workspace`

```text
$ cd /home/workspace/android && cargo check --workspace
CHECK_EXIT=0
warning: the following packages contain code that will be rejected by a future
version of Rust: bitflags v0.7.0
```

### 2.2 `cargo check --workspace --all-targets`

```text
$ cd /home/workspace/android && cargo check --workspace --all-targets
CHECK_ALL_EXIT=0
errors: 0
```

Log: `C:\Users\Admin\AppData\Local\Temp\opencode\m36_final_check_all.log`

### 2.3 `cargo test --workspace`

```text
$ cargo test --workspace
TEST_EXIT=0
test result lines: 28
passed:  124
failed:  0
ignored: 0
```

Log: `C:\Users\Admin\AppData\Local\Temp\opencode\m36_final_test2.log`

Key suites:

```text
mai-graphics-bridge (unit):                 45 passed
mai-graphics-bridge (drm_gbm_test):          5 passed
mai-android-runtime (unit):                 11 passed
mai-audio-bridge (unit + integration):      20 passed
mai-input-bridge (unit + integration):      18 passed
mai-window-bridge (unit):                    7 passed
mai-core (unit):                             6 passed
```

`drm_gbm_test` returns early when no backend exists and is **not** hardware
evidence. `uinput_integration` skips without `/dev/uinput`.

### 2.4 `cargo clippy --workspace --all-targets`

```text
$ cargo clippy --workspace --all-targets
CLIPPY_EXIT=0
CLIPPY_ERRORS=0
```

Log: `C:\Users\Admin\AppData\Local\Temp\opencode\m36_final_clippy3.log`  
Examples (`wayland_probe`, `dmabuf_bench`) also compile under
`clippy -p mai-graphics-bridge --all-targets`: exit 0, 0 errors.

### 2.5 `cargo fmt --all -- --check`

```text
$ cargo fmt --all -- --check
FMT_EXIT=0
FMT_DIFFS=22
```

Files with pre-existing diffs (outside M3.6 scope):

```text
mai-core/src/lib.rs
mai-core/src/runtime_driver.rs
mai-package-manager/src/apk_installer.rs
mai-window-bridge/src/hyprland_ipc.rs
mai-window-bridge/src/lib.rs
mai-window-bridge/src/window_manager.rs
```

All M3.6 files were formatted with `rustfmt --edition 2024` and have no diffs.

## 3. Live Wayland Probe

```text
$ cargo run -p mai-graphics-bridge --example wayland_probe
PROBE_EXIT=0
```

Output (log: `C:\Users\Admin\AppData\Local\Temp\opencode\m36_wayland_probe.log`):

```text
connected=true
globals=21
global name=1 interface=wl_compositor version=4
global name=2 interface=wl_subcompositor version=1
global name=3 interface=wp_viewporter version=1
global name=4 interface=zxdg_output_manager_v1 version=2
global name=5 interface=wp_presentation version=1
global name=6 interface=zwp_relative_pointer_manager_v1 version=1
global name=7 interface=zwp_pointer_constraints_v1 version=1
global name=8 interface=zwp_input_timestamps_manager_v1 version=1
global name=9 interface=wl_data_device_manager version=3
global name=10 interface=wl_shm version=1
global name=11 interface=wl_output version=3
global name=12 interface=zwp_input_panel_v1 version=1
global name=13 interface=zwp_text_input_manager_v1 version=1
global name=14 interface=xdg_wm_base version=1
global name=15 interface=zxdg_shell_v6 version=1
global name=16 interface=wl_shell version=1
global name=17 interface=weston_rdprail_shell version=1
global name=18 interface=weston_screenshooter version=1
global name=19 interface=wl_seat version=7
global name=20 interface=zwp_input_method_v1 version=1
global name=21 interface=wl_output version=3
detected=true
has_compositor=true
compositor_version=4
has_linux_dmabuf=false
dmabuf_version=0
has_shm=true
has_subcompositor=true
dmabuf_format_count=0
surface_create_destroy=ok dispatched=0
```

Validated: connection, registry roundtrip, global enumeration, `wl_compositor`
v4 binding, `wl_surface` create/destroy, flush.

Not validated: DMA-BUF import, attach/commit of a buffer, on-screen frame.

## 4. CPU Microbenchmark

```text
$ cargo run --release -p mai-graphics-bridge --example dmabuf_bench
```

Runs (log: `C:\Users\Admin\AppData\Local\Temp\opencode\m36_bench.log` plus three
repeat runs):

```text
header_encode_parse_ns_per_op=13.20  fd_send_recv_parse_us_per_op=4.592
header_encode_parse_ns_per_op=13.36  fd_send_recv_parse_us_per_op=4.960
header_encode_parse_ns_per_op=12.94  fd_send_recv_parse_us_per_op=4.940
header_encode_parse_ns_per_op=12.85  fd_send_recv_parse_us_per_op=4.713
```

Scope: CPU/syscall overhead only (48-byte header; one `SCM_RIGHTS` fd pass over
a Unix datagram socket pair). **Not** GPU, compositor, frame latency or
zero-copy performance.

## 5. Hardware / Capability Negative Evidence

```text
$ readlink -f /sys/class/drm/renderD128/device/driver
/sys/bus/faux/drivers/faux_driver

$ cat /sys/class/drm/renderD128/device/uevent
DRIVER=faux_driver

$ ls -l /dev/nvidia*
ls: cannot access '/dev/nvidia*': No such file or directory

$ cat /proc/driver/nvidia/version
cat: /proc/driver/nvidia/version: No such file or directory

$ nvidia-smi --query-gpu=name,driver_version --format=csv,noheader
NVIDIA GeForce RTX 2060 SUPER, 621.14

$ ls -l /dev/dxg
crw-rw-rw- 1 root root 10, 258 ... /dev/dxg

$ ls -l /dev/uinput
ls: cannot access '/dev/uinput': No such file or directory

$ ls -l /dev/snd
ls: cannot access '/dev/snd': No such file or directory

$ command -v Hyprland; command -v waydroid; command -v lxc-info
(no output — all absent)
```

## 6. Document Mirror Verification

All ten M3.6 documents were copied from
`/mnt/h/LinuxOSbykrlmrk/android/` to `/home/workspace/android/` and compared
with `sha256sum`; hashes match byte-for-byte.

```text
63e47573a062a72ba2eb8dda33fe54db5377c4fe450b0c6440f52fb9856bba92  MAI_M3_6_PHASE0_BASELINE_AUDIT.md
fc9cd22217e8181c6514e5e35e8ebfe7c8a92e91df97dc007ad01b16c8506ef7  MAI_M3_6_PHASE1_ROOT_CAUSE_FIXES.md
f061e53e4aedda269581074cc25fc45511ad2d736be908b32d001665f77915e4  MAI_M3_6_PHASE2_WAYLAND_IMPLEMENTATION.md
683fd3e08ba5f733e424c59f781132bc96fc0b2acef4a88c4119ec4e1fd99dd3  MAI_M3_6_PHASE3_DMABUF_IMPLEMENTATION.md
9d55b167368a84a40a1f0f1394e388e310142a2879be3cde07f0c15aec656f34  MAI_M3_6_PHASE4_ANDROID_BUFFER_BRIDGE.md
e6dee80fd437a2bb91a8b13875a112acc66b471a62c4b79b4facfb3a85e2d3ca  MAI_M3_6_PHASE5_NVIDIA_COMPATIBILITY.md
6c0d65debb5e5fd8a57f4d907e265e0e805c00d329713814a6e22401bd83a7fa  MAI_M3_6_PHASE6_INTEGRATION_REPORT.md
c2892b1f9bfb323777598768cb065cf0a7c5106f3beed9ab58eecf0acb961cfe  MAI_M3_6_PHASE7_TEST_REPORT.md
7ba8fc51384b158c32d2c7349a6d87d6fb310ff1247b19224aeb327cca258313  MAI_M3_6_PHASE8_PERFORMANCE_REPORT.md
717cfbc018c9b563f06f45c33450e1cf57dea9edc4f0eda4f6b908c0e5dbbfc8  MAI_M3_6_FINAL_REPORT.md
```

This log itself is copied to both trees and verified with `cmp`.

## 7. Not Performed (Blocked)

| Item | Reason |
|------|--------|
| Hyprland interaction | Hyprland not installed |
| DMA-BUF import/attach/commit | WSLg Weston lacks `zwp_linux_dmabuf_v1` |
| On-screen frame / screenshot | no buffer path |
| Waydroid acquisition | no container; no host-visible AHardwareBuffer fd |
| Agent/listener end-to-end | agent and listener not implemented |
| NVIDIA DMA-BUF | render node is `faux_driver` |
| GPU/VRAM/frame latency | no hardware presentation |
| Zero-copy proof | no live import |
| `/dev/uinput` input tests | device absent (tests skip) |
| `/dev/snd` audio tests | device absent |

## 8. Conclusion

All environment-testable checks pass: build, 124 workspace tests, 0 clippy
errors, live Wayland discovery/surface lifecycle, and CPU microbenchmarks.

Hardware acceptance criteria are **not met**. Final status:
**PARTIALLY IMPLEMENTED — NOT HARDWARE VALIDATED**.
