# M4.18.9F.10 — Lifecycle Audit

Date: 2026-12-10
Scope: `android/mai-core/src/lib.rs` (AppState, AppHandle::set_state,
MaiRuntime registration, command processing), `android/mai-core/src/app_lifecycle.rs`,
`android/mai-core/src/runtime_driver.rs`, and the concrete driver
`android/mai-android-runtime/src/lib.rs` (pause/resume stub).

## 1. Method

- Source-level review of the state machine, registration, and command
  handling. Distinguish "source implementation" (verified by code reading),
  "unit-tested behavior" (tests present in the source), and "actual runtime
  behavior" (not executed; no runtime was available in F.10).
- No lifecycle source changes were made in F.10.

## 2. Duplicate registration

| Item | Verdict | Evidence |
|---|---|---|
| `MaiRuntime::register_app` duplicate check-and-insert | PASS | check and insert under one write lock: `apps.entry(app_id)` (lib.rs:510-519); occupied → `AppAlreadyRunning` (lib.rs:513-515). |
| `AppLifecycleManager::create_app` duplicate check-and-insert | PASS | `apps.entry(app_id)` under one write lock (app_lifecycle.rs:39-47); occupied → `AppAlreadyRunning` (app_lifecycle.rs:40-43). |
| Unit test for concurrent create | PASS (test exists) | `concurrent_create_app_rejects_duplicate_without_overwriting` (app_lifecycle.rs:98-116) asserts one winner and identical handle. |
| Dual registries not synchronized | PARTIAL | `MaiRuntime` and `AppLifecycleManager` keep separate app maps (MaiRuntime.apps at lib.rs:478-484; AppLifecycleManager.apps at app_lifecycle.rs:18-21). No code path seen keeps them in sync. |

## 3. State transitions

| Item | Verdict | Evidence |
|---|---|---|
| `AppHandle::set_state` validates transitions | PASS | `set_state` checks `current.can_transition_to(new_state)` and rejects invalid transitions (lib.rs:412-428). |
| Direct state mutation disabled | PASS | `AppCommand::SetState` returns `UnsupportedOperation` (lib.rs:725-729). |
| Transition table exists | PARTIAL | `AppState::can_transition_to` (lib.rs:172-190) and `valid_next_states` (lib.rs:194-207) disagree; see §5. |
| `AppState::is_running` semantics | PARTIAL | `is_running` counts `Running | Resuming` as running (lib.rs:167-169). |

Transition-table inconsistencies (source-derived):
- `can_transition_to` allows `(Resuming, Paused)` (lib.rs:179) but
  `valid_next_states` for `Resuming` lists only `[Running, Crashed]`.
- `can_transition_to` allows `(Crashed, Running)` (lib.rs:186) but
  `valid_next_states` for `Crashed` lists only `[Stopped, Starting]`.

## 4. Launch: failed launch must not leave the app stuck in Starting

| Item | Verdict | Evidence |
|---|---|---|
| Start requires a configured runtime driver | PASS | driver lookup fails closed with `ResourceUnavailable` (lib.rs:617-619). |
| Start only from Stopped/Crashed | PASS | other states rejected (lib.rs:620-625). |
| State set to Starting before launch | PASS | lib.rs:626. |
| Launch success requires a valid PID | PASS | `Ok(pid) if pid > 0` → `Running` (lib.rs:630); `Ok(_)` (pid 0) → `Crashed` (lib.rs:631-640); `Err` → `Crashed` (lib.rs:637-640). |
| Failed launch leaves Crashed, not Starting | PASS | any launch error or invalid PID sets `Crashed` (lib.rs:631-640). |
| Unit tests for launch outcomes | PASS (tests exist) | Test drivers in the `mai_core` test module: `TestDriver` (launch error or pid), `BlockingDriver` (hang), `StopOutcomeDriver` (stop outcomes) (lib.rs:826-893). |
| Launch timeout | NOT IMPLEMENTED | No timeout is applied to `driver.launch_app`; a hung driver leaves the app in `Starting` indefinitely. |
| Spawned task panic | NOT HANDLED | if the detached operation panics, the JoinHandle yields `JoinError`, mapped to `ResourceUnavailable` by `run_detached_lifecycle` (lib.rs:743-750), but the app state is never advanced from `Starting`. |

## 5. Running requires driver confirmation

- `Running` is set only inside the launch operation after `driver.launch_app`
  returned `Ok(pid > 0)` (lib.rs:628-643). The driver trait contract requires
  `launch_app` to return a PID (runtime_driver.rs:18). With no driver, Start
  fails before any state change.
- Actual runtime confirmation (driver actually spawning a process) is NOT
  verified in F.10; only source-level.

## 6. Pause / resume must not pretend to be process control

| Item | Verdict | Evidence |
|---|---|---|
| Pause requires state Running | PASS | lib.rs:683-685. |
| Pause state becomes Paused only after driver Ok | PASS | `driver.pause_app(...).await?` then `set_state(Paused)` (lib.rs:687-691); error propagates without state change. |
| Resume requires state Paused | PASS | lib.rs:697-701. |
| Resume: Resuming set first, Running only after driver Ok | PASS | Resuming at lib.rs:702; Ok → Running (706); Err → Paused (707-710). |
| Concrete driver pause/resume unsupported | PASS (source) | `AndroidRuntime::pause_app_inner` returns `UnsupportedOperation` without changing state (mai-android-runtime/src/lib.rs:631-648); through the trait, pause of a Running app errors and the state stays Running; resume of a Paused app errors and the state stays Paused. |
| Unit tests for pause/resume outcomes | PASS (tests exist) | Test drivers: `TestDriver` pause/resume return `UnsupportedOperation` (lib.rs:836-841); `BlockingDriver` pause/resume return `Ok(())` (lib.rs:861-866). |
| Stop: unconfirmed stop keeps Stopping | PASS | `ProcessStillRunning` restores the confirmed state (Running or Paused) (lib.rs:663-671); other stop errors leave the state `Stopping` (lib.rs:672-675). |
| Actual runtime behavior | NOT RUN | no runtime was available. |

## 7. Summary

- Duplicate registration, atomic check-and-insert, failed-launch handling,
  and pause/resume truthfulness are implemented and unit-tested at the source
  level.
- Known gaps: no launch timeout; panic in a detached lifecycle operation can
  strand the app in `Starting`/`Resuming`/`Stopping`; the transition table
  (`can_transition_to`) and `valid_next_states` disagree; two parallel
  lifecycle registries exist (`MaiRuntime`, `AppLifecycleManager`).
