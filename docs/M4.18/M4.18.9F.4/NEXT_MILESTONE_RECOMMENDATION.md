# M4.18.9F.4 — Next Milestone Recommendation

## Recommended next work (proposal only)

Prepare a reviewable **disposable runtime authorization package** before any container or VM action. It should identify:

1. The exact test target and non-overwriting storage location; whether it reuses an existing VM or needs a separately approved artifact.
2. The running kernel/config evidence to capture and the AppArmor/BPF gap decision, including whether A1.2 is required or a security exception is proposed.
3. Exact LXC version, active config, user/IPC/mount namespace design, UID/GID maps, seccomp/AppArmor profiles, cgroup2 policy and network/mount isolation.
4. Android userspace build/source and service readiness criteria. An empty Ubuntu rootfs is not a test target for Android Binder readiness.
5. The T01–T10 acceptance evidence bundle, rollback steps, data boundary and responsible reviewer.
6. A1.0 and A1.1 decision requests first; then separate A1.2/A2/A3/A4 or B-item requests with exact commands and expected effects.

Only after the user reviews and explicitly authorizes the relevant items should a later milestone prepare or exercise the runtime. Keep architecture decision (A1.0), environment preparation (A1.1), kernel work (A1.2), container start/mount/test (A2–A4), and host/security changes (B1–B4) as separate gates.

## Not recommended yet

- Do not claim Android runtime readiness from the 9E VM Binder smoke.
- Do not start the current WSL-hosted container as a Binder test; the WSL claim remains REPORTED and the reported kernel lacks Binder.
- Do not test on the reported privileged/unconfined/empty-seccomp LXC configuration.
- Do not apply cgroup2 device or AppArmor policy to the saved 9E kernel and claim enforcement.
- Do not start F.5 or M4.18.10 automatically. AOSP provisioning and unrelated implementation work remain out of this milestone.

**Current decision requested:** none in F.4. Review this evidence package, then provide explicit authorization for a specifically scoped next operation if desired.
