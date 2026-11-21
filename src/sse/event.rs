use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::model;
use crate::task::{TaskRunStatus, timing::TaskTimingEstimate};

pub const CURRENT_SCHEMA_VERSION: u8 = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ServerEventKind {
    TaskStatus,
    /// The user's state watermark, sent as a reading: compare it with the token
    /// you rendered. No comparison of its own — the client owns equality.
    UserWatermark,
}

impl ServerEventKind {
    /// The one wire word for this kind. It is used verbatim as both the JSON
    /// `event_type` and the SSE frame name, so a kind is spelled exactly once.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TaskStatus => "task_status",
            Self::UserWatermark => "user_watermark",
        }
    }

    pub fn from_wire(word: &str) -> Option<Self> {
        match word {
            "task_status" => Some(Self::TaskStatus),
            "user_watermark" => Some(Self::UserWatermark),
            _ => None,
        }
    }
}

// Hand-written rather than `derive(rename_all)`: the derive would be a second
// spelling that `as_str` could silently disagree with.
impl Serialize for ServerEventKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ServerEventKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let word = String::deserialize(deserializer)?;
        Self::from_wire(&word)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown server event kind {word:?}")))
    }
}

/// Base container for all server events streamed to clients via SSE
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ServerEventEnvelope<E> {
    pub schema_version: u8,
    pub event_type: ServerEventKind,
    pub timestamp: DateTime<Utc>,
    pub entity_type: String,
    pub entity_id: i32,
    /// Owner of the entity this event is about; it is also the stream recipient.
    /// Task-status events use the target owner, never the submitter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_owner_id: Option<i32>,
    pub payload: E,
}

impl<E> ServerEventEnvelope<E> {
    pub fn new(
        event_type: ServerEventKind,
        timestamp: DateTime<Utc>,
        entity_type: impl Into<String>,
        entity_id: i32,
        payload: E,
    ) -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            event_type,
            timestamp,
            entity_type: entity_type.into(),
            entity_id,
            entity_owner_id: None,
            payload,
        }
    }
}

/// The concrete announcement streamed for a task status change.
pub type TaskStatusUpdate = ServerEventEnvelope<TaskStatusPayload>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TaskStatusPayload {
    pub task_type: String,
    pub status: TaskRunStatus,
    pub logical_id: String,
    pub run_id: String,
    pub run_number: i32,
    pub attempts: i32,
    /// When the most recent attempt entered `InProgress`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processing_started_at: Option<DateTime<Utc>>,
    /// Client-facing processing estimate carried by the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_duration_ms_p50: Option<i64>,
}

/// A user's state advanced: what the page rendered no longer matches the current
/// watermark. A hint to re-fetch, never a source of truth.
pub type WatermarkUpdate = ServerEventEnvelope<WatermarkPayload>;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WatermarkPayload {
    /// Opaque token; only string equality is meaningful.
    pub watermark: String,
}

impl WatermarkUpdate {
    /// `entity_type = "user"`: the event is about the recipient's whole feed, not
    /// one entity. The envelope's entity fields are required, so the user stands in.
    pub fn from_user(user_id: i32, watermark: impl Into<String>, timestamp: DateTime<Utc>) -> Self {
        let mut event = ServerEventEnvelope::new(
            ServerEventKind::UserWatermark,
            timestamp,
            "user",
            user_id,
            WatermarkPayload {
                watermark: watermark.into(),
            },
        );
        event.entity_owner_id = Some(user_id);
        event
    }
}

/// Everything a stream can carry besides a heartbeat.
///
/// The union is what lets one `LISTEN` fanout and one broadcast channel serve
/// several event kinds; routing always goes through [`Self::owner_id`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ServerEvent {
    TaskStatus(TaskStatusUpdate),
    UserWatermark(WatermarkUpdate),
}

impl ServerEvent {
    /// The user whose streams receive this event.
    pub fn owner_id(&self) -> Option<i32> {
        match self {
            Self::TaskStatus(update) => update.entity_owner_id,
            Self::UserWatermark(update) => update.entity_owner_id,
        }
    }
}

impl ServerEventEnvelope<TaskStatusPayload> {
    pub(crate) fn from_row(
        row: &model::task_run::Model,
        estimate: Option<&TaskTimingEstimate>,
    ) -> Option<Self> {
        let status = TaskRunStatus::from_i32(row.status_code).ok()?;
        let mut event = ServerEventEnvelope::new(
            ServerEventKind::TaskStatus,
            row.updated_at,
            row.entity_type.clone(),
            row.entity_id,
            TaskStatusPayload {
                task_type: row.task_type.clone(),
                status,
                logical_id: row.logical_id.clone(),
                run_id: row.run_id.clone(),
                run_number: row.run_number,
                attempts: row.attempts,
                processing_started_at: row.processing_started_at,
                estimated_duration_ms_p50: estimate
                    .and_then(TaskTimingEstimate::client_processing_duration_ms),
            },
        );
        event.entity_owner_id = Some(row.entity_owner_id);
        Some(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestamp() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-09-21T18:42:10Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn task_status_update_has_stable_wire_shape() {
        let update = TaskStatusUpdate::new(
            ServerEventKind::TaskStatus,
            timestamp(),
            "capture",
            42,
            TaskStatusPayload {
                task_type: "illuminate".to_string(),
                status: TaskRunStatus::CompleteSuccess,
                logical_id: "u1-illuminate-capture42".to_string(),
                run_id: "b91a7c4f-7e8a-4bf8-9a76-c81e258ec113".to_string(),
                run_number: 3,
                attempts: 1,
                processing_started_at: None,
                estimated_duration_ms_p50: None,
            },
        );

        assert_eq!(
            serde_json::to_string(&update).unwrap(),
            r#"{"schema_version":4,"event_type":"task_status","timestamp":"2026-09-21T18:42:10Z","entity_type":"capture","entity_id":42,"payload":{"task_type":"illuminate","status":{"name":"complete_success","discriminant":4},"logical_id":"u1-illuminate-capture42","run_id":"b91a7c4f-7e8a-4bf8-9a76-c81e258ec113","run_number":3,"attempts":1}}"#,
        );
    }

    #[test]
    fn from_row_carries_the_routing_owner_and_status() {
        let mut row = model::task_run::task_run_model();
        row.entity_owner_id = 8;
        row.entity_id = 91;
        row.status_code = TaskRunStatus::CompleteSuccess.as_i32();

        let update = TaskStatusUpdate::from_row(&row, None).unwrap();

        assert_eq!(
            update.entity_owner_id,
            Some(8),
            "the event recipient is the entity owner"
        );
        assert_eq!(update.entity_id, 91);
        assert_eq!(update.payload.status, TaskRunStatus::CompleteSuccess);
        assert_eq!(update.event_type, ServerEventKind::TaskStatus);
    }

    #[test]
    fn watermark_update_has_stable_wire_shape_and_routing_owner() {
        let update = WatermarkUpdate::from_user(7, "810.806.13", timestamp());

        assert_eq!(
            serde_json::to_string(&update).unwrap(),
            r#"{"schema_version":4,"event_type":"user_watermark","timestamp":"2026-09-21T18:42:10Z","entity_type":"user","entity_id":7,"entity_owner_id":7,"payload":{"watermark":"810.806.13"}}"#,
        );
        assert_eq!(update.entity_owner_id, Some(7));
        assert_eq!(
            ServerEvent::UserWatermark(update).owner_id(),
            Some(7),
            "feed changes route by the user whose feed advanced"
        );
    }
}
