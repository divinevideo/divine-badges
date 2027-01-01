#[cfg(target_arch = "wasm32")]
mod wasm_entry {
    use futures::StreamExt;
    use worker::{Context, Env, Method, Request, Response, ScheduleContext, ScheduledEvent};

    use crate::clock::{Clock, SystemClock};
    use crate::config::{binding_string, optional_binding_string, AppConfig, QuestConfig};
    use crate::discord::WasmDiscordClient;
    use crate::divine_api::{
        WasmCreatorPeriodStatsClient, WasmDivinerCandidatesClient, WasmPeriodTopVideosClient,
    };
    use crate::engagement::{EngagementCampaignClient, NoopCampaignClient, WasmCampaignClient};
    use crate::error::AppError;
    use crate::historical_awards::HistoricalAwardRepository;
    use crate::landing_page::{
        build_award_winners_page, build_view_with_videos_and_series, render_page_with_showcase_2026,
    };
    use crate::nip19::encode_npub;
    use crate::nostr::{CrateNostrSigner, NostrSigner};
    use crate::ports::AwardRepository;
    use crate::profile::{build_profile_event, DIVINE_BADGES_PROFILE};
    use crate::public_routes::{
        classify_public_route, parse_admin_award_reel_mp4_path, parse_award_reel_api_path,
        parse_award_reel_path, PublicAppAsset, PublicRouteMatch,
    };
    use crate::quests::adapters::{RelayEarliestEventLookup, StubAccountProtection};
    use crate::quests::handlers::{
        get_progress, post_report, put_featuring, QuestDeps, QuestError,
    };
    use crate::quests::nip98::verify_nip98_header;
    use crate::quests::repository::D1QuestRepository;
    use crate::quests::routes::{classify_quest_route, error_body, QuestRoute};
    use crate::reel_page::{
        build_award_reel_view, build_showcase_2026_reel_view, render_reel_page,
        showcase_2026_reel_is_public, validate_reel_mp4_url,
    };
    use crate::relay_client::WasmRelayClient;
    use crate::repository::D1AwardRepository;
    use crate::showcase_2026::{embedded_showcase_2026, ShowcaseStatus};
    use crate::showcase_page::{
        render_showcase_2026_page, render_showcase_2026_preview_page, NOINDEX_ROBOTS_DIRECTIVE,
        ROBOTS_TXT_BODY,
    };
    use crate::showcase_publish::publish_showcase_2026;
    use crate::use_cases::run_award_tick;

    // Static assets serve the whole file even on Range requests. Let the
    // Workers cache slice the response so playback can seek without buffering
    // the film in Wasm. The asset ETag keeps separate edits out of each other's cache.
    async fn serve_film(req: Request, env: Env) -> worker::Result<Response> {
        let assets = env.service("ASSETS")?;
        let (Method::Get, Some(range)) = (req.method(), req.headers().get("Range")?) else {
            return assets.fetch_request(req).await;
        };
        let mut url = req.url()?;
        url.set_query(None);
        let asset = assets.fetch(url.as_str(), None).await?;
        let Some(etag) = asset.headers().get("ETag")? else {
            return Ok(asset);
        };
        if asset.status_code() != 200 || req.headers().get("If-Range")?.is_some_and(|v| v != etag) {
            return Ok(asset);
        }
        url.query_pairs_mut().append_pair("version", &etag);
        let mut partial = Request::new(url.as_str(), Method::Get)?;
        partial.headers_mut()?.set("Range", &range)?;
        let cache = worker::Cache::default();
        if let Ok(Some(hit)) = cache.get(&partial, false).await {
            return Ok(hit);
        }
        let headers = asset.headers().clone();
        headers.set("Cache-Control", "public, max-age=0, s-maxage=86400")?;
        headers.set("Accept-Ranges", "bytes")?;
        if cache
            .put(url.as_str(), asset.with_headers(headers))
            .await
            .is_ok()
        {
            if let Ok(Some(hit)) = cache.get(&partial, false).await {
                return Ok(hit);
            }
        }
        // Cache access can be disabled in previews. Keep linear playback working.
        assets.fetch_request(req).await
    }

    #[worker::event(fetch, respond_with_errors)]
    pub async fn fetch(req: Request, env: Env, _ctx: Context) -> worker::Result<Response> {
        let method = req.method();
        let path = req.path();
        if path.starts_with("/films/")
            && path.ends_with(".mp4")
            && matches!(method, Method::Get | Method::Head)
        {
            return serve_film(req, env).await;
        }
        if let Some(route) = classify_quest_route(path.as_str(), method.as_ref()) {
            return serve_quest(req, env, route).await;
        }
        match (method, classify_public_route(path.as_str())) {
            (Method::Get, PublicRouteMatch::LandingPage) => serve_landing_page(env).await,
            (Method::Get, PublicRouteMatch::Health) => Response::ok("ok"),
            (Method::Get, PublicRouteMatch::RobotsTxt) => serve_robots_txt(),
            (Method::Get, PublicRouteMatch::Avatar) => serve_png(AVATAR_PNG),
            (Method::Get, PublicRouteMatch::Showcase2026) => serve_showcase_2026(req, env).await,
            (Method::Get, PublicRouteMatch::Showcase2026Preview) => {
                serve_showcase_2026_preview(env).await
            }
            (Method::Get, PublicRouteMatch::Showcase2026ReelPage(rank)) => {
                serve_showcase_2026_reel(req, env, rank).await
            }
            (Method::Get, PublicRouteMatch::AwardReelPage) => serve_award_reel(req, env).await,
            (Method::Get, PublicRouteMatch::AwardReelApi) => serve_award_reel_api(req, env).await,
            (Method::Get, PublicRouteMatch::BadgeArtworkYear2026) => {
                serve_showcase_2026_png(req, env, BADGE_YEAR_2026_PNG)
            }
            (Method::Get, PublicRouteMatch::BadgeArtworkTop10_2026) => {
                serve_showcase_2026_png(req, env, BADGE_TOP_10_2026_PNG)
            }
            (Method::Get, PublicRouteMatch::PreviewBadgeArtworkYear2026) => {
                serve_noindex_png(BADGE_YEAR_2026_PNG)
            }
            (Method::Get, PublicRouteMatch::PreviewBadgeArtworkTop10_2026) => {
                serve_noindex_png(BADGE_TOP_10_2026_PNG)
            }
            (Method::Get, PublicRouteMatch::AwardWinnersApi) => {
                serve_award_winners_api(req, env).await
            }
            (Method::Get, PublicRouteMatch::MePage) => serve_me(),
            (Method::Get, PublicRouteMatch::NewPage) => serve_html_page(NEW_PAGE),
            (Method::Get, PublicRouteMatch::ProfilePage) => serve_html_page(PROFILE_PAGE),
            (Method::Get, PublicRouteMatch::BadgePage) => serve_html_page(BADGE_PAGE),
            (Method::Get, PublicRouteMatch::BadgeEditPage) => serve_html_page(EDIT_BADGE_PAGE),
            (Method::Get, PublicRouteMatch::RelaysPage) => serve_html_page(RELAYS_PAGE),
            (Method::Get, PublicRouteMatch::AuthCallbackPage) => {
                serve_html_page(AUTH_CALLBACK_PAGE)
            }
            (Method::Get, PublicRouteMatch::IssuerPubkey) => serve_pubkey(env).await,
            (Method::Get, PublicRouteMatch::AppAsset(asset)) => serve_app_asset(asset),
            (Method::Post, _) if path == "/admin/publish-profile" => {
                publish_profile(req, env).await
            }
            (Method::Post, _) if path == "/admin/publish-showcase-2026" => {
                publish_showcase_2026_route(req, env).await
            }
            (Method::Post, _) if parse_admin_award_reel_mp4_path(path.as_str()).is_some() => {
                record_award_reel_mp4_route(req, env).await
            }
            _ => not_found_no_store(),
        }
    }

    /// Quest routes. With the kill switch off they answer 404 before any
    /// database or relay access.
    async fn serve_quest(
        mut req: Request,
        env: Env,
        route: QuestRoute,
    ) -> worker::Result<Response> {
        let config = match QuestConfig::from_env(&env) {
            Ok(config) => config,
            Err(error) => {
                worker::console_error!("quest config: {}", error);
                return quest_error(500, "internal_error", "quest configuration is invalid");
            }
        };
        if !config.enabled {
            return Response::error("Not Found", 404);
        }
        match route {
            QuestRoute::NotFound => return quest_error(404, "not_found", "unknown quest route"),
            QuestRoute::MethodNotAllowed => {
                return quest_error(405, "method_not_allowed", "method not allowed")
            }
            QuestRoute::Progress | QuestRoute::Reports | QuestRoute::Featuring => {}
        }

        let url = req.url()?;
        let method = req.method().to_string();
        let header = req.headers().get("authorization")?;
        let unauthorized = || quest_error(401, "unauthorized", "invalid NIP-98 authorization");
        // Capture once before any body or database await. An in-flight opt-in
        // cannot become a fresh choice just because processing took a while.
        let received_at = chrono::Utc::now();
        let auth = match verify_nip98_header(header.as_deref(), &method, url.as_str(), received_at)
        {
            Ok(auth) => auth,
            Err(_) => return unauthorized(),
        };
        // The report and featuring bodies carry at most two small fields.
        const MAX_QUEST_BODY_BYTES: usize = 8 * 1024;
        let invalid_body = || quest_error(400, "invalid_request", "could not read request body");
        let mut body = Vec::new();
        if req.inner().body().is_some() {
            let Ok(mut stream) = req.stream() else {
                return invalid_body();
            };
            while let Some(chunk) = stream.next().await {
                let Ok(chunk) = chunk else {
                    return invalid_body();
                };
                if chunk.len() > MAX_QUEST_BODY_BYTES - body.len() {
                    return quest_error(413, "invalid_request", "quest request body is too large");
                }
                body.extend(chunk);
            }
        }
        let pubkey = match auth.verify_payload(&body) {
            Ok(pubkey) => pubkey,
            Err(_) => return unauthorized(),
        };

        let nsec = match binding_string(&env, "NOSTR_ISSUER_NSEC") {
            Ok(value) => value,
            Err(_) => return quest_error(500, "internal_error", "issuer key not configured"),
        };
        let relay_url = binding_string(&env, "DIVINE_RELAY_URL")
            .unwrap_or_else(|_| "wss://relay.divine.video".into());
        let relay = match WasmRelayClient::new(relay_url, &nsec) {
            Ok(relay) => relay,
            Err(error) => return quest_error(500, "internal_error", &error.to_string()),
        };
        let repository = D1QuestRepository::new(env.d1("DB")?);
        let lookup = RelayEarliestEventLookup::new(&relay);
        let protection = StubAccountProtection;
        let deps = QuestDeps {
            repo: &repository,
            lookup: &lookup,
            protection: &protection,
            holdout_percent: config.holdout_percent,
        };
        let now = chrono::Utc::now();

        let result = match route {
            QuestRoute::Progress => {
                let tz = url
                    .query_pairs()
                    .find(|(key, _)| key == "tz")
                    .map(|(_, value)| value.into_owned());
                match tz {
                    Some(tz) => get_progress(&deps, &pubkey, &tz, now).await.map(Some),
                    None => Err(QuestError::InvalidRequest),
                }
            }
            QuestRoute::Reports => post_report(&deps, &pubkey, &body, now).await.map(Some),
            QuestRoute::Featuring => put_featuring(&deps, &pubkey, &body, received_at)
                .await
                .map(|()| None),
            QuestRoute::NotFound | QuestRoute::MethodNotAllowed => {
                return quest_error(404, "not_found", "unknown quest route")
            }
        };

        match result {
            Ok(Some(progress)) => Response::from_json(&progress),
            Ok(None) => Ok(Response::empty()?.with_status(204)),
            Err(error) => {
                if error == QuestError::Unavailable {
                    worker::console_error!("quest request unavailable for pubkey {}", pubkey);
                }
                quest_error(error.status(), error.code(), &error.to_string())
            }
        }
    }

    fn quest_error(status: u16, code: &str, message: &str) -> worker::Result<Response> {
        Ok(Response::from_json(&error_body(code, message))?.with_status(status))
    }

    #[worker::event(scheduled)]
    pub async fn scheduled(event: ScheduledEvent, env: Env, _ctx: ScheduleContext) {
        if event.cron() == crate::showcase_publish::SHOWCASE_CRON {
            if run_scheduled_showcase(env).await.is_err() {
                worker::console_error!("2026 showcase release failed. Check publication receipts.");
            }
        } else if let Err(error) = run_scheduled(env).await {
            worker::console_error!("{}", error);
        }
    }

    async fn run_scheduled_showcase(env: Env) -> Result<(), AppError> {
        let clock = SystemClock;
        let snapshot = embedded_showcase_2026()?;
        if !crate::showcase_publish::scheduled_showcase_due(&snapshot, clock.now()) {
            return Ok(());
        }
        let config = AppConfig::from_env(&env)
            .map_err(|_| AppError::Config("missing scheduled issuer configuration".into()))?;
        let publisher =
            WasmRelayClient::new(config.divine_relay_url.clone(), &config.nostr_issuer_nsec)?;
        let discord = WasmDiscordClient::new(config.discord_webhook_url.clone());
        let (enabled, campaigns) = engagement_client_from_env(&env);
        let db = env
            .d1("DB")
            .map_err(|_| AppError::Repository("missing DB".into()))?;
        let repository = D1AwardRepository::new(db);
        if repository
            .claim_showcase_release(clock.now(), false, enabled)
            .await?
        {
            publish_showcase_2026(
                &snapshot,
                &publisher.public_key(),
                false,
                SHOWCASE_2026_PUBLIC_URL,
                enabled,
                &clock,
                &repository,
                &publisher,
                &discord,
                &campaigns,
            )
            .await?;
            worker::console_log!(
                "2026 showcase release complete. Engagement enabled: {}",
                enabled
            );
        }
        Ok(())
    }

    async fn run_scheduled(env: Env) -> Result<(), String> {
        let config = AppConfig::from_env(&env).map_err(|error| error.to_string())?;
        let database = env.d1("DB").map_err(|error| error.to_string())?;
        let repository = D1AwardRepository::new(database);
        let candidates = WasmDivinerCandidatesClient::new(config.divine_api_base_url.clone());
        let stats = WasmCreatorPeriodStatsClient::new(config.divine_api_base_url.clone());
        let publisher =
            WasmRelayClient::new(config.divine_relay_url.clone(), &config.nostr_issuer_nsec)
                .map_err(|error| error.to_string())?
                .with_series_curator(config.divine_series_curator_pubkey.clone());
        let campaigns = EngagementCampaignClient::from_config(&config);
        let discord = WasmDiscordClient::new(config.discord_webhook_url.clone());
        let clock = SystemClock;

        run_award_tick(
            clock.now(),
            &config,
            &repository,
            &candidates,
            &publisher,
            &discord,
            &campaigns,
            &stats,
        )
        .await
        .map_err(|error| error.to_string())?;

        Ok(())
    }

    async fn serve_landing_page(env: Env) -> worker::Result<Response> {
        let database = env.d1("DB")?;
        let repository = HistoricalAwardRepository::new(D1AwardRepository::new(database));
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let api_base_url = binding_string(&env, "DIVINE_API_BASE_URL")
            .unwrap_or_else(|_| "https://api.divine.video".into());
        let videos = WasmPeriodTopVideosClient::new(api_base_url);
        let series_curator = optional_binding_string(&env, "DIVINE_SERIES_CURATOR_PUBKEY");
        let show_showcase_2026 = embedded_showcase_2026()
            .map(|snapshot| snapshot.is_public_at(SystemClock.now()))
            .unwrap_or(false);
        match build_view_with_videos_and_series(
            &repository,
            &videos,
            &creator_base_url,
            series_curator.as_deref(),
        )
        .await
        {
            Ok(view) => {
                let html = render_page_with_showcase_2026(&view, show_showcase_2026);
                serve_html_page(&html)
            }
            Err(_) => Response::error("Internal Server Error", 500),
        }
    }

    async fn serve_award_winners_api(req: Request, env: Env) -> worker::Result<Response> {
        let path = req.path();
        let slug = path
            .strip_prefix("/api/awards/")
            .and_then(|rest| rest.strip_suffix("/winners"))
            .unwrap_or_default();

        let (offset, limit) = req
            .url()
            .ok()
            .map(|url| {
                let mut offset = 0usize;
                let mut limit = 6usize;
                for (key, value) in url.query_pairs() {
                    if key == "offset" {
                        if let Ok(parsed) = value.parse::<usize>() {
                            offset = parsed;
                        }
                    } else if key == "limit" {
                        if let Ok(parsed) = value.parse::<usize>() {
                            limit = parsed;
                        }
                    }
                }
                (offset, limit)
            })
            .unwrap_or((0, 6));

        let database = env.d1("DB")?;
        let repository = HistoricalAwardRepository::new(D1AwardRepository::new(database));
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let api_base_url = binding_string(&env, "DIVINE_API_BASE_URL")
            .unwrap_or_else(|_| "https://api.divine.video".into());
        let videos = WasmPeriodTopVideosClient::new(api_base_url);

        match build_award_winners_page(&repository, &videos, slug, &creator_base_url, offset, limit)
            .await
        {
            Ok(page) => {
                let body = match serde_json::to_string(&page) {
                    Ok(body) => body,
                    Err(error) => return Response::error(error.to_string(), 500),
                };
                let mut response = Response::ok(body)?;
                response
                    .headers_mut()
                    .set("content-type", "application/json")?;
                response
                    .headers_mut()
                    .set("cache-control", "no-store, max-age=0")?;
                Ok(response)
            }
            Err(AppError::Config(_)) => Response::error("Not Found", 404),
            Err(_) => Response::error("Internal Server Error", 500),
        }
    }

    const AVATAR_PNG: &[u8] = include_bytes!("../assets/avatar.png");
    const BADGE_YEAR_2026_PNG: &[u8] =
        include_bytes!("../assets/badges/diviner-of-the-year-2026.png");
    const BADGE_TOP_10_2026_PNG: &[u8] = include_bytes!("../assets/badges/top-10-diviner-2026.png");
    const SHOWCASE_2026_PUBLIC_URL: &str = "https://badges.divine.video/2026";
    const ME_PAGE: &str = include_str!("../assets/me.html");
    const PROFILE_PAGE: &str = include_str!("../assets/profile.html");
    const BADGE_PAGE: &str = include_str!("../assets/badge.html");
    const EDIT_BADGE_PAGE: &str = include_str!("../assets/edit_badge.html");
    const NEW_PAGE: &str = include_str!("../assets/new.html");
    const RELAYS_PAGE: &str = include_str!("../assets/relays.html");
    const AUTH_CALLBACK_PAGE: &str = include_str!("../assets/auth_callback.html");
    const APP_BOOT_JS: &str = include_str!("../assets/app/boot.js");
    const APP_AUTH_PROFILE_JS: &str = include_str!("../assets/app/auth/profile.js");
    const APP_AUTH_RETURN_TO_JS: &str = include_str!("../assets/app/auth/return_to.js");
    const APP_AUTH_SESSION_JS: &str = include_str!("../assets/app/auth/session.js");
    const APP_MEDIA_BLOSSOM_JS: &str = include_str!("../assets/app/media/blossom.js");
    const APP_NOSTR_BADGES_JS: &str = include_str!("../assets/app/nostr/badges.js");
    const APP_NOSTR_CONSTANTS_JS: &str = include_str!("../assets/app/nostr/constants.js");
    const APP_NOSTR_IDENTITY_JS: &str = include_str!("../assets/app/nostr/identity.js");
    const APP_NOSTR_PROFILE_METADATA_JS: &str =
        include_str!("../assets/app/nostr/profile_metadata.js");
    const APP_NOSTR_PUBLISH_JS: &str = include_str!("../assets/app/nostr/publish.js");
    const APP_NOSTR_RELAY_JS: &str = include_str!("../assets/app/nostr/relay.js");
    const APP_VIEWS_BADGE_JS: &str = include_str!("../assets/app/views/badge.js");
    const APP_VIEWS_COMMON_JS: &str = include_str!("../assets/app/views/common.js");
    const APP_VIEWS_EDIT_BADGE_JS: &str = include_str!("../assets/app/views/edit_badge.js");
    const APP_VIEWS_LANDING_JS: &str = include_str!("../assets/app/views/landing.js");
    const APP_VIEWS_MARKDOWN_JS: &str = include_str!("../assets/app/views/markdown.js");
    const APP_VIEWS_ME_JS: &str = include_str!("../assets/app/views/me.js");
    const APP_VIEWS_ME_EMPTY_STATE_JS: &str = include_str!("../assets/app/views/me_empty_state.js");
    const APP_VIEWS_NEW_JS: &str = include_str!("../assets/app/views/new.js");
    const APP_VIEWS_NEW_TEXT_FIELDS_JS: &str =
        include_str!("../assets/app/views/new_text_fields.js");
    const APP_VIEWS_PROFILE_JS: &str = include_str!("../assets/app/views/profile.js");
    const APP_VIEWS_REEL_JS: &str = include_str!("../assets/app/views/reel.js");
    const APP_VIEWS_RELAYS_JS: &str = include_str!("../assets/app/views/relays.js");

    fn serve_png(bytes: &[u8]) -> worker::Result<Response> {
        let mut response = Response::from_bytes(bytes.to_vec())?;
        response.headers_mut().set("content-type", "image/png")?;
        response
            .headers_mut()
            .set("cache-control", "public, max-age=86400, immutable")?;
        Ok(response)
    }

    fn not_found_no_store() -> worker::Result<Response> {
        let mut response = Response::error("Not Found", 404)?;
        response
            .headers_mut()
            .set("cache-control", "no-store, max-age=0")?;
        Ok(response)
    }

    fn serve_showcase_2026_png(req: Request, env: Env, bytes: &[u8]) -> worker::Result<Response> {
        let snapshot = match embedded_showcase_2026() {
            Ok(snapshot) => snapshot,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        if snapshot.is_public_at(SystemClock.now()) {
            return serve_png(bytes);
        }
        if !is_authorized_admin(&req, &env) {
            return not_found_no_store();
        }
        let mut response = Response::from_bytes(bytes.to_vec())?;
        response.headers_mut().set("content-type", "image/png")?;
        response
            .headers_mut()
            .set("cache-control", "private, no-store, max-age=0")?;
        response.headers_mut().set("vary", "authorization")?;
        Ok(response)
    }

    async fn serve_showcase_2026(req: Request, env: Env) -> worker::Result<Response> {
        let snapshot = match embedded_showcase_2026() {
            Ok(snapshot) => snapshot,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let is_public = snapshot.is_public_at(SystemClock.now());
        if !is_public && !is_authorized_admin(&req, &env) {
            return not_found_no_store();
        }
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let issuer_pubkey = binding_string(&env, "NOSTR_ISSUER_NSEC")
            .ok()
            .and_then(|nsec| CrateNostrSigner::from_nsec(&nsec).ok())
            .map(|signer| signer.public_key());
        let html =
            render_showcase_2026_page(&snapshot, issuer_pubkey.as_deref(), &creator_base_url);
        let mut response = Response::from_html(html)?;
        if is_public {
            response
                .headers_mut()
                .set("cache-control", "no-store, max-age=0")?;
        } else {
            response
                .headers_mut()
                .set("cache-control", "private, no-store, max-age=0")?;
            response.headers_mut().set("vary", "authorization")?;
        }
        Ok(response)
    }

    fn serve_robots_txt() -> worker::Result<Response> {
        let mut response = Response::ok(ROBOTS_TXT_BODY)?;
        response
            .headers_mut()
            .set("content-type", "text/plain; charset=utf-8")?;
        response
            .headers_mut()
            .set("cache-control", "public, max-age=3600")?;
        Ok(response)
    }

    fn serve_noindex_png(bytes: &[u8]) -> worker::Result<Response> {
        let mut response = Response::from_bytes(bytes.to_vec())?;
        response.headers_mut().set("content-type", "image/png")?;
        response
            .headers_mut()
            .set("cache-control", "no-store, max-age=0")?;
        response
            .headers_mut()
            .set("x-robots-tag", NOINDEX_ROBOTS_DIRECTIVE)?;
        Ok(response)
    }

    async fn serve_showcase_2026_preview(env: Env) -> worker::Result<Response> {
        let snapshot = match embedded_showcase_2026() {
            Ok(snapshot) => snapshot,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let issuer_pubkey = binding_string(&env, "NOSTR_ISSUER_NSEC")
            .ok()
            .and_then(|nsec| CrateNostrSigner::from_nsec(&nsec).ok())
            .map(|signer| signer.public_key());
        let html = render_showcase_2026_preview_page(
            &snapshot,
            issuer_pubkey.as_deref(),
            &creator_base_url,
        );
        let mut response = Response::from_html(html)?;
        response
            .headers_mut()
            .set("cache-control", "no-store, max-age=0")?;
        response
            .headers_mut()
            .set("x-robots-tag", NOINDEX_ROBOTS_DIRECTIVE)?;
        response
            .headers_mut()
            .set("referrer-policy", "no-referrer")?;
        Ok(response)
    }

    fn request_public_base_url(req: &Request) -> String {
        req.url()
            .ok()
            .and_then(|url| {
                let origin = url.origin().ascii_serialization();
                (origin != "null"
                    && (origin.starts_with("https://") || origin.starts_with("http://")))
                .then_some(origin)
            })
            .unwrap_or_else(|| "https://badges.divine.video".into())
    }

    async fn serve_award_reel(req: Request, env: Env) -> worker::Result<Response> {
        let path = req.path();
        let Some((award_slug, period_key)) = parse_award_reel_path(path.as_str()) else {
            return not_found_no_store();
        };
        let public_base_url = request_public_base_url(&req);
        let database = env.d1("DB")?;
        let repository = HistoricalAwardRepository::new(D1AwardRepository::new(database));
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let api_base_url = binding_string(&env, "DIVINE_API_BASE_URL")
            .unwrap_or_else(|_| "https://api.divine.video".into());
        let videos = WasmPeriodTopVideosClient::new(api_base_url);

        match build_award_reel_view(
            &repository,
            &videos,
            award_slug,
            period_key,
            &creator_base_url,
            &public_base_url,
        )
        .await
        {
            Ok(Some(view)) => {
                let html = render_reel_page(&view);
                serve_html_page(&html)
            }
            Ok(None) => not_found_no_store(),
            Err(_) => Response::error("Internal Server Error", 500),
        }
    }

    async fn serve_award_reel_api(req: Request, env: Env) -> worker::Result<Response> {
        let path = req.path();
        let Some((award_slug, period_key)) = parse_award_reel_api_path(path.as_str()) else {
            return not_found_no_store();
        };
        let public_base_url = request_public_base_url(&req);
        let database = env.d1("DB")?;
        let repository = HistoricalAwardRepository::new(D1AwardRepository::new(database));
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let api_base_url = binding_string(&env, "DIVINE_API_BASE_URL")
            .unwrap_or_else(|_| "https://api.divine.video".into());
        let videos = WasmPeriodTopVideosClient::new(api_base_url);

        match build_award_reel_view(
            &repository,
            &videos,
            award_slug,
            period_key,
            &creator_base_url,
            &public_base_url,
        )
        .await
        {
            Ok(Some(view)) => {
                let body = match serde_json::to_string(&view) {
                    Ok(body) => body,
                    Err(error) => return Response::error(error.to_string(), 500),
                };
                let mut response = Response::ok(body)?;
                response
                    .headers_mut()
                    .set("content-type", "application/json")?;
                response
                    .headers_mut()
                    .set("cache-control", "no-store, max-age=0")?;
                Ok(response)
            }
            Ok(None) => not_found_no_store(),
            Err(_) => Response::error("Internal Server Error", 500),
        }
    }

    async fn serve_showcase_2026_reel(
        req: Request,
        env: Env,
        rank: u8,
    ) -> worker::Result<Response> {
        let snapshot = match embedded_showcase_2026() {
            Ok(snapshot) => snapshot,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let is_public = showcase_2026_reel_is_public(&snapshot, SystemClock.now());
        if !is_public && !is_authorized_admin(&req, &env) {
            return not_found_no_store();
        }
        let creator_base_url = binding_string(&env, "DIVINE_CREATOR_BASE_URL")
            .unwrap_or_else(|_| "https://divine.video".into());
        let public_base_url = request_public_base_url(&req);
        let issuer_pubkey = binding_string(&env, "NOSTR_ISSUER_NSEC")
            .ok()
            .and_then(|nsec| CrateNostrSigner::from_nsec(&nsec).ok())
            .map(|signer| signer.public_key());
        let Some(view) = build_showcase_2026_reel_view(
            &snapshot,
            rank,
            &creator_base_url,
            &public_base_url,
            issuer_pubkey.as_deref(),
        ) else {
            return not_found_no_store();
        };
        let html = render_reel_page(&view);
        let mut response = Response::from_html(html)?;
        if is_public {
            response
                .headers_mut()
                .set("cache-control", "no-store, max-age=0")?;
        } else {
            response
                .headers_mut()
                .set("cache-control", "private, no-store, max-age=0")?;
            response.headers_mut().set("vary", "authorization")?;
        }
        Ok(response)
    }

    fn serve_me() -> worker::Result<Response> {
        serve_html_page(ME_PAGE)
    }

    fn serve_html_page(page: &str) -> worker::Result<Response> {
        let mut response = Response::from_html(page)?;
        response
            .headers_mut()
            .set("cache-control", "no-store, max-age=0")?;
        Ok(response)
    }

    fn serve_app_asset(asset: PublicAppAsset) -> worker::Result<Response> {
        let source = match asset {
            PublicAppAsset::BootJs => APP_BOOT_JS,
            PublicAppAsset::AuthProfileJs => APP_AUTH_PROFILE_JS,
            PublicAppAsset::AuthReturnToJs => APP_AUTH_RETURN_TO_JS,
            PublicAppAsset::AuthSessionJs => APP_AUTH_SESSION_JS,
            PublicAppAsset::MediaBlossomJs => APP_MEDIA_BLOSSOM_JS,
            PublicAppAsset::NostrBadgesJs => APP_NOSTR_BADGES_JS,
            PublicAppAsset::NostrConstantsJs => APP_NOSTR_CONSTANTS_JS,
            PublicAppAsset::NostrIdentityJs => APP_NOSTR_IDENTITY_JS,
            PublicAppAsset::NostrProfileMetadataJs => APP_NOSTR_PROFILE_METADATA_JS,
            PublicAppAsset::NostrPublishJs => APP_NOSTR_PUBLISH_JS,
            PublicAppAsset::NostrRelayJs => APP_NOSTR_RELAY_JS,
            PublicAppAsset::ViewsBadgeJs => APP_VIEWS_BADGE_JS,
            PublicAppAsset::ViewsCommonJs => APP_VIEWS_COMMON_JS,
            PublicAppAsset::ViewsEditBadgeJs => APP_VIEWS_EDIT_BADGE_JS,
            PublicAppAsset::ViewsLandingJs => APP_VIEWS_LANDING_JS,
            PublicAppAsset::ViewsMarkdownJs => APP_VIEWS_MARKDOWN_JS,
            PublicAppAsset::ViewsMeJs => APP_VIEWS_ME_JS,
            PublicAppAsset::ViewsMeEmptyStateJs => APP_VIEWS_ME_EMPTY_STATE_JS,
            PublicAppAsset::ViewsNewJs => APP_VIEWS_NEW_JS,
            PublicAppAsset::ViewsNewTextFieldsJs => APP_VIEWS_NEW_TEXT_FIELDS_JS,
            PublicAppAsset::ViewsProfileJs => APP_VIEWS_PROFILE_JS,
            PublicAppAsset::ViewsReelJs => APP_VIEWS_REEL_JS,
            PublicAppAsset::ViewsRelaysJs => APP_VIEWS_RELAYS_JS,
        };
        let mut response = Response::ok(source)?;
        response
            .headers_mut()
            .set("content-type", "application/javascript; charset=utf-8")?;
        response
            .headers_mut()
            .set("cache-control", "no-store, max-age=0")?;
        Ok(response)
    }

    async fn serve_pubkey(env: Env) -> worker::Result<Response> {
        let nsec = match binding_string(&env, "NOSTR_ISSUER_NSEC") {
            Ok(value) => value,
            Err(_) => return Response::error("issuer nsec not configured", 500),
        };
        let relay_url = binding_string(&env, "DIVINE_RELAY_URL")
            .unwrap_or_else(|_| "wss://relay.divine.video".into());
        let client = match WasmRelayClient::new(relay_url, &nsec) {
            Ok(client) => client,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let hex = client.public_key();
        let npub = encode_npub(&hex).unwrap_or_else(|_| hex.clone());
        let body = serde_json::json!({ "hex": hex, "npub": npub }).to_string();
        let mut response = Response::ok(body)?;
        response
            .headers_mut()
            .set("content-type", "application/json")?;
        Ok(response)
    }

    async fn publish_profile(req: Request, env: Env) -> worker::Result<Response> {
        let expected = match binding_string(&env, "ADMIN_TOKEN") {
            Ok(value) => value,
            Err(_) => return Response::error("admin token not configured", 500),
        };
        let presented = req
            .headers()
            .get("authorization")
            .ok()
            .flatten()
            .and_then(|value| value.strip_prefix("Bearer ").map(|s| s.to_string()))
            .unwrap_or_default();
        if presented.is_empty() || !constant_time_eq(presented.as_bytes(), expected.as_bytes()) {
            return Response::error("unauthorized", 401);
        }

        let nsec = match binding_string(&env, "NOSTR_ISSUER_NSEC") {
            Ok(value) => value,
            Err(_) => return Response::error("issuer nsec not configured", 500),
        };
        let relay_url = binding_string(&env, "DIVINE_RELAY_URL")
            .unwrap_or_else(|_| "wss://relay.divine.video".into());
        let client = match WasmRelayClient::new(relay_url, &nsec) {
            Ok(client) => client,
            Err(error) => return Response::error(error.to_string(), 500),
        };

        let event = build_profile_event(&DIVINE_BADGES_PROFILE);
        match client.publish_unsigned(event).await {
            Ok(signed) => {
                let body = serde_json::json!({
                    "published": true,
                    "id": signed.id,
                    "pubkey": signed.pubkey,
                    "kind": signed.kind,
                })
                .to_string();
                let mut response = Response::ok(body)?;
                response
                    .headers_mut()
                    .set("content-type", "application/json")?;
                Ok(response)
            }
            Err(error) => Response::error(error.to_string(), 502),
        }
    }

    async fn publish_showcase_2026_route(req: Request, env: Env) -> worker::Result<Response> {
        let expected = match binding_string(&env, "ADMIN_TOKEN") {
            Ok(value) => value,
            Err(_) => return Response::error("admin token not configured", 500),
        };
        let presented = req
            .headers()
            .get("authorization")
            .ok()
            .flatten()
            .and_then(|value| value.strip_prefix("Bearer ").map(|s| s.to_string()))
            .unwrap_or_default();
        if presented.is_empty() || !constant_time_eq(presented.as_bytes(), expected.as_bytes()) {
            return Response::error("unauthorized", 401);
        }

        let dry_run = req
            .url()
            .ok()
            .map(|url| {
                url.query_pairs().any(|(key, value)| {
                    key == "dry_run" && matches!(value.as_ref(), "" | "1" | "true")
                })
            })
            .unwrap_or(false);

        let snapshot = match embedded_showcase_2026() {
            Ok(snapshot) => snapshot,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let clock = SystemClock;

        if !dry_run && snapshot.status != ShowcaseStatus::Final {
            return Response::error(
                "cannot publish 2026 showcase while snapshot status is preview",
                409,
            );
        }

        if !dry_run && clock.now() < snapshot.period_end_utc {
            return Response::error(
                format!(
                    "cannot publish 2026 showcase before period_end_utc ({})",
                    snapshot.period_end_utc
                ),
                409,
            );
        }

        let nsec = match binding_string(&env, "NOSTR_ISSUER_NSEC") {
            Ok(value) => value,
            Err(_) => return Response::error("issuer nsec not configured", 500),
        };
        let relay_url = binding_string(&env, "DIVINE_RELAY_URL")
            .unwrap_or_else(|_| "wss://relay.divine.video".into());
        let publisher = match WasmRelayClient::new(relay_url, &nsec) {
            Ok(client) => client,
            Err(error) => return Response::error(error.to_string(), 500),
        };
        let issuer_pubkey = publisher.public_key();

        let discord_webhook_url = match optional_nonempty_binding(&env, "DISCORD_WEBHOOK_URL") {
            Some(value) => value,
            None if dry_run => String::new(),
            None => return Response::error("discord webhook url not configured", 500),
        };
        let discord = WasmDiscordClient::new(discord_webhook_url);

        let (engagement_enabled, campaigns) = engagement_client_from_env(&env);
        let database = env.d1("DB")?;
        let repository = D1AwardRepository::new(database);

        if !dry_run {
            match repository
                .claim_showcase_release(clock.now(), true, engagement_enabled)
                .await
            {
                Ok(true) => {}
                Ok(false) => {
                    return Response::error(
                        "showcase release recently active, retry in 20 minutes",
                        409,
                    )
                }
                Err(_) => return Response::error("could not claim showcase release", 500),
            }
        }

        match publish_showcase_2026(
            &snapshot,
            &issuer_pubkey,
            dry_run,
            SHOWCASE_2026_PUBLIC_URL,
            engagement_enabled,
            &clock,
            &repository,
            &publisher,
            &discord,
            &campaigns,
        )
        .await
        {
            Ok(outcome) => {
                let body = match serde_json::to_string(&outcome) {
                    Ok(body) => body,
                    Err(error) => return Response::error(error.to_string(), 500),
                };
                let mut response = Response::ok(body)?;
                response
                    .headers_mut()
                    .set("content-type", "application/json")?;
                response
                    .headers_mut()
                    .set("cache-control", "no-store, max-age=0")?;
                Ok(response)
            }
            Err(error) => {
                let status = match error {
                    AppError::Config(_) | AppError::Repository(_) => 500,
                    _ => 502,
                };
                Response::error(error.to_string(), status)
            }
        }
    }

    #[derive(serde::Deserialize)]
    struct RecordReelMp4Request {
        reel_mp4_url: String,
    }

    async fn record_award_reel_mp4_route(mut req: Request, env: Env) -> worker::Result<Response> {
        if optional_nonempty_binding(&env, "ADMIN_TOKEN").is_none() {
            return Response::error("admin token not configured", 500);
        }
        if !is_authorized_admin(&req, &env) {
            return Response::error("unauthorized", 401);
        }

        let path = req.path();
        let Some((award_slug, period_key)) = parse_admin_award_reel_mp4_path(path.as_str()) else {
            return not_found_no_store();
        };

        let body_text = match req.text().await {
            Ok(text) => text,
            Err(_) => return Response::error("invalid request body", 400),
        };
        let payload: RecordReelMp4Request = match serde_json::from_str(&body_text) {
            Ok(payload) => payload,
            Err(_) => return Response::error("invalid JSON payload", 400),
        };
        let validated_url = match validate_reel_mp4_url(&payload.reel_mp4_url) {
            Ok(url) => url,
            Err(error) => return Response::error(error.to_string(), 400),
        };

        let database = env.d1("DB")?;
        let repository = D1AwardRepository::new(database);
        match repository
            .record_reel_mp4_url(award_slug, period_key, &validated_url)
            .await
        {
            Ok(true) => {
                let body = serde_json::json!({
                    "updated": true,
                    "award_slug": award_slug,
                    "period_key": period_key,
                    "reel_mp4_url": validated_url,
                })
                .to_string();
                let mut response = Response::ok(body)?;
                response
                    .headers_mut()
                    .set("content-type", "application/json")?;
                response
                    .headers_mut()
                    .set("cache-control", "no-store, max-age=0")?;
                Ok(response)
            }
            Ok(false) => not_found_no_store(),
            Err(error) => Response::error(error.to_string(), 500),
        }
    }

    fn optional_nonempty_binding(env: &Env, name: &str) -> Option<String> {
        binding_string(env, name)
            .ok()
            .filter(|value| !value.trim().is_empty())
    }

    fn engagement_client_from_env(env: &Env) -> (bool, EngagementCampaignClient) {
        match (
            optional_nonempty_binding(env, "ENGAGEMENT_API_BASE_URL"),
            optional_nonempty_binding(env, "ENGAGEMENT_ACCESS_CLIENT_ID"),
            optional_nonempty_binding(env, "ENGAGEMENT_ACCESS_CLIENT_SECRET"),
        ) {
            (Some(base_url), Some(client_id), Some(client_secret)) => (
                true,
                EngagementCampaignClient::Active(Box::new(WasmCampaignClient::new(
                    base_url,
                    client_id,
                    client_secret,
                ))),
            ),
            _ => (
                false,
                EngagementCampaignClient::Disabled(NoopCampaignClient),
            ),
        }
    }

    fn is_authorized_admin(req: &Request, env: &Env) -> bool {
        let Some(expected) = optional_nonempty_binding(env, "ADMIN_TOKEN") else {
            return false;
        };
        let presented = req
            .headers()
            .get("authorization")
            .ok()
            .flatten()
            .and_then(|value| value.strip_prefix("Bearer ").map(|s| s.to_string()))
            .unwrap_or_default();
        !presented.is_empty() && constant_time_eq(presented.as_bytes(), expected.as_bytes())
    }

    fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut diff: u8 = 0;
        for (x, y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }
}
