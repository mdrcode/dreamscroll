use super::ServerEvent;
use anyhow::Context;
use sea_orm::DatabaseConnection;
use sqlx::PgPool;

#[async_trait::async_trait]
pub trait ServerEventNotifier: Send + Sync {
    /// Publish one event on the shared channel.
    ///
    /// One method for every kind: a new kind extends [`ServerEvent`], not this
    /// trait, so every implementation (and every test fake) stays untouched.
    async fn publish(&self, event: &ServerEvent) -> anyhow::Result<()>;
}

/// PostgreSQL channel used for best-effort server event notifications.
pub const SERVER_EVENT_CHANNEL: &str = "server_event_channel";

/// Publishes server events through PostgreSQL `NOTIFY`.
#[derive(Clone)]
pub struct PostgresNotifier {
    pool: PgPool,
}

impl PostgresNotifier {
    pub fn new(db: &DatabaseConnection) -> Self {
        Self {
            pool: db.get_postgres_connection_pool().clone(),
        }
    }

    async fn publish_json(&self, payload: &str) -> anyhow::Result<()> {
        sqlx::query("SELECT pg_notify($1, $2)")
            .bind(SERVER_EVENT_CHANNEL)
            .bind(payload)
            .execute(&self.pool)
            .await
            .context("publish server event notification")?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl ServerEventNotifier for PostgresNotifier {
    /// Publish to listeners on this database. PostgreSQL delivers notifications
    /// on transaction commit; they are best effort and not retained.
    async fn publish(&self, event: &ServerEvent) -> anyhow::Result<()> {
        let payload = pg_notify_json(event).context("serialize server event")?;
        self.publish_json(&payload).await
    }
}

/// The `pg_notify` payload: the envelope with `entity_owner_id` intact, because
/// that field is how other instances route the event. The HTTP frame strips it.
///
/// Lives here, not on `ServerEvent`, so the event vocabulary names no transport.
fn pg_notify_json(event: &ServerEvent) -> Result<String, serde_json::Error> {
    match event {
        ServerEvent::TaskStatus(update) => serde_json::to_string(update),
        ServerEvent::UserWatermark(update) => serde_json::to_string(update),
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::sse::WatermarkUpdate;

    #[test]
    fn the_notify_payload_keeps_the_routing_owner_the_frame_strips() {
        let event =
            ServerEvent::UserWatermark(WatermarkUpdate::from_user(7, "810.806.13", Utc::now()));

        let json: serde_json::Value =
            serde_json::from_str(&pg_notify_json(&event).unwrap()).unwrap();

        assert_eq!(json["entity_owner_id"], 7);
        assert_eq!(json["event_type"], "user_watermark");
        assert_eq!(json["payload"]["watermark"], "810.806.13");
    }
}
