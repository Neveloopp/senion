//! Native blocking HTTP/1.1 client shared by `http.*`, `fetch.*` and CLI tools.
//!
//! It opens TCP sockets directly and negotiates TLS with `rustls`; no external
//! process is ever spawned. Supports common HTTP methods, redirects, proxies
//! (`http://` and `https://`), chunked responses, custom TLS roots/client
//! certificates, streamed uploads (multipart) and streamed downloads.

use std::cell::RefCell;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use url::Url;

use crate::tls::{self, ReadWrite};

/// Maximum response body buffered in memory by `http.*` and `fetch.*`.
pub const MAX_BUFFERED_BODY: usize = 64 * 1024 * 1024;

/// Default total deadline for one request, including redirects.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum number of redirects followed automatically.
pub const MAX_REDIRECTS: u8 = 5;

const MAX_TIMEOUT: f64 = 86_400.0;
const MAX_LINE: usize = 32 * 1024;
const MAX_HEADERS: usize = 128 * 1024;
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const POOL_MAX_CONNECTIONS: usize = 8;
const POOL_MAX_PER_KEY: usize = 2;
/// Global cap across all threads (including `tasks.*` workers) for idle
/// pooled connections.
const POOL_MAX_GLOBAL: usize = 32;

static POOL_CONNECTIONS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
struct ConnectionKey {
    scheme: String,
    host: String,
    port: u16,
    proxy: Option<String>,
    ca_cert: Option<String>,
    client_cert: Option<String>,
    client_key: Option<String>,
}

struct PooledConnection {
    key: ConnectionKey,
    stream: Box<dyn ReadWrite>,
    last_used: Instant,
}

struct PoolState {
    entries: Vec<PooledConnection>,
}

impl Drop for PoolState {
    fn drop(&mut self) {
        let remaining = self.entries.len();
        if remaining > 0 {
            POOL_CONNECTIONS.fetch_sub(remaining, Ordering::AcqRel);
        }
    }
}

thread_local! {
    static CONNECTION_POOL: RefCell<PoolState> = RefCell::new(PoolState {
        entries: Vec::new(),
    });
}

/// Hide `user:password@` from a URL before putting it in an error, log or
/// response field.
pub fn redact_url(text: &str) -> String {
    if let Some(scheme_end) = text.find("://") {
        let rest = &text[scheme_end + 3..];
        let authority_end = rest
            .find(|character| matches!(character, '/' | '?' | '#'))
            .unwrap_or(rest.len());
        if let Some(at) = rest[..authority_end].rfind('@') {
            let mut out = String::with_capacity(text.len());
            out.push_str(&text[..scheme_end + 3]);
            out.push_str("***@");
            out.push_str(&rest[at + 1..]);
            return out;
        }
    }
    text.to_string()
}

fn connection_key(url: &Url, proxy: Option<&Url>, options: &RequestOptions) -> ConnectionKey {
    let path_key = |path: &Option<PathBuf>| {
        path.as_ref()
            .map(|path| path.to_string_lossy().into_owned())
    };
    ConnectionKey {
        scheme: url.scheme().to_string(),
        host: url
            .host_str()
            .map(bare_host)
            .unwrap_or_default()
            .to_ascii_lowercase(),
        port: url.port_or_known_default().unwrap_or(80),
        proxy: proxy.map(|proxy| {
            format!(
                "{}://{}:{}",
                proxy.scheme(),
                proxy
                    .host_str()
                    .map(bare_host)
                    .unwrap_or_default()
                    .to_ascii_lowercase(),
                proxy.port_or_known_default().unwrap_or(80)
            )
        }),
        ca_cert: path_key(&options.tls.ca_cert),
        client_cert: path_key(&options.tls.client_cert),
        client_key: path_key(&options.tls.client_key),
    }
}

fn take_pooled(key: &ConnectionKey) -> Option<Box<dyn ReadWrite>> {
    CONNECTION_POOL.with(|pool| {
        let now = Instant::now();
        let mut pool = pool.borrow_mut();
        let before = pool.entries.len();
        pool.entries
            .retain(|entry| now.saturating_duration_since(entry.last_used) < POOL_IDLE_TIMEOUT);
        let mut removed = before - pool.entries.len();
        let index = pool.entries.iter().rposition(|entry| &entry.key == key);
        let result = index.map(|index| pool.entries.swap_remove(index).stream);
        if result.is_some() {
            removed += 1;
        }
        if removed > 0 {
            POOL_CONNECTIONS.fetch_sub(removed, Ordering::AcqRel);
        }
        result
    })
}

fn return_pooled(key: ConnectionKey, stream: Box<dyn ReadWrite>) {
    CONNECTION_POOL.with(|pool| {
        let now = Instant::now();
        let mut pool = pool.borrow_mut();
        let before = pool.entries.len();
        pool.entries
            .retain(|entry| now.saturating_duration_since(entry.last_used) < POOL_IDLE_TIMEOUT);
        let pruned = before - pool.entries.len();
        if pruned > 0 {
            POOL_CONNECTIONS.fetch_sub(pruned, Ordering::AcqRel);
        }
        if pool.entries.iter().filter(|entry| entry.key == key).count() >= POOL_MAX_PER_KEY {
            return;
        }
        if pool.entries.len() >= POOL_MAX_CONNECTIONS {
            if let Some(index) = pool
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(index, _)| index)
            {
                pool.entries.remove(index);
                POOL_CONNECTIONS.fetch_sub(1, Ordering::AcqRel);
            }
        }
        let acquired = POOL_CONNECTIONS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                if count < POOL_MAX_GLOBAL {
                    Some(count + 1)
                } else {
                    None
                }
            })
            .is_ok();
        if !acquired {
            return;
        }
        pool.entries.push(PooledConnection {
            key,
            stream,
            last_used: now,
        });
    });
}

fn is_idempotent(method: &str) -> bool {
    matches!(
        method,
        "GET" | "HEAD" | "OPTIONS" | "TRACE" | "PUT" | "DELETE"
    )
}

#[derive(Clone, Debug, Default)]
pub struct TlsOptions {
    pub ca_cert: Option<PathBuf>,
    pub client_cert: Option<PathBuf>,
    pub client_key: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum ProxySetting {
    /// Use `HTTP(S)_PROXY`/`ALL_PROXY`, honoring `NO_PROXY`.
    Auto,
    /// The `proxy: nil`/`proxy: ""` option disables proxying.
    Disabled,
    /// An explicit `http://` or `https://` proxy.
    Url(String),
}

#[derive(Clone, Debug)]
pub struct RequestOptions {
    pub headers: Vec<(String, String)>,
    pub query: Vec<(String, String)>,
    pub timeout: Duration,
    pub proxy: ProxySetting,
    pub tls: TlsOptions,
}

impl Default for RequestOptions {
    fn default() -> Self {
        RequestOptions {
            headers: Vec::new(),
            query: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
            proxy: ProxySetting::Auto,
            tls: TlsOptions::default(),
        }
    }
}

/// A piece of a request body. Files are opened and streamed when the request
/// is sent, so large multipart uploads never need to fit in memory.
#[derive(Clone, Debug)]
pub enum BodySegment {
    Bytes(Vec<u8>),
    File { path: PathBuf, len: u64 },
}

#[derive(Clone, Debug, Default)]
pub struct RequestBody {
    segments: Vec<BodySegment>,
    len: u64,
}

impl RequestBody {
    pub fn from_bytes(data: Vec<u8>) -> Self {
        let mut body = RequestBody::default();
        body.push_bytes(data);
        body
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes().to_vec())
    }

    pub fn push_bytes(&mut self, data: impl Into<Vec<u8>>) {
        let data = data.into();
        self.len = self.len.saturating_add(data.len() as u64);
        self.segments.push(BodySegment::Bytes(data));
    }

    pub fn push_text(&mut self, text: &str) {
        self.push_bytes(text.as_bytes().to_vec());
    }

    pub fn push_file(&mut self, path: &Path) -> Result<(), String> {
        let metadata = std::fs::metadata(path)
            .map_err(|error| format!("could not read `{}`: {error}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!("`{}` is not a regular file", path.display()));
        }
        let len = metadata.len();
        self.len = self
            .len
            .checked_add(len)
            .ok_or_else(|| "request body is too large".to_string())?;
        self.segments.push(BodySegment::File {
            path: path.to_path_buf(),
            len,
        });
        Ok(())
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    /// Response headers in wire order; names are lower-case and repeats kept.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
    pub bytes_written: u64,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

enum Target<'a> {
    Buffer { max: usize, data: Vec<u8> },
    Writer(&'a mut dyn Write),
}

impl Write for Target<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Target::Buffer { max, data } => {
                if data.len().saturating_add(buffer.len()) > *max {
                    return Err(io::Error::new(
                        io::ErrorKind::Other,
                        "response body is too large",
                    ));
                }
                data.extend_from_slice(buffer);
                Ok(buffer.len())
            }
            Target::Writer(writer) => writer.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Target::Buffer { .. } => Ok(()),
            Target::Writer(writer) => writer.flush(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContentEncoding {
    Gzip,
    Deflate,
}

fn response_encoding(headers: &[(String, String)]) -> Result<Option<ContentEncoding>, String> {
    let mut encodings = Vec::new();
    for (name, value) in headers {
        if name == "content-encoding" {
            for part in value.split(',') {
                let part = part.trim().to_ascii_lowercase();
                if !part.is_empty() && part != "identity" {
                    encodings.push(part);
                }
            }
        }
    }
    match encodings.len() {
        0 => Ok(None),
        1 => match encodings[0].as_str() {
            "gzip" | "x-gzip" => Ok(Some(ContentEncoding::Gzip)),
            "deflate" => Ok(Some(ContentEncoding::Deflate)),
            other => Err(format!("unsupported content-encoding `{other}`")),
        },
        _ => Err(format!(
            "unsupported content-encoding `{}`",
            encodings.join(", ")
        )),
    }
}

fn read_body_encoded<R: BufRead>(
    reader: &mut R,
    headers: &[(String, String)],
    deadline: Instant,
    target: &mut Target<'_>,
    encoding: Option<ContentEncoding>,
) -> Result<(u64, bool), String> {
    match encoding {
        None => read_body(reader, headers, deadline, target),
        Some(ContentEncoding::Gzip) => {
            let mut decoder = flate2::write::GzDecoder::new(&mut *target);
            let (raw, framed) = read_body(reader, headers, deadline, &mut decoder)?;
            decoder
                .finish()
                .map_err(|error| format!("could not decompress gzip response: {error}"))?;
            Ok((raw, framed))
        }
        Some(ContentEncoding::Deflate) => {
            let mut decoder = flate2::write::ZlibDecoder::new(&mut *target);
            let (raw, framed) = read_body(reader, headers, deadline, &mut decoder)?;
            decoder
                .finish()
                .map_err(|error| format!("could not decompress deflate response: {error}"))?;
            Ok((raw, framed))
        }
    }
}

/// Run a request and buffer the response body (up to `max_body` bytes).
pub fn execute_buffered(
    method: &str,
    url: &str,
    options: &RequestOptions,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    max_body: usize,
) -> Result<Response, String> {
    let mut target = Target::Buffer {
        max: max_body,
        data: Vec::new(),
    };
    let mut response = execute_inner(
        method,
        url,
        options,
        body,
        default_content_type,
        &mut target,
    )?;
    if let Target::Buffer { data, .. } = target {
        response.body = data;
    }
    Ok(response)
}

/// Run a request and stream the response body into `writer`.
pub fn execute_to_writer(
    method: &str,
    url: &str,
    options: &RequestOptions,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    writer: &mut dyn Write,
) -> Result<Response, String> {
    let mut target = Target::Writer(writer);
    execute_inner(
        method,
        url,
        options,
        body,
        default_content_type,
        &mut target,
    )
}

fn execute_inner(
    method: &str,
    url_text: &str,
    options: &RequestOptions,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    target: &mut Target<'_>,
) -> Result<Response, String> {
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') {
        return Err(format!("invalid HTTP method `{method}`"));
    }
    if url_text.contains('\r') || url_text.contains('\n') {
        return Err("URL cannot contain newlines".to_string());
    }
    let redacted = redact_url(url_text);
    let mut url =
        Url::parse(url_text).map_err(|error| format!("invalid URL `{redacted}`: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("unsupported URL scheme `{}`", url.scheme()));
    }
    url.set_fragment(None);
    if !options.query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (name, value) in &options.query {
            pairs.append_pair(name, value);
        }
    }

    let mut headers = options.headers.clone();
    if let Some(auth) = url_basic_auth(&url) {
        let has_auth = headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
        if !has_auth {
            headers.push(("Authorization".to_string(), auth));
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        let _ = url.set_username("");
        let _ = url.set_password(None);
    }
    let options = RequestOptions {
        headers,
        ..options.clone()
    };

    let deadline = Instant::now() + options.timeout;
    let mut method = method.to_string();
    let mut body = body.cloned();
    let mut url = url;
    let mut options = options;
    let mut redirects = 0u8;
    loop {
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let allow_redirect = redirects < MAX_REDIRECTS;
        let response = perform(
            &method,
            &url,
            &options,
            body.as_ref(),
            default_content_type,
            deadline,
            allow_redirect,
            target,
        )?;
        if allow_redirect
            && (300..400).contains(&response.status)
            && response
                .header("location")
                .is_some_and(|value| !value.is_empty())
        {
            let location = response.header("location").unwrap_or_default().to_string();
            let next = url.join(&location).map_err(|error| {
                format!("invalid redirect to `{}`: {error}", redact_url(&location))
            })?;
            if !matches!(next.scheme(), "http" | "https") {
                return Err(format!(
                    "redirect to unsupported URL scheme `{}`",
                    next.scheme()
                ));
            }
            if !same_origin(&url, &next) {
                options
                    .headers
                    .retain(|(name, _)| !is_sensitive_header(name));
            }
            let mut next = next;
            if let Some(auth) = url_basic_auth(&next) {
                let has_auth = options
                    .headers
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("authorization"));
                if !has_auth {
                    options.headers.push(("Authorization".to_string(), auth));
                }
            }
            if !next.username().is_empty() || next.password().is_some() {
                let _ = next.set_username("");
                let _ = next.set_password(None);
            }
            let status = response.status;
            if status == 303 && method != "HEAD" {
                method = "GET".to_string();
                body = None;
                strip_body_headers(&mut options.headers);
            } else if (status == 301 || status == 302) && method == "POST" {
                method = "GET".to_string();
                body = None;
                strip_body_headers(&mut options.headers);
            }
            url = next;
            redirects += 1;
            continue;
        }
        return Ok(response);
    }
}

fn strip_body_headers(headers: &mut Vec<(String, String)>) {
    headers.retain(|(name, _)| {
        !matches!(
            name.to_ascii_lowercase().as_str(),
            "content-type" | "content-length" | "content-encoding" | "transfer-encoding"
        )
    });
}

fn url_basic_auth(url: &Url) -> Option<String> {
    let username = url.username();
    let password = url.password();
    if username.is_empty() && password.is_none() {
        return None;
    }
    let user = percent_decode(username);
    let pass = percent_decode(password.unwrap_or(""));
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
    Some(format!("Basic {encoded}"))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = hex_value(bytes[index + 1]);
            let low = hex_value(bytes[index + 2]);
            if let (Some(high), Some(low)) = (high, low) {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn is_sensitive_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "cookie"
    )
}

fn same_origin(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme()
        && left.host_str() == right.host_str()
        && left.port_or_known_default() == right.port_or_known_default()
}

fn remaining_time(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| "request deadline exceeded".to_string())
}

fn bare_host(host: &str) -> &str {
    host.trim_start_matches('[').trim_end_matches(']')
}

fn bracketed_host(host: &str) -> String {
    if host.starts_with('[') {
        host.to_string()
    } else if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn host_header(url: &Url) -> Result<String, String> {
    let host = url
        .host_str()
        .ok_or_else(|| format!("URL `{}` has no host", redact_url(url.as_str())))?;
    let host = bracketed_host(host);
    let port = url
        .port_or_known_default()
        .ok_or_else(|| format!("URL `{url}` has no port"))?;
    let default = if url.scheme() == "https" { 443 } else { 80 };
    if port == default {
        Ok(host)
    } else {
        Ok(format!("{host}:{port}"))
    }
}

fn connect_target(url: &Url) -> Result<String, String> {
    let host = url
        .host_str()
        .ok_or_else(|| format!("URL `{url}` has no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| format!("URL `{url}` has no port"))?;
    Ok(format!("{}:{port}", bracketed_host(host)))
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

fn absolute_form(url: &Url, host_header: &str) -> String {
    format!("{}://{}{}", url.scheme(), host_header, origin_form(url))
}

fn parse_proxy(text: &str) -> Result<Url, String> {
    let text = text.trim();
    let shown = redact_url(text);
    let url = Url::parse(text).map_err(|error| format!("invalid proxy URL `{shown}`: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!(
            "only http:// and https:// proxies are supported, got `{}`",
            url.scheme()
        ));
    }
    if url.host_str().is_none() {
        return Err(format!("proxy URL `{shown}` has no host"));
    }
    Ok(url)
}

fn env_proxy(scheme: &str, host: &str, port: u16) -> Option<String> {
    if let Ok(no_proxy) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
        if no_proxy_matches(&no_proxy, host, port) {
            return None;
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

fn no_proxy_matches(no_proxy: &str, host: &str, port: u16) -> bool {
    let host = bare_host(host).to_ascii_lowercase();
    for raw in no_proxy.split(',') {
        let mut entry = raw.trim().to_ascii_lowercase();
        if entry.is_empty() {
            continue;
        }
        if entry == "*" {
            return true;
        }
        let mut entry_port = None;
        if entry.starts_with('[') {
            if let Some(end) = entry.find(']') {
                let rest = &entry[end + 1..];
                if let Some(port_text) = rest.strip_prefix(':') {
                    if let Ok(value) = port_text.parse::<u16>() {
                        entry_port = Some(value);
                    }
                }
                entry = entry[1..end].to_string();
            }
        } else if let Some((name, port_text)) = entry.rsplit_once(':') {
            if !name.contains(':') {
                if let Ok(value) = port_text.parse::<u16>() {
                    entry_port = Some(value);
                    entry = name.to_string();
                }
            }
        }
        if let Some(expected) = entry_port {
            if expected != port {
                continue;
            }
        }
        let entry = entry
            .trim_start_matches("*.")
            .trim_start_matches('.')
            .trim_start_matches('[')
            .trim_end_matches(']');
        if entry.is_empty() {
            continue;
        }
        if host == entry || host.ends_with(&format!(".{entry}")) {
            return true;
        }
    }
    false
}

fn resolve_proxy(
    options: &RequestOptions,
    scheme: &str,
    host: &str,
    port: u16,
) -> Result<Option<Url>, String> {
    match &options.proxy {
        ProxySetting::Disabled => Ok(None),
        ProxySetting::Url(text) => parse_proxy(text).map(Some),
        ProxySetting::Auto => match env_proxy(scheme, host, port) {
            Some(text) => parse_proxy(&text).map(Some),
            None => Ok(None),
        },
    }
}

fn proxy_authorization(options: &RequestOptions, proxy: &Url) -> Option<String> {
    for (name, value) in &options.headers {
        if name.eq_ignore_ascii_case("proxy-authorization") {
            return Some(value.clone());
        }
    }
    let username = proxy.username();
    let password = proxy.password();
    if username.is_empty() && password.is_none() {
        return None;
    }
    let user = percent_decode(username);
    let pass = percent_decode(password.unwrap_or(""));
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
    Some(format!("Basic {encoded}"))
}

fn connect(host: &str, port: u16, deadline: Instant) -> Result<TcpStream, String> {
    let addresses = resolve(host, port)?;
    let mut last_error = String::new();
    for address in &addresses {
        let timeout = remaining_time(deadline)?;
        match TcpStream::connect_timeout(address, timeout) {
            Ok(stream) => return Ok(stream),
            Err(error) => last_error = error.to_string(),
        }
    }
    Err(format!("could not connect to {host}:{port}: {last_error}"))
}

fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    let host = bare_host(host);
    let addresses: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|error| format!("could not resolve {host}: {error}"))?
        .collect();
    if addresses.is_empty() {
        return Err(format!("{host} did not resolve to any address"));
    }
    Ok(addresses)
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
    stream: &mut dyn ReadWrite,
    target: &str,
    authorization: Option<&str>,
    deadline: Instant,
) -> Result<(), String> {
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if let Some(value) = authorization {
        request.push_str(&format!("Proxy-Authorization: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not send CONNECT to proxy: {error}"))?;
    stream
        .flush()
        .map_err(|error| format!("could not flush CONNECT: {error}"))?;
    read_connect_response(stream, deadline)
}

fn read_connect_response(stream: &mut dyn ReadWrite, deadline: Instant) -> Result<(), String> {
    let mut buffer = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if Instant::now() >= deadline {
            return Err("proxy CONNECT deadline exceeded".to_string());
        }
        let read = stream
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

#[allow(clippy::too_many_arguments)]
fn perform(
    method: &str,
    url: &Url,
    options: &RequestOptions,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    deadline: Instant,
    allow_redirect: bool,
    target: &mut Target<'_>,
) -> Result<Response, String> {
    let host = url
        .host_str()
        .ok_or_else(|| format!("URL `{url}` has no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| format!("URL `{url}` has no port"))?;
    let host_header = host_header(url)?;
    let proxy = resolve_proxy(options, url.scheme(), bare_host(host), port)?;
    let proxy_auth = proxy
        .as_ref()
        .and_then(|proxy| proxy_authorization(options, proxy));
    let key = connection_key(url, proxy.as_ref(), options);
    let request_target = if proxy.is_some() && url.scheme() == "http" {
        absolute_form(url, &host_header)
    } else {
        origin_form(url)
    };
    let proxy_http = proxy.is_some() && url.scheme() == "http";

    let open = || -> Result<Box<dyn ReadWrite>, String> {
        match &proxy {
            Some(proxy_url) => {
                let proxy_host = proxy_url.host_str().ok_or_else(|| {
                    format!("proxy `{}` has no host", redact_url(proxy_url.as_str()))
                })?;
                let proxy_port = proxy_url.port_or_known_default().unwrap_or(80);
                let tcp = connect(proxy_host, proxy_port, deadline)?;
                configure(&tcp, deadline)?;
                let mut proxy_stream: Box<dyn ReadWrite> = if proxy_url.scheme() == "https" {
                    tls::connect_tls_boxed(
                        Box::new(tcp),
                        bare_host(proxy_host),
                        tls::client_config(),
                    )?
                } else {
                    Box::new(tcp)
                };
                if url.scheme() == "https" {
                    let connect_to = connect_target(url)?;
                    send_connect(
                        &mut *proxy_stream,
                        &connect_to,
                        proxy_auth.as_deref(),
                        deadline,
                    )?;
                    let config = tls::client_config_with(
                        options.tls.ca_cert.as_deref(),
                        options.tls.client_cert.as_deref(),
                        options.tls.client_key.as_deref(),
                    )?;
                    tls::connect_tls_boxed(proxy_stream, bare_host(host), config)
                } else {
                    Ok(proxy_stream)
                }
            }
            None => {
                let tcp = connect(host, port, deadline)?;
                configure(&tcp, deadline)?;
                if url.scheme() == "https" {
                    let config = tls::client_config_with(
                        options.tls.ca_cert.as_deref(),
                        options.tls.client_cert.as_deref(),
                        options.tls.client_key.as_deref(),
                    )?;
                    tls::connect_tls_boxed(Box::new(tcp), bare_host(host), config)
                } else {
                    Ok(Box::new(tcp))
                }
            }
        }
    };

    let mut reused = true;
    let mut stream = match take_pooled(&key) {
        Some(stream) => stream,
        None => {
            reused = false;
            open()?
        }
    };
    let mut attempt = 0u8;
    loop {
        match exchange(
            &mut *stream,
            method,
            &request_target,
            &host_header,
            options,
            body,
            default_content_type,
            deadline,
            allow_redirect,
            target,
            proxy_http,
            proxy_auth.as_deref(),
        ) {
            Ok((mut response, reusable)) => {
                response.url = url.as_str().to_string();
                if reusable {
                    return_pooled(key, stream);
                }
                return Ok(response);
            }
            Err(error) => {
                if reused && attempt == 0 && is_idempotent(method) {
                    attempt += 1;
                    stream = open()?;
                    reused = false;
                    continue;
                }
                return Err(error);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn exchange(
    stream: &mut dyn ReadWrite,
    method: &str,
    request_target: &str,
    host_header: &str,
    options: &RequestOptions,
    body: Option<&RequestBody>,
    default_content_type: Option<&str>,
    deadline: Instant,
    allow_redirect: bool,
    target: &mut Target<'_>,
    proxy_http: bool,
    proxy_auth: Option<&str>,
) -> Result<(Response, bool), String> {
    let mut request = format!("{method} {request_target} HTTP/1.1\r\n");
    request.push_str(&format!("Host: {host_header}\r\n"));
    let mut has_user_agent = false;
    let mut has_accept = false;
    let mut has_accept_encoding = false;
    let mut has_content_type = false;
    for (name, value) in &options.headers {
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "host"
            | "connection"
            | "content-length"
            | "transfer-encoding"
            | "proxy-authorization" => {
                continue;
            }
            "user-agent" => has_user_agent = true,
            "accept" => has_accept = true,
            "accept-encoding" => has_accept_encoding = true,
            "content-type" => has_content_type = true,
            _ => {}
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if proxy_http {
        if let Some(auth) = proxy_auth {
            request.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
        }
    }
    if !has_user_agent {
        request.push_str(&format!("User-Agent: senion/{}\r\n", crate::VERSION));
    }
    if !has_accept {
        request.push_str("Accept: */*\r\n");
    }
    if !has_accept_encoding {
        request.push_str("Accept-Encoding: gzip, deflate\r\n");
    }
    match body {
        Some(body) => {
            request.push_str(&format!("Content-Length: {}\r\n", body.len()));
            if !has_content_type {
                if let Some(content_type) = default_content_type {
                    request.push_str(&format!("Content-Type: {content_type}\r\n"));
                }
            }
        }
        None => {
            if matches!(method, "POST" | "PUT" | "PATCH") {
                request.push_str("Content-Length: 0\r\n");
            }
        }
    }
    request.push_str("Connection: keep-alive\r\n\r\n");

    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("could not send request: {error}"))?;
    if let Some(body) = body {
        write_body(stream, body)?;
    }
    stream
        .flush()
        .map_err(|error| format!("could not flush request: {error}"))?;

    let mut reader = BufReader::new(&mut *stream);
    let (status, headers, http11) = read_head(&mut reader, deadline)?;
    let is_redirect = allow_redirect
        && (300..400).contains(&status)
        && headers
            .iter()
            .any(|(name, value)| name == "location" && !value.trim().is_empty());
    if is_redirect {
        return Ok((
            Response {
                status,
                headers,
                body: Vec::new(),
                url: String::new(),
                bytes_written: 0,
            },
            false,
        ));
    }
    let skip_body = method == "HEAD"
        || (100..200).contains(&status)
        || status == 204
        || status == 205
        || status == 304;
    let (bytes_written, framed) = if skip_body {
        (0, true)
    } else {
        let encoding = response_encoding(&headers)?;
        read_body_encoded(&mut reader, &headers, deadline, target, encoding)?
    };
    let buffer_empty = reader.buffer().is_empty();
    drop(reader);
    if let Target::Writer(writer) = target {
        writer
            .flush()
            .map_err(|error| format!("could not flush response body: {error}"))?;
    }
    let connection_close = header_has_token(&headers, "connection", "close");
    let connection_keep_alive = header_has_token(&headers, "connection", "keep-alive");
    let reusable = !connection_close && (http11 || connection_keep_alive) && framed && buffer_empty;
    Ok((
        Response {
            status,
            headers,
            body: Vec::new(),
            url: String::new(),
            bytes_written,
        },
        reusable,
    ))
}

fn header_has_token(headers: &[(String, String)], name: &str, token: &str) -> bool {
    headers
        .iter()
        .filter(|(key, _)| key == name)
        .flat_map(|(_, value)| value.split(','))
        .any(|part| part.trim().eq_ignore_ascii_case(token))
}

fn write_body(stream: &mut dyn Write, body: &RequestBody) -> Result<(), String> {
    let mut written = 0u64;
    for segment in &body.segments {
        match segment {
            BodySegment::Bytes(data) => {
                stream
                    .write_all(data)
                    .map_err(|error| format!("could not send request body: {error}"))?;
                written += data.len() as u64;
            }
            BodySegment::File { path, len } => {
                let mut file = File::open(path)
                    .map_err(|error| format!("could not open `{}`: {error}", path.display()))?;
                let mut remaining = *len;
                let mut buffer = vec![0u8; 64 * 1024];
                while remaining > 0 {
                    let wanted = remaining.min(buffer.len() as u64) as usize;
                    let read = file
                        .read(&mut buffer[..wanted])
                        .map_err(|error| format!("could not read `{}`: {error}", path.display()))?;
                    if read == 0 {
                        return Err(format!(
                            "`{}` changed while it was being uploaded",
                            path.display()
                        ));
                    }
                    stream
                        .write_all(&buffer[..read])
                        .map_err(|error| format!("could not send request body: {error}"))?;
                    remaining -= read as u64;
                    written += read as u64;
                }
            }
        }
    }
    if written != body.len() {
        return Err("request body length mismatch".to_string());
    }
    Ok(())
}

fn read_head<R: BufRead>(
    reader: &mut R,
    deadline: Instant,
) -> Result<(u16, Vec<(String, String)>, bool), String> {
    loop {
        let status_line = read_line(reader, deadline, MAX_LINE)?;
        let (status, http11) = parse_status(&status_line)?;
        let mut headers = Vec::new();
        let mut total = 0usize;
        loop {
            let line = read_line(reader, deadline, MAX_LINE)?;
            if line.is_empty() {
                break;
            }
            total = total
                .checked_add(line.len() + 2)
                .ok_or_else(|| "response headers are too large".to_string())?;
            if total > MAX_HEADERS {
                return Err("response headers are too large".to_string());
            }
            let (name, value) = line
                .split_once(':')
                .ok_or_else(|| format!("malformed response header: {line}"))?;
            let name = name.trim();
            if name.is_empty()
                || name.bytes().any(|byte| {
                    byte <= b' ' || byte >= 0x7f || byte == b':' || byte == b'\r' || byte == b'\n'
                })
            {
                return Err(format!("malformed response header name: `{name}`"));
            }
            headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
        }
        if (100..200).contains(&status) {
            if status == 101 {
                return Err("server switched protocols unexpectedly".to_string());
            }
            continue;
        }
        return Ok((status, headers, http11));
    }
}

fn parse_status(line: &str) -> Result<(u16, bool), String> {
    let mut parts = line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/") {
        return Err(format!("invalid status line: {line}"));
    }
    let status = parts
        .next()
        .ok_or_else(|| format!("invalid status line: {line}"))?
        .parse::<u16>()
        .map_err(|_| format!("invalid status code: {line}"))?;
    Ok((status, version == "HTTP/1.1"))
}

fn read_body<R: BufRead, W: Write + ?Sized>(
    reader: &mut R,
    headers: &[(String, String)],
    deadline: Instant,
    target: &mut W,
) -> Result<(u64, bool), String> {
    let mut transfer_encodings: Vec<String> = Vec::new();
    for (name, value) in headers {
        if name == "transfer-encoding" {
            for part in value.split(',') {
                let part = part.trim().to_ascii_lowercase();
                if !part.is_empty() {
                    transfer_encodings.push(part);
                }
            }
        }
    }
    if let Some(last) = transfer_encodings.last() {
        if last != "chunked" {
            return Err(format!("unsupported transfer-encoding `{last}`"));
        }
        if transfer_encodings.len() > 1 {
            return Err(format!(
                "unsupported transfer-encoding `{}`",
                transfer_encodings.join(", ")
            ));
        }
        return read_chunked(reader, deadline, target).map(|total| (total, true));
    }
    let mut length: Option<u64> = None;
    for (name, value) in headers {
        if name != "content-length" {
            continue;
        }
        for part in value.split(',') {
            let part = part.trim();
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("invalid content-length `{part}`"));
            }
            let parsed = part
                .parse::<u64>()
                .map_err(|_| format!("invalid content-length `{part}`"))?;
            if let Some(existing) = length {
                if existing != parsed {
                    return Err("conflicting content-length headers".to_string());
                }
            } else {
                length = Some(parsed);
            }
        }
    }
    if let Some(length) = length {
        let mut remaining = length;
        let mut buffer = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        while remaining > 0 {
            if Instant::now() >= deadline {
                return Err("request deadline exceeded".to_string());
            }
            let wanted = remaining.min(buffer.len() as u64) as usize;
            let read = reader
                .read(&mut buffer[..wanted])
                .map_err(|error| format!("could not read response body: {error}"))?;
            if read == 0 {
                return Err("connection closed before the response body completed".to_string());
            }
            consume(target, &buffer[..read])?;
            remaining -= read as u64;
            total += read as u64;
        }
        return Ok((total, true));
    }
    let mut total = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("could not read response body: {error}"))?;
        if read == 0 {
            break;
        }
        consume(target, &buffer[..read])?;
        total += read as u64;
    }
    Ok((total, false))
}

fn read_chunked<R: BufRead, W: Write + ?Sized>(
    reader: &mut R,
    deadline: Instant,
    target: &mut W,
) -> Result<u64, String> {
    let mut total = 0u64;
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let line = read_line(reader, deadline, MAX_LINE)?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        if size_text.is_empty() || !size_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(format!("invalid chunk size: `{line}`"));
        }
        let size = u64::from_str_radix(size_text, 16)
            .map_err(|_| format!("invalid chunk size: `{line}`"))?;
        if size == 0 {
            loop {
                let trailer = read_line(reader, deadline, MAX_LINE)?;
                if trailer.is_empty() {
                    break;
                }
            }
            break;
        }
        let mut remaining = size;
        while remaining > 0 {
            if Instant::now() >= deadline {
                return Err("request deadline exceeded".to_string());
            }
            let wanted = remaining.min(buffer.len() as u64) as usize;
            let read = reader
                .read(&mut buffer[..wanted])
                .map_err(|error| format!("could not read response chunk: {error}"))?;
            if read == 0 {
                return Err("connection closed inside a response chunk".to_string());
            }
            consume(target, &buffer[..read])?;
            remaining -= read as u64;
            total += read as u64;
        }
        let mut crlf = [0u8; 2];
        read_exact_deadline(reader, &mut crlf, deadline)
            .map_err(|error| format!("could not read chunk terminator: {error}"))?;
        if crlf != *b"\r\n" {
            return Err("invalid chunk terminator".to_string());
        }
    }
    Ok(total)
}

fn read_exact_deadline<R: Read>(
    reader: &mut R,
    mut buffer: &mut [u8],
    deadline: Instant,
) -> Result<(), String> {
    while !buffer.is_empty() {
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let read = reader
            .read(buffer)
            .map_err(|error| format!("could not read response: {error}"))?;
        if read == 0 {
            return Err("connection closed before the response completed".to_string());
        }
        let (_, rest) = buffer.split_at_mut(read);
        buffer = rest;
    }
    Ok(())
}

fn consume<W: Write + ?Sized>(target: &mut W, data: &[u8]) -> Result<(), String> {
    target.write_all(data).map_err(|error| {
        let message = error.to_string();
        if message == "response body is too large" {
            message
        } else {
            format!("could not write response body: {message}")
        }
    })
}

fn read_line<R: BufRead>(
    reader: &mut R,
    deadline: Instant,
    limit: usize,
) -> Result<String, String> {
    let mut out = Vec::new();
    loop {
        if Instant::now() >= deadline {
            return Err("request deadline exceeded".to_string());
        }
        let (found, consumed) = {
            let available = reader
                .fill_buf()
                .map_err(|error| format!("could not read response: {error}"))?;
            if available.is_empty() {
                return Err("connection closed before the response completed".to_string());
            }
            if let Some(position) = available.iter().position(|&byte| byte == b'\n') {
                if out.len() + position + 1 > limit {
                    return Err("response line is too long".to_string());
                }
                out.extend_from_slice(&available[..=position]);
                (true, position + 1)
            } else {
                if out.len() + available.len() > limit {
                    return Err("response line is too long".to_string());
                }
                out.extend_from_slice(available);
                (false, available.len())
            }
        };
        reader.consume(consumed);
        if found {
            break;
        }
    }
    while matches!(out.last(), Some(b'\n') | Some(b'\r')) {
        out.pop();
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Normalize a timeout in seconds into a duration accepted by the client.
pub fn timeout_from_seconds(seconds: f64) -> Result<Duration, String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("timeout must be a non-negative finite number".to_string());
    }
    Ok(Duration::from_secs_f64(seconds.clamp(0.001, MAX_TIMEOUT)))
}

/// Convenience helper for CLI tools: GET text with a total timeout.
pub fn get_text(
    url: &str,
    headers: &[(String, String)],
    timeout: Duration,
) -> Result<Response, String> {
    let options = RequestOptions {
        headers: headers.to_vec(),
        timeout,
        ..RequestOptions::default()
    };
    execute_buffered("GET", url, &options, None, None, MAX_BUFFERED_BODY)
}

/// Convenience helper for CLI tools: download a URL to a file with streaming.
pub fn download_to_file(
    url: &str,
    path: &Path,
    headers: &[(String, String)],
    timeout: Duration,
) -> Result<Response, String> {
    let options = RequestOptions {
        headers: headers.to_vec(),
        timeout,
        ..RequestOptions::default()
    };
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    if !parent.as_os_str().is_empty() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    let mut file = File::create(path)
        .map_err(|error| format!("could not create {}: {error}", path.display()))?;
    match execute_to_writer("GET", url, &options, None, None, &mut file) {
        Ok(response) => {
            file.flush()
                .map_err(|error| format!("could not flush {}: {error}", path.display()))?;
            if !(200..300).contains(&response.status) {
                let _ = std::fs::remove_file(path);
                return Err(format!(
                    "HTTP {} while downloading {}",
                    response.status,
                    redact_url(url)
                ));
            }
            Ok(response)
        }
        Err(error) => {
            drop(file);
            let _ = std::fs::remove_file(path);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_proxy_matching_handles_domains_ports_and_wildcards() {
        assert!(no_proxy_matches("*", "example.com", 80));
        assert!(no_proxy_matches(".example.com", "api.example.com", 443));
        assert!(no_proxy_matches("*.example.com", "api.example.com", 443));
        assert!(no_proxy_matches("example.com:8080", "example.com", 8080));
        assert!(!no_proxy_matches("example.com:8080", "example.com", 80));
        assert!(no_proxy_matches("localhost,127.0.0.1", "127.0.0.1", 80));
        assert!(!no_proxy_matches("example.com", "notexample.com", 80));
    }

    #[test]
    fn body_length_tracks_segments() {
        let mut body = RequestBody::default();
        body.push_text("hola");
        body.push_bytes(vec![1, 2, 3]);
        assert_eq!(body.len(), 7);
    }

    #[test]
    fn timeout_validation() {
        assert!(timeout_from_seconds(0.0).is_ok());
        assert!(timeout_from_seconds(0.5).is_ok());
        assert!(timeout_from_seconds(-1.0).is_err());
        assert!(timeout_from_seconds(f64::NAN).is_err());
    }

    #[test]
    fn basic_auth_is_created_and_url_cleared() {
        let url = Url::parse("http://us%20er:p%40ss@example.com/").unwrap();
        assert_eq!(
            url_basic_auth(&url).as_deref(),
            Some("Basic dXMgZXI6cEBzcw==")
        );
    }

    #[test]
    fn proxy_parsing_and_authorization() {
        let proxy = parse_proxy("https://u:p@proxy.local:8443").unwrap();
        assert_eq!(proxy.scheme(), "https");
        let mut options = RequestOptions::default();
        assert_eq!(
            proxy_authorization(&options, &proxy).as_deref(),
            Some("Basic dTpw")
        );
        options
            .headers
            .push(("Proxy-Authorization".into(), "Bearer token".into()));
        assert_eq!(
            proxy_authorization(&options, &proxy).as_deref(),
            Some("Bearer token")
        );
        assert!(parse_proxy("socks5://127.0.0.1:1080").is_err());
    }

    #[test]
    fn redacts_credentials_in_urls() {
        assert_eq!(
            redact_url("https://user:secret@example.com/a?b=1"),
            "https://***@example.com/a?b=1"
        );
        assert_eq!(
            redact_url("http://token@proxy.local:8080/path"),
            "http://***@proxy.local:8080/path"
        );
        assert_eq!(
            redact_url("https://example.com/plain"),
            "https://example.com/plain"
        );
    }

    #[test]
    fn scheme_change_is_cross_origin() {
        let https = Url::parse("https://example.com/a").unwrap();
        let http = Url::parse("http://example.com/a").unwrap();
        assert!(!same_origin(&https, &http));
        assert!(!same_origin(&http, &https));
        assert!(same_origin(
            &https,
            &Url::parse("https://example.com:443/b").unwrap()
        ));
    }

    struct NullStream;

    impl io::Read for NullStream {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }

    impl io::Write for NullStream {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            Ok(buffer.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn pool_has_a_global_cap_and_releases_slots_on_thread_exit() {
        use std::sync::{Arc, Barrier};
        let filled = Arc::new(Barrier::new(6));
        let release = Arc::new(Barrier::new(6));
        let handles: Vec<_> = (0..5)
            .map(|thread| {
                let filled = filled.clone();
                let release = release.clone();
                std::thread::spawn(move || {
                    for index in 0..8 {
                        let key = ConnectionKey {
                            scheme: "http".into(),
                            host: format!("host-{thread}-{index}"),
                            port: 80,
                            proxy: None,
                            ca_cert: None,
                            client_cert: None,
                            client_key: None,
                        };
                        return_pooled(key, Box::new(NullStream));
                    }
                    filled.wait();
                    release.wait();
                })
            })
            .collect();
        filled.wait();
        assert_eq!(POOL_CONNECTIONS.load(Ordering::Acquire), POOL_MAX_GLOBAL);
        release.wait();
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(POOL_CONNECTIONS.load(Ordering::Acquire), 0);
    }
}
