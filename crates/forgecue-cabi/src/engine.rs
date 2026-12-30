//! Thin opaque C handles, unified callback guards, and request DTOs delegating to `forgecue-bridge`.

use std::ffi::{c_char, c_void};
use std::future::Future;
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use forgecue::{CancellationToken, ErrorKind};
use forgecue_bridge::{
    BridgeDeviceFlowInfo, BridgeDeviceFlowSession, BridgeEngine, BridgeEngineConfig,
    BridgeEngineInner, BridgeObserver, BridgeStateEvent, BridgeSubscription, BridgeSyncProgress,
    NotificationKey,
};
use serde::{Deserialize, Serialize};

use crate::error::{CabiError, to_c_string};

pub(crate) static ACTIVE_CABI_ENGINE_INSTANCES: AtomicUsize = AtomicUsize::new(0);

/// Async JSON callback type matching `forgecue_cabi.h`.
pub type ForgeCueAsyncCallback = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        ok: i32,
        data_json: *const c_char,
        error_json: *const c_char,
    ),
>;

/// Async device-flow start callback type matching `forgecue_cabi.h`.
pub type ForgeCueDeviceFlowStartCallback = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        ok: i32,
        session: *mut ForgeCueDeviceFlowSession,
        info_json: *const c_char,
        error_json: *const c_char,
    ),
>;

/// State-event callback matching `forgecue_cabi.h`.
pub type ForgeCueEventCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, event_json: *const c_char)>;

/// Coalescing progress callback matching `forgecue_cabi.h`.
pub type ForgeCueProgressCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, progress_json: *const c_char)>;

/// Resync-required callback matching `forgecue_cabi.h`.
pub type ForgeCueResyncCallback =
    Option<unsafe extern "C" fn(user_data: *mut c_void, latest_revision: u64)>;

/// User-data finalizer invoked once after all observer callbacks complete.
pub type ForgeCueUserDataDrop = Option<unsafe extern "C" fn(user_data: *mut c_void)>;

/* ---- C-ABI Request Payloads ---- */

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddAccountPatRequest {
    pub forge: String,
    pub hostname: String,
    pub token: String,
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddAccountPublicRequest {
    pub forge: String,
    pub hostname: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartDeviceFlowRequest {
    pub hostname: String,
    pub client_id: String,
    #[serde(default)]
    pub full_scopes: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AddAccountGhCliRequest {
    pub hostname: String,
    #[serde(default)]
    pub identity_kind: Option<String>,
    #[serde(default)]
    pub cli_login: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SetDeliveryPolicyRequest {
    pub account_id: String,
    pub include_in_badge: bool,
    pub notify_os: bool,
    #[serde(default)]
    pub min_notify_urgency: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NotificationIdsRequest {
    pub account_id: String,
    pub notification_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MarkRepositoryRequest {
    pub account_id: String,
    pub repository_full_name: String,
    #[serde(default)]
    pub as_done: bool,
}

const fn default_has_remaining_unread() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PlanDeliveryRequest {
    pub new_items: Vec<NotificationKey>,
    pub active_batch_keys: Vec<String>,
    pub removed_keys: Vec<String>,
    #[serde(default = "default_has_remaining_unread")]
    pub has_remaining_unread: bool,
}

impl Default for PlanDeliveryRequest {
    fn default() -> Self {
        Self {
            new_items: Vec::new(),
            active_batch_keys: Vec::new(),
            removed_keys: Vec::new(),
            has_remaining_unread: true,
        }
    }
}

/* ---- Opaque Handles ---- */

/// Cooperative cancellation token exposed as an opaque C handle.
pub struct ForgeCueCancelToken {
    pub(crate) token: CancellationToken,
}

impl ForgeCueCancelToken {
    pub(crate) fn new() -> Self {
        Self {
            token: CancellationToken::new(),
        }
    }
}

/// Active event subscription exposed as an opaque C handle.
pub struct ForgeCueSubscription {
    pub(crate) inner: BridgeSubscription,
}

/// Opaque GitHub OAuth Device Flow handle keeping `device_code` strictly inside Rust memory.
pub struct ForgeCueDeviceFlowSession {
    pub(crate) session: BridgeDeviceFlowSession,
}

impl ForgeCueDeviceFlowSession {
    pub(crate) const fn from_bridge(session: BridgeDeviceFlowSession) -> Self {
        Self { session }
    }

    pub(crate) fn info(&self) -> BridgeDeviceFlowInfo {
        self.session.info()
    }
}

/// Primary opaque C handle wrapping [`BridgeEngine`] and its bounded 2-thread Tokio runtime.
pub struct ForgeCueEngine {
    pub(crate) bridge: BridgeEngine,
}

impl ForgeCueEngine {
    pub(crate) fn new(config: &BridgeEngineConfig) -> Result<Self, CabiError> {
        let bridge = BridgeEngine::new(config)?;
        ACTIVE_CABI_ENGINE_INSTANCES.fetch_add(1, Ordering::SeqCst);
        Ok(Self { bridge })
    }

    pub(crate) fn inner(&self) -> &Arc<BridgeEngineInner> {
        self.bridge.inner()
    }

    pub(crate) fn block_on<F: Future>(&self, fut: F) -> Result<F::Output, CabiError> {
        self.bridge.block_on(fut).map_err(CabiError::from)
    }

    /// Spawn an async operation and deliver its outcome strictly once via `deliver_fn` on
    /// Tokio's blocking pool (falling back cleanly if the runtime tears down mid-flight).
    pub(crate) fn spawn_callback<T, Op, Fut, Deliver>(&self, deliver_fn: Deliver, op: Op)
    where
        T: Send + 'static,
        Op: FnOnce(Arc<BridgeEngineInner>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, CabiError>> + Send + 'static,
        Deliver: FnOnce(Result<T, CabiError>) + Send + 'static,
    {
        let guard = CallbackGuard::new(deliver_fn);
        let Some(handle) = self.bridge.runtime_handle() else {
            guard.deliver(Err(CabiError::not_running()));
            return;
        };
        let inner = Arc::clone(self.bridge.inner());
        handle.spawn(async move {
            let res = op(inner).await;
            deliver_on_blocking_pool(guard, res).await;
        });
    }

    pub(crate) fn spawn_json<F, Fut, T>(
        &self,
        cb: ForgeCueAsyncCallback,
        user_data: *mut c_void,
        op: F,
    ) where
        F: FnOnce(Arc<BridgeEngineInner>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, CabiError>> + Send + 'static,
        T: Serialize + Send + 'static,
    {
        let ud_bits = user_data as usize;
        self.spawn_callback(move |res| deliver_async_result(cb, ud_bits, res), op);
    }

    pub(crate) fn spawn_device_flow_start(
        &self,
        req: StartDeviceFlowRequest,
        cancel: Option<CancellationToken>,
        cb: ForgeCueDeviceFlowStartCallback,
        user_data: *mut c_void,
    ) {
        let ud_bits = user_data as usize;
        self.spawn_callback(
            move |res| deliver_device_flow_start(cb, ud_bits, res),
            move |inner| async move {
                inner
                    .start_github_device_flow(
                        &req.hostname,
                        &req.client_id,
                        req.full_scopes,
                        cancel.as_ref(),
                    )
                    .await
                    .map(ForgeCueDeviceFlowSession::from_bridge)
                    .map_err(CabiError::from)
            },
        );
    }

    pub(crate) fn subscribe(
        &self,
        on_event: ForgeCueEventCallback,
        on_progress: ForgeCueProgressCallback,
        on_resync: ForgeCueResyncCallback,
        on_drop: ForgeCueUserDataDrop,
        user_data: *mut c_void,
    ) -> Result<ForgeCueSubscription, CabiError> {
        let ud_bits = user_data as usize;
        let sub = self.bridge.subscribe(|_handle| {
            Arc::new(CabiObserver {
                on_event,
                on_progress,
                on_resync,
                on_drop: Mutex::new(on_drop),
                user_data: ud_bits,
            })
        })?;
        Ok(ForgeCueSubscription { inner: sub })
    }
}

impl Drop for ForgeCueEngine {
    fn drop(&mut self) {
        ACTIVE_CABI_ENGINE_INSTANCES.fetch_sub(1, Ordering::SeqCst);
    }
}

/* ---- Unified Callback Delivery & Finalizer Guards ---- */

/// Generic one-shot callback guard guaranteeing every async C-ABI callback fires strictly once —
/// even if the spawned future is aborted on runtime teardown or panics.
struct CallbackGuard<T, F>
where
    F: FnOnce(Result<T, CabiError>) + Send + 'static,
{
    deliver_fn: Option<F>,
    _marker: PhantomData<fn() -> T>,
}

impl<T, F> CallbackGuard<T, F>
where
    F: FnOnce(Result<T, CabiError>) + Send + 'static,
{
    const fn new(deliver_fn: F) -> Self {
        Self {
            deliver_fn: Some(deliver_fn),
            _marker: PhantomData,
        }
    }

    fn deliver(mut self, res: Result<T, CabiError>) {
        if let Some(f) = self.deliver_fn.take() {
            let _ = catch_unwind(AssertUnwindSafe(move || f(res)));
        }
    }
}

impl<T, F> Drop for CallbackGuard<T, F>
where
    F: FnOnce(Result<T, CabiError>) + Send + 'static,
{
    fn drop(&mut self) {
        if let Some(f) = self.deliver_fn.take() {
            let err = if std::thread::panicking() {
                CabiError::internal_panic()
            } else {
                CabiError::not_running()
            };
            let _ = catch_unwind(AssertUnwindSafe(move || f(Err(err))));
        }
    }
}

async fn deliver_on_blocking_pool<T, F>(guard: CallbackGuard<T, F>, res: Result<T, CabiError>)
where
    T: Send + 'static,
    F: FnOnce(Result<T, CabiError>) + Send + 'static,
{
    let slot = Arc::new(Mutex::new(Some((guard, res))));
    let slot_bg = Arc::clone(&slot);
    if tokio::task::spawn_blocking(move || {
        if let Some((guard, res)) = slot_bg
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            guard.deliver(res);
        }
    })
    .await
    .is_err()
        && let Some((guard, res)) = slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    {
        guard.deliver(res);
    }
}

struct CabiObserver {
    on_event: ForgeCueEventCallback,
    on_progress: ForgeCueProgressCallback,
    on_resync: ForgeCueResyncCallback,
    on_drop: Mutex<ForgeCueUserDataDrop>,
    user_data: usize,
}

impl BridgeObserver for CabiObserver {
    fn on_event(&self, event: BridgeStateEvent) {
        if let Some(on_event) = self.on_event
            && let Ok(json) = serde_json::to_string(&event)
        {
            let cstr = to_c_string(json);
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: Borrowed CString pointer stays valid for callback duration.
                unsafe { on_event(self.user_data as *mut c_void, cstr.as_ptr()) };
            }));
        }
    }

    fn on_progress(&self, progress: BridgeSyncProgress) {
        if let Some(on_progress) = self.on_progress
            && let Ok(json) = serde_json::to_string(&progress)
        {
            let cstr = to_c_string(json);
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: Borrowed CString pointer stays valid for callback duration.
                unsafe { on_progress(self.user_data as *mut c_void, cstr.as_ptr()) };
            }));
        }
    }

    fn on_resync_required(&self, latest_revision: u64) {
        if let Some(on_resync) = self.on_resync {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: Caller guarantees `on_resync` accepts `user_data`.
                unsafe { on_resync(self.user_data as *mut c_void, latest_revision) };
            }));
        }
    }

    fn on_finished(&self) {
        if let Some(drop_fn) = self
            .on_drop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            let ud = self.user_data;
            let _ = catch_unwind(AssertUnwindSafe(|| {
                // SAFETY: Already running on Tokio's blocking pool; invokes `on_drop` strictly once.
                unsafe { drop_fn(ud as *mut c_void) };
            }));
        }
    }
}

impl Drop for CabiObserver {
    fn drop(&mut self) {
        // Only reached with `Some(drop_fn)` if the observer task was aborted during runtime
        // teardown before reaching `on_finished()`. Dispatch on a detached OS thread so dropping
        // during Tokio shutdown can never invoke a foreign callback recursively on the dropping
        // thread or panic across `Drop`.
        if let Some(drop_fn) = self
            .on_drop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
        {
            let ud = self.user_data;
            let _ = std::thread::Builder::new()
                .name("forgecue-cabi-drop".to_string())
                .spawn(move || {
                    let _ = catch_unwind(AssertUnwindSafe(|| {
                        // SAFETY: Caller contract guarantees `drop_fn` releases `user_data` once.
                        unsafe { drop_fn(ud as *mut c_void) };
                    }));
                });
        }
    }
}

pub(crate) fn deliver_async_result<T: Serialize>(
    cb: ForgeCueAsyncCallback,
    user_data_bits: usize,
    res: Result<T, CabiError>,
) {
    let Some(cb) = cb else {
        return;
    };
    let ud = user_data_bits as *mut c_void;
    match res {
        Ok(val) => match serde_json::to_string(&val) {
            Ok(json) => {
                let cstr = to_c_string(json);
                // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
                unsafe { cb(ud, 1, cstr.as_ptr(), ptr::null()) };
            }
            Err(e) => {
                let err = CabiError::core(
                    ErrorKind::Unknown,
                    format!("failed to serialize async response: {e}"),
                );
                let cstr = to_c_string(err.to_json());
                // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
                unsafe { cb(ud, 0, ptr::null(), cstr.as_ptr()) };
            }
        },
        Err(err) => {
            let cstr = to_c_string(err.to_json());
            // SAFETY: Borrowed CString pointer remains alive until `cb` returns.
            unsafe { cb(ud, 0, ptr::null(), cstr.as_ptr()) };
        }
    }
}

fn deliver_device_flow_start(
    cb: ForgeCueDeviceFlowStartCallback,
    user_data_bits: usize,
    res: Result<ForgeCueDeviceFlowSession, CabiError>,
) {
    let Some(cb) = cb else {
        return;
    };
    let ud = user_data_bits as *mut c_void;
    match res {
        Ok(session) => {
            let info_json = serde_json::to_string(&session.info()).unwrap_or_else(|_| "{}".into());
            let info_cstr = to_c_string(info_json);
            let session_ptr = Box::into_raw(Box::new(session));
            // SAFETY: Transfers `session_ptr` ownership to caller; `info_cstr` is borrowed.
            unsafe { cb(ud, 1, session_ptr, info_cstr.as_ptr(), ptr::null()) };
        }
        Err(err) => {
            let err_cstr = to_c_string(err.to_json());
            // SAFETY: Borrowed error JSON pointer remains alive until `cb` returns.
            unsafe { cb(ud, 0, ptr::null_mut(), ptr::null(), err_cstr.as_ptr()) };
        }
    }
}
