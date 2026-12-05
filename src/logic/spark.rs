use serde::{Deserialize, Serialize};

use crate::{api, llms, task};

/// The concrete task for generating a spark over a set of captures.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SparkTask {
    pub spark_id: i32,
    pub entity_owner_id: i32,
    pub capture_ids: Vec<i32>,
}

impl task::Task for SparkTask {
    fn entity_type() -> &'static str {
        "spark"
    }

    fn entity_id(&self) -> i32 {
        self.spark_id
    }
    fn entity_owner_id(&self) -> i32 {
        self.entity_owner_id
    }

    fn task_type() -> &'static str {
        "spark"
    }
}

pub async fn exec(
    state: &super::LogicState,
    task_run: &task::TaskRun<SparkTask>,
    attempt: i32,
) -> Result<(), api::ApiError> {
    let task = &task_run.task;
    let task_run_id = task_run.run_id.as_str();
    if task.capture_ids.is_empty() {
        return Err(api::ApiError::bad_request(anyhow::anyhow!(
            "capture_ids must contain at least one capture ID"
        )));
    }

    tracing::debug!(capture_ids = ?task.capture_ids, "Spark Webhook: task capture IDs");

    let captures = state
        .service_api
        .get_captures(Some(task.capture_ids.clone()))
        .await?;
    if captures.is_empty() {
        return Err(api::ApiError::not_found(anyhow::anyhow!(
            "No captures found for the provided capture IDs {:?}",
            task.capture_ids
        )));
    }

    if captures
        .iter()
        .any(|capture| capture.user_id != task.entity_owner_id)
    {
        return Err(api::ApiError::bad_request(anyhow::anyhow!(
            "capture_ids must belong to the spark's entity_owner_id"
        )));
    }

    let found_ids = captures.iter().map(|c| c.id).collect::<Vec<_>>();
    tracing::debug!(found_ids = ?found_ids, "Spark Webhook: found capture ids");

    let spark_result = state
        .firestarter
        .spark(captures.clone())
        .await
        .map_err(api::ApiError::internal)?;
    let provider_status = spark_result.http_status_code;
    let inference_meta_id = state
        .service_api
        .record_inference(
            task.entity_owner_id,
            task_run_id,
            attempt,
            <SparkTask as task::Task>::task_type(),
            llms::InferenceKind::Spark,
            spark_result.metadata,
        )
        .await;
    let spark = spark_result.output.map_err(|error| {
        api::ApiError::internal(error).with_inner_status_code(provider_status.map(i32::from))
    })?;

    let referenced_ids = spark
        .clusters
        .iter()
        .flat_map(|cluster| cluster.capture_ids.clone())
        .collect::<Vec<_>>();

    state
        .service_api
        .insert_spark(
            task.entity_owner_id,
            task.capture_ids.clone(),
            spark,
            inference_meta_id,
        )
        .await?;

    tracing::info!(
        entity_owner_id = task.entity_owner_id,
        input_capture_ids = ?task.capture_ids,
        found_capture_ids = ?found_ids,
        referenced_capture_ids = ?referenced_ids,
        "Spark inference completed and inserted"
    );

    Ok(())
}
