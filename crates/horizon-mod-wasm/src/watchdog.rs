//! How long a guest call may run before its group is stopped.
//!
//! A call is measured by the CPU time its thread spends on it (guest code and the host calls it
//! makes), not by wall-clock time: on a loaded machine the game thread waits for a core, and that
//! wait is not the mod's. The epoch ticker still wakes the call about every millisecond of wall
//! time; at each deadline [`Watch::check`] reads the thread's CPU clock and either moves the
//! deadline on or stops the call.
//!
//! An ordinary call has a soft budget (100 ms of CPU time): past it the call goes on and the
//! runtime logs it once per export, since stopping a call midway leaves the guest's state broken
//! and the only safe answer is stopping the whole group. A call is stopped only past the hard
//! budget, [`HARD_FACTOR`] times the soft one, which only a stuck or runaway mod reaches. Wall time
//! alone never stops a call: a machine that sleeps, or a debugger that pauses the game, mid-call
//! must not stop the mod. Where the CPU clock can't be read, wall time stands in for it.

use std::time::{Duration, Instant};

use horizon_mod_runtime::MAX_GUEST_CALL_BUDGET_MILLIS;

/// An ordinary call's soft budget, in milliseconds of CPU time.
pub(crate) const HOOK_BUDGET_MILLIS: u64 = 100;
/// The hard budget of an ordinary call, as a multiple of its soft budget.
pub(crate) const HARD_FACTOR: u64 = 10;

/// What a deadline check decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Check again after this many epoch ticks (about a millisecond each).
    Continue(u64),
    /// The call has run past its hard budget.
    Stop,
}

/// One top-level guest call's clocks and budgets.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Watch {
    wall_start: Instant,
    /// The thread's CPU clock when the call started; `None` where it can't be read, and then wall
    /// time stands in for CPU time.
    cpu_start: Option<Duration>,
    /// Milliseconds of CPU time before the call counts as slow.
    pub(crate) soft: u64,
    /// Milliseconds of CPU time before the call is stopped.
    pub(crate) hard: u64,
    /// The call went past its soft budget.
    pub(crate) overran: bool,
    /// The CPU and wall milliseconds at the last check.
    pub(crate) seen: (u64, u64),
}

impl Watch {
    /// The budget of an ordinary call with a soft budget of `soft` ms.
    pub(crate) fn ordinary(soft: u64) -> Self {
        Self::new(
            soft,
            soft.saturating_mul(HARD_FACTOR)
                .min(MAX_GUEST_CALL_BUDGET_MILLIS),
        )
    }

    /// The budget of a load call (instantiation, registration): one generous limit.
    pub(crate) fn load() -> Self {
        Self::new(MAX_GUEST_CALL_BUDGET_MILLIS, MAX_GUEST_CALL_BUDGET_MILLIS)
    }

    fn new(soft: u64, hard: u64) -> Self {
        Self {
            wall_start: Instant::now(),
            cpu_start: thread_cpu(),
            soft,
            hard,
            overran: false,
            seen: (0, 0),
        }
    }

    /// The epoch ticks to the first check: no call can use more CPU time than wall time.
    pub(crate) fn first_deadline(&self) -> u64 {
        self.soft.min(self.hard).max(1)
    }

    /// The CPU and wall milliseconds this call has used so far.
    pub(crate) fn elapsed(&self) -> (u64, u64) {
        let wall = self.wall_start.elapsed();
        let cpu = match (self.cpu_start, thread_cpu()) {
            (Some(start), Some(now)) => now.saturating_sub(start).min(wall),
            _ => wall,
        };
        (millis(cpu), millis(wall))
    }

    /// The check at an epoch deadline.
    pub(crate) fn check(&mut self) -> Verdict {
        let (cpu, wall) = self.elapsed();
        self.decide(cpu, wall)
    }

    /// The policy, on the call's CPU and wall milliseconds so far.
    pub(crate) fn decide(&mut self, cpu: u64, wall: u64) -> Verdict {
        self.seen = (cpu, wall);
        if cpu >= self.hard {
            return Verdict::Stop;
        }
        if cpu >= self.soft {
            self.overran = true;
        }
        let mut next = self.hard - cpu;
        if !self.overran {
            next = next.min(self.soft - cpu);
        }
        Verdict::Continue(next.max(1))
    }
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis().min(u128::from(u64::MAX)) as u64
}

/// This thread's CPU time. Reading it is a system call, so a reading less than a millisecond old
/// is reused: a call's start is then dated up to a millisecond early, which only makes it look a
/// millisecond slower.
pub(crate) fn thread_cpu() -> Option<Duration> {
    thread_local! {
        static LAST: std::cell::Cell<Option<(Instant, Option<Duration>)>> =
            const { std::cell::Cell::new(None) };
    }
    let now = Instant::now();
    LAST.with(|last| match last.get() {
        Some((at, cpu)) if now.saturating_duration_since(at) < Duration::from_millis(1) => cpu,
        _ => {
            let cpu = read_thread_cpu();
            last.set(Some((now, cpu)));
            cpu
        }
    })
}

#[cfg(unix)]
fn read_thread_cpu() -> Option<Duration> {
    let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    Some(Duration::new(
        u64::try_from(time.tv_sec).ok()?,
        u32::try_from(time.tv_nsec).ok()?,
    ))
}

#[cfg(windows)]
fn read_thread_cpu() -> Option<Duration> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo handle of the current thread is always valid; the out pointers are to
    // live locals.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return None;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // FILETIME counts 100 ns intervals.
    Some(Duration::from_nanos(
        ticks(kernel)
            .saturating_add(ticks(user))
            .saturating_mul(100),
    ))
}

#[cfg(not(any(unix, windows)))]
fn read_thread_cpu() -> Option<Duration> {
    None
}

/// An ordinary call's soft budget: `HORIZON_WASM_CALL_BUDGET_MS` (1 to 30 000) when set, for a
/// very slow machine or to try the stop path, else [`HOOK_BUDGET_MILLIS`].
pub(crate) fn hook_budget() -> u64 {
    static BUDGET: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BUDGET.get_or_init(|| {
        std::env::var("HORIZON_WASM_CALL_BUDGET_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .filter(|ms| (1..=MAX_GUEST_CALL_BUDGET_MILLIS).contains(ms))
            .unwrap_or(HOOK_BUDGET_MILLIS)
    })
}

/// The threshold of `HORIZON_WASM_CALL_LOG_MS`: top-level calls at least this many wall
/// milliseconds long are logged with their export, handler, wall and CPU time.
pub(crate) fn log_threshold() -> Option<u64> {
    static THRESHOLD: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *THRESHOLD.get_or_init(|| {
        std::env::var("HORIZON_WASM_CALL_LOG_MS")
            .ok()?
            .trim()
            .parse()
            .ok()
    })
}
