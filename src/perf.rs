//! Lightweight performance counters (enabled with ASPECTUS_PERF=1), printed every 2 s.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub static MPV_FRAMES: AtomicU64 = AtomicU64::new(0);
pub static MPV_RENDER_US: AtomicU64 = AtomicU64::new(0);
pub static MPV_NEW_BUFFERS: AtomicU64 = AtomicU64::new(0);
static MPV_RENDER_MAX_US: AtomicU64 = AtomicU64::new(0);
const RENDER_BUCKETS: usize = 33;
static MPV_RENDER_HISTOGRAM: [AtomicU64; RENDER_BUCKETS] = [const { AtomicU64::new(0) }; RENDER_BUCKETS];
pub static UI_FRAMES: AtomicU64 = AtomicU64::new(0);
pub static UI_HANDLE_US: AtomicU64 = AtomicU64::new(0);
pub static VIEW_RENDERS: AtomicU64 = AtomicU64::new(0);
pub static APP_RENDERS: AtomicU64 = AtomicU64::new(0);
pub static PAGE_RENDERS: AtomicU64 = AtomicU64::new(0);
static ON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn add(c: &AtomicU64, v: u64) {
    if on() {
        c.fetch_add(v, Ordering::Relaxed);
    }
}

pub fn record_mpv_render(duration: std::time::Duration) {
    let us = duration.as_micros() as u64;
    MPV_RENDER_US.fetch_add(us, Ordering::Relaxed);
    MPV_RENDER_MAX_US.fetch_max(us, Ordering::Relaxed);
    MPV_RENDER_HISTOGRAM[(us.div_ceil(1000) as usize).min(RENDER_BUCKETS - 1)].fetch_add(1, Ordering::Relaxed);
    MPV_FRAMES.fetch_add(1, Ordering::Relaxed);
}

pub fn init() {
    let enabled = std::env::var("ASPECTUS_PERF")
        .ok()
        .is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"));
    if enabled {
        ON.store(true, Ordering::Relaxed);
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let t = |c: &AtomicU64| c.swap(0, Ordering::Relaxed);
            let (mf, mr, uf, uh, vr, ar, pr) =
                (t(&MPV_FRAMES), t(&MPV_RENDER_US), t(&UI_FRAMES), t(&UI_HANDLE_US), t(&VIEW_RENDERS), t(&APP_RENDERS), t(&PAGE_RENDERS));
            let buckets = MPV_RENDER_HISTOGRAM.each_ref().map(t);
            let target = buckets.iter().sum::<u64>().saturating_mul(95).div_ceil(100);
            let mut samples = 0;
            let p95 = buckets.iter().position(|count| {
                samples += count;
                samples >= target
            }).unwrap_or(0);
            eprintln!(
                "[perf] mpv {:.1} fps ({:.2} ms/render, p95 bucket {p95} ms, max {:.2} ms, {} new buffers) | ui frames {:.1}/s ({:.2} ms/handle) | player renders {:.1}/s | app renders {:.1}/s | page renders {:.1}/s",
                mf as f64 / 2.0,
                if mf > 0 { mr as f64 / mf as f64 / 1000.0 } else { 0.0 },
                t(&MPV_RENDER_MAX_US) as f64 / 1000.0,
                t(&MPV_NEW_BUFFERS),
                uf as f64 / 2.0,
                if uf > 0 { uh as f64 / uf as f64 / 1000.0 } else { 0.0 },
                vr as f64 / 2.0,
                ar as f64 / 2.0,
                pr as f64 / 2.0,
            );
        });
    }
}

/// Startup timeline (with ASPECTUS_PERF set): milliseconds since launch at each step.
pub fn mark(what: &str) {
    static T0: OnceLock<Instant> = OnceLock::new();
    let t0 = *T0.get_or_init(Instant::now);
    if std::env::var_os("ASPECTUS_PERF").is_some() {
        eprintln!("[startup] {:>6.1} ms  {what}", t0.elapsed().as_secs_f64() * 1000.0);
    }
}
