//! Diagnostic: list entries from an initramfs using the production parser.

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: list_initramfs <image>");
    match mark_recovery_usb::live_initramfs::list_initramfs_entries(std::path::Path::new(&path)) {
        Ok(entries) => {
            println!("count={}", entries.len());
            for entry in entries.iter() {
                println!("{}", entry);
            }
            for entry in entries.iter().filter(|entry| {
                entry.contains("squashfs")
                    || entry.contains("overlay")
                    || entry.contains("loop.ko")
                    || entry.contains("isofs")
                    || entry.contains("sr_mod")
                    || entry.contains("marklinux")
                    || entry.as_str() == "init"
                    || entry.as_str() == "config"
            }) {
                println!("MATCH {}", entry);
            }
        }
        Err(error) => {
            eprintln!("ERR: {}", error);
            std::process::exit(1);
        }
    }
}
