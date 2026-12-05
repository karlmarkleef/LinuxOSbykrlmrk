# MAI Backup Integration (Milestone 4.8)

## Overview

This document describes the integration between the MAI (Mark Android Integration) subsystem and the Restic backup system in Mark Linux.

## MAI Data Separation

### Architecture

```
MAI Data LV (lv-mai-data, thick LV)
├── /var/lib/mark/mai/           # Mount point
│   ├── user-data/               # Android user data
│   ├── app-data/                # Android app data
│   └── system-data/             # Android system data
```

### Separation Verification

The backup system verifies MAI data separation before each backup:

```rust
fn verify_mai_separation() -> Result<bool, SnapshotError> {
    // Check that MAI data LV exists and is separate from root
    let output = run_command("lvs", &[
        "--noheadings", "-o", "lv_name",
        "--select", &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST)
    ])?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    // Check it's a thick LV, not thin
    let output = run_command("lvs", &[
        "--noheadings", "-o", "lv_attr",
        "--select", &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST)
    ])?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    let attr = output.1.trim();
    // Thick LV attr starts with 'l' or similar, thin starts with 'V'
    let is_thick = !attr.starts_with('V');

    Ok(is_thick)
}
```

### MAI Data Paths

- **Mount point**: `/var/lib/mark/mai`
- **LV path**: `/dev/mark-vg/lv-mai-data`
- **LV name**: `lv-mai-data` (thick LV in `mark-vg`)
- **Backup path**: Included in default backup paths

## MAI Checkpoint Coordination

### Checkpoint Types

| Checkpoint | Trigger | Purpose |
|------------|---------|---------|
| Pre-backup | Before backup | Ensure MAI data consistency |
| Post-backup | After backup | Verify MAI data integrity |
| Scheduled | Timer | Periodic consistency check |
| Manual | User request | On-demand checkpoint |

### Checkpoint Request Flow

```rust
// 1. Request MAI checkpoint before backup
let checkpoint = request_mai_checkpoint(snapshot_id).await?;

if let Some(cp) = checkpoint {
    // Tag backup with checkpoint ID
    cmd.arg("--tag").arg(format!("mai-checkpoint-{}", cp.checkpoint_id));
}

// 2. Execute backup with MAI data included
restic backup \
    --tag "mai-checkpoint-<id>" \
    /var/lib/mark/mai

// 3. Verify MAI data in backup
restic ls <snapshot-id> --repo <repo> | grep mai
```

### MAI Checkpoint Provider Trait

```rust
#[async_trait::async_trait]
pub trait MaiCheckpointProvider: Send + Sync {
    /// Create a checkpoint of MAI data.
    async fn create_checkpoint(&self, request: MaiCheckpointRequest) -> Result<MaiCheckpointResult, SnapshotError>;

    /// Restore from a checkpoint.
    async fn restore_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError>;

    /// List available checkpoints.
    async fn list_checkpoints(&self) -> Result<Vec<MaiCheckpointResult>, SnapshotError>;

    /// Delete a checkpoint.
    async fn delete_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError>;

    /// Check if provider is available.
    fn is_available(&self) -> bool;
}
```

### Default Provider (Stub)

The default provider returns `MaiCheckpointUnavailable` - actual implementation required for production.

```rust
pub struct DefaultMaiProvider;

impl DefaultMaiProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for DefaultMaiProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl MaiCheckpointProvider for DefaultMaiProvider {
    async fn create_checkpoint(&self, _request: MaiCheckpointRequest) -> Result<MaiCheckpointResult, SnapshotError> {
        Err(SnapshotError::MaiCheckpointUnavailable)
    }
    // ... other methods return unavailable
}
```

## MAI Data Backup

### Backup Inclusion

MAI data is included in the default backup paths:

```toml
[backup]
paths = "/ /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai"
```

### Backup Tags

MAI data is tagged for identification and retention:

```bash
restic backup \
    --tag "daily" \
    --tag "snapshot-<uuid>" \
    --tag "mai-checkpoint-<checkpoint-id>" \
    /var/lib/mark/mai
```

### MAI Retention

MAI checkpoints follow the standard backup retention policy:

| Category | Retention |
|----------|-----------|
| Daily | 14 days |
| Weekly | 8 weeks |
| Monthly | 12 months |

Protected by tag: `mai-checkpoint`

## MAI Checkpoint Status

### Status Enum

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaiCheckpointStatus {
    NotRequested,
    InProgress,
    Completed,
    Failed,
    Unsupported,
}
```

### Result Structure

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaiCheckpointResult {
    pub checkpoint_id: String,
    pub status: MaiCheckpointStatus,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub size_bytes: u64,
    pub error_message: Option<String>,
}
```

### Request Structure

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaiCheckpointRequest {
    pub checkpoint_id: String,
    pub description: Option<String>,
    pub include_user_data: bool,
    pub include_app_data: bool,
    pub dry_run: bool,
}
```

## MAI Checkpoint Manager

### Manager Structure

```rust
pub struct MaiCheckpointManager {
    provider: Box<dyn MaiCheckpointProvider>,
}

impl MaiCheckpointManager {
    pub fn new(provider: Box<dyn MaiCheckpointProvider>) -> Self {
        Self { provider }
    }

    pub fn with_default_provider() -> Self {
        Self::new(Box::new(DefaultMaiProvider::new()))
    }
}
```

### Checkpoint Operations

```rust
impl MaiCheckpointManager {
    /// Request a checkpoint before snapshot creation.
    pub async fn request_checkpoint(&self, snapshot_id: SnapshotId) -> Result<Option<MaiCheckpointResult>, SnapshotError> {
        if !self.provider.is_available() {
            return Ok(None);
        }

        let request = MaiCheckpointRequest {
            checkpoint_id: format!("mai-checkpoint-{}", snapshot_id),
            description: Some(format!("MAI checkpoint for snapshot {}", snapshot_id)),
            include_user_data: true,
            include_app_data: true,
            dry_run: false,
        };

        match self.provider.create_checkpoint(request).await {
            Ok(result) => Ok(Some(result)),
            Err(SnapshotError::MaiCheckpointUnavailable) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Restore MAI data from checkpoint.
    pub async fn restore_from_checkpoint(&self, checkpoint_id: &str) -> Result<(), SnapshotError> {
        self.provider.restore_checkpoint(checkpoint_id).await
    }

    /// List available checkpoints.
    pub async fn list_checkpoints(&self) -> Result<Vec<MaiCheckpointResult>, SnapshotError> {
        self.provider.list_checkpoints().await
    }
}
```

### Convenience Function

```rust
/// Request an MAI checkpoint for a snapshot.
pub async fn request_mai_checkpoint(
    snapshot_id: SnapshotId,
) -> Result<Option<MaiCheckpointResult>, SnapshotError> {
    let manager = MaiCheckpointManager::with_default_provider();
    manager.request_checkpoint(snapshot_id).await
}
```

## MAI Data Separation Verification

### Verification Function

```rust
/// Verify MAI data separation is properly configured.
pub fn verify_mai_separation() -> Result<bool, SnapshotError> {
    // Check that MAI data LV exists and is separate from root
    let output = run_command("lvs", &[
        "--noheadings", "-o", "lv_name",
        "--select", &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST)
    ])?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    // Check it's a thick LV, not thin
    let output = run_command("lvs", &[
        "--noheadings", "-o", "lv_attr",
        "--select", &format!("vg_name={} && lv_name={}", VG_NAME_CONST, LV_MAI_DATA_CONST)
    ])?;

    if output.0 != 0 || output.1.trim().is_empty() {
        return Ok(false);
    }

    let attr = output.1.trim();
    // Thick LV attr starts with 'l' or similar, thin starts with 'V'
    let is_thick = !attr.starts_with('V');

    Ok(is_thick)
}
```

### MAI Data Path

```rust
/// Get MAI data LV path.
pub fn mai_data_lv_path() -> String {
    format!("/dev/{}/{}", VG_NAME_CONST, LV_MAI_DATA_CONST)
}
```

### Mount Check

```rust
/// Check if MAI data LV exists and is mounted.
pub fn is_mai_data_mounted() -> bool {
    let output = run_command("findmnt", &[
        "--noheadings", "--source", &mai_data_lv_path()
    ]).unwrap_or_else(|_| (1, String::new(), String::new()));

    output.0 == 0
}
```

## Integration Points

### Snapshot Manager Integration

The snapshot manager calls MAI checkpoint before creating snapshots:

```rust
// In snapshot creation
let mai_checkpoint = request_mai_checkpoint(snapshot_id).await?;
if let Some(cp) = mai_checkpoint {
    // Tag snapshot with MAI checkpoint ID
    snapshot.metadata.mai_checkpoint_id = Some(cp.checkpoint_id);
}
```

### Backup Executor Integration

The backup executor requests MAI checkpoint before backup:

```rust
// In BackupExecutor::backup()
let mai_checkpoint = self.request_mai_checkpoint(output).await;

if let Some(ref checkpoint) = mai_checkpoint {
    // Tag backup with MAI checkpoint ID
    cmd.arg("--tag").arg(format!("mai-checkpoint-{}", checkpoint.checkpoint_id));
}
```

### Recovery Integration

During recovery, MAI data can be restored from checkpoint:

```rust
// In recovery flow
let manager = MaiCheckpointManager::with_default_provider();
if let Ok(Some(checkpoint)) = manager.list_checkpoints().await {
    // Restore MAI data from latest checkpoint
    manager.restore_from_checkpoint(&checkpoint.checkpoint_id).await?;
}
```

## Configuration

### MAI Backup Configuration

```toml
[backup]
# MAI data included in backup paths
paths = "/ /boot /etc /home /var/log /var/lib/mark/snapshots /var/lib/mark/mai"

[retention]
# MAI checkpoints follow backup retention
protected_tags = [
    "manual",
    "recovery-checkpoint",
    "last-known-good",
    "pre-update",
    "mai-checkpoint"
]
```

### MAI Checkpoint Configuration

```toml
[mai]
# Enable MAI checkpoint coordination
enabled = true

# Checkpoint provider (default, custom)
provider = "default"

# Include user data in checkpoint
include_user_data = true

# Include app data in checkpoint
include_app_data = true

# Checkpoint timeout (seconds)
timeout = 300
```

## Error Handling

### MAI Checkpoint Errors

```rust
#[derive(Debug, Error)]
pub enum SnapshotError {
    // ...
    #[error("MAI checkpoint required but unavailable")]
    MaiCheckpointUnavailable,

    #[error("MAI checkpoint failed: {0}")]
    MaiCheckpointFailed(String),
}
```

### Error Handling in Backup

```rust
let mai_checkpoint = self.request_mai_checkpoint(output).await;

match mai_checkpoint {
    Ok(Some(cp)) => {
        // Tag backup with checkpoint ID
        cmd.arg("--tag").arg(format!("mai-checkpoint-{}", cp.checkpoint_id));
    }
    Ok(None) => {
        output.message("MAI checkpoint not available (provider not ready)");
    }
    Err(e) => {
        output.warning(&format!("MAI checkpoint failed: {}", e));
        // Continue backup without MAI checkpoint
    }
}
```

## Testing

### Unit Tests

- [ ] MAI checkpoint status transitions
- [ ] MAI checkpoint request/response
- [ ] MAI data separation verification
- [ ] MAI LV path generation
- [ ] MAI mount check

### Integration Tests

- [ ] MAI checkpoint request before backup
- [ ] MAI data included in backup
- [ ] MAI checkpoint tagging
- [ ] MAI data restore from checkpoint

### Validation Tests

- [ ] MAI data separation verification
- [ ] MAI LV exists and is thick
- [ ] MAI data mounted at correct path
- [ ] MAI checkpoint tagging in backup

## Best Practices

1. **Always verify MAI separation** before backup
2. **Request checkpoint before backup** - ensures consistency
3. **Tag MAI checkpoints** - enables retention and restore
4. **Handle unavailable provider gracefully** - don't fail backup
4. **Tag MAI data separately** - enables independent restore
5. **Monitor checkpoint status** - alert on failures
6. **Test MAI restore regularly** - quarterly at minimum
7. **Document MAI checkpoint procedure** - for recovery team
8. **Monitor MAI data size** - alert on unexpected growth
9. **Verify MAI LV is thick** - not thin (data separation)
10. **Document MAI data paths** - for recovery team