//! Shared rustls client configuration.
//!
//! The binary uses the pure-Rust RustCrypto provider for TLS, so it does not
//! compile `ring` or OpenSSL. The root store comes from `webpki-roots`, and
//! the configuration is built once and reused by every TLS connection.

use std::io::{Read, Write};
use std::sync::{Arc, OnceLock};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use std::net::TcpStream;

/// A type-erased blocking stream, either plain TCP or TLS.
pub trait ReadWrite: Read + Write + Send {}
impl<T: Read + Write + Send> ReadWrite for T {}

/// Returns the cached TLS client configuration.
pub fn client_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            let provider = Arc::new(rustls_rustcrypto::provider());
            let config = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("rustls always supports its default protocol versions")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

/// Wraps a TCP stream in TLS for `host`.
pub fn connect_tls(
    stream: TcpStream,
    host: &str,
) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|_| format!("invalid TLS server name: {host}"))?;
    let connection = ClientConnection::new(client_config(), server_name)
        .map_err(|error| format!("TLS configuration error: {error}"))?;
    Ok(StreamOwned::new(connection, stream))
}
