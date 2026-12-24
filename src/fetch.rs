//! Native HTTP client bindings for `fetch.*` and `http.*`.
//!
//! Both namespaces share the same socket/TLS engine from [`crate::http_client`]
//! and never spawn `curl` or another process. The response shape of `http.*`
//! stays compatible with earlier releases; `fetch.*` adds `body_bytes`,
//! `header_values`, `cookies` and the final `url`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;

use url::Url;

use crate::builtins::helpers::{arity, namespace};
use crate::builtins::Globals;
use crate::diag::{RuntimeError, VResult};
use crate::http_client::{
    self, ProxySetting, RequestBody, RequestOptions, Response, TlsOptions, MAX_BUFFERED_BODY,
};
use crate::value::{Map, Value};
use crate::vm::Vm;

const BODY_TEXT_LIMIT: usize = 8 * 1024 * 1024;

/// Register the `fetch` namespace. `http` is registered from `net::install`.
pub fn install(env: &mut Globals) {
    env.insert("fetch".to_string(), fetch_namespace());
}

/// Namespace value for `fetch.*`.
pub fn fetch_namespace() -> Value {
    namespace(&[
        ("request", fetch_api::request),
        ("get", fetch_api::get),
        ("post", fetch_api::post),
        ("put", fetch_api::put),
        ("patch", fetch_api::patch),
        ("delete", fetch_api::delete),
        ("head", fetch_api::head),
        ("options", fetch_api::options),
        ("get_json", fetch_api::get_json),
        ("post_json", fetch_api::post_json),
        ("put_json", fetch_api::put_json),
        ("patch_json", fetch_api::patch_json),
        ("delete_json", fetch_api::delete_json),
        ("get_bytes", fetch_api::get_bytes),
        ("post_bytes", fetch_api::post_bytes),
        ("put_bytes", fetch_api::put_bytes),
        ("patch_bytes", fetch_api::patch_bytes),
        ("download", fetch_api::download),
        ("post_multipart", fetch_api::post_multipart),
        ("post_form", fetch_api::post_form),
    ])
}

/// Namespace value for `http.*` (same native engine as `fetch.*`).
pub fn http_namespace() -> Value {
    namespace(&[
        ("request", http_api::request),
        ("get", http_api::get),
        ("post", http_api::post),
        ("put", http_api::put),
        ("patch", http_api::patch),
        ("delete", http_api::delete),
        ("head", http_api::head),
        ("options", http_api::options),
        ("get_json", http_api::get_json),
        ("post_json", http_api::post_json),
        ("put_json", http_api::put_json),
        ("patch_json", http_api::patch_json),
        ("delete_json", http_api::delete_json),
        ("get_bytes", http_api::get_bytes),
        ("post_bytes", http_api::post_bytes),
        ("put_bytes", http_api::put_bytes),
        ("patch_bytes", http_api::patch_bytes),
        ("download", http_api::download),
        ("post_multipart", http_api::post_multipart),
        ("post_form", http_api::post_form),
    ])
}

macro_rules! namespace_api {
    ($module:ident, $prefix:literal) => {
        pub mod $module {
            use super::*;

            pub fn request(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                request_native(concat!($prefix, ".request"), vm, args)
            }
            pub fn get(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_without_body(concat!($prefix, ".get"), "GET", vm, args)
            }
            pub fn delete(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_without_body(concat!($prefix, ".delete"), "DELETE", vm, args)
            }
            pub fn head(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_without_body(concat!($prefix, ".head"), "HEAD", vm, args)
            }
            pub fn options(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_without_body(concat!($prefix, ".options"), "OPTIONS", vm, args)
            }
            pub fn post(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_with_body(concat!($prefix, ".post"), "POST", vm, args)
            }
            pub fn put(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_with_body(concat!($prefix, ".put"), "PUT", vm, args)
            }
            pub fn patch(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                method_with_body(concat!($prefix, ".patch"), "PATCH", vm, args)
            }
            pub fn get_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                get_json_native(concat!($prefix, ".get_json"), "GET", vm, args)
            }
            pub fn post_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                json_with_body(concat!($prefix, ".post_json"), "POST", vm, args)
            }
            pub fn put_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                json_with_body(concat!($prefix, ".put_json"), "PUT", vm, args)
            }
            pub fn patch_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                json_with_body(concat!($prefix, ".patch_json"), "PATCH", vm, args)
            }
            pub fn delete_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                get_json_native(concat!($prefix, ".delete_json"), "DELETE", vm, args)
            }
            pub fn get_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                bytes_without_body(concat!($prefix, ".get_bytes"), "GET", vm, args)
            }
            pub fn post_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                bytes_with_body(concat!($prefix, ".post_bytes"), "POST", vm, args)
            }
            pub fn put_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                bytes_with_body(concat!($prefix, ".put_bytes"), "PUT", vm, args)
            }
            pub fn patch_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                bytes_with_body(concat!($prefix, ".patch_bytes"), "PATCH", vm, args)
            }
            pub fn download(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                download_native(concat!($prefix, ".download"), vm, args)
            }
            pub fn post_multipart(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                multipart_native(concat!($prefix, ".post_multipart"), $prefix, vm, args)
            }
            pub fn post_form(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
                form_native(concat!($prefix, ".post_form"), $prefix, vm, args)
            }
        }
    };
}

namespace_api!(fetch_api, "fetch");
namespace_api!(http_api, "http");

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    Fetch,
    Http,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResponseKind {
    Text,
    Bytes,
}

struct PreparedOptions {
    client: RequestOptions,
    body: Option<Vec<u8>>,
    max_body: usize,
    throw: bool,
}

fn text_arg(args: &[Value], index: usize, function: &str) -> VResult<String> {
    match args.get(index) {
        Some(Value::Text(text)) => Ok(text.to_string()),
        other => Err(RuntimeError::new(format!(
            "{function}: argument {} must be text, got {}",
            index + 1,
            other.map(Value::type_name).unwrap_or("nothing")
        ))),
    }
}

fn options_map(args: &[Value], index: usize, function: &str) -> VResult<Map> {
    match args.get(index) {
        None | Some(Value::Nil) => Ok(Map::new()),
        Some(Value::Map(map)) => Ok(map.borrow().clone()),
        Some(other) => Err(RuntimeError::new(format!(
            "{function}: options must be a map, got {}",
            other.type_name()
        ))),
    }
}

fn validate_header_name(name: &str, function: &str) -> VResult<()> {
    if name.is_empty()
        || name.bytes().any(|byte| {
            byte <= b' ' || byte == 0x7f || byte == b':' || byte == b'\r' || byte == b'\n'
        })
    {
        return Err(RuntimeError::new(format!(
            "{function}: invalid header name `{name}`"
        )));
    }
    Ok(())
}

fn validate_header_value(name: &str, value: &str, function: &str) -> VResult<()> {
    if value.contains('\r') || value.contains('\n') {
        return Err(RuntimeError::new(format!(
            "{function}: header `{name}` must not contain CR or LF"
        )));
    }
    Ok(())
}

fn validate_method(method: &str, function: &str) -> VResult<()> {
    if method.is_empty()
        || !method
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte == b'-')
    {
        return Err(RuntimeError::new(format!(
            "{function}: invalid HTTP method `{method}`"
        )));
    }
    Ok(())
}

fn validate_url(url: &str, function: &str) -> VResult<()> {
    if url.contains('\r') || url.contains('\n') {
        return Err(RuntimeError::new(format!(
            "{function}: URL cannot contain newlines"
        )));
    }
    let redacted = http_client::redact_url(url);
    let parsed = Url::parse(url).map_err(|error| {
        RuntimeError::new(format!("{function}: invalid URL `{redacted}`: {error}"))
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(RuntimeError::new(format!(
            "{function}: unsupported URL scheme `{}`",
            parsed.scheme()
        )));
    }
    Ok(())
}

fn parse_options(map: &Map, function: &str) -> VResult<PreparedOptions> {
    let mut client = RequestOptions::default();
    if let Some(value) = map.get("headers") {
        let Value::Map(headers) = value else {
            if !value.is_nil() {
                return Err(RuntimeError::new(format!(
                    "{function}: headers must be a map, got {}",
                    value.type_name()
                )));
            }
            return parse_remaining_options(map, function, client);
        };
        for (name, value) in headers.borrow().iter() {
            validate_header_name(name, function)?;
            let value = value.to_text();
            validate_header_value(name, &value, function)?;
            client.headers.push((name.clone(), value));
        }
    }
    parse_remaining_options(map, function, client)
}

fn parse_remaining_options(
    map: &Map,
    function: &str,
    mut client: RequestOptions,
) -> VResult<PreparedOptions> {
    if let Some(value) = map.get("query") {
        if !value.is_nil() {
            let Value::Map(query) = value else {
                return Err(RuntimeError::new(format!(
                    "{function}: query must be a map, got {}",
                    value.type_name()
                )));
            };
            for (name, value) in query.borrow().iter() {
                client.query.push((name.clone(), value.to_text()));
            }
        }
    }
    if let Some(value) = map.get("timeout") {
        if !value.is_nil() {
            let seconds = match value {
                Value::Int(value) if *value >= 0 => *value as f64,
                Value::Float(value) if *value >= 0.0 && value.is_finite() => *value,
                other => {
                    return Err(RuntimeError::new(format!(
                        "{function}: timeout must be a non-negative number, not {}",
                        other.type_name()
                    )))
                }
            };
            client.timeout = http_client::timeout_from_seconds(seconds)
                .map_err(|error| RuntimeError::new(format!("{function}: {error}")))?;
        }
    }
    if let Some(value) = map.get("proxy") {
        client.proxy = match value {
            Value::Nil => ProxySetting::Disabled,
            Value::Text(text) if text.trim().is_empty() => ProxySetting::Disabled,
            Value::Text(text) => ProxySetting::Url(text.to_string()),
            other => {
                return Err(RuntimeError::new(format!(
                    "{function}: proxy must be text or nil, not {}",
                    other.type_name()
                )))
            }
        };
    }
    if let Some(value) = map.get("tls") {
        if !value.is_nil() {
            let Value::Map(tls) = value else {
                return Err(RuntimeError::new(format!(
                    "{function}: tls must be a map, got {}",
                    value.type_name()
                )));
            };
            let tls = tls.borrow();
            let path = |key: &str| -> VResult<Option<PathBuf>> {
                match tls.get(key) {
                    None | Some(Value::Nil) => Ok(None),
                    Some(Value::Text(text)) => Ok(Some(PathBuf::from(text.as_ref()))),
                    Some(other) => Err(RuntimeError::new(format!(
                        "{function}: tls.{key} must be text, got {}",
                        other.type_name()
                    ))),
                }
            };
            client.tls = TlsOptions {
                ca_cert: path("ca_cert")?,
                client_cert: path("client_cert")?,
                client_key: path("client_key")?,
            };
        }
    }
    let mut max_body = MAX_BUFFERED_BODY;
    if let Some(value) = map.get("max_body") {
        if !value.is_nil() {
            max_body = match value {
                Value::Int(value) if *value >= 0 => usize::try_from(*value)
                    .map_err(|_| RuntimeError::new(format!("{function}: max_body is too large")))?,
                other => {
                    return Err(RuntimeError::new(format!(
                        "{function}: max_body must be a non-negative integer, not {}",
                        other.type_name()
                    )))
                }
            };
        }
    }
    let throw = match map.get("throw") {
        None | Some(Value::Nil) => false,
        Some(Value::Bool(value)) => *value,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "{function}: throw must be a bool, not {}",
                other.type_name()
            )))
        }
    };
    let body = match map.get("body") {
        None | Some(Value::Nil) => None,
        Some(Value::Text(text)) => Some(text.as_bytes().to_vec()),
        Some(Value::Bytes(data)) => Some(data.to_vec()),
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "{function}: body must be text or bytes, not {}",
                other.type_name()
            )))
        }
    };
    Ok(PreparedOptions {
        client,
        body,
        max_body,
        throw,
    })
}

fn body_argument(args: &[Value], index: usize, function: &str) -> VResult<Vec<u8>> {
    match args.get(index) {
        Some(Value::Text(text)) => Ok(text.as_bytes().to_vec()),
        Some(Value::Bytes(data)) => Ok(data.to_vec()),
        other => Err(RuntimeError::new(format!(
            "{function}: body must be text or bytes, not {}",
            other.map(Value::type_name).unwrap_or("nothing")
        ))),
    }
}

fn header_map(headers: &[(String, String)]) -> Value {
    let mut map = Map::new();
    for (name, value) in headers {
        map.insert(name.clone(), Value::text(value.clone()));
    }
    Value::map(map)
}

fn response_value(response: Response, flavor: Flavor, kind: ResponseKind) -> Value {
    let status = Value::Int(response.status as i64);
    let ok = Value::Bool((200..300).contains(&response.status));
    let headers = header_map(&response.headers);
    match flavor {
        Flavor::Http => {
            let mut map = Map::new();
            map.insert("status".into(), status);
            map.insert("ok".into(), ok);
            map.insert("headers".into(), headers);
            match kind {
                ResponseKind::Text => {
                    map.insert(
                        "body".into(),
                        Value::text(String::from_utf8_lossy(&response.body).into_owned()),
                    );
                }
                ResponseKind::Bytes => {
                    map.insert("body".into(), Value::bytes(response.body));
                }
            }
            Value::map(map)
        }
        Flavor::Fetch => {
            let mut grouped: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
            let mut cookies = Vec::new();
            for (name, value) in &response.headers {
                grouped
                    .entry(name.as_str())
                    .or_default()
                    .push(Value::text(value.clone()));
                if name == "set-cookie" {
                    cookies.push(Value::text(value.clone()));
                }
            }
            let header_values = Value::map_from(
                grouped
                    .into_iter()
                    .map(|(name, values)| (name.to_string(), Value::list(values))),
            );
            let text = if kind == ResponseKind::Text && response.body.len() <= BODY_TEXT_LIMIT {
                String::from_utf8_lossy(&response.body).into_owned()
            } else {
                String::new()
            };
            let body_bytes = Value::bytes(response.body);
            let body = match kind {
                ResponseKind::Bytes => body_bytes.clone(),
                ResponseKind::Text => Value::text(text),
            };
            let mut map = Map::new();
            map.insert("status".into(), status);
            map.insert("ok".into(), ok);
            map.insert("url".into(), Value::text(response.url));
            map.insert("headers".into(), headers);
            map.insert("header_values".into(), header_values);
            map.insert("cookies".into(), Value::list(cookies));
            map.insert("body".into(), body);
            map.insert("body_bytes".into(), body_bytes);
            Value::map(map)
        }
    }
}

fn error_response_value(error: &str, url: &str, flavor: Flavor, kind: ResponseKind) -> Value {
    let mut map = Map::new();
    map.insert("status".into(), Value::Int(0));
    map.insert("ok".into(), Value::Bool(false));
    map.insert("error".into(), Value::text(error.to_string()));
    map.insert("headers".into(), Value::map(Map::new()));
    match flavor {
        Flavor::Http => {
            map.insert(
                "body".into(),
                match kind {
                    ResponseKind::Bytes => Value::bytes(Vec::new()),
                    ResponseKind::Text => Value::text(String::new()),
                },
            );
            Value::map(map)
        }
        Flavor::Fetch => {
            map.insert("url".into(), Value::text(http_client::redact_url(url)));
            map.insert("header_values".into(), Value::map(Map::new()));
            map.insert("cookies".into(), Value::list(Vec::new()));
            map.insert(
                "body".into(),
                match kind {
                    ResponseKind::Bytes => Value::bytes(Vec::new()),
                    ResponseKind::Text => Value::text(String::new()),
                },
            );
            map.insert("body_bytes".into(), Value::bytes(Vec::new()));
            Value::map(map)
        }
    }
}

fn send_body(
    function: &str,
    method: &str,
    url: &str,
    opts: &Map,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    flavor: Flavor,
    kind: ResponseKind,
) -> VResult<Value> {
    let prepared = parse_options(opts, function)?;
    validate_url(url, function)?;
    let option_body;
    let body_ref = if let Some(body) = body {
        Some(body)
    } else if let Some(bytes) = prepared.body {
        option_body = RequestBody::from_bytes(bytes);
        Some(&option_body)
    } else {
        None
    };
    match http_client::execute_buffered(
        method,
        url,
        &prepared.client,
        body_ref,
        default_content_type,
        prepared.max_body,
    ) {
        Ok(response) => Ok(response_value(response, flavor, kind)),
        Err(error) => {
            if prepared.throw {
                Err(RuntimeError::new(format!("{function}: {error}")))
            } else {
                Ok(error_response_value(&error, url, flavor, kind))
            }
        }
    }
}

fn send_json(
    function: &str,
    method: &str,
    url: &str,
    opts: &Map,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
) -> VResult<Value> {
    let prepared = parse_options(opts, function)?;
    validate_url(url, function)?;
    let option_body;
    let body_ref = if let Some(body) = body {
        Some(body)
    } else if let Some(bytes) = prepared.body {
        option_body = RequestBody::from_bytes(bytes);
        Some(&option_body)
    } else {
        None
    };
    let response = match http_client::execute_buffered(
        method,
        url,
        &prepared.client,
        body_ref,
        default_content_type,
        prepared.max_body,
    ) {
        Ok(response) => response,
        Err(error) => {
            return Err(RuntimeError::new(format!(
                "{function}: network error after HTTP 0: {error}"
            )))
        }
    };
    json_from_response(function, response)
}

fn json_from_response(function: &str, response: Response) -> VResult<Value> {
    let text = String::from_utf8_lossy(&response.body);
    if text.trim().is_empty() {
        return Err(RuntimeError::new(format!(
            "{function}: HTTP {} returned an empty body",
            response.status
        )));
    }
    crate::json::decode(&text).map_err(|error| {
        let snippet: String = text.chars().take(200).collect();
        let ellipsis = if text.chars().count() > 200 {
            "..."
        } else {
            ""
        };
        RuntimeError::new(format!(
            "{function}: HTTP {} returned invalid JSON ({error}); body: {snippet}{ellipsis}",
            response.status
        ))
    })
}

fn request_native(function: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let method = text_arg(args, 0, function)?.to_uppercase();
    validate_method(&method, function)?;
    let url = text_arg(args, 1, function)?;
    let opts = options_map(args, 2, function)?;
    let flavor = if function.starts_with("http.") {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        &method,
        &url,
        &opts,
        None,
        Some("application/x-www-form-urlencoded"),
        flavor,
        ResponseKind::Text,
    )
}

fn method_without_body(
    function: &str,
    method: &str,
    _vm: &mut Vm,
    args: &[Value],
) -> VResult<Value> {
    arity(args, 1, 2, function)?;
    let url = text_arg(args, 0, function)?;
    let opts = options_map(args, 1, function)?;
    let flavor = if function.starts_with("http.") {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        method,
        &url,
        &opts,
        None,
        Some("application/x-www-form-urlencoded"),
        flavor,
        ResponseKind::Text,
    )
}

fn method_with_body(function: &str, method: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let url = text_arg(args, 0, function)?;
    let bytes = body_argument(args, 1, function)?;
    let opts = options_map(args, 2, function)?;
    let body = RequestBody::from_bytes(bytes);
    let flavor = if function.starts_with("http.") {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        method,
        &url,
        &opts,
        Some(&body),
        Some("application/x-www-form-urlencoded"),
        flavor,
        ResponseKind::Text,
    )
}

fn bytes_without_body(
    function: &str,
    method: &str,
    _vm: &mut Vm,
    args: &[Value],
) -> VResult<Value> {
    arity(args, 1, 2, function)?;
    let url = text_arg(args, 0, function)?;
    let opts = options_map(args, 1, function)?;
    let flavor = if function.starts_with("http.") {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        method,
        &url,
        &opts,
        None,
        Some("application/x-www-form-urlencoded"),
        flavor,
        ResponseKind::Bytes,
    )
}

fn bytes_with_body(function: &str, method: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let url = text_arg(args, 0, function)?;
    let bytes = body_argument(args, 1, function)?;
    let opts = options_map(args, 2, function)?;
    let body = RequestBody::from_bytes(bytes);
    let flavor = if function.starts_with("http.") {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        method,
        &url,
        &opts,
        Some(&body),
        Some("application/octet-stream"),
        flavor,
        ResponseKind::Bytes,
    )
}

fn get_json_native(function: &str, method: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, function)?;
    let url = text_arg(args, 0, function)?;
    let opts = options_map(args, 1, function)?;
    send_json(
        function,
        method,
        &url,
        &opts,
        None,
        Some("application/x-www-form-urlencoded"),
    )
}

fn json_with_body(function: &str, method: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let url = text_arg(args, 0, function)?;
    let encoded = args[1]
        .to_json()
        .map_err(|error| RuntimeError::new(format!("{function}: {error}")))?;
    let opts = options_map(args, 2, function)?;
    let body = RequestBody::from_text(&encoded);
    send_json(
        function,
        method,
        &url,
        &opts,
        Some(&body),
        Some("application/json"),
    )
}

fn set_header(opts: &mut Map, name: &str, value: String) {
    let mut headers = match opts.get("headers") {
        Some(Value::Map(map)) => map.borrow().clone(),
        _ => Map::new(),
    };
    let existing: Vec<String> = headers
        .keys()
        .filter(|key| key.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    for key in existing {
        headers.remove(&key);
    }
    headers.insert(name.to_ascii_lowercase(), Value::text(value));
    opts.insert("headers".into(), Value::map(headers));
}

fn multipart_param(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' | '\n' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

fn multipart_body(
    function: &str,
    fields: &Map,
    files: Option<&Map>,
    boundary: &str,
) -> VResult<RequestBody> {
    let mut body = RequestBody::default();
    for (name, value) in fields.iter() {
        body.push_text(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n",
            multipart_param(name)
        ));
        body.push_text(&value.to_text());
        body.push_text("\r\n");
    }
    if let Some(files) = files {
        for (field, spec) in files.iter() {
            let (filename, content_type, source): (String, String, MultipartSource) = match spec {
                Value::Bytes(data) => (
                    field.clone(),
                    "application/octet-stream".to_string(),
                    MultipartSource::Bytes(data.to_vec()),
                ),
                Value::Text(text) => (
                    field.clone(),
                    "application/octet-stream".to_string(),
                    MultipartSource::Bytes(text.as_bytes().to_vec()),
                ),
                Value::Map(meta) => {
                    let meta = meta.borrow();
                    let filename = meta
                        .get("filename")
                        .and_then(Value::as_text)
                        .unwrap_or(field)
                        .to_string();
                    let content_type = meta
                        .get("content_type")
                        .and_then(Value::as_text)
                        .unwrap_or("application/octet-stream")
                        .to_string();
                    let source = if let Some(data) = meta.get("data") {
                        match data {
                            Value::Bytes(data) => MultipartSource::Bytes(data.to_vec()),
                            Value::Text(text) => MultipartSource::Bytes(text.as_bytes().to_vec()),
                            other => {
                                return Err(RuntimeError::new(format!(
                                    "{function}: file `{field}` data must be bytes or text, not {}",
                                    other.type_name()
                                )))
                            }
                        }
                    } else if let Some(path) = meta.get("path").and_then(Value::as_text) {
                        MultipartSource::File(PathBuf::from(path))
                    } else {
                        return Err(RuntimeError::new(format!(
                            "{function}: file `{field}` needs `data` or `path`"
                        )));
                    };
                    (filename, content_type, source)
                }
                other => {
                    return Err(RuntimeError::new(format!(
                        "{function}: file `{field}` must be bytes, text or a map, not {}",
                        other.type_name()
                    )))
                }
            };
            body.push_text(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {content_type}\r\n\r\n",
                multipart_param(field),
                multipart_param(&filename)
            ));
            match source {
                MultipartSource::Bytes(data) => body.push_bytes(data),
                MultipartSource::File(path) => body
                    .push_file(&path)
                    .map_err(|error| RuntimeError::new(format!("{function}: {error}")))?,
            }
            body.push_text("\r\n");
        }
    }
    body.push_text(&format!("--{boundary}--\r\n"));
    Ok(body)
}

enum MultipartSource {
    Bytes(Vec<u8>),
    File(PathBuf),
}

fn multipart_native(
    function: &str,
    namespace: &str,
    vm: &mut Vm,
    args: &[Value],
) -> VResult<Value> {
    arity(args, 2, 4, function)?;
    let url = text_arg(args, 0, function)?;
    let fields = match &args[1] {
        Value::Map(map) => map.borrow().clone(),
        other => {
            return Err(RuntimeError::new(format!(
                "{function}: fields must be a map, got {}",
                other.type_name()
            )))
        }
    };
    let files = match args.get(2) {
        Some(Value::Map(map)) => Some(map.borrow().clone()),
        Some(Value::Nil) | None => None,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "{function}: files must be a map, not {}",
                other.type_name()
            )))
        }
    };
    let mut opts = options_map(args, 3, function)?;
    let boundary = format!("senion-{}-{:x}", std::process::id(), vm.random_u64());
    let body = multipart_body(function, &fields, files.as_ref(), &boundary)?;
    set_header(
        &mut opts,
        "content-type",
        format!("multipart/form-data; boundary={boundary}"),
    );
    let flavor = if namespace == "http" {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        "POST",
        &url,
        &opts,
        Some(&body),
        None,
        flavor,
        ResponseKind::Text,
    )
}

fn form_native(function: &str, namespace: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let url = text_arg(args, 0, function)?;
    let fields = match &args[1] {
        Value::Map(map) => map.borrow().clone(),
        other => {
            return Err(RuntimeError::new(format!(
                "{function}: fields must be a map, got {}",
                other.type_name()
            )))
        }
    };
    let opts = options_map(args, 2, function)?;
    let encoded = crate::net::encode_query(&fields);
    let body = RequestBody::from_text(&encoded);
    let flavor = if namespace == "http" {
        Flavor::Http
    } else {
        Flavor::Fetch
    };
    send_body(
        function,
        "POST",
        &url,
        &opts,
        Some(&body),
        Some("application/x-www-form-urlencoded"),
        flavor,
        ResponseKind::Text,
    )
}

struct LazyDownload {
    path: PathBuf,
    file: Option<File>,
}

impl LazyDownload {
    fn new(path: PathBuf) -> Self {
        LazyDownload { path, file: None }
    }

    fn ensure_file(&mut self) -> io::Result<&mut File> {
        if self.file.is_none() {
            self.file = Some(File::create(&self.path)?);
        }
        Ok(self.file.as_mut().expect("file was just created"))
    }

    fn finish(&mut self) -> io::Result<u64> {
        let file = self.ensure_file()?;
        file.flush()?;
        Ok(file.metadata()?.len())
    }

    fn abort(&mut self) {
        if self.file.take().is_some() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Write for LazyDownload {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.ensure_file()?.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.file {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

fn download_native(function: &str, _vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, function)?;
    let url = text_arg(args, 0, function)?;
    let path = PathBuf::from(text_arg(args, 1, function)?);
    let opts = options_map(args, 2, function)?;
    let prepared = parse_options(&opts, function)?;
    validate_url(&url, function)?;
    let mut target = LazyDownload::new(path.clone());
    match http_client::execute_to_writer("GET", &url, &prepared.client, None, None, &mut target) {
        Ok(response) => {
            let size = match target.finish() {
                Ok(size) => size,
                Err(error) => {
                    target.abort();
                    let error =
                        format!("{function}: could not finalize {}: {error}", path.display());
                    return if prepared.throw {
                        Err(RuntimeError::new(error))
                    } else {
                        Ok(download_error(&error))
                    };
                }
            };
            let mut map = Map::new();
            map.insert("status".into(), Value::Int(response.status as i64));
            map.insert(
                "ok".into(),
                Value::Bool((200..300).contains(&response.status)),
            );
            map.insert(
                "path".into(),
                Value::text(path.to_string_lossy().into_owned()),
            );
            map.insert("size".into(), Value::Int(size as i64));
            map.insert("headers".into(), header_map(&response.headers));
            Ok(Value::map(map))
        }
        Err(error) => {
            target.abort();
            if prepared.throw {
                Err(RuntimeError::new(format!("{function}: {error}")))
            } else {
                Ok(download_error(&error))
            }
        }
    }
}

fn download_error(error: &str) -> Value {
    let mut map = Map::new();
    map.insert("status".into(), Value::Int(0));
    map.insert("ok".into(), Value::Bool(false));
    map.insert("error".into(), Value::text(error.to_string()));
    map.insert("headers".into(), Value::map(Map::new()));
    Value::map(map)
}
