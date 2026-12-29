# M4.18.9F — UID/GID Mapping Proposal

**Status:** PROPOSAL — requires authorization to modify `/etc/subuid` and `/etc/subgid`.

## Current State (DEFECT)

Both `/etc/subuid` and `/etc/subgid` contain overlapping ranges:

```
karlmark1337:100000:65536
root:100000:65536
```

The same range `100000–165535` is assigned to two different users. This means:
- If both users create unprivileged containers, UID/GID mappings will conflict.
- Container isolation is broken: processes in one container could map to the
  same host UIDs as another container.

## Proposed Fix

Assign non-overlapping ranges:

### /etc/subuid
```
karlmark1337:100000:65536
root:200000:65536
```

### /etc/subgid
```
karlmark1337:100000:65536
root:200000:65536
```

### Rationale

| User | Range | Purpose |
|------|-------|---------|
| `karlmark1337` | 100000–165535 | Primary user; unprivileged containers (marklinux-android) |
| `root` | 200000–265535 | System containers, future service isolation |

The gap between 165536 and 199999 provides room for additional users without
reassignment.

## Container UID Mapping

For the `marklinux-android` container running as `karlmark1337`:

```
lxc.idmap = u 0 100000 65536
lxc.idmap = g 0 100000 65536
```

This maps:
- Container UID 0 (root) → Host UID 100000
- Container UID 1–65535 → Host UID 100001–165535
- Container GID 0 (root) → Host GID 100000
- Container GID 1–65535 → Host GID 100001–165535

Android's internal UIDs (app UIDs start at 10000, system at 1000) will map to
host UIDs 110000+ and 101000+ respectively, well within the allocated range.

## Verification Steps (after authorization)

1. Back up current files:
   ```bash
   cp /etc/subuid /etc/subuid.bak.$(date +%Y%m%d)
   cp /etc/subgid /etc/subgid.bak.$(date +%Y%m%d)
   ```

2. Apply new ranges (using `usermod` or direct edit):
   ```bash
   usermod --add-subuids 100000-165535 karlmark1337
   usermod --add-subuids 200000-265535 root
   usermod --add-subgids 100000-165535 karlmark1337
   usermod --add-subgids 200000-265535 root
   ```
   Then remove the duplicate entries manually.

3. Verify:
   ```bash
   cat /etc/subuid
   cat /etc/subgid
   # No overlapping ranges should exist
   ```

4. Test unprivileged container creation with the new mappings.

## Risk Assessment

- **Low risk:** The current container is privileged and does not use subuid/subgid.
- **No runtime impact** on the running container from this change alone.
- **Future impact:** Required before converting to unprivileged container.
- **Rollback:** Restore from backup files.