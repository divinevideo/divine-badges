use chrono::Utc;
use k256::schnorr::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::schnorr::{Signature, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::awards::AwardDefinition;
use crate::config::valid_hex_pubkey;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsignedNostrEvent {
    pub kind: u16,
    pub content: String,
    pub tags: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionPublishResult {
    pub definition_event_id: String,
    pub definition_coordinate: String,
}

pub trait NostrSigner {
    fn public_key(&self) -> String;
    fn sign(&self, event: &UnsignedNostrEvent) -> Result<SignedNostrEvent, String>;
}

pub trait RelayPublisher {
    fn publish(&self, event: &SignedNostrEvent) -> Result<String, String>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedNostrEvent {
    pub id: String,
    pub pubkey: String,
    pub created_at: i64,
    pub kind: u16,
    pub content: String,
    pub tags: Vec<Vec<String>>,
    pub sig: String,
}

impl SignedNostrEvent {
    pub(crate) fn verified_id(&self) -> Option<[u8; 32]> {
        let id = event_id(
            &self.pubkey,
            self.created_at,
            self.kind,
            &self.tags,
            &self.content,
        )
        .ok()?;
        (hex::encode(id) == self.id).then_some(id)
    }

    pub(crate) fn verifies_signature(&self, id: &[u8; 32]) -> bool {
        let Ok(pubkey) = hex::decode(&self.pubkey) else {
            return false;
        };
        let Ok(key) = VerifyingKey::from_bytes(&pubkey) else {
            return false;
        };
        let Ok(sig) = hex::decode(&self.sig) else {
            return false;
        };
        let Ok(sig) = Signature::try_from(sig.as_slice()) else {
            return false;
        };
        key.verify_prehash(id, &sig).is_ok()
    }
}

fn event_id(
    pubkey: &str,
    created_at: i64,
    kind: u16,
    tags: &[Vec<String>],
    content: &str,
) -> Result<[u8; 32], serde_json::Error> {
    let serialized = serde_json::to_vec(&serde_json::json!([
        0, pubkey, created_at, kind, tags, content
    ]))?;
    Ok(Sha256::digest(serialized).into())
}

pub fn build_badge_award_tags(
    badge_coordinate: &str,
    winner_pubkey: &str,
    period_key: &str,
) -> Vec<Vec<String>> {
    vec![
        vec!["a".into(), badge_coordinate.into()],
        vec!["p".into(), winner_pubkey.into()],
        vec!["period".into(), period_key.into()],
    ]
}

/// Builds NIP-58 `kind:8` award tags for one or more recipients, preserving
/// first-seen order while deduplicating pubkeys.
pub fn build_multi_badge_award_tags(
    badge_coordinate: &str,
    winner_pubkeys: &[&str],
    period_key: &str,
) -> Result<Vec<Vec<String>>, String> {
    if badge_coordinate.trim().is_empty() {
        return Err("badge_coordinate must not be empty".into());
    }
    if period_key.trim().is_empty() {
        return Err("period_key must not be empty".into());
    }

    let mut seen = std::collections::HashSet::new();
    let mut recipients = Vec::new();
    for raw in winner_pubkeys {
        let pubkey = raw.trim();
        if pubkey.is_empty() {
            continue;
        }
        if seen.insert(pubkey) {
            recipients.push(pubkey);
        }
    }

    if recipients.is_empty() {
        return Err("winner_pubkeys must contain at least one non-empty pubkey".into());
    }

    let mut tags = Vec::with_capacity(recipients.len() + 2);
    tags.push(vec!["a".into(), badge_coordinate.into()]);
    for pubkey in recipients {
        tags.push(vec!["p".into(), pubkey.into()]);
    }
    tags.push(vec!["period".into(), period_key.into()]);
    Ok(tags)
}

pub fn build_badge_definition_event(
    award: &AwardDefinition,
    image_url: &str,
    thumb_url: &str,
) -> UnsignedNostrEvent {
    build_badge_definition_event_with_series(award, image_url, thumb_url, None)
}

pub fn build_badge_definition_event_with_series(
    award: &AwardDefinition,
    image_url: &str,
    thumb_url: &str,
    series_target: Option<(&str, &str)>,
) -> UnsignedNostrEvent {
    let mut tags = vec![
        vec!["d".into(), award.d_tag.into()],
        vec!["name".into(), award.badge_name.into()],
        vec!["description".into(), award.description.into()],
        vec!["image".into(), image_url.into()],
        vec!["thumb".into(), thumb_url.into()],
    ];
    if let Some((curator_pubkey, relay_url)) = series_target {
        if let Some(curator) = valid_hex_pubkey(curator_pubkey) {
            tags.push(vec![
                "a".into(),
                format!("30005:{curator}:{}", award.d_tag),
                relay_url.into(),
                "series".into(),
            ]);
        }
    }
    UnsignedNostrEvent {
        kind: 30009,
        content: String::new(),
        tags,
    }
}

pub fn build_badge_award_event(
    badge_coordinate: &str,
    winner_pubkey: &str,
    period_key: &str,
) -> UnsignedNostrEvent {
    UnsignedNostrEvent {
        kind: 8,
        content: String::new(),
        tags: build_badge_award_tags(badge_coordinate, winner_pubkey, period_key),
    }
}

/// Builds an unsigned NIP-58 `kind:8` badge award event targeting one or more
/// recipients in first-seen order without duplicate `p` tags.
pub fn build_multi_badge_award_event(
    badge_coordinate: &str,
    winner_pubkeys: &[&str],
    period_key: &str,
) -> Result<UnsignedNostrEvent, String> {
    Ok(UnsignedNostrEvent {
        kind: 8,
        content: String::new(),
        tags: build_multi_badge_award_tags(badge_coordinate, winner_pubkeys, period_key)?,
    })
}

pub fn build_auth_event(challenge: &str, relay_url: &str) -> UnsignedNostrEvent {
    UnsignedNostrEvent {
        kind: 22242,
        content: String::new(),
        tags: vec![
            vec!["relay".into(), relay_url.into()],
            vec!["challenge".into(), challenge.into()],
        ],
    }
}

#[derive(Clone)]
pub struct CrateNostrSigner {
    signing_key: SigningKey,
}

impl CrateNostrSigner {
    pub fn from_nsec(nsec: &str) -> Result<Self, String> {
        let (hrp, data) = bech32::decode(nsec).map_err(|err| err.to_string())?;
        if hrp.to_string() != "nsec" {
            return Err(format!("expected nsec bech32 key, got {hrp}"));
        }
        if data.len() != 32 {
            return Err("nsec payload must be 32 bytes".into());
        }

        let signing_key = SigningKey::from_bytes(&data).map_err(|err| err.to_string())?;
        Ok(Self { signing_key })
    }
}

impl NostrSigner for CrateNostrSigner {
    fn public_key(&self) -> String {
        hex::encode(self.signing_key.verifying_key().to_bytes())
    }

    fn sign(&self, event: &UnsignedNostrEvent) -> Result<SignedNostrEvent, String> {
        let created_at = unix_timestamp();
        let pubkey = self.public_key();
        let id_bytes = event_id(&pubkey, created_at, event.kind, &event.tags, &event.content)
            .map_err(|err| err.to_string())?;
        let signature = self
            .signing_key
            .sign_prehash(&id_bytes)
            .map_err(|err| err.to_string())?;
        let id = hex::encode(id_bytes);
        let sig = hex::encode(signature.to_bytes());

        Ok(SignedNostrEvent {
            id,
            pubkey,
            created_at,
            kind: event.kind,
            content: event.content.clone(),
            tags: event.tags.clone(),
            sig,
        })
    }
}

fn unix_timestamp() -> i64 {
    Utc::now().timestamp()
}
