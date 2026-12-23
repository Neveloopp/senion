use crate::vm::Vm;

pub mod bin;
pub mod collections;
pub mod core;
pub mod crypto;
pub mod data;
pub mod fmt;
pub mod helpers;
pub mod logging;
pub mod patterns;
pub mod semver;
pub mod stats;
pub mod system;
pub mod text;

pub use helpers::Native;

/// Install the standard library into a fresh VM.
pub fn install(vm: &mut Vm) {
    let root = vm.root.clone();
    {
        let mut env = root.borrow_mut();
        core::install(&mut env.vars);
        bin::install(&mut env.vars);
        crypto::install(&mut env.vars);
        collections::install(&mut env.vars);
        text::install(&mut env.vars);
        patterns::install(&mut env.vars);
        data::install(&mut env.vars);
        system::install(&mut env.vars);
        logging::install(&mut env.vars);
        semver::install(&mut env.vars);
        fmt::install(&mut env.vars);
        stats::install(&mut env.vars);
        crate::fetch::install(&mut env.vars);
        crate::ws::install(&mut env.vars);
        crate::tasks::install(&mut env.vars);
    }
    crate::net::install(vm);
}

pub type Globals = crate::value::Vars;
