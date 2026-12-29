# M4.18.9F.5 — Next Milestone Recommendation

## Proposed next action

Review this package and, if acceptable, authorize **one** bounded preparation action: A1.0 architecture decision or A1.1 preparation of a newly named disposable VMware runtime. Before A1.1, complete the fresh H: space/RAM/CPU/tool availability check, choose the exact copied ISO and Android rootfs, define a new unique directory, and resolve the security-capability strategy (A1.2 or separately accepted exception). Do not use existing VM/ISO artifacts as writable targets.

After A1.1 is reviewed and the target boots, request A1.2/B4 items individually as required. A2, A3 and A4 remain separate approvals with evidence review between steps.

## M4.18.10 recommendation

Do not start M4.18.10 until every hard gate in `M4.18.10_ENTRY_GATE.md` passes, especially Binder IPC and Android service-manager communication inside the actual Android LXC. Parallel preparation of dependency research and MAI gate design is possible only within separately authorized scope; no AOSP sync/build is included here.

**No approval is requested by this recommendation itself.** The user should review the environment choice, resource estimate, security exceptions (if any), and exact authorization row before any runtime operation.
