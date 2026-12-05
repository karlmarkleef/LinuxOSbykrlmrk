# MAI M3.5 — Phase 1: Native Linux Environment Audit

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 1 — Native Linux Environment Audit  
**Component:** MAI hardware presentation target  

---

## 1. Audit Objective

Determine whether MAI M3.5 can execute native Linux hardware validation in the
current environment, and produce an accurate environment classification.

## 2. Fresh Diagnostic Results (2026-11-19, WSL2)

All commands executed under `wsl -d MarkLinuxArchBuild`.

### 2.1 OS / Kernel

```
uname -a
Linux DESKTOP-VK88JP7 6.18.54.1-microsoft-standard-WSL2 #1 SMP PREEMPT_DYNAMIC
... x86_64 GNU/Linux

cat /etc/os-release
NAME="Arch Linux"
PRETTY_NAME="Arch Linux"
ID=arch
BUILD_ID=rolling
IMAGE_ID=arch
IMAGE_VERSION=2026.11.01
```

**Classification: WSL2 (Linux subsystem on Windows 11), NOT native Linux.**
Kernel: `6.18.54.1-microsoft-standard-WSL2` (Microsoft WSL2 kernel).

### 2.2 CPU

```
lscpu
CPU(s): 12
On-line CPU(s): 0-11
Vendor ID: AuthenticAMD
Model name: AMD Ryzen 5 5600X 6-Core Processor
Thread(s) per core: 2
Core(s) per socket: 6
Socket(s): 1
Hypervisor vendor: Microsoft
Virtualization type: full
```

**Note:** The physical CPU is an AMD Ryzen 5 5600X, but it is currently exposed and
running under Microsoft hypervisor (WSL2 virtualization). Target CPU for native
deployment remains: AMD Ryzen 5 5600X.

### 2.3 Memory

```
free -h
Mem: 15Gi total, 540Mi used, 15Gi free, 355Mi buff/cache, 15Gi available
Swap: 5.0Gi
```

### 2.4 GPU / NVIDIA

```
lspci -nnk | grep -i "3D\|Display"
3906:00:00.0 3D controller [0302]: Microsoft Corporation Basic Render Driver [1414:008e]
    Kernel driver in use: dxgkrnl
    Kernel modules: dxgkrnl

nvidia-smi
GPU 0: NVIDIA GeForce RTX 2060 ... On, BusId 00000000:08:00.0, Memory-Usage 8192MiB / 8192MiB
KMD Version: 621.14, CUDA UMD Version: 13.5
```

```
ls -l /dev/dri
crw------- 1 root root 226, 0 ... card0
crw------- 1 root root 226, 128 ... renderD128
```

**Classification: GPU AVAILABLE but VIRTUALIZED (WSL2 NVIDIA paravirtualized driver
stack); DRM render node present.**

### 2.5 Wayland / session

```
echo $XDG_SESSION_TYPE   → (empty)
echo $WAYLAND_DISPLAY    → wayland-0
echo $XDG_RUNTIME_DIR     → /mnt/wslg/runtime-dir
echo $DISPLAY             → :0
ls /mnt/wslg/runtime-dir
wayland-0 (socket), wayland-0.lock, pulse/
```

**Classification: Wayland socket infrastructure PARTIAL/available, but NO running
compositor session (Hyprland absent, no listener).**

### 2.6 Android runtime

```
which waydroid lxc lxc-attach adb am
→ not found
```

**Classification: UNAVAILABLE.**

### 2.7 Audio / input / PipeWire

```
pgrep pipewire → none
ls /dev/snd → absent
ls /dev/uinput → absent
```

**Classification: UNAVAILABLE.**

### 2.8 Toolchain

```
cargo 1.99.1 (5f94df478 2026-08-27)
rustc 1.99.1 (58cf8f9c3 2026-10-13)
```

---

## 3. Environment Classification Summary

| Capability | Classification | Evidence |
|-----------|----------------|----------|
| OS | WSL2 (Arch Linux) | `uname`, `/etc/os-release`, kernel string |
| Native Linux | ❌ NO | WSL2 kernel / Microsoft image |
| GPU (NVIDIA RTX 2060 Super) | ⚠ AVAILABLE (virtualized) | `nvidia-smi`, `/dev/dri`, dxgkrnl |
| DRM render node | ✅ PRESENT | `/dev/dri/renderD128` |
| Wayland display | ⚠ SOCKET ONLY, NO COMPOSITOR | `WAYLAND_DISPLAY=wayland-0`, no listener |
| Hyprland | ❌ UNAVAILABLE | binary absent, no process |
| Waydroid / Android | ❌ UNAVAILABLE | binaries absent |
| PipeWire / ALSA / uinput | ❌ UNAVAILABLE | absent |
| Rust toolchain | ✅ AVAILABLE | Rust 1.99.1 |

## 4. Phase 1 Conclusion

**Environment is WSL2 — hardware validation for M3.5 Phase 6 MUST NOT be performed here.**

The only AMD CPU and NVIDIA GPU present are running virtualized; no native Linux
session, compositor, or Android container exists.

**Proceed with Phase 2 (native deployment preparation) and subsequent safe
preparation work; hold hardware validation until native hardware is available.**

---

## 5. Next Phase

Proceed to **Phase 2 — Native Linux Deployment Preparation**
(`MAI_M3_5_PHASE2_DEPLOYMENT_GUIDE.md`).
