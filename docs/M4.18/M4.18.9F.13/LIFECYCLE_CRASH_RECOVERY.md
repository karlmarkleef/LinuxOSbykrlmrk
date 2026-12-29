# F.13 Lifecycle Crash and Recovery

Milestone: M4.18.9F.13 (Task D, F-8)
Status: **IMPLEMENTED; TESTED (simulated drivers); RUNTIME NOT VERIFIED**

This report covers the application lifecycle state machine around launch,
resume, timeout cleanup, late driver results, and panic behavior. The runtime
driver is a trait; tests use deterministic fake drivers. No real Android,
Binder, ART, or Wayland runtime was executed.

---

## 1. State machine contract

- `Running` requires a positive PID confirmed by the driver.
- A launch that returns `0`, fails, or does not confirm within
  `LAUNCH_TIMEOUT` becomes `Crashed`, never `Running`.
- A resume from `Paused` requires a live positive PID **before** the driver is
  asked to resume, and again **after** it reports success. A dead process is a
  crash, not a running app.
- Timeout cleanup is bounded and cannot delay or replace the timeout result.

Constants (`mai-core/src/lib.rs`):

- `LAUNCH_TIMEOUT = 30 s` (`:823`).
- `LAUNCH_CLEANUP_TIMEOUT = 5 s` (`:831`).

`confirm_positive_pid` (`:838-851`) treats `None` as `AppNotRunning` and
`Some(0)` as `ProcessLaunchFailed`.

## 2. Launch path

`AppCommand::Start` (`:574-660`):

1. Require a configured driver; reject non-`Stopped`/non-`Crashed` states.
2. Transition `Starting`.
3. Await `driver.launch_app` under `LAUNCH_TIMEOUT`.
4. `Ok(pid)` with `pid > 0` → `Running`.
5. `Ok(0)` → `Crashed` with `ProcessLaunchFailed` (`:599-604`).
6. Driver error → `Crashed`, error returned (`:605-608`).
7. Timeout → bounded `stop_app` cleanup under `LAUNCH_CLEANUP_TIMEOUT`
   (`:617-636`), then `Crashed` and `MaiError::Timeout`.
   - `AppNotFound` from cleanup is tolerated (nothing was tracked).
   - Other cleanup errors/timeouts are logged and do not replace the timeout
     classification.

Late driver results: the launch future is abandoned on timeout. A detached
side effect from the driver has no state handle and cannot flip `Crashed` back
to `Running`; the test `late_launch_side_effect_cannot_flip_crashed_to_running`
(`:1552`) proves the state stays `Crashed` after the late work completes.

If the lifecycle task panics or is aborted, `run_detached_lifecycle`
(`:856-887`) applies the fallback state (`Crashed` for launch, `Paused` for
resume) and returns a `ResourceUnavailable` error.

## 3. Resume path

`AppCommand::Resume` (`:709-792`):

1. Require a configured driver and `Paused` state.
2. Transition `Resuming`.
3. Pre-check `driver.app_pid` under `LAUNCH_TIMEOUT`.
   - `None` → `Paused` + `AppNotRunning`; `resume_app` is **not** called.
   - `Some(0)` → `Paused` + `ProcessLaunchFailed`; `resume_app` is not called.
   - Driver error/timeout → `Paused` + error.
4. `driver.resume_app` under `LAUNCH_TIMEOUT`; error/timeout → `Paused`.
5. Post-check `driver.app_pid` under `LAUNCH_TIMEOUT`.
   - Positive PID → `Running`.
   - `None`/`0`/error/timeout → `Crashed` (the app did not survive the
     resume).

All resume phases are bounded; a hung `app_pid` or `resume_app` cannot leave
the app permanently in `Resuming`.

## 4. Panic scope (explicit)

The release profile sets `panic = "abort"` (`android/Cargo.toml:85`). A panic
inside a lifecycle task in a release build aborts the process; the `JoinError`
fallback cannot run. The fallback is only meaningful in unwinding builds
(dev/test). This is documented on `run_detached_lifecycle` (`:856-866`) and is
not claimed as production panic recovery. `PanicLaunchDriver` /
`PanicResumeDriver` tests exercise the dev/test unwinding path only.

## 5. Tests

Deterministic lifecycle tests (`mai-core/src/lib.rs`):

- `launch_timeout_moves_to_crashed_instead_of_starting` (`:1516`) — paused
  Tokio clock, no sleeps.
- `launch_timeout_cleanup_stop_is_bounded_and_precedes_crash` (`:1529`) —
  cleanup stop is called exactly once; state is `Crashed`.
- `late_launch_side_effect_cannot_flip_crashed_to_running` (`:1552`).
- `resume_without_live_pid_stays_paused_and_never_calls_driver` (`:1601`).
- `resume_with_zero_pid_stays_paused_and_never_calls_driver` (`:1618`).
- `resume_that_loses_its_process_moves_to_crashed_not_running` (`:1632`).
- `resume_with_confirmed_pid_reports_running` (`:1648`).
- `panicked_launch_task_moves_to_crashed` (`:1663`, dev/test unwind scope).
- `panicked_resume_task_restores_paused` (`:1676`, dev/test unwind scope).
- `stop_after_failed_launch_reaches_stopped` (`:1692`).
- `stop_after_failed_launch_reaches_stopped_when_driver_reports_app_not_found`
  (`:1712`).
- `launch_failure_moves_to_recoverable_crashed_state` (`:1295`).
- `launch_rejects_zero_pid_without_reporting_running` (`:1310`).
- `launch_requires_driver_confirmation_before_running` (`:1323`).
- `resume_error_restores_paused_state` (`:1352`).

## 6. Residual limitations

- **L-1 (Medium, open):** liveness is only what the driver reports. A driver
  that returns a stale or reused positive PID can still produce `Running`; there
  is no independent PID existence check (`/proc` or `kill(pid, 0)`). The driver
  contract is responsible for returning a live PID. Fixing this requires a
  runtime/OS liveness integration and is deferred to runtime work.
- **L-2 (Low):** launch-timeout cleanup cannot guarantee the process is gone if
  `stop_app` itself hangs; it is abandoned after 5 s with a warning. The state
  is `Crashed`, but the external process may survive until runtime cleanup.
- **L-3 (Info):** `panic = "abort"` means no in-process recovery from driver
  panics in production.
- **L-4 (Scope):** `Suspend`, `Restore`, and direct `SetState` remain
  unsupported by design (`:794-808`); they are not part of this milestone.
- **Runtime:** Binder/ART/Wayland launch, pause, resume, and stop are **NOT
  RUNTIME VERIFIED**.

## 7. Verdict

| Invariant | Result |
|---|---|
| No `Running` without a positive launch PID | **PASS (source + tests)** |
| Resume requires live PID before/after driver call | **PASS (source + tests)** |
| Launch timeout bounded cleanup + `Crashed` | **PASS (source + tests)** |
| Late result cannot resurrect state | **PASS (source + test)** |
| Panic recovery correctly scoped | **PASS (documentation + dev/test tests)**; not production |
| Runtime process lifecycle | **NOT RUNTIME VERIFIED** |
