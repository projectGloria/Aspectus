//! A small log file in the profile folder (`aspectus.log`) for errors and panics.
//!
//! The release build has no console, so `eprintln!` output goes nowhere. Panics and
//! failed writes are appended here instead; the file is cut back once it grows past
//! a megabyte. A panic on the main thread ends the app, so it also gets a message box
//! that says where the log is.
use parking_lot::Mutex;
use std::io::Write;
use std::path::PathBuf;

const MAX_BYTES: u64 = 1 << 20;

static WRITE: Mutex<()> = Mutex::new(());

pub fn path() -> PathBuf {
    crate::store::data_dir().join("aspectus.log")
}

/// Appends one line, with a timestamp, to the log (and to stderr in debug builds).
pub fn log(message: impl AsRef<str>) {
    let message = message.as_ref();
    if cfg!(debug_assertions) {
        eprintln!("aspectus: {message}");
    }
    let _guard = WRITE.lock();
    let path = path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "{stamp} [{}] {message}", env!("CARGO_PKG_VERSION"));
    }
}

/// Logs `result`'s error with `what` as context; returns the value when there is one.
pub fn check<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) -> Option<T> {
    match result {
        Ok(v) => Some(v),
        Err(e) => {
            log(format!("{what}: {e}"));
            None
        }
    }
}

/// Installs the panic hook. Call once, first thing in `main`.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed").to_string();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let backtrace = std::backtrace::Backtrace::force_capture();
        log(format!("panic on thread '{name}' at {place}: {payload}\n{backtrace}"));
        if name == "main" {
            show_crash_message(&payload);
        }
        if cfg!(debug_assertions) {
            default(info);
        }
    }));
}

/// Logs crashes that are not Rust panics: access violations and other exceptions in
/// native code (GPUI's Windows layer, libmpv, drivers), which end the process without
/// running the panic hook. Best effort: the process is already broken at that point.
#[cfg(windows)]
pub fn install_native_crash_log() {
    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        next: *mut ExceptionRecord,
        address: *mut std::ffi::c_void,
        parameter_count: u32,
        parameters: [usize; 15],
    }
    #[repr(C)]
    struct ExceptionPointers {
        record: *mut ExceptionRecord,
        context: *mut std::ffi::c_void,
    }
    type Filter = unsafe extern "system" fn(*const ExceptionPointers) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
    const ACCESS_VIOLATION: u32 = 0xC000_0005;

    unsafe extern "system" fn filter(info: *const ExceptionPointers) -> i32 {
        // SAFETY: Windows passes valid exception pointers to the filter
        let record = unsafe { info.as_ref().and_then(|i| i.record.as_ref()) };
        let (code, address, detail) = match record {
            Some(r) => {
                let detail = if r.code == ACCESS_VIOLATION && r.parameter_count >= 2 {
                    let action = match r.parameters[0] { 0 => "reading", 1 => "writing", _ => "executing" };
                    format!(" ({action} {:#x})", r.parameters[1])
                } else {
                    String::new()
                };
                (r.code, r.address as usize, detail)
            }
            None => (0, 0, String::new()),
        };
        // SAFETY: a null name asks for the executable's own module
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let offset = address.checked_sub(base).map(|o| format!(", exe offset {o:#x}")).unwrap_or_default();
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let backtrace = std::backtrace::Backtrace::force_capture();
        log(format!("native crash {code:#010x}{detail} at {address:#x}{offset} on thread '{name}'\n{backtrace}"));
        EXCEPTION_CONTINUE_SEARCH
    }
    // SAFETY: installs a process-wide filter; `filter` only reads what Windows passes
    unsafe { SetUnhandledExceptionFilter(Some(filter)) };
}

#[cfg(not(windows))]
pub fn install_native_crash_log() {}

#[cfg(windows)]
fn show_crash_message(payload: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    const MB_OK_ICONERROR: u32 = 0x0000_0010;
    let text = format!(
        "Aspectus stopped because of an unexpected error:\n\n{payload}\n\nDetails were saved to:\n{}",
        path().display()
    );
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(&text), wide("Aspectus"));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call
    unsafe { MessageBoxW(0, text.as_ptr(), caption.as_ptr(), MB_OK_ICONERROR) };
}

#[cfg(not(windows))]
fn show_crash_message(_payload: &str) {}

#[cfg(test)]
mod tests {
    #[test]
    fn errors_are_appended_to_the_log() {
        super::check::<(), _>("test write", Err("synthetic failure"));
        let text = std::fs::read_to_string(super::path()).unwrap();
        assert!(text.contains("test write: synthetic failure"));
    }
}
