//! The HTTP client for calls the panel makes to other services (payment gateways,
//! identity providers): rustls with ring and the Mozilla roots, so it works the same in
//! a container without a system certificate store.

use std::sync::Arc;
use std::time::Duration;

/// The rustls crypto provider for every outgoing connection.
///
/// rustls 0.23.48 deprecated the ring provider because it has no post-quantum key
/// exchange. aws-lc-rs has it but needs a C/CMake build (painful for the aarch64 cross
/// build); for short client connections to SMTP servers and Telegram, ring is enough.
#[allow(deprecated)]
pub fn crypto_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub fn outbound() -> reqwest::Client {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(crypto_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .user_agent(concat!("thorn-panel/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("reqwest client with a preconfigured rustls backend")
}
