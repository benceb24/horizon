//! `HORIZON_FRAMEGEN_FAKE_DISPLAY=<hz>[,immediate]`: under `--offscreen`, frame generation's
//! present thread runs against a display simulated here instead of a swapchain, so its pacing
//! can be measured on a machine without one (a headless GPU, a session without a compositor).
//! Copies are real GPU work, onto the offscreen target, and a frame reaches the screen only
//! once its copy has run, as on a swapchain. The display is a FIFO swapchain of three images
//! at `hz` (VSync: a frame shows at the first refresh after it is presented and copied, one
//! per refresh, and acquiring waits while every image is shown or queued), or with
//! `immediate` one that shows each frame as soon as it is presented and copied. Every two
//! seconds it logs how evenly frames reached the screen.

use super::Screen;
use std::{
    collections::VecDeque,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// The simulated display's refresh period and whether it waits for refreshes (FIFO).
pub(super) fn rate() -> Option<(Duration, bool)> {
    static RATE: OnceLock<Option<(Duration, bool)>> = OnceLock::new();
    *RATE.get_or_init(|| {
        let value = std::env::var("HORIZON_FRAMEGEN_FAKE_DISPLAY").ok()?;
        let (hz, mode) = value.split_once(',').unwrap_or((&value, "fifo"));
        let hz: f64 = hz.trim().parse().ok().filter(|hz: &f64| *hz >= 1.0)?;
        Some((
            Duration::from_secs_f64(1.0 / hz),
            mode.trim() != "immediate",
        ))
    })
}

/// The simulated display's refresh period when it waits for refreshes.
pub(super) fn refresh() -> Option<Duration> {
    rate().and_then(|(refresh, fifo)| fifo.then_some(refresh))
}

/// Swapchain images, as a FIFO surface is configured for frame generation.
fn images() -> usize {
    super::super::output_apply::frame_latency(wgpu::PresentMode::Fifo, true) as usize + 1
}

/// A presented frame: when it was presented and when its copy had run.
struct Presented {
    at: Instant,
    copied: Arc<OnceLock<Instant>>,
}

pub(super) struct FakeDisplay {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: wgpu::Texture,
    refresh: Duration,
    fifo: bool,
    shown: Arc<AtomicBool>,
    /// Copies to watch: a thread waits for each and notes when it ran.
    watch: mpsc::Sender<(wgpu::SubmissionIndex, Arc<OnceLock<Instant>>)>,
    /// The copy of the frame acquired last.
    copying: Option<Arc<OnceLock<Instant>>>,
    /// The next refresh.
    next: Instant,
    /// Presented frames not on screen yet.
    queued: VecDeque<Presented>,
    /// Acquired and not yet presented.
    acquired: usize,
    /// When each frame reached the screen since the last report.
    reached: Vec<Instant>,
    reported: Instant,
}

impl FakeDisplay {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        offscreen: Option<&wgpu::Texture>,
        config: &wgpu::SurfaceConfiguration,
        shown: Arc<AtomicBool>,
    ) -> Self {
        let (refresh, fifo) = rate().expect("only started with a fake display");
        let target = offscreen
            .filter(|t| t.usage().contains(wgpu::TextureUsages::COPY_DST))
            .cloned()
            .unwrap_or_else(|| super::frame(device, config));
        log::info!(
            "Horizon renderer: frame generation presents to a simulated {:.0} Hz {} display",
            1.0 / refresh.as_secs_f64(),
            if fifo { "FIFO" } else { "immediate" }
        );
        let (watch, copies) = mpsc::channel::<(wgpu::SubmissionIndex, Arc<OnceLock<Instant>>)>();
        let watcher = device.clone();
        thread::spawn(move || {
            while let Ok((index, copied)) = copies.recv() {
                let _ = watcher.poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: Some(Duration::from_secs(1)),
                });
                let _ = copied.set(Instant::now());
            }
        });
        let now = Instant::now();
        Self {
            device: device.clone(),
            queue: queue.clone(),
            target,
            refresh,
            fifo,
            shown,
            watch,
            copying: None,
            next: now + refresh,
            queued: VecDeque::new(),
            acquired: 0,
            reached: Vec::new(),
            reported: now,
        }
    }

    /// What reached the screen up to now: on FIFO, each refresh shows the next queued frame
    /// whose copy ran before it; immediate shows each as its copy runs.
    fn catch_up(&mut self) {
        let now = Instant::now();
        if self.fifo {
            while self.next <= now {
                let refresh = self.next;
                let ready = self.queued.front().is_some_and(|f| {
                    f.at <= refresh && f.copied.get().is_some_and(|c| *c <= refresh)
                });
                if ready {
                    self.queued.pop_front();
                    self.reached.push(refresh);
                }
                self.next += self.refresh;
            }
        } else {
            while let Some(copied) = self.queued.front().and_then(|f| f.copied.get().copied()) {
                let at = self.queued.pop_front().expect("checked").at;
                self.reached.push(at.max(copied));
            }
        }
        if now - self.reported >= Duration::from_secs(2) {
            self.report(now);
        }
    }

    fn report(&mut self, now: Instant) {
        let gaps: Vec<f64> = (self.reached.windows(2))
            .map(|w| (w[1].saturating_duration_since(w[0])).as_secs_f64() * 1000.0)
            .collect();
        if !gaps.is_empty() {
            let avg = gaps.iter().sum::<f64>() / gaps.len() as f64;
            let max = gaps.iter().copied().fold(0.0, f64::max);
            let min = gaps.iter().copied().fold(f64::MAX, f64::min);
            let sd =
                (gaps.iter().map(|g| (g - avg).powi(2)).sum::<f64>() / gaps.len() as f64).sqrt();
            let short = gaps.iter().filter(|g| **g < avg * 0.25).count();
            log::info!(
                "Horizon renderer: simulated display: {:.0} frames/s shown, between frames min {min:.2} avg {avg:.2} max {max:.2} sd {sd:.2} ms, {short} under a quarter of the average",
                self.reached.len() as f64 / (now - self.reported).as_secs_f64(),
            );
        }
        self.reached.clear();
        self.reported = now;
    }
}

impl Screen for FakeDisplay {
    type Texture = wgpu::Texture;
    type Frame = ();
    type Copy = wgpu::SubmissionIndex;

    fn copy(&mut self, texture: &wgpu::Texture) -> Option<((), wgpu::SubmissionIndex)> {
        if self.fifo {
            // One image is on screen; the rest are queued or acquired.
            loop {
                self.catch_up();
                if 1 + self.queued.len() + self.acquired < images() {
                    break;
                }
                thread::sleep(self.next.saturating_duration_since(Instant::now()));
            }
        }
        self.acquired += 1;
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            texture.as_image_copy(),
            self.target.as_image_copy(),
            self.target.size(),
        );
        let index = self.queue.submit([encoder.finish()]);
        let copied = Arc::new(OnceLock::new());
        let _ = self.watch.send((index.clone(), copied.clone()));
        self.copying = Some(copied);
        Some(((), index))
    }

    fn present(&mut self, (): ()) {
        self.acquired -= 1;
        let copied = self.copying.take().unwrap_or_default();
        self.queued.push_back(Presented {
            at: Instant::now(),
            copied,
        });
        self.catch_up();
        self.shown.store(true, Ordering::Relaxed);
    }

    fn wait(&mut self, copy: &wgpu::SubmissionIndex) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(copy.clone()),
            timeout: Some(Duration::from_secs(1)),
        });
    }
}
