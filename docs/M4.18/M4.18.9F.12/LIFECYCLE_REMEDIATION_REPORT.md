# M4.18.9F.12 - Lifecycle Remediation Report

Date: 2026-12-11
Repository: `H:\LinuxOSbykrlmrk`
Branch: `main`
HEAD: `9718e29918c74126348dea7b0d939dce3a088e07`

## 1. Scope

F.12 closes the lifecycle gaps left by F.11:

- a launch could hang forever and strand the app in `Starting`;
- a panicked lifecycle task could leave a transitional state and return no
  actionable error;
- Stop after a failed launch was stuck in `Stopping` with the production
  driver (supplementary audit F-2);
- no deterministic tests proved timeout/panic/stop recovery.

File: `android/mai-core/src/lib.rs`.

## 2. Launch timeout

- `MaiError::Timeout(String)` added.
- `LAUNCH_TIMEOUT = 30 s`.
- `driver.launch_app(..)` runs inside `tokio::time::timeout`.
- On timeout: state -> `Crashed`, return `MaiError::Timeout`.
- `Running` is set only when the driver returns a confirmed positive PID.
- A driver returning PID 0 is treated as a launch failure (state `Crashed`).

No fake process success is possible through this path.

## 3. Panic-safe detached lifecycle

`run_detached_lifecycle(handle, panic_fallback, operation)` owns state
finalization independently of the caller future:

- normal completion returns the operation result;
- a panicked or aborted task returns
  `MaiError::ResourceUnavailable("lifecycle operation task failed: ...")`
  and applies `panic_fallback` when provided.

Fallbacks:

| Command | Fallback |
|---|---|
| Start | `Crashed` (confirmed launch never happened) |
| Resume | `Paused` (last confirmed active state) |
| Stop | last confirmed `Running`/`Paused` when known; otherwise unchanged |
| Pause | none (state was not transitioned before the operation) |

Release builds of the Android workspace set `panic = "abort"`, so this
fallback is a debug/unwind guarantee only; see section 6.

## 4. Stop after a failed launch (supplementary audit F-2)

`AndroidRuntime::stop_app` returns `AppNotFound` for an app it never tracked
(for example, a launch that failed before `apps.insert`). Before the fix, the
core left the app in `Stopping` forever, and repeated Stop attempts failed
identically.

Fix: `MaiError::AppNotFound` from `stop_app` is treated as an idempotent
successful stop; the state moves to `Stopped`. The existing `ProcessStillRunning`
branch still restores the last confirmed active state.

The new test uses `AppNotFoundStopDriver`, which reproduces the production
driver behavior (launch fails; stop returns `AppNotFound`), instead of the
always-`Ok` test driver.

## 5. State-machine tests

New tests (6) in `android/mai-core/src/lib.rs`:

1. `launch_timeout_moves_to_crashed_instead_of_starting` - paused-time test
   with a driver that never resolves; asserts `MaiError::Timeout` and
   `Crashed`.
2. `panicked_launch_task_moves_to_crashed` - driver panics; asserts
   `ResourceUnavailable` and `Crashed`.
3. `panicked_resume_task_restores_paused` - resume panics; asserts
   `ResourceUnavailable` and `Paused`.
4. `stop_after_failed_launch_reaches_stopped` - failed launch -> `Crashed`,
   then `Stop` succeeds -> `Stopped` (always-`Ok` test driver).
5. `stop_after_failed_launch_reaches_stopped_when_driver_reports_app_not_found`
   - production-like `AppNotFound` driver; Stop still reaches `Stopped`.
6. `start_from_running_is_rejected_without_state_change` - invalid Start
   leaves `Running` unchanged.

The timeout test uses `#[tokio::test(start_paused = true)]` with tokio
`test-util`; it does not sleep or depend on wall-clock timing.

## 6. Residual limitations (documented, not fixed)

| ID | Limitation |
|---|---|
| F-8a | Release builds set `panic = "abort"`, so the `JoinError` panic fallback cannot run in release; a panic aborts the process instead |
| F-8b | Resume sets `Running` on driver `Ok` without re-confirming a positive PID |
| F-8c | The 30 s launch timeout can cancel the driver future after `am start`/PID confirmation but before the runtime tracks the app, leaving an untracked process while core records `Crashed` |

These do not fabricate success, but they limit the guarantees under release
panics, resume, and timeout races.

## 7. Results

`cargo test -p mai-core --lib --locked --offline`: 49 passed, 0 failed.

## 8. Reconciliation

| Requirement | Status | Evidence |
|---|---|---|
| Launch timeout | PASS (source) | `LAUNCH_TIMEOUT`, paused-time test |
| No Running without confirmed PID (launch path) | PASS (source) | positive-PID guard; PID-0 test path |
| Panic in launch task -> Crashed + error (unwind builds) | PASS (source) | `panicked_launch_task_moves_to_crashed` |
| Panic in resume task -> Paused + error (unwind builds) | PASS (source) | `panicked_resume_task_restores_paused` |
| Stop after failed launch | PASS (source) | both the `Ok` driver test and the production-like `AppNotFound` test |
| Release panic fallback | OPEN (F-8a) | `panic = "abort"` in release profile |
| Real Android process launch/stop | NOT RUNTIME VERIFIED | no runtime session |
