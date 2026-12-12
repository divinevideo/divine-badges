//! NIP-98 HTTP auth for quest requests. The signer is the account.

use base64::engine::{general_purpose, DecodePaddingMode};
use base64::{alphabet, Engine};
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::nostr::SignedNostrEvent;

pub const HTTP_AUTH_KIND: u16 = 27235;
pub const MAX_CLOCK_SKEW_SECONDS: u64 = 60;
const AUTH_BASE64: general_purpose::GeneralPurpose = general_purpose::GeneralPurpose::new(
    &alphabet::STANDARD,
    general_purpose::PAD.with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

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
    verify_nip98_header(header, method, url, now)?.verify_payload(body)
}

pub(crate) struct VerifiedNip98 {
    pubkey: String,
    payload: Option<String>,
    requires_payload: bool,
}

impl VerifiedNip98 {
    pub(crate) fn verify_payload(self, body: &[u8]) -> Result<String, Nip98Error> {
        if self.requires_payload || !body.is_empty() || self.payload.is_some() {
            let expected = hex::encode(Sha256::digest(body));
            if self.payload.as_deref() != Some(expected.as_str()) {
                return Err(Nip98Error::PayloadMismatch);
            }
        }
        Ok(self.pubkey)
    }
}

pub(crate) fn verify_nip98_header(
    header: Option<&str>,
    method: &str,
    url: &str,
    now: DateTime<Utc>,
) -> Result<VerifiedNip98, Nip98Error> {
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
    if now.timestamp().abs_diff(event.created_at) > MAX_CLOCK_SKEW_SECONDS {
        return Err(Nip98Error::Stale);
    }
    let id = event.verified_id().ok_or(Nip98Error::BadEventId)?;
    if !event.verifies_signature(&id) {
        return Err(Nip98Error::BadSignature);
    }
    if tag(&event, "u") != Some(url) {
        return Err(Nip98Error::UrlMismatch);
    }
    if tag(&event, "method") != Some(method) {
        return Err(Nip98Error::MethodMismatch);
    }
    let payload = tag(&event, "payload").map(str::to_owned);
    Ok(VerifiedNip98 {
        pubkey: event.pubkey,
        payload,
        requires_payload: matches!(method, "POST" | "PUT"),
    })
}

fn decode(header: &str) -> Result<SignedNostrEvent, Nip98Error> {
    let encoded = header.strip_prefix("Nostr ").ok_or(Nip98Error::Malformed)?;
    let json = AUTH_BASE64
        .decode(encoded.trim())
        .map_err(|_| Nip98Error::Malformed)?;
    serde_json::from_slice(&json).map_err(|_| Nip98Error::Malformed)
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
