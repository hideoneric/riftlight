use std::{
    sync::{
        LazyLock, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::Thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use util::ResultExt;
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWM_TIMING_INFO, DwmFlush, DwmGetCompositionTimingInfo},
    System::Performance::QueryPerformanceFrequency,
};

static QPC_TICKS_PER_SECOND: LazyLock<u64> = LazyLock::new(|| {
    let mut frequency = 0;
    // On systems that run Windows XP or later, the function will always succeed and
    // will thus never return zero.
    unsafe { QueryPerformanceFrequency(&mut frequency).unwrap() };
    frequency as u64
});

// Riftlight patch: the vsync thread used to invalidate every window on every
// vblank, which woke the UI thread 60 to 240 times a second even when
// nothing changed. Now windows ask for frames through `request_vsync`, and
// the vsync thread sleeps while nobody has asked.

/// True while some window may need a frame on the next vblank.
static FRAME_WANTED: AtomicBool = AtomicBool::new(true);
/// The vsync thread, woken by `request_vsync`.
static VSYNC_THREAD: OnceLock<Thread> = OnceLock::new();
/// Longest idle sleep of the vsync thread. It wakes this often to check for
/// a lost GPU device and for the end of the app.
pub(crate) const VSYNC_IDLE_TIMEOUT: Duration = Duration::from_secs(1);

/// Asks the vsync thread to redraw the windows on the next vblank. Cheap
/// to call often: it only wakes the thread when it was idle.
pub(crate) fn request_vsync() {
    if !FRAME_WANTED.swap(true, Ordering::AcqRel) {
        if let Some(thread) = VSYNC_THREAD.get() {
            thread.unpark();
        }
    }
}

/// Called by the vsync thread: registers it and blocks until a frame is
/// wanted or [`VSYNC_IDLE_TIMEOUT`] passes. Returns true when a frame is
/// wanted, and clears the request.
pub(crate) fn wait_for_frame_request() -> bool {
    let _ = VSYNC_THREAD.set(std::thread::current());
    if FRAME_WANTED.swap(false, Ordering::AcqRel) {
        return true;
    }
    std::thread::park_timeout(VSYNC_IDLE_TIMEOUT);
    FRAME_WANTED.swap(false, Ordering::AcqRel)
}

const VSYNC_INTERVAL_THRESHOLD: Duration = Duration::from_millis(1);
const DEFAULT_VSYNC_INTERVAL: Duration = Duration::from_micros(16_666); // ~60Hz

pub(crate) struct VSyncProvider {
    interval: Duration,
    f: Box<dyn Fn() -> bool>,
}

impl VSyncProvider {
    pub(crate) fn new() -> Self {
        let interval = get_dwm_interval()
            .context("Failed to get DWM interval")
            .log_err()
            .unwrap_or(DEFAULT_VSYNC_INTERVAL);
        let f = Box::new(|| unsafe { DwmFlush().is_ok() });
        Self { interval, f }
    }

    pub(crate) fn wait_for_vsync(&self) {
        let vsync_start = Instant::now();
        let wait_succeeded = (self.f)();
        let elapsed = vsync_start.elapsed();
        // DwmFlush and DCompositionWaitForCompositorClock returns very early
        // instead of waiting until vblank when the monitor goes to sleep or is
        // unplugged (nothing to present due to desktop occlusion). We use 1ms as
        // a threshold for the duration of the wait functions and fallback to
        // Sleep() if it returns before that. This could happen during normal
        // operation for the first call after the vsync thread becomes non-idle,
        // but it shouldn't happen often.
        if !wait_succeeded || elapsed < VSYNC_INTERVAL_THRESHOLD {
            log::trace!("VSyncProvider::wait_for_vsync() took less time than expected");
            std::thread::sleep(self.interval);
        }
    }
}

fn get_dwm_interval() -> Result<Duration> {
    let mut timing_info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut timing_info) }?;
    let interval = retrieve_duration(timing_info.qpcRefreshPeriod, *QPC_TICKS_PER_SECOND);
    // Check for interval values that are impossibly low. A 29 microsecond
    // interval was seen (from a qpcRefreshPeriod of 60).
    if interval < VSYNC_INTERVAL_THRESHOLD {
        Ok(retrieve_duration(
            timing_info.rateRefresh.uiDenominator as u64,
            timing_info.rateRefresh.uiNumerator as u64,
        ))
    } else {
        Ok(interval)
    }
}

#[inline]
fn retrieve_duration(counts: u64, ticks_per_second: u64) -> Duration {
    let ticks_per_microsecond = ticks_per_second / 1_000_000;
    Duration::from_micros(counts / ticks_per_microsecond)
}
