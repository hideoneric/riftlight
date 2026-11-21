//! League Client WebSocket events (WAMP 1.0 over `wss://127.0.0.1:<port>/`).
//!
//! After connecting we send `[5, "OnJsonApiEvent"]` (WAMP SUBSCRIBE) and the
//! client then pushes `[8, "OnJsonApiEvent", {uri, eventType, data}]`
//! (WAMP EVENT) for every REST resource change.

use std::borrow::Borrow;
use std::sync::Arc;

use futures::{SinkExt, Stream, StreamExt};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::WebPkiSupportedAlgorithms;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{Connector, connect_async_tls_with_config};

use crate::client::{LCU_HOST, basic_auth_value};
use crate::discovery::Credentials;
use crate::error::{LcuError, Result};

/// WAMP opcode for SUBSCRIBE.
const WAMP_SUBSCRIBE: u64 = 5;
/// WAMP opcode for EVENT.
const WAMP_EVENT: u64 = 8;
/// Topic carrying every LCU REST resource change.
const TOPIC: &str = "OnJsonApiEvent";

/// What happened to the resource at [`LcuEvent::uri`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKind {
    Create,
    Update,
    Delete,
}

impl EventKind {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "Create" => Some(Self::Create),
            "Update" => Some(Self::Update),
            "Delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// One resource change pushed by the client.
#[derive(Debug, Clone, PartialEq)]
pub struct LcuEvent {
    /// REST path of the changed resource, e.g. `/lol-gameflow/v1/gameflow-phase`.
    pub uri: String,
    pub kind: EventKind,
    /// New value of the resource (`null` for most deletes).
    pub data: Value,
}

impl LcuEvent {
    /// Decodes [`Self::data`] into a model type.
    pub fn data_as<T: DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        T::deserialize(&self.data)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventPayload {
    uri: String,
    event_type: String,
    #[serde(default)]
    data: Value,
}

/// Parses one WebSocket text frame. Returns `None` for anything other than
/// an `OnJsonApiEvent` EVENT message (empty frames, other opcodes, bad JSON).
pub fn parse_wamp_message(text: &str) -> Option<LcuEvent> {
    if text.trim().is_empty() {
        return None;
    }
    let (opcode, topic, payload): (u64, String, EventPayload) = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            tracing::trace!(error = %e, "ignoring non-event WAMP message");
            return None;
        }
    };
    if opcode != WAMP_EVENT || topic != TOPIC {
        return None;
    }
    let Some(kind) = EventKind::parse(&payload.event_type) else {
        tracing::debug!(
            event_type = payload.event_type,
            uri = payload.uri,
            "unknown LCU event type"
        );
        return None;
    };
    Some(LcuEvent {
        uri: payload.uri,
        kind,
        data: payload.data,
    })
}

/// Text of the WAMP SUBSCRIBE message we send after connecting.
pub fn subscribe_message() -> String {
    serde_json::json!([WAMP_SUBSCRIBE, TOPIC]).to_string()
}

/// WebSocket connection to the League Client.
pub struct LcuEvents;

impl LcuEvents {
    /// Connects to `wss://127.0.0.1:<port>/`, subscribes to
    /// `OnJsonApiEvent` and returns the event stream.
    ///
    /// Accepts `Credentials` or `&Credentials`. The stream ends when the
    /// client closes the socket or the connection fails; reconnecting is up
    /// to the caller.
    pub async fn connect(
        creds: impl Borrow<Credentials>,
    ) -> Result<impl Stream<Item = LcuEvent> + Send + Unpin + 'static> {
        let creds = creds.borrow();
        let url = format!("wss://{LCU_HOST}:{}/", creds.port);
        let mut request = url
            .into_client_request()
            .map_err(|e| LcuError::WebSocket(Box::new(e)))?;
        let mut auth = HeaderValue::from_str(&basic_auth_value(&creds.token))
            .map_err(|e| LcuError::Setup(format!("invalid token: {e}")))?;
        auth.set_sensitive(true);
        request.headers_mut().insert("Authorization", auth);

        let connector = Connector::Rustls(Arc::new(tls_config()?));
        let (mut ws, _response) =
            connect_async_tls_with_config(request, None, true, Some(connector))
                .await
                .map_err(|e| LcuError::WebSocket(Box::new(e)))?;
        ws.send(Message::text(subscribe_message()))
            .await
            .map_err(|e| LcuError::WebSocket(Box::new(e)))?;
        tracing::debug!(port = creds.port, "subscribed to LCU events");

        let stream = futures::stream::unfold(ws, |mut ws| async move {
            loop {
                match ws.next().await? {
                    Ok(Message::Text(text)) => {
                        if let Some(event) = parse_wamp_message(text.as_str()) {
                            return Some((event, ws));
                        }
                    }
                    Ok(Message::Close(frame)) => {
                        tracing::debug!(?frame, "LCU WebSocket closed");
                        return None;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        tracing::debug!(error = %e, "LCU WebSocket error");
                        return None;
                    }
                }
            }
        });
        Ok(Box::pin(stream))
    }
}

/// rustls config that accepts any server certificate. Only used for the
/// fixed `127.0.0.1` URL above, where the client serves a Riot-signed cert.
/// Handshake signatures are still checked, so the server must hold the key
/// for the certificate it presents.
fn tls_config() -> Result<rustls::ClientConfig> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Arc::new(AcceptAnyCert {
        algorithms: provider.signature_verification_algorithms,
    });
    let config = rustls::ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(|e| LcuError::Setup(format!("TLS config: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(config)
}

#[derive(Debug)]
struct AcceptAnyCert {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for AcceptAnyCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscribe_text() {
        assert_eq!(subscribe_message(), r#"[5,"OnJsonApiEvent"]"#);
    }

    #[test]
    fn tls_config_builds() {
        assert!(tls_config().is_ok());
    }
}
