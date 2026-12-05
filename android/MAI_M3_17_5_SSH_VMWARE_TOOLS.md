# MAI M3.17.5 — SSH and VMware Tools Recovery

**Status:** PARTIAL — VM BOOTS, SSH CONNECTIVITY NEEDS DEBUG  
**Date:** 2026-11-21  
**VM:** `marklinux-main` (`H:\LinuxOSbykrlmrk\MAI/VMs/marklinux-main/marklinux-main.vmx`)

---

## 1. Network Configuration

| Field | Value |
|-------|-------|
| Network adapter | e1000, NAT |
| DHCP-assigned IP | 172.19.163.52/20 |
| Gateway | 172.19.16.1 (derived from /20) |
| Static IP configured | 192.168.84.175/24 (not active — DHCP overrides) |

### Network Configuration File (`/etc/systemd/network/20-eth0.network`)

```
[Match]
Name=e*

[Network]
Address=192.168.84.175/24
Gateway=192.168.84.1
DNS=192.168.84.1
```

**Issue:** systemd-networkd with DHCP is overriding the static IP configuration. The VM receives 172.19.163.52/20 via DHCP instead of the configured static 192.168.84.175/24.

---

## 2. SSH Service Status

| Check | Result |
|-------|--------|
| sshd.service enabled | YES |
| sshd.service active | YES (per boot log) |
| ListenAddress | 0.0.0.0 |
| PermitRootLogin | yes |
| PasswordAuthentication | yes (default) |
| Host keys | All present (RSA, ECDSA, ED25519, MLDSA44) |
| SSH connection to 172.19.163.52:22 | REFUSED |
| Ping to 172.19.163.52 | PASS |

### sshd_config Excerpt

```
#Port 22
#ListenAddress 0.0.0.0  -> CHANGED TO: ListenAddress 0.0.0.0
PermitRootLogin yes
UsePAM yes
```

### sshd.service Drop-ins

None found.

---

## 3. VMware Tools Status

| Component | Status |
|-----------|--------|
| vmtoolsd.service enabled | YES |
| vmtoolsd.service active | YES (per boot log) |
| VMware Tools version | open-vm-tools (Arch package) |
| Guest tools heartbeat | Working (per vmware.log) |

### vmtoolsd.service

```
[Unit]
Description=Open Virtual Machine Tools (VMware Tools)
ConditionVirtualization=vmware
After=network-online.target

[Service]
ExecStart=/usr/bin/vmtoolsd

[Install]
WantedBy=multi-user.target
```

**Issue:** Previously had `After=display-manager.service` which was incorrect for a headless VM. Changed to `After=network-online.target` during M3.15.3.

---

## 4. SSH Connectivity Issue — Investigation

**Symptom:** `ssh root@172.19.163.52` returns "Connection refused"

**Possible causes:**
1. `Type=notify-reload` in sshd.service may not properly signal readiness
2. sshd may crash after systemd reports success
3. PAM configuration issue
4. Host key permission issue

**Workaround needed:** Log into VM via serial console or fix sshd configuration.

**Boot log evidence:**
```
[  OK  ] Finished SSH Key Generation.
         Starting OpenSSH Daemon...
[  OK  ] Started OpenSSH Daemon.
[  OK  ] Reached target SSH Access Available.
```

sshd appears to start successfully according to systemd, but connections are refused.

---

## 5. Files Created

- `android/MAI_M3_17_5_SSH_VMWARE_TOOLS.md` — this document

No source code changes.