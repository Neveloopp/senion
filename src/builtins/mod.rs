use std::collections::BTreeMap;

use crate::vm::Vm;

pub mod collections;
pub mod core;
pub mod data;
pub mod helpers;
pub mod system;
pub mod text;

pub use helpers::Native;

/// Install the standard library into a fresh VM.
pub fn install(vm: &mut Vm) {
    let root = vm.root.clone();
    {
        let mut env = root.borrow_mut();
        core::install(&mut env.vars);
        collections::install(&mut env.vars);
        text::install(&mut env.vars);
        data::install(&mut env.vars);
        system::install(&mut env.vars);
    }
    crate::net::install(vm);
}

pub type Globals = BTreeMap<String, crate::value::Value>;
