# SWAP MONITORING — Mark Linux 0.0.3_dev Build 021226_11911

**Project**: Mark Linux  
**Version**: 0.0.3_dev  
**Build ID**: 021226_11911  
**Milestone**: 4.3 — Hybrid Swap Engine  
**Status**: COMPLETE / VERIFIED

---

## Overview

Read-only memory pressure and swap health monitoring using standard Linux interfaces.

---

## Data Sources

| Source | Information |
|--------|-------------|
| `/proc/meminfo` | MemTotal, MemAvailable, SwapTotal, SwapFree |
| `/proc/swaps` | Active swap devices, sizes, usage, priorities |
| `/sys/block/zram0/*` | ZRAM stats (compression, usage, algorithm) |
| PSI (`/proc/pressure/*`) | Memory pressure stall information |

---

## Monitoring API

```rust
pub fn get_swap_status() -> Result<SwapRuntimeStatus, SwapError>
```

**Returns**: Real-time snapshot of swap subsystem.

---

## SwapRuntimeStatus

```rust
SwapRuntimeStatus {
    zram: Option<ZramStatus>,
    disk_swap: Option<DiskSwapStatus>,
    total_swap_bytes: u64,
    used_swap_bytes: u64,
    free_swap_bytes: u64,
    memory_pressure: MemoryPressure,
    health: SwapHealth,
    checked_at: DateTime<Utc>,
}
```

---

## ZramStatus

```rust
ZramStatus {
    device: String,                    // "/dev/zram0"
    capacity_bytes: u64,               // Logical capacity (e.g., 4 GiB)
    used_bytes: u64,                   // Compressed data size
    compression_algorithm: String,     // "zstd", "lz4", etc.
    priority: i32,                     // 100
    compr_data_size: u64,              // Compressed size on device
    orig_data_size: u64,               // Uncompressed data size
    mem_used_total: u64,               // Physical RAM used for ZRAM
    mem_limit: u64,                    // Memory limit (0 = unlimited)
    max_comp_streams: u32,             // 0 = auto
}
```

**Compression ratio**: `orig_data_size / compr_data_size` (typically 2-4x)

---

## DiskSwapStatus

```rust
DiskSwapStatus {
    device: String,              // "/dev/mark-vg/lv-swap"
    size_bytes: u64,             // Total swap size
    used_bytes: u64,             // Current usage
    priority: i32,               // 50
    uuid: Option<String>,        // From blkid
}
```

---

## MemoryPressure

```rust
enum MemoryPressure {
    Low,      // MemAvailable > 50%
    Moderate, // 20% < MemAvailable ≤ 50%
    High,     // 10% < MemAvailable ≤ 20%
    Critical, // MemAvailable ≤ 10%
}
```

Calculated from `/proc/meminfo`:
- `MemTotal` and `MemAvailable`
- `pressure = (MemAvailable * 100) / MemTotal`

---

## SwapHealth

```rust
enum SwapHealth {
    Healthy,   // Both ZRAM and disk swap active
    Degraded,  // One component missing
    Critical,  // No swap available
}
```

**Logic**:
- `Healthy` — `zram.is_some() && disk_swap.is_some()`
- `Degraded` — `zram.is_some() != disk_swap.is_some()`
- `Critical` — Both `None`

---

## Monitoring Implementation

```rust
pub fn get_swap_status() -> Result<SwapRuntimeStatus, SwapError>
```

**Read-only** — never modifies system state.

**Steps**:
1. Read `/proc/swaps` for all active swap devices
2. Parse ZRAM stats from `/sys/block/zram0/*`
3. Parse disk swap from `/proc/swaps` (match `/dev/mark-vg/`)
4. Read `/proc/meminfo` for MemTotal/MemAvailable
5. Calculate pressure and health
6. Return structured status

---

## Memory Pressure Levels

| Level | MemAvailable | Action |
|-------|--------------|--------|
| Low | > 50% | Normal operation |
| Moderate | 20–50% | Monitor, consider prefetch |
| High | 10–20% | Reduce cache, warn |
| Critical | ≤ 10% | Emergency, OOM risk |

---

## PSI (Pressure Stall Information)

**Path**: `/proc/pressure/memory`

**Metrics** (if kernel supports PSI):
- `some` — At least some tasks stalled
- `full` — All non-idle tasks stalled
- `avg10`, `avg60`, `avg300` — 10s, 60s, 300s averages

**Usage**: Future adaptive policies (not yet implemented)

---

## Usage Example

```rust
let status = mark_swap::get_swap_status()?;

println!("Total swap: {} GiB", status.total_swap_bytes as f64 / (1024.0^3));
println!("Used swap: {} GiB", status.used_swap_bytes as f64 / (1024.0^3));
println!("Free swap: {} GiB", status.free_swap_bytes as f64 / (1024.0^3));
println!("Pressure: {:?}", status.memory_pressure);
println!("Health: {:?}", status.health);

if let Some(zram) = status.zram {
    println!("ZRAM: {} / {} GiB (ratio: {:.1}x)",
        zram.used_bytes as f64 / (1024.0^3),
        zram.capacity_bytes as f64 / (1024.0^3),
        zram.orig_data_size as f64 / zram.compr_data_size as f64);
}
```

---

## Lightweight Design

- **No daemon** — on-demand function call
- **No polling** — caller controls frequency
- **No memory allocation** — reads sysfs/procfs directly
- **Bounded time** — sysfs reads are fast
- **No swap activation/deactivation** — read-only

---

## Future Adaptive Policy (Not Implemented)

Potential future extensions:
- Auto-increase ZRAM priority under pressure
- Preemptive swap-in on memory pressure rise
- Dynamic ZRAM capacity adjustment (requires zram-generator reload)
- Integration with LARRS (Milestone 7)

---

## Testing

Verified by `mark-swap` tests:
- `memory_pressure_calculation` — Pressure level calculation
- `swap_health_from_status` — Health state logic
- `get_swap_status()` integration test (mocked sysfs)

---

## Verification Commands

```bash
# Manual status check
cat /proc/meminfo | grep -E 'MemTotal|MemAvailable|SwapTotal|SwapFree'
cat /proc/swaps
cat /sys/block/zram0/disksize
cat /sys/block/zram0/compr_data_size
cat /sys/block/zram0/orig_data_size
cat /sys/block/zram0/mem_used_total

# PSI (if available)
cat /proc/pressure/memory
```