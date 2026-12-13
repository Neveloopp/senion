//! Native WebSocket client (RFC 6455).
//!
//! Connections are opened with `ws.connect`, which returns a positive integer
//! handle. The socket is kept in a thread-local registry so the rest of the
//! standard library can stay free of opaque value types. `wss://` uses the
//! same `rustls` configuration as `fetch`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use tungstenite::error::{Error as WsError, ProtocolError};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, Message, WebSocket, WebSocketConfig};
use url::Url;

use crate::builtins::helpers::{arity, namespace};
use crate::builtins::Globals;
use crate::diag::{RuntimeError, VResult};
use crate::tls::{self, ReadWrite};
use crate::value::Value;
use crate::vm::Vm;

type WsSocket = WebSocket<Box<dyn ReadWrite>>;

/// Upper bound for a timeout, in seconds, to keep `Duration` construction safe.
const MAX_TIMEOUT: f64 = 86_400.0;

thread_local! {
    static SOCKETS: RefCell<HashMap<u64, WsSocket>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(1) };
}

pub fn install(env: &mut Globals) {
    env.insert(
        "ws".to_string(),
        namespace(&[
            ("connect", b_connect),
            ("send", b_send),
            ("send_bytes", b_send_bytes),
            ("recv", b_recv),
            ("ping", b_ping),
            ("close", b_close),
            ("is_open", b_is_open),
        ]),
    );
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

fn handle_arg(value: &Value, function: &str) -> VResult<u64> {
    match value {
        Value::Int(id) if *id > 0 => Ok(*id as u64),
        other => Err(RuntimeError::new(format!(
            "{function}: argument 1 must be a WebSocket handle, not {}",
            other.type_name()
        ))),
    }
}

fn timeout_from(value: Option<&Value>, function: &str) -> VResult<Duration> {
    match value {
        None | Some(Value::Nil) => Ok(Duration::from_secs(30)),
        Some(Value::Int(seconds)) if *seconds >= 0 => Ok(Duration::from_secs_f64(
            (*seconds as f64).clamp(0.001, MAX_TIMEOUT),
        )),
        Some(Value::Float(seconds)) if *seconds >= 0.0 => {
            Ok(Duration::from_secs_f64(seconds.clamp(0.001, MAX_TIMEOUT)))
        }
        Some(other) => Err(RuntimeError::new(format!(
            "{function}: timeout must be a non-negative number, not {}",
            other.type_name()
        ))),
    }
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

fn b_connect(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "ws.connect")?;
    let url_text = text_arg(args, 0, "ws.connect")?;
    let timeout = timeout_from(args.get(1), "ws.connect")?;
    let url = Url::parse(&url_text).map_err(|error| {
        RuntimeError::new(format!("ws.connect: invalid URL `{url_text}`: {error}"))
    })?;
    let secure = match url.scheme() {
        "ws" => false,
        "wss" => true,
        other => {
            return Err(RuntimeError::new(format!(
                "ws.connect: unsupported URL scheme `{other}`"
            )))
        }
    };
    let host = url
        .host_str()
        .ok_or_else(|| RuntimeError::new(format!("ws.connect: URL `{url_text}` has no host")))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| RuntimeError::new(format!("ws.connect: URL `{url_text}` has no port")))?;
    let addresses =
        resolve(host, port).map_err(|error| RuntimeError::new(format!("ws.connect: {error}")))?;
    let mut tcp = None;
    let mut last_error = String::new();
    for address in &addresses {
        match TcpStream::connect_timeout(address, timeout) {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(error) => last_error = error.to_string(),
        }
    }
    let tcp = tcp.ok_or_else(|| {
        RuntimeError::new(format!(
            "ws.connect: could not connect to {host}:{port}: {last_error}"
        ))
    })?;
    tcp.set_read_timeout(Some(timeout)).map_err(|error| {
        RuntimeError::new(format!("ws.connect: could not set read timeout: {error}"))
    })?;
    tcp.set_write_timeout(Some(timeout)).map_err(|error| {
        RuntimeError::new(format!("ws.connect: could not set write timeout: {error}"))
    })?;
    let _ = tcp.set_nodelay(true);

    let stream: Box<dyn ReadWrite> = if secure {
        Box::new(
            tls::connect_tls(tcp, host)
                .map_err(|error| RuntimeError::new(format!("ws.connect: {error}")))?,
        )
    } else {
        Box::new(tcp)
    };
    let (socket, _response) = tungstenite::client::client_with_config(
        url_text.as_str(),
        stream,
        Some(WebSocketConfig::default()),
    )
    .map_err(|error| RuntimeError::new(format!("ws.connect: handshake failed: {error}")))?;

    let id = NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    SOCKETS.with(|sockets| sockets.borrow_mut().insert(id, socket));
    Ok(Value::Int(id as i64))
}

fn b_send(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "ws.send")?;
    let id = handle_arg(&args[0], "ws.send")?;
    let text = text_arg(args, 1, "ws.send")?;
    with_socket(id, "ws.send", |socket| {
        socket
            .send(Message::text(text))
            .map_err(|error| RuntimeError::new(format!("ws.send: {error}")))
    })?;
    Ok(Value::Nil)
}

fn b_send_bytes(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 2, 2, "ws.send_bytes")?;
    let id = handle_arg(&args[0], "ws.send_bytes")?;
    let data = match &args[1] {
        Value::Bytes(data) => data.to_vec(),
        Value::Text(text) => text.as_bytes().to_vec(),
        other => {
            return Err(RuntimeError::new(format!(
                "ws.send_bytes: argument 2 must be bytes or text, not {}",
                other.type_name()
            )))
        }
    };
    with_socket(id, "ws.send_bytes", |socket| {
        socket
            .send(Message::binary(data))
            .map_err(|error| RuntimeError::new(format!("ws.send_bytes: {error}")))
    })?;
    Ok(Value::Nil)
}

fn b_ping(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "ws.ping")?;
    let id = handle_arg(&args[0], "ws.ping")?;
    let payload = match args.get(1) {
        Some(Value::Bytes(data)) => data.to_vec(),
        Some(Value::Text(text)) => text.as_bytes().to_vec(),
        Some(Value::Nil) | None => Vec::new(),
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "ws.ping: argument 2 must be bytes or text, not {}",
                other.type_name()
            )))
        }
    };
    if payload.len() > 125 {
        return Err(RuntimeError::new(
            "ws.ping: the payload must be at most 125 bytes",
        ));
    }
    with_socket(id, "ws.ping", |socket| {
        socket
            .send(Message::Ping(payload.into()))
            .map_err(|error| RuntimeError::new(format!("ws.ping: {error}")))
    })?;
    Ok(Value::Nil)
}

fn b_close(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 3, "ws.close")?;
    let id = handle_arg(&args[0], "ws.close")?;
    let frame = match args.get(1) {
        None | Some(Value::Nil) => None,
        Some(Value::Int(code)) => {
            let reason = match args.get(2) {
                Some(Value::Text(text)) => text.to_string(),
                Some(Value::Nil) | None => String::new(),
                Some(other) => {
                    return Err(RuntimeError::new(format!(
                        "ws.close: reason must be text, not {}",
                        other.type_name()
                    )))
                }
            };
            Some(CloseFrame {
                code: CloseCode::from(*code as u16),
                reason: reason.into(),
            })
        }
        Some(other) => {
            return Err(RuntimeError::new(format!(
                "ws.close: code must be an integer, not {}",
                other.type_name()
            )))
        }
    };
    SOCKETS.with(|sockets| -> VResult<()> {
        let mut sockets = sockets.borrow_mut();
        if let Some(mut socket) = sockets.remove(&id) {
            let _ = socket.close(frame);
        }
        Ok(())
    })?;
    Ok(Value::Nil)
}

fn b_is_open(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 1, "ws.is_open")?;
    let id = handle_arg(&args[0], "ws.is_open")?;
    let open = SOCKETS.with(|sockets| {
        sockets
            .borrow()
            .get(&id)
            .map(WebSocket::can_write)
            .unwrap_or(false)
    });
    Ok(Value::Bool(open))
}

fn b_recv(_vm: &mut Vm, args: &[Value]) -> VResult<Value> {
    arity(args, 1, 2, "ws.recv")?;
    let id = handle_arg(&args[0], "ws.recv")?;
    let result = SOCKETS.with(|sockets| -> VResult<Option<Value>> {
        let mut sockets = sockets.borrow_mut();
        let Some(socket) = sockets.get_mut(&id) else {
            return Ok(None);
        };
        match socket.read() {
            Ok(Message::Text(text)) => Ok(Some(message_map(
                "text",
                Some(text.to_string()),
                None,
                None,
            ))),
            Ok(Message::Binary(data)) => {
                Ok(Some(message_map("binary", None, Some(data.to_vec()), None)))
            }
            Ok(Message::Ping(data)) => {
                Ok(Some(message_map("ping", None, Some(data.to_vec()), None)))
            }
            Ok(Message::Pong(data)) => {
                Ok(Some(message_map("pong", None, Some(data.to_vec()), None)))
            }
            Ok(Message::Close(frame)) => {
                sockets.remove(&id);
                let (code, reason) = match frame {
                    Some(frame) => (Some(frame.code.into()), Some(frame.reason.to_string())),
                    None => (None, None),
                };
                Ok(Some(message_map("close", reason, None, code)))
            }
            Ok(Message::Frame(_)) => Ok(None),
            Err(WsError::ConnectionClosed) | Err(WsError::AlreadyClosed) => {
                sockets.remove(&id);
                Ok(Some(message_map("close", None, None, None)))
            }
            Err(WsError::Protocol(ProtocolError::ResetWithoutClosingHandshake)) => {
                sockets.remove(&id);
                Ok(Some(message_map("close", None, None, None)))
            }
            Err(WsError::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(RuntimeError::new(format!("ws.recv: {error}"))),
        }
    })?;
    Ok(result.unwrap_or(Value::Nil))
}

fn message_map(
    kind: &str,
    text: Option<String>,
    bytes: Option<Vec<u8>>,
    code: Option<u16>,
) -> Value {
    let mut fields = vec![("type".to_string(), Value::text(kind.to_string()))];
    if let Some(text) = text {
        fields.push(("text".to_string(), Value::text(text)));
    }
    if let Some(bytes) = bytes {
        fields.push(("bytes".to_string(), Value::bytes(bytes)));
    }
    if let Some(code) = code {
        fields.push(("code".to_string(), Value::Int(code as i64)));
    }
    Value::map_from(fields)
}

fn with_socket<F>(id: u64, function: &str, action: F) -> VResult<()>
where
    F: FnOnce(&mut WsSocket) -> VResult<()>,
{
    SOCKETS.with(|sockets| {
        let mut sockets = sockets.borrow_mut();
        let socket = sockets
            .get_mut(&id)
            .ok_or_else(|| RuntimeError::new(format!("{function}: unknown connection {id}")))?;
        action(socket)
    })
}
