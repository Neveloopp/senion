use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

use super::helpers::{arity, bytes_arg, namespace, text_arg};
use super::Globals;

pub fn install(env: &mut Globals) {
    let bin = namespace(&[
        ("to_hex", b_to_hex),
        ("from_hex", b_from_hex),
        ("to_text", b_to_text),
        ("from_text", b_from_text),
    ]);
    env.insert("bin".to_string(), bin);
}

fn b_to_hex(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "bin.to_hex")?;
    let bytes = bytes_arg(args, 0, "bin.to_hex")?;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(Value::text(out))
}

fn b_from_hex(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "bin.from_hex")?;
    let text = text_arg(args, 0, "bin.from_hex")?;
    let mut digits = Vec::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_whitespace() {
            continue;
        }
        let digit = ch.to_digit(16).ok_or_else(|| {
            RuntimeError::new(format!(
                "bin.from_hex: invalid hexadecimal character {ch:?}"
            ))
        })?;
        digits.push(digit as u8);
    }
    if digits.len() % 2 != 0 {
        return Err(RuntimeError::new(
            "bin.from_hex: hexadecimal text must have an even number of digits",
        ));
    }
    let mut out = Vec::with_capacity(digits.len() / 2);
    for pair in digits.as_chunks::<2>().0 {
        out.push((pair[0] << 4) | pair[1]);
    }
    Ok(Value::bytes(out))
}

fn b_to_text(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "bin.to_text")?;
    let bytes = bytes_arg(args, 0, "bin.to_text")?;
    String::from_utf8(bytes.to_vec())
        .map(Value::text)
        .map_err(|_| RuntimeError::new("bin.to_text: bytes are not valid UTF-8"))
}

fn b_from_text(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "bin.from_text")?;
    let text = text_arg(args, 0, "bin.from_text")?;
    Ok(Value::bytes(text))
}
