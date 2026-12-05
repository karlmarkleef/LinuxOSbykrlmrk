//! Restic backup orchestration for Mark Linux.

pub mod cli;
pub mod config;
pub mod credentials;
pub mod error;
pub mod executor;
pub mod output;
pub mod repository;
pub mod retention;
pub mod sources;

pub use cli::*;
pub use config::*;
pub use credentials::*;
pub use error::*;
pub use executor::*;
pub use output::*;
pub use repository::*;
pub use retention::*;
pub use sources::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_backup_config_defaults() {
        let config = BackupConfig::default();
        assert_eq!(config.backup.repository, "/mnt/backup");
        assert_eq!(config.backup.compression, "zstd");
        assert_eq!(config.retention.keep_daily, 14);
        assert_eq!(config.retention.keep_weekly, 8);
        assert_eq!(config.retention.keep_monthly, 12);
        assert_eq!(config.tools.restic, "/usr/bin/restic");
    }

    #[test]
    fn test_backup_config_load_from_file() {
        let dir = tempdir().unwrap();
        let config_path = dir.path().join("backup.toml");
        let config_content = r#"
[backup]
repository = "/mnt/test-backup"
compression = "lz4"
password_command = "/usr/bin/echo test"

[retention]
keep_daily = 7
keep_weekly = 4
keep_monthly = 6
"#;
        fs::write(&config_path, config_content).unwrap();
        let config = BackupConfig::load(&config_path).unwrap();
        assert_eq!(config.backup.repository, "/mnt/test-backup");
        assert_eq!(config.backup.compression, "lz4");
        assert_eq!(config.retention.keep_daily, 7);
    }

    #[test]
    fn test_backup_config_save_and_load() {
        let dir = tempdir().unwrap();
        let config_path = dir.path().join("backup.toml");
        let config = BackupConfig::default();
        config.save(&config_path).unwrap();
        let loaded = BackupConfig::load(&config_path).unwrap();
        assert_eq!(config.backup.repository, loaded.backup.repository);
    }

    #[test]
    fn test_backup_paths_parsing() {
        let config = BackupConfig::default();
        let paths = config.backup_paths();
        assert!(paths.contains(&"/".to_string()));
        assert!(paths.contains(&"/boot".to_string()));
        assert!(paths.contains(&"/etc".to_string()));
    }

    #[test]
    fn test_tags_for_type() {
        let config = BackupConfig::default();
        let tags = config.tags_for_type("daily");
        assert!(tags.contains(&"mark-backup-daily".to_string()));
    }

    #[test]
    fn test_retention_policy_from_settings() {
        let settings = RetentionSettings::default();
        let policy: RetentionPolicy = (&settings).into();
        assert_eq!(policy.keep_daily, 14);
        assert_eq!(policy.keep_weekly, 8);
        assert_eq!(policy.keep_monthly, 12);
        assert!(policy.protected_tags.contains(&"manual".to_string()));
    }

    #[test]
    fn test_backup_error_from_io() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
        let backup_err: BackupError = io_err.into();
        match backup_err {
            BackupError::System(_) => {}
            _ => panic!("Expected System error variant"),
        }
    }

    #[test]
    fn test_backup_error_from_json() {
        let json_err = serde_json::from_str::<serde_json::Value>("invalid").unwrap_err();
        let backup_err: BackupError = json_err.into();
        match backup_err {
            BackupError::Json(_) => {}
            _ => panic!("Expected Json error variant"),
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
    fn test_repository_config_structure() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct TestRepoConfig {
            version: u32,
            id: String,
        }
        let config = TestRepoConfig {
            version: 1,
            id: "test-uuid".to_string(),
        };
        let json = serde_json::to_string(&config).unwrap();
        assert!(json.contains("test-uuid"));
    }

    #[test]
    fn test_snapshot_info_structure() {
        let snap = crate::repository::SnapshotInfo {
            time: "2026-11-24T02:00:00Z".to_string(),
            parent: None,
            tree: "tree-id".to_string(),
            paths: vec!["/".to_string()],
            hostname: "test-host".to_string(),
            username: "root".to_string(),
            uid: 0,
            gid: 0,
            id: "snap-id".to_string(),
            short_id: "snap".to_string(),
            tags: vec!["daily".to_string()],
        };
        assert_eq!(snap.hostname, "test-host");
    }

    #[test]
    fn test_backup_result_structure() {
        let result = BackupResultSummary {
            success: true,
            backup_type: "daily".to_string(),
            timestamp: "2026-11-24T02:00:00Z".to_string(),
            duration_seconds: 300,
            repository: "/mnt/backup".to_string(),
            snapshot_id: Some("abc123".to_string()),
            files_new: 100,
            files_changed: 50,
            files_unmodified: 1000,
            dirs_new: 10,
            dirs_changed: 5,
            dirs_unmodified: 200,
            data_added: 104857600,
            data_added_packed: 52428800,
            total_files_processed: 1150,
            total_bytes_processed: 10737418240,
            retention_applied: true,
            pruned_bytes: Some(52428800),
            error: None,
        };
        assert!(result.success);
        assert_eq!(result.backup_type, "daily");
    }

    #[test]
    fn test_retention_plan_structure() {
        let plan = crate::retention::RetentionPlan {
            total_snapshots: 100,
            kept_snapshots: 85,
            removed_snapshots: 15,
            kept: vec![],
            removed: vec![],
            policy: crate::retention::RetentionPolicySummary {
                keep_daily: 14,
                keep_weekly: 8,
                keep_monthly: 12,
                keep_yearly: 0,
                prune: true,
                protected_tags: vec!["manual".to_string()],
            },
        };
        assert_eq!(plan.total_snapshots, 100);
        assert_eq!(plan.kept_snapshots, 85);
    }

    #[test]
    fn test_source_validation() {
        let config = BackupConfig::default();
        let validator = SourceValidator::new(config);
        let content = validator.generate_exclude_file();
        assert!(content.contains("/proc"));
        assert!(content.contains("/sys"));
        assert!(content.contains("/mnt/backup")); // Repository should be excluded
    }

    #[test]
    fn test_cli_command_parsing() {
        use clap::Parser;
        let cli = Cli::try_parse_from(["mark-backup", "repository", "init"]).unwrap();
        assert!(matches!(cli.command, BackupCommand::Repository(_)));
    }

    #[test]
    fn test_backup_result_serialization() {
        let result = BackupResultSummary {
            success: true,
            backup_type: "daily".to_string(),
            timestamp: "2026-11-24T02:00:00Z".to_string(),
            duration_seconds: 300,
            repository: "/mnt/backup".to_string(),
            snapshot_id: Some("abc123".to_string()),
            files_new: 100,
            files_changed: 50,
            files_unmodified: 1000,
            dirs_new: 10,
            dirs_changed: 5,
            dirs_unmodified: 200,
            data_added: 104857600,
            data_added_packed: 52428800,
            total_files_processed: 1150,
            total_bytes_processed: 10737418240,
            retention_applied: true,
            pruned_bytes: Some(52428800),
            error: None,
        };
        let json = serde_json::to_string(&result).unwrap();
        assert!(json.contains("daily"));
        assert!(json.contains("abc123"));
    }

    #[test]
    fn test_restore_result_serialization() {
        let result = crate::executor::RestoreResult {
            success: true,
            snapshot_id: "abc123".to_string(),
            target: "/tmp/restore".to_string(),
            timestamp: "2026-11-24T02:00:00Z".to_string(),
            duration_seconds: 120,
            files_restored: 5000,
            bytes_restored: 1073741824,
            error: None,
        };
        let json = serde_json::to_string(&result).unwrap();
        assert!(json.contains("abc123"));
        assert!(json.contains("/tmp/restore"));
    }

    #[test]
    fn test_verification_result_serialization() {
        let result = crate::executor::VerificationResult {
            success: true,
            timestamp: "2026-11-24T02:00:00Z".to_string(),
            duration_seconds: 60,
            repository: "/mnt/backup".to_string(),
            read_data: true,
            errors: vec![],
            error: None,
        };
        let json = serde_json::to_string(&result).unwrap();
        assert!(json.contains("true"));
    }
}
