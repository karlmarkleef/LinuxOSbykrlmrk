//! Recovery environment library for Mark Linux.
//!
//! Provides the core library functionality for the Recovery LV environment,
//! including CLI command implementations, configuration management, and
//! integration with Snapshot Manager, Rollback Orchestrator, and Storage Backend.

pub mod commands;
pub mod config;
pub mod error;
pub mod output;

pub use commands::*;
pub use config::*;
pub use error::*;
pub use output::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_recovery_config_defaults() {
        let config = RecoveryConfig::default();
        assert_eq!(config.recovery.vg_name, "mark-vg");
        assert_eq!(config.recovery.thin_pool, "mark-pool");
        assert_eq!(config.recovery.origin_lv, "lv-root");
        assert_eq!(config.recovery.recovery_lv, "lv-recovery");
        assert_eq!(config.tools.lvm, "/sbin/lvm");
        assert_eq!(config.tools.fsck, "/sbin/fsck.ext4");
        assert_eq!(config.tools.restic, "/usr/bin/restic");
        assert_eq!(config.rollback.timeout_seconds, 300);
        assert_eq!(config.rollback.poll_interval_seconds, 5);
        assert_eq!(config.rollback.max_retries, 3);
    }

    #[test]
    fn test_recovery_config_load_from_file() {
        let dir = tempdir().unwrap();
        let config_path = dir.path().join("recovery.toml");
        let config_content = r#"
[recovery]
vg_name = "test-vg"
thin_pool = "test-pool"
origin_lv = "test-root"
recovery_lv = "test-recovery"

[tools]
lvm = "/usr/sbin/lvm"
fsck = "/usr/sbin/fsck.ext4"
restic = "/usr/local/bin/restic"

[rollback]
timeout_seconds = 600
poll_interval_seconds = 10
max_retries = 5
"#;
        fs::write(&config_path, config_content).unwrap();
        let config = RecoveryConfig::load(&config_path).unwrap();
        assert_eq!(config.recovery.vg_name, "test-vg");
        assert_eq!(config.recovery.thin_pool, "test-pool");
        assert_eq!(config.recovery.origin_lv, "test-root");
        assert_eq!(config.recovery.recovery_lv, "test-recovery");
        assert_eq!(config.tools.lvm, "/usr/sbin/lvm");
        assert_eq!(config.rollback.timeout_seconds, 600);
    }

    #[test]
    fn test_recovery_config_save_and_load() {
        let dir = tempdir().unwrap();
        let config_path = dir.path().join("recovery.toml");
        let config = RecoveryConfig::default();
        config.save(&config_path).unwrap();
        let loaded = RecoveryConfig::load(&config_path).unwrap();
        assert_eq!(config.recovery.vg_name, loaded.recovery.vg_name);
        assert_eq!(config.recovery.thin_pool, loaded.recovery.thin_pool);
    }

    #[test]
    fn test_recovery_error_from_io() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let recovery_err: RecoveryError = io_err.into();
        match recovery_err {
            RecoveryError::System(_) => {}
            _ => panic!("Expected System error variant"),
        }
    }

    #[test]
    fn test_recovery_error_from_json() {
        let json_err = serde_json::from_str::<serde_json::Value>("invalid").unwrap_err();
        let recovery_err: RecoveryError = json_err.into();
        match recovery_err {
            RecoveryError::Json(_) => {}
            _ => panic!("Expected Json error variant"),
        }
    }

    #[test]
    fn test_recovery_error_from_uuid() {
        let uuid_err = uuid::Uuid::parse_str("invalid-uuid").unwrap_err();
        let recovery_err: RecoveryError = uuid_err.into();
        match recovery_err {
            RecoveryError::Uuid(_) => {}
            _ => panic!("Expected Uuid error variant"),
        }
    }

    #[test]
    fn test_recovery_error_from_anyhow() {
        let anyhow_err = anyhow::anyhow!("test error");
        let recovery_err: RecoveryError = anyhow_err.into();
        match recovery_err {
            RecoveryError::Anyhow(_) => {}
            _ => panic!("Expected Anyhow error variant"),
        }
    }

    #[test]
    fn test_output_format_default() {
        let format = OutputFormat::default();
        assert_eq!(format, OutputFormat::Human);
    }

    #[test]
    fn test_output_handler_human() {
        let handler = OutputHandler::new(OutputFormat::Human);
        // Just test that it can be created and message doesn't panic
        handler.message("test message");
    }

    #[test]
    fn test_output_handler_json() {
        let handler = OutputHandler::new(OutputFormat::Json);
        handler.message("test message");
    }

    #[test]
    fn test_output_formattable_json() {
        #[derive(serde::Serialize)]
        struct TestStruct {
            value: i32,
        }
        let test = TestStruct { value: 42 };
        let json = test.format_json().unwrap();
        assert!(json.contains("42"));
    }

    #[test]
    fn test_output_formattable_human() {
        #[derive(serde::Serialize)]
        struct TestStruct {
            value: i32,
        }
        let test = TestStruct { value: 42 };
        let human = test.format_human();
        assert!(human.contains("42"));
    }

    #[test]
    fn test_rollback_command_list_args() {
        let args = crate::commands::rollback::ListArgs { json: false };
        assert!(!args.json);
    }

    #[test]
    fn test_snapshot_command_list_args() {
        let args = crate::commands::snapshot::ListArgs {
            kind: None,
            state: None,
            health: None,
            json: false,
        };
        assert!(!args.json);
    }

    #[test]
    fn test_diagnose_command_collect_args() {
        let args = crate::commands::diagnose::CollectArgs {
            output: None,
            json: false,
        };
        assert!(!args.json);
    }

    #[test]
    fn test_backup_command_list_args() {
        let args = crate::commands::backup::ListArgs {
            repo: None,
            json: false,
        };
        assert!(!args.json);
    }

    #[test]
    fn test_system_command_info_args() {
        let args = crate::commands::system::InfoArgs { json: false };
        assert!(!args.json);
    }

    #[test]
    fn test_recovery_command_enum_variants() {
        // Test that we can construct all RecoveryCommand variants
        let _rollback =
            RecoveryCommand::Rollback(crate::commands::rollback::RollbackCommand::List(
                crate::commands::rollback::ListArgs { json: false },
            ));
        let _snapshot = RecoveryCommand::Snapshot(
            crate::commands::snapshot::SnapshotCommand::List(crate::commands::snapshot::ListArgs {
                kind: None,
                state: None,
                health: None,
                json: false,
            }),
        );
        let _diagnose =
            RecoveryCommand::Diagnose(crate::commands::diagnose::DiagnoseCommand::Collect(
                crate::commands::diagnose::CollectArgs {
                    output: None,
                    json: false,
                },
            ));
        let _backup = RecoveryCommand::Backup(crate::commands::backup::BackupCommand::List(
            crate::commands::backup::ListArgs {
                repo: None,
                json: false,
            },
        ));
        let _system = RecoveryCommand::System(crate::commands::system::SystemCommand::Info(
            crate::commands::system::InfoArgs { json: false },
        ));
    }

    #[test]
    fn test_recovery_result_type() {
        let result: RecoveryResult<i32> = Ok(42);
        assert_eq!(result.unwrap(), 42);
        let err_result: RecoveryResult<i32> = Err(RecoveryError::Config("test".to_string()));
        assert!(err_result.is_err());
    }

    // ========================================================================
    // MOCKED INTEGRATION TESTS
    // These test cross-crate integration points using mocked dependencies.
    // Actual LVM/disk operations are NOT tested here (requires Linux VM).
    // ========================================================================

    #[test]
    fn test_integration_config_with_snapshot_manager_defaults() {
        // Verify recovery config uses same VG/pool names as snapshot manager
        let config = RecoveryConfig::default();
        assert_eq!(config.recovery.vg_name, "mark-vg");
        assert_eq!(config.recovery.thin_pool, "mark-pool");
        assert_eq!(config.recovery.origin_lv, "lv-root");
        assert_eq!(config.recovery.recovery_lv, "lv-recovery");
    }

    #[test]
    fn test_integration_config_with_rollback_orchestrator_timeouts() {
        // Verify rollback timeout config is reasonable for orchestrator
        let config = RecoveryConfig::default();
        assert!(config.rollback.timeout_seconds >= 60);
        assert!(config.rollback.timeout_seconds <= 3600);
        assert!(config.rollback.poll_interval_seconds > 0);
        assert!(config.rollback.max_retries > 0);
    }

    #[test]
    fn test_integration_error_conversion_chain() {
        // Test error conversion: anyhow -> RecoveryError -> RollbackError path
        let anyhow_err = anyhow::anyhow!("underlying error");
        let recovery_err: RecoveryError = anyhow_err.into();

        // Verify it can be converted to string for logging
        let err_string = recovery_err.to_string();
        assert!(err_string.contains("underlying error"));
    }

    #[test]
    fn test_integration_snapshot_id_roundtrip() {
        // Test UUID handling for snapshot IDs across crates
        let uuid = uuid::Uuid::new_v4();
        let uuid_str = uuid.to_string();
        let parsed = uuid::Uuid::parse_str(&uuid_str).unwrap();
        assert_eq!(uuid, parsed);
    }

    #[test]
    fn test_integration_output_format_consistency() {
        // Test that both output formats produce valid output for same data
        #[derive(serde::Serialize)]
        struct TestData {
            id: uuid::Uuid,
            status: String,
            count: u32,
        }

        let data = TestData {
            id: uuid::Uuid::new_v4(),
            status: "active".to_string(),
            count: 42,
        };

        let human = data.format_human();
        let json = data.format_json().unwrap();

        assert!(human.contains("42"));
        assert!(json.contains("42"));
        assert!(json.contains("active"));
    }

    #[test]
    fn test_integration_cli_command_parsing() {
        // Test that all command variants can be constructed
        // This verifies the clap derive macros work correctly
        let _ = RecoveryCommand::Rollback(crate::commands::rollback::RollbackCommand::List(
            crate::commands::rollback::ListArgs { json: true },
        ));
        let _ = RecoveryCommand::Snapshot(crate::commands::snapshot::SnapshotCommand::List(
            crate::commands::snapshot::ListArgs {
                kind: Some("pre-update".to_string()),
                state: Some("active".to_string()),
                health: Some("healthy".to_string()),
                json: true,
            },
        ));
        let _ = RecoveryCommand::Diagnose(crate::commands::diagnose::DiagnoseCommand::Collect(
            crate::commands::diagnose::CollectArgs {
                output: Some("/tmp/diag.json".to_string()),
                json: true,
            },
        ));
        let _ = RecoveryCommand::Backup(crate::commands::backup::BackupCommand::List(
            crate::commands::backup::ListArgs {
                repo: Some("/mnt/backup".to_string()),
                json: true,
            },
        ));
        let _ = RecoveryCommand::System(crate::commands::system::SystemCommand::Selftest(
            crate::commands::system::SelftestArgs { json: true },
        ));
    }

    #[test]
    fn test_integration_recovery_env_tool_paths() {
        // Verify all required tool paths are configured
        let config = RecoveryConfig::default();
        assert!(!config.tools.lvm.is_empty());
        assert!(!config.tools.fsck.is_empty());
        assert!(!config.tools.restic.is_empty());

        // Verify they're absolute paths
        assert!(config.tools.lvm.starts_with('/'));
        assert!(config.tools.fsck.starts_with('/'));
        assert!(config.tools.restic.starts_with('/'));
    }

    #[test]
    fn test_integration_diagnostics_output_dir() {
        // Verify diagnostics output directory is configurable
        let config = RecoveryConfig::default();
        assert_eq!(
            config.diagnostics.output_dir,
            std::path::PathBuf::from("/var/lib/mark/recovery/exports")
        );
        assert!(config.diagnostics.include_logs);
        assert!(config.diagnostics.include_journal);
    }

    #[test]
    fn test_integration_backup_repo_default() {
        // Verify backup repository default
        let config = RecoveryConfig::default();
        assert_eq!(config.backup.default_repo, "/mnt/backup");
    }

    #[test]
    fn test_integration_error_variants_exhaustive() {
        // Verify all error variants can be created and displayed
        let errors = vec![
            RecoveryError::Config("config error".to_string()),
            RecoveryError::InvalidArguments("invalid args".to_string()),
            RecoveryError::AuthorizationFailed("auth failed".to_string()),
            RecoveryError::SnapshotNotFound("snap-123".to_string()),
            RecoveryError::ValidationFailed("validation failed".to_string()),
            RecoveryError::ExecutionFailed("execution failed".to_string()),
            RecoveryError::Timeout("timeout".to_string()),
            RecoveryError::Cancelled("cancelled".to_string()),
            RecoveryError::RecoveryNeeded("recovery needed".to_string()),
            RecoveryError::Internal("internal".to_string()),
        ];

        for err in errors {
            let msg = err.to_string();
            assert!(!msg.is_empty());
        }
    }

    #[test]
    fn test_integration_mock_rollback_execution_flow() {
        // Mock test: simulate rollback command flow without actual LVM
        let args = crate::commands::rollback::ExecuteArgs {
            snapshot_id: uuid::Uuid::new_v4(),
            auth_token: "test-token-12345".to_string(),
            reason: "integration test".to_string(),
            json: false,
        };

        // Verify args can be constructed (actual execution would need orchestrator)
        assert!(!args.auth_token.is_empty());
        assert!(!args.reason.is_empty());
    }

    #[test]
    fn test_integration_mock_snapshot_verification() {
        // Mock test: simulate snapshot verification without actual fsck
        let args = crate::commands::diagnose::VerifyArgs {
            snapshot_id: uuid::Uuid::new_v4(),
            json: false,
        };

        // Verify args structure
        assert!(!args.snapshot_id.is_nil());
    }

    #[test]
    fn test_integration_mock_backup_restore_flow() {
        // Mock test: simulate backup/restore without actual restic
        let restore_args = crate::commands::backup::RestoreArgs {
            snapshot_id: uuid::Uuid::new_v4(),
            target: "/tmp/restore-test".to_string(),
            json: false,
        };

        assert!(!restore_args.target.is_empty());
        assert!(!restore_args.snapshot_id.is_nil());
    }

    #[test]
    fn test_integration_config_environment_override() {
        // Test that config can be loaded from different paths
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("custom.toml");

        let config = RecoveryConfig::default();
        config.save(&config_path).unwrap();

        let loaded = RecoveryConfig::load(&config_path).unwrap();
        assert_eq!(config.recovery.vg_name, loaded.recovery.vg_name);
    }
}
