# M4.18.9F.6 — Architecture Decision & Approval Package

**Date:** 2026-12-09  
**Status:** **COMPLETE — decision package prepared; architecture adoption awaits explicit approval.**  
**Scope:** read-only architecture and MAI contract review. No runtime or source implementation performed.

## Baseline

- Root `H:/LinuxOSbykrlmrk`; branch `main`; HEAD `9718e29918c74126348dea7b0d939dce3a088e07`.
- Worktree already contained extensive modified/untracked files. F.3/F.4/F.5 artifacts, MAI source and VM artifacts were inspected as existing work and preserved.
- F.3 stays complete within design/documentation scope; F.4/F.5 package statuses stay as recorded. Binder IPC inside Android LXC remains **NOT VERIFIED**.

## Architecture recommendation (not approval)

Recommend **Option A — LXC inside LEOS with one BinderFS instance per container IPC namespace** as the product direction, conditional on a hardened kernel/runtime, Android userspace, persistent storage, and MAI lifecycle gate. This is a **RECOMMENDED** design only. No A1.0 approval is inferred from this prompt. Direct host integration is rejected for production isolation; a dedicated Android VM remains an expensive, separate product architecture, though a VMware guest hosting LEOS/LXC remains the proposed test vehicle.

## Decisions and blockers

- **Kernel target:** use the saved 6.6.164 LEOS build as the Binder ABI investigation baseline, not as proof of a current running product kernel. Its saved config enables Binder/BinderFS and required namespace options; the disposable VM serial log records protocol 8 and a transaction. AppArmor and `CONFIG_BPF_SYSCALL` are explicitly disabled; `CONFIG_CGROUP_BPF` absence remains **REPORTED** per F.4.
- **Security:** target unprivileged LXC, unique UID/GID maps, active seccomp, enforced AppArmor, cgroup2 resource limits and enforced device policy. The saved kernel cannot satisfy the full AppArmor/BPF policy target. A1.2 and B4 approvals remain separate.
- **BinderFS:** mount from inside the container's IPC and mount namespaces; create required contexts through BinderFS control; discover dynamic device numbers and apply narrow Android ownership. No host BinderFS bind-mount.
- **MAI:** diagnostic preflight is not a runtime gate. Production start/launch must fail closed until container health, device/permission checks, actual Binder transaction and Android service-manager health are established.
- **Android userspace:** minimal, selected AOSP dependency closure (Bionic, ART, required native libraries/framework/services, service manager and Package Manager) rather than full AOSP. Build, service requirements and Android version remain open.
- **Integration gaps:** current code has no confirmed BinderPreflight production caller; MAI can report `Running` without a driver and can retain transitional states after errors; runtime pause/resume only mutate local state. APK inspection observes ABI directory names but not full metadata, and package installation has a ZIP-to-AXML identity bug, placeholders, and an unchecked post-install query; split APKs are unsupported. Graphics source includes DMA-BUF receive/import and a callable presentation API, but no production listener start or Android-side producer was found, and window-to-Hyprland association remains a placeholder. See detailed source classifications and contracts in `MAI_RUNTIME_CONTRACTS.md`.

## Approvals and next gate

`OPEN_DECISIONS.md` lists all unresolved choices. **A1.0 architecture adoption, A1.1 runtime preparation, A1.2 kernel work, A2–A4 and B1–B4 remain NOT AUTHORIZED.** The next approval requested is only A1.0. After an explicit decision, prepare the exact A1.1 disposable environment request; do not create/start it until separately approved.

All seven F.6 documents exist. This completion means the decision package and unresolved approvals are explicit; it does not mean Option A is adopted or runtime-ready. No build/tests or infrastructure action was performed.

## F.6 Revision — MAI Lifecycle, APK Pipeline & Graphics (2026-12-09)

**Status: COMPLETE — documentation revision only.** Source was inspected read-only; no source/API, runtime, build, test, VM, WSL, LXC, BinderFS, package, security policy, disk, ISO, kernel, AOSP, commit or push action was performed. HEAD remains `9718e29918c74126348dea7b0d939dce3a088e07` on `main`. The pre-existing worktree modifications and untracked files were preserved; this revision only updated F.6 documentation and the implementation tracker.

- **Lifecycle:** exact core state transitions and Android driver operations are recorded. Current missing-driver success, transitional states after errors, `am start` without process confirmation, and state-only pause/resume are distinguished from the required fail-closed contract.
- **APK:** the inspector's partial ZIP/ABI scope and package-name parser limitations are separated from metadata it does not parse. Installer staging, `pm install`, unchecked package query, placeholder `PackageInfo`, cleanup gap and uninstall confirmation gap are recorded. No Package Manager operation was run.
- **Graphics:** source-level listener, SCM_RIGHTS, DMA-BUF import and presentation paths are recognized as implemented but not runtime-verified. No production listener start or Android-side producer was found in the inspected Rust paths. Window/surface records are created, but the Hyprland association code explicitly leaves matching unimplemented. Neither window creation nor a Wayland handoff counts as rendered Android content.
- Future lifecycle, APK, Package Manager, and GUI acceptance requirements are in `MAI_RUNTIME_CONTRACTS.md`. They are proposed checks, not PASS results or implementation authorization.
- **A1.0 remains NOT APPROVED.** F.7/F.8/M4.18.10 have not started; all previously listed approvals remain independent.

## Follow-up: M4.18.9F.7

The later F.7 remediation modified lifecycle, APK inspector/installer and graphics descriptor/listener source, and added regression tests. Its result is **PARTIAL**: Cargo tests were blocked before compilation by the offline `ipnet 2.12.3` resolution gap; Package Manager version/update rollback and registry integration remain unverified; and the Android graphics producer/window runtime path remains unverified. See [`M4.18.9F.7/F7_STATUS.md`](../M4.18.9F.7/F7_STATUS.md) for exact changes, evidence and blockers. A1.0 remains **NOT APPROVED**.
