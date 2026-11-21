use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::{Query, State},
    response::sse::{Event, Sse},
};
use axum_login::AuthSession;
use futures_util::StreamExt;
use serde::Deserialize;

use crate::{api, auth, sse};

use super::WebState;

// Clients cannot observe SSE keep-alive comments, so send a named liveness event.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(20);
const MAX_STREAM_LIFETIME: Duration = Duration::from_secs(3 * 60);
// A blended feed renders at most 100 cards; each ID becomes a bind parameter.
const MAX_CATCHUP_ENTITIES: usize = 200;

#[derive(Debug, Deserialize)]
pub struct CatchupParams {
    // `StatusCatchup::events` is generic over entity type; this query parameter
    // is capture-only until another entity needs catch-up. Expanding it
    // (for example, URL-encoded JSON like
    // `catchup=[{"entity_type":"capture","ids":[5,6,7]}]`) is premature until then.
    capture_ids: Option<String>,
    watermark: Option<String>,
}

pub async fn get(
    auth: AuthSession<auth::WebAuthBackend>,
    State(state): State<Arc<WebState>>,
    Query(params): Query<CatchupParams>,
) -> Result<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>, api::ApiError> {
    let user = auth
        .user
        .expect("protected route; user must be authenticated");

    // Immediately subscribe so we don't miss events while doing catch-up
    let server_events_rx = state.server_events.subscribe();

    let catchup_capture_ids = parse_capture_ids(params.capture_ids.as_deref())?;
    let catchup_events = if catchup_capture_ids.is_empty() {
        None
    } else {
        catchup_or_skip(
            state
                .status_catchup
                .events(user.user_id(), "capture", &catchup_capture_ids)
                .await,
        )
    };

    let mut initial: Vec<sse::http::HttpStreamItem> = catchup_events
        .unwrap_or_default()
        .into_iter()
        .map(sse::http::HttpStreamItem::TaskStatus)
        .collect();

    // The page sends the token from its last render. If it differs from the
    // user's current watermark, queue a `user_watermark` frame so the client can
    // refresh the surface it is showing.
    if let Some(rendered_token) = params.watermark.as_deref()
        && let Some(update) = watermark_update(
            rendered_token,
            state.user_api.watermark().current(user.user_id()).await,
            user.user_id(),
        )
    {
        initial.push(sse::http::HttpStreamItem::UserWatermark(update));
    }

    let event_stream = sse::http::make_sse_stream(
        user.user_id(),
        initial,
        server_events_rx,
        state.shutdown.clone(),
        tokio::time::Instant::now() + MAX_STREAM_LIFETIME, // deadline
        HEARTBEAT_INTERVAL,
    )
    .map(|item| Ok::<_, Infallible>(item.into()));

    Ok(Sse::new(event_stream))
}

/// Compare the token embedded in the page's last render against the current one.
///
/// The client only echoes this value; it never computes or stores a newer one.
/// Called only when the page sent it — a page with no feed (capture detail, old
/// client) never runs the query. A failed comparison degrades to
/// live-only for the same reason task-status catch-up does.
fn watermark_update(
    rendered_token: &str,
    current: Result<api::Watermark, api::ApiError>,
    user_id: i32,
) -> Option<sse::WatermarkUpdate> {
    match current {
        Ok(current) if current.token != rendered_token => Some(sse::WatermarkUpdate::from_user(
            user_id,
            current.token,
            current.at,
        )),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(
                error = ?error,
                "Watermark catch-up failed; continuing without user-watermark"
            );
            None
        }
    }
}

/// A failed catch-up must not fail the stream.
///
/// EventSource does not retry a non-200 response, so returning an error here
/// would close the page's only source of live status until the user interacts.
/// Live-only delivery is strictly better than a dead stream.
fn catchup_or_skip(
    result: Result<Vec<sse::TaskStatusUpdate>, api::ApiError>,
) -> Option<Vec<sse::TaskStatusUpdate>> {
    match result {
        Ok(events) => Some(events),
        Err(error) => {
            tracing::warn!(
                error = ?error,
                "Status catch-up failed; continuing with live events only"
            );
            None
        }
    }
}

fn parse_capture_ids(raw: Option<&str>) -> Result<Vec<i32>, api::ApiError> {
    let Some(raw) = raw.filter(|value| !value.is_empty()) else {
        return Ok(Vec::new());
    };

    let mut ids = Vec::new();
    for value in raw.split(',') {
        let id = value.parse::<i32>().map_err(|error| {
            api::ApiError::bad_request(anyhow::anyhow!(
                "invalid capture_ids value {value:?}: {error}"
            ))
        })?;
        if id <= 0 {
            return Err(api::ApiError::bad_request(anyhow::anyhow!(
                "capture_ids must contain positive IDs"
            )));
        }
        if !ids.contains(&id) {
            ids.push(id);
        }
        if ids.len() > MAX_CATCHUP_ENTITIES {
            return Err(api::ApiError::bad_request(anyhow::anyhow!(
                "capture_ids accepts at most {MAX_CATCHUP_ENTITIES} IDs"
            )));
        }
    }

    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_catchup_degrades_to_live_only() {
        assert!(
            catchup_or_skip(Err(api::ApiError::internal(anyhow::anyhow!(
                "pool timeout"
            ))))
            .is_none(),
            "a non-200 response closes EventSource, so catch-up failure must not fail the stream"
        );
    }

    fn watermark(token: &str) -> api::Watermark {
        api::Watermark {
            token: token.to_string(),
            at: chrono::Utc::now(),
        }
    }

    #[test]
    fn a_matching_watermark_emits_no_frame() {
        assert!(watermark_update("1.1.0", Ok(watermark("1.1.0")), 7).is_none());
    }

    #[test]
    fn a_stale_watermark_emits_the_current_token() {
        let update = watermark_update("1.1.0", Ok(watermark("2.1.0")), 7)
            .expect("a changed feed must produce a frame");
        assert_eq!(update.payload.watermark, "2.1.0");
        assert_eq!(update.entity_owner_id, Some(7));
    }

    #[test]
    fn a_failed_watermark_check_degrades_to_live_only() {
        assert!(
            watermark_update(
                "1.1.0",
                Err(api::ApiError::internal(anyhow::anyhow!("pool timeout"))),
                7,
            )
            .is_none()
        );
    }

    #[test]
    fn capture_ids_are_capped() {
        let at_limit = (1..=MAX_CATCHUP_ENTITIES as i32)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            parse_capture_ids(Some(&at_limit)).unwrap().len(),
            MAX_CATCHUP_ENTITIES
        );

        let over_limit = (1..=MAX_CATCHUP_ENTITIES as i32 + 1)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        assert!(
            parse_capture_ids(Some(&over_limit)).is_err(),
            "an unbounded list becomes unbounded bind parameters"
        );
    }

    #[test]
    fn capture_ids_are_optional_deduplicated_and_positive() {
        assert_eq!(parse_capture_ids(None).unwrap(), Vec::<i32>::new());
        assert_eq!(parse_capture_ids(Some("")).unwrap(), Vec::<i32>::new());
        assert_eq!(parse_capture_ids(Some("12,7,12")).unwrap(), vec![12, 7]);
        assert!(parse_capture_ids(Some("12,nope")).is_err());
        assert!(parse_capture_ids(Some("0")).is_err());
        assert!(parse_capture_ids(Some("12,")).is_err());
    }

    #[test]
    fn catchup_row_with_unknown_status_is_skipped() {
        let mut row = crate::model::task_run::task_run_model();
        row.status_code = i32::MAX;

        assert!(sse::TaskStatusUpdate::from_row(&row, None).is_none());
    }
}
