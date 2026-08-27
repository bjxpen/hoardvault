use crate::context::AppContext;
use crate::ingest::IngestService;
use domain::*;

pub async fn process_one_job(ctx: &AppContext) -> Result<bool, String> {
    let Some(job) = ctx
        .jobs
        .lease_next("worker", 60)
        .await
        .map_err(|e| e.0)?
    else {
        return Ok(false);
    };
    let ingest = IngestService::new(ctx.clone());
    let cap = job
        .payload
        .get("scrape_image_cap")
        .and_then(|v| v.as_u64())
        .unwrap_or(ctx.config.max_scrape_images as u64) as u32;
    let overwrite = job
        .payload
        .get("overwrite")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let stub = job
        .payload
        .get("stub")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if stub {
        ctx.jobs
            .ack(job.id, JobState::Succeeded, job.result.clone())
            .await
            .map_err(|e| e.0)?;
        return Ok(true);
    }

    let Some(item_id) = job.item_id else {
        ctx.jobs
            .ack(
                job.id,
                JobState::Failed,
                serde_json::json!({"error": "no item"}),
            )
            .await
            .map_err(|e| e.0)?;
        return Ok(true);
    };

    let url = match SimpleUrl::parse(&job.url) {
        Ok(u) => u,
        Err(e) => {
            ctx.jobs
                .ack(
                    job.id,
                    JobState::Failed,
                    serde_json::json!({"error": e}),
                )
                .await
                .map_err(|e| e.0)?;
            return Ok(true);
        }
    };

    let Some(plugin) = ctx.plugins.select(&url) else {
        // unknown URL — stub already stored; do not generic-scrape
        ctx.jobs
            .ack(
                job.id,
                JobState::Succeeded,
                serde_json::json!({"stub": true, "reason": "no_plugin"}),
            )
            .await
            .map_err(|e| e.0)?;
        return Ok(true);
    };

    let pctx = ctx.plugin_ctx();
    match plugin.extract(&url, &pctx).await {
        Ok(extract) => {
            match ingest.persist_extract(item_id, extract, overwrite, cap).await {
                Ok(item) => {
                    let state = if item.challenge_needed {
                        JobState::NeedsChallenge
                    } else if !item.warnings.is_empty() {
                        JobState::Partial
                    } else {
                        JobState::Succeeded
                    };
                    if item.challenge_needed {
                        ctx.jobs
                            .set_state(job.id, JobState::NeedsChallenge, None)
                            .await
                            .map_err(|e| e.0)?;
                    } else {
                        ctx.jobs
                            .ack(
                                job.id,
                                state,
                                serde_json::json!({"item_id": item.id.to_string()}),
                            )
                            .await
                            .map_err(|e| e.0)?;
                    }
                }
                Err(e) => {
                    ctx.jobs
                        .retry(job.id, &e, 10)
                        .await
                        .map_err(|e| e.0)?;
                }
            }
        }
        Err(ExtractError::BlockedChallenge { host, detail }) => {
            if let Some(mut item) = ctx.catalog.get_item(item_id).await.map_err(|e| e.0)? {
                item.challenge_needed = true;
                item.status = ItemStatus::NeedsReview;
                item.warnings
                    .push(format!("Challenge on {host}: {detail}"));
                ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;
            }
            ctx.jobs
                .set_state(
                    job.id,
                    JobState::NeedsChallenge,
                    Some(format!("blocked_challenge {host}")),
                )
                .await
                .map_err(|e| e.0)?;
        }
        Err(ExtractError::AmbiguousWork { candidates }) => {
            ctx.catalog
                .save_work_candidates(item_id, candidates.clone())
                .await
                .map_err(|e| e.0)?;
            if let Some(mut item) = ctx.catalog.get_item(item_id).await.map_err(|e| e.0)? {
                item.status = ItemStatus::NeedsReview;
                item.warnings
                    .push("ambiguous_work: pick a candidate to continue enrichment".into());
                ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;
            }
            ctx.jobs
                .ack(
                    job.id,
                    JobState::Partial,
                    serde_json::json!({"error": "ambiguous_work", "n": candidates.len()}),
                )
                .await
                .map_err(|e| e.0)?;
        }
        Err(ExtractError::NotAPost) | Err(ExtractError::NotFound) => {
            let code = "not_a_post";
            if let Some(mut item) = ctx.catalog.get_item(item_id).await.map_err(|e| e.0)? {
                item.status = ItemStatus::NeedsReview;
                item.warnings.push(code.into());
                ctx.catalog.upsert_item(item).await.map_err(|e| e.0)?;
            }
            ctx.jobs
                .ack(job.id, JobState::Failed, serde_json::json!({"error": code}))
                .await
                .map_err(|e| e.0)?;
        }
        Err(e) => {
            let msg = e.to_string();
            ctx.jobs.retry(job.id, &msg, 15).await.map_err(|e| e.0)?;
        }
    }
    Ok(true)
}

/// Poll helper for the composition root. Sleep between calls lives in the binary
/// so this crate does not depend on tokio except in tests.
pub async fn worker_loop(ctx: AppContext) {
    loop {
        match process_one_job(&ctx).await {
            Ok(true) => continue,
            Ok(false) => return,
            Err(e) => {
                ctx.logger.error(&format!("worker: {e}"));
                return;
            }
        }
    }
}
