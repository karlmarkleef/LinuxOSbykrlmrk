# Security and Credentials (Milestone 4.8)

## Overview

This document describes the security model and credential handling for the Restic backup subsystem in Mark Linux.

## Security Principles

### Core Principles

1. **No secrets in source code** - Passwords, keys, tokens never in repo
2. **No credentials in logs** - Output sanitized before logging
3. **No plaintext in config files** - Config references credential sources
4. **Least privilege** - Backup user minimal permissions
5. **Defense in depth** - Multiple credential providers, fallback chain
6. **Audit trail** - All credential access logged (without values)

## Credential Management

### Credential Provider Chain

The system tries providers in order until one succeeds:

1. **Environment Variables** (highest priority)
   - `RESTIC_PASSWORD` - Direct password
   - `RESTIC_PASSWORD_COMMAND` - Command to execute

2. **Password Command** (configured)
   - Path: `/usr/lib/mark/backup/get-password.sh`
   - Executes, captures stdout
   - Exit code 0 = success, non-zero = failure

3. **Keyfile** (recovery/fallback)
   - Path: `/etc/mark/backup/keys/<repo-hash>.key`
   - Permissions: 0600 (Unix)
   - Created by admin during setup

4. **System Keyring** (optional, Linux only)
   - Service: `mark-backup`
   - Attributes: `repository=<repo-url>`, `user=mark-backup`
   - Requires `keyring` feature flag

### Credential Provider Implementation

```rust
#[derive(Debug, Clone)]
pub enum CredentialProvider {
    Environment,
    Command(String),
    Keyfile(std::path::PathBuf),
}

impl CredentialProvider {
    pub fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        match self {
            CredentialProvider::Environment => Self::get_password_env(config),
            CredentialProvider::Command(cmd) => Self::get_password_command(cmd, config),
            CredentialProvider::Keyfile(dir) => Self::get_password_keyfile(dir, config),
        }
    }
}
```

### Composite Provider

```rust
#[derive(Clone, Default)]
pub struct CompositeCredentialProvider {
    providers: Vec<CredentialProvider>,
}

impl CompositeCredentialProvider {
    pub fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        for provider in &self.providers {
            match provider.get_password(config) {
                Ok(password) => return Ok(password),
                Err(e) => {
                    tracing::debug!("Credential provider failed: {}", e);
                    continue;
                }
            }
        }
        Err(BackupError::InvalidCredentials("All credential providers failed".to_string()))
    }
}
```

## Configuration

### Backup Configuration

```toml
# /etc/mark/backup.toml
[backup]
repository = "/mnt/backup"
password_command = "/usr/lib/mark/backup/get-password.sh"
compression = "zstd"
exclude_file = "/etc/mark/backup/excludes.txt"
paths = "/ /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai"

[credentials]
password_command = "/usr/lib/mark/backup/get-password.sh"
keyring_service = "mark-backup"
use_keyring = true
```

### Environment File

```bash
# /etc/mark/backup.env
# DO NOT store passwords directly!
# Use password_command instead

# AWS credentials for S3 repositories
# AWS_ACCESS_KEY_ID=your-access-key
# AWS_SECRET_ACCESS_KEY=your-secret-key

# SFTP credentials
# RESTIC_SFTP_USER=backup-user

# Additional restic options
# RESTIC_COMPRESSION=zstd
# RESTIC_PACK_SIZE=16
```

### Password Command Script

```bash
#!/bin/bash
# /usr/lib/mark/backup/get-password.sh
# Restic password retrieval script
# This script should be customized for your environment

set -euo pipefail

# Try keyring first
if command -v secret-tool >/dev/null 2>&1; then
    password=$(secret-tool lookup service mark-backup repository "$(crudini --get /etc/mark/backup.toml backup repository | tr -d ' \"')" 2>/dev/null || true)
    if [[ -n "$password" ]]; then
        echo "$password"
        exit 0
    fi
fi

# Try environment variable
if [[ -n "${RESTIC_PASSWORD:-}" ]]; then
    echo "$RESTIC_PASSWORD"
    exit 0
fi

# Try keyfile
keyfile="/etc/mark/backup/keys/$(crudini --get /etc/mark/backup.toml backup repository | tr -d ' \"' | sha256sum | cut -d' ' -f1).key"
if [[ -f "$keyfile" ]]; then
    cat "$keyfile"
    exit 0
fi

# Fallback: prompt user (not suitable for automated runs)
if [[ -t 0 ]]; then
    read -rsp "Enter restic password: " password
    echo
    echo "$password"
    exit 0
fi

# No password found
echo "ERROR: No password source available" >&2
exit 1
```

## Keyfile Management

### Keyfile Structure

```
/etc/mark/backup/keys/
├── <repo-hash>.key          # Password file (0600)
└── README.md                # Documentation
```

### Keyfile Operations

```bash
# Generate keyfile for repository
REPO="/mnt/backup"
REPO_HASH=$(echo -n "$REPO" | sha256sum | cut -d' ' -f1)
KEYFILE="/etc/mark/backup/keys/${REPO_HASH}.key"

mkdir -p /etc/mark/backup/keys
chmod 700 /etc/mark/backup/keys

# Generate strong password
PASSWORD=$(openssl rand -base64 32)
echo "$PASSWORD" > "$KEYFILE"
chmod 600 "$KEYFILE"

# Initialize repository with password
RESTIC_PASSWORD="$PASSWORD" restic init --repo "$REPO"
```

### Keyfile Permissions

```bash
# Directory: 700 (owner only)
chmod 700 /etc/mark/backup/keys

# Keyfiles: 600 (owner read/write only)
chmod 600 /etc/mark/backup/keys/*.key

# Ownership: root:root
chown root:root /etc/mark/backup/keys
chown root:root /etc/mark/backup/keys/*
```

## System Keyring (Linux)

### Requirements

- `libsecret` / `gnome-keyring` or compatible
- `secret-tool` command available
- `keyring` feature enabled in Cargo.toml

### Keyring Operations

```bash
# Store password
secret-tool store --label="Mark Backup Repository" \
    service mark-backup \
    repository "/mnt/backup" \
    user mark-backup

# Retrieve password
secret-tool lookup service mark-backup repository "/mnt/backup"

# Delete password
secret-tool clear service mark-backup repository "/mnt/backup"
```

### Keyring Integration (Optional Feature)

```toml
# Cargo.toml
[features]
default = []
keyring = ["secret-service"]
```

```rust
#[cfg(all(target_os = "linux", feature = "keyring"))]
pub struct KeyringCredentialProvider {
    service: String,
}

#[cfg(all(target_os = "linux", feature = "keyring"))]
impl CredentialProvider for KeyringCredentialProvider {
    fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        // Use secret-service crate
        // ...
    }
}
```

## Repository Credentials

### S3-Compatible (AWS, MinIO, etc.)

```bash
# Credentials via environment
export AWS_ACCESS_KEY_ID=...
export AWS_SECRET_ACCESS_KEY=...
export AWS_DEFAULT_REGION=us-east-1

# Or use ~/.aws/credentials
```

```bash
restic init --repo s3:bucket/backups --option s3.region=us-east-1
```

### SFTP

```bash
# SSH key authentication (recommended)
restic init --repo sftp:user@host:/path/to/repo

# Password authentication (not recommended)
export RESTIC_PASSWORD=...
restic init --repo sftp:user@host:/path/to/repo
```

### Repository Password

- Stored in keyring/keyfile/env
- Never in config file
- Rotated annually via `restic key add/remove`

## Security Hardening

### Service Hardening

```ini
# mark-backup-daily.service
[Service]
Type=oneshot
ExecStart=/usr/bin/mark-backup backup daily
EnvironmentFile=-/etc/mark/backup.env
StandardOutput=journal
StandardError=journal

# Security
NoNewPrivileges=yes
PrivateTmp=yes
ProtectSystem=strict
ProtectHome=yes
ReadWritePaths=/var/lib/mark/backup /mnt/backup /etc/mark

# Resources
MemoryMax=2G
CPUQuota=50%
```

### File Permissions

```bash
# Config files
chmod 640 /etc/mark/backup.toml
chmod 640 /etc/mark/backup.env
chown root:mark-backup /etc/mark/backup.toml /etc/mark/backup.env

# Keyfiles
chmod 700 /etc/mark/backup/keys
chmod 600 /etc/mark/backup/keys/*.key
chown root:mark-backup /etc/mark/backup/keys

# Scripts
chmod 750 /usr/lib/mark/backup/*.sh
chown root:mark-backup /usr/lib/mark/backup/*.sh

# Binary
chmod 755 /usr/bin/mark-backup
chown root:root /usr/bin/mark-backup
```

### User/Group

```bash
# Create backup user/group
groupadd -r mark-backup
useradd -r -g mark-backup -s /sbin/nologin -d /var/lib/mark/backup mark-backup

# Backup directories
mkdir -p /var/lib/mark/backup
chown mark-backup:mark-backup /var/lib/mark/backup
chmod 750 /var/lib/mark/backup
```

## Audit Logging

### Credential Access Logging

```rust
impl CredentialProvider {
    fn get_password(&self, config: &BackupConfig) -> BackupResult<String> {
        tracing::info!(
            provider = ?self,
            repo = %config.backup.repository,
            "Requesting credential"
        );
        // ... implementation
    }
}
```

### Audit Log Format

```json
{
  "timestamp": "2026-11-24T02:00:00Z",
  "event": "credential_access",
  "provider": "keyfile",
  "repository": "/mnt/backup",
  "success": true,
  "duration_ms": 5
}
```

### Log Sanitization

```rust
impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            BackupError::InvalidCredentials(_) => {
                write!(f, "Invalid credentials")
            }
            BackupError::CredentialStorage(msg) => {
                write!(f, "Credential storage error")  // Don't log details
            }
            // ... other variants
        }
    }
}
```

## Password Rotation

### Annual Rotation

```bash
# 1. Add new key
restic key add --repo /mnt/backup

# 2. Verify new key works
restic snapshots --repo /mnt/backup

# 3. Remove old key (after grace period)
restic key remove <old-key-id> --repo /mnt/backup

# 3. Update keyfile
NEW_PASSWORD=$(restic key list --repo /mnt/backup | grep "current" | awk '{print $NF}')
echo "$NEW_PASSWORD" > /etc/mark/backup/keys/<hash>.key
```

### Rotation Schedule

| Frequency | Action |
|-----------|--------|
| Annual | Add new key, remove old |
| On compromise | Immediate rotation |
| Staff change | Immediate rotation |

## Backup User Permissions

### Minimal Required Permissions

| Resource | Permission |
|----------|------------|
| `/mnt/backup` | Read/Write |
| `/etc/mark/backup/` | Read |
| `/var/lib/mark/backup/` | Read/Write |
| `/usr/lib/mark/backup/*.sh` | Execute |
| `/usr/bin/mark-backup` | Execute |
| `/usr/bin/restic` | Execute |

### Sudoers (if needed)

```sudoers
# /etc/sudoers.d/mark-backup
mark-backup ALL=(root) NOPASSWD: /usr/bin/restic
mark-backup ALL=(root) NOPASSWD: /usr/bin/mark-backup
```

## Incident Response

### Credential Compromise

1. **Immediate**: Rotate all passwords/keys
2. **Audit**: Check access logs for unauthorized access
3. **Rotate**: `restic key add`, then `restic key remove`
4. **Update**: All keyfiles, keyring entries
5. **Audit**: Verify no unauthorized snapshots created
6. **Document**: Incident report with timeline

### Lost Password Recovery

```bash
# If keyfile exists
restic key list --repo /mnt/backup --password-file /etc/mark/backup/keys/keyfile

# If key in keyring
restic key list --repo /mnt/backup

# If all keys lost: DATA IS UNRECOVERABLE
# Prevention: Store password in multiple secure locations
```

## Compliance

### Standards

| Standard | Requirement | Implementation |
|----------|-------------|----------------|
| **GDPR** | Data protection by design | Encryption at rest, access controls |
| **SOC 2** | Access controls | Least privilege, audit logging |
| **ISO 27001** | Key management | Rotation, revocation, audit |
| **PCI DSS** | Encryption | AES-256 (restic default) |

### Audit Requirements

| Requirement | Implementation |
|-------------|----------------|
| Access logging | All credential access logged |
| Key rotation | Annual, documented |
| Access review | Quarterly |
| Incident response | Documented procedure |

## Best Practices

1. **Never hardcode passwords** - Use credential providers
2. **Rotate annually** - `restic key add/remove`
3. **Use keyring** - When available on Linux
4. **Protect keyfiles** - 0600 permissions, root ownership
4. **Monitor access** - Audit all credential access
5. **Test recovery** - Quarterly restore tests
6. **Document procedures** - For incident response
7. **Separate environments** - Different keys per repo
8. **Use strong passwords** - 20+ chars, generated
9. **Limit access** - Least privilege principle
10. **Document everything** - Recovery depends on it