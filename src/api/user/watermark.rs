use std::sync::Arc;

use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};

use crate::{api, database, sse};

/// The user-state watermark: a fingerprint of the user's visible state that
/// clients compare to decide whether their page is stale. Never stored — the
/// value *is* the current state, so a missed [`UserWatermark::bump`] only costs
/// latency: the next connect-time catch-up sees the difference and reloads.
///
/// Today the query covers captures and the feed is its first consumer. When it
/// grows (annotations, the discovery module replacing sparks), add the term
/// here and revisit the `bump` call sites.
#[derive(Clone)]
pub struct UserWatermark {
    db: database::DbHandle,
    notifier: Option<Arc<dyn sse::ServerEventNotifier>>,
}

/// One reading of the watermark. The token is opaque; only equality matters.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Watermark {
    pub token: String,
    /// Database clock at the read, so the published event shares the ordering
    /// domain described in `plan/archive/db.md`.
    pub at: DateTime<Utc>,
}

impl UserWatermark {
    pub fn new(
        db: database::DbHandle,
        notifier: Option<Arc<dyn sse::ServerEventNotifier>>,
    ) -> Self {
        Self { db, notifier }
    }

    /// The current feed state: max capture id (inserts), capture count (deletes),
    /// archived count (archive/unarchive).
    pub async fn current(&self, user_id: i32) -> Result<Watermark, api::ApiError> {
        let row = self
            .db
            .conn
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "SELECT CURRENT_TIMESTAMP AS at, \
                        COALESCE(MAX(id), 0) AS max_id, \
                        COUNT(*) AS total, \
                        COUNT(*) FILTER (WHERE archived_at IS NOT NULL) AS archived \
                   FROM captures WHERE user_id = $1",
                [user_id.into()],
            ))
            .await?
            .expect("aggregate over zero rows still returns one row");

        let at: DateTime<Utc> = row.try_get_by_index(0)?;
        let max_id: i32 = row.try_get_by_index(1)?;
        let total: i64 = row.try_get_by_index(2)?;
        let archived: i64 = row.try_get_by_index(3)?;

        Ok(Watermark {
            token: format!("{max_id}.{total}.{archived}"),
            at,
        })
    }

    /// Announce that this user's feed advanced. Best effort and idempotent: a
    /// failure is logged because the mutation already succeeded, and two calls
    /// publish the same token, which the client compares by equality.
    ///
    /// Call after the mutation commits, or the token can omit the change it is
    /// announcing.
    pub async fn bump(&self, user_id: i32) {
        let Some(notifier) = &self.notifier else {
            return;
        };

        let current = match self.current(user_id).await {
            Ok(current) => current,
            Err(error) => {
                tracing::debug!(
                    user_id,
                    error = ?error,
                    "Failed to read the watermark; skipping user-watermark notification"
                );
                return;
            }
        };

        let event = sse::WatermarkUpdate::from_user(user_id, current.token, current.at);
        if let Err(error) = notifier
            .publish(&sse::ServerEvent::UserWatermark(event))
            .await
        {
            tracing::debug!(
                user_id,
                error = ?error,
                "Failed to publish user-watermark notification"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use chrono::Utc;
    use sea_orm::{ActiveModelTrait, EntityTrait, Set};

    use super::*;
    use crate::test_support::{db_or_skip, fixtures};

    #[derive(Clone, Default)]
    struct RecordingNotifier(Arc<Mutex<Vec<sse::WatermarkUpdate>>>);

    #[async_trait::async_trait]
    impl sse::ServerEventNotifier for RecordingNotifier {
        async fn publish(&self, event: &sse::ServerEvent) -> anyhow::Result<()> {
            let sse::ServerEvent::UserWatermark(update) = event else {
                unreachable!("the watermark only publishes user watermarks")
            };
            self.0.lock().unwrap().push(update.clone());
            Ok(())
        }
    }

    struct FailingNotifier;

    #[async_trait::async_trait]
    impl sse::ServerEventNotifier for FailingNotifier {
        async fn publish(&self, _event: &sse::ServerEvent) -> anyhow::Result<()> {
            anyhow::bail!("simulated notification failure")
        }
    }

    async fn set_archived(db: &database::DbHandle, capture_id: i32, archived: bool) {
        let capture = crate::model::capture::Entity::find_by_id(capture_id)
            .one(&db.conn)
            .await
            .unwrap()
            .expect("fixture capture should exist");
        let mut active: crate::model::capture::ActiveModel = capture.into();
        active.archived_at = Set(if archived { Some(Utc::now()) } else { None });
        active.update(&db.conn).await.unwrap();
    }

    #[tokio::test]
    async fn watermark_tracks_visible_capture_state_for_its_owner_only() {
        db_or_skip!(db);
        let watermark = UserWatermark::new(db.clone(), None);

        let user_id = fixtures::user(&db, "watermark_owner").await;
        let other_user_id = fixtures::user(&db, "watermark_other").await;

        let empty = watermark.current(user_id).await.unwrap();
        assert_eq!(empty.token, "0.0.0", "no captures is a valid watermark");

        let capture_id = fixtures::capture(&db, user_id).await;
        let after_insert = watermark.current(user_id).await.unwrap();
        assert_ne!(after_insert.token, empty.token, "an insert must move it");
        assert!(
            after_insert.at >= empty.at,
            "the reading carries the database clock"
        );

        fixtures::capture(&db, other_user_id).await;
        assert_eq!(
            watermark.current(user_id).await.unwrap().token,
            after_insert.token,
            "another user's capture must not move this watermark"
        );

        set_archived(&db, capture_id, true).await;
        let after_archive = watermark.current(user_id).await.unwrap();
        assert_ne!(
            after_archive.token, after_insert.token,
            "archive must move it"
        );

        set_archived(&db, capture_id, false).await;
        assert_ne!(
            watermark.current(user_id).await.unwrap().token,
            after_archive.token,
            "unarchive must move it"
        );

        crate::model::capture::Entity::delete_by_id(capture_id)
            .exec(&db.conn)
            .await
            .unwrap();
        assert_eq!(
            watermark.current(user_id).await.unwrap().token,
            empty.token,
            "delete returns the feed to its empty state"
        );
    }

    #[tokio::test]
    async fn bump_publishes_the_current_token_to_its_owner() {
        db_or_skip!(db);
        let notifier = RecordingNotifier::default();
        let watermark = UserWatermark::new(db.clone(), Some(Arc::new(notifier.clone())));

        let user_id = fixtures::user(&db, "watermark_bump").await;
        fixtures::capture(&db, user_id).await;
        let current = watermark.current(user_id).await.unwrap();

        watermark.bump(user_id).await;

        let published = notifier.0.lock().unwrap().clone();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].payload.watermark, current.token);
        assert_eq!(published[0].entity_owner_id, Some(user_id));
        assert_eq!(published[0].entity_type, "user");
    }

    #[tokio::test]
    async fn a_failing_notifier_never_propagates() {
        db_or_skip!(db);
        let watermark = UserWatermark::new(db.clone(), Some(Arc::new(FailingNotifier)));

        let user_id = fixtures::user(&db, "watermark_failing").await;
        fixtures::capture(&db, user_id).await;

        // The mutation already succeeded; a notification failure must stay a log line.
        watermark.bump(user_id).await;
    }
}
