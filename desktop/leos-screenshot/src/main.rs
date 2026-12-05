//! LEOS Screenshot entry point.

use leos_screenshot::{ScreenshotApplication, Startup};

fn main() {
    let startup = match Startup::parse() {
        Ok(startup) => startup,
        Err(error) => {
            eprintln!("leos-screenshot: {error}");
            eprintln!("Try `leos-screenshot --help` for usage.");
            std::process::exit(2);
        }
    };

    let application = ScreenshotApplication::new(startup);
    std::process::exit(application.run());
}
