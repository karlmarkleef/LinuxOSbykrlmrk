# M4.18.9F.6 — Binder Namespace Design

## Proposed lifecycle

1. LEOS host boots the selected Binder-capable kernel. The host does not mount a shared BinderFS for Android containers.
2. LXC creates the Android container's user, IPC and mount namespaces according to a reviewed unprivileged configuration. Namespace isolation must be observed at runtime; config text alone is insufficient.
3. Container init mounts a **new BinderFS instance** inside that container's IPC and mount namespaces.
4. Container init creates only the Binder contexts required by the selected Android userspace using BinderFS control. It discovers dynamic device major/minor at runtime; it does not hardcode the major.
5. Android init sets narrow device ownership/mode for intended service identities. The exact identity mapping and context set are selected with the Android build and tested; optional contexts are not assumed mandatory.
6. MAI diagnostic preflight runs inside the target container namespace. It records structural/protocol evidence but does not itself establish Binder IPC.
7. A separate authorized in-container test performs a real Binder transaction and a service-manager call. Only external test evidence may support `IpcVerified`.
8. Stop/teardown destroys the container mount/IPC namespace and its BinderFS context. Evidence confirms no host mount or other container context remains.

## Invariants

- Do not bind-mount host Binder devices or a host BinderFS instance into the Android container.
- Each container's BinderFS context is separate and visible only through its namespace/mount setup.
- Device node numbers are dynamic; record values from the target, never bake a fixed major into product configuration.
- Access is granted only to intended Android identities after UID/GID mapping is verified. Do not repair permissions with broad host-side chmod/chown.
- `BINDER_VERSION` proves only that the opened driver responds with a protocol value. It does not prove a transaction, Android service-manager communication, or app launch.
- `BinderPreflight::IpcVerified` is an externally set result, not a state produced by the current detector.
- Failure or unknown readiness blocks startup/launch until diagnosed; no “continue anyway” path without reviewed explicit policy.

## Verification state

**VERIFIED:** disposable 9E VM mounted BinderFS, observed protocol 8, performed a transaction and mounted a second BinderFS in a new IPC namespace (`serial-run2.log:787-800`; `NAMESPACE_AND_CGROUP_RESULTS.md:87-97`).

**NOT VERIFIED:** LXC creation/start, BinderFS inside LXC, Android UID/GID ownership, isolation between two containers, actual Android Binder client/server IPC, and teardown under MAI lifecycle.
