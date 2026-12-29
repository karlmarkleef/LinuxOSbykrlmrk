//! mark-apk-inspect - CLI entry point
//!
//! Usage: mark-apk-inspect <path-to-apk>
//!
//! Validates the APK container, parses the binary manifest, and prints a JSON
//! object with ABI coverage and the literal manifest metadata that was found.
//! Absent fields are printed as `null`; no defaults are invented.

use mark_apk_inspector::apk;
use mark_apk_inspector::signature::ApkSignatureStatus;
use std::env;
use std::io::Read;

fn escape_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

fn render_string_array(items: &[String]) -> String {
    if items.is_empty() {
        return "[]".to_string();
    }
    let body: Vec<String> = items
        .iter()
        .map(|item| format!("    \"{}\"", escape_json_string(item)))
        .collect();
    format!("[\n{}\n  ]", body.join(",\n"))
}

fn render_optional_string(value: Option<&str>) -> String {
    match value {
        Some(value) => format!("\"{}\"", escape_json_string(value)),
        None => "null".to_string(),
    }
}

fn render_optional_u32(value: Option<u32>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "null".to_string(),
    }
}

fn render_optional_u64(value: Option<u64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "null".to_string(),
    }
}

fn render_signature_json(status: &ApkSignatureStatus) -> String {
    match status {
        ApkSignatureStatus::Unsigned => "{\"status\":\"unsigned\"}".to_string(),
        ApkSignatureStatus::Verified(details) => {
            let algorithms = details
                .algorithms
                .iter()
                .map(|algorithm| format!("\"{}\"", algorithm.as_str()))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"status\":\"verified\",\"scheme\":\"{}\",\"signer_certificate_sha256\":\"{}\",\"algorithms\":[{}]}}",
                details.scheme.as_str(),
                details.signer_certificate_sha256,
                algorithms
            )
        }
        ApkSignatureStatus::Invalid(reason) => {
            format!(
                "{{\"status\":\"invalid\",\"reason\":\"{}\"}}",
                escape_json_string(reason)
            )
        }
        ApkSignatureStatus::Unsupported(reason) => {
            format!(
                "{{\"status\":\"unsupported\",\"reason\":\"{}\"}}",
                escape_json_string(reason)
            )
        }
    }
}

fn render_apk_json(path: &str, info: &apk::ApkInfo) -> String {
    format!(
        concat!(
            "{{\n",
            "  \"path\": \"{}\",\n",
            "  \"valid_apk\": {},\n",
            "  \"package_name\": \"{}\",\n",
            "  \"version_name\": {},\n",
            "  \"version_code\": {},\n",
            "  \"min_sdk_version\": {},\n",
            "  \"target_sdk_version\": {},\n",
            "  \"application_label\": {},\n",
            "  \"requested_permissions\": {},\n",
            "  \"split_name\": {},\n",
            "  \"supported_abis\": {},\n",
            "  \"has_native_x86_64\": {},\n",
            "  \"has_native_x86\": {},\n",
            "  \"has_native_arm64\": {},\n",
            "  \"has_native_arm32\": {},\n",
            "  \"needs_arm_translation\": {},\n",
            "  \"translation_method\": \"{}\",\n",
            "  \"files_count\": {},\n",
            "  \"signature\": {}\n",
            "}}"
        ),
        escape_json_string(path),
        info.valid_apk,
        escape_json_string(&info.package_name),
        render_optional_string(info.version_name.as_deref()),
        render_optional_u64(info.version_code),
        render_optional_u32(info.min_sdk_version),
        render_optional_u32(info.target_sdk_version),
        render_optional_string(info.application_label.as_deref()),
        render_string_array(&info.requested_permissions),
        render_optional_string(info.split_name.as_deref()),
        render_string_array(&info.supported_abis),
        info.has_native_x86_64,
        info.has_native_x86,
        info.has_native_arm64,
        info.has_native_arm32,
        info.needs_arm_translation,
        escape_json_string(&info.translation_method),
        info.files_count,
        render_signature_json(&info.signature)
    )
}

fn render_invalid(path: &str, error: &str) -> String {
    format!(
        "{{\n  \"path\": \"{}\",\n  \"valid_apk\": false,\n  \"error\": \"{}\"\n}}",
        escape_json_string(path),
        escape_json_string(error)
    )
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: mark-apk-inspect <path-to-apk>");
        std::process::exit(1);
    }
    let path = &args[1];
    if let Err(error) = apk::validate_standalone_apk_path(std::path::Path::new(path)) {
        println!("{}", render_invalid(path, &error.to_string()));
        std::process::exit(1);
    }
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => {
            println!("{}", render_invalid(path, &error.to_string()));
            std::process::exit(1);
        }
    };
    if metadata.len() > apk::MAX_APK_BYTES as u64 {
        println!(
            "{}",
            render_invalid(
                path,
                &format!(
                    "APK exceeds {} MiB input limit",
                    apk::MAX_APK_BYTES / (1024 * 1024)
                )
            )
        );
        std::process::exit(1);
    }
    let data = match std::fs::File::open(path) {
        Ok(file) => {
            // Cap the allocation even if the file grows after the metadata
            // check, so an untrusted path cannot exhaust memory.
            let mut data = Vec::new();
            match file
                .take(apk::MAX_APK_BYTES as u64 + 1)
                .read_to_end(&mut data)
            {
                Ok(_) => data,
                Err(error) => {
                    println!("{}", render_invalid(path, &error.to_string()));
                    std::process::exit(1);
                }
            }
        }
        Err(error) => {
            println!("{}", render_invalid(path, &error.to_string()));
            std::process::exit(1);
        }
    };
    if data.len() > apk::MAX_APK_BYTES {
        println!(
            "{}",
            render_invalid(
                path,
                &format!(
                    "APK exceeds {} MiB input limit",
                    apk::MAX_APK_BYTES / (1024 * 1024)
                )
            )
        );
        std::process::exit(1);
    }
    match apk::inspect_apk(&data) {
        Ok(info) => {
            println!("{}", render_apk_json(path, &info));
        }
        Err(error) => {
            println!("{}", render_invalid(path, &error.to_string()));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_json_contains_signature_field_and_parses() {
        let info = apk::ApkInfo {
            valid_apk: true,
            supported_abis: vec![],
            has_native_x86_64: false,
            has_native_x86: false,
            has_native_arm64: false,
            has_native_arm32: false,
            needs_arm_translation: false,
            translation_method: "none".to_string(),
            files_count: 1,
            package_name: "com.example.app".to_string(),
            version_name: None,
            version_code: Some(1),
            min_sdk_version: Some(26),
            target_sdk_version: Some(35),
            application_label: None,
            requested_permissions: vec![],
            launcher_activity: None,
            split_name: None,
            signature: ApkSignatureStatus::Unsigned,
        };

        let json = render_apk_json("app.apk", &info);
        assert!(json.contains("\"has_native_x86\": false"));
        assert!(json.contains("\"has_native_arm32\": false"));
        assert!(json.contains("\"files_count\": 1,\n  \"signature\""));
        assert!(json.contains("\"status\":\"unsigned\""));
        assert!(!json.contains("},\n}"));
        assert!(json.ends_with("\"status\":\"unsigned\"}\n}"));
    }
}
