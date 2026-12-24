//! Starting another program from the memory card: an `.APX` file (`appotech-sdk/tools/pack_app.py`), by the SDK's `apx_app_launch` (app_launch.c).
use crate::card::{Card, CardError, c_path};
use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn apx_app_check(path: *const c_char, info: *mut c_void) -> c_int;
    fn apx_app_launch(path: *const c_char) -> c_int;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchError {
    Path(CardError),
    /// The file could not be opened or read.
    Io,
    /// Not an `.APX` file, or a damaged header.
    Format,
    /// Made for another camera.
    OtherBoard,
    /// Damaged contents.
    Damaged,
    /// Overlaps the running program by more than `apx_app_launch` can set aside (504 KB).
    TooLarge,
    Other(i32),
}

fn result(code: c_int) -> Result<(), LaunchError> {
    Err(match code {
        0 => return Ok(()),
        -1 => LaunchError::Io,
        -2 => LaunchError::Format,
        -3 => LaunchError::OtherBoard,
        -4 => LaunchError::Damaged,
        -5 => LaunchError::TooLarge,
        n => LaunchError::Other(n),
    })
}

/// Reads and checks the file's header: whether it is a program for this camera.
pub fn check(_card: &Card, path: &str) -> Result<(), LaunchError> {
    let path = c_path(path).map_err(LaunchError::Path)?;
    // SAFETY: a zero-terminated path; `apx_app_check` accepts a null `info`.
    result(unsafe { apx_app_check(path.as_ptr().cast(), core::ptr::null_mut()) })
}

/// Replaces the running program by the one in the file. Returns only if that failed, the running program being intact.
pub fn launch(_card: &Card, path: &str) -> LaunchError {
    let path = match c_path(path) {
        Ok(p) => p,
        Err(e) => return LaunchError::Path(e),
    };
    // SAFETY: a zero-terminated path; `apx_app_launch` writes only outside the running program until it no longer returns.
    match result(unsafe { apx_app_launch(path.as_ptr().cast()) }) {
        Err(e) => e,
        Ok(()) => LaunchError::Other(0),
    }
}
