# MAI Physical-Hardware Validation Runbook (`0.0.3_dev`)

This runbook defines the mandatory physical-hardware verification procedure on a real bare-metal Mark Linux x86_64 machine (e.g., Desktop ISO live USB or installed system). **None of these gates may be claimed PASS from mocks, WSL2, or TCG VMs.**

Every diagnostic CLI listed below ships inside the Mark Linux desktop ISO under `/usr/local/bin/` and `/usr/share/marklinux/testing/`.

---

## Gate 1 — Hardware, Binder, CPU ISA & Waydroid Preconditions (`mai-hardware-check`)

Run first in read-only mode after booting Mark Linux and logging into Hyprland:

```bash
mai-hardware-check --json-out ~/mai-hw-check.json
```

Verify ALL items before testing Android apps:
1. `checks.binderfs_mounted` & `checks.binder_nodes`: `/dev/binderfs/anbox-binder`, `/dev/binderfs/anbox-hwbinder`, `/dev/binderfs/anbox-vndbinder` (symlinked at `/dev/anbox-*`) exist on `linux-zen` with `mark-binderfs.service` active and single `/dev/binderfs` mount (`mark-waydroid-configure --probe-json` -> `binderfs.single_mount_ok: true`). Also check `lxc-checkconfig` and kernel config (`/proc/config.gz` `BINDER`/`ANDROID`).
2. `checks.cpu_isa_flags.arm_bridge_isa_ready`: `true` (`ssse3`, `sse4_2`, `popcnt` present — required if running Google `libndk_translation`).
3. `checks.binfmt_misc`: mounted; `arm_registered` / `arm64_registered` only true after installing an external bridge.
4. `checks.dri_nodes` & `checks.nvidia_gpu`: `/dev/dri/renderD*` present and Wayland compositor active (`nvidia-open-dkms` or Mesa; `mark-waydroid-configure --probe-json`).
5. `checks.bluetooth_adapters`: real controller present in `/sys/class/bluetooth/hci*`.

Initialize Waydroid (if first boot) and confirm Android boot:

```bash
sudo systemctl enable --now waydroid-container.service
sudo waydroid init
waydroid session start &
waydroid status
mai-package-service diagnostics
```

Record raw outputs cleanly without mutating state using the collector helper (from repo or copied script):

```bash
bash scripts/testing/collect_mai_hardware_diagnostics.sh --out-dir ~/mai-hw-evidence
```

---

## Gate 2 — Waydroid Networking & Persistence Across Restarts / Reboots

### 2.1 Live Diagnostic (`mai-network-test` & `mark-waydroid-net-check`)

```bash
sudo mai-network-test --json-out ~/mai-net-initial.json
```

Confirm ALL layers report `PASS`:
- `host_default_route`
- `ipv4_forwarding` (`net.ipv4.ip_forward=1`)
- `waydroid_bridge` + `waydroid_bridge_veth`
- `networkmanager_unmanaged_cfg` + `networkmanager_live_status` (`unmanaged`)
- `systemd_persistence` (`mark-waydroid-net.service enabled`)
- `dnsmasq_process` + `dnsmasq_sockets` (UDP/TCP `:53` and UDP `:67` listening on `waydroid0` gateway)
- `nat_and_forward` (`inet marklinux_waydroid`)
- `firewall_coexistence` (no blocked `inet filter` / `DOCKER-USER` / `ufw` / `firewalld` drop policy)
- `guest_eth0_ip`, `guest_default_route`, `guest_gateway_ping`, `guest_external_ipv4`, `guest_dns`

If initial setup is needed:

```bash
sudo mai-network-test --apply --yes --reconcile-guest --json-out ~/mai-net-applied.json
```

### 2.2 Restart, Sleep/Resume, Uplink Switch & Reboot Persistence

1. **Container restart**:
   ```bash
   sudo systemctl restart waydroid-container.service
   waydroid session start &
   sleep 8
   sudo mark-waydroid-net-check --json-out ~/mai-net-after-restart.json
   ```
2. **Uplink switch (e.g., Wi-Fi -> Ethernet / VPN connect/disconnect)**:
   Confirm `guest_external_ipv4` and `guest_dns` stay `PASS` without re-running `mark-waydroid-net-setup`.
3. **Full OS reboot**:
   Reboot the physical machine, start Waydroid session, and verify immediately without manual repair:
   ```bash
   sudo mark-waydroid-net-check --json-out ~/mai-net-after-reboot.json
   ```

---

## Gate 3 — Physical Bluetooth (Classic, BLE, GATT, Audio & `SO_PEERCRED` IPC)

### 3.1 Controller, BlueZ D-Bus & Bridge Health

```bash
mai-bluetooth-test
mai-bluetooth-bridge --status
```

Confirm `overall_status == "PASS"`, `dbus_bluez_owned == true`, `adapter_powered == true`.

### 3.2 Discovery, GATT, Pairing, Connection & Audio Verification

1. **Classic / BLE discovery**:
   ```bash
   mai-bluetooth-bridge --discover --transport auto --timeout-secs 6
   mai-bluetooth-bridge --discover --transport le --timeout-secs 6
   ```
2. **BLE GATT inspection** (replace `<BLE_MAC>`):
   ```bash
   mai-bluetooth-bridge --gatt <BLE_MAC>
   ```
3. **Unix socket `SO_PEERCRED` IPC test**:
   In terminal 1:
   ```bash
   mai-bluetooth-bridge --unix-socket "$XDG_RUNTIME_DIR/mai-bt-test.sock" --max-connections 2
   ```
   Verify `stat -c '%a %u' "$XDG_RUNTIME_DIR/mai-bt-test.sock"` is `600` owned by current user, and verify both authorized IPC calls and UID mismatch rejection.
4. **Audio headset / A2DP / HFP & Android visibility**:
   Pair and connect a physical Bluetooth headset via `bluetoothctl` (`pair <MAC>`, `connect <MAC>`), confirm PipeWire audio sink (`pactl list short sinks`), play audio from host and from Android media inside Waydroid, and verify `mai-bluetooth-bridge --list-bonded` reflects state consistently.

---

## Gate 4 — Teto ARM64-Only Native Bridge, Multitasking & 30-Minute Stability Matrix

> **POLICY UPDATE (2026-12-28):** MAI 0.0.3_dev enforces a strict **Teto-only ARM64 policy**: `x86_64` APKs run natively, `arm64-v8a` APKs run through **Teto** (`libberberis_arm64.so`, Apache-2.0), and `armeabi-v7a` (ARM32-only) APKs are **unsupported** (rejected pre-install with `UnsupportedArchitecture`). Mark Linux **never** bundles or selects proprietary `libndk_translation` or `libhoudini` binaries.

1. **Inspect pinned Teto plan & status**:
   ```bash
   mark-arm-bridge plan --backend teto
   mark-arm-bridge status --json
   ```
2. **Install verified Teto ARM64 bridge on Android 13** (explicit user action, pinned SHA-256):
   ```bash
   sudo mark-arm-bridge install-from-zip --yes --backend teto --android-version 13 --zip /path/to/teto-a13-v1.0.0.zip
   sudo systemctl restart waydroid-container.service
   ```
3. **Confirm Teto Native Bridge & ABI properties**:
   ```bash
   mark-arm-bridge status --json
   mai-package-service diagnostics
   waydroid shell -- getprop ro.dalvik.vm.native.bridge
   waydroid shell -- getprop ro.berberis.flags
   waydroid shell -- getprop ro.product.cpu.abilist
   ```
   Verify `libberberis_arm64.so`, `android-mmap-noreserve`, `x86_64,arm64-v8a,x86` (no `armeabi-v7a`), and confirm installing an ARM32-only APK fails cleanly with `UnsupportedArchitecture`.
4. **Validate Real Android 13 Multi-Window & Resize (Zero Session Restart)**:
   - Confirm `persist.waydroid.multi_windows=true` and broker `multi_window_enable` / `task_list` (`dumpsys activity activities`).
   - Launch >=2 independent Android apps (e.g., native `x86_64` + ARM64/Teto). Record container PID, `zygote64` PID, `surfaceflinger` PID, and both app PIDs.
   - Drag-resize App A rapidly, snap Left/Right, minimize/restore, focus switch, close App A while App B remains active. Confirm App B bounds and Android Display `wm size` stay unchanged and **0 session/container restarts** occur.
5. **Run 30-Minute Stability & Soak Validation**:
   ```bash
   mai-arm-test \
     --arm64-package <com.example.arm64app> \
     --soak-seconds 1800 \
     --allow-container-restart \
     --json-out ~/mai-arm64-stability.json \
     --text-out ~/mai-arm64-stability.txt
   ```
   Inspect `arm64_report`, `logcat` (`Fatal signal`, `ANR in`, `FATAL EXCEPTION`), `/data/tombstones`, `dumpsys meminfo` PSS growth, RTX 2060 SUPER EGL/GLES rendering, audio, input, and networking.
