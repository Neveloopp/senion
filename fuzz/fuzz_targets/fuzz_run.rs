#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;

// Execute compiled source with a hard instruction budget. Programs that can
// block or touch the outside world are skipped: the VM target looks for
// panics and memory errors in the pure language runtime, not for I/O.
fuzz_target!(|data: &[u8]| {
    if data.len() > 64 * 1024 {
        return;
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    const BLOCKED: [&str; 12] = [
        "sleep", "input", "web.", "http.", "fetch", "proc.", "fs.", "ws.", "sys.", "time.",
        "rand.", "crypto.",
    ];
    if BLOCKED.iter().any(|name| text.contains(name)) {
        return;
    }
    let base = Path::new("/nonexistent/senion-fuzz");
    let Ok(loaded) = senion::loader::load_source("<fuzz>", text, base) else {
        return;
    };
    let Ok(image) = senion::compiler::compile_program(&loaded.program, loaded.sources, false)
    else {
        return;
    };
    let mut vm = senion::vm::Vm::new();
    vm.set_step_limit(Some(5_000));
    // The fuzz process uses the default thread stack, not the CLI's 64 MiB.
    vm.max_call_depth = 256;
    let _ = vm.run_image(image);
    // Top-level closures capture the root scope, so break that cycle before
    // the VM is dropped; otherwise every fuzz iteration would leak a VM.
    vm.clear_globals();
});
