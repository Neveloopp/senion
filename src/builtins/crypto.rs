//! Native cryptography helpers: hashes, HMAC, base64 and secure randomness.
//!
//! Everything works on `bytes` or text (UTF-8) and never allocates a value
//! larger than needed. Digests are returned as lowercase hexadecimal text.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::{Digest as Sha2Digest, Sha256, Sha512};

use super::helpers::{arity, namespace, text_arg};
use super::Globals;
use crate::diag::{RuntimeError, VResult};
use crate::value::Value;
use crate::vm::Vm;

pub fn install(env: &mut Globals) {
    env.insert(
        "crypto".to_string(),
        namespace(&[
            ("sha1", b_sha1),
            ("sha256", b_sha256),
            ("sha512", b_sha512),
            ("hmac_sha256", b_hmac_sha256),
            ("hmac_sha512", b_hmac_sha512),
            ("base64_encode", b_base64_encode),
            ("base64_decode", b_base64_decode),
            ("random_bytes", b_random_bytes),
            ("constant_time_eq", b_constant_time_eq),
        ]),
    );
}

/// Accepts `bytes` or text and returns the raw bytes.
fn input_bytes(value: &Value, function: &str, index: usize) -> VResult<Vec<u8>> {
    match value {
        Value::Bytes(data) => Ok(data.to_vec()),
        Value::Text(text) => Ok(text.as_bytes().to_vec()),
        other => Err(RuntimeError::new(format!(
            "{function}: argument {} must be bytes or text, not {}",
            index + 1,
            other.type_name()
        ))),
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn b_sha1(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.sha1")?;
    let data = input_bytes(&args[0], "crypto.sha1", 0)?;
    let mut hasher = Sha1::new();
    hasher.update(&data);
    Ok(Value::text(hex_lower(&hasher.finalize())))
}

fn b_sha256(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.sha256")?;
    let data = input_bytes(&args[0], "crypto.sha256", 0)?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    Ok(Value::text(hex_lower(&hasher.finalize())))
}

fn b_sha512(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.sha512")?;
    let data = input_bytes(&args[0], "crypto.sha512", 0)?;
    let mut hasher = Sha512::new();
    hasher.update(&data);
    Ok(Value::text(hex_lower(&hasher.finalize())))
}

fn b_hmac_sha256(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "crypto.hmac_sha256")?;
    let key = input_bytes(&args[0], "crypto.hmac_sha256", 0)?;
    let message = input_bytes(&args[1], "crypto.hmac_sha256", 1)?;
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&key)
        .map_err(|_| RuntimeError::new("crypto.hmac_sha256: invalid key"))?;
    mac.update(&message);
    Ok(Value::text(hex_lower(&mac.finalize().into_bytes())))
}

fn b_hmac_sha512(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "crypto.hmac_sha512")?;
    let key = input_bytes(&args[0], "crypto.hmac_sha512", 0)?;
    let message = input_bytes(&args[1], "crypto.hmac_sha512", 1)?;
    let mut mac = <Hmac<Sha512> as KeyInit>::new_from_slice(&key)
        .map_err(|_| RuntimeError::new("crypto.hmac_sha512: invalid key"))?;
    mac.update(&message);
    Ok(Value::text(hex_lower(&mac.finalize().into_bytes())))
}

fn b_base64_encode(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.base64_encode")?;
    let data = input_bytes(&args[0], "crypto.base64_encode", 0)?;
    Ok(Value::text(STANDARD.encode(data)))
}

fn b_base64_decode(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.base64_decode")?;
    let text = text_arg(args, 0, "crypto.base64_decode")?;
    let data = STANDARD.decode(text.as_bytes()).map_err(|error| {
        RuntimeError::new(format!("crypto.base64_decode: invalid base64: {error}"))
    })?;
    Ok(Value::bytes(data))
}

fn b_random_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "crypto.random_bytes")?;
    let count = match &args[0] {
        Value::Int(value) if *value >= 0 => *value as usize,
        other => {
            return Err(RuntimeError::new(format!(
                "crypto.random_bytes: argument 1 must be a non-negative integer, not {}",
                other.type_name()
            )))
        }
    };
    if count > 1024 * 1024 {
        return Err(RuntimeError::new(
            "crypto.random_bytes: at most 1048576 bytes per call",
        ));
    }
    let mut buffer = vec![0u8; count];
    getrandom::fill(&mut buffer)
        .map_err(|error| RuntimeError::new(format!("crypto.random_bytes: {error}")))?;
    Ok(Value::bytes(buffer))
}

fn b_constant_time_eq(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "crypto.constant_time_eq")?;
    let left = input_bytes(&args[0], "crypto.constant_time_eq", 0)?;
    let right = input_bytes(&args[1], "crypto.constant_time_eq", 1)?;
    if left.len() != right.len() {
        return Ok(Value::Bool(false));
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    Ok(Value::Bool(diff == 0))
}
