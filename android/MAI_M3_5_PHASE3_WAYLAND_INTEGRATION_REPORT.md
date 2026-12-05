# MAI M3.5 — Phase 3: Live Wayland Protocol Integration Report

**Date:** 2026-11-19  
**Milestone:** M3.5 — Native Linux Hardware Presentation Validation  
**Phase:** 3 — Live Wayland Protocol Integration  
**Component:** `mai-graphics-bridge`, Wayland client stack  

---

## 1. Objective

Extend the existing M3.4 Wayland connection foundation into a live Wayland
protocol integration layer:

1. Real Wayland connection.
2. Registry discovery and global binding.
3. DMA-BUF capability detection from real compositor globals.
4. Real `wl_surface` creation.
5. DMA-BUF buffer attach / damage / commit / teardown.

## 2. Current State (audited in Phase 0)

| Requirement | M3.4 State | M3.5 Phase 0 Audit Finding |
|-------------|-----------|---------------------------|
| Real connection (`connect_to_env`) | DONE (M3.4 Phase 3) | ✅ REAL / NOT VERIFIED at runtime |
| Connection retained in bridge | DONE | ✅ PARTIALLY (consumption gap) |
| Event dispatch / error handling | NOT DONE | ❌ NOT IMPLEMENTED |
| Flush handling | NOT VERIFIED | ⚠ NOT VERIFIED |
| Registry discovery (`get_registry` + globals) | NOT DONE | ❌ NOT IMPLEMENTED |
| Global binding (`wl_compositor`, `zwp_linux_dmabuf_v1`) | NOT DONE | ❌ NOT IMPLEMENTED |
| Capability detection from globals | PLACEHOLDER | ❌ PLACEHOLDER (hardcoded false/0) |
| `wl_surface` creation | NOT DONE (surface passed in by value) | ❌ NOT IMPLEMENTED |
| Damage → attach → commit | DONE (M3.3 Phase 3) | ✅ REAL / TESTED |
| Surface teardown | PARTIAL (Drop concern) | ⚠ PARTIALLY (Drop field-release defect) |

## 3. Verified Wayland Client API Surface (wayland-client 0.30, generated)

From the generated client bindings inspected during M3.4 Phase 3:

- `wayland_client::Connection::connect_to_env()` ✅
- Generated registry API: `get_registry`, `WlRegistry::bind`, `Global { name, interface, version }`, `GlobalRemove` ✅
- Generated compositor API: `WlCompositor::create_surface` ✅
- Generated DMABUF API: `ZwpLinuxDmabufV1::create_params`, `add`, `create_immed` ✅
- Generated surface API: `attach`, `commit`, `damage`, `destroy` ✅

**Conclusion:** The protocol operations required by MAI are available through the
existing workspace dependencies; no new protocol crate is required.

## 4. Implementation Status

**Not yet performed in M3.5 Phase 3.**

The following must be implemented before live validation:

1. Event source / dispatch integration on the Wayland connection.
2. Registry roundtrip + global collection + binding.
3. `GraphicsCapabilities` population from real globals.
4. `wl_surface` creation via `wl_compositor` global.
5. Frame commit pipeline using acquired `ZwpLinuxDmabufV1`.
6. Error and teardown handling.

## 5. Blockers

- No Wayland compositor is running in the current environment (WSL2, Phase 1 audit).
- Therefore: no live registry events, no capability discovery, no surface creation,
  no DMA-BUF import can be validated at runtime in this environment.

## 6. Phase 3 Conclusion

- Protocol-level groundwork: PARTIALLY REAL.
- Live integration code: NOT IMPLEMENTED.
- Implementation must wait for a real compositor connection (native Linux Hyprland).

## 7. Next Phase

Proceed to **Phase 4 — NVIDIA Graphics Compatibility**
(`MAI_M3_5_PHASE4_NVIDIA_COMPATIBILITY_REPORT.md`).
