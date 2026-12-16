//! Window icon and accent-color gradient helpers.
use gpui_kit::*;

/// Accent colours supported by the theme palette.
pub const ACCENTS: [u32; 7] = [0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000];
/// The default brand colour.
pub const BRAND: u32 = 0xF0307E;

/// The closest accent in `ACCENTS`.
pub fn icon_accent(accent: u32) -> u32 {
    if ACCENTS.contains(&accent) {
        return accent;
    }
    let d = |a: u32, b: u32| {
        let c = |s: u32| ((a >> s) & 255) as i32 - ((b >> s) & 255) as i32;
        c(16).pow(2) + c(8).pow(2) + c(0).pow(2)
    };
    *ACCENTS.iter().min_by_key(|a| d(**a, accent)).unwrap_or(&BRAND)
}

fn hls(c: u32) -> (f64, f64, f64) {
    let (r, g, b) = (((c >> 16) & 255) as f64 / 255., ((c >> 8) & 255) as f64 / 255., (c & 255) as f64 / 255.);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.;
    if mx == mn {
        return (0., l, 0.);
    }
    let d = mx - mn;
    let s = if l <= 0.5 { d / (mx + mn) } else { d / (2. - mx - mn) };
    let h = if mx == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if mx == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    } / 6.;
    (h, l, s)
}

fn from_hls(h: f64, l: f64, s: f64) -> u32 {
    let f = |p: f64, q: f64, mut t: f64| {
        t = t.rem_euclid(1.0);
        if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        }
    };
    let (r, g, b) = if s == 0. {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
        let p = 2. * l - q;
        (f(p, q, h + 1. / 3.), f(p, q, h), f(p, q, h - 1. / 3.))
    };
    let c = |x: f64| (x.clamp(0., 1.) * 255.).round() as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

fn shift(c: u32, dh: f64, sk: f64, lk: f64) -> u32 {
    let (h, l, s) = hls(c);
    from_hls((h + dh / 360.).rem_euclid(1.), (l * lk).clamp(0., 1.), (s * sk).clamp(0., 1.))
}

/// Three gradient stops derived from an accent colour.
pub fn accent_stops(accent: u32) -> [u32; 3] {
    if accent == BRAND {
        return [0xFF5A5F, 0xF0307E, 0x7A3CF5];
    }
    [shift(accent, -12., 1.0, 1.18), accent, shift(accent, 32., 0.95, 0.72)]
}

/// Applies the Aspectus window icon (resource ID 1) to all open windows.
pub fn apply(cx: &mut App) {
    #[cfg(windows)]
    for w in cx.windows() {
        let _ = w.update(cx, |_, window, _| set_window_icon(window));
    }
    #[cfg(not(windows))]
    let _ = cx;
}

#[cfg(windows)]
pub fn set_window_icon(window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LoadImageW(hinst: isize, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetSystemMetrics(i: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    const IMAGE_ICON: u32 = 1;
    const LR_SHARED: u32 = 0x8000;
    const WM_SETICON: u32 = 0x0080;
    const SM_CXICON: i32 = 11;
    const SM_CXSMICON: i32 = 49;
    let Ok(h) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    let id = std::ptr::dangling::<u16>(); // MAKEINTRESOURCE(1) -> assets/aspectus.ico
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let big_size = GetSystemMetrics(SM_CXICON).max(32);
        let small_size = GetSystemMetrics(SM_CXSMICON).max(16);
        let big = LoadImageW(inst, id, IMAGE_ICON, big_size, big_size, LR_SHARED);
        let small = LoadImageW(inst, id, IMAGE_ICON, small_size, small_size, LR_SHARED);
        if big != 0 {
            SendMessageW(w.hwnd.get(), WM_SETICON, 1, big);
        }
        if small != 0 {
            SendMessageW(w.hwnd.get(), WM_SETICON, 0, small);
        }
    }
}
