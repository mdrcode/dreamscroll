use std::sync::Arc;

use axum::{Router, extract::DefaultBodyLimit, middleware, routing::get, routing::post};
use axum_login::{AuthManagerLayerBuilder, login_required};
use tera::Tera;
use tower_http::services::{ServeDir, ServeFile};
use tower_sessions::SessionManagerLayer;

use crate::{api, auth, sse, task, telemetry};

use super::static_cache::{
    manifest_cache_headers, service_worker_cache_headers, static_asset_cache_headers,
};
use super::*;

fn load_templates() -> Result<Tera, tera::Error> {
    let mut tera = Tera::new();
    // Enforce autoescaping for all HTML templates, to prevent XSS
    tera.autoescape_on(vec![".html.tera"]);
    tera.register_filter("urlencode", tera_contrib::urlencode::urlencode);
    tera.load_from_glob("web/v2/templates/**/*.tera")?;
    Ok(tera)
}

pub fn make_ui_router(
    user_api: api::UserApiClient,
    task_master: Arc<task::TaskMaster>,
    server_events: tokio::sync::broadcast::Sender<sse::ServerEvent>,
    shutdown: tokio::sync::watch::Receiver<bool>,
    auth_backend: auth::WebAuthBackend,
    session_layer: SessionManagerLayer<impl tower_sessions::SessionStore + Clone>,
    max_upload_bytes: usize,
) -> Router {
    let tera = load_templates().expect("Failed to load v2 templates");
    tracing::info!("Loaded v2 tera templates");

    let static_asset_version = std::env::var("K_REVISION")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            let mut hasher = blake3::Hasher::new();
            // MUST OMIT sw.js: its stable URL is no-cache so browsers
            // can discover service-worker updates.
            for path in [
                "web/v2/static/app-icon-192x192.png",
                "web/v2/static/app-icon-512x512.png",
                "web/v2/static/app-icon.svg",
                "web/v2/static/dreamscroll-v2.css",
                "web/v2/static/favicon-32x32.png",
                "web/v2/static/manifest.webmanifest",
                "web/v2/static/webui-v2.js",
            ] {
                if let Ok(contents) = std::fs::read(path) {
                    hasher.update(&contents);
                }
            }
            format!(
                "{}-{}",
                env!("CARGO_PKG_VERSION"),
                &hasher.finalize().to_hex()[..12]
            )
        });

    let status_catchup = task_master.status_catchup();
    let state = Arc::new(WebState {
        user_api,
        task_master,
        status_catchup,
        server_events,
        shutdown,
        tera,
        static_asset_version,
        max_upload_bytes,
    });

    let auth_layer = AuthManagerLayerBuilder::new(auth_backend, session_layer).build();

    let routes_open = Router::new()
        .route("/login", get(r_login_page::get).post(r_auth::login_post))
        .route_service(
            "/manifest.webmanifest",
            tower::ServiceBuilder::new()
                .layer(middleware::from_fn(manifest_cache_headers))
                .service(ServeFile::new("web/v2/static/manifest.webmanifest")),
        )
        .route_service(
            "/sw.js",
            tower::ServiceBuilder::new()
                .layer(middleware::from_fn(service_worker_cache_headers))
                .service(ServeFile::new("web/v2/static/sw.js")),
        );

    #[cfg(debug_assertions)]
    let routes_open = routes_open.route("/_dev/session/{username}", get(r_dev_session::get));

    let routes_open = routes_open.layer(auth_layer.clone());

    let routes_protected = Router::new()
        .route("/", get(r_feed::page))
        .route("/archived", get(r_archived::page))
        .route("/capture/{id}", get(r_capture::get))
        .route("/capture/{id}/illuminate", post(r_capture::illuminate))
        .route("/capture/{id}/archive", post(r_capture::archive))
        .route("/capture/{id}/unarchive", post(r_capture::unarchive))
        .route("/entity/{id}", get(r_entity::get))
        .route(
            "/capture/{id}/illumination",
            get(r_illumination::detail_fragments),
        )
        .route("/capture/{id}/related/previews", get(r_related::previews))
        .route("/feed", get(r_feed::fragment))
        .route(
            "/feed/capture/{id}/illumination",
            get(r_illumination::feed_fragment),
        )
        .route("/events", get(r_events::get))
        .route(
            "/annotation/{capture_id}",
            get(r_annotation::block).post(r_annotation::set),
        )
        .route("/annotation/{capture_id}/form", get(r_annotation::form))
        .route(
            "/annotation/{capture_id}/soft-delete",
            post(r_annotation::soft_delete),
        )
        .route("/command", post(r_command::post))
        .route("/upload", post(r_upload::post))
        .route("/logout", post(r_auth::logout_post))
        .layer(login_required!(auth::WebAuthBackend, login_url = "/login"))
        .layer(auth_layer);

    let mut router = Router::new()
        .merge(routes_protected)
        .merge(routes_open)
        .with_state(state);

    router = router.nest_service(
        "/static",
        tower::ServiceBuilder::new()
            .layer(middleware::from_fn(static_asset_cache_headers))
            .service(ServeDir::new("web/v2/static")),
    );
    router = router.layer(DefaultBodyLimit::max(max_upload_bytes));
    router = telemetry::add_axum_trace_propagation(router);
    router
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::load_templates;

    #[test]
    fn feed_footer_keeps_reilluminate_contextual() {
        let tera = load_templates().expect("all v2 templates should load");
        let render = |capture: serde_json::Value, always: bool| {
            let mut context = tera::Context::new();
            context.insert("capture", &capture);
            context.insert("always_show_reilluminate", &always);
            tera.render("partials/cards/annotation_footer_note.html.tera", &context)
                .expect("footer note should render")
        };

        // The detail surface renders the action in its middle slot instead.
        let html = render(
            json!({"id": 7, "annotation": null, "illuminations": [{}]}),
            true,
        );
        assert!(html.contains("add note"));
        assert!(!html.contains("data-reilluminate"));

        let html = render(
            json!({"id": 7, "annotation": {"content": "a note"}, "illuminations": [{}]}),
            true,
        );
        assert!(!html.contains("add note"));
        assert!(!html.contains("data-reilluminate"));

        let html = render(
            json!({"id": 7, "annotation": {"content": "a note"}, "illuminations": [{}]}),
            false,
        );
        assert!(html.contains("data-reilluminate"));
        assert!(!html.contains("add note"));

        let html = render(
            json!({"id": 7, "annotation": null, "illuminations": [{}]}),
            false,
        );
        assert!(html.contains("add note"));
        assert!(!html.contains("data-reilluminate"));

        let html = render(
            json!({"id": 7, "annotation": null, "illuminations": []}),
            false,
        );
        assert!(html.contains("add note"));
        assert!(html.contains("data-reilluminate-retry"));
    }

    #[test]
    fn feed_partial_carries_the_watermark_token() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("watermark", &"810.806.13");
        context.insert("cards", &Vec::<serde_json::Value>::new());

        let html = tera
            .render("partials/feed.html.tera", &context)
            .expect("feed partial should render");

        assert!(
            html.contains(r#"data-watermark="810.806.13""#),
            "the client presents this token on every reconnect"
        );
    }

    #[test]
    fn capture_detail_centers_reilluminate_and_keeps_add_note_right() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("static_asset_version", &"test");
        context.insert("max_upload_bytes", &12_582_912usize);
        context.insert("page_kind", &"capture_detail");
        context.insert("feed_content_mode", &"detail");
        context.insert("page_snapshot_at", &"2026-10-22T12:00:00Z");
        context.insert("show_archive_actions", &true);
        context.insert("archive_return_to", &"/capture/7");
        context.insert("always_show_reilluminate", &true);
        context.insert(
            "capture",
            &json!({
                "id": 7,
                "medias": [{ "url": "https://example.com/image.jpg", "storage_uuid": "abc" }],
                "illuminations": [{
                    "observed_entities": [],
                    "suggested_searches": []
                }],
                "annotation": null,
                "created_at": "2026-10-22T12:00:00Z",
                "created_at_human": "now"
            }),
        );

        let html = tera.render("capture.html.tera", &context).unwrap();
        let middle = html.find("card-footer__middle").expect("middle slot");
        let button = html.find("data-reilluminate").expect("rerun action");
        let note = html.find("annotation-footer-note-7").expect("footer note");

        assert!(
            middle < button && button < note,
            "the action sits between archive and the footer note"
        );
        assert!(html.contains(">re-illuminate</button>"));
        let note_html = &html[note..];
        assert!(note_html.contains("add note"));
        assert!(!note_html.contains("data-reilluminate"));
    }

    #[test]
    fn html_templates_escape_untrusted_content() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert(
            "capture",
            &serde_json::json!({
                "id": 7,
                "annotation": { "content": "<script>alert(1)</script>" }
            }),
        );

        let rendered = tera
            .render("partials/cards/annotation_block.html.tera", &context)
            .expect("annotation block should render");

        assert!(rendered.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }

    #[test]
    fn illumination_fragments_render_without_capture_chrome() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("page_snapshot_at", &"2026-10-22T12:00:00Z");
        context.insert(
            "capture",
            &serde_json::json!({
                "id": 7,
                "illuminations": [{
                    "summary": "Summary text",
                    "details": "Details text",
                    "observed_entities": [{
                        "id": 11,
                        "type": "real_person",
                        "name": "Ada Lovelace",
                        "description": "Mathematician",
                        "search_query": "Ada Lovelace",
                        "platform_link": null
                    }],
                    "suggested_searches": ["Ada Lovelace"]
                }]
            }),
        );

        let feed = tera
            .render("partials/cards/capture_illumination.html.tera", &context)
            .expect("feed illumination should render");
        assert!(feed.contains("id=\"capture-illumination-7\""));
        assert!(feed.contains("data-has-illumination=\"true\""));
        assert!(feed.contains("Ada Lovelace"));
        assert!(feed.contains("href=\"/entity/11\""));
        assert!(feed.contains("aria-controls=\"capture-details-7\""));
        assert!(feed.contains("id=\"capture-details-7\""));
        assert!(!feed.contains("annotation-block"));

        let detail = tera
            .render("partials/cards/detail_illumination.html.tera", &context)
            .expect("detail illumination should render");
        assert!(detail.contains("Summary text"));
        assert!(detail.contains("<details"));
        assert!(detail.contains("capture-card__details-disclosure"));
        assert!(detail.contains("Details text"));
        assert!(!detail.contains("Ada Lovelace"));

        context.insert("oob", &true);
        let metadata = tera
            .render("partials/cards/capture_metadata.html.tera", &context)
            .expect("detail metadata should render");
        assert!(metadata.contains("id=\"capture-metadata-7\""));
        assert!(metadata.contains("hx-swap-oob=\"outerHTML\""));
        assert!(metadata.contains("Ada Lovelace"));
        assert!(metadata.contains("href=\"/entity/11\""));
        assert!(metadata.contains("Related Searches"));
        assert!(!metadata.contains("metadata-card"));

        let mut empty_context = tera::Context::new();
        empty_context.insert("page_snapshot_at", &"2026-10-22T12:00:00Z");
        empty_context.insert(
            "capture",
            &serde_json::json!({ "id": 8, "illuminations": [] }),
        );
        let empty_feed = tera
            .render(
                "partials/cards/capture_illumination.html.tera",
                &empty_context,
            )
            .expect("empty feed illumination should render");
        assert!(empty_feed.contains("data-has-illumination=\"false\""));
        let empty_detail = tera
            .render(
                "partials/cards/detail_illumination.html.tera",
                &empty_context,
            )
            .expect("empty detail illumination should render");
        assert!(empty_detail.contains("data-has-illumination=\"false\""));
    }

    #[test]
    fn page_layouts_use_explicit_page_kind() {
        let tera = load_templates().expect("all v2 templates should load");

        let mut feed = tera::Context::new();
        feed.insert("static_asset_version", &"test");
        feed.insert("max_upload_bytes", &12_582_912usize);
        feed.insert("page_kind", &"feed");
        feed.insert("feed_content_mode", &"timeline");
        feed.insert("query", &"");
        feed.insert("cards", &serde_json::json!([]));
        let feed = tera.render("index.html.tera", &feed).unwrap();
        assert!(feed.contains("data-page-kind=\"feed\""));
        assert!(feed.contains("data-max-upload-bytes=\"12582912\""));
        assert!(feed.contains("hx-get=\"/feed\""));
        assert!(feed.contains("id=\"file-upload-form\""));
        assert!(feed.contains("aria-label=\"Search captures\""));

        let mut detail = tera::Context::new();
        detail.insert("static_asset_version", &"test");
        detail.insert("max_upload_bytes", &12_582_912usize);
        detail.insert("page_kind", &"capture_detail");
        detail.insert("feed_content_mode", &"detail");
        detail.insert("page_snapshot_at", &"2026-10-22T12:00:00Z");
        detail.insert("show_archive_actions", &true);
        detail.insert("archive_return_to", &"/capture/7");
        detail.insert(
            "capture",
            &serde_json::json!({
                "id": 7,
                "medias": [{ "url": "https://example.com/image.jpg", "storage_uuid": "abc" }],
                "illuminations": [],
                "annotation": null,
                "created_at": "2026-10-22T12:00:00Z",
                "created_at_human": "now"
            }),
        );
        let detail = tera.render("capture.html.tera", &detail).unwrap();
        assert!(detail.contains("data-page-kind=\"capture_detail\""));
        assert!(detail.contains("data-capture-id=\"7\""));
        assert!(!detail.contains("hx-get=\"/feed\""));
        assert!(detail.contains("action=\"/capture/7/archive\""));

        let mut account = tera::Context::new();
        account.insert("static_asset_version", &"test");
        account.insert("max_upload_bytes", &12_582_912usize);
        account.insert("page_kind", &"account");
        account.insert("csrf_token", &"token");
        account.insert("already_logged_in", &false);
        let account = tera.render("login.html.tera", &account).unwrap();
        assert!(account.contains("data-page-kind=\"account\""));
        assert!(!account.contains("header-search-form"));
        assert!(!account.contains("file-upload-form"));
        assert!(!account.contains("webui-v2.js"));
    }

    #[test]
    fn archived_page_lists_archived_captures_with_unarchive_action() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("static_asset_version", &"test");
        context.insert("max_upload_bytes", &12_582_912usize);
        context.insert("page_kind", &"feed");
        context.insert("page_title", &"dreamscroll - archived");
        context.insert("feed_heading", &"Archived");
        context.insert("feed_empty_message", &"No archived captures.");
        context.insert("feed_content_mode", &"archived");
        context.insert("show_archive_actions", &true);
        context.insert("archive_return_to", &"/archived");
        context.insert("page_snapshot_at", &"2026-10-22T12:00:00Z");
        context.insert(
            "cards",
            &serde_json::json!([{
                "kind": "capture",
                "capture": {
                    "id": 9,
                    "medias": [{ "url": "https://example.com/image.jpg", "storage_uuid": "abc" }],
                    "illuminations": [],
                    "annotation": null,
                    "archived_at": "2026-10-21T12:00:00Z",
                    "created_at": "2026-10-20T12:00:00Z",
                    "created_at_human": "yesterday"
                }
            }]),
        );

        let rendered = tera.render("index.html.tera", &context).unwrap();

        assert!(rendered.contains("<title>dreamscroll - archived</title>"));
        assert!(rendered.contains("action=\"/capture/9/unarchive\""));
        assert!(rendered.contains("name=\"next\" value=\"/archived\""));
        assert!(!rendered.contains("action=\"/capture/9/archive\""));

        let mut empty = tera::Context::new();
        empty.insert("static_asset_version", &"test");
        empty.insert("max_upload_bytes", &12_582_912usize);
        empty.insert("page_kind", &"feed");
        empty.insert("feed_content_mode", &"archived");
        empty.insert("feed_empty_message", &"No archived captures.");
        empty.insert("cards", &serde_json::json!([]));
        let empty = tera.render("index.html.tera", &empty).unwrap();
        assert!(empty.contains("No archived captures."));
        assert!(!empty.contains("No cards to show."));
    }

    #[test]
    fn entity_page_renders_occurrence_and_source_capture() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("static_asset_version", &"test");
        context.insert("max_upload_bytes", &12_582_912usize);
        context.insert("page_kind", &"entity_detail");
        context.insert(
            "entity",
            &serde_json::json!({
                "id": 11,
                "capture_id": 7,
                "name": "Ada Lovelace",
                "type": "real_person",
                "description": "Pioneer of computing",
                "search_query": "Ada Lovelace mathematician",
                "platform_link": {
                    "platform": "x_twitter",
                    "handle": "@ada",
                    "display_name": "Ada"
                }
            }),
        );
        context.insert(
            "capture",
            &serde_json::json!({
                "id": 7,
                "medias": [{ "url": "https://example.com/image.jpg" }],
                "illuminations": [{ "summary": "Source capture summary" }],
                "created_at_human": "just now"
            }),
        );
        context.insert(
            "siblings",
            &serde_json::json!([{
                "id": 12,
                "name": "Charles Babbage",
                "type": "real_person",
                "description": "Mathematician"
            }]),
        );
        context.insert("co_occurrences", &serde_json::json!([]));

        let rendered = tera.render("entity.html.tera", &context).unwrap();

        assert!(rendered.contains("data-page-kind=\"entity_detail\""));
        assert!(rendered.contains("Entity occurrence"));
        assert!(rendered.contains("Not linked to the graph yet"));
        assert!(rendered.contains("Ada Lovelace"));
        assert!(rendered.contains("Pioneer of computing"));
        assert!(
            rendered.contains("https://www.google.com/search?q=Ada%20Lovelace%20mathematician")
        );
        assert!(rendered.contains("href=\"/capture/7\""));
        assert!(rendered.contains("Source capture summary"));
        assert!(rendered.contains("href=\"/entity/12\""));
        assert!(rendered.contains("Charles Babbage"));
        assert!(!rendered.contains("annotation-block"));
    }

    #[test]
    fn entity_page_renders_the_linked_entity_as_the_subject() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert("static_asset_version", &"test");
        context.insert("max_upload_bytes", &12_582_912usize);
        context.insert("page_kind", &"entity_detail");
        context.insert("platform_identity", &true);
        context.insert(
            "entity",
            &serde_json::json!({
                "id": 11,
                "capture_id": 7,
                "name": "Ada Lovelace",
                "type": "real_person",
                "description": "Pioneer of computing",
                "search_query": "Ada Lovelace mathematician",
                "knowledge_entity": {
                    "id": 3,
                    "name": "Ada Lovelace",
                    "entity_type": "real_person",
                    "status": "identified",
                    "confidence": 0.93,
                    "alt_names": ["Augusta Ada King"],
                    "platform": "x_twitter",
                    "platform_handle": "ruiruicamovi",
                    "platform_display_name": "るい",
                    "identities": [{
                        "scheme": "x_twitter",
                        "external_id": "ruiruicamovi",
                        "provider": "illuminator",
                        "method": "platform_link"
                    }, {
                        "scheme": "wikidata",
                        "external_id": "Q7259",
                        "provider": "wikidata",
                        "method": "exact_label",
                        "confidence": 0.93
                    }]
                }
            }),
        );
        context.insert(
            "capture",
            &serde_json::json!({
                "id": 7,
                "medias": [{ "url": "https://example.com/image.jpg" }],
                "illuminations": [{ "summary": "Source capture summary" }],
                "created_at_human": "just now"
            }),
        );
        context.insert(
            "descriptions",
            &serde_json::json!(["Pioneer of computing", "Mathematician"]),
        );
        context.insert(
            "occurrences",
            &serde_json::json!([
                {
                    "id": 7,
                    "thumbnail_url": "https://example.com/image.jpg",
                    "summary": "Source capture summary",
                    "created_at_human": "just now",
                    "observation_id": 11
                },
                {
                    "id": 9,
                    "thumbnail_url": "https://example.com/other.jpg",
                    "summary": "Another capture",
                    "created_at_human": "last week",
                    "observation_id": 12
                }
            ]),
        );
        context.insert("siblings", &serde_json::json!([]));
        context.insert(
            "co_occurrences",
            &serde_json::json!([{
                "id": 13,
                "type": "real_person",
                "name": "Grace Hopper",
                "knowledge_entity": {
                    "id": 9,
                    "name": "Grace Hopper",
                    "entity_type": "real_person",
                    "status": "identified",
                    "identities": []
                }
            }]),
        );

        let rendered = tera.render("entity.html.tera", &context).unwrap();

        assert!(
            rendered.contains("[real_person]"),
            "the type sits beside the name"
        );
        assert!(
            rendered.contains("pill--search") && rendered.contains("entity-card__links"),
            "canonical search leads the single links row"
        );
        assert!(
            rendered.contains("#11"),
            "the footer identifies the occurrence by number"
        );
        assert!(
            rendered.contains("https://www.wikidata.org/wiki/Q7259"),
            "a Wikidata identity links out"
        );
        assert!(
            rendered.contains("https://x.com/ruiruicamovi")
                && rendered.contains("るい · @ruiruicamovi"),
            "the platform identity links to X with the display name first"
        );
        assert_eq!(
            rendered.matches("x_twitter").count(),
            1,
            "the platform presence and identity render as one chip"
        );
        assert!(
            !rendered.contains("Augusta Ada King"),
            "alternate names are retrieval surfaces, not identity chips"
        );
        assert!(
            rendered.contains("Occurs With")
                && rendered.contains("href=\"/entity/13\"")
                && rendered.contains("Grace Hopper"),
            "co-occurrences from other readings join the same section"
        );
        assert!(
            !rendered.contains("This capture said"),
            "the separate evidence section is gone"
        );
        assert!(
            rendered.contains("entity-card__descriptions")
                && rendered.contains("Pioneer of computing")
                && rendered.contains("Mathematician"),
            "every reading of the description is listed"
        );
        assert!(
            !rendered.contains("Observation description:"),
            "the old single-line label is gone"
        );
        assert!(
            rendered.contains("href=\"/capture/9\"") && rendered.contains("Another capture"),
            "other occurrences open their capture"
        );
        assert!(
            rendered.contains("related-captures__grid"),
            "occurrences use the capture-detail gallery layout"
        );
        assert!(
            rendered.contains("aria-current=\"page\""),
            "the opened occurrence is marked"
        );
        assert!(
            !rendered.contains("Not linked to the graph yet"),
            "a linked page is never cold"
        );

        // One reading is a plain paragraph; only multiple readings become a list.
        context.insert("descriptions", &serde_json::json!(["only one reading"]));
        let single = tera.render("entity.html.tera", &context).unwrap();
        assert!(single.contains("only one reading"));
        assert!(
            !single.contains("entity-card__descriptions"),
            "a lone reading is not bulleted"
        );
    }

    #[test]
    fn spark_card_renders_cluster_links_and_capture_previews() {
        let tera = load_templates().expect("all v2 templates should load");
        let mut context = tera::Context::new();
        context.insert(
            "card",
            &serde_json::json!({
                "spark": {
                    "created_at": "2026-10-22T12:00:00Z",
                    "created_at_human": "just now",
                    "meta": null,
                    "spark_clusters": [{
                        "title": "Test cluster",
                        "summary": "Cluster summary",
                        "spark_links": [{
                            "url": "https://example.com",
                            "commentary": "Link commentary"
                        }],
                        "capture_previews": [{
                            "id": 42,
                            "thumbnail_url": "https://example.com/image.jpg",
                            "summary": "Capture summary"
                        }]
                    }]
                }
            }),
        );

        let rendered = tera
            .render("partials/cards/spark.html.tera", &context)
            .expect("spark card should render");

        assert!(rendered.contains("Test cluster"));
        assert!(rendered.contains("href=\"https://example.com\""));
        assert!(rendered.contains("Link commentary"));
        assert!(rendered.contains("href=\"/capture/42\""));
        assert!(rendered.contains("https://example.com/image.jpg"));
    }
}
