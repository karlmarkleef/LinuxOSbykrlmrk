# M4.18.9F.11 - Lifecycle Remediation Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.11B required unified lifecycle transition rules, a launch
timeout, panic/error path handling, and correction of the dropped
`subscribe` future in the window manager.

## 2. Transition rules unified

File: `android/mai-core/src/lib.rs`.

`AppState::can_transition_to` is now defined as
`self.valid_next_states().contains(&new_state)`. `valid_next_states`
is the single source of truth, so the two cannot drift apart.

The `valid_next_states` table preserves the original transition
superset required by existing recovery paths:

- `Resuming -> Paused` (rollback of a failed resume).
- `Crashed -> {Stopped, Starting, Stopping, Running}`.

## 3. Dropped future fixed

File: `android/mai-window-bridge/src/window_manager.rs`.

The spawned subscription task previously created the
`HyprlandIPC::subscribe(...)` future and dropped it immediately
(`let _ = ipc_clone.subscribe(...)`). Since `subscribe` is `async`,
the subscription command was never sent. The task now awaits the
`subscribe` future and logs an error if the subscription fails.

## 4. Tests

`cargo test -p mai-core --lib` passes: 34 tests, 0 failures,
including:

- `test_app_state_transitions`
- `crashed_app_can_be_stopped_for_recovery`
- `resume_error_restores_paused_state`
- launch failure/cancel cases

## 5. Not done

Launch timeout handling and panic-path tests for lifecycle were not
added in this milestone; that is a remaining gap, recorded in
`REMAINING_BLOCKERS.md`.
