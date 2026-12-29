//! Read-only Binder preflight reporter (M4.18.9F.3).
//!
//! Prints the `PreflightReport` as JSON and exits:
//! - `0` when the Binder protocol probe passed (`ProtocolVerified`) or IPC was
//!   externally verified (`IpcVerified`),
//! - `2` for every lower readiness state,
//! - `1` if the preflight itself failed.
//!
//! The protocol probe is **not** IPC verification. This tool never mounts
//! BinderFS, creates devices, or changes permissions. Run it in the namespaces
//! of the environment being inspected (for a container, inside that
//! container), not only on the host.
//!
//! ```text
//! cargo run -p mai-android-platform --example binder-preflight
//! ```

use std::process::ExitCode;

use mai_android_platform::binder::{BinderPreflight, BinderReadiness};

fn main() -> ExitCode {
    let report = match BinderPreflight::new().run() {
        Ok(report) => report,
        Err(error) => {
            eprintln!("binder preflight failed: {error}");
            return ExitCode::FAILURE;
        }
    };

    match serde_json::to_string_pretty(&report) {
        Ok(json) => println!("{json}"),
        Err(error) => {
            eprintln!("cannot serialize preflight report: {error}");
            return ExitCode::FAILURE;
        }
    }

    match report.readiness {
        BinderReadiness::ProtocolVerified => {
            eprintln!(
                "note: BINDER_VERSION passed; real IPC is still unverified. \
                 Run tools/leos-binder-smoke under authorization."
            );
            ExitCode::SUCCESS
        }
        BinderReadiness::IpcVerified => ExitCode::SUCCESS,
        _ => ExitCode::from(2),
    }
}
