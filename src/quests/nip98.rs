//! NIP-98 HTTP auth for quest requests. The signer is the account.

use base64::Engine;
use chrono::{DateTime, Utc};
use k256::schnorr::signature::hazmat::PrehashVerifier;
use k256::schnorr::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::nostr::SignedNostrEvent;

pub const HTTP_AUTH_KIND: u16 = 27235;
pub const MAX_CLOCK_SKEW_SECONDS: i64 = 60;

/// Every variant answers `401 unauthorized`; the variant is for logs and tests.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Nip98Error {
    #[error("missing Authorization header")]
    MissingHeader,
    #[error("malformed NIP-98 header")]
    Malformed,
    #[error("auth event is not kind 27235")]
    WrongKind,
    #[error("auth event id does not match its content")]
    BadEventId,
    #[error("auth event signature is invalid")]
    BadSignature,
    #[error("auth event is outside the allowed clock skew")]
    Stale,
    #[error("auth event u tag does not match the request URL")]
    UrlMismatch,
    #[error("auth event method tag does not match the request method")]
    MethodMismatch,
    #[error("auth event payload tag does not match the request body")]
    PayloadMismatch,
}

/// Verify a `Authorization: Nostr <base64>` header and return the signer's
/// hex pubkey.
///
/// `url` must be the full public request URL, compared exactly. POST and PUT
/// requests, and any request with a body, must carry a `payload` tag holding
/// the SHA-256 hex digest of `body`.
pub fn verify_nip98(
    header: Option<&str>,
    method: &str,
    url: &str,
    body: &[u8],
    now: DateTime<Utc>,
) -> Result<String, Nip98Error> {
    let event = decode(header.ok_or(Nip98Error::MissingHeader)?)?;
    // The pubkey is the account id, so only one spelling of a key is accepted.
    if !is_lower_hex(&event.pubkey, 64)
        || !is_lower_hex(&event.id, 64)
        || !is_lower_hex(&event.sig, 128)
    {
        return Err(Nip98Error::Malformed);
    }
    if event.kind != HTTP_AUTH_KIND {
        return Err(Nip98Error::WrongKind);
    }
    let id = verify_id(&event)?;
    verify_signature(&event, &id)?;
    if (now.timestamp() - event.created_at).abs() > MAX_CLOCK_SKEW_SECONDS {
        return Err(Nip98Error::Stale);
    }
    if tag(&event, "u") != Some(url) {
        return Err(Nip98Error::UrlMismatch);
    }
    if tag(&event, "method") != Some(method) {
        return Err(Nip98Error::MethodMismatch);
    }
    if method == "POST" || method == "PUT" || !body.is_empty() {
        let expected = hex::encode(Sha256::digest(body));
        if tag(&event, "payload") != Some(expected.as_str()) {
            return Err(Nip98Error::PayloadMismatch);
        }
    }
    Ok(event.pubkey)
}

fn decode(header: &str) -> Result<SignedNostrEvent, Nip98Error> {
    let encoded = header.strip_prefix("Nostr ").ok_or(Nip98Error::Malformed)?;
    let json = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| Nip98Error::Malformed)?;
    serde_json::from_slice(&json).map_err(|_| Nip98Error::Malformed)
}

fn verify_id(event: &SignedNostrEvent) -> Result<[u8; 32], Nip98Error> {
    let serialized = serde_json::to_string(&serde_json::json!([
        0,
        event.pubkey,
        event.created_at,
        event.kind,
        event.tags,
        event.content
    ]))
    .map_err(|_| Nip98Error::Malformed)?;
    let id: [u8; 32] = Sha256::digest(serialized.as_bytes()).into();
    if hex::encode(id) != event.id {
        return Err(Nip98Error::BadEventId);
    }
    Ok(id)
}

fn verify_signature(event: &SignedNostrEvent, id: &[u8; 32]) -> Result<(), Nip98Error> {
    let pubkey = hex::decode(&event.pubkey).map_err(|_| Nip98Error::BadSignature)?;
    let key = VerifyingKey::from_bytes(&pubkey).map_err(|_| Nip98Error::BadSignature)?;
    let sig = hex::decode(&event.sig).map_err(|_| Nip98Error::BadSignature)?;
    let sig = Signature::try_from(sig.as_slice()).map_err(|_| Nip98Error::BadSignature)?;
    key.verify_prehash(id, &sig)
        .map_err(|_| Nip98Error::BadSignature)
}

fn is_lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn tag<'a>(event: &'a SignedNostrEvent, name: &str) -> Option<&'a str> {
    event
        .tags
        .iter()
        .find(|tag| tag.first().map(String::as_str) == Some(name))
        .and_then(|tag| tag.get(1))
        .map(String::as_str)
}
