# M4.18.9E — Namespace and Cgroup Runtime Results

**Project:** Mark Linux / LEOS
**Milestone:** M4.18.9E — Disposable VM Boot & Binder Verification
**Kernel:** `6.6.164-leos-m4.18.9e`
**Date:** 2026-12-07
**Verdict:** **PASS for user namespaces, mount namespaces, cgroup v2, and the
memory controller; partial coverage** — PID/NET/UTS namespaces, device
controller use, and seccomp filtering were configured but not exercised.

---

## 1. Scope

M4.18.9E verifies the **kernel prerequisites** for the Android container that
M4.18.9F will secure. It does not run LXC, does not run Android, and does not
claim container isolation. The checks below are the ones the guest actually
executed.

---

## 2. User Namespace

Guest:

```sh
unshare -U -r sh -c 'test "$(id -u)" = 0'
```

Observed:

```text
M4189E_STEP_OK=user_namespace
```

The process created a new user namespace and mapped itself to UID 0 inside it.
This is the mechanism an unprivileged container uses for rootless operation;
`CONFIG_USER_NS=y` was added in 9D.

---

## 3. Mount Namespace

Guest:

```sh
unshare -m sh -c 'mount -t tmpfs tmpfs /mnt && echo mntns'
```

Observed:

```text
M4189E_STEP_OK=mount_namespace
```

A tmpfs mount performed inside the new mount namespace succeeded, proving the
namespace was created and mount operations were isolated from the caller.

---

## 4. Cgroup v2 and the Memory Controller

Guest:

```sh
mount -t cgroup2 none /sys/fs/cgroup
cat /sys/fs/cgroup/cgroup.controllers
```

Observed:

```text
M4189E: cgroup_controllers=cpuset cpu io memory hugetlb pids rdma misc
M4189E_STEP_OK=cgroup2_memcg
```

The unified hierarchy mounted and advertised the `memory` controller, which is
the prerequisite for container memory accounting and `memory.max` limits. The
guest asserted `memory` explicitly before emitting the marker.

`CONFIG_MEMCG=y` was added in 9D.

---

## 5. IPC Namespace and Binder

The guest mounted a second BinderFS inside a new IPC namespace:

```sh
unshare -i sh -c 'mkdir -p /tmp/bfs2 && mount -t binder binder /tmp/bfs2 \
                  && ls /tmp/bfs2 | grep -q binder-control'
```

Observed:

```text
M4189E_STEP_OK=binder_namespace
```

Full Binder evidence is in `BINDER_RUNTIME_RESULTS.md` §7.

---

## 6. Configured but Not Exercised

The kernel config contains the following; they are **not** claimed as tested:

| Feature | Config value | 9E test |
|---------|--------------|---------|
| PID namespace | `CONFIG_PID_NS=y` | not separately unshared |
| UTS namespace | `CONFIG_UTS_NS=y` | not separately unshared |
| Network namespace | `CONFIG_NET_NS=y` | not separately unshared |
| Device cgroup controller | `CONFIG_CGROUP_DEVICE=y` | controller mounted, no device rule applied |
| Seccomp filter | `CONFIG_SECCOMP=y`, `CONFIG_SECCOMP_FILTER=y` | no filter installed |
| Bridge / veth | `CONFIG_BRIDGE=y`, `CONFIG_VETH=y` | no bridge or veth pair created |

The guest did record:

```text
M4189E: seccomp=Seccomp:	0
```

which is expected because no seccomp filter was installed; it is **not**
evidence that seccomp filtering works. It is recorded as informational only.

This is deliberate: M4.18.9E is the disposable-VM kernel gate, not the
container security milestone. Creating bridges/veths and enforcing device or
seccomp policy belongs to M4.18.9F and requires its own authorization.

---

## 7. Results

| Check | Marker | Result | Evidence |
|-------|--------|--------|----------|
| User namespace + UID 0 map | `user_namespace` | **PASS** | `id -u` = 0 inside |
| Mount namespace + tmpfs | `mount_namespace` | **PASS** | mount succeeded |
| Cgroup v2 mount | `cgroup2_memcg` | **PASS** | `cgroup.controllers` read |
| Memory controller present | `cgroup2_memcg` | **PASS** | `memory` in controllers |
| IPC namespace + BinderFS | `binder_namespace` | **PASS** | second binderfs mounted |
| PID/UTS/NET unshare | — | **NOT TESTED** | configured only |
| Device cgroup rules | — | **NOT TESTED** | configured only |
| Seccomp filter | — | **NOT TESTED** | `Seccomp: 0` recorded |
| Bridge/veth | — | **NOT TESTED** | configured only |

---

## 8. Verdict

| Question | Verdict |
|----------|---------|
| Do user namespaces work? | **YES — runtime** |
| Do mount namespaces work? | **YES — runtime** |
| Does cgroup v2 mount with memory? | **YES — runtime** |
| Does BinderFS work per IPC namespace? | **YES — runtime** |
| Is the full container isolation model proved? | **NO — M4.18.9F** |
| Are all configured namespace types exercised? | **NO — partial coverage stated** |

**Namespace/cgroup runtime result: PASS for the tested prerequisites, with
unexercised features listed rather than assumed.**
