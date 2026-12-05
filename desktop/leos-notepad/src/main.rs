//! LEOS Notepad main entry point

use leos_notepad::NotepadApplication;

fn main() {
    let app = NotepadApplication::new("com.marklinux.leos-notepad");
    std::process::exit(app.run(&std::env::args().collect::<Vec<_>>()));
}
