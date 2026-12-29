//! CLI entry point for `mai-bluetooth-bridge`.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use mai_bluetooth_bridge::android_ipc::{
    HostPolicy, PeerPolicy, UnixServerLimits, adapter_to_json, bind_unix_socket_checked,
    current_euid, device_to_json, gatt_to_json, json_escape, serve_ipc_reader_writer,
    serve_unix_socket_listener,
};
use mai_bluetooth_bridge::bluez_dbus::{
    BluezDbusBackend, BluezDbusConfig, validate_mac_address, validate_object_path,
};
use mai_bluetooth_bridge::{BluetoothBridge, DiscoveryTransport};

fn require_arg<'a>(args: &'a [String], i: &mut usize, flag: &str) -> &'a str {
    *i += 1;
    match args.get(*i) {
        Some(val) if !val.is_empty() && !val.starts_with("--") => val.as_str(),
        _ => {
            eprintln!("missing or invalid value for {flag}");
            std::process::exit(2);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg = BluezDbusConfig::default();
    let mut gdbus_overridden = false;
    let mut bluetoothctl_overridden = false;
    let mut mode = String::from("health");
    let mut target_mac: Option<String> = None;
    let mut discovery_transport = DiscoveryTransport::Auto;
    let mut host_policy = HostPolicy {
        allow_host_access: true,
    };
    let mut unix_socket_path: Option<PathBuf> = None;
    let mut allow_uid: Option<u32> = None;
    let mut allow_gid: Option<u32> = None;
    let mut max_connections: Option<usize> = None;
    let mut max_requests: Option<usize> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--health" => mode = "health".to_string(),
            "--status" => mode = "status".to_string(),
            "--list-devices" => mode = "list".to_string(),
            "--list-bonded" => mode = "list_bonded".to_string(),
            "--discover" => mode = "discover".to_string(),
            "--ipc-stdio" => mode = "ipc".to_string(),
            "--unix-socket" => {
                mode = "unix".to_string();
                let val = require_arg(&args, &mut i, "--unix-socket");
                if val.ends_with('/') || val.starts_with('@') {
                    eprintln!("invalid Unix socket path for --unix-socket: {val}");
                    std::process::exit(2);
                }
                unix_socket_path = Some(PathBuf::from(val));
            }
            "--allow-uid" => {
                let val = require_arg(&args, &mut i, "--allow-uid");
                match val.parse::<u32>() {
                    Ok(uid) => allow_uid = Some(uid),
                    Err(_) => {
                        eprintln!("invalid --allow-uid value (expected u32): {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--allow-gid" => {
                let val = require_arg(&args, &mut i, "--allow-gid");
                match val.parse::<u32>() {
                    Ok(gid) => allow_gid = Some(gid),
                    Err(_) => {
                        eprintln!("invalid --allow-gid value (expected u32): {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--max-connections" => {
                let val = require_arg(&args, &mut i, "--max-connections");
                match val.parse::<usize>() {
                    Ok(n) if n >= 1 => max_connections = Some(n),
                    _ => {
                        eprintln!(
                            "invalid --max-connections value (expected positive integer): {val}"
                        );
                        std::process::exit(2);
                    }
                }
            }
            "--max-requests" => {
                let val = require_arg(&args, &mut i, "--max-requests");
                match val.parse::<usize>() {
                    Ok(n) if n >= 1 => max_requests = Some(n),
                    _ => {
                        eprintln!(
                            "invalid --max-requests value (expected positive integer): {val}"
                        );
                        std::process::exit(2);
                    }
                }
            }
            "--deny-host-access" => host_policy.allow_host_access = false,
            "--gatt" => {
                mode = "gatt".to_string();
                let val = require_arg(&args, &mut i, "--gatt");
                match validate_mac_address(val) {
                    Ok(norm) => target_mac = Some(norm),
                    Err(_) => {
                        eprintln!("invalid MAC address for --gatt: {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--adapter" => {
                let val = require_arg(&args, &mut i, "--adapter");
                if validate_object_path(val).is_err() {
                    eprintln!("invalid BlueZ adapter object path for --adapter: {val}");
                    std::process::exit(2);
                }
                cfg.adapter_path = Some(val.to_string());
            }
            "--gdbus-bin" => {
                let val = require_arg(&args, &mut i, "--gdbus-bin");
                cfg.gdbus_bin = PathBuf::from(val);
                gdbus_overridden = true;
            }
            "--bluetoothctl-bin" => {
                let val = require_arg(&args, &mut i, "--bluetoothctl-bin");
                cfg.bluetoothctl_bin = Some(PathBuf::from(val));
                bluetoothctl_overridden = true;
            }
            "--timeout-secs" => {
                let val = require_arg(&args, &mut i, "--timeout-secs");
                match val.parse::<u64>() {
                    Ok(secs) if secs >= 1 => cfg.timeout = Duration::from_secs(secs),
                    _ => {
                        eprintln!("invalid --timeout-secs value (must be positive integer): {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--transport" => {
                let val = require_arg(&args, &mut i, "--transport");
                match DiscoveryTransport::parse(val) {
                    Ok(t) => discovery_transport = t,
                    Err(_) => {
                        eprintln!("invalid --transport value (expected auto, bredr, or le): {val}");
                        std::process::exit(2);
                    }
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: mai-bluetooth-bridge [--health|--status|--list-devices|--list-bonded|--discover|--gatt MAC|--ipc-stdio|--unix-socket PATH] [--allow-uid UID] [--allow-gid GID] [--max-connections N] [--max-requests N] [--adapter /org/bluez/hci0] [--gdbus-bin PATH] [--bluetoothctl-bin PATH] [--timeout-secs N] [--transport auto|bredr|le] [--deny-host-access]"
                );
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    if !gdbus_overridden && !bluetoothctl_overridden {
        let default_btctl = PathBuf::from("/usr/bin/bluetoothctl");
        if default_btctl.is_file() {
            cfg.bluetoothctl_bin = Some(default_btctl);
        }
    }

    let io_timeout = cfg.timeout.max(Duration::from_secs(5));
    let backend = BluezDbusBackend::new(cfg);
    match mode.as_str() {
        "health" => {
            let h = backend.health_check();
            let err_json = h
                .error
                .as_deref()
                .map(json_escape)
                .unwrap_or_else(|| "null".to_string());
            println!(
                "{{\"gdbus_available\":{},\"dbus_reachable\":{},\"bluez_owned\":{},\"adapter_present\":{},\"adapter_powered\":{},\"agent_manager_available\":{},\"gatt_manager_available\":{},\"supports_classic\":{},\"supports_ble\":{},\"error\":{err_json}}}",
                h.gdbus_available,
                h.dbus_reachable,
                h.bluez_owned,
                h.adapter_present,
                h.adapter_powered,
                h.agent_manager_available,
                h.gatt_manager_available,
                h.supports_classic,
                h.supports_ble
            );
            if !h.adapter_present || !h.adapter_powered {
                std::process::exit(3);
            }
        }
        "status" => {
            let bridge = BluetoothBridge::new(backend);
            match bridge.adapter_status(true) {
                Ok(a) => println!("{}", adapter_to_json(&a)),
                Err(e) => {
                    eprintln!("{{\"ok\":false,\"error\":{}}}", json_escape(&e.to_string()));
                    std::process::exit(1);
                }
            }
        }
        "list" => {
            let bridge = BluetoothBridge::new(backend);
            match bridge.list_devices(true) {
                Ok(devs) => {
                    let body: Vec<String> = devs.iter().map(device_to_json).collect();
                    println!("[{}]", body.join(","));
                }
                Err(e) => {
                    eprintln!("{{\"ok\":false,\"error\":{}}}", json_escape(&e.to_string()));
                    std::process::exit(1);
                }
            }
        }
        "list_bonded" => {
            let bridge = BluetoothBridge::new(backend);
            match bridge.list_bonded_devices(true) {
                Ok(devs) => {
                    let body: Vec<String> = devs.iter().map(device_to_json).collect();
                    println!("[{}]", body.join(","));
                }
                Err(e) => {
                    eprintln!("{{\"ok\":false,\"error\":{}}}", json_escape(&e.to_string()));
                    std::process::exit(1);
                }
            }
        }
        "discover" => {
            let mut bridge = BluetoothBridge::new(backend);
            match bridge.discover_devices_with_transport(true, discovery_transport) {
                Ok(devs) => {
                    let body: Vec<String> = devs.iter().map(device_to_json).collect();
                    println!("[{}]", body.join(","));
                }
                Err(e) => {
                    eprintln!("{{\"ok\":false,\"error\":{}}}", json_escape(&e.to_string()));
                    std::process::exit(1);
                }
            }
        }
        "gatt" => {
            let Some(mac) = target_mac else {
                eprintln!("--gatt requires a MAC address");
                std::process::exit(2);
            };
            let bridge = BluetoothBridge::new(backend);
            match bridge.list_gatt(true, &mac) {
                Ok(svcs) => println!("{}", gatt_to_json(&svcs)),
                Err(e) => {
                    eprintln!("{{\"ok\":false,\"error\":{}}}", json_escape(&e.to_string()));
                    std::process::exit(1);
                }
            }
        }
        "ipc" => {
            let mut bridge = BluetoothBridge::new(backend);
            let stdin = io::stdin();
            let mut locked = stdin.lock();
            let mut stdout = io::stdout();
            if let Err(e) = serve_ipc_reader_writer(
                &mut bridge,
                &mut locked,
                &mut stdout,
                host_policy,
                max_requests,
            ) {
                eprintln!("mai-bluetooth-bridge IPC stdin error: {e}");
                std::process::exit(1);
            }
        }
        "unix" => {
            let Some(sock_path) = unix_socket_path else {
                eprintln!("--unix-socket requires a path");
                std::process::exit(2);
            };
            let peer_policy = PeerPolicy {
                allowed_uid: allow_uid.unwrap_or_else(current_euid),
                allowed_gid: allow_gid,
            };
            let (listener, _guard) = match bind_unix_socket_checked(&sock_path, allow_gid) {
                Ok(pair) => pair,
                Err(e) => {
                    eprintln!(
                        "mai-bluetooth-bridge failed to bind Unix socket {}: {e}",
                        sock_path.display()
                    );
                    std::process::exit(1);
                }
            };
            eprintln!("mai-bluetooth-bridge listening on {}", sock_path.display());
            let mut bridge = BluetoothBridge::new(backend);
            let limits = UnixServerLimits {
                io_timeout,
                max_connections,
                max_requests,
            };
            if let Err(e) =
                serve_unix_socket_listener(&mut bridge, &listener, peer_policy, host_policy, limits)
            {
                eprintln!("mai-bluetooth-bridge Unix socket server error: {e}");
                std::process::exit(1);
            }
        }
        _ => std::process::exit(2),
    }
}
