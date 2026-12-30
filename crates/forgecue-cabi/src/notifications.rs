//! Snapshot, notification querying, facets, refresh, and mutation C-ABI endpoints.

use std::ffi::{c_char, c_void};

use crate::engine::{
    ForgeCueAsyncCallback, ForgeCueCancelToken, ForgeCueEngine, MarkRepositoryRequest,
    NotificationIdsRequest, deliver_async_result,
};
use crate::error::{CabiError, ForgeCueJsonResult, guard_json, guard_void, read_required_str};
use crate::{clone_cancel_token, engine_ref};

/* ---- Synchronous Notification & Facet Reads (8) ---- */

cabi_sync_read!(forgecue_engine_snapshot, |inner| inner.snapshot());

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_get_notification(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    notification_id: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let aid = unsafe { read_required_str(account_id, "account_id") }?;
            // SAFETY: Valid C string or NULL.
            let nid = unsafe { read_required_str(notification_id, "notification_id") }?;
            Ok(e.inner().get_notification(aid, nid))
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

cabi_sync_query!(forgecue_engine_query_notifications, query_notifications);
cabi_sync_query!(
    forgecue_engine_query_grouped_notifications,
    query_grouped_notifications
);
cabi_sync_query!(forgecue_engine_query_groups, query_groups);

cabi_sync_read!(forgecue_engine_container_summaries, |inner| {
    inner.container_summaries()
});
cabi_sync_read!(forgecue_engine_facet_counts, |inner| inner.facet_counts());

/// Compute filter facet counts optionally restricted by unread state:
/// `unread_only_mode < 0` => all, `0` => read only, `> 0` => unread only.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_facet_counts_filtered(
    engine: *const ForgeCueEngine,
    unread_only_mode: i32,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL per header contract.
        let res = unsafe { engine_ref(engine) }.map(|e| {
            let filter = match unread_only_mode.cmp(&0) {
                std::cmp::Ordering::Less => None,
                std::cmp::Ordering::Equal => Some(false),
                std::cmp::Ordering::Greater => Some(true),
            };
            e.inner().facet_counts_filtered(filter)
        });
        ForgeCueJsonResult::from_result(res)
    })
}

/* ---- Asynchronous Sync & Notification Actions (10) ---- */

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_refresh(
    engine: *const ForgeCueEngine,
    force: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let force_flag = force != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .refresh(force_flag, tok.as_ref())
                        .await
                        .map_err(CabiError::from)
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_refresh_account_async(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    force: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String), CabiError> {
            // SAFETY: Valid engine pointer or NULL.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let id = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            Ok((e, id))
        })();
        match parsed {
            Ok((e, id)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let force_flag = force != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .refresh_account(&id, force_flag, tok.as_ref())
                        .await
                        .map_err(CabiError::from)
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

cabi_async_json_req!(
    forgecue_engine_mark_as_read,
    request_json: NotificationIdsRequest,
    cancel,
    |inner, req, tok| inner.mark_as_read(&req.account_id, &req.notification_ids, tok.as_ref())
);

cabi_async_json_req!(
    forgecue_engine_mark_as_done,
    request_json: NotificationIdsRequest,
    cancel,
    |inner, req, tok| inner.mark_as_done(&req.account_id, &req.notification_ids, tok.as_ref())
);

cabi_async_json_req!(
    forgecue_engine_resolve_notifications,
    request_json: NotificationIdsRequest,
    cancel,
    |inner, req, tok| inner.resolve_notifications(
        &req.account_id,
        &req.notification_ids,
        tok.as_ref(),
    )
);

cabi_async_json_req!(
    forgecue_engine_mark_repository,
    request_json: MarkRepositoryRequest,
    cancel,
    |inner, req, tok| inner.mark_repository(
        &req.account_id,
        &req.repository_full_name,
        req.as_done,
        tok.as_ref(),
    )
);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_mark_all(
    engine: *const ForgeCueEngine,
    as_done: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL.
        match unsafe { engine_ref(engine) } {
            Ok(e) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let done_flag = as_done != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .mark_all(done_flag, tok.as_ref())
                        .await
                        .map_err(CabiError::from)
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

cabi_async_two_str!(
    forgecue_engine_unsubscribe,
    account_id,
    notification_id,
    |inner, aid, nid, tok| inner.unsubscribe(&aid, &nid, tok.as_ref())
);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_resolve_notification_url(
    engine: *const ForgeCueEngine,
    account_id: *const c_char,
    notification_id: *const c_char,
    shareable: i32,
    cancel: *const ForgeCueCancelToken,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        let parsed = (|| -> Result<(&ForgeCueEngine, String, String), CabiError> {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let aid = unsafe { read_required_str(account_id, "account_id") }?.to_string();
            // SAFETY: Valid C string or NULL.
            let nid = unsafe { read_required_str(notification_id, "notification_id") }?.to_string();
            Ok((e, aid, nid))
        })();
        match parsed {
            Ok((e, aid, nid)) => {
                // SAFETY: Valid cancel token or NULL.
                let tok = unsafe { clone_cancel_token(cancel) };
                let share = shareable != 0;
                e.spawn_json(cb, user_data, move |inner| async move {
                    inner
                        .resolve_notification_url(&aid, &nid, share, tok.as_ref())
                        .await
                        .map_err(CabiError::from)
                });
            }
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

cabi_async_two_str!(
    forgecue_engine_open_notification,
    account_id,
    notification_id,
    |inner, aid, nid, tok| inner.open_notification(&aid, &nid, tok.as_ref())
);
