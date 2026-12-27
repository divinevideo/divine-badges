#[cfg(target_arch = "wasm32")]
mod wasm_client {
    use std::cell::RefCell;
    use std::rc::Rc;

    use async_trait::async_trait;
    use futures::channel::{mpsc, oneshot};
    use futures::StreamExt;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{CloseEvent, ErrorEvent, Event, MessageEvent, WebSocket};

    use crate::awards::AwardDefinition;
    use crate::error::AppError;
    use crate::nostr::{
        build_auth_event, build_badge_award_event, build_badge_definition_event_with_series,
        build_multi_badge_award_event, CrateNostrSigner, DefinitionPublishResult, NostrSigner,
        SignedNostrEvent, UnsignedNostrEvent,
    };
    use crate::ports::BadgePublisher;

    pub struct WasmRelayClient {
        relay_url: String,
        signer: CrateNostrSigner,
        series_curator_pubkey: Option<String>,
    }

    impl WasmRelayClient {
        pub fn new(relay_url: String, nsec: &str) -> Result<Self, AppError> {
            let signer = CrateNostrSigner::from_nsec(nsec).map_err(AppError::Relay)?;
            Ok(Self {
                relay_url,
                signer,
                series_curator_pubkey: None,
            })
        }

        pub fn with_series_curator(mut self, series_curator_pubkey: Option<String>) -> Self {
            self.series_curator_pubkey = series_curator_pubkey;
            self
        }

        pub fn public_key(&self) -> String {
            self.signer.public_key()
        }

        pub async fn publish_unsigned(
            &self,
            event: UnsignedNostrEvent,
        ) -> Result<SignedNostrEvent, AppError> {
            let signed = self.signer.sign(&event).map_err(AppError::Relay)?;
            self.publish_signed_event(signed.clone()).await?;
            Ok(signed)
        }

        async fn publish_signed_event(&self, event: SignedNostrEvent) -> Result<String, AppError> {
            let mut connection = RelayConnection::open(&self.relay_url).await?;
            connection.send(&serde_json::json!(["EVENT", event]))?;

            while let Some(message) = connection.messages.next().await {
                if let Some(challenge) = auth_challenge(&message)? {
                    self.authenticate(&connection, &challenge)?;
                    continue;
                }

                if message.starts_with("__CLOSE__") {
                    return Err(AppError::Relay(format!(
                        "relay closed before acknowledging event: {message}"
                    )));
                }

                if let Some(ok) = ok_response(&message, &event.id)? {
                    return if ok.0 {
                        Ok(event.id)
                    } else {
                        Err(AppError::Relay(ok.1))
                    };
                }
            }

            Err(AppError::Relay("relay stream ended without OK".into()))
        }

        /// Run one REQ and collect its events until EOSE, CLOSED or `timeout`.
        ///
        /// Answers AUTH with the issuer key and re-sends the REQ once if the
        /// relay closed it for missing auth.
        pub async fn query(
            &self,
            filter: serde_json::Value,
            timeout: std::time::Duration,
        ) -> Result<Vec<SignedNostrEvent>, AppError> {
            let collect = async {
                let mut connection = RelayConnection::open(&self.relay_url).await?;
                let request = serde_json::json!(["REQ", QUERY_SUBSCRIPTION_ID, filter]);
                connection.send(&request)?;
                let mut events = Vec::new();
                let mut auth_event_id = None::<String>;
                let mut authenticated = false;
                let mut retry_requested = false;
                let mut retried = false;
                while let Some(message) = connection.messages.next().await {
                    if let Some(challenge) = auth_challenge(&message)? {
                        auth_event_id = Some(self.authenticate(&connection, &challenge)?);
                        authenticated = false;
                        continue;
                    }
                    if message.starts_with("__CLOSE__") {
                        return Err(AppError::Relay(format!(
                            "relay closed during query: {message}"
                        )));
                    }
                    if let Some(id) = &auth_event_id {
                        if let Some((accepted, reason)) = ok_response(&message, id)? {
                            auth_event_id = None;
                            authenticated = accepted;
                            if retry_requested && !retried {
                                if !accepted {
                                    return Err(AppError::Relay(reason));
                                }
                                connection.send(&request)?;
                                retried = true;
                            }
                            continue;
                        }
                    }
                    match subscription_message(&message)? {
                        SubscriptionMessage::Event(event) => events.push(*event),
                        SubscriptionMessage::Eose => {
                            connection
                                .send(&serde_json::json!(["CLOSE", QUERY_SUBSCRIPTION_ID]))?;
                            return Ok(events);
                        }
                        SubscriptionMessage::Closed(reason)
                            if reason.starts_with("auth-required") && !retry_requested =>
                        {
                            retry_requested = true;
                            events.clear();
                            if authenticated {
                                connection.send(&request)?;
                                retried = true;
                            }
                        }
                        SubscriptionMessage::Closed(reason) => {
                            return Err(AppError::Relay(format!("relay closed query: {reason}")));
                        }
                        SubscriptionMessage::Other => {}
                    }
                }
                Err(AppError::Relay("relay stream ended without EOSE".into()))
            };
            let deadline = worker::Delay::from(timeout);
            futures::pin_mut!(collect);
            match futures::future::select(collect, deadline).await {
                futures::future::Either::Left((result, _)) => result,
                futures::future::Either::Right(_) => Err(AppError::Relay(format!(
                    "relay query timed out after {timeout:?}"
                ))),
            }
        }

        fn authenticate(
            &self,
            connection: &RelayConnection,
            challenge: &str,
        ) -> Result<String, AppError> {
            let auth = build_auth_event(challenge, &self.relay_url);
            let signed = self.signer.sign(&auth).map_err(AppError::Relay)?;
            connection.send(&serde_json::json!(["AUTH", signed]))?;
            Ok(signed.id)
        }
    }

    const QUERY_SUBSCRIPTION_ID: &str = "divine-badges-query";

    /// An open WebSocket and its message stream. The callbacks live as long
    /// as the connection, and the socket closes when it is dropped.
    struct RelayConnection {
        socket: WebSocket,
        messages: mpsc::UnboundedReceiver<String>,
        _onopen: Closure<dyn FnMut(Event)>,
        _onerror: Closure<dyn FnMut(ErrorEvent)>,
        _onmessage: Closure<dyn FnMut(MessageEvent)>,
        _onclose: Closure<dyn FnMut(CloseEvent)>,
    }

    impl RelayConnection {
        async fn open(relay_url: &str) -> Result<Self, AppError> {
            let socket =
                WebSocket::new(relay_url).map_err(|error| AppError::Relay(js_error(&error)))?;

            let (open_tx, open_rx) = oneshot::channel::<Result<(), String>>();
            let open_tx = Rc::new(RefCell::new(Some(open_tx)));
            let (message_tx, messages) = mpsc::unbounded::<String>();

            let onopen = {
                let open_tx = Rc::clone(&open_tx);
                Closure::<dyn FnMut(Event)>::new(move |_| {
                    if let Some(tx) = open_tx.borrow_mut().take() {
                        let _ = tx.send(Ok(()));
                    }
                })
            };
            socket.set_onopen(Some(onopen.as_ref().unchecked_ref()));

            let onerror = {
                let open_tx = Rc::clone(&open_tx);
                Closure::<dyn FnMut(ErrorEvent)>::new(move |event: ErrorEvent| {
                    if let Some(tx) = open_tx.borrow_mut().take() {
                        let _ = tx.send(Err(event.message()));
                    }
                })
            };
            socket.set_onerror(Some(onerror.as_ref().unchecked_ref()));

            let onmessage = {
                let message_tx = message_tx.clone();
                Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                    if let Some(text) = event.data().as_string() {
                        let _ = message_tx.unbounded_send(text);
                    }
                })
            };
            socket.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

            let onclose = {
                let open_tx = Rc::clone(&open_tx);
                let message_tx = message_tx.clone();
                Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
                    let message = format!("__CLOSE__:{}:{}", event.code(), event.reason());
                    if let Some(tx) = open_tx.borrow_mut().take() {
                        let _ = tx.send(Err(message));
                    } else {
                        let _ = message_tx.unbounded_send(message);
                    }
                })
            };
            socket.set_onclose(Some(onclose.as_ref().unchecked_ref()));

            // Own the socket and callbacks before awaiting, so a failed open
            // or a cancelled caller (the query timeout) detaches the callbacks
            // and closes the socket through Drop.
            let connection = Self {
                socket,
                messages,
                _onopen: onopen,
                _onerror: onerror,
                _onmessage: onmessage,
                _onclose: onclose,
            };

            match open_rx.await {
                Ok(Ok(())) => Ok(connection),
                Ok(Err(message)) => Err(AppError::Relay(message)),
                Err(_) => Err(AppError::Relay("relay open channel dropped".into())),
            }
        }

        fn send(&self, message: &serde_json::Value) -> Result<(), AppError> {
            self.socket
                .send_with_str(&message.to_string())
                .map_err(|error| AppError::Relay(js_error(&error)))
        }
    }

    impl Drop for RelayConnection {
        fn drop(&mut self) {
            // Detach the callbacks first: they are freed with this struct, and
            // the close event arrives after that.
            self.socket.set_onopen(None);
            self.socket.set_onerror(None);
            self.socket.set_onmessage(None);
            self.socket.set_onclose(None);
            let _ = self.socket.close();
        }
    }

    enum SubscriptionMessage {
        Event(Box<SignedNostrEvent>),
        Eose,
        Closed(String),
        Other,
    }

    fn subscription_message(message: &str) -> Result<SubscriptionMessage, AppError> {
        let parsed: serde_json::Value =
            serde_json::from_str(message).map_err(|err| AppError::Relay(err.to_string()))?;
        let Some(items) = parsed.as_array() else {
            return Ok(SubscriptionMessage::Other);
        };
        if items.get(1).and_then(|value| value.as_str()) != Some(QUERY_SUBSCRIPTION_ID) {
            return Ok(SubscriptionMessage::Other);
        }
        Ok(match items.first().and_then(|value| value.as_str()) {
            Some("EVENT") => {
                let value = items
                    .get(2)
                    .ok_or_else(|| AppError::Relay("missing relay event".into()))?;
                let event = serde_json::from_value(value.clone())
                    .map_err(|_| AppError::Relay("invalid relay event".into()))?;
                SubscriptionMessage::Event(Box::new(event))
            }
            Some("EOSE") => SubscriptionMessage::Eose,
            Some("CLOSED") => SubscriptionMessage::Closed(
                items
                    .get(2)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_string(),
            ),
            _ => SubscriptionMessage::Other,
        })
    }

    #[async_trait(?Send)]
    impl BadgePublisher for WasmRelayClient {
        async fn publish_definition(
            &self,
            award: &AwardDefinition,
            image_url: &str,
            thumb_url: &str,
        ) -> Result<DefinitionPublishResult, AppError> {
            let series_target = self
                .series_curator_pubkey
                .as_deref()
                .map(|curator| (curator, self.relay_url.as_str()));
            let unsigned = build_badge_definition_event_with_series(
                award,
                image_url,
                thumb_url,
                series_target,
            );
            let signed = self.signer.sign(&unsigned).map_err(AppError::Relay)?;
            let definition_event_id = self.publish_signed_event(signed).await?;
            Ok(DefinitionPublishResult {
                definition_event_id,
                definition_coordinate: format!(
                    "30009:{}:{}",
                    self.signer.public_key(),
                    award.d_tag
                ),
            })
        }

        fn prepare_award(
            &self,
            badge_coordinate: &str,
            winner_pubkey: &str,
            period_key: &str,
        ) -> Result<SignedNostrEvent, AppError> {
            let unsigned = build_badge_award_event(badge_coordinate, winner_pubkey, period_key);
            self.signer.sign(&unsigned).map_err(AppError::Relay)
        }

        async fn publish_prepared_award(
            &self,
            event: &SignedNostrEvent,
        ) -> Result<String, AppError> {
            self.publish_signed_event(event.clone()).await
        }

        fn prepare_multi_award(
            &self,
            badge_coordinate: &str,
            winner_pubkeys: &[&str],
            period_key: &str,
        ) -> Result<SignedNostrEvent, AppError> {
            let unsigned =
                build_multi_badge_award_event(badge_coordinate, winner_pubkeys, period_key)
                    .map_err(AppError::Relay)?;
            self.signer.sign(&unsigned).map_err(AppError::Relay)
        }
    }

    fn auth_challenge(message: &str) -> Result<Option<String>, AppError> {
        let parsed: serde_json::Value =
            serde_json::from_str(message).map_err(|err| AppError::Relay(err.to_string()))?;
        let Some(items) = parsed.as_array() else {
            return Ok(None);
        };

        if items.first().and_then(|value| value.as_str()) == Some("AUTH") {
            return Ok(items
                .get(1)
                .and_then(|value| value.as_str())
                .map(ToString::to_string));
        }

        Ok(None)
    }

    fn ok_response(message: &str, event_id: &str) -> Result<Option<(bool, String)>, AppError> {
        let parsed: serde_json::Value =
            serde_json::from_str(message).map_err(|err| AppError::Relay(err.to_string()))?;
        let Some(items) = parsed.as_array() else {
            return Ok(None);
        };
        if items.first().and_then(|value| value.as_str()) != Some("OK") {
            return Ok(None);
        }

        if items.get(1).and_then(|value| value.as_str()) != Some(event_id) {
            return Ok(None);
        }

        let accepted = items
            .get(2)
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let message = items
            .get(3)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string();

        Ok(Some((accepted, message)))
    }

    fn js_error(error: &wasm_bindgen::JsValue) -> String {
        error
            .as_string()
            .unwrap_or_else(|| "javascript error".to_string())
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_client::WasmRelayClient;
