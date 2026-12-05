# Self-Hosted Runner Setup for Mark Linux CI

## Overview

GitHub Actions hosted runners do not support KVM or have full device-mapper/udev capabilities needed for:
- UEFI/BIOS boot validation with KVM acceleration
- Real LVM operations (device node creation)
- Hardware-accelerated boot tests

This document describes how to set up a self-hosted runner on bare-metal Linux with the required capabilities.

**⚠️ SECURITY WARNING:** This runner will have elevated privileges. DO NOT run untrusted pull request workflows on this runner. The privileged workflows (`privileged-tests.yml`) are triggered ONLY by `workflow_dispatch` (manual dispatch) to prevent untrusted code execution.

---

## Hardware Requirements

- x86_64 CPU with virtualization extensions (Intel VT-x / AMD-V)
- Minimum 8 GB RAM (16 GB recommended for QEMU)
- 50 GB free disk space for test images
- Bare-metal Linux (not nested VM)

## Software Requirements

### Base System
```bash
# Ubuntu 22.04/24.04 or Arch Linux
# Kernel with KVM and device-mapper modules
sudo apt-get update
sudo apt-get install -y \
  qemu-system-x86 \
  ovmf \
  grub-efi-amd64-bin \
  grub-pc-bin \
  xorriso \
  dosfstools \
  e2fsprogs \
  lvm2 \
  util-linux \
  coreutils \
  findutils \
  sed \
  gawk \
  grep \
  bc \
  xz-utils \
  zstd \
  pigz \
  cpio \
  libssl-dev \
  pkg-config
```

### Kernel Modules (ensure loaded)
```bash
# Add to /etc/modules-load.d/kvm.conf
kvm
kvm_intel
kvm_amd
dm_mod
dm_snapshot
dm_thin_pool
dm_thin_pool_metadata
loop
```

Load modules:
```bash
sudo modprobe kvm_intel
# or
sudo modprobe kvm_amd
sudo modprobe dm_mod dm_snapshot dm_thin_pool dm_thin_pool_metadata loop
```

### Udev Rules for LVM
```bash
# /etc/udev/rules.d/99-lvm.rules
KERNEL=="dm-*", ACTION=="add", ENV{SYSTEMD_READY}="0", RUN+="/usr/bin/lvm vgscan --mknodes --ignorelockingfailure"
KERNEL=="dm-*", ACTION=="change", ENV{SYSTEMD_READY}="0", RUN+="/usr/bin/lvm vgscan --mknodes --ignorelockingfailure"
```

Apply rules:
```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
```

### Sudo Configuration for Runner
```bash
# /etc/sudoers.d/github-runner
# RESTRICTED: Only specific commands needed for CI
github-runner ALL=(ALL) NOPASSWD: \
  /usr/bin/losetup, \
  /usr/bin/mount, \
  /usr/bin/umount, \
  /usr/sbin/pvcreate, \
  /usr/sbin/vgcreate, \
  /usr/sbin/vgremove, \
  /usr/sbin/lvcreate, \
  /usr/sbin/lvremove, \
  /usr/sbin/lvconvert, \
  /usr/sbin/pvremove, \
  /usr/sbin/sgdisk, \
  /usr/sbin/mkfs.fat, \
  /usr/sbin/mkfs.ext4, \
  /usr/sbin/mkswap, \
  /usr/sbin/grub-install, \
  /usr/bin/dmsetup, \
  /usr/bin/qemu-system-x86_64, \
  /usr/bin/kvm-ok
```

---

## GitHub Runner Setup

### 1. Create Runner User
```bash
sudo useradd -m -s /bin/bash github-runner
sudo usermod -aG kvm,plugdev github-runner
# DO NOT add to 'disk' group - use specific sudo permissions instead
```

### 2. Download and Configure Runner
```bash
# As github-runner user
cd /home/github-runner
mkdir actions-runner && cd actions-runner
curl -o actions-runner-linux-x64-2.317.0.tar.gz -L https://github.com/actions/runner/releases/download/v2.317.0/actions-runner-linux-x64-2.317.0.tar.gz
tar xzf actions-runner-linux-x64-2.317.0.tar.gz

# Configure (run as github-runner)
# Use GitHub Actions secret for token, NOT plaintext
./config.sh --url https://github.com/karlmarkleef/LinuxOSbykrlmrk --token ${RUNNER_TOKEN}
```

### 3. Install as Service
```bash
# As root
sudo ./svc.sh install github-runner
sudo ./svc.sh start
```

### 4. Add Runner Labels
When configuring, add these labels:
- `self-hosted`
- `linux`
- `x64`
- `kvm`
- `lvm`
- `mark-linux`

---

## Workflow Configuration

The privileged workflows (`privileged-tests.yml`) use these labels:

```yaml
# For jobs requiring KVM:
jobs:
  uefi-boot-kvm:
    runs-on: [self-hosted, linux, kvm]
    
  bios-boot-kvm:
    runs-on: [self-hosted, linux, kvm]
    
  lvm-operational:
    runs-on: [self-hosted, linux, lvm]
```

**Trigger:** Only `workflow_dispatch` (manual) - NEVER `workflow_run` or `pull_request`.

---

## Verification Checklist

After setup, run these verification commands on the runner:

```bash
# Check KVM
ls -la /dev/kvm
kvm-ok

# Check LVM
lvm version
dmsetup version
ls -la /dev/mapper/

# Check udev
udevadm info --query=all --name=/dev/mapper/control

# Check QEMU
qemu-system-x86_64 --version
ls /usr/share/edk2/x64/OVMF*.fd

# Test loop device
sudo losetup -f --show /dev/zero
sudo losetup -d /dev/loop0

# Test KVM boot (quick test)
qemu-system-x86_64 -accel kvm -cpu host -m 512M -nographic -display none -monitor none -serial stdio -drive file=/dev/zero,format=raw,if=virtio -boot d -no-reboot -display none -serial stdio -object rng-random,filename=/dev/urandom,id=rng0 -device virtio-rng-pci,rng=rng0 -M q35 -kernel /boot/vmlinuz-$(uname -r) -initrd /boot/initrd.img-$(uname -r) -append "console=ttyS0" -serial mon:stdio
# Should start booting (Ctrl+A X to exit)
```

---

## Security Considerations

1. **Runner Isolation**: Runner MUST be on dedicated hardware or isolated VM. NO other workloads.
2. **Network**: Runner MUST have restricted network access (only GitHub API: `api.github.com`, `github.com`, `objects.githubusercontent.com`).
3. **Disk Images**: All test images in `/tmp/` or dedicated partition. Cleanup after each job.
4. **Secrets**: NO secrets on runner. Use GitHub Actions secrets for runner token.
5. **Cleanup**: Runner MUST clean `/tmp/*.img` after each job (enforced by workflow `trap`).
5. **Pull Request Restriction**: NEVER run pull request workflows on this runner. Only `workflow_dispatch`.
6. **Sudo Restrictions**: Only specific commands allowed via sudoers. NO broad NOPASSWD.
7. **Groups**: Only `kvm` and `plugdev`. NOT `disk` group.
7. **Token Security**: Use GitHub Actions secret for runner token. NEVER hardcode.

---

## Monitoring

Add monitoring for:
- Runner health (GitHub Actions shows runner status)
- Disk space (`df -h /tmp`)
- Memory usage
- Runner version updates

---

## Troubleshooting

### KVM Not Working
```bash
# Check kernel modules
lsmod | grep kvm
sudo modprobe kvm_intel
# or
sudo modprobe kvm_amd

# Check BIOS virtualization enabled
dmesg | grep -i kvm
```

### LVM Device Nodes Not Created
```bash
# Check udev
sudo udevadm trigger
sudo udevadm settle

# Check lvm config
cat /etc/lvm/lvm.conf | grep -A5 "activation"

# Manual scan
sudo lvm vgscan --mknodes
sudo vgchange -ay
```

### Loop Device Issues
```bash
# Increase loop devices
echo "options loop max_loop=256" | sudo tee /etc/modprobe.d/loop.conf
sudo update-initramfs -u
sudo reboot
```

---

## Cost Estimation

| Component | Estimate |
|-----------|----------|
| Bare-metal server (4c/16GB/500GB NVMe) | $50-100/mo (cloud) or $500-1000 one-time (on-prem) |
| Electricity/cooling | $10-20/mo |
| Maintenance | 2-4 hrs/month |

---

## Integration with GitHub Actions

Once runner is registered, update `.github/workflows/privileged-tests.yml` uses the correct labels (already configured):

```yaml
runs-on: [self-hosted, linux, kvm]  # for UEFI/BIOS boot
runs-on: [self-hosted, linux, lvm]  # for LVM tests
```

---

## Alternative: Cloud Providers with Nested Virtualization

If bare-metal not available, use cloud instances with nested virtualization:

| Provider | Instance Type | Nested KVM |
|----------|---------------|------------|
| AWS | c5.metal, m5.metal | ✅ |
| GCP | n2-standard-8 (nested) | ✅ |
| Azure | Dsv3/Dsv4 series | ✅ |

Note: Nested KVM has performance overhead. Bare-metal preferred.

---

## Next Steps

1. Provision bare-metal server
2. Install base OS (Ubuntu 24.04 LTS or Arch)
3. Configure kernel modules, udev, sudo
4. Create github-runner user
5. Register self-hosted runner with GitHub (use secret for token)
6. Test all capabilities
6. Update workflow to use self-hosted labels (already done)
7. Run full CI pipeline

---

## References

- [GitHub Actions Self-Hosted Runners](https://docs.github.com/en/actions/hosting-your-own-runners)
- [QEMU KVM on GitHub Actions](https://github.com/actions/virtual-environments/issues/1743)
- [LVM in CI](https://github.com/actions/runner-images/issues/3224)