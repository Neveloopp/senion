#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;

// Parse, expand and compile arbitrary source. Loading is anchored to a
// nonexistent directory so an input cannot import files from the host.
fuzz_target!(|data: &[u8]| {
    if data.len() > 256 * 1024 {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let base = Path::new("/nonexistent/senion-fuzz");
    if let Ok(loaded) = senion::loader::load_source("<fuzz>", text, base) {
        let _ = senion::compiler::compile_program(&loaded.program, loaded.sources, false);
    }
});
