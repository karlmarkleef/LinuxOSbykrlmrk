# Runtime State Machine

## State Definitions

### OrchestratorState

| State | Description | Transitions From | Transitions To |
|-------|-------------|-----------------|----------------|
| `Uninitialized` | Not initialized, no Waydroid session | — | `Initializing` |
| `Initializing` | Initializing adapter, checking prerequisites | `Uninitialized`, `Failed` | `Ready`, `Failed` |
| `Ready` | Ready to start session | `Initializing`, `StoppingSession` | `StartingSession`, `Shutdown` |
| `StartingSession` | Session start in progress | `Ready` | `SessionRunning`, `Failed`, `Ready` |
| `SessionRunning` | Waydroid session running, Android booted | `StartingSession` | `StoppingSession`, `Failed` |
| `StoppingSession` | Session stop in progress | `SessionRunning` | `Ready`, `Failed` |
| `Failed` | Error state, requires intervention | `Initializing`, `StartingSession`, `SessionRunning`, `StoppingSession` | `Initializing` (recovery), `Shutdown` |
| `Shutdown` | Terminal state | `Ready`, `SessionRunning`, `StoppingSession`, `Failed` | — |

### DesiredState

| State | Description |
|-------|-------------|
| `SessionStopped` | Session should be stopped |
| `SessionRunning` | Session should be running |
| `Shutdown` | Orchestrator should shut down |

## Transition Rules

### Valid Transitions

```
Uninitialized → Initializing → Ready → StartingSession → SessionRunning
                                      ↑                    ↓
                                      │                    ↓
                                      │              StoppingSession ←──┐
                                      │                    ↓            │
                                      └────────────────── Ready ────────┘
                                      ↓
                                    Shutdown

Failed → Initializing (recovery) | Failed → Shutdown
```

### Invalid Transitions (rejected)

- `Ready` → `SessionRunning` (must go through `StartingSession`)
- `SessionRunning` → `StartingSession` (cannot restart while running)
- `Failed` → `SessionRunning` (must recover through `Initializing` first)

## State Separation

| State Type | Owner | Source |
|------------|-------|--------|
| Desired State | User/MAI | API requests, UI actions |
| Observed State | Waydroid | `waydroid session status` polling |
| Runtime State | MAI Orchestrator | Internal state machine |
| Android Session State | Waydroid/Container | Boot status, PM readiness |
| Application State | MAI Registry | Synced from Android PM |

## Recovery Logic

When in `Failed` state with `auto_recovery = true`:

1. Increment recovery attempt counter
2. If attempts < max_recovery_attempts (default 3):
   - Transition to `Initializing`
   - Re-initialize Waydroid adapter
   - Poll observed state
   - If healthy, transition to `Ready`
3. If attempts >= max_recovery_attempts:
   - Stay in `Failed` state
   - Emit `RecoveryAttempt` event with final count
   - Require manual intervention

## Events

| Event | Description |
|-------|-------------|
| `StateChanged { from, to }` | Orchestrator state transition |
| `DesiredStateChanged(state)` | User requested state change |
| `ObservedStateChanged(state)` | Waydroid state polled |
| `HealthChanged(health)` | Health check result |
| `SessionStarted` | Session successfully started |
| `SessionStopped` | Session successfully stopped |
| `SessionFailed(reason)` | Session failed with reason |
| `RecoveryAttempt(n)` | Recovery attempt number n |
| `Shutdown` | Orchestrator shutting down |

## Concurrency

- Startup is serialized via `startup_lock` (tokio::Mutex)
- Only one session start/stop at a time
- Reconciliation runs every 5 seconds
- Health polling runs every 10 seconds
- State transitions are atomic under `RwLock`

## Testing

All state transitions have unit tests:
- `orchestrator_state_transitions_valid` — verifies all valid/invalid transitions
- `orchestrator_initializes` — Uninitialized → Initializing → Ready
- `orchestrator_starts_session` — Ready → StartingSession → SessionRunning
- `orchestrator_stops_session` — SessionRunning → StoppingSession → Ready

All tests use the mock backend (no Waydroid required).
