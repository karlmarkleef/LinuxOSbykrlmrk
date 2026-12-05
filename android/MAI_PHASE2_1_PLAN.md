# MAI Phase 2.1 — Workspace Stabilization Plan

## 1. Initial Audit Results

### Current Workspace State (as of actual cargo check on Linux)

**Compiling (7/11):**
- ✅ mai-core
- ✅ mai-window-bridge
- ✅ mai-input-bridge
- ✅ mai-clipboard-bridge
- ✅ mai-graphics-bridge
- ✅ mai-package-manager
- ✅ mark-apk-inspector (apk-installer)

**Not Compiling (4/11):**
| Crate | Errors | Key Issues |
|-------|--------|------------|
| mai-audio-bridge | 46 | Unresolved imports (AudioPolicy, AudioFlinger, etc.), missing Serialize/Deserialize derives, PipeWire API mismatches (connect_rc, NonNull thread safety), missing AudioStream::clone, Send bounds on futures |
| mai-notification-bridge | 3 | Conflicting Default impl for NotificationFlags, borrow checker error on self.connection, type mismatch |
| mai-security-manager | 24 | Copy trait on non-Copy types, mismatched types, Result<(), SecurityError> not a future, missing methods (get_context_for_app, get_app_capabilities, get_permissions, get_sandbox_info), CapSet::empty() not CapSet::new(), duplicate remove_filter |
| mai-android-platform | 26 | Missing methods (ensure_base_image, start_lxc_container, stop_lxc_container), missing config fields (ports, options, dns_servers, gateway, ipv6 fields), missing struct fields (finished_at, started_at), duplicate save_image_metadata/load_image_metadata, trait bound issues |

**Regression Analysis:**
The previous report claimed 8/11 crates compiling, but actual compilation on Linux shows 7/11. The discrepancy is because:
1. The previous report included non-workspace crates (installer-gui, mark-welcome) in the count
2. mai-graphics-bridge and mai-package-manager actually compile now (issues were already fixed)
3. The 4 failing crates have real compilation errors that need fixing

## 2. Repair Priority Order

Based on error count and dependency graph:

### Phase 1: Quick Fixes (low error count)
1. **mai-notification-bridge** (3 errors) - Simple fixes
2. **mai-security-manager** (24 errors) - Foundation crate, required by android-platform

### Phase 2: Moderate Fixes
3. **mai-android-platform** (26 errors) - Depends on mai-security-manager

### Phase 3: Complex Fixes
4. **mai-audio-bridge** (46 errors) - PipeWire API and thread safety issues

## 3. Repair Plan Per Crate

### 3.1 mai-notification-bridge (Priority 1 - 3 errors)
**Errors:**
- Conflicting `Default` implementations for `NotificationFlags`
- Cannot borrow `self.connection` as mutable behind `&` reference
- Type mismatch

**Repairs:**
1. Remove duplicate `Default` impl
2. Fix borrow - use interior mutability (`RefCell`/`Mutex`) for connection
3. Fix type mismatch

### 3.2 mai-security-manager (Priority 2 - 24 errors)
**Errors:**
- `Copy` trait on non-Copy types
- Mismatched types in async methods
- `Result<(), SecurityError>` not a future (async trait bounds)
- Missing methods: `get_context_for_app`, `get_app_capabilities`, `get_permissions`, `get_sandbox_info`, `get_filter_for_app`
- `CapSet::empty()` - wrong method name (should be `CapabilitySet::new()`)
- Duplicate `remove_filter` definitions
- Borrow of moved value

**Repairs:**
1. Remove invalid `Copy` derives
2. Fix type mismatches - ensure return types match (wrap in `async` where needed)
3. Implement missing methods on managers
4. Fix CapSet usage - use correct API from caps crate (`CapabilitySet`)
5. Remove duplicate `remove_filter` (rename one)
6. Fix async trait bounds - ensure proper async fn signatures
6. Fix borrow/move issues

### 3.3 mai-android-platform (Priority 3 - 26 errors)
**Errors:**
- Missing methods: `ensure_base_image`, `start_lxc_container`, `stop_lxc_container`
- Missing config fields: `ports`, `options`, `dns_servers`, `gateway`, `ipv6` fields
- Missing struct fields: `finished_at`, `started_at`
- Duplicate functions: `save_image_metadata`, `load_image_metadata`
- Trait bound issues

**Repairs:**
1. Implement missing `ContainerManager` methods
2. Add missing config fields to `AndroidPlatformConfig`, `StorageConfig`, `BridgeConfig`, `NetworkConfig`
3. Add missing fields to `ContainerInstance`
4. Remove duplicate functions
5. Fix trait bounds

### 3.4 mai-audio-bridge (Priority 4 - 46 errors)
**Errors:**
- Unresolved imports (`AudioPolicy`, `AudioFlinger`, etc. in `android_audio.rs`)
- Missing `Serialize`/`Deserialize` derives
- PipeWire API mismatches (`connect_rc` doesn't exist, `NonNull` thread safety)
- `AudioStream` missing `Clone`
- Future `Send` bounds

**Repairs:**
1. Fix imports in `android_audio.rs` - remove or fix unresolved imports
2. Add `Serialize`/`Deserialize` derives where needed
3. Fix PipeWire API - use correct methods (`connect` instead of `connect_rc`, etc.)
4. Add `Clone` to `AudioStream`
5. Fix `Send` bounds on futures - wrap non-Send types or use proper async types

## 4. Execution Order

1. **mai-notification-bridge** - Fix first (only 3 errors)
2. **mai-security-manager** - Fix foundation crate
3. **mai-android-platform** - Depends on security-manager
4. **mai-audio-bridge** - Fix PipeWire API and thread safety

## 5. Validation Steps

After each crate repair:
```bash
cargo check -p <crate-name>
cargo test -p <crate-name>  # if tests exist
```

After all repairs:
```bash
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## 6. Success Criteria

- All 11 crates compile without errors
- No duplicate definitions
- No unsafe code without justification
- No fake implementations
- Security operations properly fail/return errors
- Real implementations where claimed