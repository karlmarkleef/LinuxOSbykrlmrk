//! Live Wayland discovery probe.
//!
//! Connects to the compositor selected by `WAYLAND_DISPLAY` /
//! `WAYLAND_SOCKET`, performs the registry roundtrip, binds the presentation
//! interfaces, prints the real capabilities, then creates and destroys one
//! `wl_surface` to prove the binding is usable.
//!
//! This probe never creates a window and never presents a frame. It is a
//! diagnostic for integration environments; it exits non-zero when no
//! compositor is reachable.

use mai_graphics_bridge::wayland_connection::WaylandConnection;

fn main() {
    let connection = match WaylandConnection::connect() {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("wayland probe: connection failed: {error}");
            std::process::exit(1);
        }
    };

    let caps = connection.caps();
    println!("connected=true");
    println!("globals={}", connection.globals().len());
    for global in connection.globals().iter() {
        println!(
            "global name={} interface={} version={}",
            global.name, global.interface, global.version
        );
    }

    println!("detected={}", caps.detected);
    println!("has_compositor={}", caps.has_compositor);
    println!("compositor_version={}", caps.compositor_version);
    println!("has_linux_dmabuf={}", caps.has_linux_dmabuf);
    println!("dmabuf_version={}", caps.dmabuf_version);
    println!("has_shm={}", caps.has_shm);
    println!("has_subcompositor={}", caps.has_subcompositor);
    println!("dmabuf_format_count={}", caps.dmabuf_formats.len());
    for format in &caps.dmabuf_formats {
        println!(
            "dmabuf_format fourcc=0x{:08x} modifier=0x{:016x}",
            format.format, format.modifier
        );
    }

    match connection.create_surface() {
        Ok(surface) => {
            surface.destroy();
            if let Err(error) = connection.flush() {
                eprintln!("wayland probe: flush after surface destroy failed: {error}");
                std::process::exit(1);
            }
            match connection.roundtrip() {
                Ok(dispatched) => println!("surface_create_destroy=ok dispatched={dispatched}"),
                Err(error) => {
                    eprintln!("wayland probe: roundtrip after surface destroy failed: {error}");
                    std::process::exit(1);
                }
            }
        }
        Err(error) => {
            eprintln!("wayland probe: surface creation failed: {error}");
            std::process::exit(1);
        }
    }
}
