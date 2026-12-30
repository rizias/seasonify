#[cfg(windows)]
mod live_loop;
#[cfg(windows)]
mod loop_render;
mod state;
#[cfg(windows)]
mod web_api;
#[cfg(windows)]
mod web_http;
#[cfg(windows)]
mod web_patch;
#[cfg(windows)]
mod web_server;
#[cfg(windows)]
mod web_test_server;
#[cfg(windows)]
mod web_window;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod web_patch_tests;
#[cfg(test)]
mod web_tests;

#[cfg(windows)]
pub use loop_render::run_live_overlay;
#[cfg(windows)]
pub use state::run_ipc_test_server;
#[cfg(windows)]
pub use web_test_server::run_web_ui_test_server;

#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
struct TickSamples {
    times: [f32; 60],
    next: usize,
    len: usize,
}

#[cfg(any(windows, test))]
impl TickSamples {
    fn new() -> Self {
        Self {
            times: [0.0; 60],
            next: 0,
            len: 0,
        }
    }

    fn record(&mut self, elapsed: Duration) {
        self.times[self.next] = elapsed.as_secs_f32() * 1000.0;
        self.next = (self.next + 1) % self.times.len();
        self.len = (self.len + 1).min(self.times.len());
    }

    fn p95(&self) -> f32 {
        let mut sorted = self.times;
        sorted[..self.len].sort_unstable_by(f32::total_cmp);
        sorted[(self.len * 95).div_ceil(100).saturating_sub(1)]
    }
}

struct FramePacer {
    next_tick_at: Instant,
    last_step_at: Instant,
}

impl FramePacer {
    fn new(now: Instant) -> Self {
        Self {
            next_tick_at: now,
            last_step_at: now,
        }
    }

    fn try_take_dt(&mut self, now: Instant, target_frame: Duration) -> Option<f32> {
        if now < self.next_tick_at {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.last_step_at);
        self.last_step_at = now;
        let next = self.next_tick_at + target_frame;
        if next <= now {
            self.next_tick_at = now + target_frame;
        } else {
            self.next_tick_at = next;
        }
        Some(elapsed.as_secs_f32().clamp(0.001, 0.05))
    }

    fn remaining_wait(&self, now: Instant) -> Duration {
        self.next_tick_at.saturating_duration_since(now)
    }
}

pub(crate) fn is_leap_year(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

pub(crate) fn day_of_year_from_ymd(year: u16, month: u16, day: u16) -> u16 {
    const CUMULATIVE_COMMON: [u16; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    const MONTH_DAYS_COMMON: [u16; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

    let leap = is_leap_year(year);
    let m_idx = (month.clamp(1, 12) - 1) as usize;
    let max_day = MONTH_DAYS_COMMON[m_idx] + u16::from(leap && m_idx == 1);
    let clamped_day = day.clamp(1, max_day);
    let leap_offset = u16::from(leap && m_idx > 1);
    let max_doy = if leap { 366 } else { 365 };
    (CUMULATIVE_COMMON[m_idx] + leap_offset + clamped_day).clamp(1, max_doy)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn current_local_day_and_hour() -> (u16, u8) {
    #[link(name = "kernel32")]
    // SAFETY: `GetLocalTime` is an infallible Win32 `kernel32.dll` export writing local wall-clock calendar fields into `SYSTEMTIME`.
    unsafe extern "system" {
        fn GetLocalTime(lp_system_time: *mut windows::Win32::Foundation::SYSTEMTIME);
    }

    let mut st = windows::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: `st` is a valid aligned stack `SYSTEMTIME` exclusively written by `GetLocalTime`.
    unsafe {
        GetLocalTime(&raw mut st);
    }
    let doy = day_of_year_from_ymd(st.wYear, st.wMonth, st.wDay);
    let hour = (st.wHour as u8).min(23);
    (doy, hour)
}

#[cfg(not(windows))]
fn current_local_day_and_hour() -> (u16, u8) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hour = ((secs / 3600) % 24) as u8;
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64 + era * 400).clamp(1, 9999) as u16;
    let doy_mar = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let leap = is_leap_year(y);
    let doy_jan = if doy_mar < 306 {
        doy_mar + if leap { 60 } else { 59 } + 1
    } else {
        doy_mar - 306 + 1
    };
    ((doy_jan as u16).clamp(1, 366), hour.min(23))
}
