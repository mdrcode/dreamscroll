use axum::{
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
};
use axum_login::AuthSession;
use tower_sessions::{
    Expiry,
    cookie::time::{Duration, OffsetDateTime},
};

use crate::{api, auth};

const SECRET_HEADER: &str = "x-dev-session-secret";
const SESSION_TTL: Duration = Duration::hours(1);

/// Mints an ordinary WebUI session for `username`, gated by `DEV_SESSION_SECRET`.
/// Debug builds only; the route is absent from release builds.
pub async fn get(
    Path(username): Path<String>,
    headers: HeaderMap,
    mut auth: AuthSession<auth::WebAuthBackend>,
) -> Result<Response, api::ApiError> {
    if !request_has_dev_secret(&headers) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    let Some(user) = auth
        .backend
        .dev_session_user(&username)
        .await
        .map_err(|error| api::ApiError::internal(anyhow::anyhow!("dev session lookup: {error}")))?
    else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    auth.login(&user).await.map_err(|error| {
        api::ApiError::internal(anyhow::anyhow!("dev session login: {error:?}"))
    })?;
    auth.session.set_expiry(Some(Expiry::AtDateTime(
        OffsetDateTime::now_utc() + SESSION_TTL,
    )));

    Ok(Redirect::to("/").into_response())
}

fn request_has_dev_secret(headers: &HeaderMap) -> bool {
    let Ok(expected) = std::env::var("DEV_SESSION_SECRET") else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }

    headers
        .get(SECRET_HEADER)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|provided| provided == expected)
}
