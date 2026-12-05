//! LEOS Paint main entry point

use leos_paint::PaintApplication;

fn main() {
    let app = PaintApplication::new("com.marklinux.leos-paint");
    std::process::exit(app.run(&std::env::args().collect::<Vec<_>>()));
}
