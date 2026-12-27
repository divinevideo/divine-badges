use base64::Engine;
use bech32::{Bech32, Hrp};
use chrono::{DateTime, TimeZone, Utc};
use divine_badges::nostr::{CrateNostrSigner, NostrSigner, SignedNostrEvent, UnsignedNostrEvent};
use divine_badges::quests::nip98::{verify_nip98, Nip98Error};
use sha2::{Digest, Sha256};

const URL: &str = "https://badges.divine.video/v1/quests/thirty-days/progress?tz=Europe%2FLondon";
const REPORT_URL: &str = "https://badges.divine.video/v1/quests/thirty-days/reports";
const BODY: &[u8] = br#"{"questId":"send_message","day":11}"#;

fn signer() -> CrateNostrSigner {
    let nsec = bech32::encode::<Bech32>(Hrp::parse("nsec").unwrap(), &[7u8; 32]).unwrap();
    CrateNostrSigner::from_nsec(&nsec).unwrap()
}

fn sign(kind: u16, tags: Vec<Vec<String>>) -> SignedNostrEvent {
    signer()
        .sign(&UnsignedNostrEvent {
            kind,
            content: String::new(),
            tags,
        })
        .unwrap()
}

fn tags(url: &str, method: &str, payload: Option<&[u8]>) -> Vec<Vec<String>> {
    let mut tags = vec![
        vec!["u".to_string(), url.to_string()],
        vec!["method".to_string(), method.to_string()],
    ];
    if let Some(body) = payload {
        tags.push(vec!["payload".into(), hex::encode(Sha256::digest(body))]);
    }
    tags
}

fn header(event: &SignedNostrEvent) -> String {
    let json = serde_json::to_vec(event).unwrap();
    format!(
        "Nostr {}",
        base64::engine::general_purpose::STANDARD.encode(json)
    )
}

fn at(event: &SignedNostrEvent, offset: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(event.created_at + offset, 0).unwrap()
}

#[test]
fn accepts_valid_get() {
    let event = sign(27235, tags(URL, "GET", None));
    let result = verify_nip98(Some(&header(&event)), "GET", URL, b"", at(&event, 5));
    assert_eq!(result, Ok(signer().public_key()));
}

#[test]
fn accepts_unpadded_standard_base64() {
    for url in [URL.to_string(), format!("{URL}&a=1"), format!("{URL}&a=12")] {
        let event = sign(27235, tags(&url, "GET", None));
        let padded = header(&event);
        let unpadded = padded.trim_end_matches('=');
        if unpadded != padded {
            let result = verify_nip98(Some(unpadded), "GET", &url, b"", at(&event, 0));
            assert_eq!(result, Ok(signer().public_key()));
            return;
        }
    }
    panic!("expected at least one base64 encoding to require padding");
}

#[test]
fn accepts_post_with_matching_payload_hash() {
    let event = sign(27235, tags(REPORT_URL, "POST", Some(BODY)));
    let result = verify_nip98(
        Some(&header(&event)),
        "POST",
        REPORT_URL,
        BODY,
        at(&event, -5),
    );
    assert_eq!(result, Ok(signer().public_key()));
}

#[test]
fn rejects_missing_header() {
    let result = verify_nip98(None, "GET", URL, b"", Utc::now());
    assert_eq!(result, Err(Nip98Error::MissingHeader));
}

#[test]
fn rejects_malformed_header() {
    for value in ["Bearer abc", "Nostr !!!", "Nostr aGVsbG8="] {
        let result = verify_nip98(Some(value), "GET", URL, b"", Utc::now());
        assert_eq!(result, Err(Nip98Error::Malformed), "{value}");
    }
}

#[test]
fn rejects_wrong_kind() {
    let event = sign(1, tags(URL, "GET", None));
    let result = verify_nip98(Some(&header(&event)), "GET", URL, b"", at(&event, 0));
    assert_eq!(result, Err(Nip98Error::WrongKind));
}

#[test]
fn rejects_bad_signature() {
    let mut event = sign(27235, tags(URL, "GET", None));
    let flipped = if event.sig.starts_with('0') { "1" } else { "0" };
    event.sig.replace_range(0..1, flipped);
    let result = verify_nip98(Some(&header(&event)), "GET", URL, b"", at(&event, 0));
    assert_eq!(result, Err(Nip98Error::BadSignature));
}

#[test]
fn rejects_tampered_event_id() {
    let mut event = sign(27235, tags(URL, "GET", None));
    event.tags[0][1] = "https://evil.example/".into();
    let result = verify_nip98(
        Some(&header(&event)),
        "GET",
        "https://evil.example/",
        b"",
        at(&event, 0),
    );
    assert_eq!(result, Err(Nip98Error::BadEventId));
}

#[test]
fn rejects_stale_created_at() {
    let event = sign(27235, tags(URL, "GET", None));
    let header = header(&event);
    assert_eq!(
        verify_nip98(Some(&header), "GET", URL, b"", at(&event, 61)),
        Err(Nip98Error::Stale)
    );
    assert_eq!(
        verify_nip98(Some(&header), "GET", URL, b"", at(&event, -61)),
        Err(Nip98Error::Stale)
    );
    assert!(verify_nip98(Some(&header), "GET", URL, b"", at(&event, 60)).is_ok());
}

#[test]
fn rejects_url_with_reordered_query() {
    let signed = "https://badges.divine.video/v1/quests/thirty-days/progress?a=1&tz=UTC";
    let event = sign(27235, tags(signed, "GET", None));
    let header = header(&event);
    let reordered = "https://badges.divine.video/v1/quests/thirty-days/progress?tz=UTC&a=1";
    assert_eq!(
        verify_nip98(Some(&header), "GET", reordered, b"", at(&event, 0)),
        Err(Nip98Error::UrlMismatch)
    );
    let other_host = "https://badges.example.com/v1/quests/thirty-days/progress?a=1&tz=UTC";
    assert_eq!(
        verify_nip98(Some(&header), "GET", other_host, b"", at(&event, 0)),
        Err(Nip98Error::UrlMismatch)
    );
}

#[test]
fn rejects_method_mismatch() {
    let event = sign(27235, tags(REPORT_URL, "GET", Some(BODY)));
    let result = verify_nip98(
        Some(&header(&event)),
        "POST",
        REPORT_URL,
        BODY,
        at(&event, 0),
    );
    assert_eq!(result, Err(Nip98Error::MethodMismatch));
}

#[test]
fn rejects_post_without_payload() {
    let event = sign(27235, tags(REPORT_URL, "POST", None));
    let result = verify_nip98(
        Some(&header(&event)),
        "POST",
        REPORT_URL,
        BODY,
        at(&event, 0),
    );
    assert_eq!(result, Err(Nip98Error::PayloadMismatch));
}

#[test]
fn rejects_payload_hash_mismatch() {
    let event = sign(27235, tags(REPORT_URL, "PUT", Some(br#"{"optIn":true}"#)));
    let result = verify_nip98(
        Some(&header(&event)),
        "PUT",
        REPORT_URL,
        br#"{"optIn":false}"#,
        at(&event, 0),
    );
    assert_eq!(result, Err(Nip98Error::PayloadMismatch));
}

#[test]
fn rejects_non_canonical_hex_case() {
    // A correctly signed event whose pubkey is written in uppercase would
    // otherwise read as a different account.
    let signer = signer();
    let created_at = Utc::now().timestamp();
    let pubkey = signer.public_key().to_uppercase();
    let tags = tags(URL, "GET", None);
    let serialized =
        serde_json::to_string(&serde_json::json!([0, pubkey, created_at, 27235, tags, ""]))
            .unwrap();
    let id = Sha256::digest(serialized.as_bytes());
    let nsec = bech32::encode::<Bech32>(Hrp::parse("nsec").unwrap(), &[7u8; 32]).unwrap();
    let (_, key_bytes) = bech32::decode(&nsec).unwrap();
    use k256::schnorr::signature::hazmat::PrehashSigner;
    let key = k256::schnorr::SigningKey::from_bytes(&key_bytes).unwrap();
    let sig: k256::schnorr::Signature = key.sign_prehash(id.as_slice()).unwrap();
    let event = SignedNostrEvent {
        id: hex::encode(id),
        pubkey,
        created_at,
        kind: 27235,
        content: String::new(),
        tags,
        sig: hex::encode(sig.to_bytes()),
    };
    let result = verify_nip98(Some(&header(&event)), "GET", URL, b"", at(&event, 0));
    assert_eq!(result, Err(Nip98Error::Malformed));
}

#[test]
fn rejects_url_with_different_host() {
    let event = sign(27235, tags(URL, "GET", None));
    let other = URL.replace("badges.divine.video", "badges.divine.video.evil.example");
    let result = verify_nip98(Some(&header(&event)), "GET", &other, b"", at(&event, 0));
    assert_eq!(result, Err(Nip98Error::UrlMismatch));
}

#[test]
fn rejects_bodyless_put_without_payload() {
    // POST and PUT must carry a payload tag even when the body is empty.
    let event = sign(27235, tags(REPORT_URL, "PUT", None));
    let result = verify_nip98(Some(&header(&event)), "PUT", REPORT_URL, b"", at(&event, 0));
    assert_eq!(result, Err(Nip98Error::PayloadMismatch));
}
