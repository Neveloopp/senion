//! HTTP client, HTTP server and URL helpers for Senion.
//!
//! The server uses only `std` and is intentionally single-threaded so it stays
//! small and predictable. The client shells out to `curl`, which gives us HTTPS
//! support on every platform without pulling a TLS stack into the compiler.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::diag::{RuntimeError, VResult};
use crate::tls::ReadWrite;
use crate::value::Map;
use crate::value::{quote_text, Value};
use crate::vm::Vm;

type Native = fn(&mut Vm, &[Value]) -> VResult<Value>;

fn native(name: &'static str, func: Native) -> Value {
    Value::native(name, func)
}

fn namespace(entries: &[(&'static str, Native)]) -> Value {
    let mut map = BTreeMap::new();
    for (name, func) in entries {
        map.insert((*name).to_string(), native(name, *func));
    }
    Value::map(map)
}

pub fn install(vm: &mut Vm) {
    let http = namespace(&[
        ("request", http_request),
        ("get", http_get),
        ("post", http_post),
        ("put", http_put),
        ("patch", http_patch),
        ("delete", http_delete),
        ("get_json", http_get_json),
        ("post_json", http_post_json),
        ("get_bytes", http_get_bytes),
        ("post_bytes", http_post_bytes),
        ("download", http_download),
        ("post_multipart", http_post_multipart),
    ]);
    let web = namespace(&[
        ("serve", web_serve),
        ("serve_static", web_serve_static),
        ("static", web_static),
        ("text", web_text),
        ("bytes", web_bytes),
        ("html", web_html),
        ("json", web_json),
        ("redirect", web_redirect),
        ("not_found", web_not_found),
        ("error", web_error),
        ("match", web_match),
        ("parse_query", url_parse_query),
    ]);
    let url = namespace(&[
        ("encode", url_encode_fn),
        ("decode", url_decode_fn),
        ("query", url_query_fn),
        ("parse_query", url_parse_query),
    ]);
    let root = vm.root.clone();
    let mut env = root.borrow_mut();
    env.vars.insert("http".to_string(), http);
    env.vars.insert("web".to_string(), web);
    env.vars.insert("url".to_string(), url);
}

// ---------------------------------------------------------------------------
// Generic helpers
// ---------------------------------------------------------------------------

fn arity(args: &[Value], min: usize, max: usize, name: &str) -> VResult<()> {
    if args.len() < min || args.len() > max {
        return Err(RuntimeError::new(format!(
            "{name} expects {} argument(s), got {}",
            if min == max {
                min.to_string()
            } else {
                format!("{min} to {max}")
            },
            args.len()
        )));
    }
    Ok(())
}

fn text_arg<'a>(args: &'a [Value], index: usize, name: &str) -> VResult<&'a str> {
    args.get(index)
        .and_then(Value::as_text)
        .ok_or_else(|| RuntimeError::new(format!("{name} expects text at argument {}", index + 1)))
}

fn optional_text(args: &[Value], index: usize) -> Option<&str> {
    args.get(index).and_then(Value::as_text)
}

fn int_arg(args: &[Value], index: usize, name: &str) -> VResult<i64> {
    args.get(index).and_then(Value::as_int).ok_or_else(|| {
        RuntimeError::new(format!(
            "{name} expects an integer at argument {}",
            index + 1
        ))
    })
}

fn options(args: &[Value], index: usize) -> Option<Rc<RefCell<Map>>> {
    match args.get(index) {
        Some(Value::Map(map)) => Some(map.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// URL helpers
// ---------------------------------------------------------------------------

pub fn percent_encode(input: &str, space_plus: bool) -> String {
    let mut out = String::new();
    for byte in input.as_bytes() {
        let c = *byte as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else if c == ' ' && space_plus {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn percent_decode(input: &str, plus_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let high = hex_digit(bytes[i + 1]);
                let low = hex_digit(bytes[i + 2]);
                match (high, low) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        i += 3;
                    }
                    _ => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' if plus_space => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn encode_query(pairs: &Map) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                percent_encode(key, true),
                percent_encode(&value.to_text(), true)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

pub fn parse_query_string(query: &str) -> Map {
    let mut map = Map::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        map.insert(
            percent_decode(key, true),
            Value::text(percent_decode(value, true)),
        );
    }
    map
}

fn url_encode_fn(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "url.encode")?;
    let plus = args.get(1).map(|v| v.truthy()).unwrap_or(false);
    Ok(Value::text(percent_encode(
        text_arg(args, 0, "url.encode")?,
        plus,
    )))
}

fn url_decode_fn(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "url.decode")?;
    let plus = args.get(1).map(|v| v.truthy()).unwrap_or(false);
    Ok(Value::text(percent_decode(
        text_arg(args, 0, "url.decode")?,
        plus,
    )))
}

fn url_query_fn(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "url.query")?;
    let Value::Map(map) = &args[0] else {
        return Err(RuntimeError::new("url.query expects a map"));
    };
    let query = encode_query(&map.borrow());
    Ok(Value::text(query))
}

fn url_parse_query(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "url.parse_query")?;
    let query = text_arg(args, 0, "url.parse_query")?;
    Ok(Value::map(parse_query_string(query)))
}

// ---------------------------------------------------------------------------
// HTTP client (curl backend)
// ---------------------------------------------------------------------------

fn http_request(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.request")?;
    let method = text_arg(args, 0, "http.request")?.to_uppercase();
    let url = text_arg(args, 1, "http.request")?;
    let opts = options(args, 2);
    request_impl(vm, &method, url, opts, None)
}

fn http_get(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "http.get")?;
    let opts = options(args, 1);
    request_impl(vm, "GET", text_arg(args, 0, "http.get")?, opts, None)
}

fn http_delete(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "http.delete")?;
    let opts = options(args, 1);
    request_impl(vm, "DELETE", text_arg(args, 0, "http.delete")?, opts, None)
}

fn http_put(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.put")?;
    let opts = options(args, 2);
    let body = text_arg(args, 1, "http.put")?.to_string();
    request_impl(vm, "PUT", text_arg(args, 0, "http.put")?, opts, Some(body))
}

fn http_patch(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.patch")?;
    let opts = options(args, 2);
    let body = text_arg(args, 1, "http.patch")?.to_string();
    request_impl(
        vm,
        "PATCH",
        text_arg(args, 0, "http.patch")?,
        opts,
        Some(body),
    )
}

fn http_post(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.post")?;
    let opts = options(args, 2);
    let body = text_arg(args, 1, "http.post")?.to_string();
    request_impl(
        vm,
        "POST",
        text_arg(args, 0, "http.post")?,
        opts,
        Some(body),
    )
}

fn http_get_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "http.get_bytes")?;
    let opts = options(args, 1);
    request_bytes_impl(vm, "GET", text_arg(args, 0, "http.get_bytes")?, opts, None)
}

fn http_post_bytes(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.post_bytes")?;
    let body = match &args[1] {
        Value::Bytes(data) => data.to_vec(),
        Value::Text(text) => text.as_bytes().to_vec(),
        other => {
            return Err(RuntimeError::new(format!(
                "http.post_bytes: second argument must be bytes or text, not {}",
                other.type_name()
            )))
        }
    };
    let opts = options_with_content_type(args, 2, "application/octet-stream");
    request_bytes_impl(
        vm,
        "POST",
        text_arg(args, 0, "http.post_bytes")?,
        opts,
        Some(body),
    )
}

fn http_download(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.download")?;
    let url = text_arg(args, 0, "http.download")?.to_string();
    let path = std::path::PathBuf::from(text_arg(args, 1, "http.download")?);
    let opts = options(args, 2);
    perform_request(vm, "GET", &url, opts, None, ResponseKind::File(path))
}

fn http_post_multipart(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 4, "http.post_multipart")?;
    let url = text_arg(args, 0, "http.post_multipart")?.to_string();
    let fields = match &args[1] {
        Value::Map(map) => Some(map.borrow().clone()),
        _ => {
            return Err(RuntimeError::new(
                "http.post_multipart: fields must be a map",
            ))
        }
    };
    let files = match args.get(2) {
        Some(Value::Map(map)) => Some(map.borrow().clone()),
        Some(Value::Nil) | None => None,
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "http.post_multipart: files must be a map, not {}",
                other.type_name()
            )))
        }
    };
    let boundary = format!("senion-{}-{}", std::process::id(), vm.random_u64());
    let body = multipart_body(fields.as_ref(), files.as_ref(), &boundary)?;

    let mut opts = options(args, 3)
        .map(|map| map.borrow().clone())
        .unwrap_or_default();
    if !opts.contains_key("headers") {
        opts.insert("headers".into(), Value::map(Map::new()));
    }
    if let Some(Value::Map(headers)) = opts.get("headers") {
        headers.borrow_mut().insert(
            "content-type".into(),
            Value::text(format!("multipart/form-data; boundary={boundary}")),
        );
    }
    perform_request(
        vm,
        "POST",
        &url,
        Some(Rc::new(RefCell::new(opts))),
        Some(body),
        ResponseKind::Text,
    )
}

fn options_with_content_type(
    args: &[Value],
    index: usize,
    content_type: &str,
) -> Option<Rc<RefCell<Map>>> {
    let mut opts = options(args, index)
        .map(|map| map.borrow().clone())
        .unwrap_or_default();
    if !opts.contains_key("headers") {
        opts.insert("headers".into(), Value::map(Map::new()));
    }
    if let Some(Value::Map(headers)) = opts.get("headers") {
        let mut headers = headers.borrow_mut();
        if !headers.contains_key("content-type") {
            headers.insert("content-type".into(), Value::text(content_type));
        }
    }
    Some(Rc::new(RefCell::new(opts)))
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

fn multipart_body(fields: Option<&Map>, files: Option<&Map>, boundary: &str) -> VResult<Vec<u8>> {
    let mut body = Vec::new();
    if let Some(fields) = fields {
        for (name, value) in fields.iter() {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            body.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                    multipart_param(name)
                )
                .as_bytes(),
            );
            body.extend_from_slice(value.to_text().as_bytes());
            body.extend_from_slice(b"\r\n");
        }
    }
    if let Some(files) = files {
        for (field, spec) in files.iter() {
            let (filename, content_type, data) = match spec {
                Value::Bytes(data) => (
                    field.clone(),
                    "application/octet-stream".to_string(),
                    data.to_vec(),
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
                    let data = if let Some(data) = meta.get("data") {
                        match data {
                            Value::Bytes(data) => data.to_vec(),
                            Value::Text(text) => text.as_bytes().to_vec(),
                            other => {
                                return Err(RuntimeError::new(format!(
                                    "http.post_multipart: file `{field}` data must be bytes or text, not {}",
                                    other.type_name()
                                )))
                            }
                        }
                    } else if let Some(path) = meta.get("path").and_then(Value::as_text) {
                        std::fs::read(path).map_err(|error| {
                            RuntimeError::new(format!(
                                "http.post_multipart: could not read `{path}`: {error}"
                            ))
                        })?
                    } else {
                        return Err(RuntimeError::new(format!(
                            "http.post_multipart: file `{field}` needs `data` or `path`"
                        )));
                    };
                    (filename, content_type, data)
                }
                other => {
                    return Err(RuntimeError::new(format!(
                        "http.post_multipart: file `{field}` must be bytes or a map, not {}",
                        other.type_name()
                    )))
                }
            };
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            body.extend_from_slice(
                format!(
                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                    multipart_param(field),
                    multipart_param(&filename)
                )
                .as_bytes(),
            );
            body.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
            body.extend_from_slice(&data);
            body.extend_from_slice(b"\r\n");
        }
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    if body.len() > 64 * 1024 * 1024 {
        return Err(RuntimeError::new(
            "http.post_multipart: multipart body is too large (limit 64 MB)",
        ));
    }
    Ok(body)
}

fn http_get_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "http.get_json")?;
    let opts = options(args, 1);
    let response = request_impl(vm, "GET", text_arg(args, 0, "http.get_json")?, opts, None)?;
    json_body(response, "http.get_json")
}

fn http_post_json(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "http.post_json")?;
    let body = args[1]
        .to_json()
        .map_err(|e| RuntimeError::new(format!("http.post_json: {e}")))?;
    let mut opts = options(args, 2)
        .map(|m| m.borrow().clone())
        .unwrap_or_default();
    if !opts.contains_key("headers") {
        opts.insert("headers".into(), Value::map(Map::new()));
    }
    if let Some(Value::Map(headers)) = opts.get("headers") {
        let mut headers = headers.borrow_mut();
        if !headers.contains_key("content-type") {
            headers.insert("content-type".into(), Value::text("application/json"));
        }
    }
    let response = request_impl(
        vm,
        "POST",
        text_arg(args, 0, "http.post_json")?,
        Some(Rc::new(RefCell::new(opts))),
        Some(body),
    )?;
    json_body(response, "http.post_json")
}

fn json_body(response: Value, function: &str) -> VResult<Value> {
    let Value::Map(map) = &response else {
        return Err(RuntimeError::new("http: invalid response object"));
    };
    let map = map.borrow();
    let status = map.get("status").and_then(Value::as_int).unwrap_or(0);
    if let Some(error) = map.get("error").and_then(Value::as_text) {
        return Err(RuntimeError::new(format!(
            "{function}: network error after HTTP {status}: {error}"
        )));
    }
    let body = map.get("body").cloned().unwrap_or(Value::Nil);
    let text = body.as_text().unwrap_or_default();
    if text.trim().is_empty() {
        return Err(RuntimeError::new(format!(
            "{function}: HTTP {status} returned an empty body"
        )));
    }
    crate::json::decode(text).map_err(|error| {
        let snippet: String = text.chars().take(200).collect();
        let ellipsis = if text.chars().count() > 200 {
            "..."
        } else {
            ""
        };
        RuntimeError::new(format!(
            "{function}: HTTP {status} returned invalid JSON ({error}); body: {snippet}{ellipsis}"
        ))
    })
}

enum ResponseKind {
    Text,
    Bytes,
    File(std::path::PathBuf),
}

fn request_impl(
    vm: &mut Vm,
    method: &str,
    url: &str,
    opts: Option<Rc<RefCell<Map>>>,
    override_body: Option<String>,
) -> VResult<Value> {
    perform_request(
        vm,
        method,
        url,
        opts,
        override_body.map(String::into_bytes),
        ResponseKind::Text,
    )
}

fn request_bytes_impl(
    vm: &mut Vm,
    method: &str,
    url: &str,
    opts: Option<Rc<RefCell<Map>>>,
    override_body: Option<Vec<u8>>,
) -> VResult<Value> {
    perform_request(vm, method, url, opts, override_body, ResponseKind::Bytes)
}

/// Create a directory that only the current user can access (0700 on Unix).
fn private_dir(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn perform_request(
    vm: &mut Vm,
    method: &str,
    url: &str,
    opts: Option<Rc<RefCell<Map>>>,
    override_body: Option<Vec<u8>>,
    kind: ResponseKind,
) -> VResult<Value> {
    let opts_map = opts
        .as_ref()
        .map(|m| m.borrow().clone())
        .unwrap_or_default();
    let mut url = url.to_string();
    if let Some(Value::Map(query)) = opts_map.get("query") {
        let query = encode_query(&query.borrow());
        if !query.is_empty() {
            if url.contains('?') {
                url.push('&');
            } else {
                url.push('?');
            }
            url.push_str(&query);
        }
    }
    let timeout = opts_map
        .get("timeout")
        .and_then(Value::as_int)
        .unwrap_or(30)
        .max(1);
    let body = override_body.or_else(|| {
        opts_map.get("body").map(|value| match value {
            Value::Bytes(data) => data.to_vec(),
            other => other.to_text().into_bytes(),
        })
    });
    let headers = match opts_map.get("headers") {
        Some(Value::Map(map)) => map.clone(),
        _ => Rc::new(RefCell::new(Map::new())),
    };

    let token = vm.random_u64();
    // A private 0700 directory keeps curl's own temporary files (headers and
    // body) away from other users even though curl creates them 0644.
    let dir = std::env::temp_dir().join(format!("senion-http-{}-{token}", std::process::id()));
    private_dir(&dir).map_err(|error| {
        RuntimeError::new(format!(
            "http: could not create a private temp dir: {error}"
        ))
    })?;
    let header_path = dir.join("headers");
    let capture = !matches!(kind, ResponseKind::File(_));
    let body_path = match &kind {
        ResponseKind::File(path) => path.clone(),
        _ => dir.join("body"),
    };
    let config_path = dir.join("curlrc");

    // URL and headers may contain tokens. Put them in a private config file
    // instead of command-line arguments so `ps` cannot read them.
    if url.contains('\r') || url.contains('\n') {
        return Err(RuntimeError::new("http: URL cannot contain newlines"));
    }
    let mut config = format!("url = {}\n", curl_quote(&url));
    for (key, value) in headers.borrow().iter() {
        let value = value.to_text();
        if key.contains('\r') || key.contains('\n') || value.contains('\r') || value.contains('\n')
        {
            return Err(RuntimeError::new(
                "http: header names and values cannot contain newlines",
            ));
        }
        config.push_str(&format!(
            "header = {}\n",
            curl_quote(&format!("{key}: {value}"))
        ));
    }
    let mut config_file = {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        options.open(&config_path).map_err(|e| {
            RuntimeError::new(format!("http: could not create a private curl config: {e}"))
        })?
    };
    if let Err(error) = config_file.write_all(config.as_bytes()) {
        drop(config_file);
        let _ = std::fs::remove_file(&config_path);
        return Err(RuntimeError::new(format!(
            "http: could not write the curl config: {error}"
        )));
    }
    drop(config_file);

    let mut command = Command::new("curl");
    command
        .arg("--silent")
        .arg("--show-error")
        .arg("--location")
        .arg("--max-time")
        .arg(timeout.to_string())
        .arg("--request")
        .arg(method)
        .arg("--dump-header")
        .arg(&header_path)
        .arg("--output")
        .arg(&body_path)
        .arg("--write-out")
        .arg("%{http_code}")
        .arg("--config")
        .arg(&config_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let has_user_agent = headers
        .borrow()
        .keys()
        .any(|k| k.eq_ignore_ascii_case("user-agent"));
    if !has_user_agent {
        command
            .arg("--user-agent")
            .arg(format!("senion/{}", crate::VERSION));
    }
    if body.is_some() {
        command.arg("--data-binary").arg("@-");
        command.stdin(Stdio::piped());
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(RuntimeError::new(format!(
                "could not run `curl` ({error}); install curl or put it on PATH to use http.*"
            )));
        }
    };
    if let Some(body) = body {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&body).map_err(|e| {
                RuntimeError::new(format!("http: failed to write request body: {e}"))
            })?;
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|e| RuntimeError::new(format!("http: curl failed: {e}")))?;
    let status_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let response_body = if capture {
        std::fs::read(&body_path).unwrap_or_default()
    } else {
        Vec::new()
    };
    let response_headers = std::fs::read(&header_path)
        .map(|bytes| parse_headers(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);

    if !output.status.success() {
        if !capture {
            let _ = std::fs::remove_file(&body_path);
        }
        let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let mut map = BTreeMap::new();
        map.insert("status".into(), Value::Int(0));
        map.insert("ok".into(), Value::Bool(false));
        if capture {
            map.insert(
                "body".into(),
                match kind {
                    ResponseKind::Bytes => Value::bytes(response_body),
                    _ => Value::text(String::from_utf8_lossy(&response_body).into_owned()),
                },
            );
        }
        map.insert("error".into(), Value::text(error));
        map.insert("headers".into(), Value::map(response_headers));
        return Ok(Value::map(map));
    }

    let status = status_text.parse::<i64>().unwrap_or(0);
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("ok".into(), Value::Bool((200..=299).contains(&status)));
    match kind {
        ResponseKind::Text => {
            map.insert(
                "body".into(),
                Value::text(String::from_utf8_lossy(&response_body).into_owned()),
            );
        }
        ResponseKind::Bytes => {
            map.insert("body".into(), Value::bytes(response_body));
        }
        ResponseKind::File(path) => {
            let size = std::fs::metadata(&path)
                .map(|metadata| metadata.len() as i64)
                .unwrap_or(0);
            map.insert(
                "path".into(),
                Value::text(path.to_string_lossy().into_owned()),
            );
            map.insert("size".into(), Value::Int(size));
        }
    }
    map.insert("headers".into(), Value::map(response_headers));
    Ok(Value::map(map))
}

fn curl_quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn parse_headers(raw: &str) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    // Redirects produce multiple header blocks. Keep the last non-empty one.
    let block = raw
        .split("\r\n\r\n")
        .filter(|b| !b.trim().is_empty())
        .last()
        .unwrap_or(raw);
    for line in block.lines().skip(1) {
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            map.insert(
                key.trim().to_ascii_lowercase(),
                Value::text(value.trim().to_string()),
            );
        }
    }
    map
}

// ---------------------------------------------------------------------------
// HTTP server
// ---------------------------------------------------------------------------

struct MultipartFile {
    name: String,
    filename: String,
    content_type: String,
    data: Vec<u8>,
}

type MultipartForm = (Vec<(String, String)>, Vec<MultipartFile>);

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
    form: Vec<(String, String)>,
    files: Vec<MultipartFile>,
    keep_alive: bool,
}

/// One parsed request plus the channel the worker waits on for its response.
/// The VM only runs handlers; workers own sockets, TLS and writes, so a slow
/// client cannot block the interpreter and a connection can serve many requests.
struct WorkItem {
    request: HttpRequest,
    head_only: bool,
    close: bool,
    respond: mpsc::Sender<PreparedResponse>,
}

/// A response already serialized by the VM thread. Only bytes cross thread
/// boundaries; `Value` itself is `Rc`-based and stays on the VM thread.
struct PreparedResponse {
    status: i64,
    bytes: Vec<u8>,
}

fn server_tls_config(opts: &Map) -> VResult<Option<Arc<rustls::ServerConfig>>> {
    let Some(Value::Map(tls)) = opts.get("tls") else {
        return Ok(None);
    };
    let tls = tls.borrow();
    let cert = tls
        .get("cert")
        .and_then(Value::as_text)
        .ok_or_else(|| RuntimeError::new("web.serve: tls.cert is required"))?;
    let key = tls
        .get("key")
        .and_then(Value::as_text)
        .ok_or_else(|| RuntimeError::new("web.serve: tls.key is required"))?;
    let cert_bytes = std::fs::read(cert)
        .map_err(|e| RuntimeError::new(format!("web.serve: could not read tls.cert: {e}")))?;
    let key_bytes = std::fs::read(key)
        .map_err(|e| RuntimeError::new(format!("web.serve: could not read tls.key: {e}")))?;
    use rustls::pki_types::pem::PemObject;

    let certs = rustls::pki_types::CertificateDer::pem_slice_iter(&cert_bytes)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| RuntimeError::new(format!("web.serve: invalid tls.cert: {e}")))?;
    let key = rustls::pki_types::PrivateKeyDer::from_pem_slice(&key_bytes)
        .map_err(|e| RuntimeError::new(format!("web.serve: invalid tls.key: {e}")))?;
    let provider = Arc::new(rustls_rustcrypto::provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| RuntimeError::new(format!("web.serve: TLS versions: {e}")))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| RuntimeError::new(format!("web.serve: invalid certificate/key: {e}")))?;
    Ok(Some(Arc::new(config)))
}

fn web_serve(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "web.serve")?;
    let port = int_arg(args, 0, "web.serve")?;
    if !(0..=65535).contains(&port) {
        return Err(RuntimeError::new(
            "web.serve: port must be between 0 and 65535",
        ));
    }
    let handler = args[1].clone();
    if !matches!(
        handler,
        Value::Closure(_) | Value::Native(_) | Value::NativeClosure(_)
    ) {
        return Err(RuntimeError::new("web.serve expects a function handler"));
    }
    let opts = options(args, 2)
        .map(|m| m.borrow().clone())
        .unwrap_or_default();
    let host = opts
        .get("host")
        .and_then(Value::as_text)
        .unwrap_or("0.0.0.0")
        .to_string();
    let log = opts.get("log").map(Value::truthy).unwrap_or(true);
    let read_timeout = opts
        .get("read_timeout")
        .and_then(Value::as_int)
        .unwrap_or(5)
        .clamp(1, 300) as u64;
    let max_connections = opts
        .get("max_connections")
        .and_then(Value::as_int)
        .unwrap_or(128)
        .clamp(1, 4096) as usize;
    let max_body = opts
        .get("max_body")
        .and_then(Value::as_int)
        .unwrap_or(16 * 1024 * 1024)
        .clamp(0, 512 * 1024 * 1024) as usize;
    let keep_alive = opts.get("keep_alive").map(Value::truthy).unwrap_or(true);
    let tls = server_tls_config(&opts)?;
    let address = format!("{host}:{port}");
    let listener = TcpListener::bind(&address)
        .map_err(|e| RuntimeError::new(format!("web.serve: could not bind {address}: {e}")))?;
    if log {
        let scheme = if tls.is_some() { "https" } else { "http" };
        eprintln!("senion: listening on {scheme}://{address}");
    }

    // Connections are read in worker threads so an idle or slow client cannot
    // block the VM loop. Only the handler runs on the VM thread.
    let (sender, receiver) = mpsc::channel::<WorkItem>();
    let counter = Arc::new(AtomicUsize::new(0));
    let accept_counter = counter.clone();
    std::thread::Builder::new()
        .name("senion-accept".into())
        .spawn(move || {
            accept_connections(
                listener,
                sender,
                accept_counter,
                max_connections,
                Duration::from_secs(read_timeout),
                max_body,
                log,
                keep_alive,
                tls,
            )
        })
        .map_err(|e| RuntimeError::new(format!("web.serve: could not start acceptor: {e}")))?;

    for WorkItem {
        request,
        head_only,
        close,
        respond,
    } in receiver
    {
        let mut request_map = BTreeMap::new();
        request_map.insert("method".into(), Value::text(request.method.clone()));
        request_map.insert("path".into(), Value::text(request.path.clone()));
        request_map.insert(
            "query".into(),
            Value::map(parse_query_string(&request.query)),
        );
        request_map.insert("query_string".into(), Value::text(request.query.clone()));
        request_map.insert(
            "headers".into(),
            Value::map(
                request
                    .headers
                    .iter()
                    .map(|(key, value)| (key.clone(), Value::text(value.clone())))
                    .collect::<Map>(),
            ),
        );
        request_map.insert(
            "body".into(),
            Value::text(String::from_utf8_lossy(&request.body).into_owned()),
        );
        request_map.insert("body_bytes".into(), Value::bytes_from_slice(&request.body));
        request_map.insert(
            "form".into(),
            Value::map(
                request
                    .form
                    .iter()
                    .map(|(key, value)| (key.clone(), Value::text(value.clone())))
                    .collect::<Map>(),
            ),
        );
        request_map.insert(
            "files".into(),
            Value::map(
                request
                    .files
                    .iter()
                    .map(|file| {
                        let mut map = BTreeMap::new();
                        map.insert("filename".into(), Value::text(file.filename.clone()));
                        map.insert(
                            "content_type".into(),
                            Value::text(file.content_type.clone()),
                        );
                        map.insert("size".into(), Value::Int(file.data.len() as i64));
                        map.insert("data".into(), Value::bytes_from_slice(&file.data));
                        (file.name.clone(), Value::map(map))
                    })
                    .collect::<Map>(),
            ),
        );
        let request_value = Value::map(request_map);
        let response = match catch_unwind(AssertUnwindSafe(|| {
            vm.call_value(handler.clone(), vec![request_value])
        })) {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => {
                eprintln!("{}", error.render_colored(&vm.sources));
                server_error_response()
            }
            Err(_) => {
                eprintln!("senion: handler panicked while serving a request");
                server_error_response()
            }
        };
        // The worker owns the socket: serialize the response here and send
        // only bytes back, so no `Rc` value crosses the thread boundary.
        let prepared = match catch_unwind(AssertUnwindSafe(|| {
            prepare_response(response, head_only, close)
        })) {
            Ok(prepared) => prepared,
            Err(_) => prepare_response(server_error_response(), head_only, true),
        };
        let _ = respond.send(prepared);
    }
    Ok(Value::Nil)
}

fn server_error_response() -> Value {
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(500));
    map.insert("body".into(), Value::text("Internal Server Error"));
    map.insert(
        "content_type".into(),
        Value::text("text/plain; charset=utf-8"),
    );
    Value::map(map)
}

fn accept_connections(
    listener: TcpListener,
    sender: mpsc::Sender<WorkItem>,
    counter: Arc<AtomicUsize>,
    max_connections: usize,
    read_timeout: Duration,
    max_body: usize,
    log: bool,
    keep_alive: bool,
    tls: Option<Arc<rustls::ServerConfig>>,
) {
    for incoming in listener.incoming() {
        let mut stream = match incoming {
            Ok(stream) => stream,
            Err(error) => {
                if log {
                    eprintln!("senion: accept error: {error}");
                }
                continue;
            }
        };
        if counter.load(Ordering::Relaxed) >= max_connections {
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let _ = write_simple_response(
                &mut stream,
                503,
                "text/plain; charset=utf-8",
                "Service Unavailable",
                &[],
            );
            continue;
        }
        counter.fetch_add(1, Ordering::Relaxed);
        let _ = stream.set_read_timeout(Some(read_timeout));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        let stream: Box<dyn ReadWrite> = match &tls {
            Some(config) => match rustls::ServerConnection::new(config.clone()) {
                Ok(connection) => Box::new(rustls::StreamOwned::new(connection, stream)),
                Err(error) => {
                    if log {
                        eprintln!("senion: TLS setup error: {error}");
                    }
                    counter.fetch_sub(1, Ordering::Relaxed);
                    continue;
                }
            },
            None => Box::new(stream),
        };
        let sender = sender.clone();
        let worker_counter = counter.clone();
        let spawned = std::thread::Builder::new()
            .name("senion-http".into())
            .spawn(move || {
                serve_connection(
                    stream,
                    sender,
                    worker_counter,
                    read_timeout,
                    max_body,
                    log,
                    keep_alive,
                )
            });
        if spawned.is_err() {
            counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn serve_connection(
    mut stream: Box<dyn ReadWrite>,
    sender: mpsc::Sender<WorkItem>,
    counter: Arc<AtomicUsize>,
    read_timeout: Duration,
    max_body: usize,
    log: bool,
    allow_keep_alive: bool,
) {
    // Bytes already read from the socket but not consumed by the previous
    // request; essential for pipelined keep-alive requests.
    let mut buffer = Vec::new();
    loop {
        match read_request(&mut stream, &mut buffer, read_timeout, max_body) {
            Ok(Some(request)) => {
                let head_only = request.method.eq_ignore_ascii_case("HEAD");
                let close = !(allow_keep_alive && request.keep_alive);
                let method = request.method.clone();
                let path = request.path.clone();
                let (respond, response_rx) = mpsc::channel();
                if sender
                    .send(WorkItem {
                        request,
                        head_only,
                        close,
                        respond,
                    })
                    .is_err()
                {
                    break;
                }
                let Ok(prepared) = response_rx.recv() else {
                    break;
                };
                let written = catch_unwind(AssertUnwindSafe(|| -> std::io::Result<()> {
                    stream.write_all(&prepared.bytes)?;
                    stream.flush()
                }));
                match written {
                    Ok(Ok(())) => {
                        if log {
                            eprintln!("{method} {path} -> {}", prepared.status);
                        }
                    }
                    Ok(Err(error)) => {
                        if log {
                            eprintln!("senion: response error: {error}");
                        }
                        break;
                    }
                    Err(_) => {
                        eprintln!("senion: response writer panicked");
                        break;
                    }
                }
                if close {
                    break;
                }
            }
            Ok(None) => break,
            Err(error) => {
                let status = if error == "request body too large" {
                    413
                } else {
                    400
                };
                let _ = write_simple_response(
                    &mut stream,
                    status,
                    "text/plain; charset=utf-8",
                    &format!("bad request: {error}"),
                    &[],
                );
                break;
            }
        }
    }
    counter.fetch_sub(1, Ordering::Relaxed);
}

fn web_serve_static(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "web.serve_static")?;
    let port = int_arg(args, 0, "web.serve_static")?;
    let root = text_arg(args, 1, "web.serve_static")?;
    let handler = static_handler_value(&root, "web.serve_static")?;
    let mut serve_args = vec![Value::Int(port), handler];
    if let Some(opts) = args.get(2) {
        serve_args.push(opts.clone());
    }
    web_serve(vm, &serve_args)
}

/// `web.static(root)`: a static-file handler with its root captured in the
/// native closure. It can be called from another handler, so static files and
/// API routes compose on the same server without global state.
fn web_static(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "web.static")?;
    let root = text_arg(args, 0, "web.static")?;
    static_handler_value(&root, "web.static")
}

fn static_handler_value(root: &str, name: &str) -> VResult<Value> {
    let root = std::path::PathBuf::from(root)
        .canonicalize()
        .map_err(|e| RuntimeError::new(format!("{name}: {e}")))?;
    Ok(Value::native_closure(
        "web.static_handler",
        static_handler,
        Value::text(root.to_string_lossy().into_owned()),
    ))
}

fn static_handler(vm: &mut Vm, args: &[Value], state: &Value) -> VResult<Value> {
    let Some(Value::Map(request)) = args.first() else {
        return Err(RuntimeError::new("static handler expects a request map"));
    };
    let Some(root) = state.as_text() else {
        return Err(RuntimeError::new("static handler has an invalid root"));
    };
    let request = request.borrow();
    let path = request.get("path").and_then(Value::as_text).unwrap_or("/");
    let mut safe = std::path::PathBuf::from(root);
    for segment in path.split('/').filter(|s| !s.is_empty()) {
        if segment == ".." || segment.contains('\\') {
            return web_not_found(vm, &[]);
        }
        safe.push(percent_decode(segment, false));
    }
    if safe.is_dir() {
        safe.push("index.html");
    }
    // Resolve symlinks and refuse anything that escapes the root.
    let safe = match safe.canonicalize() {
        Ok(path) => path,
        Err(_) => return web_not_found(vm, &[]),
    };
    if !safe.starts_with(std::path::Path::new(root)) {
        return web_not_found(vm, &[]);
    }
    match std::fs::read(&safe) {
        Ok(bytes) => {
            let content_type = match safe.extension().and_then(|e| e.to_str()) {
                Some("html" | "htm") => "text/html; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("js") => "text/javascript; charset=utf-8",
                Some("json") => "application/json",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("jpg" | "jpeg") => "image/jpeg",
                Some("txt") => "text/plain; charset=utf-8",
                _ => "application/octet-stream",
            };
            let mut map = BTreeMap::new();
            map.insert("status".into(), Value::Int(200));
            map.insert("body".into(), Value::bytes(bytes));
            map.insert("content_type".into(), Value::text(content_type));
            Ok(Value::map(map))
        }
        Err(_) => Ok(web_not_found(vm, &[]).unwrap_or(Value::text("not found"))),
    }
}

fn read_request<S: Read>(
    stream: &mut S,
    buffer: &mut Vec<u8>,
    read_timeout: Duration,
    max_body: usize,
) -> Result<Option<HttpRequest>, String> {
    let started = Instant::now();
    let deadline = started + read_timeout;
    let header_end;
    loop {
        if let Some(index) = find_subslice(buffer, b"\r\n\r\n") {
            header_end = index;
            break;
        }
        if buffer.len() > 64 * 1024 {
            return Err("request headers too large".into());
        }
        let mut chunk = [0u8; 4096];
        match stream.read(&mut chunk) {
            Ok(0) => {
                if buffer.is_empty() {
                    return Ok(None);
                }
                return Err("connection closed before headers".into());
            }
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
            Err(error) => {
                // An idle keep-alive connection that times out or closes
                // before sending anything is not a malformed request.
                if buffer.is_empty() {
                    return Ok(None);
                }
                return Err(format!("read error: {error}"));
            }
        }
        if started.elapsed() > read_timeout {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err("timed out while reading the request".into());
        }
    }
    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().ok_or("empty request")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("missing method")?.to_uppercase();
    let raw_path = parts.next().ok_or("missing path")?;
    let version = parts.next().unwrap_or("HTTP/1.1");
    let http10 = version.eq_ignore_ascii_case("HTTP/1.0");
    // Accept the absolute-form request target required by RFC 9112 (a request
    // line like `GET http://host/path HTTP/1.1`).
    let raw_path = match raw_path
        .strip_prefix("http://")
        .or_else(|| raw_path.strip_prefix("https://"))
    {
        Some(rest) => match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        },
        None => raw_path,
    };
    let (path, query) = match raw_path.split_once('?') {
        Some((path, query)) => (path, query),
        None => (raw_path, ""),
    };
    let path = percent_decode(path, false);
    let mut headers = BTreeMap::new();
    let mut content_lengths: Vec<String> = Vec::new();
    let mut transfer_encodings: Vec<String> = Vec::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            if key == "content-length" {
                content_lengths.push(value.clone());
            }
            if key == "transfer-encoding" {
                transfer_encodings.push(value.clone());
            }
            headers.insert(key, value);
        }
    }
    // Framing rules (RFC 9112): reject ambiguous bodies to avoid request
    // smuggling through an intermediary proxy.
    if !content_lengths.is_empty() && !transfer_encodings.is_empty() {
        return Err("both content-length and transfer-encoding".into());
    }
    if content_lengths.len() > 1 && content_lengths.iter().any(|v| v != &content_lengths[0]) {
        return Err("conflicting content-length headers".into());
    }
    let chunked = transfer_encodings
        .iter()
        .any(|value| value.eq_ignore_ascii_case("chunked"));
    if !transfer_encodings.is_empty() && !chunked {
        return Err("unsupported transfer-encoding".into());
    }
    let mut content_length = 0usize;
    if let Some(value) = content_lengths.first() {
        content_length = value
            .parse::<usize>()
            .map_err(|_| format!("invalid content-length `{value}`"))?;
        if content_length > max_body {
            return Err("request body too large".into());
        }
    }
    let connection = headers
        .get("connection")
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    let tokens: Vec<&str> = connection.split(',').map(|token| token.trim()).collect();
    let keep_alive = if http10 {
        tokens.contains(&"keep-alive")
    } else {
        !tokens.contains(&"close")
    };
    let body_start = header_end + 4;
    let mut pending = buffer[body_start..].to_vec();
    if pending.len() > max_body {
        return Err("request body too large".into());
    }
    let (body, consumed) = if chunked {
        read_chunked_request(stream, &mut pending, deadline, max_body)?
    } else {
        ensure_pending(stream, &mut pending, content_length, deadline, max_body)?;
        if pending.len() < content_length {
            return Err("connection closed before the request body completed".into());
        }
        (pending[..content_length].to_vec(), content_length)
    };
    // Keep whatever followed this request for the next one on the connection.
    *buffer = pending[consumed..].to_vec();
    let content_type = headers.get("content-type").cloned().unwrap_or_default();
    let (form, files) = if content_type
        .to_ascii_lowercase()
        .starts_with("multipart/form-data")
    {
        parse_multipart_form(&content_type, &body).map_err(|error| format!("multipart: {error}"))?
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(Some(HttpRequest {
        method,
        path,
        query: query.to_string(),
        headers,
        body,
        form,
        files,
        keep_alive,
    }))
}

fn fill_body<S: Read>(
    stream: &mut S,
    pending: &mut Vec<u8>,
    deadline: Instant,
    max_body: usize,
) -> Result<bool, String> {
    if pending.len() > max_body {
        return Err("request body too large".into());
    }
    if Instant::now() >= deadline {
        return Err("timed out while reading the request body".into());
    }
    let mut chunk = [0u8; 4096];
    match stream.read(&mut chunk) {
        Ok(0) => Ok(false),
        Ok(read) => {
            pending.extend_from_slice(&chunk[..read]);
            if pending.len() > max_body {
                return Err("request body too large".into());
            }
            Ok(true)
        }
        Err(error) => Err(format!("read body error: {error}")),
    }
}

fn ensure_pending<S: Read>(
    stream: &mut S,
    pending: &mut Vec<u8>,
    needed: usize,
    deadline: Instant,
    max_body: usize,
) -> Result<(), String> {
    while pending.len() < needed {
        if !fill_body(stream, pending, deadline, max_body)? {
            break;
        }
    }
    Ok(())
}

fn read_body_line<S: Read>(
    stream: &mut S,
    pending: &mut Vec<u8>,
    pos: &mut usize,
    deadline: Instant,
    limit: usize,
) -> Result<String, String> {
    loop {
        if let Some(index) = pending[*pos..].iter().position(|&b| b == b'\n') {
            let end = *pos + index;
            let mut line = pending[*pos..end].to_vec();
            *pos = end + 1;
            while matches!(line.last(), Some(b'\r')) {
                line.pop();
            }
            return String::from_utf8(line).map_err(|_| "invalid chunk header".to_string());
        }
        if !fill_body(stream, pending, deadline, limit)? {
            return Err("connection closed while reading a chunk header".into());
        }
    }
}

/// Decode a `Transfer-Encoding: chunked` request body. RFC 9112 framing
/// overhead is allowed on top of `max_body` so the decoded body keeps the
/// same limit as a `Content-Length` request.
fn read_chunked_request<S: Read>(
    stream: &mut S,
    pending: &mut Vec<u8>,
    deadline: Instant,
    max_body: usize,
) -> Result<(Vec<u8>, usize), String> {
    let limit = max_body.saturating_add(64 * 1024);
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let line = read_body_line(stream, pending, &mut pos, deadline, limit)?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| format!("invalid chunk size `{size_text}`"))?;
        if size == 0 {
            loop {
                let trailer = read_body_line(stream, pending, &mut pos, deadline, limit)?;
                if trailer.is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len() + size > max_body {
            return Err("request body too large".into());
        }
        ensure_pending(stream, pending, pos + size, deadline, limit)?;
        if pending.len() < pos + size {
            return Err("connection closed in the middle of a chunk".into());
        }
        out.extend_from_slice(&pending[pos..pos + size]);
        pos += size;
        ensure_pending(stream, pending, pos + 2, deadline, limit)?;
        if pending.len() < pos + 2 {
            return Err("connection closed after a chunk".into());
        }
        pos += 2;
    }
    Ok((out, pos))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
fn multipart_boundary(content_type: &str) -> Option<String> {
    let mut parts = content_type.split(';');
    if !parts
        .next()?
        .trim()
        .eq_ignore_ascii_case("multipart/form-data")
    {
        return None;
    }
    for part in parts {
        let (key, value) = part.split_once('=')?;
        if key.trim().eq_ignore_ascii_case("boundary") {
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            if value.is_empty() {
                return None;
            }
            return Some(value.to_string());
        }
    }
    None
}

fn parse_part_headers(raw: &str) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    for line in raw.lines() {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    headers
}

fn header_params(value: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for part in value.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
            let inner = &value[1..value.len() - 1];
            let mut out = String::with_capacity(inner.len());
            let mut chars = inner.chars();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                } else {
                    out.push(ch);
                }
            }
            out
        } else {
            value.to_string()
        };
        params.insert(key.trim().to_ascii_lowercase(), value);
    }
    params
}

/// Parse `multipart/form-data` into ordinary text fields and uploaded files.
/// Files keep their raw bytes and metadata in a map, so the handler never has
/// to decode binary content as UTF-8.
fn parse_multipart_form(content_type: &str, body: &[u8]) -> Result<MultipartForm, String> {
    let boundary =
        multipart_boundary(content_type).ok_or_else(|| "missing boundary".to_string())?;
    let delimiter = format!("--{boundary}").into_bytes();
    let next_crlf = [b"\r\n".as_slice(), delimiter.as_slice()].concat();
    let next_lf = [b"\n".as_slice(), delimiter.as_slice()].concat();
    let first =
        find_subslice(body, &delimiter).ok_or_else(|| "boundary not found in body".to_string())?;
    let mut pos = first + delimiter.len();
    let mut form = Vec::new();
    let mut files = Vec::new();

    loop {
        if body[pos..].starts_with(b"--") {
            break;
        }
        if body[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if body[pos..].starts_with(b"\n") {
            pos += 1;
        } else {
            return Err("missing line break after boundary".into());
        }
        let rest = &body[pos..];
        let (header_len, separator_len) = if let Some(index) = find_subslice(rest, b"\r\n\r\n") {
            (index, 4)
        } else if let Some(index) = find_subslice(rest, b"\n\n") {
            (index, 2)
        } else {
            return Err("missing part headers".into());
        };
        let headers = parse_part_headers(&String::from_utf8_lossy(&rest[..header_len]));
        pos += header_len + separator_len;

        let rest = &body[pos..];
        let (data_len, next_offset) = if let Some(index) = find_subslice(rest, &next_crlf) {
            (index, index + next_crlf.len())
        } else if let Some(index) = find_subslice(rest, &next_lf) {
            (index, index + next_lf.len())
        } else {
            return Err("truncated part".into());
        };
        let data = rest[..data_len].to_vec();
        pos += next_offset;

        let disposition = headers
            .get("content-disposition")
            .ok_or_else(|| "part without content-disposition".to_string())?;
        let params = header_params(disposition);
        let name = params
            .get("name")
            .ok_or_else(|| "part without a field name".to_string())?
            .clone();
        match params.get("filename") {
            Some(filename) => files.push(MultipartFile {
                name,
                filename: filename.clone(),
                content_type: headers
                    .get("content-type")
                    .cloned()
                    .unwrap_or_else(|| "application/octet-stream".into()),
                data,
            }),
            None => form.push((name, String::from_utf8_lossy(&data).into_owned())),
        }
    }

    Ok((form, files))
}

fn prepare_response(value: Value, head_only: bool, close: bool) -> PreparedResponse {
    let (status, mut headers, content_type, body) = normalize_response(value);
    let has_type = headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("content-type"));
    if !has_type {
        headers.push(("Content-Type".into(), content_type));
    }
    headers.push(("Content-Length".into(), body.len().to_string()));
    headers.push((
        "Connection".into(),
        if close {
            "close".into()
        } else {
            "keep-alive".into()
        },
    ));
    let mut head = format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status));
    for (key, value) in &headers {
        if key.contains('\r') || key.contains('\n') || value.contains('\r') || value.contains('\n')
        {
            continue;
        }
        head.push_str(key);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    if !head_only {
        bytes.extend_from_slice(&body);
    }
    PreparedResponse { status, bytes }
}

fn write_simple_response<S: Write>(
    stream: &mut S,
    status: i64,
    content_type: &str,
    body: &str,
    extra: &[(String, String)],
) -> std::io::Result<()> {
    let mut headers = extra.to_vec();
    headers.push(("Content-Type".into(), content_type.into()));
    headers.push(("Content-Length".into(), body.len().to_string()));
    headers.push(("Connection".into(), "close".into()));
    let mut head = format!("HTTP/1.1 {} {}\r\n", status, reason_phrase(status));
    for (key, value) in headers {
        if key.contains('\r') || key.contains('\n') || value.contains('\r') || value.contains('\n')
        {
            continue;
        }
        head.push_str(&key);
        head.push_str(": ");
        head.push_str(&value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn normalize_response(value: Value) -> (i64, Vec<(String, String)>, String, Vec<u8>) {
    match value {
        Value::Text(text) => (
            200,
            Vec::new(),
            "text/plain; charset=utf-8".into(),
            text.as_bytes().to_vec(),
        ),
        Value::Bytes(data) => (
            200,
            Vec::new(),
            "application/octet-stream".into(),
            data.to_vec(),
        ),
        Value::Nil => (
            204,
            Vec::new(),
            "text/plain; charset=utf-8".into(),
            Vec::new(),
        ),
        Value::Map(map) => {
            let map = map.borrow();
            let structured = map.contains_key("body")
                || map.contains_key("status")
                || map.contains_key("headers")
                || map.contains_key("content_type");
            if !structured {
                let body = Value::map((*map).clone()).to_json().unwrap_or_else(|e| e);
                return (
                    200,
                    Vec::new(),
                    "application/json; charset=utf-8".into(),
                    body.into_bytes(),
                );
            }
            let status = map.get("status").and_then(Value::as_int).unwrap_or(200);
            let mut headers: Vec<(String, String)> = Vec::new();
            if let Some(Value::Map(header_map)) = map.get("headers") {
                for (key, value) in header_map.borrow().iter() {
                    headers.push((key.clone(), value.to_text()));
                }
            }
            let content_type = map
                .get("content_type")
                .map(|v| v.to_text())
                .unwrap_or_else(|| "text/plain; charset=utf-8".into());
            let body_value = map.get("body").cloned().unwrap_or(Value::Nil);
            let body = match body_value {
                Value::Text(text) => text.as_bytes().to_vec(),
                Value::Bytes(data) => data.to_vec(),
                Value::Nil => Vec::new(),
                other => other
                    .to_json()
                    .unwrap_or_else(|_| other.show())
                    .into_bytes(),
            };
            (status, headers, content_type, body)
        }
        other => {
            let body = other
                .to_json()
                .unwrap_or_else(|error| format!("{{\"error\":{}}}", quote_text(&error)));
            (
                200,
                Vec::new(),
                "application/json; charset=utf-8".into(),
                body.into_bytes(),
            )
        }
    }
}

fn reason_phrase(status: i64) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        418 => "I'm a teapot",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "OK",
    }
}

fn web_text(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "web.text")?;
    let body = args[0].to_text();
    let status = args.get(1).and_then(Value::as_int).unwrap_or(200);
    let content_type = optional_text(args, 2)
        .unwrap_or("text/plain; charset=utf-8")
        .to_string();
    Ok(response_map(status, body, content_type, None))
}

fn web_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "web.bytes")?;
    let body = args[0]
        .as_bytes()
        .ok_or_else(|| RuntimeError::new("web.bytes: first argument must be bytes"))?
        .to_vec();
    let status = args.get(1).and_then(Value::as_int).unwrap_or(200);
    let content_type = optional_text(args, 2)
        .unwrap_or("application/octet-stream")
        .to_string();
    Ok(response_map_bytes(status, body, content_type))
}

fn web_html(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "web.html")?;
    let body = args[0].to_text();
    let status = args.get(1).and_then(Value::as_int).unwrap_or(200);
    Ok(response_map(
        status,
        body,
        "text/html; charset=utf-8".into(),
        None,
    ))
}

fn web_json(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "web.json")?;
    let value = args[0].clone();
    let status = args.get(1).and_then(Value::as_int).unwrap_or(200);
    let pretty = args.get(2).map(Value::truthy).unwrap_or(false);
    let body = if pretty {
        value.to_json_pretty()
    } else {
        value.to_json()
    }
    .map_err(RuntimeError::new)?;
    Ok(response_map(
        status,
        body,
        "application/json; charset=utf-8".into(),
        None,
    ))
}

fn web_redirect(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "web.redirect")?;
    let location = text_arg(args, 0, "web.redirect")?;
    let status = args.get(1).and_then(Value::as_int).unwrap_or(302);
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("body".into(), Value::text(""));
    map.insert("content_type".into(), Value::text("text/plain"));
    let mut headers = BTreeMap::new();
    headers.insert("Location".into(), Value::text(location));
    map.insert("headers".into(), Value::map(headers));
    Ok(Value::map(map))
}

fn web_not_found(_vm: &mut Vm, _args: &[Value]) -> VResult<Value> {
    Ok(Value::map({
        let mut map = BTreeMap::new();
        map.insert("status".into(), Value::Int(404));
        map.insert("body".into(), Value::text("Not Found"));
        map
    }))
}

fn web_error(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "web.error")?;
    let status = int_arg(args, 0, "web.error")?;
    let message = args
        .get(1)
        .map(Value::to_text)
        .unwrap_or_else(|| reason_phrase(status).to_string());
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("body".into(), Value::text(message));
    map.insert(
        "content_type".into(),
        Value::text("text/plain; charset=utf-8"),
    );
    Ok(Value::map(map))
}

fn web_match(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "web.match")?;
    let pattern = text_arg(args, 0, "web.match")?;
    let path = text_arg(args, 1, "web.match")?;
    let pattern_parts: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut params = BTreeMap::new();
    let mut i = 0usize;
    while i < pattern_parts.len() {
        let part = pattern_parts[i];
        if part == "*" {
            let rest = path_parts[i..].join("/");
            params.insert("rest".to_string(), Value::text(rest));
            return Ok(Value::map(params));
        }
        let Some(actual) = path_parts.get(i) else {
            return Ok(Value::Nil);
        };
        if let Some(name) = part.strip_prefix(':') {
            params.insert(
                percent_decode(name, false),
                Value::text(percent_decode(actual, false)),
            );
        } else if part != *actual {
            return Ok(Value::Nil);
        }
        i += 1;
    }
    if i != path_parts.len() {
        return Ok(Value::Nil);
    }
    Ok(Value::map(params))
}

fn response_map(status: i64, body: String, content_type: String, headers: Option<Value>) -> Value {
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("body".into(), Value::text(body));
    map.insert("content_type".into(), Value::text(content_type));
    if let Some(headers) = headers {
        map.insert("headers".into(), headers);
    }
    Value::map(map)
}

fn response_map_bytes(status: i64, body: Vec<u8>, content_type: String) -> Value {
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("body".into(), Value::bytes(body));
    map.insert("content_type".into(), Value::text(content_type));
    Value::map(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decode_handles_non_ascii_without_panicking() {
        assert_eq!(percent_decode("%a€", false), "%a€");
        assert_eq!(percent_decode("%E2%82%AC", false), "€");
        assert_eq!(percent_decode("a+b", true), "a b");
    }

    #[test]
    fn curl_config_quotes_values() {
        assert_eq!(curl_quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }

    #[cfg(unix)]
    #[test]
    fn http_temp_dir_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("senion-perm-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        private_dir(&dir).unwrap();
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_multipart_text_and_files() {
        let body = b"--abc\r\nContent-Disposition: form-data; name=\"nombre\"\r\n\r\nAna\r\n--abc\r\nContent-Disposition: form-data; name=\"archivo\"; filename=\"saludo.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n\x00\x01\xff\r\n--abc--\r\n";
        let (form, files) =
            parse_multipart_form("multipart/form-data; boundary=abc", body).unwrap();
        assert_eq!(form, vec![("nombre".to_string(), "Ana".to_string())]);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "archivo");
        assert_eq!(files[0].filename, "saludo.bin");
        assert_eq!(files[0].content_type, "application/octet-stream");
        assert_eq!(files[0].data, vec![0, 1, 255]);
    }

    #[test]
    fn multipart_requires_a_boundary() {
        assert!(parse_multipart_form("multipart/form-data", b"").is_err());
        assert!(parse_multipart_form("text/plain; boundary=abc", b"").is_err());
    }

    #[test]
    fn binary_responses_keep_raw_bytes() {
        let (status, headers, content_type, body) =
            normalize_response(Value::bytes(vec![0, 255, 10]));
        assert_eq!(status, 200);
        assert!(headers.is_empty());
        assert_eq!(content_type, "application/octet-stream");
        assert_eq!(body, vec![0, 255, 10]);

        let mut map = BTreeMap::new();
        map.insert("status".into(), Value::Int(201));
        map.insert("body".into(), Value::bytes(vec![0x89, 0x50, 0x4e, 0x47]));
        map.insert("content_type".into(), Value::text("image/png"));
        let (status, _, content_type, body) = normalize_response(Value::map(map));
        assert_eq!(status, 201);
        assert_eq!(content_type, "image/png");
        assert_eq!(body, vec![0x89, 0x50, 0x4e, 0x47]);
    }
}
