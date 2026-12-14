//! Native HTTP/1.1 client with TLS.
//!
//! Unlike `http.*`, this module does not shell out to `curl`: it opens the
//! socket itself and speaks HTTP/1.1, negotiating TLS with `rustls`. The
//! response shape mirrors `http.*` so the two can be swapped, and it exposes
//! `body_bytes` for binary payloads.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use url::Url;

use crate::builtins::helpers::{arity, namespace};
use crate::builtins::Globals;
use crate::diag::{RuntimeError, VResult};
use crate::value::{Map, Value};
use crate::vm::Vm;

/// Largest response body this client will buffer, in bytes.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// Maximum number of redirects followed automatically.
const MAX_REDIRECTS: u8 = 5;

/// Upper bound for a timeout, in seconds, to keep `Duration` construction safe.
const MAX_TIMEOUT: f64 = 86_400.0;

/// Bodies larger than this are exposed only through `body_bytes`; building the
/// lossy UTF-8 copy as well would double the peak memory of a large response.
const BODY_TEXT_LIMIT: usize = 8 * 1024 * 1024;

pub fn install(env: &mut Globals) {
    env.insert(
        "fetch".to_string(),
        namespace(&[
            ("request", b_request),
            ("get", b_get),
            ("post", b_post),
            ("put", b_put),
            ("patch", b_patch),
            ("delete", b_delete),
            ("head", b_head),
            ("get_json", b_get_json),
            ("post_json", b_post_json),
        ]),
    );
}

fn options(args: &[Value], index: usize) -> Option<Map> {
    match args.get(index) {
        Some(Value::Map(map)) => Some(map.borrow().clone()),
        _ => None,
    }
}

fn body_argument(value: &Value, function: &str) -> VResult<Vec<u8>> {
    match value {
        Value::Text(text) => Ok(text.as_bytes().to_vec()),
        Value::Bytes(data) => Ok(data.to_vec()),
        other => Err(RuntimeError::new(format!(
            "{function}: body must be text or bytes, not {}",
            other.type_name()
        ))),
    }
}

fn b_request(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fetch.request")?;
    let method = match &args[0] {
        Value::Text(text) => text.to_uppercase(),
        other => {
            return Err(RuntimeError::new(format!(
                "fetch.request: method must be text, not {}",
                other.type_name()
            )))
        }
    };
    let url = match &args[1] {
        Value::Text(text) => text.to_string(),
        other => {
            return Err(RuntimeError::new(format!(
                "fetch.request: url must be text, not {}",
                other.type_name()
            )))
        }
    };
    let opts = options(args, 2);
    request_impl(&method, &url, opts.as_ref(), None, None)
}

fn b_get(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fetch.get")?;
    let url = text_arg(args, 0, "fetch.get")?;
    request_impl("GET", &url, options(args, 1).as_ref(), None, None)
}

fn b_delete(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fetch.delete")?;
    let url = text_arg(args, 0, "fetch.delete")?;
    request_impl("DELETE", &url, options(args, 1).as_ref(), None, None)
}

fn b_head(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fetch.head")?;
    let url = text_arg(args, 0, "fetch.head")?;
    request_impl("HEAD", &url, options(args, 1).as_ref(), None, None)
}

fn b_post(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fetch.post")?;
    let body = body_argument(&args[1], "fetch.post")?;
    let url = text_arg(args, 0, "fetch.post")?;
    request_impl(
        "POST",
        &url,
        options(args, 2).as_ref(),
        Some(body),
        Some("application/x-www-form-urlencoded"),
    )
}

fn b_put(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fetch.put")?;
    let body = body_argument(&args[1], "fetch.put")?;
    let url = text_arg(args, 0, "fetch.put")?;
    request_impl(
        "PUT",
        &url,
        options(args, 2).as_ref(),
        Some(body),
        Some("application/x-www-form-urlencoded"),
    )
}

fn b_patch(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fetch.patch")?;
    let body = body_argument(&args[1], "fetch.patch")?;
    let url = text_arg(args, 0, "fetch.patch")?;
    request_impl(
        "PATCH",
        &url,
        options(args, 2).as_ref(),
        Some(body),
        Some("application/x-www-form-urlencoded"),
    )
}

fn b_get_json(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "fetch.get_json")?;
    let url = text_arg(args, 0, "fetch.get_json")?;
    let response = request_impl("GET", &url, options(args, 1).as_ref(), None, None)?;
    json_body(response, "fetch.get_json")
}

fn b_post_json(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 3, "fetch.post_json")?;
    let body = args[1]
        .to_json()
        .map_err(|error| RuntimeError::new(format!("fetch.post_json: {error}")))?;
    let url = text_arg(args, 0, "fetch.post_json")?;
    let response = request_impl(
        "POST",
        &url,
        options(args, 2).as_ref(),
        Some(body.into_bytes()),
        Some("application/json"),
    )?;
    json_body(response, "fetch.post_json")
}

fn text_arg(args: &[Value], index: usize, function: &str) -> VResult<String> {
    match args.get(index) {
        Some(Value::Text(text)) => Ok(text.to_string()),
        other => Err(RuntimeError::new(format!(
            "{function}: argument {} must be text, not {}",
            index + 1,
            other.map(Value::type_name).unwrap_or("nothing")
        ))),
    }
}

fn json_body(response: Value, function: &str) -> VResult<Value> {
    let Value::Map(map) = &response else {
        return Err(RuntimeError::new("fetch: invalid response object"));
    };
    let map = map.borrow();
    let status = map.get("status").and_then(Value::as_int).unwrap_or(0);
    if let Some(error) = map.get("error").and_then(Value::as_text) {
        return Err(RuntimeError::new(format!(
            "{function}: network error after HTTP {status}: {error}"
        )));
    }
    let body = map.get("body").and_then(Value::as_text).unwrap_or_default();
    if body.trim().is_empty() {
        return Err(RuntimeError::new(format!(
            "{function}: HTTP {status} returned an empty body"
        )));
    }
    crate::json::decode(body).map_err(|error| {
        let snippet: String = body.chars().take(200).collect();
        let ellipsis = if body.chars().count() > 200 {
            "..."
        } else {
            ""
        };
        RuntimeError::new(format!(
            "{function}: HTTP {status} returned invalid JSON ({error}); body: {snippet}{ellipsis}"
        ))
    })
}

enum ProxySetting {
    /// Use `HTTP(S)_PROXY`/`ALL_PROXY`, honoring `NO_PROXY`.
    Auto,
    /// The `proxy: nil`/`proxy: ""` option disables proxying.
    Disabled,
    /// An explicit `http://host:port` proxy.
    Url(String),
}

struct Options {
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    timeout: Duration,
    proxy: ProxySetting,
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
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') {
        return Err(RuntimeError::new(format!(
            "{function}: invalid HTTP method `{method}`"
        )));
    }
    Ok(())
}

fn parse_options(opts: Option<&Map>, function: &str) -> VResult<Options> {
    let mut parsed = Options {
        headers: Vec::new(),
        query: Vec::new(),
        timeout: Duration::from_secs(30),
        proxy: ProxySetting::Auto,
    };
    let Some(map) = opts else {
        return Ok(parsed);
    };
    if let Some(Value::Map(headers)) = map.get("headers") {
        for (name, value) in headers.borrow().iter() {
            validate_header_name(name, function)?;
            let value = value.as_text().ok_or_else(|| {
                RuntimeError::new(format!("{function}: header `{name}` must be text"))
            })?;
            validate_header_value(name, value, function)?;
            parsed.headers.push((name.clone(), value.to_string()));
        }
    }
    if let Some(Value::Map(query)) = map.get("query") {
        for (name, value) in query.borrow().iter() {
            let value = value.as_text().ok_or_else(|| {
                RuntimeError::new(format!("{function}: query value `{name}` must be text"))
            })?;
            parsed.query.push((name.clone(), value.to_string()));
        }
    }
    if let Some(value) = map.get("timeout") {
        let seconds = match value {
            Value::Int(value) if *value >= 0 => *value as f64,
            Value::Float(value) if *value >= 0.0 => *value,
            other => {
                return Err(RuntimeError::new(format!(
                    "{function}: timeout must be a non-negative number, not {}",
                    other.type_name()
                )))
            }
        };
        parsed.timeout = Duration::from_secs_f64(seconds.clamp(0.001, MAX_TIMEOUT));
    }
    if let Some(value) = map.get("proxy") {
        parsed.proxy = match value {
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
    Ok(parsed)
}

fn is_sensitive_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "cookie" | "proxy-authorization"
    )
}

fn same_origin(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme()
        && left.host_str() == right.host_str()
        && left.port_or_known_default() == right.port_or_known_default()
}

fn request_impl(
    method: &str,
    url_text: &str,
    opts: Option<&Map>,
    body: Option<Vec<u8>>,
    default_content_type: Option<&str>,
) -> VResult<Value> {
    validate_method(method, "fetch")?;
    let mut options = parse_options(opts, "fetch")?;
    let mut url = Url::parse(url_text)
        .map_err(|error| RuntimeError::new(format!("fetch: invalid URL `{url_text}`: {error}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(RuntimeError::new(format!(
            "fetch: unsupported URL scheme `{}`",
            url.scheme()
        )));
    }
    if !options.query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (name, value) in &options.query {
            pairs.append_pair(name, value);
        }
    }

    // A single deadline covers every connection and redirect of the request.
    let deadline = Instant::now() + options.timeout;
    let mut method = method.to_string();
    let mut body = body;
    let mut redirects = 0u8;
    loop {
        if Instant::now() >= deadline {
            return Ok(error_response("request deadline exceeded", url.as_str()));
        }
        match perform(
            &method,
            &url,
            &options,
            body.as_deref(),
            default_content_type,
            deadline,
        ) {
            Ok(response) => {
                if response.status >= 300 && response.status < 400 && redirects < MAX_REDIRECTS {
                    if let Some(location) = response.header("location") {
                        let next = url.join(location).map_err(|error| {
                            RuntimeError::new(format!(
                                "fetch: invalid redirect to `{location}`: {error}"
                            ))
                        })?;
                        // Never forward credentials across origins.
                        if !same_origin(&url, &next) {
                            options
                                .headers
                                .retain(|(name, _)| !is_sensitive_header(name));
                        }
                        if response.status == 303
                            || ((response.status == 301 || response.status == 302)
                                && method == "POST")
                        {
                            method = "GET".to_string();
                            body = None;
                        }
                        url = next;
                        redirects += 1;
                        continue;
                    }
                }
                return Ok(response.into_value(url.as_str()));
            }
            Err(error) => return Ok(error_response(&error, url.as_str())),
        }
    }
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn into_value(self, url: &str) -> Value {
        let headers = Value::map_from(
            self.headers
                .iter()
                .map(|(name, value)| (name.clone(), Value::text(value.clone()))),
        );
        // Repeated headers (Set-Cookie above all) are not representable in a
        // map. `header_values` keeps every value in wire order and `cookies`
        // collects the Set-Cookie ones.
        let mut grouped: std::collections::BTreeMap<&str, Vec<Value>> =
            std::collections::BTreeMap::new();
        let mut cookies = Vec::new();
        for (name, value) in &self.headers {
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
        let text = if self.body.len() <= BODY_TEXT_LIMIT {
            String::from_utf8_lossy(&self.body).into_owned()
        } else {
            String::new()
        };
        Value::map_from([
            ("status".to_string(), Value::Int(self.status as i64)),
            (
                "ok".to_string(),
                Value::Bool((200..300).contains(&self.status)),
            ),
            ("url".to_string(), Value::text(url.to_string())),
            ("headers".to_string(), headers),
            ("header_values".to_string(), header_values),
            ("cookies".to_string(), Value::list(cookies)),
            ("body".to_string(), Value::text(text)),
            ("body_bytes".to_string(), Value::bytes(self.body)),
        ])
    }
}

fn error_response(error: &str, url: &str) -> Value {
    Value::map_from([
        ("status".to_string(), Value::Int(0)),
        ("ok".to_string(), Value::Bool(false)),
        ("url".to_string(), Value::text(url.to_string())),
        ("headers".to_string(), Value::map(Map::new())),
        ("header_values".to_string(), Value::map(Map::new())),
        ("cookies".to_string(), Value::list(Vec::new())),
        ("body".to_string(), Value::text(String::new())),
        ("body_bytes".to_string(), Value::bytes(Vec::new())),
        ("error".to_string(), Value::text(error.to_string())),
    ])
}

fn remaining_time(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| "request deadline exceeded".to_string())
}

fn host_header(host: &str, port: u16) -> String {
    if port == 80 || port == 443 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

fn origin_form(url: &Url) -> String {
    let path = if url.path().is_empty() {
        "/"
    } else {
        url.path()
    };
    match url.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_string(),
    }
}

/// Absolute request target for a plain HTTP request through a proxy. Built
/// without userinfo so credentials embedded in the URL never reach the proxy.
fn absolute_form(url: &Url, host: &str) -> String {
    format!("{}://{}{}", url.scheme(), host, origin_form(url))
}

fn parse_proxy(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|error| format!("invalid proxy URL `{text}`: {error}"))?;
    if url.scheme() != "http" {
        return Err(format!(
            "only http:// proxies are supported, got `{}`",
            url.scheme()
        ));
    }
    if url.host_str().is_none() {
        return Err(format!("proxy URL `{text}` has no host"));
    }
    Ok(url)
}

fn env_proxy(scheme: &str, host: &str) -> Option<String> {
    if let Ok(no_proxy) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
        for entry in no_proxy.split(',') {
            let entry = entry.trim();
            if entry == "*" {
                return None;
            }
            let entry = entry.trim_start_matches('.');
            if !entry.is_empty() && (host == entry || host.ends_with(&format!(".{entry}"))) {
                return None;
            }
        }
    }
    let keys: [&str; 4] = if scheme == "https" {
        ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]
    } else {
        ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    for key in keys {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return Some(value);
            }
        }
    }
    None
}

fn resolve_proxy(options: &Options, scheme: &str, host: &str) -> Result<Option<Url>, String> {
    match &options.proxy {
        ProxySetting::Disabled => Ok(None),
        ProxySetting::Url(text) => parse_proxy(text).map(Some),
        ProxySetting::Auto => match env_proxy(scheme, host) {
            Some(text) => parse_proxy(&text).map(Some),
            None => Ok(None),
        },
    }
}

fn connect(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, String> {
    let addresses = resolve(host, port)?;
    let mut last_error = String::new();
    for address in &addresses {
        match TcpStream::connect_timeout(address, timeout) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error.to_string(),
        }
    }
    Err(format!("could not connect to {host}:{port}: {last_error}"))
}

fn configure(tcp: &TcpStream, deadline: Instant) -> Result<(), String> {
    let timeout = remaining_time(deadline)?;
    tcp.set_read_timeout(Some(timeout))
        .map_err(|error| format!("could not set read timeout: {error}"))?;
    tcp.set_write_timeout(Some(timeout))
        .map_err(|error| format!("could not set write timeout: {error}"))?;
    let _ = tcp.set_nodelay(true);
    Ok(())
}

fn send_connect(
    tcp: &mut TcpStream,
    target: &str,
    proxy: &Url,
    options: &Options,
    deadline: Instant,
) -> Result<(), String> {
    let proxy_host = proxy.host_str().unwrap_or_default();
    let proxy_port = proxy.port_or_known_default().unwrap_or(80);
    let proxy_header = host_header(proxy_host, proxy_port);
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {proxy_header}\r\n");
    for (name, value) in &options.headers {
        if name.eq_ignore_ascii_case("proxy-authorization") {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    request.push_str("\r\n");
    tcp.write_all(request.as_bytes())
        .map_err(|error| format!("could not send CONNECT to proxy: {error}"))?;
    tcp.flush()
        .map_err(|error| format!("could not flush CONNECT: {error}"))?;
    read_connect_response(tcp, deadline)
}

fn read_connect_response(tcp: &mut TcpStream, deadline: Instant) -> Result<(), String> {
    let mut buffer = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if Instant::now() >= deadline {
            return Err("proxy CONNECT deadline exceeded".to_string());
        }
        let read = tcp
            .read(&mut byte)
            .map_err(|error| format!("could not read proxy response: {error}"))?;
        if read == 0 {
            return Err("proxy closed the connection during CONNECT".to_string());
        }
        buffer.push(byte[0]);
        if buffer.ends_with(b"\r\n\r\n") {
            break;
        }
        if buffer.len() > 16 * 1024 {
            return Err("proxy CONNECT response is too large".to_string());
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let status = text
        .lines()
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    if status != 200 {
        return Err(format!("proxy CONNECT failed with status {status}"));
    }
    Ok(())
}

fn perform(
    method: &str,
    url: &Url,
    options: &Options,
    body: Option<&[u8]>,
    default_content_type: Option<&str>,
    deadline: Instant,
) -> Result<Response, String> {
    let host = url
        .host_str()
        .ok_or_else(|| format!("URL `{url}` has no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| format!("URL `{url}` has no port"))?;
    let host_header = host_header(host, port);
    let proxy = resolve_proxy(options, url.scheme(), host)?;

    let (mut stream, target): (Box<dyn crate::tls::ReadWrite>, String) = match &proxy {
        Some(proxy) => {
            let proxy_host = proxy
                .host_str()
                .ok_or_else(|| format!("proxy `{proxy}` has no host"))?;
            let proxy_port = proxy.port_or_known_default().unwrap_or(80);
            let mut tcp = connect(proxy_host, proxy_port, remaining_time(deadline)?)?;
            configure(&tcp, deadline)?;
            if url.scheme() == "https" {
                send_connect(&mut tcp, &host_header, proxy, options, deadline)?;
                configure(&tcp, deadline)?;
                (
                    Box::new(crate::tls::connect_tls(tcp, host)?),
                    origin_form(url),
                )
            } else {
                (Box::new(tcp), absolute_form(url, &host_header))
            }
        }
        None => {
            let tcp = connect(host, port, remaining_time(deadline)?)?;
            configure(&tcp, deadline)?;
            if url.scheme() == "https" {
                (
                    Box::new(crate::tls::connect_tls(tcp, host)?),
                    origin_form(url),
                )
            } else {
                (Box::new(tcp), origin_form(url))
            }
        }
    };

    let mut request = String::new();
    request.push_str(&format!("{method} {target} HTTP/1.1\r\n"));
    request.push_str(&format!("Host: {host_header}\r\n"));

    let mut has_user_agent = false;
    let mut has_accept = false;
    let mut has_connection = false;
    let mut has_content_type = false;
    let mut has_content_length = false;
    for (name, value) in &options.headers {
        match name.to_ascii_lowercase().as_str() {
            "host" => continue,
            "user-agent" => has_user_agent = true,
            "accept" => has_accept = true,
            "connection" => has_connection = true,
            "content-type" => has_content_type = true,
            "content-length" => has_content_length = true,
            _ => {}
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if !has_user_agent {
        request.push_str(&format!("User-Agent: senion/{}\r\n", crate::VERSION));
    }
    if !has_accept {
        request.push_str("Accept: */*\r\n");
    }
    match body {
        Some(data) => {
            if !has_content_length {
                request.push_str(&format!("Content-Length: {}\r\n", data.len()));
            }
            if !has_content_type {
                if let Some(content_type) = default_content_type {
                    request.push_str(&format!("Content-Type: {content_type}\r\n"));
                }
            }
        }
        None => request.push_str("Content-Length: 0\r\n"),
    }
    if !has_connection {
        request.push_str("Connection: close\r\n");
    }
    request.push_str("\r\n");

    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not send request: {error}"))?;
    if let Some(data) = body {
        stream
            .write_all(data)
            .map_err(|error| format!("could not send request body: {error}"))?;
    }
    stream
        .flush()
        .map_err(|error| format!("could not flush request: {error}"))?;

    let mut reader = BufReader::new(stream);
    read_response(&mut reader, method == "HEAD", deadline)
}

fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|error| format!("could not resolve {host}: {error}"))?
        .collect();
    if addresses.is_empty() {
        return Err(format!("{host} did not resolve to any address"));
    }
    Ok(addresses)
}

fn read_response(
    reader: &mut impl BufRead,
    head: bool,
    deadline: Instant,
) -> Result<Response, String> {
    let status_line = read_line(reader, deadline)?;
    let status = parse_status(&status_line)?;
    let mut headers = Vec::new();
    loop {
        let line = read_line(reader, deadline)?;
        if line.is_empty() {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("malformed response header: {line}"))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
    }
    let body = if head {
        Vec::new()
    } else {
        read_body(reader, &headers, deadline)?
    };
    Ok(Response {
        status,
        headers,
        body,
    })
}

fn parse_status(line: &str) -> Result<u16, String> {
    let mut parts = line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(format!("invalid status line: {line}"));
    }
    parts
        .next()
        .ok_or_else(|| format!("invalid status line: {line}"))?
        .parse::<u16>()
        .map_err(|_| format!("invalid status code: {line}"))
}

fn read_body(
    reader: &mut impl BufRead,
    headers: &[(String, String)],
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    let chunked = headers.iter().any(|(name, value)| {
        name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked")
    });
    if chunked {
        return read_chunked(reader, deadline);
    }
    if let Some(length) = headers
        .iter()
        .rev()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
    {
        if length > MAX_BODY {
            return Err(format!("response body is too large ({length} bytes)"));
        }
        let mut buffer = vec![0u8; length];
        let mut filled = 0;
        while filled < length {
            if Instant::now() >= deadline {
                return Err("request deadline exceeded".to_string());
            }
            let read = reader
                .read(&mut buffer[filled..])
                .map_err(|error| format!("could not read response body: {error}"))?;
            if read == 0 {
                return Err("connection closed before the response body completed".to_string());
            }
            filled += read;
        }
        return Ok(buffer);
    }
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let read = reader
            .read(&mut chunk)
            .map_err(|error| format!("could not read response body: {error}"))?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > MAX_BODY {
            return Err("response body is too large".to_string());
        }
    }
    Ok(buffer)
}

fn read_chunked(reader: &mut impl BufRead, deadline: Instant) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line = read_line(reader, deadline)?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| format!("invalid chunk size: {line}"))?;
        if size == 0 {
            loop {
                let trailer = read_line(reader, deadline)?;
                if trailer.is_empty() {
                    break;
                }
            }
            break;
        }
        if out.len() + size > MAX_BODY {
            return Err("response body is too large".to_string());
        }
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let mut chunk = vec![0u8; size];
        reader
            .read_exact(&mut chunk)
            .map_err(|error| format!("could not read response chunk: {error}"))?;
        out.extend_from_slice(&chunk);
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|error| format!("could not read chunk terminator: {error}"))?;
    }
    Ok(out)
}

fn read_line(reader: &mut impl BufRead, deadline: Instant) -> Result<String, String> {
    if Instant::now() >= deadline {
        return Err("request deadline exceeded".to_string());
    }
    let mut buffer = Vec::new();
    let read = reader
        .read_until(b'\n', &mut buffer)
        .map_err(|error| format!("could not read response: {error}"))?;
    if read == 0 {
        return Err("connection closed before the response completed".to_string());
    }
    while matches!(buffer.last(), Some(b'\n') | Some(b'\r')) {
        buffer.pop();
    }
    String::from_utf8(buffer).map_err(|_| "response contained invalid text".to_string())
}
