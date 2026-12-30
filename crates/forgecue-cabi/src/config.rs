//! Synchronous and asynchronous configuration, Gitify import, and reset C-ABI endpoints.

use std::ffi::{c_char, c_void};

use crate::engine::{ForgeCueAsyncCallback, ForgeCueEngine, deliver_async_result};
use crate::engine_ref;
use crate::error::{CabiError, ForgeCueJsonResult, guard_json, guard_void, read_required_str};

/* ---- Synchronous Configuration Reads & Writes (11) ---- */

cabi_sync_read!(forgecue_engine_get_config, |inner| inner.get_config());

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_update_config(
    engine: *const ForgeCueEngine,
    config_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(config_json, "config_json") }?;
            e.block_on(e.inner().update_config_json(raw))?
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_patch_config_json(
    engine: *const ForgeCueEngine,
    patch_json: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let raw = unsafe { read_required_str(patch_json, "patch_json") }?;
            e.block_on(e.inner().patch_config_json(raw))?
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reload_config(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        // SAFETY: Valid engine pointer or NULL.
        let res = unsafe { engine_ref(engine) }.and_then(|e| e.block_on(e.inner().reload_config()));
        ForgeCueJsonResult::from_result(res)
    })
}

cabi_sync_read!(forgecue_engine_config_path, |inner| inner.config_path());
cabi_sync_read!(forgecue_engine_config_check, |inner| inner.config_check());
cabi_sync_read!(forgecue_engine_config_schema_json, |inner| {
    inner.config_schema_value()
});
cabi_sync_read!(forgecue_engine_local_account_filters, |inner| {
    inner.local_account_filters()
});

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_import_gitify_config(
    engine: *const ForgeCueEngine,
    path: *const c_char,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid pointers per header contract.
            let e = unsafe { engine_ref(engine) }?;
            // SAFETY: Valid C string or NULL.
            let p = unsafe { read_required_str(path, "path") }?;
            e.block_on(e.inner().import_gitify_config(p))?
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reset_settings(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid engine pointer or NULL.
            let e = unsafe { engine_ref(engine) }?;
            e.block_on(e.inner().reset_settings())?
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reset_config_file(
    engine: *const ForgeCueEngine,
) -> ForgeCueJsonResult {
    guard_json(|| {
        let res = (|| {
            // SAFETY: Valid engine pointer or NULL.
            let e = unsafe { engine_ref(engine) }?;
            e.block_on(e.inner().reset_config_file())?
                .map_err(CabiError::from)
        })();
        ForgeCueJsonResult::from_result(res)
    })
}

/* ---- Asynchronous Non-Blocking Configuration & Reset Operations (8) ---- */

cabi_async_json_req!(
    forgecue_engine_set_local_account_filters,
    account_ids_json: Vec<String>,
    |inner, ids| inner.set_local_account_filters(ids)
);

cabi_async_str!(
    forgecue_engine_update_config_json_async,
    config_json,
    |inner, raw| inner.update_config_json(&raw)
);

cabi_async_str!(
    forgecue_engine_patch_config_json_async,
    patch_json,
    |inner, raw| inner.patch_config_json(&raw)
);

#[unsafe(no_mangle)]
pub unsafe extern "C" fn forgecue_engine_reload_config_async(
    engine: *const ForgeCueEngine,
    cb: ForgeCueAsyncCallback,
    user_data: *mut c_void,
) {
    guard_void(|| {
        // SAFETY: Valid engine pointer or NULL per header contract.
        match unsafe { engine_ref(engine) } {
            Ok(e) => e.spawn_json(cb, user_data, |inner| async move {
                Ok(inner.reload_config().await)
            }),
            Err(err) => deliver_async_result::<()>(cb, user_data as usize, Err(err)),
        }
    });
}

cabi_async_str!(
    forgecue_engine_import_gitify_config_async,
    path,
    |inner, p| inner.import_gitify_config(&p)
);

cabi_async_unit!(forgecue_engine_reset_settings_async, |inner| {
    inner.reset_settings()
});

cabi_async_unit!(forgecue_engine_reset_config_file_async, |inner| {
    inner.reset_config_file()
});

cabi_async_unit!(forgecue_engine_full_reset, |inner| inner.full_reset());
