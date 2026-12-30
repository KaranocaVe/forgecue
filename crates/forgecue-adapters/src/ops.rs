//! Shared internal execution combinators for Forge adapters:
//! - Paginated HTTP response classification, rate-limit extraction, bounded decoding, and
//!   follow-up page error tagging ([`send_page_json`], [`send_page_bytes`], [`classify_and_read_json`])
//! - Bounded-concurrency per-item action executor ([`execute_per_item_actions`])
//! - Chunked / grouped batch action executors ([`execute_chunked_actions`], [`execute_grouped_chunked_actions`])

#[cfg(feature = "git-forges")]
use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use forgecue_models::{CoreError, ErrorKind};
use reqwest::header::HeaderMap;
use reqwest::{Method, Response};
use serde::de::DeserializeOwned;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use url::Url;

#[cfg(feature = "git-forges")]
use crate::http::validate_path_segment;
use crate::http::{
    ForgeHttpClient, MAX_LIST_JSON_BYTES, classify_http_error, parse_exhausted_rate_limit_reset,
    read_bytes_bounded,
};
use crate::traits::ActionOutcome;

/// Default maximum concurrent requests for per-item bulk actions (mark read / done / resolve).
pub(crate) const DEFAULT_ACTION_CONCURRENCY: usize = 6;

/// Decoded paginated response along with response headers and any exhausted rate-limit reset.
pub(crate) struct PageResponse<T> {
    pub(crate) data: T,
    pub(crate) headers: HeaderMap,
    pub(crate) rate_limit_reset_at: Option<DateTime<Utc>>,
}

/// Tag `err` as a follow-up page error when `is_followup_page` is `true`, preserving any
/// existing `is_page_error` flag when `false`.
pub(crate) const fn tag_page_error(err: CoreError, is_followup_page: bool) -> CoreError {
    if is_followup_page {
        err.with_page_error(true)
    } else {
        err
    }
}

/// Classify non-2xx HTTP status, extract exhausted rate-limit reset, and stream bounded bytes,
/// tagging errors with `is_page_error` when `is_followup_page` is `true`.
pub(crate) async fn classify_and_read_bytes(
    resp: Response,
    forge_label: &str,
    payload_label: &str,
    max_bytes: usize,
    is_followup_page: bool,
    cancel: &CancellationToken,
) -> Result<PageResponse<Vec<u8>>, CoreError> {
    let status = resp.status();
    let headers = resp.headers().clone();
    let rate_limit_reset_at = parse_exhausted_rate_limit_reset(&headers);

    if !status.is_success() {
        return Err(tag_page_error(
            classify_http_error(forge_label, status, &headers, None),
            is_followup_page,
        ));
    }

    let data = read_bytes_bounded(resp, max_bytes, payload_label, cancel)
        .await
        .map_err(|err| tag_page_error(err, is_followup_page))?;

    Ok(PageResponse {
        data,
        headers,
        rate_limit_reset_at,
    })
}

/// Classify non-2xx HTTP status, extract exhausted rate-limit reset, and stream-decode bounded JSON,
/// tagging errors with `is_page_error` when `is_followup_page` is `true`.
pub(crate) async fn classify_and_read_json<T: DeserializeOwned>(
    resp: Response,
    forge_label: &str,
    payload_label: &str,
    max_bytes: usize,
    is_followup_page: bool,
    cancel: &CancellationToken,
) -> Result<PageResponse<T>, CoreError> {
    let page = classify_and_read_bytes(
        resp,
        forge_label,
        payload_label,
        max_bytes,
        is_followup_page,
        cancel,
    )
    .await?;

    let data = serde_json::from_slice(&page.data).map_err(|e| {
        tag_page_error(
            CoreError::new(
                ErrorKind::Unknown,
                format!("invalid {payload_label} JSON payload: {e}"),
            ),
            is_followup_page,
        )
    })?;

    Ok(PageResponse {
        data,
        headers: page.headers,
        rate_limit_reset_at: page.rate_limit_reset_at,
    })
}

/// Send a paginated `GET` request returning bounded raw response bytes (capped at
/// [`MAX_LIST_JSON_BYTES`]), classifying non-2xx errors and tagging follow-up page failures.
#[cfg(feature = "git-forges")]
pub(crate) async fn send_page_bytes(
    http: &ForgeHttpClient,
    url: Url,
    headers: HeaderMap,
    forge_label: &str,
    payload_label: &str,
    is_followup_page: bool,
    cancel: &CancellationToken,
) -> Result<PageResponse<Vec<u8>>, CoreError> {
    let resp = http
        .send(Method::GET, url, headers, None, cancel)
        .await
        .map_err(|err| tag_page_error(err, is_followup_page))?;

    classify_and_read_bytes(
        resp,
        forge_label,
        payload_label,
        MAX_LIST_JSON_BYTES,
        is_followup_page,
        cancel,
    )
    .await
}

/// Send a paginated `GET` request returning bounded decoded JSON (capped at
/// [`MAX_LIST_JSON_BYTES`]), classifying non-2xx errors and tagging follow-up page failures.
pub(crate) async fn send_page_json<T: DeserializeOwned>(
    http: &ForgeHttpClient,
    url: Url,
    headers: HeaderMap,
    forge_label: &str,
    payload_label: &str,
    is_followup_page: bool,
    cancel: &CancellationToken,
) -> Result<PageResponse<T>, CoreError> {
    let resp = http
        .send(Method::GET, url, headers, None, cancel)
        .await
        .map_err(|err| tag_page_error(err, is_followup_page))?;

    classify_and_read_json(
        resp,
        forge_label,
        payload_label,
        MAX_LIST_JSON_BYTES,
        is_followup_page,
        cancel,
    )
    .await
}

/// Execute a per-item async action across `items` with bounded concurrency (`max_concurrency`),
/// cooperative cancellation, per-item error isolation, and exact input-order preservation.
pub(crate) async fn execute_per_item_actions<T, F, Fut>(
    items: &[T],
    max_concurrency: usize,
    cancel: &CancellationToken,
    id_of: impl Fn(&T) -> String,
    action: F,
) -> Vec<ActionOutcome>
where
    T: Clone + Send + 'static,
    F: Fn(T, CancellationToken) -> Fut,
    Fut: Future<Output = Result<(), CoreError>> + Send + 'static,
{
    if items.is_empty() {
        return Vec::new();
    }

    let semaphore = Arc::new(Semaphore::new(max_concurrency.max(1)));
    let mut join_set: JoinSet<(usize, ActionOutcome)> = JoinSet::new();
    let mut slots: Vec<Option<ActionOutcome>> = vec![None; items.len()];

    for (idx, item) in items.iter().enumerate() {
        if cancel.is_cancelled() {
            slots[idx] = Some(ActionOutcome {
                notification_id: id_of(item),
                result: Err(CoreError::cancelled()),
            });
            break;
        }
        let permit = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                slots[idx] = Some(ActionOutcome {
                    notification_id: id_of(item),
                    result: Err(CoreError::cancelled()),
                });
                break;
            }
            acquired = Arc::clone(&semaphore).acquire_owned() => match acquired {
                Ok(p) => p,
                Err(_) => break,
            },
        };

        let notification_id = id_of(item);
        let fut = action(item.clone(), cancel.clone());
        join_set.spawn(async move {
            let _permit = permit;
            let result = fut.await;
            (
                idx,
                ActionOutcome {
                    notification_id,
                    result,
                },
            )
        });
    }

    while let Some(joined) = join_set.join_next().await {
        if let Ok((idx, outcome)) = joined {
            slots[idx] = Some(outcome);
        }
    }

    slots.into_iter().flatten().collect()
}

/// Classification of an input item prior to chunked batch execution.
#[cfg(feature = "git-forges")]
pub(crate) enum ChunkedItemPlan<K> {
    /// Item settles immediately without a network call (e.g., validation failure or local-only item).
    Immediate(Result<(), CoreError>),
    /// Item is queued under group key `K` with its validated remote identifier.
    Batch { key: K, id: String },
}

/// Validate each notification ID with [`validate_path_segment`] and execute `send_chunk`
/// over chunks of `chunk_size` with cooperative cancellation and input-order preservation.
#[cfg(feature = "git-forges")]
pub(crate) async fn execute_chunked_actions<F, Fut>(
    notification_ids: &[String],
    chunk_size: usize,
    cancel: &CancellationToken,
    mut send_chunk: F,
) -> Vec<ActionOutcome>
where
    F: FnMut(Vec<String>) -> Fut,
    Fut: Future<Output = Result<(), CoreError>>,
{
    execute_grouped_chunked_actions(
        notification_ids,
        chunk_size,
        cancel,
        Clone::clone,
        |id| match validate_path_segment(id) {
            Ok(clean) => ChunkedItemPlan::Batch {
                key: (),
                id: clean.to_string(),
            },
            Err(err) => ChunkedItemPlan::Immediate(Err(err)),
        },
        |(), chunk_ids| send_chunk(chunk_ids),
    )
    .await
}

/// Partition `items` into immediate outcomes and `BTreeMap`-ordered group buckets, executing
/// `send_chunk` on chunks of up to `chunk_size` items per group with cancel-break semantics
/// and exact input-order preservation.
#[cfg(feature = "git-forges")]
pub(crate) async fn execute_grouped_chunked_actions<T, K, F, Fut>(
    items: &[T],
    chunk_size: usize,
    cancel: &CancellationToken,
    id_of: impl Fn(&T) -> String,
    classify: impl Fn(&T) -> ChunkedItemPlan<K>,
    mut send_chunk: F,
) -> Vec<ActionOutcome>
where
    K: Ord,
    F: FnMut(&K, Vec<String>) -> Fut,
    Fut: Future<Output = Result<(), CoreError>>,
{
    if items.is_empty() {
        return Vec::new();
    }

    let effective_chunk_size = chunk_size.max(1);
    let mut results: Vec<Option<Result<(), CoreError>>> = vec![None; items.len()];
    let mut grouped: BTreeMap<K, Vec<(usize, String)>> = BTreeMap::new();

    for (idx, item) in items.iter().enumerate() {
        match classify(item) {
            ChunkedItemPlan::Immediate(res) => results[idx] = Some(res),
            ChunkedItemPlan::Batch { key, id } => {
                grouped.entry(key).or_default().push((idx, id));
            }
        }
    }

    'outer: for (group_key, entries) in &grouped {
        for chunk in entries.chunks(effective_chunk_size) {
            if cancel.is_cancelled() {
                for (idx, _) in chunk {
                    results[*idx] = Some(Err(CoreError::cancelled()));
                }
                break 'outer;
            }
            let chunk_ids: Vec<String> = chunk.iter().map(|(_, id)| id.clone()).collect();
            let chunk_res = send_chunk(group_key, chunk_ids).await;
            let was_cancelled = chunk_res.as_ref().is_err_and(CoreError::is_cancelled);
            for (idx, _) in chunk {
                results[*idx] = Some(chunk_res.clone());
            }
            if was_cancelled {
                break 'outer;
            }
        }
    }

    items
        .iter()
        .zip(results)
        .filter_map(|(item, res)| {
            res.map(|result| ActionOutcome {
                notification_id: id_of(item),
                result,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn execute_per_item_actions_bounds_concurrency_preserves_order_and_isolates_errors() {
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let items: Vec<String> = (0..12).map(|i| format!("id-{i}")).collect();
        let cancel = CancellationToken::new();

        let active_ref = Arc::clone(&active);
        let max_ref = Arc::clone(&max_seen);
        let outcomes =
            execute_per_item_actions(&items, 3, &cancel, Clone::clone, |id, _task_cancel| {
                let active = Arc::clone(&active_ref);
                let max_seen = Arc::clone(&max_ref);
                async move {
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(cur, Ordering::SeqCst);
                    let idx: u64 = id
                        .strip_prefix("id-")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    // Reverse delays so later items complete first
                    tokio::time::sleep(Duration::from_millis((12 - idx) * 4)).await;
                    active.fetch_sub(1, Ordering::SeqCst);
                    if idx == 5 {
                        return Err(CoreError::not_found("missing"));
                    }
                    Ok(())
                }
            })
            .await;

        assert!(max_seen.load(Ordering::SeqCst) <= 3);
        assert!(max_seen.load(Ordering::SeqCst) >= 2);
        assert_eq!(outcomes.len(), 12);
        let returned_ids: Vec<String> =
            outcomes.iter().map(|o| o.notification_id.clone()).collect();
        assert_eq!(returned_ids, items);
        for (i, o) in outcomes.iter().enumerate() {
            if i == 5 {
                assert_eq!(
                    o.result.as_ref().expect_err("err").kind,
                    ErrorKind::NotFound
                );
            } else {
                assert!(o.result.is_ok(), "item {i} should succeed");
            }
        }
    }

    #[tokio::test]
    async fn execute_per_item_actions_stops_dispatch_on_cancellation() {
        let items: Vec<String> = (0..10).map(|i| format!("n-{i}")).collect();
        let cancel = CancellationToken::new();
        cancel.cancel();

        let executed = Arc::new(AtomicUsize::new(0));
        let executed_ref = Arc::clone(&executed);
        let outcomes = execute_per_item_actions(
            &items,
            DEFAULT_ACTION_CONCURRENCY,
            &cancel,
            Clone::clone,
            |_id, _tc| {
                let executed = Arc::clone(&executed_ref);
                async move {
                    executed.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
        )
        .await;

        assert_eq!(executed.load(Ordering::SeqCst), 0);
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].notification_id, "n-0");
        assert!(
            outcomes[0]
                .result
                .as_ref()
                .expect_err("cancelled")
                .is_cancelled()
        );
    }

    #[cfg(feature = "git-forges")]
    #[tokio::test]
    async fn execute_chunked_actions_validates_chunks_preserves_order_and_breaks_on_cancel() {
        let items = vec![
            "a".to_string(),
            "../evil".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
        ];
        let cancel = CancellationToken::new();
        let cancel_ref = &cancel;
        let seen_chunks = Arc::new(std::sync::Mutex::new(Vec::<Vec<String>>::new()));
        let seen_ref = Arc::clone(&seen_chunks);

        let outcomes = execute_chunked_actions(&items, 2, cancel_ref, |chunk| {
            let seen = Arc::clone(&seen_ref);
            async move {
                seen.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(chunk);
                cancel_ref.cancel();
                Ok(())
            }
        })
        .await;

        let chunks = seen_chunks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(chunks.as_slice(), &[vec!["a".to_string(), "b".to_string()]]);

        assert_eq!(outcomes.len(), 5);
        assert_eq!(outcomes[0].notification_id, "a");
        assert!(outcomes[0].result.is_ok());
        assert_eq!(outcomes[1].notification_id, "../evil");
        assert_eq!(
            outcomes[1].result.as_ref().expect_err("bad").kind,
            ErrorKind::Validation
        );
        assert_eq!(outcomes[2].notification_id, "b");
        assert!(outcomes[2].result.is_ok());
        assert_eq!(outcomes[3].notification_id, "c");
        assert!(
            outcomes[3]
                .result
                .as_ref()
                .expect_err("cancel")
                .is_cancelled()
        );
        assert_eq!(outcomes[4].notification_id, "d");
        assert!(
            outcomes[4]
                .result
                .as_ref()
                .expect_err("cancel")
                .is_cancelled()
        );
    }
}
