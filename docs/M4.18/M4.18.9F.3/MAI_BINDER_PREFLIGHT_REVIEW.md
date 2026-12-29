# M4.18.9F.3 — MAI Binder Preflight Review

**Date:** 2026-12-08
**Crate:** `android/mai-android-platform`
**Files:**
- `src/binder.rs` (modified; 901 lines including tests)
- `examples/binder-preflight.rs` (new; 50 lines)

**Test result:** `cargo test -p mai-android-platform --lib binder` →
**15 passed, 0 failed, 0 ignored** (exit 0, rustc 1.89.0).

---

## 1. What the module does

`BinderPreflight` is a non-privileged diagnostic reporter. Device probes create
transient kernel state but make no persistent configuration changes or Binder
transactions. It inspects:

| Level | Signal | Implementation |
|-------|--------|----------------|
| 1 | Binder driver present | `/sys/module/binder_linux`, `/proc/modules`, legacy `/proc/misc` |
| 2 | BinderFS registered | `binder` entry in `/proc/filesystems` |
| 3 | BinderFS mounted | `binder` fstype in `/proc/mounts` |
| 4 | Devices created | directory scan; `binder-control` vs context devices vs pseudo-files; `st_rdev` major/minor decoded at runtime |
| 5 | Devices accessible | open each char device `O_RDWR|O_NONBLOCK`, close |
| 6 | Protocol responds | `BINDER_VERSION` ioctl on an accessible device |

It never mounts anything, creates nodes, changes permissions, or performs a
Binder transaction. A successful `BINDER_VERSION` is reported as
`ProtocolVerified`, explicitly **not** as IPC verification.

---

## 2. Changes made in F.3

### 2.1 Distinguish "driver without BinderFS" from "no driver"

**Before:** `KernelSupport` had only `Registered` and `Missing`. A kernel built
with `CONFIG_ANDROID_BINDER_IPC=y` but `CONFIG_ANDROID_BINDERFS=n` (legacy
misc-device mode) was indistinguishable from a kernel with no Binder at all.

**After:** `KernelSupport::DriverWithoutBinderfs` is reported when the driver is
present (sysfs/module or a legacy `/proc/misc` binder entry) but the `binder`
filesystem type is not registered. `BinderReadiness::BinderfsUnavailable` is the
corresponding verdict. This matters for deployment: legacy devices are not a
substitute for the per-container BinderFS model.

### 2.2 One probe, one verdict

**Before:** `verdict()` called `probe_first_device()` a second time after
`run()` had already probed. A transient failure could report
`ProtocolVerified` in the verdict next to a failed `protocol_probe` in the
report.

**After:** `run()` probes exactly once and passes the `ProtocolProbe` into
`verdict()`. The verdict is derived from the same result that is serialized.

### 2.3 Kernel release in the report

`PreflightReport.kernel_release` now records
`/proc/sys/kernel/osrelease`. A report without the kernel release is not
reproducible; the 9E evidence and the WSL failure are on different kernels.

### 2.4 Namespace-scope documentation

The module documentation now states that all probes run in the caller's mount,
IPC and PID namespaces. A host-side report describes the host; it does not prove
that a container has mounted BinderFS or can open the devices. For a container,
run the detector (or the example) inside that container's namespaces.

### 2.5 Read-only operations example

`examples/binder-preflight.rs` prints the JSON report and exits:

| Readiness | Exit |
|-----------|------|
| `ProtocolVerified` / `IpcVerified` | 0 |
| every lower state | 2 |
| preflight/serialization failure | 1 |

It warns that `BINDER_VERSION` is not real IPC. It performs no writes.

---

## 3. Test inventory

The module has 15 unit tests (11 from F.2 + 4 new):

**New in F.3:**

1. `driver_without_binderfs_is_distinguished_from_missing_driver` — sysfs says
   built-in, `/proc/filesystems` lacks `binder` → `DriverWithoutBinderfs` /
   `BinderfsUnavailable`, with a note mentioning `CONFIG_ANDROID_BINDERFS`.
2. `legacy_misc_driver_is_detected_without_sysfs` — no sysfs, but
   `/proc/misc` has a `binder` entry → `DriverWithoutBinderfs`.
3. `verdict_uses_the_reported_protocol_probe_result` — the same synthetic
   devices yield `ProtocolVerified` for a successful probe and
   `AccessibleProtocolUnverified` for a failed probe; the verdict never
   upgrades on structure alone.
4. `kernel_release_is_reported_when_available` — `osrelease` is copied into the
   report.

**Existing coverage:** filesystem parsing, mount filtering, device
classification, `dev_t` decoding, module-state heuristics, JSON serialization,
and the readiness ladder.

**Important limitation:** these are unit tests against synthetic fixtures. They
do not prove Binder works on the host, in a container, or on LEOS. The 9E smoke
test is separate kernel-level evidence; no container-level run exists.

---

## 4. Correctness review

### 4.1 Strengths

- **No false success:** the verdict is a ladder; only an actual `BINDER_VERSION`
  success reaches `ProtocolVerified`, and `IpcVerified` is never fabricated.
- **Conservative absence handling:** missing files/devices produce a lower
  readiness state rather than an error or a success.
- **Dynamic device numbers:** majors/minors come from `st_rdev`, not hardcoded
  values; this matches binderfs's dynamic major allocation.
- **No privilege escalation:** no mount, mknod, chmod, ioctl beyond
  `BINDER_VERSION`; opening a device briefly creates kernel state but performs
  no transaction.
- **Single probe consistency:** the report and verdict now agree.
- **Namespace honesty:** the documentation no longer implies a host report
  proves container readiness.

### 4.2 Remaining limitations

| # | Limitation | Impact | Recommendation |
|---|------------|--------|----------------|
| 1 | **Not integrated**: a scoped grep of `mai-android-platform/src`, `mai-android-runtime/src`, `mai-core/src`, `binder-bridge/src` and `container-manager/src` found no `BinderPreflight` callers. The module is an orphan. | The runtime can still attempt launches without a preflight gate. | Wire it into the container start / app launch path in a later source task, running inside the container namespaces. |
| 2 | **Unreadable `/proc/filesystems` is treated as "driver without BinderFS"** if sysfs/proc-misc shows a driver. A masked `/proc` can produce a false unavailability report. | Could block a valid deployment or misdiagnose. | Add an `Unknown`/`ProbeFailed` state, or downgrade to `Unavailable` with an explicit "cannot read" note. Do not claim BinderFS absence from an unreadable file. |
| 3 | **Accessibility is all-or-nothing for the first device.** A binder device that opens but returns `BINDER_VERSION` failure yields `AccessibleProtocolUnverified`; other devices are not probed. | A partially working stack is not fully characterized. | Probe each context device or report per-device results in a future revision. |
| 4 | **No cause classification for open/ioctl failures.** `EPERM` (cgroup/AppArmor), `ENOENT` (missing node) and `EINVAL` (wrong ioctl) all reduce to a string. | Harder to diagnose the security layer that blocked access. | Map errno values to structured causes. |
| 5 | **`module_state` is heuristic.** A built-in driver with an unmounted sysfs shows `NotPresent`, but `KernelSupport::Registered` still carries the verdict. | Report can look inconsistent to a human reader. | Keep the note; consider a "built-in assumed" state when `/proc/filesystems` says `binder`. |
| 6 | **No check of the container's cgroup/AppArmor policy.** An open failure is recorded as inaccessible, not attributed to the device cgroup or LSM. | The preflight cannot distinguish "node missing" from "policy denied". | Add errno classification (limitation 4) and, where authorized, read the cgroup/AppArmor state from inside the container. |
| 7 | **No live run in F.3.** All 15 tests are synthetic; the example was not executed against LEOS or the container. | No runtime claim. | Execute under A2–A4 authorization. |
| 8 | **API break for exhaustive matches.** Adding `KernelSupport::DriverWithoutBinderfs` and `BinderReadiness::BinderfsUnavailable` breaks downstream exhaustive `match` arms. | No current callers, so no build break today. | Document the variants; keep the crate internal until integration. |

None of these limitations invalidates the detector as a readiness reporter.
Limitations 1 and 2 are the ones that affect deployment decisions most.

---

## 5. Integration review

### 5.1 Current state

- `binder.rs` is registered as `pub mod binder;` in the crate.
- No code path calls it. The runtime crate (`mai-android-runtime`) has its own
  container/`lxc-attach` logic and does not preflight Binder.
- The example is the only executable entry point.

### 5.2 Recommended integration points (later source work)

1. **Before `lxc-start` / container adoption:** run a host-side preflight only
   to confirm the host kernel has Binder and BinderFS; do not treat it as
   container readiness.
2. **Inside the container after BinderFS mount:** run the preflight via the
   container's namespace (`lxc-attach` or an in-container helper) and record the
   report. This is the report that gates app launch.
3. **Before advertising Android support in MAI:** require `ProtocolVerified`
   plus a real IPC smoke-test result; otherwise return a structured
   unavailable error.
4. **On failure:** surface the `BinderReadiness` state and kernel release to the
   user/log; do not attempt `am start` and then report a generic failure.

### 5.3 Non-goals

- The preflight must not mount BinderFS or create devices; those are deployment
  operations (A3).
- The preflight must not run a transaction; IPC verification is the smoke test.

---

## 6. Verdict

| Question | Answer |
|----------|--------|
| Is the detector correct for the readiness levels it claims? | **Yes**, with the limitations above |
| Do the tests pass? | **15/15**, exit 0 |
| Is it integration-ready? | **No** — no callers yet; must run inside the container |
| Does `ProtocolVerified` mean Binder IPC works? | **No** — it means `BINDER_VERSION` responded |
| Is real IPC verified? | **No — NOT VERIFIED** |
| Does it justify a deployment success claim? | **No** |

**Review verdict: PASS for the read-only detector and its tests; NOT a
deployment proof.** The next source task is integration into the MAI lifecycle,
not more detector features.

## Independent Review Addendum — 2026-12-09

This addendum reconciles the review against the current `binder.rs`, the
read-only example, and the bundled Linux 6.6.164 Binder driver source. It does
not rewrite the original F.3 review history. Source-comment wording
corrections are recorded below; behavior, tests, and API were not changed.

### C1 — Device-open effects

The phrase “side-effect-free” in `binder.rs` is too broad. In the bundled
`kernel/linux/drivers/android/binder.c`, `binder_open()` allocates and links a
`binder_proc`, takes task and credential references, initializes Binder
allocator state, and records process state. `binder_release()` schedules
deferred cleanup. `BINDER_VERSION` itself only writes the protocol version; it
does not issue a Binder transaction. Therefore this is a non-persistent,
non-transactional diagnostic probe, but opening the node does create transient
kernel state. The source comments were corrected in this reconciliation; no
behavior or API changed.

### C2 — Unreadable `/proc/filesystems`

`filesystem_registered()` currently maps unreadable `/proc/filesystems` to
`DriverWithoutBinderfs` when driver evidence exists, and to `Missing` otherwise.
Neither result establishes that BinderFS is absent: both can be false negatives
when procfs is masked or unreadable. This is a concrete classification defect.
A future source change should represent “unknown / probe failed” separately and
cover both branches with tests. No code change was made here.

### C3 — `ModuleState::Unknown`

The enum contains `Unknown`, but `module_state()` reduces two booleans
(`sysfs_present` and `modules_line`) to four cases and returns only
`BuiltIn`, `LoadedModule`, or `NotPresent`. Filesystem errors and invalid UTF-8
are converted to `false`, so the documented `Unknown` state is unreachable and
absence can be over-reported. This is a concrete evidence-classification bug;
future code should preserve read errors and test unreadable/contradictory input.
No behavior change was made here.

### C4–C5 — Lifecycle and namespace

Repository search found no production MAI lifecycle caller; the module remains
a diagnostic API with a standalone example, not a launch gate. A host-side run
only reports host namespace state. Any container-readiness claim requires the
preflight to execute inside the target container's relevant IPC, mount, and
user namespaces after its BinderFS setup. That container-level run remains
**NOT VERIFIED**.

**Reconciled review verdict:** useful as a diagnostic API, not deployment proof.
The previous “PASS” verdict is qualified by the three implementation limits
above; unit-test counts remain prior reported results (see F3_STATUS), not tests
rerun during this review.
