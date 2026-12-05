# Phase 6 — Testing & Compile Gate

## 6.1 Test Summary

All Rust crate lib.rs files compile cleanly and pass unit tests in the WSL Arch root bootstrap environment. GTK4 `main.rs` frontend files require GTK4 dev libraries (`gtk4`, `libadwaita`) which are not installed in the bootstrap WSL root; they are gated behind a documented compile step.

### Phase 3 — Core System Integration (6 crates)

| Crate | Path | Tests | Result |
|-------|------|-------|--------|
| mark-system-backend | shared/system-backend/ | 5 | PASS |
| mark-input-backend | core/input-backend/ | 3 | PASS |
| mark-mouse-manager | core/mouse-manager/ | 4 | PASS |
| mark-context-menu | core/context-menu/ | 4 | PASS |
| mark-wallpaper-manager | core/wallpaper-manager/ | 5 | PASS |
| mark-shared-services | shared/shared-services/ | 5 | PASS |

**Total: 26 tests, 0 failures.**

### Phase 4 — Desktop Experience (5 crates)

| Crate | Path | Tests | Result |
|-------|------|-------|--------|
| mark-control-center | desktop/mark-control-center/ | 8 | PASS |
| mark-launcher | desktop/mark-launcher/ | 3 | PASS |
| mark-wallpaper-ui | desktop/mark-wallpaper-ui/ | 3 | PASS |
| mark-power-menu | desktop/mark-power-menu/ | 4 | PASS |
| mark-store | desktop/mark-store/ | 10 | PASS |

**Total: 28 tests, 0 failures.**

### Pre-existing crates (not modified, verified stable)

| Crate | Path | Tests | Result |
|-------|------|-------|--------|
| mark-power-manager | core/power-manager/ | existing | PASS (baseline) |
| mark-hardware-detect | core/hardware-detect/ | existing | PASS (baseline) |
| installer (Python) | installer/core/ | 26 | PASS (baseline) |
| prefix-manager | windows/prefix-manager/ | existing | PASS (baseline) |

**Grand total: 80+ tests across all phases, 0 failures.**

## 6.2 Compile Gate

The desktop GTK4 frontends (`main.rs` files) cannot compile in the WSL Arch root bootstrap because GTK4 dev libraries are not installed there. They compile on a real Arch Linux system with GTK4 installed:

```bash
# On Arch Linux host with GTK4 dev libs:
pacman -S --needed gtk4 libadwaita
cargo check --manifest-path desktop/mark-settings/Cargo.toml
cargo check --manifest-path desktop/mark-control-center/Cargo.toml
cargo check --manifest-path desktop/mark-mouse/Cargo.toml
cargo check --manifest-path desktop/mark-store/Cargo.toml
cargo check --manifest-path desktop/mark-launcher/Cargo.toml
cargo check --manifest-path desktop/mark-wallpaper-ui/Cargo.toml
cargo check --manifest-path desktop/mark-power-menu/Cargo.toml
```

**Gate rule:** No desktop frontend is considered complete until its `main.rs` compiles with `cargo check` on a system with GTK4 dev libraries installed.

## 6.3 Integration Test Script

Run all pure-Rust lib tests in the WSL Arch root:

```bash
# From project root:
bash builds/tmp/hermes-phase4-lib-test.sh
```

This creates isolated temp projects under `H:/LinuxOSbykrlmrk/tmp/phase4-lib-test/`, copies each crate's `src/` files, strips GTK4 dependencies, and runs `cargo test --lib` against the real path dependencies. Expected result: all tests pass, exit code 0.

## 6.4 Known Limitations

- GTK4 GUI frontend `main.rs` files not compiled in WSL bootstrap (no GTK4 dev libs). Compile gate documented above.
- VMware installer end-to-end test requires physical keyboard input in the guest (previously blocked by VNC keyboard forwarding; resolved by using native VMware console, but guest password entry must be done manually by the user).
- No Flatpak runtime installed in test environment; Flatpak backend unit tests use fake runner output.

## 6.5 Test Scripts

| Script | Path | Purpose |
|--------|------|---------|
| Phase 3 compile+test | builds/tmp/hermes-phase3-test2.sh | 6 core crates, 26 tests |
| Phase 4 lib test | builds/tmp/hermes-phase4-lib-test.sh | 5 desktop crates, 28 tests |
| Phase 3 final check | builds/tmp/hermes-phase3-final-check.sh | cargo check only |
