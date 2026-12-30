//! Structured JSON errors, C string utilities, and panic-guard wrappers for `forgecue-cabi`.

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use forgecue::{ErrorKind, ForgeCueError};
use forgecue_bridge::BridgeError;
use serde::Serialize;

/// C-ABI result struct returned by synchronous JSON endpoints.
#[repr(C)]
pub struct ForgeCueJsonResult {
    pub ok: i32,
    pub data: *mut c_char,
    pub error: *mut c_char,
}

impl ForgeCueJsonResult {
    pub(crate) fn ok_str(json: String) -> Self {
        Self {
            ok: 1,
            data: into_c_string(json),
            error: ptr::null_mut(),
        }
    }

    pub(crate) fn err(err: &CabiError) -> Self {
        Self {
            ok: 0,
            data: ptr::null_mut(),
            error: into_c_string(err.to_json()),
        }
    }

    pub(crate) fn from_result<T: Serialize>(res: Result<T, CabiError>) -> Self {
        match res {
            Ok(val) => match serde_json::to_string(&val) {
                Ok(s) => Self::ok_str(s),
                Err(e) => Self::err(&CabiError::core(
                    ErrorKind::Unknown,
                    format!("failed to serialize response: {e}"),
                )),
            },
            Err(e) => Self::err(&e),
        }
    }
}

/// Structured error serialized across the C99 boundary.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CabiError {
    pub code: &'static str,
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
    pub sso_required: bool,
}

impl CabiError {
    pub(crate) fn core(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            code: "core",
            kind: kind.to_string(),
            message: message.into(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    pub(crate) fn invalid_input(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_input",
            kind: ErrorKind::Validation.to_string(),
            message: message.into(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    pub(crate) fn not_running() -> Self {
        Self {
            code: "not_running",
            kind: ErrorKind::NotRunning.to_string(),
            message: "Engine is not running".to_string(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    pub(crate) fn internal_panic() -> Self {
        Self {
            code: "internal_panic",
            kind: ErrorKind::Unknown.to_string(),
            message: "Unexpected internal error across C ABI boundary".to_string(),
            http_status: None,
            retry_after_secs: None,
            sso_required: false,
        }
    }

    pub(crate) fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            r#"{"code":"internal_panic","kind":"UNKNOWN","message":"serialization error","ssoRequired":false}"#.to_string()
        })
    }
}

impl From<BridgeError> for CabiError {
    fn from(err: BridgeError) -> Self {
        match err {
            BridgeError::Core {
                kind,
                message,
                http_status,
                retry_after_secs,
                sso_required,
            } => Self {
                code: "core",
                kind,
                message,
                http_status,
                retry_after_secs,
                sso_required,
            },
            BridgeError::InvalidInput { message } => Self::invalid_input(message),
            BridgeError::Cancelled { message } => Self {
                code: "cancelled",
                kind: ErrorKind::Cancelled.to_string(),
                message,
                http_status: None,
                retry_after_secs: None,
                sso_required: false,
            },
            BridgeError::NotRunning { message } => Self {
                code: "not_running",
                kind: ErrorKind::NotRunning.to_string(),
                message,
                http_status: None,
                retry_after_secs: None,
                sso_required: false,
            },
        }
    }
}

impl From<ForgeCueError> for CabiError {
    fn from(err: ForgeCueError) -> Self {
        Self::from(BridgeError::from(err))
    }
}

/// Convert a Rust `String` to a NUL-terminated heap C string, stripping interior NUL bytes safely.
pub(crate) fn into_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(err) => {
            let clean: Vec<u8> = err.into_vec().into_iter().filter(|&b| b != 0).collect();
            CString::new(clean).map_or(ptr::null_mut(), CString::into_raw)
        }
    }
}

/// Convert a Rust `String` to a `CString` for borrowed callback delivery.
pub(crate) fn to_c_string(s: String) -> CString {
    match CString::new(s) {
        Ok(c) => c,
        Err(err) => {
            let clean: Vec<u8> = err.into_vec().into_iter().filter(|&b| b != 0).collect();
            CString::new(clean).unwrap_or_default()
        }
    }
}

/// Read a required non-null UTF-8 C string.
///
/// # Safety
/// If `ptr` is non-null, it must point to a valid NUL-terminated C string for the call duration.
pub(crate) unsafe fn read_required_str<'a>(
    ptr: *const c_char,
    name: &str,
) -> Result<&'a str, CabiError> {
    if ptr.is_null() {
        return Err(CabiError::invalid_input(format!("{name} must not be null")));
    }
    // SAFETY: Caller guarantees `ptr` is a valid NUL-terminated C string when non-null.
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map_err(|_| CabiError::invalid_input(format!("{name} is not valid UTF-8")))
}

/// Read an optional UTF-8 C string (`NULL` maps to `Ok(None)`).
///
/// # Safety
/// If `ptr` is non-null, it must point to a valid NUL-terminated C string for the call duration.
pub(crate) unsafe fn read_optional_str<'a>(
    ptr: *const c_char,
    name: &str,
) -> Result<Option<&'a str>, CabiError> {
    if ptr.is_null() {
        return Ok(None);
    }
    // SAFETY: Caller guarantees `ptr` is a valid NUL-terminated C string when non-null.
    let cstr = unsafe { CStr::from_ptr(ptr) };
    cstr.to_str()
        .map(Some)
        .map_err(|_| CabiError::invalid_input(format!("{name} is not valid UTF-8")))
}

/// Write an owned error JSON string into an optional `char** out_error_json`.
///
/// # Safety
/// If `out_error_json` is non-null, it must point to valid writable aligned memory.
pub(crate) unsafe fn write_out_error(out_error_json: *mut *mut c_char, err: &CabiError) {
    if !out_error_json.is_null() {
        // SAFETY: Caller guarantees `out_error_json` is writable when non-null.
        unsafe {
            *out_error_json = into_c_string(err.to_json());
        }
    }
}

/// Catch any panic inside a synchronous JSON FFI entrypoint.
pub(crate) fn guard_json<F>(f: F) -> ForgeCueJsonResult
where
    F: FnOnce() -> ForgeCueJsonResult,
{
    catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| ForgeCueJsonResult::err(&CabiError::internal_panic()))
}

/// Catch any panic inside a void FFI entrypoint.
pub(crate) fn guard_void<F>(f: F)
where
    F: FnOnce(),
{
    let _ = catch_unwind(AssertUnwindSafe(f));
}

/// Catch any panic inside an FFI entrypoint returning a value with a fallback.
pub(crate) fn guard_value<T, F>(fallback: T, f: F) -> T
where
    F: FnOnce() -> T,
{
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// Catch any panic inside an FFI entrypoint returning an opaque heap handle and an optional
/// `*out_error_json` out-parameter.
///
/// Immediately zeroes `*out_error_json` when non-null before executing `f`, and populates
/// `CabiError::internal_panic()` if `f` panics.
///
/// # Safety
/// If `out_error_json` is non-null, it must point to valid writable aligned memory.
pub(crate) unsafe fn guard_out_error_ptr<T, F>(out_error_json: *mut *mut c_char, f: F) -> *mut T
where
    F: FnOnce() -> Result<T, CabiError>,
{
    if !out_error_json.is_null() {
        // SAFETY: Caller guarantees `out_error_json` is writable when non-null.
        unsafe {
            *out_error_json = ptr::null_mut();
        }
    }
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(val)) => Box::into_raw(Box::new(val)),
        Ok(Err(err)) => {
            // SAFETY: Caller guarantees `out_error_json` is writable when non-null.
            unsafe { write_out_error(out_error_json, &err) };
            ptr::null_mut()
        }
        Err(_) => {
            // SAFETY: Caller guarantees `out_error_json` is writable when non-null.
            unsafe { write_out_error(out_error_json, &CabiError::internal_panic()) };
            ptr::null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_out_error_ptr_populates_internal_panic_on_unwind() {
        #[allow(clippy::panic)]
        fn trigger_panic() -> Result<u8, CabiError> {
            panic!("simulated internal panic");
        }

        let mut panic_err: *mut c_char = ptr::dangling_mut();
        // SAFETY: Writable out pointer.
        let res = unsafe { guard_out_error_ptr::<u8, _>(&raw mut panic_err, trigger_panic) };
        assert!(res.is_null());
        assert!(!panic_err.is_null());
        // SAFETY: Rust-owned C string.
        let json = unsafe { CStr::from_ptr(panic_err) }
            .to_string_lossy()
            .into_owned();
        // SAFETY: Releases Rust-owned error string.
        unsafe { crate::forgecue_string_free(panic_err) };
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid error json");
        assert_eq!(parsed["code"], "internal_panic");
        assert_eq!(parsed["kind"], "UNKNOWN");
    }
}
