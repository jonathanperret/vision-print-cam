use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Local time by a strftime format (a constant of ours, with a short result).
pub fn local(seconds: f64, format: &std::ffi::CStr) -> String {
    let when = seconds as libc::time_t;
    let mut text = [0u8; 64];
    // SAFETY: `tm` is plain data that localtime_r fills; strftime writes at most text.len() bytes.
    let length = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&when, &mut tm);
        libc::strftime(text.as_mut_ptr().cast(), text.len(), format.as_ptr(), &tm)
    };
    String::from_utf8_lossy(&text[..length]).into_owned()
}
pub fn stamp() -> String {
    local(now(), c"%H:%M:%S")
}
