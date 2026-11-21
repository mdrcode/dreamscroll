use chrono::{DateTime, Utc};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use anyhow::anyhow;
use sea_orm::prelude::{HasMany, HasOne};

use crate::{api::*, auth, database, llms, logic, model, search, sse, storage, task};

#[derive(Clone)]
pub struct UserApiClient {
    // TODO hack db is currently public for auth verification in rest/r_token.rs
    pub db: database::DbHandle,
    storage: Box<dyn storage::StorageProvider>,
    info_maker: InfoMaker,
    task_master: Arc<task::TaskMaster>,
    beacon: logic::Beacon,
    default_illumination_model_id: Option<String>,
    capture_searcher: search::CaptureSearcher,
    watermark: super::UserWatermark,
}

/// The knowledge-entity ids carried by every observation in these captures.
fn capture_knowledge_ids(captures: &[model::capture::ModelEx]) -> Vec<i32> {
    observation_knowledge_ids(
        captures
            .iter()
            .flat_map(|capture| match &capture.illuminations {
                HasMany::Unloaded => Vec::new(),
                HasMany::Loaded(illuminations) => illuminations.iter().collect(),
            }),
    )
}

/// The same, for illuminations whose observations are loaded.
fn observation_knowledge_ids<'a>(
    illuminations: impl Iterator<Item = &'a model::illumination::ModelEx>,
) -> Vec<i32> {
    illuminations
        .flat_map(|illumination| match &illumination.observations {
            HasMany::Unloaded => Vec::new(),
            HasMany::Loaded(observations) => observations
                .iter()
                .filter_map(|observation| observation.knowledge_entity_id)
                .collect(),
        })
        .collect()
}

impl UserApiClient {
    // A composition root: one parameter per dependency it assembles.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        db: database::DbHandle,
        storage: Box<dyn storage::StorageProvider>,
        url_maker: storage::UrlMaker,
        task_master: Arc<task::TaskMaster>,
        beacon: logic::Beacon,
        default_illumination_model_id: Option<String>,
        capture_searcher: search::CaptureSearcher,
        notifier: Option<Arc<dyn sse::ServerEventNotifier>>,
    ) -> Self {
        Self {
            watermark: super::UserWatermark::new(db.clone(), notifier),
            db,
            storage,
            info_maker: schema::InfoMaker::new(url_maker),
            task_master,
            beacon,
            default_illumination_model_id,
            capture_searcher,
        }
    }

    /// The user watermark behind rendering, catch-up, and the capture-write
    /// notifications.
    pub fn watermark(&self) -> &super::UserWatermark {
        &self.watermark
    }

    #[tracing::instrument(skip(self, context, ids))]
    pub async fn get_captures(
        &self,
        context: &auth::Context,
        ids: Vec<i32>,
    ) -> Result<Vec<CaptureInfo>, ApiError> {
        let captures = super::get_captures(&self.db, context, ids).await?;
        let knowledge = self.knowledge_infos(&captures).await?;

        Ok(captures
            .into_iter()
            .map(|m| self.info_maker.make_capture_info_with(m, &knowledge))
            .collect())
    }

    /// Fetch one of the user's own captures by id, archived included. Archived
    /// captures stay viewable; they are only hidden from feeds.
    #[tracing::instrument(skip(self, context))]
    pub async fn get_capture(
        &self,
        context: &auth::Context,
        id: i32,
    ) -> Result<CaptureInfo, ApiError> {
        let capture = super::get_capture(&self.db, context, id).await?;
        let knowledge = self.knowledge_infos(std::slice::from_ref(&capture)).await?;
        Ok(self.info_maker.make_capture_info_with(capture, &knowledge))
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_illuminations(
        &self,
        context: &auth::Context,
        illumination_ids: Vec<i32>,
    ) -> Result<Vec<schema::IlluminationInfo>, ApiError> {
        let illuminations = super::get_illuminations(&self.db, context, illumination_ids).await?;
        let knowledge = super::knowledge_entity_infos(
            &self.db,
            observation_knowledge_ids(illuminations.iter()),
        )
        .await?;

        Ok(illuminations
            .into_iter()
            .map(|m| {
                let archived_at = match &m.capture {
                    HasOne::Loaded(Some(capture)) => capture.archived_at,
                    _ => None,
                };
                self.info_maker
                    .make_illumination_info_with(m, archived_at, &knowledge)
            })
            .collect())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_sparks(
        &self,
        context: &auth::Context,
        spark_ids: Option<Vec<i32>>,
    ) -> Result<Vec<schema::SparkInfo>, ApiError> {
        let sparks = super::get_sparks(&self.db, context, spark_ids).await?;

        self.make_spark_infos_from_models(context, sparks).await
    }

    async fn make_spark_infos_from_models(
        &self,
        context: &auth::Context,
        sparks: Vec<crate::model::spark::ModelEx>,
    ) -> Result<Vec<schema::SparkInfo>, ApiError> {
        let referenced_capture_ids: Vec<i32> = sparks
            .iter()
            .flat_map(|spark| match &spark.spark_clusters {
                sea_orm::prelude::HasMany::Unloaded => Vec::new(),
                sea_orm::prelude::HasMany::Loaded(clusters) => clusters
                    .iter()
                    .flat_map(|cluster| match &cluster.spark_output_refs {
                        sea_orm::prelude::HasMany::Unloaded => Vec::new(),
                        sea_orm::prelude::HasMany::Loaded(output_refs) => {
                            output_refs.iter().map(|r| r.capture_id).collect()
                        }
                    })
                    .collect(),
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let capture_preview_map: HashMap<i32, schema::CapturePreviewInfo> =
            if referenced_capture_ids.is_empty() {
                HashMap::new()
            } else {
                let captures =
                    super::get_captures(&self.db, context, referenced_capture_ids).await?;
                captures
                    .into_iter()
                    .filter_map(|capture| {
                        self.info_maker
                            .make_capture_preview_info(&capture)
                            .map(|preview| (capture.id, preview))
                    })
                    .collect()
            };

        Ok(sparks
            .into_iter()
            .map(|m| self.info_maker.make_spark_info(m, &capture_preview_map))
            .collect())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_timeline_sparks(
        &self,
        context: &auth::Context,
        limit: u64,
    ) -> Result<Vec<schema::SparkInfo>, ApiError> {
        let sparks = super::get_timeline_sparks(&self.db, context, limit).await?;

        self.make_spark_infos_from_models(context, sparks).await
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_illumination_ids_need_search(
        &self,
        context: &auth::Context,
    ) -> Result<Vec<i32>, ApiError> {
        super::get_illumination_ids_need_search(&self.db, context).await
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_entity(
        &self,
        context: &auth::Context,
        id: i32,
    ) -> Result<schema::ObservedEntityInfo, ApiError> {
        let observation = super::get_knowledge_entity(&self.db, context, id).await?;
        // The lookup filters archived captures, so there is no archived flag to report.
        let knowledge_entity = match observation.knowledge_entity_id {
            Some(id) => super::knowledge_entity_infos(&self.db, [id])
                .await?
                .remove(&id),
            None => None,
        };
        Ok(schema::ObservedEntityInfo::new(
            observation,
            None,
            knowledge_entity,
        ))
    }

    /// The capture a superseded observation belongs to, if the observation is real but old.
    #[tracing::instrument(skip(self, context))]
    pub async fn superseded_capture_id(
        &self,
        context: &auth::Context,
        id: i32,
    ) -> Result<Option<i32>, ApiError> {
        super::superseded_capture_id(&self.db, context, id).await
    }

    /// The caller's occurrences of one entity: one capture preview per capture, clicked first.
    #[tracing::instrument(skip(self, context))]
    pub async fn get_entity_occurrences(
        &self,
        context: &auth::Context,
        knowledge_entity_id: i32,
        clicked_observation_id: i32,
    ) -> Result<Vec<schema::CapturePreviewInfo>, ApiError> {
        let pairs = super::entity_occurrence_pairs(
            &self.db,
            context,
            knowledge_entity_id,
            clicked_observation_id,
        )
        .await?;
        let capture_ids: Vec<i32> = pairs.iter().map(|(_, capture_id)| *capture_id).collect();
        let captures = super::get_captures_for_previews(&self.db, context, capture_ids).await?;
        let mut captures: HashMap<i32, model::capture::ModelEx> = captures
            .into_iter()
            .map(|capture| (capture.id, capture))
            .collect();

        Ok(pairs
            .into_iter()
            .filter_map(|(observation_id, capture_id)| {
                let capture = captures.remove(&capture_id)?;
                let mut preview = self.info_maker.make_capture_preview_info(&capture)?;
                preview.observation_id = Some(observation_id);
                Some(preview)
            })
            .collect())
    }

    /// One-hop co-occurrences across the caller's member readings of an entity.
    #[tracing::instrument(skip(self, context))]
    pub async fn get_entity_co_occurrences(
        &self,
        context: &auth::Context,
        knowledge_entity_id: i32,
        excluded_knowledge_entity_ids: &[i32],
    ) -> Result<Vec<schema::ObservedEntityInfo>, ApiError> {
        super::entity_co_occurrences(
            &self.db,
            context,
            knowledge_entity_id,
            excluded_knowledge_entity_ids,
        )
        .await
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_entities_by_type(
        &self,
        context: &auth::Context,
        entity_type: &str,
    ) -> Result<Vec<schema::ObservedEntityInfo>, ApiError> {
        let observations =
            super::get_knowledge_entities_by_type(&self.db, context, entity_type).await?;
        let knowledge = super::knowledge_entity_infos(
            &self.db,
            observations
                .iter()
                .filter_map(|observation| observation.knowledge_entity_id),
        )
        .await?;

        Ok(observations
            .into_iter()
            .map(|entity| {
                let knowledge_entity = entity
                    .knowledge_entity_id
                    .and_then(|id| knowledge.get(&id))
                    .cloned();
                schema::ObservedEntityInfo::new(entity.into(), None, knowledge_entity)
            })
            .collect())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_timeline_captures(
        &self,
        context: &auth::Context,
        limit: u64,
    ) -> Result<Vec<schema::CaptureInfo>, ApiError> {
        let captures = super::get_timeline_captures(&self.db, context, limit).await?;
        let knowledge = self.knowledge_infos(&captures).await?;

        Ok(captures
            .into_iter()
            .map(|m| self.info_maker.make_capture_info_with(m, &knowledge))
            .collect())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_captures_archived(
        &self,
        context: &auth::Context,
        limit: u64,
    ) -> Result<Vec<schema::CaptureInfo>, ApiError> {
        let captures = super::get_captures_archived(&self.db, context, limit).await?;
        let knowledge = self.knowledge_infos(&captures).await?;

        Ok(captures
            .into_iter()
            .map(|m| self.info_maker.make_capture_info_with(m, &knowledge))
            .collect())
    }

    /// The wire form of every knowledge entity these captures' observations point at.
    async fn knowledge_infos(
        &self,
        captures: &[model::capture::ModelEx],
    ) -> Result<HashMap<i32, schema::KnowledgeEntityInfo>, ApiError> {
        super::knowledge_entity_infos(&self.db, capture_knowledge_ids(captures)).await
    }

    #[tracing::instrument(skip(self, context, capture_ids))]
    pub async fn enqueue_spark(
        &self,
        context: &auth::Context,
        capture_ids: Vec<i32>,
    ) -> Result<(), ApiError> {
        if capture_ids.is_empty() {
            return Err(ApiError::bad_request(anyhow!(
                "capture_ids must contain at least one capture ID"
            )));
        }

        let requested_ids: HashSet<i32> = capture_ids.iter().copied().collect();
        let found = super::get_captures(&self.db, context, capture_ids.clone()).await?;
        let found_ids: HashSet<i32> = found.into_iter().map(|c| c.id).collect();

        if requested_ids != found_ids {
            let missing_ids: Vec<i32> = requested_ids.difference(&found_ids).copied().collect();

            tracing::warn!(
                requested_ids = ?requested_ids,
                found_ids = ?found_ids,
                missing_ids = ?missing_ids,
                "Some capture IDs not found or not accessible to user"
            );
        }

        // Placeholder entity ID in the logical task; the real Spark row does not
        // exist until `insert_spark` runs, so this ID is minted before dispatch.
        // It only provides a stable logical ID until Spark gets a real identity.
        // TODO Replace with a real spark identity scheme.
        let random_spark_id = uuid::Uuid::new_v4().as_u128() as i32;

        self.task_master
            .submit_spark(
                context,
                logic::spark::SparkTask {
                    spark_id: random_spark_id,
                    entity_owner_id: context.user_id(),
                    capture_ids,
                },
                None,
            )
            .await
            .map(|_| ())
    }

    /// import_capture has two novel behaviors compared to insert_capture:
    /// 1. It fails if the media hash already exists (to prevent duplicates)
    /// 2. It allows specifying the creation timestamp of the capture
    #[tracing::instrument(skip(self, user_context, media_bytes, created_at))]
    pub async fn import_capture(
        &self,
        user_context: &auth::Context,
        media_bytes: bytes::Bytes,
        created_at: DateTime<Utc>,
    ) -> Result<schema::CaptureInfo, ApiError> {
        let capture_model = super::insert_capture(
            &self.db,
            self.storage.as_ref(),
            user_context,
            media_bytes,
            true, // fail on media dupes
            Some(created_at),
        )
        .await?;
        self.watermark.bump(user_context.user_id()).await;

        let task = self.illumination_task(capture_model.id, capture_model.user_id)?;
        if let Err(e) = self.beacon.new_capture(user_context, task).await {
            tracing::warn!(
                capture_id = capture_model.id,
                error = ?e,
                "Ignoring error signaling new capture to Beacon",
            );
        }

        Ok(self.info_maker.make_capture_info(capture_model))
    }

    #[tracing::instrument(skip(self, user_context, media_bytes))]

    pub async fn insert_capture(
        &self,
        user_context: &auth::Context,
        media_bytes: bytes::Bytes,
    ) -> Result<schema::CaptureInfo, ApiError> {
        let capture_model = super::insert_capture(
            &self.db,
            self.storage.as_ref(),
            user_context,
            media_bytes,
            false, // allow media dupes
            None,
        )
        .await?;
        self.watermark.bump(user_context.user_id()).await;

        let task = self.illumination_task(capture_model.id, capture_model.user_id)?;
        if let Err(e) = self.beacon.new_capture(user_context, task).await {
            tracing::warn!(
                capture_id = capture_model.id,
                error = ?e,
                "Ignoring error signaling new capture to Beacon",
            );
        }

        Ok(self.info_maker.make_capture_info(capture_model))
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn delete_capture(
        &self,
        context: &auth::Context,
        capture_id: i32,
    ) -> Result<(), ApiError> {
        super::delete_capture(&self.db, context, capture_id).await?;
        self.watermark.bump(context.user_id()).await;
        Ok(())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn archive_capture(
        &self,
        context: &auth::Context,
        capture_id: i32,
    ) -> Result<(), ApiError> {
        super::archive_capture(&self.db, context, capture_id).await?;
        self.watermark.bump(context.user_id()).await;
        Ok(())
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn unarchive_capture(
        &self,
        context: &auth::Context,
        capture_id: i32,
    ) -> Result<(), ApiError> {
        super::unarchive_capture(&self.db, context, capture_id).await?;
        self.watermark.bump(context.user_id()).await;
        Ok(())
    }

    fn illumination_task(
        &self,
        capture_id: i32,
        entity_owner_id: i32,
    ) -> Result<logic::illuminate::IlluminationTask, ApiError> {
        let model_id = self
            .default_illumination_model_id
            .as_deref()
            .ok_or_else(|| {
                ApiError::internal(anyhow!(
                    "GEMINI_MODEL_ID required to enqueue illumination tasks"
                ))
            })?;
        Ok(logic::illuminate::IlluminationTask::new(
            capture_id,
            entity_owner_id,
            model_id,
        ))
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn enqueue_illumination(
        &self,
        context: &auth::Context,
        capture_id: i32,
        gemini: llms::gemini::GeminiInferenceOptions,
        persist_projection: Option<bool>,
    ) -> Result<String, ApiError> {
        // Archived captures remain the owner's data and stay re-illuminatable from their detail
        // page; `get_capture` includes them.
        let capture = super::get_capture(&self.db, context, capture_id).await?;

        let mut task = self.illumination_task(capture_id, capture.user_id)?;
        task.gemini = gemini;
        if let Some(persist_projection) = persist_projection {
            task.persist_projection = persist_projection;
        }
        match self
            .task_master
            .submit_illuminate(context, task, None)
            .await?
        {
            task::SubmitOutcome::Enqueued { run_id, .. }
            | task::SubmitOutcome::AlreadySubmittedBackfill { run_id, .. } => Ok(run_id),
            task::SubmitOutcome::RefusedAlreadyInFlight => Err(ApiError::conflict(anyhow!(
                "Illumination for capture {} is already in flight",
                capture_id
            ))),
        }
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn enqueue_search_index(
        &self,
        context: &auth::Context,
        capture_id: i32,
    ) -> Result<String, ApiError> {
        let captures = super::get_captures(&self.db, context, vec![capture_id]).await?;
        let Some(capture) = captures.first() else {
            return Err(ApiError::not_found(anyhow!(
                "Capture with id {} not found or access denied",
                capture_id
            )));
        };

        let task = logic::search_index::SearchIndexTask {
            capture_id,
            entity_owner_id: capture.user_id,
        };
        match self
            .task_master
            .submit_search_index(context, task, None)
            .await?
        {
            task::SubmitOutcome::Enqueued { run_id, .. }
            | task::SubmitOutcome::AlreadySubmittedBackfill { run_id, .. } => Ok(run_id),
            task::SubmitOutcome::RefusedAlreadyInFlight => Err(ApiError::conflict(anyhow!(
                "Search indexing for capture {} is already in flight",
                capture_id
            ))),
        }
    }

    pub async fn get_task_run(
        &self,
        context: &auth::Context,
        run_id: &str,
    ) -> Result<TaskRunInfo, ApiError> {
        let row = self
            .task_master
            .query_run_status(context, run_id)
            .await?
            .ok_or_else(|| ApiError::not_found(anyhow!("Task run not found")))?;

        TaskRunInfo::try_from(row).map_err(ApiError::internal)
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn get_illumination_raw(
        &self,
        context: &auth::Context,
        task_run_id: &str,
    ) -> Result<serde_json::Value, ApiError> {
        super::get_illumination_raw(&self.db, context, task_run_id).await
    }

    #[tracing::instrument(skip(self, context, current_password, new_password))]
    pub async fn change_password(
        &self,
        context: &auth::Context,
        current_password: String,
        new_password: String,
    ) -> Result<(), ApiError> {
        super::change_password(&self.db, context, current_password, new_password).await
    }

    #[tracing::instrument(skip(self, context, content))]
    pub async fn set_annotation(
        &self,
        context: &auth::Context,
        capture_id: i32,
        content: String,
    ) -> Result<schema::AnnotationInfo, ApiError> {
        let annotation = super::set_annotation(&self.db, context, capture_id, content).await?;
        Ok(self.info_maker.make_annotation_info(annotation))
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn soft_delete_annotation(
        &self,
        context: &auth::Context,
        capture_id: i32,
    ) -> Result<(), ApiError> {
        super::soft_delete_annotation(&self.db, context, capture_id).await
    }

    #[tracing::instrument(skip(self, context))]
    pub async fn search(
        &self,
        context: &auth::Context,
        query: &str,
        limit: Option<u64>,
    ) -> Result<Vec<schema::CaptureInfo>, ApiError> {
        let capture_ids = self.capture_searcher.search(context, query, limit).await?;
        if capture_ids.is_empty() {
            return Ok(vec![]);
        }

        let capture_models = super::get_captures(&self.db, context, capture_ids).await?;
        let knowledge = self.knowledge_infos(&capture_models).await?;

        Ok(capture_models
            .into_iter()
            .map(|m| self.info_maker.make_capture_info_with(m, &knowledge))
            .collect())
    }

    #[tracing::instrument(skip(self, context), fields(capture_id = capture_id))]
    pub async fn search_similar(
        &self,
        context: &auth::Context,
        capture_id: i32,
        limit: Option<u64>,
    ) -> Result<Vec<schema::CaptureInfo>, ApiError> {
        let capture_ids = self
            .capture_searcher
            .search_similar(context, capture_id, limit)
            .await?;
        if capture_ids.is_empty() {
            return Ok(vec![]);
        }

        let capture_models = super::get_captures(&self.db, context, capture_ids).await?;
        let knowledge = self.knowledge_infos(&capture_models).await?;

        Ok(capture_models
            .into_iter()
            .map(|m| self.info_maker.make_capture_info_with(m, &knowledge))
            .collect())
    }

    #[tracing::instrument(skip(self, context), fields(capture_id = capture_id))]
    pub async fn search_similar_previews(
        &self,
        context: &auth::Context,
        capture_id: i32,
        limit: Option<u64>,
    ) -> Result<Vec<schema::CapturePreviewInfo>, ApiError> {
        let capture_ids = self
            .capture_searcher
            .search_similar(context, capture_id, limit)
            .await?;
        if capture_ids.is_empty() {
            return Ok(vec![]);
        }

        let capture_models =
            super::get_captures_for_previews(&self.db, context, capture_ids).await?;

        Ok(capture_models
            .iter()
            .filter_map(|m| self.info_maker.make_capture_preview_info(m))
            .collect())
    }
}
