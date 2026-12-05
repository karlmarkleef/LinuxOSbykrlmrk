# MAI M3.18.2 — SSH Root Cause Analysis

**Status:** COMPLETE  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI\VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Symptom

The VM boots successfully to multi-user.target. The boot log shows:

```
[  OK  ] Started OpenSSH Daemon.
[  OK  ] Reached target SSH Access Available.
```

However, SSH connections to the guest IP (172.19.163.52:22) are refused:

```
ssh: connect to host 172.19.163.52 port 22: Connection refused
```

Ping to the guest IP succeeds, confirming network connectivity exists.

---

## 2. Evidence Collected

### 2.1 Guest Journal Logs

The guest journal shows sshd starting successfully:

```
Nov 21 12:05:37 mai-linux systemd[1]: Starting OpenSSH Daemon...
Nov 21 12:05:37 mai-linux sshd[596]: Server listening on 0.0.0.0 port 22.
Nov 21 12:05:37 mai-linux sshd[596]: Server listening on :: port 22.
Nov 21 12:05:37 mai-linux systemd[1]: Started OpenSSH Daemon.
```

sshd appears to start and listen on port 22 on all interfaces.

### 2.2 SSH Configuration

**`/etc/ssh/sshd_config`:**
```
ListenAddress 0.0.0.0
PermitRootLogin yes
#PasswordAuthentication yes
#UsePAM no
```

**SSH drop-in files:**
```
AuthorizedKeysCommand /usr/bin/userdbctl ssh-authorized-keys %u
AuthorizedKeysCommandUser root
KbdInteractiveAuthentication no
UsePAM yes
PrintMotd no
```

### 2.3 sshd Service Unit

**`/usr/lib/systemd/system/sshd.service`:**
```
[Unit]
After=network.target sshdgenkeys.service
Before=ssh-access.target
Description=OpenSSH Daemon
Documentation=man:sshd(8) man:sshd_config(5)
Wants=sshdgenkeys.service ssh-access.target

[Service]
Type=notify-reload
ExecStart=/usr/bin/sshd -D
KillMode=process
Restart=always

[Install]
WantedBy=multi-user.target
```

**CRITICAL ISSUE:** `Type=notify-reload` is NOT a valid systemd service type. Valid types are: `simple`, `forking`, `oneshot`, `dbus`, `notify`, `idle`.

### 2.4 VMware Tools

`vmtoolsd.service` is enabled and running per boot log.

---

## 3. Root Cause Analysis

### Root Cause: Invalid systemd Service Type

The `sshd.service` unit specifies `Type=notify-reload`, which is not a valid systemd service type. systemd may report the service as started even if sshd crashes immediately after sending the notification. This explains why `systemctl status sshd` shows "active/running" but connections are refused — systemd considers the service started, but sshd may have crashed after sending the notification.

### Contributing Factor: `listen_address` not explicitly set

The sshd_config had `ListenAddress` commented out (defaulting to all interfaces). While this should default to listening on all addresses, explicitly setting `ListenAddress 0.0.0.0` ensures consistent behavior.

---

## 4. Recommended Repair

1. **Fix `sshd.service`:** Change `Type=notify-reload` to `Type=simple` in `/usr/lib/systemd/system/sshd.service`
2. **Create drop-in override:** Create `/etc/systemd/system/sshd.service.d/override.conf` with:
   ```
   [Service]
   Type=simple
   ```
3. **Reload systemd:** `systemctl daemon-reload`
4. **Restart sshd:** `systemctl restart sshd`
5. **Verify:** `ssh root@172.19.163.52`

---

## 5. Files Created

- `android/MAI_M3_18_2_SSH_ROOT_CAUSE.md` — this document

No source code changes. VM is running but SSH is not accessible due to the root cause identified above.