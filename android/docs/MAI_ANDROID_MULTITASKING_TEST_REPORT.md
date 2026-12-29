# MAI — Android Multitasking Test Report

**Date:** 2026-12-28  
**Execution Environment:** WSL2 Linux `6.18.54.1-microsoft-standard-WSL2` (`x86_64`, AMD Ryzen 5 5600X), `BINDERFS=NO`, `KVM=NO`, `WAYDROID=NO`.

---

## 1. Multi-Window Acceptance Matrix (12 Scenarios)

| # | Scenario | Automated Mocked Rust/Python Test | Real Bare-Metal Waydroid + Hyprland GUI |
| :--- | :--- | :--- | :--- |
| 1 | One Android application window | **PASS** (`multi_window_12_scenario_acceptance_matrix`) | **NOT TESTED** (no `/dev/binderfs` / GUI in WSL2) |
| 2 | Two independent applications simultaneously | **PASS** (`task_id=101`, `102`) | **NOT TESTED** |
| 3 | Three independent applications simultaneously | **PASS** (`task_id=101`, `102`, `103`) | **NOT TESTED** |
| 4 | Switching focus & Z-order | **PASS** (`focus_window` + `overview()` Z-order) | **NOT TESTED** |
| 5 | Minimizing and restoring | **PASS** (`minimize_window` -> `restore_window`) | **NOT TESTED** |
| 6 | Maximizing and restoring | **PASS** (`maximize_window` -> `restore_window`) | **NOT TESTED** |
| 7 | Resizing each application independently (incl. Compat aspect-ratio) | **PASS** (even-aligned `1000x700` & `9:16` letterbox `540x960`) | **NOT TESTED** |
| 8 | Snapping two applications side by side | **PASS** (`LeftHalf` `0..960`, `RightHalf` `960..1920`) | **NOT TESTED** |
| 9 | Closing one application while others remain active | **PASS** (closed `103`; `101`, `102` active) | **NOT TESTED** |
| 10 | Launching another app from Launcher while others run | **PASS** (`task_id=104` added alongside `101`, `102`) | **NOT TESTED** |
| 11 | Android session persistence during window operations | **PASS** (`session_restarts == 0`, `session_id` unchanged) | **NOT TESTED** |
| 12 | Application state & input coordinate preservation | **PASS** (`input_transform()` valid across all ops) | **NOT TESTED** |

## 2. Broker Security & Validation Tests

- `test_broker_multi_window_and_task_ops_allowlisted_and_validated` (`tests/test_waydroid_window_resize.py`): **PASS** — verifies `multi_window_status`, `multi_window_enable`, `task_list`, `task_resize`, `task_focus` are allowlisted and reject invalid `task_id` / inverted bounds fail-closed (`ERR_INVALID_ARG`).
- `compatibility_classification_distinguishes_all_6_categories` (`multitasking.rs`): **PASS** — verifies all 6 `AppCompatibilityClass` categories including ARM32-only `IncompatibleAbiOrRuntime`.
