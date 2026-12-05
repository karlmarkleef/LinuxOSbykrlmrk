//! Output formatting for the Backup CLI.

use serde::Serialize;
use serde_json::Value;

use crate::error::BackupResult;

/// Output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// Human-readable format
    #[default]
    Human,

    /// JSON format
    Json,
}

/// Trait for types that can be formatted for output.
pub trait OutputFormatable {
    /// Format as human-readable string.
    fn format_human(&self) -> String;

    /// Format as JSON.
    fn format_json(&self) -> BackupResult<String>;
}

/// Output handler.
pub struct OutputHandler {
    format: OutputFormat,
}

impl OutputHandler {
    /// Create a new output handler.
    pub fn new(format: OutputFormat) -> Self {
        Self { format }
    }

    /// Print a value.
    pub fn print<T: OutputFormatable>(&self, value: &T) -> BackupResult<()> {
        match self.format {
            OutputFormat::Human => {
                println!("{}", value.format_human());
            }
            OutputFormat::Json => {
                println!("{}", value.format_json()?);
            }
        }
        Ok(())
    }

    /// Print a raw JSON value.
    pub fn print_json(&self, value: &Value) -> BackupResult<()> {
        match self.format {
            OutputFormat::Human => {
                println!("{}", serde_json::to_string_pretty(value)?);
            }
            OutputFormat::Json => {
                println!("{}", value);
            }
        }
        Ok(())
    }

    /// Print a message.
    pub fn message(&self, msg: &str) {
        match self.format {
            OutputFormat::Human => println!("{}", msg),
            OutputFormat::Json => {
                let json = serde_json::json!({ "message": msg });
                println!("{}", serde_json::to_string(&json).unwrap());
            }
        }
    }

    /// Print an error.
    pub fn error(&self, msg: &str) {
        match self.format {
            OutputFormat::Human => eprintln!("Error: {}", msg),
            OutputFormat::Json => {
                let json = serde_json::json!({ "error": msg });
                eprintln!("{}", serde_json::to_string(&json).unwrap());
            }
        }
    }

    /// Print a warning.
    pub fn warning(&self, msg: &str) {
        match self.format {
            OutputFormat::Human => eprintln!("Warning: {}", msg),
            OutputFormat::Json => {
                let json = serde_json::json!({ "warning": msg });
                eprintln!("{}", serde_json::to_string(&json).unwrap());
            }
        }
    }
}

/// Blanket implementation for types that implement Serialize.
impl<T: Serialize> OutputFormatable for T {
    fn format_human(&self) -> String {
        // Default to JSON pretty print for human format
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "Failed to format".to_string())
    }

    fn format_json(&self) -> BackupResult<String> {
        Ok(serde_json::to_string(self)?)
    }
}
