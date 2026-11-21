use std::sync::Arc;

use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse, Redirect, Response},
};
use axum_login::AuthSession;

use crate::{api, auth};

use super::WebState;

/// Full HTML occurrence page for one knowledge entity.
pub async fn get(
    auth: AuthSession<auth::WebAuthBackend>,
    State(state): State<Arc<WebState>>,
    Path(id): Path<i32>,
) -> Result<Response, api::ApiError> {
    let user = auth.user.unwrap();
    let context_user = user.into();

    let entity = match state.user_api.get_entity(&context_user, id).await {
        Ok(entity) => entity,
        Err(error) if error.http_status_code == axum::http::StatusCode::NOT_FOUND => {
            match state
                .user_api
                .superseded_capture_id(&context_user, id)
                .await?
            {
                Some(capture_id) => {
                    return Ok(Redirect::to(&format!("/capture/{capture_id}")).into_response());
                }
                None => return Err(error),
            }
        }
        Err(error) => return Err(error),
    };
    // All readings of the description, the entity's current one first. The observation's own
    // wording is appended when the projection does not already carry it.
    let descriptions = match &entity.knowledge_entity {
        Some(known) => {
            let mut descriptions = Vec::new();
            if let Some(description) = &known.description {
                descriptions.push(description.clone());
            }
            for description in &known.alt_descriptions {
                if !descriptions.contains(description) {
                    descriptions.push(description.clone());
                }
            }
            if let Some(description) = &entity.description {
                if !descriptions.contains(description) {
                    descriptions.push(description.clone());
                }
            }
            descriptions
        }
        None => Vec::new(),
    };
    let occurrences = match &entity.knowledge_entity {
        Some(known) => {
            state
                .user_api
                .get_entity_occurrences(&context_user, known.id, entity.id)
                .await?
        }
        None => Vec::new(),
    };
    let capture = state
        .user_api
        .get_capture(&context_user, entity.capture_id)
        .await?;

    let siblings: Vec<api::ObservedEntityInfo> = capture
        .illuminations
        .first()
        .map(|illumination| {
            illumination
                .observed_entities
                .iter()
                .filter(|sibling| sibling.id != entity.id)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // One-hop co-occurrences from every reading of the entity, minus what the opened capture
    // already shows as siblings.
    let sibling_entities: Vec<i32> = siblings
        .iter()
        .filter_map(|sibling| sibling.knowledge_entity.as_ref().map(|known| known.id))
        .collect();
    let co_occurrences = match &entity.knowledge_entity {
        Some(known) => {
            state
                .user_api
                .get_entity_co_occurrences(&context_user, known.id, &sibling_entities)
                .await?
        }
        None => Vec::new(),
    };

    let mut context = state.template_context();
    context.insert("page_kind", &"entity_detail");
    context.insert("entity", &entity);
    context.insert("platform_identity", &platform_is_identity(&entity));
    context.insert("descriptions", &descriptions);
    context.insert("capture", &capture);
    context.insert("occurrences", &occurrences);
    context.insert("co_occurrences", &co_occurrences);
    context.insert("siblings", &siblings);

    let rendered = state.render("entity.html.tera", &context)?;

    Ok(Html(rendered).into_response())
}

/// True when the platform presence is also one of the entity's asserted identities, so the page
/// renders one chip instead of two labels for the same handle.
fn platform_is_identity(entity: &api::ObservedEntityInfo) -> bool {
    let Some(known) = &entity.knowledge_entity else {
        return false;
    };
    let platform = known.platform.as_deref().or_else(|| {
        entity
            .platform_link
            .as_ref()
            .map(|link| link.platform.as_str())
    });
    let handle = known.platform_handle.as_deref().or_else(|| {
        entity
            .platform_link
            .as_ref()
            .map(|link| link.handle.as_str())
    });

    match (platform, handle) {
        (Some(platform), Some(handle)) => known
            .identities
            .iter()
            .any(|identity| identity.scheme == platform && identity.external_id == handle),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entity(identities: serde_json::Value) -> api::ObservedEntityInfo {
        serde_json::from_value(json!({
            "id": 1,
            "capture_id": 1,
            "illumination_id": 1,
            "name": "るい",
            "type": "real_person",
            "knowledge_entity": {
                "id": 1,
                "name": "るい",
                "alt_names": ["ruiruicamovi"],
                "entity_type": "real_person",
                "alt_types": [],
                "alt_descriptions": [],
                "alt_search_queries": [],
                "platform": "x_twitter",
                "platform_handle": "ruiruicamovi",
                "platform_display_name": "るい",
                "status": "identified",
                "identities": identities
            }
        }))
        .expect("test entity should decode")
    }

    #[test]
    fn platform_presence_is_an_identity_only_when_the_identity_exists() {
        let matching = json!([{
            "scheme": "x_twitter",
            "external_id": "ruiruicamovi",
            "provider": "illuminator",
            "method": "platform_link"
        }]);
        assert!(platform_is_identity(&entity(matching)));
        assert!(!platform_is_identity(&entity(json!([]))));
    }
}
