use domain::*;

/// Default re-scrape merge:
/// - fill empties
/// - refresh unlocked raw extras
/// - never clobber notes, user images, user cover, user title/work_title,
///   user-edited/deleted characters
///
/// `overwrite` is the explicit "overwrite from scrape" path.
pub fn merge_extract(existing: &Item, incoming: &ExtractResult, overwrite: bool) -> Item {
    let mut out = existing.clone();
    let lock = |field: &str| existing.is_user_modified(field) && !overwrite;

    if !lock("title") && (overwrite || existing.title.is_empty()) && !incoming.title.is_empty() {
        out.title = incoming.title.clone();
    }
    if !lock("work_title")
        && (overwrite || existing.work_title.is_empty())
        && !incoming.work_title.is_empty()
    {
        out.work_title = incoming.work_title.clone();
    }
    if !lock("item_type")
        && (overwrite || matches!(existing.item_type, ItemType::Unknown))
        && !matches!(incoming.suggested_type, ItemType::Unknown)
    {
        out.item_type = incoming.suggested_type.clone();
    }
    if !lock("description")
        && (overwrite || existing.description.is_empty())
        && !incoming.description.is_empty()
    {
        out.description = cap_description(&incoming.description);
    }
    if !lock("art_style")
        && (overwrite || existing.art_style.is_empty())
        && !incoming.art_style.is_empty()
    {
        out.art_style = incoming.art_style.clone();
    }
    if !lock("tags") && (overwrite || existing.tags.is_empty()) && !incoming.tags.is_empty() {
        out.tags = incoming.tags.clone();
    }
    // notes: never clobber
    if overwrite && !existing.is_user_modified("notes") && existing.notes.is_empty() {
        // still don't invent notes from scrape
    }

    if !lock("transcript") {
        if let Some(t) = incoming.extra.get("transcript").and_then(|v| v.as_str()) {
            if overwrite || existing.transcript.is_empty() {
                out.transcript = transcript_head_tail(t);
            }
        }
    }
    if !lock("vlm_notes") {
        if let Some(t) = incoming.extra.get("vlm_notes").and_then(|v| v.as_str()) {
            if overwrite || existing.vlm_notes.is_empty() {
                out.vlm_notes = t.to_string();
            }
        }
    }

    // extras: refresh unlocked raw extras
    if overwrite || !existing.is_user_modified("extra") {
        out.extra = merge_json(&existing.extra, &incoming.extra);
    }
    out.metadata = merge_json(&existing.metadata, &incoming.metadata);

    if !incoming.plugin_name.is_empty() {
        out.plugin_name = Some(incoming.plugin_name.clone());
        out.plugin_version = Some(incoming.plugin_version.clone());
    }
    out.geo_locked_sources = incoming.geo_locked_sources.clone();
    out.challenge_needed = incoming.challenge_needed;
    if !incoming.warnings.is_empty() {
        for w in &incoming.warnings {
            if !out.warnings.contains(w) {
                out.warnings.push(w.clone());
            }
        }
    }
    out.low_confidence_fields = incoming.low_confidence_fields.clone();

    if incoming.extracted_work.is_some() {
        let mut md = out.metadata.clone();
        if let serde_json::Value::Object(ref mut map) = md {
            map.insert(
                "extracted_work".into(),
                serde_json::to_value(&incoming.extracted_work).unwrap_or(serde_json::Value::Null),
            );
        }
        out.metadata = md;
    }

    if out.title.is_empty() && !incoming.title.is_empty() && !lock("title") {
        out.title = incoming.title.clone();
    }
    if out.status == ItemStatus::NeedsReview
        && !out.title.is_empty()
        && incoming.low_confidence_fields.is_empty()
        && !incoming.challenge_needed
    {
        out.status = ItemStatus::Draft;
    }
    out
}

fn merge_json(old: &serde_json::Value, new: &serde_json::Value) -> serde_json::Value {
    match (old, new) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            let mut m = a.clone();
            for (k, v) in b {
                m.insert(k.clone(), v.clone());
            }
            serde_json::Value::Object(m)
        }
        (_, b) if !b.is_null() => b.clone(),
        (a, _) => a.clone(),
    }
}

pub fn apply_patch(item: &mut Item, patch: ItemPatch) {
    if let Some(v) = patch.title {
        item.title = v;
        item.mark_user_modified("title");
    }
    if let Some(v) = patch.work_title {
        item.work_title = v;
        item.mark_user_modified("work_title");
    }
    if let Some(v) = patch.item_type {
        item.item_type = v;
        item.mark_user_modified("item_type");
    }
    if let Some(v) = patch.description {
        item.description = v;
        item.mark_user_modified("description");
    }
    if let Some(v) = patch.art_style {
        item.art_style = v;
        item.mark_user_modified("art_style");
    }
    if let Some(v) = patch.tags {
        item.tags = v;
        item.mark_user_modified("tags");
    }
    if let Some(v) = patch.notes {
        item.notes = v;
        item.mark_user_modified("notes");
    }
    if let Some(v) = patch.status {
        item.status = v;
        item.mark_user_modified("status");
    }
    if let Some(v) = patch.transcript {
        item.transcript = v;
        item.mark_user_modified("transcript");
    }
    if let Some(v) = patch.vlm_notes {
        item.vlm_notes = v;
        item.mark_user_modified("vlm_notes");
    }
    if let Some(v) = patch.verified {
        item.verified = v;
        item.status = if v {
            ItemStatus::Verified
        } else {
            item.status
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        Item::stub(Some("https://example.com/x".into()), 1, 5)
    }

    #[test]
    fn t_ed_02_fill_empties_do_not_clobber() {
        let mut existing = item();
        existing.title = "User Title".into();
        existing.mark_user_modified("title");
        existing.notes = "my notes".into();
        existing.mark_user_modified("notes");
        let incoming = ExtractResult {
            title: "Scraped".into(),
            work_title: "Work".into(),
            description: "desc".into(),
            plugin_name: "yt".into(),
            plugin_version: "1".into(),
            ..Default::default()
        };
        let merged = merge_extract(&existing, &incoming, false);
        assert_eq!(merged.title, "User Title");
        assert_eq!(merged.work_title, "Work");
        assert_eq!(merged.description, "desc");
        assert_eq!(merged.notes, "my notes");
    }

    #[test]
    fn t_ed_03_overwrite_from_scrape() {
        let mut existing = item();
        existing.title = "User Title".into();
        existing.mark_user_modified("title");
        existing.notes = "keep".into();
        existing.mark_user_modified("notes");
        let incoming = ExtractResult {
            title: "Scraped".into(),
            ..Default::default()
        };
        let merged = merge_extract(&existing, &incoming, true);
        assert_eq!(merged.title, "Scraped");
        assert_eq!(merged.notes, "keep");
    }
}
