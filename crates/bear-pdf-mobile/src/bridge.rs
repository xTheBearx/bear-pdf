//! Native picker and integration test entry points.

use std::ffi::{CStr, CString, c_char};

/// # Safety
/// Both inputs must be valid NUL-terminated strings until this call returns.
/// The returned string must be released once using `bear_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bear_dispatch(
    request_json: *const c_char,
    path: *const c_char,
) -> *mut c_char {
    if request_json.is_null() || path.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: the host owns both inputs for the duration of this call.
    let req = unsafe { CStr::from_ptr(request_json) };
    // SAFETY: the same lifetime applies to the native path.
    let path = unsafe { CStr::from_ptr(path) };
    let reply = match (req.to_str(), path.to_str()) {
        (Ok(req), Ok(path)) => super::dispatch(req, path),
        _ => r#"{"ok":false,"error":"Invalid text."}"#.into(),
    };
    CString::new(reply).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// The pointer must be null or an outstanding result of `bear_dispatch`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bear_free(result: *mut c_char) {
    if !result.is_null() {
        // SAFETY: ownership passes back to Rust exactly once.
        drop(unsafe { CString::from_raw(result) });
    }
}

#[cfg(target_os = "android")]
use jni::{
    EnvUnowned,
    objects::{JClass, JString},
};

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_org_beardesign_pdf_MainActivity_dispatch<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    request: JString<'a>,
    path: JString<'a>,
) -> JString<'a> {
    env.with_env(|env| -> Result<_, jni::errors::Error> {
        let reply = super::dispatch(&request.to_string(), &path.to_string());
        JString::from_str(env, reply)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
