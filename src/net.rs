//! HTTP client, HTTP server and URL helpers for Senion.
//!
//! The server uses only `std` and is intentionally single-threaded so it stays
//! small and predictable. The client shells out to `curl`, which gives us HTTPS
//! support on every platform without pulling a TLS stack into the compiler.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use crate::diag::{RuntimeError, VResult};
use crate::value::{quote_text, Value};
use crate::vm::Vm;

type Native = fn(&mut Vm, &[Value]) -> VResult<Value>;

fn native(name: &'static str, func: Native) -> Value {
    Value::Native(crate::value::NativeFn { name, func })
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
    ]);
    let web = namespace(&[
        ("serve", web_serve),
        ("serve_static", web_serve_static),
        ("text", web_text),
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
    env.vars.insert("http".into(), http);
    env.vars.insert("web".into(), web);
    env.vars.insert("url".into(), url);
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

fn options(args: &[Value], index: usize) -> Option<Rc<RefCell<BTreeMap<String, Value>>>> {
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

pub fn encode_query(pairs: &BTreeMap<String, Value>) -> String {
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

pub fn parse_query_string(query: &str) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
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
    let headers = opts
        .entry("headers".into())
        .or_insert_with(|| Value::map(BTreeMap::new()));
    if let Value::Map(headers) = headers {
        headers
            .borrow_mut()
            .entry("content-type".into())
            .or_insert_with(|| Value::text("application/json"));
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

fn request_impl(
    vm: &mut Vm,
    method: &str,
    url: &str,
    opts: Option<Rc<RefCell<BTreeMap<String, Value>>>>,
    override_body: Option<String>,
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
    let body = override_body.or_else(|| opts_map.get("body").map(|v| v.to_text()));
    let headers = match opts_map.get("headers") {
        Some(Value::Map(map)) => map.clone(),
        _ => Rc::new(RefCell::new(BTreeMap::new())),
    };

    let token = vm.random_u64();
    let base = std::env::temp_dir().join(format!("senion-http-{}-{token}", std::process::id()));
    let header_path = base.with_extension("headers");
    let body_path = base.with_extension("body");
    let config_path = base.with_extension("curlrc");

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
            let _ = std::fs::remove_file(&config_path);
            return Err(RuntimeError::new(format!(
                "could not run `curl` ({error}); install curl or put it on PATH to use http.*"
            )));
        }
    };
    if let Some(body) = body {
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(body.as_bytes()).map_err(|e| {
                RuntimeError::new(format!("http: failed to write request body: {e}"))
            })?;
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|e| RuntimeError::new(format!("http: curl failed: {e}")))?;
    let status_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let response_body = std::fs::read(&body_path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let response_headers = std::fs::read(&header_path)
        .map(|bytes| parse_headers(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let _ = std::fs::remove_file(&header_path);
    let _ = std::fs::remove_file(&body_path);
    let _ = std::fs::remove_file(&config_path);

    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let mut map = BTreeMap::new();
        map.insert("status".into(), Value::Int(0));
        map.insert("ok".into(), Value::Bool(false));
        map.insert("body".into(), Value::text(response_body));
        map.insert("error".into(), Value::text(error));
        map.insert("headers".into(), Value::map(response_headers));
        return Ok(Value::map(map));
    }

    let status = status_text.parse::<i64>().unwrap_or(0);
    let mut map = BTreeMap::new();
    map.insert("status".into(), Value::Int(status));
    map.insert("ok".into(), Value::Bool((200..=299).contains(&status)));
    map.insert("body".into(), Value::text(response_body));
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

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: String,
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
    if !matches!(handler, Value::Closure(_) | Value::Native(_)) {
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
    let address = format!("{host}:{port}");
    let listener = TcpListener::bind(&address)
        .map_err(|e| RuntimeError::new(format!("web.serve: could not bind {address}: {e}")))?;
    if log {
        eprintln!("senion: listening on http://{address}");
    }

    // Connections are read in worker threads so an idle or slow client cannot
    // block the VM loop. Only the handler runs on the VM thread.
    let (sender, receiver) = mpsc::channel::<(TcpStream, HttpRequest)>();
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
            )
        })
        .map_err(|e| RuntimeError::new(format!("web.serve: could not start acceptor: {e}")))?;

    for (mut stream, request) in receiver {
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
                    .collect(),
            ),
        );
        request_map.insert("body".into(), Value::text(request.body.clone()));
        let request_value = Value::map(request_map);
        let response = match catch_unwind(AssertUnwindSafe(|| {
            vm.call_value(handler.clone(), vec![request_value])
        })) {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => {
                eprintln!("{}", error.render(&vm.sources));
                server_error_response()
            }
            Err(_) => {
                eprintln!("senion: handler panicked while serving a request");
                server_error_response()
            }
        };
        let head_request = request.method.eq_ignore_ascii_case("HEAD");
        match catch_unwind(AssertUnwindSafe(|| {
            write_response(&mut stream, response, head_request, log, &request)
        })) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                if log {
                    eprintln!("senion: response error: {error}");
                }
            }
            Err(_) => eprintln!("senion: response writer panicked"),
        }
        counter.fetch_sub(1, Ordering::Relaxed);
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
    sender: mpsc::Sender<(TcpStream, HttpRequest)>,
    counter: Arc<AtomicUsize>,
    max_connections: usize,
    read_timeout: Duration,
    max_body: usize,
    log: bool,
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
        let sender = sender.clone();
        let worker_counter = counter.clone();
        let spawned = std::thread::Builder::new()
            .name("senion-http".into())
            .spawn(move || {
                serve_connection(stream, sender, worker_counter, read_timeout, max_body)
            });
        if spawned.is_err() {
            counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn serve_connection(
    mut stream: TcpStream,
    sender: mpsc::Sender<(TcpStream, HttpRequest)>,
    counter: Arc<AtomicUsize>,
    read_timeout: Duration,
    max_body: usize,
) {
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    match read_request(&mut stream, read_timeout, max_body) {
        Ok(Some(request)) => {
            if sender.send((stream, request)).is_err() {
                counter.fetch_sub(1, Ordering::Relaxed);
            }
        }
        Ok(None) => {
            counter.fetch_sub(1, Ordering::Relaxed);
        }
        Err(error) => {
            let _ = write_simple_response(
                &mut stream,
                400,
                "text/plain; charset=utf-8",
                &format!("bad request: {error}"),
                &[],
            );
            counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn web_serve_static(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "web.serve_static")?;
    let port = int_arg(args, 0, "web.serve_static")?;
    let root = std::path::PathBuf::from(text_arg(args, 1, "web.serve_static")?);
    let handler = Value::Native(crate::value::NativeFn {
        name: "web.static_handler",
        func: static_handler,
    });
    // The static root is passed through a tiny wrapper stored in the VM's root.
    let key = format!("%static{}", vm.random_u64());
    let root = root
        .canonicalize()
        .map_err(|e| RuntimeError::new(format!("web.serve_static: {e}")))?;
    let mut map = BTreeMap::new();
    map.insert(
        "root".into(),
        Value::text(root.to_string_lossy().into_owned()),
    );
    let root_value = Value::map(map);
    let mut serve_args = vec![Value::Int(port), handler];
    if let Some(opts) = args.get(2) {
        serve_args.push(opts.clone());
    }
    vm.root.borrow_mut().vars.insert(key.clone(), root_value);
    let result = web_serve(vm, &serve_args);
    vm.root.borrow_mut().vars.remove(&key);
    result
}

fn static_handler(vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    let Some(Value::Map(request)) = args.first() else {
        return Err(RuntimeError::new("static handler expects a request map"));
    };
    let request = request.borrow();
    let path = request.get("path").and_then(Value::as_text).unwrap_or("/");
    let root_key = vm
        .root
        .borrow()
        .vars
        .iter()
        .find(|(k, _)| k.starts_with("%static"))
        .map(|(k, _)| k.clone());
    let Some(root_key) = root_key else {
        return Ok(Value::text("not found"));
    };
    let root = vm.root.borrow().vars.get(&root_key).cloned();
    let Some(Value::Map(root)) = root else {
        return Ok(Value::text("not found"));
    };
    let Some(Value::Text(root)) = root.borrow().get("root").cloned() else {
        return Ok(Value::text("not found"));
    };
    let mut safe = std::path::PathBuf::from(root.as_ref());
    for segment in path.split('/').filter(|s| !s.is_empty()) {
        if segment == ".." || segment.contains('\\') {
            return Ok(Value::text("not found"));
        }
        safe.push(percent_decode(segment, false));
    }
    if safe.is_dir() {
        safe.push("index.html");
    }
    match std::fs::read(&safe) {
        Ok(bytes) => {
            let body = String::from_utf8_lossy(&bytes).into_owned();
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
            map.insert("body".into(), Value::text(body));
            map.insert("content_type".into(), Value::text(content_type));
            Ok(Value::map(map))
        }
        Err(_) => Ok(web_not_found(vm, &[]).unwrap_or(Value::text("not found"))),
    }
}

fn read_request(
    stream: &mut std::net::TcpStream,
    read_timeout: Duration,
    max_body: usize,
) -> Result<Option<HttpRequest>, String> {
    let started = Instant::now();
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        if started.elapsed() > read_timeout {
            return Err("timed out while reading the request".into());
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                if buffer.is_empty() {
                    return Ok(None);
                }
                return Err("connection closed before headers".into());
            }
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                    header_end = buffer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
                    break;
                }
                if buffer.len() > 128 * 1024 {
                    return Err("request headers too large".into());
                }
            }
            Err(error) => return Err(format!("read error: {error}")),
        }
    }
    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().ok_or("empty request")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("missing method")?.to_uppercase();
    let raw_path = parts.next().ok_or("missing path")?;
    let (path, query) = match raw_path.split_once('?') {
        Some((path, query)) => (path, query),
        None => (raw_path, ""),
    };
    let path = percent_decode(path, false);
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > max_body {
        return Err("request body too large".into());
    }
    let body_start = header_end + 4;
    let mut body = buffer[body_start.min(buffer.len())..].to_vec();
    if body.len() > max_body {
        return Err("request body too large".into());
    }
    while body.len() < content_length {
        if started.elapsed() > read_timeout {
            return Err("timed out while reading the request body".into());
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&chunk[..n]);
                if body.len() > max_body {
                    return Err("request body too large".into());
                }
            }
            Err(error) => return Err(format!("read body error: {error}")),
        }
    }
    body.truncate(content_length);
    Ok(Some(HttpRequest {
        method,
        path,
        query: query.to_string(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }))
}

fn write_response(
    stream: &mut std::net::TcpStream,
    value: Value,
    head_only: bool,
    log: bool,
    request: &HttpRequest,
) -> std::io::Result<()> {
    let (status, mut headers, content_type, body) = normalize_response(value);
    if log {
        eprintln!("{} {} -> {}", request.method, request.path, status);
    }
    let has_type = headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("content-type"));
    if !has_type {
        headers.push(("Content-Type".into(), content_type));
    }
    headers.push(("Content-Length".into(), body.len().to_string()));
    headers.push(("Connection".into(), "close".into()));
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
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body.as_bytes())?;
    }
    stream.flush()
}

fn write_simple_response(
    stream: &mut std::net::TcpStream,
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

fn normalize_response(value: Value) -> (i64, Vec<(String, String)>, String, String) {
    match value {
        Value::Text(text) => (
            200,
            Vec::new(),
            "text/plain; charset=utf-8".into(),
            text.to_string(),
        ),
        Value::Nil => (
            204,
            Vec::new(),
            "text/plain; charset=utf-8".into(),
            String::new(),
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
                    body,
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
                Value::Text(text) => text.to_string(),
                Value::Nil => String::new(),
                other => other.to_json().unwrap_or_else(|_| other.show()),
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
                body,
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
}
