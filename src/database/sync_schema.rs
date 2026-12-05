use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, Statement, TransactionTrait,
};

use super::indexes;

// Bump for model or manual-index changes that require an explicit schema sync.
/// Schema 44 adds nullable `inference_metas.raw_output`; the registry adds it. Failed provider
/// payloads survive here when the typed result cannot be persisted.
///
/// Schema 45 adds `inference_metas.inference_kind`, separating the inference operation from the
/// queue task that requested it. Historical rows are derived from their task type.
pub const REQUIRED_SCHEMA_VERSION: i32 = 45;

/// Schema 23 reshapes claims into an edge — entity plus identity — and keys collisions by identity.
///
/// Both tables regenerate from `link` + `resolve`, and the old shape cannot be migrated in place: the
/// new `knowledge_identity_id` is `NOT NULL` and the old rows have nothing to put in it. Guarded on
/// the old column, so a synced database is left alone. Runs before the registry, which would
/// otherwise try to alter a populated table.
///
/// Also drops the single-holder index, which the registry would otherwise try to alter as a
/// constraint of that name.
/// Schema 28 folds the old per-generation merge audit into `knowledge_verdicts`, which is now the
/// one modification log. The old table's rows are keys into entity ids that a rebuild renumbers, so
/// there is nothing worth migrating; they were snapshotted by reset anyway.
/// Schema 29 gives `knowledge_verdicts` a second kind: a `veto` names one entity and one identity, so
/// the merge columns have nothing to hold. They are relaxed here rather than declared nullable in the
/// registry, which would try to rewrite a populated table. Guarded, so a synced database is untouched.
async fn relax_verdict_columns<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_verdicts' \
                         AND column_name = 'winner_origin' \
                         AND is_nullable = 'NO') THEN \
             ALTER TABLE knowledge_verdicts ALTER COLUMN winner_origin DROP NOT NULL; \
             ALTER TABLE knowledge_verdicts ALTER COLUMN loser_origin DROP NOT NULL; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 30 renames `knowledge_identities.source` to `asserted_by`.
///
/// The column holds four kinds of asserter — a capture (`platform`), an identity resolver, and eventually a
/// model — so `source` named only one of them. The registry can only *add* a column, and
/// `asserted_by` is `NOT NULL` with no default, which a populated table cannot take: the rename has
/// to happen before it. Guarded, so a synced database is untouched.
async fn rename_identity_asserted_by<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_identities' \
                         AND column_name = 'source') THEN \
             ALTER TABLE knowledge_identities RENAME COLUMN source TO asserted_by; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

async fn retire_merge_audit<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared("DROP TABLE IF EXISTS knowledge_merges")
        .await?;
    Ok(())
}

/// Schema 45 adds non-null `inference_kind`. The registry cannot add a non-null column to a
/// populated table without a default, so add it nullable, derive it from the legacy task type,
/// then enforce NOT NULL. Rows with no derivable kind fail the sync.
async fn add_inference_kind<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF to_regclass('inference_metas') IS NOT NULL THEN \
             ALTER TABLE inference_metas ADD COLUMN IF NOT EXISTS inference_kind TEXT; \
             UPDATE inference_metas SET inference_kind = 'illumination' \
               WHERE task_type = 'illuminate' AND inference_kind IS NULL; \
             UPDATE inference_metas SET inference_kind = 'spark' \
               WHERE task_type = 'spark' AND inference_kind IS NULL; \
             UPDATE inference_metas SET inference_kind = 'search_index_embedding' \
               WHERE task_type = 'search_index' AND inference_kind IS NULL; \
             IF EXISTS (SELECT 1 FROM inference_metas WHERE inference_kind IS NULL) THEN \
               RAISE EXCEPTION 'cannot derive inference_kind for every inference_metas row'; \
             END IF; \
             ALTER TABLE inference_metas ALTER COLUMN inference_kind SET NOT NULL; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 41 retires persisted proximity candidates entirely. A scan is now a query, not a table.
async fn retire_proximities<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DROP TABLE IF EXISTS knowledge_proximities CASCADE; \
         ALTER TABLE IF EXISTS knowledge_generations DROP COLUMN IF EXISTS proximities;",
    )
    .await?;
    Ok(())
}

/// Schema 43 retires the v1 `knowledge_entities` shape: one row per captured mention, keyed by
/// capture and position, rather than the shared entity v2 projects from observations.
///
/// The registry can only add columns, and the v2 ones (`alt_types`, `status`, …) are `NOT NULL`
/// with no default, so a populated v1 table cannot become the v2 one. Rename it aside and let the
/// registry create the current shape. The rows are precisely the observation columns, so
/// [`adopt_v1_observations`] moves them into `user_observed_entities` afterwards and `link` builds
/// the entities from them. The primary-key index is renamed with the table so the new one gets the
/// expected name. Guarded on the v1-only column, so a synced database is untouched.
async fn retire_capture_scoped_entities<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_entities' \
                         AND column_name = 'capture_id') THEN \
             ALTER TABLE knowledge_entities RENAME TO knowledge_entities_v1; \
             IF EXISTS (SELECT 1 FROM pg_constraint \
                         WHERE conrelid = 'knowledge_entities_v1'::regclass \
                           AND conname = 'knowledge_entities_pkey') THEN \
               ALTER TABLE knowledge_entities_v1 \
                 RENAME CONSTRAINT knowledge_entities_pkey TO knowledge_entities_v1_pkey; \
             END IF; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 42 makes `knowledge_entities.origin_observation_id` required. `create` is the only writer
/// and always sets it; the nullable column predates the current shape. Guarded, so a synced database
/// is untouched.
async fn require_origin_observation<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_entities' \
                         AND column_name = 'origin_observation_id' \
                         AND is_nullable = 'YES') THEN \
             ALTER TABLE knowledge_entities ALTER COLUMN origin_observation_id SET NOT NULL; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

async fn retire_reshaped_claim_tables<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_claims' \
                         AND column_name = 'scheme') THEN \
             DROP TABLE knowledge_claims; \
           END IF; \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_collisions' \
                         AND column_name = 'scheme') THEN \
             DROP TABLE knowledge_collisions; \
           END IF; \
           DROP INDEX IF EXISTS \"idx-knowledge_claims_one_holder\"; \
           IF to_regclass('knowledge_collisions') IS NOT NULL THEN \
             DROP TABLE knowledge_collisions; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 16 retires the staging observation table.
///
/// The application wrote `knowledge_user` while `migrate` copied into `user_knowledge_entities`, and
/// the graph read the copy — so the copy lagged every new capture and nothing wrote it automatically.
/// There is one table now, and the observations move across before the old ones go: they are the only
/// irreplaceable data here. The entities and evidence are dropped outright because `link` rebuilds
/// them from the observations.
///
/// Runs after the registry has created the new tables. Idempotent: with `knowledge_user` gone it only
/// repeats the drops.
async fn retire_legacy_observation_tables<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF to_regclass('knowledge_user') IS NOT NULL THEN \
             INSERT INTO user_observed_entities \
               (id, user_id, capture_id, illumination_id, position, created_at, name, \
                entity_type, description, search_query, platform, platform_handle, \
                platform_display_name) \
             SELECT id, user_id, capture_id, illumination_id, position, created_at, name, \
                    entity_type, description, search_query, platform, platform_handle, \
                    platform_display_name \
             FROM knowledge_user \
             ON CONFLICT (id) DO NOTHING; \
             IF pg_get_serial_sequence('user_observed_entities', 'id') IS NOT NULL THEN \
               PERFORM setval( \
                 pg_get_serial_sequence('user_observed_entities', 'id'), \
                 (SELECT COALESCE(MAX(id), 1) FROM user_observed_entities) \
               ); \
             END IF; \
             DROP TABLE knowledge_user; \
           END IF; \
           DROP TABLE IF EXISTS core_knowledge_evidence; \
           DROP TABLE IF EXISTS knowledge_evidence; \
           DROP TABLE IF EXISTS user_knowledge_entities; \
           DROP TABLE IF EXISTS core_knowledge_entities; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 31 renames `resolution_cache` to `fetch_cache`.
///
/// The table belongs to `crate::fetch`, which knows nothing about knowledge entities: it stores one
/// answer per request for any provider. `resolution_cache` named the module that used to own it, and
/// that module no longer exists. The registry can only create and alter, so a populated table has to
/// be renamed before the sync or it is left behind while an empty `fetch_cache` is built beside it.
/// Guarded on the old name, so a synced database is untouched.
async fn rename_cache_table<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF to_regclass('resolution_cache') IS NOT NULL THEN \
             ALTER TABLE resolution_cache RENAME TO fetch_cache; \
           END IF; \
           IF to_regclass('resolution_cache_key') IS NOT NULL THEN \
             ALTER INDEX resolution_cache_key RENAME TO fetch_cache_key; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 32 renames `knowledge_index` to `knowledge_blocking_index`, and its two GIN indexes with
/// it.
///
/// `knowledge_index` read as "an index in the database", and the schema then put indexes on it
/// (`idx-knowledge_index-surfaces`). The table holds folded retrieval material for one entity, and
/// every column exists for the blocker's probe, so it is named for that. The registry can only
/// create and alter, so a populated table is renamed before the sync; guarded on the old name.
async fn rename_blocking_index_table<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $$ BEGIN \
           IF to_regclass('knowledge_index') IS NOT NULL THEN \
             ALTER TABLE knowledge_index RENAME TO knowledge_blocking_index; \
           END IF; \
           IF to_regclass('idx-knowledge_index-surfaces') IS NOT NULL THEN \
             ALTER INDEX \"idx-knowledge_index-surfaces\" \
               RENAME TO \"idx-knowledge_blocking_index-surfaces\"; \
           END IF; \
           IF to_regclass('idx-knowledge_index-word_keys') IS NOT NULL THEN \
             ALTER INDEX \"idx-knowledge_index-word_keys\" \
               RENAME TO \"idx-knowledge_blocking_index-word_keys\"; \
           END IF; \
         END $$",
    )
    .await?;
    Ok(())
}

/// Schema 34 renames `knowledge_identities.asserted_by` to `provider`, and changes the value a
/// capture-written identity carries from `platform` to `illuminator`.
///
/// `provider` is the source of the row: an identity resolver id, `illuminator` for a link a capture showed,
/// or `model` for a guess. The old value named the platform, which answered nothing — the platform
/// is the scheme. Runs before the registry, which would otherwise create a `provider` column beside
/// the populated old one. Guarded, and the backfill is idempotent.
async fn rename_identity_provider<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ \
         BEGIN \
           IF EXISTS (SELECT 1 FROM information_schema.columns \
                       WHERE table_schema = current_schema() \
                         AND table_name = 'knowledge_identities' \
                         AND column_name = 'asserted_by') THEN \
             ALTER TABLE knowledge_identities RENAME COLUMN asserted_by TO provider; \
           END IF; \
           IF EXISTS (SELECT 1 FROM pg_constraint \
                       WHERE conname = 'knowledge_identities_asserted_by_not_null') THEN \
             ALTER TABLE knowledge_identities \
               RENAME CONSTRAINT knowledge_identities_asserted_by_not_null \
               TO knowledge_identities_provider_not_null; \
           END IF; \
           IF to_regclass('knowledge_identities') IS NOT NULL THEN \
             UPDATE knowledge_identities SET provider = 'illuminator' WHERE provider = 'platform'; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 35 puts provenance on the claim: `provider` and `method`.
///
/// Existing capture claims become `illuminator` / `capture`; resolver claims inherit the identity's
/// provider and method, which was the only place the answer's provenance lived before. The unique
/// index then gains `provider`, so two identity resolvers may assert one identity.
async fn add_claim_provenance<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ \
         BEGIN \
           IF to_regclass('knowledge_claims') IS NOT NULL THEN \
             ALTER TABLE knowledge_claims ADD COLUMN IF NOT EXISTS provider text; \
             ALTER TABLE knowledge_claims ADD COLUMN IF NOT EXISTS method text; \
             UPDATE knowledge_claims c \
                SET provider = COALESCE(c.provider, CASE \
                        WHEN c.user_observed_entity_id IS NOT NULL THEN 'illuminator' \
                        ELSE i.provider END), \
                    method = COALESCE(c.method, CASE \
                        WHEN c.user_observed_entity_id IS NOT NULL THEN 'capture' \
                        ELSE i.method END) \
               FROM knowledge_identities i \
              WHERE i.id = c.knowledge_identity_id; \
             UPDATE knowledge_claims SET provider = 'illuminator' WHERE provider IS NULL; \
             ALTER TABLE knowledge_claims ALTER COLUMN provider SET NOT NULL; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 36 removes `knowledge_claims.surface` and aligns the stored method with the vocabulary.
///
/// The raw handle is already on the observation; the claim only needs `(observation, user)`.
async fn retire_claim_surface<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ \
         BEGIN \
           IF to_regclass('knowledge_claims') IS NOT NULL THEN \
             ALTER TABLE knowledge_claims DROP COLUMN IF EXISTS surface; \
             UPDATE knowledge_claims SET method = 'observation' WHERE method = 'capture'; \
           END IF; \
           IF to_regclass('knowledge_identities') IS NOT NULL THEN \
             UPDATE knowledge_identities SET method = 'observation' WHERE method = 'capture'; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 37 removes the denormalized claim author; the observation link owns it.
async fn retire_claim_source_user<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ \
         BEGIN \
           IF to_regclass('knowledge_claims') IS NOT NULL THEN \
             ALTER TABLE knowledge_claims DROP COLUMN IF EXISTS source_user_id; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 38 removes the claim's route. Confidence is the best claim's score; nothing reads the
/// distinction between a handle and a text claim any more.
async fn retire_claim_basis<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ \
         BEGIN \
           IF to_regclass('knowledge_claims') IS NOT NULL THEN \
             ALTER TABLE knowledge_claims DROP COLUMN IF EXISTS basis; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Schema 39 deletes the claim edge: an identity is now an annotation on one entity, so
/// `knowledge_identities` gains `knowledge_entity_id` and `knowledge_claims` disappears.
///
/// All three affected tables are derived from observations plus `fetch_cache`, so they are dropped
/// rather than reshaped: identity rows were keyed globally, claims brokered them, and proximities
/// cited identity ids. `link` and `resolve --offline` rebuild the graph. The generation register's
/// `claims` count goes with the table.
async fn retire_claim_edge<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ BEGIN \
           IF to_regclass('knowledge_identities') IS NOT NULL \
              AND NOT EXISTS ( \
                SELECT 1 FROM information_schema.columns \
                 WHERE table_schema = current_schema() \
                   AND table_name = 'knowledge_identities' \
                   AND column_name = 'knowledge_entity_id' \
              ) THEN \
             DROP TABLE IF EXISTS knowledge_proximities; \
             DROP TABLE IF EXISTS knowledge_claims; \
             DROP TABLE IF EXISTS knowledge_identities; \
             IF to_regclass('knowledge_generations') IS NOT NULL THEN \
               ALTER TABLE knowledge_generations DROP COLUMN IF EXISTS claims; \
             END IF; \
           END IF; \
         END $sync$;",
    )
    .await?;
    Ok(())
}

/// Schema 33 finishes the object renames left behind by schemas 30–32, and drops the two legacy
/// tables that no model or command reads.
///
/// A table rename moves the table, not its constraints or indexes; the same is true of a column
/// rename for its NOT NULL constraint. These names are cosmetic but make every schema audit and
/// error message point at a table that no longer exists. Guarded throughout, so a synced or fresh
/// database is untouched.
async fn rename_stale_objects<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        r#"
DO $sync$
DECLARE
    r record;
    target text;
    schema_name text := current_schema();
BEGIN
    IF to_regclass(format('%I.fetch_cache', schema_name)) IS NOT NULL THEN
        FOR r IN
            SELECT conname FROM pg_constraint
             WHERE conrelid = format('%I.fetch_cache', schema_name)::regclass
               AND conname LIKE 'resolution_cache%'
        LOOP
            EXECUTE format(
                'ALTER TABLE %I.fetch_cache RENAME CONSTRAINT %I TO %I',
                schema_name,
                r.conname,
                replace(r.conname, 'resolution_cache', 'fetch_cache')
            );
        END LOOP;
        IF to_regclass(format('%I.%I', schema_name, 'idx-resolution_cache-resolution_cache_key')) IS NOT NULL
           AND to_regclass(format('%I.%I', schema_name, 'idx-fetch_cache-fetch_cache_key')) IS NULL THEN
            EXECUTE format(
                'ALTER INDEX %I.%I RENAME TO %I',
                schema_name,
                'idx-resolution_cache-resolution_cache_key',
                'idx-fetch_cache-fetch_cache_key'
            );
        END IF;
    END IF;

    IF to_regclass(format('%I.knowledge_blocking_index', schema_name)) IS NOT NULL THEN
        FOR r IN
            SELECT conname FROM pg_constraint
             WHERE conrelid = format('%I.knowledge_blocking_index', schema_name)::regclass
               AND (conname LIKE 'knowledge_index%' OR conname LIKE 'fk-knowledge_index%')
        LOOP
            EXECUTE format(
                'ALTER TABLE %I.knowledge_blocking_index RENAME CONSTRAINT %I TO %I',
                schema_name,
                r.conname,
                replace(r.conname, 'knowledge_index', 'knowledge_blocking_index')
            );
        END LOOP;
    END IF;

    IF to_regclass(format('%I.knowledge_identities', schema_name)) IS NOT NULL THEN
        IF EXISTS (
            SELECT 1 FROM pg_constraint
             WHERE conrelid = format('%I.knowledge_identities', schema_name)::regclass
               AND conname = 'knowledge_identities_source_not_null') THEN
            EXECUTE format(
                'ALTER TABLE %I.knowledge_identities RENAME CONSTRAINT %I TO %I',
                schema_name,
                'knowledge_identities_source_not_null',
                'knowledge_identities_asserted_by_not_null'
            );
        END IF;
    END IF;

    IF to_regclass(format('%I.knowledge_entities', schema_name)) IS NOT NULL THEN
        FOR r IN
            SELECT conname FROM pg_constraint
             WHERE conrelid = format('%I.knowledge_entities', schema_name)::regclass
               AND (conname = 'knowledge_entities_pkey1'
                    OR conname LIKE '%_not_null1')
        LOOP
            target := left(r.conname, length(r.conname) - 1);
            IF NOT EXISTS (
                SELECT 1 FROM pg_constraint
                 WHERE conrelid = format('%I.knowledge_entities', schema_name)::regclass
                   AND conname = target
            ) THEN
                EXECUTE format(
                    'ALTER TABLE %I.knowledge_entities RENAME CONSTRAINT %I TO %I',
                    schema_name,
                    r.conname,
                    target
                );
            END IF;
        END LOOP;
    END IF;
END
$sync$;
"#,
    )
    .await?;
    Ok(())
}

/// These two predate the current model and have no reader. Their rows were historical; the model
/// keeps the current illumination and search data.
async fn drop_legacy_tables<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        r#"
DO $sync$
DECLARE
    schema_name text := current_schema();
BEGIN
    EXECUTE format('DROP TABLE IF EXISTS %I.xqueries', schema_name);
    EXECUTE format('DROP TABLE IF EXISTS %I.illuminations_legacy', schema_name);
END
$sync$;
"#,
    )
    .await?;
    Ok(())
}

/// Schema 43 moves the rows of the renamed v1 entity table into `user_observed_entities`.
///
/// The v1 table held one row per captured mention with exactly the observation columns, so the
/// rows carry over verbatim and keep their ids. Runs after the registry, which creates the target;
/// the source is dropped once adopted, as schema 16 did for `knowledge_user`.
async fn adopt_v1_observations<C: ConnectionTrait>(conn: &C) -> Result<(), DbErr> {
    conn.execute_unprepared(
        "DO $sync$ BEGIN \
           IF to_regclass('knowledge_entities_v1') IS NOT NULL THEN \
             INSERT INTO user_observed_entities \
               (id, user_id, capture_id, illumination_id, position, created_at, name, \
                entity_type, description, search_query, platform, platform_handle, \
                platform_display_name) \
             SELECT id, user_id, capture_id, illumination_id, position, created_at, name, \
                    entity_type, description, search_query, platform, platform_handle, \
                    platform_display_name \
             FROM knowledge_entities_v1 \
             ON CONFLICT (id) DO NOTHING; \
             IF pg_get_serial_sequence('user_observed_entities', 'id') IS NOT NULL THEN \
               PERFORM setval( \
                 pg_get_serial_sequence('user_observed_entities', 'id'), \
                 (SELECT COALESCE(MAX(id), 1) FROM user_observed_entities) \
               ); \
             END IF; \
             DROP TABLE knowledge_entities_v1; \
           END IF; \
         END $sync$",
    )
    .await?;
    Ok(())
}

/// Reconcile the model schema, manual indexes, and applied version atomically.
pub async fn sync_schema(conn: &DatabaseConnection) -> anyhow::Result<()> {
    run_schema_sync(conn, false).await?;
    tracing::info!(
        schema_version = REQUIRED_SCHEMA_VERSION,
        "Synchronized Postgres schema"
    );
    Ok(())
}

/// Run the same reconciliation and roll it back, reporting whether it would succeed.
///
/// PostgreSQL DDL is transactional, so this answers "would this release's sync work?" without a
/// dump: every step, including the marker write, is undone. The advisory lock goes with the
/// transaction.
pub async fn sync_schema_dry_run(conn: &DatabaseConnection) -> anyhow::Result<()> {
    run_schema_sync(conn, true).await?;
    tracing::info!(
        schema_version = REQUIRED_SCHEMA_VERSION,
        "Schema dry run succeeded; rolled back"
    );
    Ok(())
}

async fn run_schema_sync(conn: &DatabaseConnection, dry_run: bool) -> anyhow::Result<()> {
    const DRY_RUN_ROLLBACK: &str = "schema dry run: rolling back";
    let registry = conn.get_schema_registry("dreamscroll::model::*");

    let outcome = conn
        .transaction::<_, (), DbErr>(|transaction| {
            Box::pin(async move {
            transaction
                .execute_unprepared("SELECT pg_advisory_xact_lock(20261016, 1)")
                .await?;
            let marker_table = transaction
                .query_one_raw(Statement::from_string(
                    DatabaseBackend::Postgres,
                    "SELECT to_regclass('dreamscroll_schema_version')::text",
                ))
                .await?
                .expect("to_regclass always returns one row");
            let marker_table_name: Option<String> = marker_table.try_get_by_index(0)?;
            if marker_table_name.is_some()
                && let Some(marker) = transaction
                    .query_one_raw(Statement::from_string(
                        DatabaseBackend::Postgres,
                        "SELECT version FROM dreamscroll_schema_version WHERE id = 1",
                    ))
                    .await?
            {
                let applied_version: i32 = marker.try_get_by_index(0)?;
                if applied_version > REQUIRED_SCHEMA_VERSION {
                    return Err(DbErr::Custom(format!(
                        "database schema version {applied_version} is newer than this binary's required version {REQUIRED_SCHEMA_VERSION}; refusing to sync"
                    )));
                }
            }

            retire_reshaped_claim_tables(transaction).await?;
            retire_proximities(transaction).await?;
            retire_merge_audit(transaction).await?;
            retire_capture_scoped_entities(transaction).await?;
            require_origin_observation(transaction).await?;
            relax_verdict_columns(transaction).await?;
            rename_identity_asserted_by(transaction).await?;
            rename_cache_table(transaction).await?;
            rename_blocking_index_table(transaction).await?;
            rename_stale_objects(transaction).await?;
            rename_identity_provider(transaction).await?;
            add_claim_provenance(transaction).await?;
            retire_claim_surface(transaction).await?;
            retire_claim_source_user(transaction).await?;
            retire_claim_basis(transaction).await?;
            retire_claim_edge(transaction).await?;
            drop_legacy_tables(transaction).await?;
            indexes::task_run::before_schema_sync(transaction).await?;
            indexes::knowledge::before_schema_sync(transaction).await?;
            add_inference_kind(transaction).await?;
            registry.sync(transaction).await?;
            // After the registry has created the new tables: the observations move across before the
            // old ones are dropped. `link` rebuilds the entities from them.
            retire_legacy_observation_tables(transaction).await?;
            adopt_v1_observations(transaction).await?;
            indexes::task_run::after_schema_sync(transaction).await?;
            indexes::inference_meta::after_schema_sync(transaction).await?;
            indexes::knowledge::after_schema_sync(transaction).await?;
            transaction
                .execute_unprepared(
                    "CREATE TABLE IF NOT EXISTS dreamscroll_schema_version (\
                        id SMALLINT PRIMARY KEY CHECK (id = 1), \
                        version INTEGER NOT NULL\
                    )",
                )
                .await?;
            transaction
                .execute_raw(Statement::from_sql_and_values(
                    DatabaseBackend::Postgres,
                    "INSERT INTO dreamscroll_schema_version (id, version) VALUES (1, $1) \
                     ON CONFLICT (id) DO UPDATE SET version = EXCLUDED.version",
                    [REQUIRED_SCHEMA_VERSION.into()],
                ))
                .await?;
            if dry_run {
                return Err(DbErr::Custom(DRY_RUN_ROLLBACK.to_owned()));
            }
            Ok(())
        })
    })
    .await;

    match outcome {
        Ok(()) => Ok(()),
        Err(sea_orm::TransactionError::Transaction(DbErr::Custom(message)))
            if dry_run && message == DRY_RUN_ROLLBACK =>
        {
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

/// Reject an application start when its minimum required schema was not applied.
pub async fn check_schema_version(conn: &DatabaseConnection) -> anyhow::Result<()> {
    let table = conn
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT to_regclass('dreamscroll_schema_version')::text",
        ))
        .await?
        .expect("to_regclass always returns one row");
    let table_name: Option<String> = table.try_get_by_index(0)?;
    if table_name.is_none() {
        anyhow::bail!("database schema version is missing; run `dreamscroll_db sync_schema`");
    }

    let row = conn
        .query_one_raw(Statement::from_string(
            DatabaseBackend::Postgres,
            "SELECT version FROM dreamscroll_schema_version WHERE id = 1",
        ))
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "database schema version row is missing; run `dreamscroll_db sync_schema`"
            )
        })?;
    let applied_version: i32 = row.try_get_by_index(0)?;
    if applied_version < REQUIRED_SCHEMA_VERSION {
        anyhow::bail!(
            "database schema version {applied_version} is below required version {REQUIRED_SCHEMA_VERSION}; run `dreamscroll_db sync_schema`"
        );
    }

    tracing::info!(
        required_schema_version = REQUIRED_SCHEMA_VERSION,
        applied_schema_version = applied_version,
        "Database schema is compatible"
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use sea_orm::{
        ConnectionTrait, DatabaseBackend, DbErr, EntityTrait, PaginatorTrait, RuntimeErr, Statement,
    };

    use crate::test_support::{db_or_skip, fixtures};

    use super::{check_schema_version, sync_schema};

    #[tokio::test]
    async fn schema_sync_restores_required_origin_observation() {
        db_or_skip!(db);
        let conn = &db.conn;
        conn.execute_unprepared(
            "ALTER TABLE knowledge_entities ALTER COLUMN origin_observation_id DROP NOT NULL",
        )
        .await
        .expect("the test starts from a nullable column");

        sync_schema(conn)
            .await
            .expect("sync should restore the schema invariant");

        let row = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT is_nullable FROM information_schema.columns \
                  WHERE table_schema = current_schema() \
                    AND table_name = 'knowledge_entities' \
                    AND column_name = 'origin_observation_id'",
            ))
            .await
            .expect("column lookup")
            .expect("the column exists");
        assert_eq!(row.try_get_by_index::<String>(0).unwrap(), "NO");
    }

    #[tokio::test]
    async fn dry_run_rolls_back_the_marker_write() {
        db_or_skip!(db);
        let conn = &db.conn;

        conn.execute_unprepared("UPDATE dreamscroll_schema_version SET version = 0 WHERE id = 1")
            .await
            .expect("the test starts from a stale marker");

        super::sync_schema_dry_run(conn)
            .await
            .expect("the dry run should succeed against a current schema");

        let row = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT version FROM dreamscroll_schema_version WHERE id = 1",
            ))
            .await
            .expect("marker lookup")
            .expect("the marker row exists");
        assert_eq!(
            row.try_get_by_index::<i32>(0).unwrap(),
            0,
            "the dry run's marker write must roll back"
        );

        sync_schema(conn).await.expect("restore the marker");
    }

    #[tokio::test]
    async fn repeated_schema_sync_preserves_backfill_task_uniqueness() {
        db_or_skip!(db);
        let conn = &db.conn;

        sync_schema(conn)
            .await
            .expect("first explicit schema sync should succeed");
        sync_schema(conn)
            .await
            .expect("repeated explicit schema sync should succeed");
        check_schema_version(conn)
            .await
            .expect("sync should record a compatible schema version");

        insert_task_run(conn, 1, "schema-sync-run-1")
            .await
            .expect("first tagged run should insert");
        let duplicate = insert_task_run(conn, 2, "schema-sync-run-2")
            .await
            .expect_err("same backfill/logical task must remain unique across run numbers");
        let database_error = match &duplicate {
            DbErr::Exec(RuntimeErr::SqlxError(error))
            | DbErr::Query(RuntimeErr::SqlxError(error)) => error
                .as_database_error()
                .expect("duplicate should be a PostgreSQL database error"),
            error => panic!("expected unique violation, got {error}"),
        };
        assert_eq!(database_error.code().as_deref(), Some("23505"));
        assert_eq!(
            database_error.constraint(),
            Some("idx-task_runs-backfill_task")
        );
    }

    /// Schema 16 retires the staging table. The observations are the only irreplaceable data here,
    /// so they move across before `knowledge_user` goes; the entities are rebuilt by `link`.
    #[tokio::test]
    async fn legacy_observations_move_into_the_single_table() {
        db_or_skip!(db);
        let conn = &db.conn;

        let user_id = crate::test_support::fixtures::user(&db, "retire").await;
        let capture_id = crate::test_support::fixtures::capture(&db, user_id).await;
        let illumination_id =
            crate::test_support::fixtures::illumination(&db, user_id, capture_id).await;

        conn.execute_unprepared(
            "CREATE TABLE knowledge_user ( \
               id integer PRIMARY KEY, user_id integer NOT NULL, capture_id integer NOT NULL, \
               illumination_id integer NOT NULL, position integer NOT NULL, \
               created_at timestamptz NOT NULL DEFAULT now(), name text NOT NULL, \
               entity_type text NOT NULL, description text, search_query text, platform text, \
               platform_handle text, platform_display_name text)",
        )
        .await
        .expect("the legacy table should be creatable");
        conn.execute_unprepared(&format!(
            "INSERT INTO knowledge_user \
               (id, user_id, capture_id, illumination_id, position, name, entity_type) \
             VALUES (7, {user_id}, {capture_id}, {illumination_id}, 0, 'Train Dreams', 'book')"
        ))
        .await
        .expect("the legacy row should insert");

        super::retire_legacy_observation_tables(conn)
            .await
            .expect("retirement should succeed");

        let row = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT to_regclass('knowledge_user')::text, \
                        (SELECT name FROM user_observed_entities WHERE id = 7)",
            ))
            .await
            .expect("inspecting the retired schema should succeed")
            .expect("the inspection query always returns one row");

        let legacy: Option<String> = row.try_get_by_index(0).expect("legacy table name");
        let carried: Option<String> = row.try_get_by_index(1).expect("carried observation");
        assert!(legacy.is_none(), "the legacy table should be gone");
        assert_eq!(
            carried.as_deref(),
            Some("Train Dreams"),
            "observations must survive"
        );

        super::retire_legacy_observation_tables(conn)
            .await
            .expect("retirement should be repeatable");
    }

    #[tokio::test]
    async fn schema_version_guard_rejects_stale_and_missing_markers() {
        db_or_skip!(db);
        let conn = &db.conn;

        conn.execute_unprepared("UPDATE dreamscroll_schema_version SET version = 0 WHERE id = 1")
            .await
            .expect("downgrading the test marker should succeed");
        let stale_error = check_schema_version(conn)
            .await
            .expect_err("an older schema marker must fail the startup check");
        let stale_error = stale_error.to_string();
        assert!(stale_error.contains("below required version"));
        assert!(stale_error.contains("dreamscroll_db sync_schema"));

        conn.execute_unprepared("DROP TABLE dreamscroll_schema_version")
            .await
            .expect("dropping the test marker should succeed");
        let missing_error = check_schema_version(conn)
            .await
            .expect_err("a missing schema marker must fail the startup check");
        assert!(
            missing_error
                .to_string()
                .contains("schema version is missing")
        );
    }

    #[tokio::test]
    async fn schema_sync_drops_manual_indexes_only_in_current_schema() {
        db_or_skip!(db);
        let conn = &db.conn;

        let current_schema = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT current_schema()",
            ))
            .await
            .expect("reading the current schema should succeed")
            .expect("current_schema should return one row");
        let current_schema: String = current_schema
            .try_get_by_index(0)
            .expect("current schema should be text");
        let other_schema = format!("test_index_scope_{}", uuid::Uuid::new_v4().simple());

        conn.execute_unprepared(&format!("CREATE SCHEMA {other_schema}"))
            .await
            .expect("creating the other schema should succeed");
        conn.execute_unprepared(&format!(
            "CREATE TABLE {other_schema}.task_runs (backfill_id TEXT, logical_id TEXT)"
        ))
        .await
        .expect("creating the other task_runs table should succeed");
        conn.execute_unprepared(&format!(
            "CREATE UNIQUE INDEX \"idx-task_runs-backfill_task\" \
             ON {other_schema}.task_runs (backfill_id, logical_id)"
        ))
        .await
        .expect("creating the same-named index in the other schema should succeed");

        conn.execute_unprepared("DROP INDEX IF EXISTS \"idx-task_runs-backfill_task\"")
            .await
            .expect("dropping the current schema index should succeed");
        conn.execute_unprepared(&format!(
            "SET search_path TO {current_schema}, {other_schema}"
        ))
        .await
        .expect("setting the multi-schema search path should succeed");
        sync_schema(conn)
            .await
            .expect("schema sync should succeed with a multi-schema search path");

        let index = conn
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "SELECT EXISTS (SELECT 1 FROM pg_indexes \
                 WHERE schemaname = $1 AND indexname = $2)",
                [
                    other_schema.as_str().into(),
                    "idx-task_runs-backfill_task".into(),
                ],
            ))
            .await
            .expect("checking the other schema index should succeed")
            .expect("EXISTS should return one row");
        let exists: bool = index
            .try_get_by_index(0)
            .expect("EXISTS result should be boolean");
        assert!(exists, "schema sync must preserve the other schema's index");

        conn.execute_unprepared(&format!("DROP SCHEMA {other_schema} CASCADE"))
            .await
            .expect("cleaning up the other schema should succeed");
    }

    #[tokio::test]
    async fn schema_sync_refuses_to_downgrade_a_newer_marker() {
        db_or_skip!(db);
        let conn = &db.conn;

        conn.execute_unprepared(&format!(
            "UPDATE dreamscroll_schema_version SET version = {} WHERE id = 1",
            super::REQUIRED_SCHEMA_VERSION + 1
        ))
        .await
        .expect("advancing the marker should succeed");
        let error = sync_schema(conn)
            .await
            .expect_err("an older binary must not sync over a newer schema marker");
        assert!(
            error
                .to_string()
                .contains("newer than this binary's required version")
        );

        let marker = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT version FROM dreamscroll_schema_version WHERE id = 1",
            ))
            .await
            .expect("reading the schema marker should succeed")
            .expect("the schema marker should exist");
        let version: i32 = marker
            .try_get_by_index(0)
            .expect("schema marker version should be an integer");
        assert_eq!(version, super::REQUIRED_SCHEMA_VERSION + 1);
        check_schema_version(conn)
            .await
            .expect("newer schema markers should remain compatible at startup");
    }

    async fn insert_task_run(
        conn: &sea_orm::DatabaseConnection,
        run_number: i32,
        run_id: &str,
    ) -> Result<(), DbErr> {
        conn.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "INSERT INTO task_runs \
            (logical_id, run_id, run_number, backfill_id, task_type, entity_owner_id, \
             entity_type, entity_id, status_code, attempts) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            [
                "schema-sync-logical".into(),
                run_id.into(),
                run_number.into(),
                "schema-sync-backfill".into(),
                "test".into(),
                1.into(),
                "capture".into(),
                1.into(),
                0.into(),
                0.into(),
            ],
        ))
        .await?;
        Ok(())
    }

    /// Schema 39 replaces the claim edge with an annotation on the identity. The migration drops
    /// the three derived tables and lets the registry rebuild the identity table in the new shape.
    #[tokio::test]
    async fn schema_39_rebuilds_the_claim_edge_tables() {
        db_or_skip!(db);
        let conn = &db.conn;

        conn.execute_unprepared(
            "DROP TABLE IF EXISTS knowledge_proximities CASCADE; \
             DROP TABLE IF EXISTS knowledge_identities CASCADE; \
             CREATE TABLE knowledge_claims ( \
               id serial primary key, knowledge_entity_id int, knowledge_identity_id int, \
               provider text, method text, user_observed_entity_id int, \
               observed_at timestamptz default now()); \
             CREATE TABLE knowledge_identities ( \
               id serial primary key, scheme text, external_id text, label text, \
               description text, classes text[] default '{}', provider text, method text, \
               confidence real, first_seen timestamptz default now()); \
             CREATE TABLE knowledge_proximities \
               (id serial primary key, knowledge_identity_id int); \
             ALTER TABLE knowledge_generations ADD COLUMN IF NOT EXISTS claims int; \
             UPDATE dreamscroll_schema_version SET version = 38 WHERE id = 1;",
        )
        .await
        .expect("the schema-38 stand-in should build");

        sync_schema(conn)
            .await
            .expect("schema 39 should migrate the stand-in");

        let row = conn
            .query_one_raw(Statement::from_string(
                DatabaseBackend::Postgres,
                "SELECT to_regclass('knowledge_claims') IS NULL, \
                        EXISTS (SELECT 1 FROM information_schema.columns \
                                 WHERE table_schema = current_schema() \
                                   AND table_name = 'knowledge_identities' \
                                   AND column_name = 'knowledge_entity_id'), \
                        EXISTS (SELECT 1 FROM information_schema.columns \
                                 WHERE table_schema = current_schema() \
                                   AND table_name = 'knowledge_generations' \
                                   AND column_name = 'claims'), \
                        EXISTS (SELECT 1 FROM pg_indexes \
                                 WHERE schemaname = current_schema() \
                                   AND tablename = 'knowledge_identities' \
                                   AND indexname = 'idx-knowledge_identities_entity_provider_identity')",
            ))
            .await
            .expect("reading the migrated shape should succeed")
            .expect("the shape query returns one row");

        assert!(
            row.try_get_by_index::<bool>(0).unwrap(),
            "the claim table is gone"
        );
        assert!(
            row.try_get_by_index::<bool>(1).unwrap(),
            "the identity carries its entity"
        );
        assert!(
            !row.try_get_by_index::<bool>(2).unwrap(),
            "the generation no longer counts claims"
        );
        assert!(
            row.try_get_by_index::<bool>(3).unwrap(),
            "the per-provider uniqueness exists"
        );
    }

    /// A repeat sync must not rerun the schema-39 teardown: identity rows are live data between
    /// rebuilds, and the migration is guarded on the old (no `knowledge_entity_id`) shape.
    #[tokio::test]
    async fn repeated_sync_keeps_identity_annotations() {
        db_or_skip!(db);
        let entity = fixtures::knowledge_entity_with_member(&db, "Keep My Identity").await;
        fixtures::identity(&db, entity, "wikidata", "Q1", "wikidata", None, None).await;

        sync_schema(&db.conn)
            .await
            .expect("a repeat sync should succeed");

        assert_eq!(
            crate::model::knowledge_identity::Entity::find()
                .count(&db.conn)
                .await
                .unwrap(),
            1,
            "a synced graph keeps its annotations"
        );
    }
}
