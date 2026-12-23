//! Shared rustls client configuration.
//!
//! The binary uses the pure-Rust RustCrypto provider for TLS, so it does not
//! compile `ring` or OpenSSL. The default root store comes from `webpki-roots`
//! and is built once; requests that supply a custom CA or client certificate
//! build their own configuration.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// A type-erased blocking stream, either plain TCP or TLS.
pub trait ReadWrite: Read + Write + Send {}
impl<T: Read + Write + Send> ReadWrite for T {}

fn root_store() -> RootCertStore {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    roots
}

/// Returns the cached TLS client configuration.
pub fn client_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let provider = Arc::new(rustls_rustcrypto::provider());
            let config = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("rustls always supports its default protocol versions")
                .with_root_certificates(root_store())
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

/// Build a TLS configuration with optional extra trusted roots and client
/// certificate authentication. Both client cert and key must be provided in
/// PEM format when one of them is set.
pub fn client_config_with(
    ca_cert: Option<&Path>,
    client_cert: Option<&Path>,
    client_key: Option<&Path>,
) -> Result<Arc<ClientConfig>, String> {
    if ca_cert.is_none() && client_cert.is_none() && client_key.is_none() {
        return Ok(client_config());
    }
    let mut roots = root_store();
    if let Some(path) = ca_cert {
        let bytes = std::fs::read(path).map_err(|error| {
            format!("could not read CA certificate {}: {error}", path.display())
        })?;
        let mut added = 0usize;
        for cert in CertificateDer::pem_slice_iter(&bytes) {
            let cert = cert.map_err(|error| format!("invalid CA certificate: {error}"))?;
            roots
                .add(cert)
                .map_err(|error| format!("could not add CA certificate: {error}"))?;
            added += 1;
        }
        if added == 0 {
            return Err(format!(
                "{} does not contain any PEM certificates",
                path.display()
            ));
        }
    }
    let provider = Arc::new(rustls_rustcrypto::provider());
    let builder = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("TLS configuration error: {error}"))?
        .with_root_certificates(roots);
    let config = match (client_cert, client_key) {
        (None, None) => builder.with_no_client_auth(),
        (Some(cert_path), Some(key_path)) => {
            let cert_bytes = std::fs::read(cert_path).map_err(|error| {
                format!(
                    "could not read client certificate {}: {error}",
                    cert_path.display()
                )
            })?;
            let certs = CertificateDer::pem_slice_iter(&cert_bytes)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("invalid client certificate: {error}"))?;
            if certs.is_empty() {
                return Err("client certificate file contains no certificates".into());
            }
            let key_bytes = std::fs::read(key_path).map_err(|error| {
                format!("could not read client key {}: {error}", key_path.display())
            })?;
            let key = PrivateKeyDer::from_pem_slice(&key_bytes)
                .map_err(|error| format!("invalid client key: {error}"))?;
            builder
                .with_client_auth_cert(certs, key)
                .map_err(|error| format!("invalid client certificate/key: {error}"))?
        }
        _ => {
            return Err("tls.client_cert and tls.client_key must be provided together".into());
        }
    };
    Ok(Arc::new(config))
}

/// Wraps an arbitrary blocking stream in TLS for `host`, using `config`.
pub fn connect_tls_boxed(
    stream: Box<dyn ReadWrite>,
    host: &str,
    config: Arc<ClientConfig>,
) -> Result<Box<dyn ReadWrite>, String> {
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let server_name = ServerName::try_from(name.to_string())
        .map_err(|_| format!("invalid TLS server name: {host}"))?;
    let connection = ClientConnection::new(config, server_name)
        .map_err(|error| format!("TLS configuration error: {error}"))?;
    Ok(Box::new(StreamOwned::new(connection, stream)))
}

/// Wraps a TCP stream in TLS for `host` using the cached default config.
pub fn connect_tls(
    stream: TcpStream,
    host: &str,
) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let name = host.trim_start_matches('[').trim_end_matches(']');
    let server_name = ServerName::try_from(name.to_string())
        .map_err(|_| format!("invalid TLS server name: {host}"))?;
    let connection = ClientConnection::new(client_config(), server_name)
        .map_err(|error| format!("TLS configuration error: {error}"))?;
    Ok(StreamOwned::new(connection, stream))
}
