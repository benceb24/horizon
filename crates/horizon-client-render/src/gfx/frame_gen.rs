//! Frame generation (a Horizon setting, off by default): FSR 3.1's frame interpolation
//! makes a frame halfway between each two real ones. The world, without the hand and
//! HUD, is kept at the screen's size each frame; optical flow and the interpolation run
//! on it, the hand and HUD are drawn over the made frame as over the real one, and a
//! present thread shows the made frame, then the real one half a real frame later.
//!
//! Its GPU work, sized to cost about what AMD's does under its upscaler (whose render size
//! is far below the display's) even where nothing upscales:
//! - two world images take turns, this frame's world in one and the last frame's in the
//!   other: nothing is copied to keep the previous frame;
//! - the optical flow runs on luma at half the display's size each way above 1080p
//!   (`optical_flow::flow_divisor`; `HORIZON_FRAMEGEN_FLOW=full` keeps the display's);
//! - the interpolation's vector fields are half the depth's size each way where the depth is
//!   more than 70% of the display's width (`interpolation::field_divisor`;
//!   `HORIZON_FRAMEGEN_FIELDS=full` keeps the depth's);
//! - the made frame is written once, its holes inpainted in its draw onto its target.
//!
//! F3's pass list (`gpu-passes`) times it as `frame generation motion`, `frame generation
//! flow`, `frame generation interpolation` and `frame generation output`, then `frame
//! generation overlay` (the made frame's hand and HUD).
//!
//! The renderer draws into frames of its own while this is on; the present thread
//! copies each to the swapchain, which it alone acquires and presents.
//!
//! With HDR output (the float frame with the HUD's layer) the world kept is light, as the
//! frame holds it before the tone curve; the made frame's light goes through the frame's
//! own passes, the tone curve, the HUD's layer and `Hdr::present`, as the real frame's
//! does (`Renderer::draw_generated`).
//!
//! Under a shaders/ pack (OptiFine/Iris format) the pack's `final` draws the world onto the
//! frame generation's world image instead of the frame, and its `depthtex0` is the depth
//! (`pack_depth`); the frame is the swapchain's 8-bit one there, so HDR output is not in play.

mod fake_display;
#[cfg(test)]
mod hdr_tests;
mod interpolation;
pub(in crate::gfx) mod motion;
mod optical_flow;
mod pack_depth;

use super::external;
use glam::{DMat4, DVec3, Mat4};

use super::world_warp::{WarpedMotion, WorldWarp};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

/// Frames to draw into: a pair being drawn, a pair waiting and a pair being shown.
const FRAMES: usize = 6;

/// `HORIZON_FRAMEGEN_DEBUG=generated`: show only made frames (AMD's debug view), so a
/// screenshot or an offscreen frame is the made one; `motion`: the same, each made frame
/// showing what moved on its own in blue (its motion vectors in red and green).
pub(super) fn generated_only() -> bool {
    debug().is_some()
}

fn debug() -> Option<&'static str> {
    static DEBUG: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    DEBUG
        .get_or_init(|| {
            std::env::var("HORIZON_FRAMEGEN_DEBUG")
                .ok()
                .filter(|v| v == "generated" || v == "motion")
        })
        .as_deref()
}

/// Frame generation with a native shader pack, unless `HORIZON_FRAMEGEN_NATIVE_PACK=0`.
/// Read once: the frame's gate asks every frame.
pub(super) fn native_pack_allowed() -> bool {
    static ALLOWED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALLOWED
        .get_or_init(|| std::env::var("HORIZON_FRAMEGEN_NATIVE_PACK").map_or(true, |v| v != "0"))
}

/// Frame generation with a shaders/ pack, unless `HORIZON_FRAMEGEN_SHADERS_PACK=0`.
pub(super) fn shaders_pack_allowed() -> bool {
    static ALLOWED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ALLOWED
        .get_or_init(|| std::env::var("HORIZON_FRAMEGEN_SHADERS_PACK").map_or(true, |v| v != "0"))
}

/// `HORIZON_FRAMEGEN_FIELDS=full`: the interpolation's vector fields at the depth's size,
/// as before they were halved (`interpolation::field_divisor`), to measure the difference.
fn full_fields() -> bool {
    static FULL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FULL.get_or_init(|| std::env::var("HORIZON_FRAMEGEN_FIELDS").is_ok_and(|v| v == "full"))
}

/// `HORIZON_FRAMEGEN_FLOW=full`: the optical flow at the display's size at any resolution
/// (`optical_flow::flow_divisor`).
fn full_flow() -> bool {
    static FULL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FULL.get_or_init(|| std::env::var("HORIZON_FRAMEGEN_FLOW").is_ok_and(|v| v == "full"))
}

pub struct FrameGen {
    pub on: bool,
    pub supported: bool,
    /// The refusal reason last logged, so a standing one logs once, not per frame.
    pub logged_refusal: Option<String>,
    /// The present thread failed to show a frame (or died): until the renderer has
    /// acquired a frame itself, the normal path runs and handles the surface.
    pub paused: bool,
    /// The surface refused its last configuration (HDR's colour space, once the window is on
    /// a display without it) and kept its old swapchain, while wgpu describes its frames by
    /// the new size: the present thread's copy would overrun, a validation error that is
    /// fatal there. Frame generation stays off until the next attempt (`stop_to_configure`).
    pub refused: bool,
    /// Its frames or targets had no room (#13624): off until the surface is configured again
    /// (`stop_to_configure`).
    pub no_room: bool,
    gpu: Option<Gpu>,
    presenter: Option<Presenter>,
    /// When the last real frame was handed over, and the time between real frames.
    last: Option<Instant>,
    interval: Duration,
    /// The last frame's unjittered `view_proj` and camera.
    previous: Option<(DMat4, DVec3, Option<WorldWarp>)>,
    /// The last frame's hand vertices and the bob and view they were drawn with.
    hand: Vec<crate::mesher::Vertex>,
    hand_view: Mat4,
    /// Offscreen, the frame the made frame is drawn into.
    offscreen_generated: Option<wgpu::Texture>,
    /// Motion vectors for what moves on its own, made on the first frame.
    motion: Option<motion::ObjectMotion>,
    /// A shaders/ pack's depth as the interpolation's, made on the first such frame.
    pack_depth: Option<pack_depth::PackDepth>,
    /// What drew the last frame's world (`picture`).
    picture: Option<Picture>,
    /// Real frames and made ones handed to the screen since `shown_since`, and the share
    /// of real frames that had a made frame over the last half second (the F3 screen's),
    /// `None` while off.
    real: u32,
    made: u32,
    shown_since: Instant,
    pub made_share: Option<f32>,
    /// This frame's waits for the present thread (its frames, its handing over, the pair
    /// channel), and the renderer's own time per real frame without them, smoothed.
    waited: Duration,
    own: Option<Duration>,
    /// With VSync, the renderer's own frames already reach the refresh rate: made frames are
    /// neither drawn nor shown, as they would only halve the real ones (`idle_at`).
    pub idle: bool,
}

/// What runs on the GPU for one screen size.
struct Gpu {
    /// Copies of the world onto the frames, one per format they are drawn onto
    /// (`Gpu::present`).
    presents: Vec<Present>,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    flow: optical_flow::OpticalFlow,
    interpolation: interpolation::Interpolation,
    /// Two world images at the screen's size, taking turns: `worlds[current]` is this
    /// frame's, the other the last frame's, which the interpolation reads as its previous.
    worlds: [wgpu::TextureView; 2],
    current: usize,
    /// `generate` ran: the next frame's world is the other image (`world`).
    flip: bool,
    /// The next interpolation has no previous frame.
    reset: bool,
}

/// Frame generation's own post for targets of one `format`: the 8-bit frames it draws into
/// (their surface format, where the renderer's `Post` writes the frame's, a pack's float
/// one), or with HDR output the float frame. Made where first needed.
struct Present {
    format: wgpu::TextureFormat,
    post: super::world_post::Post,
    /// Bindings that copy each of `Gpu::worlds` (`Post::finish_with`).
    worlds: [wgpu::BindGroup; 2],
}

impl Gpu {
    /// The copy onto targets of `format`.
    fn present(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) -> &Present {
        let i = match self.presents.iter().position(|p| p.format == format) {
            Some(i) => i,
            None => {
                let post = super::world_post::Post::new(device, format);
                let worlds = [
                    post.bind(device, &self.worlds[0]),
                    post.bind(device, &self.worlds[1]),
                ];
                self.presents.push(Present {
                    format,
                    post,
                    worlds,
                });
                self.presents.len() - 1
            }
        };
        &self.presents[i]
    }

    /// Copy this frame's world onto `screen`, of `format`.
    fn show_world(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        screen: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        let current = self.current;
        let present = self.present(device, format);
        (present.post).finish_with(encoder, screen, &present.worlds[current], None);
    }
}

/// What draws a frame's world (`FrameGen::picture`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Picture {
    /// Horizon's own passes, or a native pack inside them.
    Engine,
    /// A shaders/ pack's passes, in this dimension.
    ShadersPack(i32),
}

/// This frame's camera, for the interpolation.
pub struct Camera {
    /// The world's projection this frame (with TAA's jitter) and without the jitter.
    pub jittered: Mat4,
    pub view_proj: Mat4,
    pub depth: wgpu::TextureView,
    /// `depth` is a shaders/ pack's `depthtex0`: GL's rows and window depth, the pack's hand
    /// squeezed around the middle (`pack_depth`).
    pub pack_depth: bool,
    pub render_size: [u32; 2],
    pub jitter: [f32; 2],
    /// This frame's unjittered clip space to the previous frame's, `None` without one, and the
    /// same through a world warp when either frame is bent (`camera_motion`).
    pub reproject: Option<(Mat4, WarpedMotion)>,
    pub near: f32,
    pub far: f32,
    pub fov_y: f32,
    /// `WorldWarp::uniform` of the frame's warp, which moving things are drawn with.
    pub world_warp: super::world_warp::WarpUniform,
}

impl FrameGen {
    pub fn supported(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
        let info = adapter.get_info();
        if info.backend == wgpu::Backend::Gl {
            return false;
        }
        let flags = adapter.get_downlevel_capabilities().flags;
        if !flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            return false;
        }
        let limits = device.limits();
        if limits.max_compute_invocations_per_workgroup < 256
            || limits.max_storage_textures_per_shader_stage < 2
        {
            return false;
        }
        let has_storage = |fmt: wgpu::TextureFormat| {
            adapter
                .get_texture_format_features(fmt)
                .allowed_usages
                .contains(wgpu::TextureUsages::STORAGE_BINDING)
        };
        has_storage(wgpu::TextureFormat::Rgba16Float) && has_storage(wgpu::TextureFormat::R32Float)
    }

    pub fn new(supported: bool) -> Self {
        Self {
            on: false,
            supported,
            logged_refusal: None,
            paused: false,
            refused: false,
            no_room: false,
            gpu: None,
            presenter: None,
            last: None,
            interval: Duration::from_millis(16),
            previous: None,
            hand: Vec::new(),
            hand_view: Mat4::IDENTITY,
            offscreen_generated: None,
            motion: None,
            pack_depth: None,
            picture: None,
            real: 0,
            made: 0,
            shown_since: Instant::now(),
            made_share: None,
            waited: Duration::ZERO,
            own: None,
            idle: false,
        }
    }

    /// `stop`, before the surface is configured again: what it `refused` no longer counts.
    pub fn stop_to_configure(&mut self) {
        self.refused = false;
        self.no_room = false;
        self.stop();
    }

    /// There was no room for its frames or targets: stopped, nothing it made is kept, and it
    /// is off until the surface is configured again.
    pub(super) fn out_of_room(&mut self) {
        self.stop();
        self.gpu = None;
        self.offscreen_generated = None;
        self.motion = None;
        self.pack_depth = None;
        self.no_room = true;
    }

    /// What draws this frame's world. A picture drawn otherwise than the last frame's (a
    /// shaders/ pack on, off or in another dimension) is no frame to interpolate from: the
    /// next made frame starts over, as after a reset.
    pub fn picture(&mut self, picture: Picture) {
        if self.picture.replace(picture) == Some(picture) {
            return;
        }
        self.previous = None;
        if let Some(motion) = &mut self.motion {
            motion.reset();
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.reset = true;
        }
    }

    /// Ends frame generation's frames and present thread: before the surface is
    /// reconfigured or the renderer acquires from it itself.
    pub fn stop(&mut self) {
        self.presenter = None;
        (self.waited, self.own, self.idle) = (Duration::ZERO, None, false);
        self.made_share = None;
        (self.real, self.made) = (0, 0);
        self.last = None;
        self.previous = None;
        self.hand.clear();
        if let Some(motion) = &mut self.motion {
            motion.reset();
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.reset = true;
        }
    }

    /// The hand for the made frame, appended to `out`: each vertex halfway between where
    /// it was on screen last frame and where it is now (the hand swings and bobs on its
    /// own, so the world's interpolation can't move it), in this frame's space
    /// (`view`: this frame's bob and view). This frame's hand where the two differ in
    /// shape (another item, the first frame).
    pub fn halfway_hand(
        &mut self,
        hand: &[crate::mesher::Vertex],
        view: Mat4,
        out: &mut Vec<crate::mesher::Vertex>,
    ) {
        let same = self.hand.len() == hand.len()
            && self
                .hand
                .iter()
                .zip(hand)
                .all(|(a, b)| a.layer == b.layer && a.uv == b.uv);
        if same {
            let back = view.inverse();
            out.extend(self.hand.iter().zip(hand).map(|(before, now)| {
                let then = self.hand_view.transform_point3(before.pos.into());
                let mid = (then + view.transform_point3(now.pos.into())) * 0.5;
                crate::mesher::Vertex {
                    pos: back.transform_point3(mid).into(),
                    ..*now
                }
            }));
        } else {
            out.extend_from_slice(hand);
        }
        self.hand.clear();
        self.hand.extend_from_slice(hand);
        self.hand_view = view;
    }

    /// This frame's entity vertices (relative to `camera`) and the entity ids of their
    /// spans (`Frame::entity_motion`), for their own motion vectors; `atlas`: the
    /// entities' textures. Before `generate`, every frame.
    pub fn track_entities(
        &mut self,
        device: &wgpu::Device,
        atlas: &wgpu::TextureView,
        entities: &[crate::mesher::Vertex],
        spans: &[(u32, u64)],
        camera: DVec3,
    ) {
        self.motion
            .get_or_insert_with(|| motion::ObjectMotion::new(device, Some(atlas.clone()), false))
            .track(entities, spans, camera);
    }

    /// This frame's unjittered clip space to the last frame's, from their `view_proj`s
    /// (relative to `camera`); `None` on the first frame.
    pub fn camera_motion(
        &mut self,
        view_proj: Mat4,
        camera: DVec3,
        warp: Option<WorldWarp>,
    ) -> Option<(Mat4, WarpedMotion)> {
        let current = view_proj.as_dmat4();
        let warp = warp.filter(WorldWarp::is_valid);
        let previous = self.previous.replace((current, camera, warp));
        previous.map(|(p, pc, pw)| {
            (
                super::world_post::reprojection(p, pc, current, camera).as_mat4(),
                WarpedMotion::new((p, pc, pw), (current, camera, warp)),
            )
        })
    }

    /// Frames to draw the real and the made frame into, from the present thread's
    /// (started for this `config`'s surface) or, offscreen, the offscreen target and
    /// one of its own. `None` once the present thread failed or died: it is stopped and
    /// frame generation `paused`.
    pub fn frames(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface: Option<&Arc<wgpu::Surface<'static>>>,
        offscreen: Option<&wgpu::Texture>,
        window: &Arc<winit::window::Window>,
        config: &wgpu::SurfaceConfiguration,
    ) -> Option<(wgpu::Texture, wgpu::Texture)> {
        let surface = match (surface, fake_display::rate()) {
            (Some(surface), _) => Some(surface),
            (None, Some(_)) => None,
            (None, None) => {
                let real = offscreen.cloned().unwrap_or_else(|| frame(device, config));
                if self
                    .offscreen_generated
                    .as_ref()
                    .is_none_or(|t| t.size() != real.size())
                {
                    self.offscreen_generated = Some(frame(device, config));
                }
                let generated = self.offscreen_generated.clone().expect("made above");
                return Some((real, generated));
            }
        };
        if self.presenter.as_ref().is_some_and(|p| p.config != *config) {
            self.presenter = None;
        }
        let presenter = self.presenter.get_or_insert_with(|| match surface {
            Some(surface) => Presenter::start(
                device,
                config,
                vsync_refresh(window, config),
                |failed, shown| Surface {
                    surface: surface.clone(),
                    window: window.clone(),
                    device: device.clone(),
                    queue: queue.clone(),
                    vsync: config.present_mode == wgpu::PresentMode::Fifo,
                    failed,
                    shown,
                },
            ),
            None => Presenter::start(device, config, fake_display::refresh(), |_, shown| {
                fake_display::FakeDisplay::new(device, queue, offscreen, config, shown)
            }),
        });
        // A closed channel: the thread died.
        let pair = if presenter.failed() {
            None
        } else {
            let waiting = Instant::now();
            let pair = presenter.free.recv().ok().zip(presenter.free.recv().ok());
            self.waited += waiting.elapsed();
            pair
        };
        if pair.is_none() {
            self.stop();
            self.paused = true;
        }
        pair
    }

    /// The world's target at the screen's size this frame, where `Post::finish` draws, in
    /// the frame's `format`. The same image on every call of a frame: after `generate`, the
    /// next call (the next frame's first) turns to the other one, and the image this frame
    /// drew becomes the interpolation's previous frame.
    pub fn world(
        &mut self,
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        format: wgpu::TextureFormat,
    ) -> wgpu::TextureView {
        let size = [config.width, config.height];
        if self
            .gpu
            .as_ref()
            .is_none_or(|g| g.size != size || g.format != format)
        {
            let world = |i: usize| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(["Frame generation world 0", "Frame generation world 1"][i]),
                        size: wgpu::Extent3d {
                            width: size[0],
                            height: size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let worlds = [world(0), world(1)];
            let interpolation = interpolation::Interpolation::new(device, size);
            let flow_divisor = if full_flow() {
                1
            } else {
                optical_flow::flow_divisor(size)
            };
            self.gpu = Some(Gpu {
                size,
                format,
                flow: optical_flow::OpticalFlow::new(device, size, flow_divisor),
                presents: Vec::new(),
                interpolation,
                worlds,
                current: 0,
                flip: false,
                reset: true,
            });
        }
        let gpu = self.gpu.as_mut().expect("made above");
        if std::mem::take(&mut gpu.flip) {
            gpu.current ^= 1;
        }
        gpu.worlds[gpu.current].clone()
    }

    /// Copy this frame's world onto `screen` for the real frame, or draw the made frame's
    /// (`made`, after `generate`) onto it, `screen` being of `format`.
    pub fn show_world(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        (screen, format): (&wgpu::TextureView, wgpu::TextureFormat),
        made: bool,
    ) {
        let gpu = self.gpu.as_mut().expect("world() ran this frame");
        if made {
            gpu.interpolation.draw(device, encoder, screen, format);
        } else {
            gpu.show_world(device, encoder, screen, format);
        }
    }

    /// Draw the made frame's world onto `generated` (a view of that format). `peak`: on the
    /// float frame, the display's peak in paper whites (`OpticalFlow::dispatch`). Returns false
    /// when there is no made frame (the first after a reset): `generated` then holds this
    /// frame's world.
    ///
    /// `timing`: F3's pass list (`gpu-passes`) gets a span for each part, so where the made
    /// frame's GPU time goes shows on the player's own GPU: `frame generation motion` (what
    /// moves on its own, and a shaders/ pack's depth), `frame generation flow` (the optical
    /// flow), `frame generation interpolation` and `frame generation output` (the made frame
    /// onto its target).
    #[allow(clippy::too_many_arguments)]
    pub fn generate(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (generated, format): (&wgpu::TextureView, wgpu::TextureFormat),
        camera: &Camera,
        peak: Option<f32>,
        mut timing: Option<&mut super::pack_timing::PassTiming>,
    ) -> bool {
        let gpu = self.gpu.as_mut().expect("world() ran this frame");
        if self.idle {
            gpu.reset = true;
            return false;
        }
        let reset = gpu.reset || camera.reproject.is_none();
        let (reproject, warped) = camera
            .reproject
            .unwrap_or((Mat4::IDENTITY, bytemuck::Zeroable::zeroed()));
        let motion = self
            .motion
            .as_mut()
            .expect("track_entities() ran this frame");
        motion.prepare(
            device,
            queue,
            camera.render_size,
            camera.jittered,
            camera.view_proj,
            reproject * camera.view_proj,
            camera.world_warp,
            warped,
        );
        let mut span = |encoder: &mut wgpu::CommandEncoder, open: Option<usize>, next: &str| {
            let timing = timing.as_deref_mut()?;
            timing.encoder_end(encoder, open);
            (!next.is_empty())
                .then(|| timing.encoder_begin(encoder, next))
                .flatten()
        };
        let timed = span(encoder, None, "frame generation motion");
        // A shaders/ pack's depth, turned into the depth the passes read; the pack's hand,
        // drawn into its world, holds still on screen.
        let depth = if camera.pack_depth {
            let pack = (self.pack_depth).get_or_insert_with(|| pack_depth::PackDepth::new(device));
            pack.convert(device, encoder, &camera.depth)
        } else {
            camera.depth.clone()
        };
        let object_motion = motion.draw(device, encoder, &depth);
        if camera.pack_depth
            && let Some(pack) = &mut self.pack_depth
        {
            pack.still(device, encoder, &camera.depth, &object_motion);
        }
        let timed = span(encoder, timed, "frame generation flow");
        let (world, previous) = (&gpu.worlds[gpu.current], &gpu.worlds[gpu.current ^ 1]);
        gpu.flow
            .dispatch(device, queue, encoder, world, peak, reset);
        let timed = span(encoder, timed, "frame generation interpolation");
        let field_divisor = if full_fields() {
            1
        } else {
            interpolation::field_divisor(camera.render_size, gpu.size)
        };
        gpu.interpolation.dispatch(
            device,
            queue,
            encoder,
            &interpolation::Inputs {
                color: world,
                previous,
                depth: &depth,
                render_size: camera.render_size,
                field_divisor,
                jitter: camera.jitter,
                reproject,
                motion: warped,
                object_motion: &object_motion,
                near: camera.near,
                far: camera.far,
                fov_y: camera.fov_y,
                reset,
                flow_vectors: gpu.flow.vectors(),
                flow_luma: gpu.flow.luma_size(),
                scene_change: gpu.flow.scene_change(),
            },
        );
        gpu.reset = false;
        // This frame's world is the next one's previous.
        gpu.flip = true;
        let timed = span(encoder, timed, "frame generation output");
        if debug() == Some("motion") {
            let present = &gpu.present(device, format).post;
            let group = present.bind(device, &object_motion);
            present.finish_with(encoder, generated, &group, None);
        } else if reset {
            gpu.show_world(device, encoder, generated, format);
        } else {
            gpu.interpolation.draw(device, encoder, generated, format);
        }
        span(encoder, timed, "");
        debug() == Some("motion") || !reset
    }

    /// The present thread presented a frame.
    pub fn shown(&self) -> bool {
        self.presenter
            .as_ref()
            .is_some_and(|p| p.shown.load(Ordering::Relaxed))
    }

    /// Hand this frame's pair to the present thread, after the frame's submission: the
    /// made frame (when `made`) goes first.
    pub fn present(&mut self, real: wgpu::Texture, generated: wgpu::Texture, made: bool) {
        let now = Instant::now();
        let waited = std::mem::take(&mut self.waited);
        if let Some(last) = self.last {
            // A real frame's time, smoothed: the made frame shows for half of it.
            let dt = (now - last).min(Duration::from_millis(250));
            self.interval = self.interval.mul_f32(0.9) + dt.mul_f32(0.1);
            // Over about fifty frames: whether frame generation idles shouldn't follow one.
            let own = dt.saturating_sub(waited);
            self.own = Some(
                self.own
                    .map_or(own, |o| o.mul_f32(0.98) + own.mul_f32(0.02)),
            );
        }
        self.last = Some(now);
        let refresh = self.presenter.as_ref().and_then(|p| p.refresh);
        if let (Some(own), Some(refresh)) = (self.own, refresh) {
            let idle = idle_at(self.idle, own, refresh);
            if idle != self.idle {
                log::info!(
                    "Horizon renderer: frame generation {} (real frames take {:.2} ms, a refresh {:.2} ms)",
                    if idle {
                        "idle: real frames already reach the refresh rate"
                    } else {
                        "making frames again"
                    },
                    own.as_secs_f64() * 1000.0,
                    refresh.as_secs_f64() * 1000.0,
                );
                self.idle = idle;
            }
        }
        self.real += 1;
        self.made += u32::from(made && !generated_only());
        if now - self.shown_since >= Duration::from_millis(500) {
            self.made_share = Some(self.made as f32 / self.real as f32);
            (self.real, self.made, self.shown_since) = (0, 0, now);
        }
        let Some(presenter) = self.presenter.as_mut() else {
            return;
        };
        let Some(send) = presenter.send.as_ref() else {
            return;
        };
        let pair = if generated_only() {
            Pair {
                first: None,
                second: generated,
                spare: Some(real),
                interval: self.interval,
                sent: now,
            }
        } else if made {
            Pair {
                first: Some(generated),
                second: real,
                spare: None,
                interval: self.interval,
                sent: now,
            }
        } else {
            Pair {
                first: None,
                second: real,
                spare: Some(generated),
                interval: self.interval,
                sent: now,
            }
        };
        let sending = Instant::now();
        if send.send(pair).is_ok() {
            presenter.awaiting += 1;
        }
        self.waited += sending.elapsed();
    }

    /// Before the renderer submits its next frame: waits until the present thread has queued
    /// the copies of the pairs handed to it. A frame submitted ahead of a pair's copies runs
    /// on the GPU before them: in a GPU-bound view (far terrain at 1440p) the real frame then
    /// reached the screen a real frame late, right before the next made one, and the screen
    /// showed made frames with real ones flashing between them, a frame or two behind.
    pub fn wait_handed(&mut self) {
        let Some(presenter) = self.presenter.as_mut() else {
            return;
        };
        let waiting = Instant::now();
        while presenter.awaiting > 0 {
            // A closed channel: the thread died, and `frames` stops it.
            if presenter.handed.recv().is_err() {
                presenter.awaiting = 0;
                break;
            }
            presenter.awaiting -= 1;
        }
        self.waited += waiting.elapsed();
    }
}

impl super::Renderer {
    /// Frame generation's part of a frame once the world is drawn (`scaled`): the world at the
    /// screen's size becomes the real frame's on `view_target` (`target`'s), and the made
    /// frame is drawn onto `generated`, the hand and HUD over it (`overlay`) as over the real
    /// one. Returns whether there is a made frame.
    ///
    /// With HDR output the made frame's world is light, as the real one's: it takes the frame
    /// first and goes through the same passes, the tone curve, the HUD's layer and the last
    /// pass into `generated`, so the two match in brightness, tone curve and HUD; then this
    /// frame's world takes the frame. Under `HORIZON_FRAMEGEN_DEBUG` it is the made frame's
    /// world again, so screenshots, drawn from HDR's targets, show the made frame too.
    ///
    /// `world_drawn`: a shaders/ pack's `final` already drew the world onto `FrameGen::world`.
    pub(super) fn draw_generated(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::Frame,
        camera: &Camera,
        overlay: &super::Overlay,
        (view_target, target, generated): (&wgpu::TextureView, &wgpu::Texture, &wgpu::Texture),
        world_drawn: bool,
    ) -> bool {
        let format = self.output.frame.format;
        let world = self.frame_gen.world(&self.device, &self.config, format);
        // A native pack composes the picture itself: its post chain ran in the
        // frame (`run_post` on the scaled world), and its output pass replaces
        // the engine's resolve wherever the picture lands — the frame's world
        // (what optical flow and the interpolation see, at the frame's format)
        // and the real frame — so no vanilla picture leaks into the made ones.
        let native_tonemap = self.executor.is_some() && self.external.is_some() && !frame.title;
        // A pack without post passes reads the engine's resolve of the world.
        let engine_resolve = self.executor.as_ref().is_some_and(|c| c.engine_resolve);
        let resolved = (native_tonemap && engine_resolve)
            .then(|| {
                (self.world_post).resolve_taa_staged(
                    &self.device,
                    &mut self.uploads,
                    encoder,
                    self.own_timing.as_mut(),
                )
            })
            .flatten()
            .or_else(|| {
                let fxaa = (native_tonemap && engine_resolve && self.world_post.antialias)
                    .then(|| self.world_post.resolved(&self.device))
                    .flatten()?;
                self.world_post
                    .finish(&mut self.uploads, encoder, &fxaa, self.own_timing.as_mut());
                Some(fxaa)
            });
        // A shaders/ pack's picture is the world already: nothing to resolve onto it.
        if world_drawn {
        } else if !native_tonemap {
            let timing = self.own_timing.as_mut();
            self.world_post
                .finish(&mut self.uploads, encoder, &world, timing);
        } else {
            let native = self.external.as_mut().expect("checked above");
            native.run_output(external::WorldOutput {
                device: &self.device,
                encoder,
                screen: &world,
                resolved: resolved.as_ref(),
            });
        }
        let peak = self
            .hdr
            .as_ref()
            .map(|h| (h.peak / h.paper_white.max(1.0)).max(1.0));
        let generated_view = generated.create_view(&wgpu::TextureViewDescriptor {
            format: Some(generated.format().remove_srgb_suffix()),
            ..Default::default()
        });
        let made_onto = match peak {
            Some(_) => (view_target, target),
            None => {
                if native_tonemap {
                    let native = self.external.as_mut().expect("checked above");
                    native.run_output(external::WorldOutput {
                        device: &self.device,
                        encoder,
                        screen: view_target,
                        resolved: resolved.as_ref(),
                    });
                } else {
                    let screen = (view_target, target.format().remove_srgb_suffix());
                    self.frame_gen
                        .show_world(&self.device, encoder, screen, false);
                }
                (&generated_view, generated)
            }
        };
        // The made frame's view (`generated_view`, or with HDR output `view_target`, the float
        // frame) has its texture's format without sRGB.
        let made_format = made_onto.1.format().remove_srgb_suffix();
        // Timed in F3's pass list (`gpu-passes`): the made frame's parts (`generate`), then
        // its hand and HUD.
        let (device, queue) = (&self.device, &self.queue);
        let made = self.frame_gen.generate(
            device,
            queue,
            encoder,
            (made_onto.0, made_format),
            camera,
            peak,
            self.own_timing.as_mut(),
        );
        // With HDR output, a reset's world too under the debug view, which shows `generated`.
        if made || peak.is_some() && generated_only() {
            let overlaying = (self.own_timing.as_mut())
                .and_then(|t| t.encoder_begin(encoder, "frame generation overlay"));
            self.draw_overlay(encoder, frame, made_onto.0, made_onto.1, overlay);
            if let Some(hdr) = &self.hdr {
                hdr.present_staged(&mut self.uploads, encoder, generated, None);
            }
            if let Some(t) = self.own_timing.as_mut() {
                t.encoder_end(encoder, overlaying);
            }
        }
        if peak.is_some() {
            let debug = made && generated_only();
            if native_tonemap && !debug {
                let native = self.external.as_mut().expect("checked above");
                native.run_output(external::WorldOutput {
                    device: &self.device,
                    encoder,
                    screen: view_target,
                    resolved: None,
                });
            } else {
                let screen = (view_target, target.format().remove_srgb_suffix());
                self.frame_gen
                    .show_world(&self.device, encoder, screen, debug);
            }
        }
        made
    }

    /// Hands this frame's pair to the present thread (`FrameGen::present`); once it has
    /// presented, HDR output has shown a frame (`hdr_start`).
    pub(super) fn present_generated(
        &mut self,
        real: wgpu::Texture,
        generated: wgpu::Texture,
        made: bool,
    ) {
        self.frame_gen.present(real, generated, made);
        if self.frame_gen.shown() {
            self.drop_hdr_marker();
        }
    }
}

/// A frame to draw into, like the swapchain's. The 8-bit surface format: the pack's
/// output pass and the overlays both draw their picture at it, as on the swapchain.
fn frame(device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Frame generation frame"),
        size: wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &config.view_formats,
    })
}

/// One real frame's frames for the present thread: `first` (the made frame), then `second`
/// (the real one) about half an `interval` later (`present_pairs`); `spare` goes straight
/// back.
struct Pair<T = wgpu::Texture> {
    first: Option<T>,
    second: T,
    spare: Option<T>,
    interval: Duration,
    /// When the renderer handed it over.
    sent: Instant,
}

/// The refresh period of the window's display while VSync (FIFO) paces the swapchain, when
/// the system reports it.
fn vsync_refresh(
    window: &winit::window::Window,
    config: &wgpu::SurfaceConfiguration,
) -> Option<Duration> {
    if config.present_mode != wgpu::PresentMode::Fifo {
        return None;
    }
    let millihertz = window.current_monitor()?.refresh_rate_millihertz()?;
    (millihertz >= 1000).then(|| Duration::from_secs_f64(1000.0 / f64::from(millihertz)))
}

/// Whether frame generation idles (`FrameGen::idle`), from the renderer's own time per real
/// frame and the display's refresh period with VSync. Each real frame takes two presents, one
/// per refresh, so made frames cap real ones at half the refresh rate: where the renderer
/// already reaches the refresh rate they only halve its frames. It idles once its own time
/// is under 85% of a refresh and makes frames again once it is over one, so a renderer near
/// the line doesn't switch back and forth.
fn idle_at(idle: bool, own: Duration, refresh: Duration) -> bool {
    if idle {
        own <= refresh
    } else {
        own < refresh.mul_f32(0.85)
    }
}

/// Whether the present thread may call `Window::pre_present_notify`.
///
/// On macOS winit implements that call as `dispatch_sync` onto the main queue,
/// and the callback it runs there is empty. This thread is not the main thread.
/// The main thread is blocked in the pair channel and on its pair's copies
/// (`show_pair`), so the sync never runs and the window stops (spinning cursor).
/// Wayland is the platform that uses the notify.
fn notify_before_present(vsync: bool) -> bool {
    vsync && cfg!(not(target_os = "macos"))
}

/// The screen as the present thread uses it, apart from the surface so its pacing can be
/// tested without a window.
trait Screen {
    type Texture;
    /// A swapchain frame with a texture's copy queued onto it.
    type Frame;
    /// The copy's submission.
    type Copy;
    /// Acquire a frame and queue `texture`'s copy onto it; `None` when the surface gave none.
    fn copy(&mut self, texture: &Self::Texture) -> Option<(Self::Frame, Self::Copy)>;
    fn present(&mut self, frame: Self::Frame);
    /// Wait until `copy` has run on the GPU.
    fn wait(&mut self, copy: &Self::Copy);
}

/// What the present thread's wait for the next pair gave.
enum Next<T> {
    Pair(Pair<T>),
    /// None came before the deadline.
    Late,
    /// The renderer stopped the thread.
    Closed,
}

/// The longest the present thread sleeps between looks for the next pair (`next_by`).
const POLL: Duration = Duration::from_micros(500);

/// The next pair from `receive`, waiting until `deadline` at the latest (`Late` after it).
/// A timed channel wait sleeps to the system's timer tick on Windows, up to 15.6 ms: a real
/// frame due while no pair came was presented that much late, and the renderer waited behind
/// it. Short sleeps (high-resolution timers there) between looks keep within `POLL` of it.
fn next_by<T>(receive: &mpsc::Receiver<Pair<T>>, deadline: Instant) -> Next<T> {
    loop {
        match receive.try_recv() {
            Ok(pair) => return Next::Pair(pair),
            Err(mpsc::TryRecvError::Disconnected) => return Next::Closed,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let now = Instant::now();
        if now >= deadline {
            return Next::Late;
        }
        thread::sleep((deadline - now).min(POLL));
    }
}

/// The present thread: each pair's made frame, then its real one, evenly spaced.
///
/// Both copies are queued before the renderer hears of a pair (`handed`), so its next frame
/// runs on the GPU after them (`FrameGen::wait_handed`). wgpu keeps one swapchain image
/// acquired at a time, so the next pair's copies wait until this pair's real frame is
/// presented: holding it any longer than the pacing needs holds the renderer too. The made
/// frame is presented at once, and shows once its copy has run (behind the frame that made
/// it). The real frame is due half a real interval after that, or halfway to the next made
/// frame once the next pair has come, whichever is first: the next made frame shows about as
/// long after its pair came as this one did. Held for a fixed half of the smoothed interval,
/// a real frame after a short frame kept the next pair waiting, the renderer waited for it,
/// and the next made frame, its copy long run, showed straight after the real one.
///
/// `refresh`: with VSync, FIFO shows each frame at least a refresh after the one before. A
/// real frame due within a refresh of its made one is then presented at once, without
/// waiting for either copy: the swapchain spaces them, and the renderer waits only for its
/// images, as without frame generation. One due later is presented a refresh early.
fn present_pairs<S: Screen>(
    screen: &mut S,
    refresh: Option<Duration>,
    mut next: impl FnMut(Option<Instant>) -> Next<S::Texture>,
    mut handed: impl FnMut(),
    mut give: impl FnMut(S::Texture),
) {
    let slack = refresh.unwrap_or_default();
    // From a pair's handing over to its made frame's copy having run, smoothed.
    let mut latency: Option<Duration> = None;
    let mut waiting = None;
    loop {
        let pair = match waiting.take() {
            Some(pair) => pair,
            None => match next(None) {
                Next::Pair(pair) => pair,
                Next::Late | Next::Closed => return,
            },
        };
        let made = pair.first.and_then(|texture| {
            let copied = screen.copy(&texture);
            give(texture);
            let (frame, copy) = copied?;
            screen.present(frame);
            Some(copy)
        });
        let real = screen.copy(&pair.second);
        give(pair.second);
        if let Some(spare) = pair.spare {
            give(spare);
        }
        handed();
        let Some((frame, _)) = real else {
            continue;
        };
        let half = pair.interval / 2;
        let Some(made) = made.filter(|_| half > slack) else {
            screen.present(frame);
            continue;
        };
        screen.wait(&made);
        let shown = Instant::now();
        let took = shown.saturating_duration_since(pair.sent);
        let latency = *latency.insert(latency.map_or(took, |l| l.mul_f32(0.75) + took / 4));
        let mut due = shown + (half - slack);
        let mut closed = false;
        loop {
            let now = Instant::now();
            if now >= due {
                break;
            }
            if waiting.is_some() {
                thread::sleep(due - now);
                break;
            }
            match next(Some(due)) {
                Next::Pair(pair) => {
                    let then = pair.sent + latency;
                    let halfway = shown + then.saturating_duration_since(shown) / 2;
                    due = due.min(halfway.checked_sub(slack).unwrap_or(halfway));
                    waiting = Some(pair);
                }
                Next::Late => break,
                Next::Closed => {
                    closed = true;
                    break;
                }
            }
        }
        screen.present(frame);
        if closed {
            return;
        }
    }
}

/// The window's swapchain, from the present thread.
struct Surface {
    surface: Arc<wgpu::Surface<'static>>,
    window: Arc<winit::window::Window>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    vsync: bool,
    failed: Arc<AtomicBool>,
    shown: Arc<AtomicBool>,
}

impl Screen for Surface {
    type Texture = wgpu::Texture;
    type Frame = wgpu::SurfaceTexture;
    type Copy = wgpu::SubmissionIndex;

    fn copy(&mut self, texture: &wgpu::Texture) -> Option<(Self::Frame, Self::Copy)> {
        if self.failed.load(Ordering::Relaxed) {
            return None;
        }
        // Anything but a frame (outdated, lost, occluded...): the renderer stops this thread
        // and acquires itself, handling it as it does without frame generation. A suboptimal
        // frame still shows. This runs off the main thread. On macOS the Metal acquire must
        // not call into AppKit here, and `nextDrawable` must be able to time out: the main
        // thread waits on this thread for targets.
        let target = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                self.failed.store(true, Ordering::Relaxed);
                t
            }
            _ => {
                self.failed.store(true, Ordering::Relaxed);
                return None;
            }
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            texture.as_image_copy(),
            target.texture.as_image_copy(),
            target.texture.size(),
        );
        let copy = self.queue.submit([encoder.finish()]);
        Some((target, copy))
    }

    fn present(&mut self, frame: Self::Frame) {
        if notify_before_present(self.vsync) {
            self.window.pre_present_notify();
        }
        self.queue.present(frame);
        self.shown.store(true, Ordering::Relaxed);
    }

    fn wait(&mut self, copy: &Self::Copy) {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(copy.clone()),
            timeout: Some(Duration::from_secs(1)),
        });
    }
}

/// The thread that copies frames to the swapchain and presents them on time.
struct Presenter {
    config: wgpu::SurfaceConfiguration,
    send: Option<mpsc::SyncSender<Pair>>,
    free: mpsc::Receiver<wgpu::Texture>,
    /// One message per pair whose copies are queued (`show_pair`).
    handed: mpsc::Receiver<()>,
    /// Pairs sent whose copies the renderer has not waited for (`FrameGen::wait_handed`).
    awaiting: usize,
    /// The display's refresh period with VSync (`present_pairs`).
    refresh: Option<Duration>,
    /// The surface gave something other than a frame: the renderer takes it back.
    failed: Arc<AtomicBool>,
    /// A frame was presented.
    shown: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Presenter {
    /// Starts the present thread on the screen `screen` makes from the `failed` and `shown`
    /// flags it is to set; `refresh`: the display's refresh period with VSync
    /// (`present_pairs`).
    fn start<S: Screen<Texture = wgpu::Texture> + Send + 'static>(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
        refresh: Option<Duration>,
        screen: impl FnOnce(Arc<AtomicBool>, Arc<AtomicBool>) -> S,
    ) -> Self {
        // One pair waiting at most: the renderer then waits as for a swapchain image.
        let (send, receive) = mpsc::sync_channel::<Pair>(1);
        let (give, free) = mpsc::channel();
        let (hand, handed) = mpsc::channel();
        for _ in 0..FRAMES {
            let _ = give.send(frame(device, config));
        }
        let failed = Arc::new(AtomicBool::new(false));
        let shown = Arc::new(AtomicBool::new(false));
        let mut screen = screen(failed.clone(), shown.clone());
        let thread = thread::Builder::new()
            .name("Frame generation present".into())
            .spawn(move || {
                present_pairs(
                    &mut screen,
                    refresh,
                    |deadline| match deadline {
                        None => receive.recv().map_or(Next::Closed, Next::Pair),
                        Some(deadline) => next_by(&receive, deadline),
                    },
                    || {
                        let _ = hand.send(());
                    },
                    |texture| {
                        let _ = give.send(texture);
                    },
                );
            })
            .expect("spawn the frame generation present thread");
        Self {
            config: config.clone(),
            send: Some(send),
            free,
            handed,
            awaiting: 0,
            refresh,
            failed,
            shown,
            thread: Some(thread),
        }
    }

    /// The surface failed it or the thread died (a panic).
    fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed) || self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.send = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesher::Vertex;
    use glam::Vec3;

    fn vertex(pos: Vec3) -> Vertex {
        Vertex {
            pos: pos.into(),
            ..bytemuck::Zeroable::zeroed()
        }
    }

    /// macOS must not hop to the main queue from the present thread. That hop is
    /// what froze the window with upscaling and frame generation on.
    #[test]
    fn the_present_thread_does_not_wait_on_the_main_queue() {
        assert!(!notify_before_present(false));
        assert_eq!(notify_before_present(true), cfg!(not(target_os = "macos")));
    }

    /// A window on a GPU that runs each real frame for `gpu` once the renderer submits it, a
    /// copy after what was queued before it, and shows a presented frame once its copy ran.
    struct Gpu {
        free: Arc<std::sync::Mutex<Instant>>,
        shown: Vec<(&'static str, Instant)>,
    }

    impl Screen for Gpu {
        type Texture = &'static str;
        type Frame = (&'static str, Instant);
        type Copy = Instant;
        fn copy(&mut self, texture: &&'static str) -> Option<(Self::Frame, Instant)> {
            let mut free = self.free.lock().unwrap();
            *free = (*free).max(Instant::now());
            Some(((texture, *free), *free))
        }
        fn present(&mut self, (texture, copied): Self::Frame) {
            self.shown.push((texture, copied.max(Instant::now())));
        }
        fn wait(&mut self, copy: &Instant) {
            thread::sleep(copy.saturating_duration_since(Instant::now()));
        }
    }

    /// A renderer whose frames take 12 and 28 ms by turns on the CPU, and 14 ms on the GPU,
    /// keeps its pace with frame generation, waiting for the present thread as the renderer
    /// does (`wait_handed`), and no frame reaches the screen within 4 ms of the one before.
    /// Held half the smoothed interval (10 ms) after its made frame had run, a real frame
    /// showed 2 ms before the next made one after each short frame; it now goes halfway to it.
    #[test]
    fn the_renderer_keeps_its_pace_and_frames_show_evenly() {
        const PACE: Duration = Duration::from_millis(20);
        const SWING: Duration = Duration::from_millis(8);
        const GPU: Duration = Duration::from_millis(14);
        let free = Arc::new(std::sync::Mutex::new(Instant::now()));
        let (send, receive) = mpsc::sync_channel::<Pair<&'static str>>(1);
        let (hand, handed) = mpsc::channel();
        let mut screen = Gpu {
            free: free.clone(),
            shown: Vec::new(),
        };
        let presenter = thread::spawn(move || {
            let next = |deadline: Option<Instant>| match deadline {
                None => receive.recv().map_or(Next::Closed, Next::Pair),
                Some(at) => next_by(&receive, at),
            };
            present_pairs(&mut screen, None, next, || hand.send(()).unwrap(), |_| {});
            screen.shown
        });
        let (mut submitted, mut awaiting, mut interval) = (Vec::<Instant>::new(), 0, PACE);
        for frame in 0..30 {
            thread::sleep(if frame % 2 == 0 {
                PACE - SWING
            } else {
                PACE + SWING
            });
            for _ in 0..std::mem::take(&mut awaiting) {
                handed.recv().unwrap();
            }
            let now = Instant::now();
            let mut gpu = free.lock().unwrap();
            *gpu = (*gpu).max(now) + GPU;
            drop(gpu);
            if let Some(last) = submitted.last() {
                interval = interval.mul_f32(0.9) + (now - *last).mul_f32(0.1);
            }
            submitted.push(now);
            let pair = Pair {
                first: Some("made"),
                second: "real",
                spare: None,
                interval,
                sent: now,
            };
            send.send(pair).unwrap();
            awaiting += 1;
        }
        drop(send);
        let shown = presenter.join().unwrap();
        let pace = (submitted[29] - submitted[9]) / 20;
        assert!(
            pace < PACE + PACE / 10,
            "the renderer slowed to {pace:?} a frame"
        );
        let order: Vec<_> = shown.iter().map(|(what, _)| *what).collect();
        assert!(
            order.chunks(2).all(|pair| pair == ["made", "real"]),
            "{order:?}"
        );
        // Past the first frames, no frame follows the one before within a quarter of a pair.
        for window in shown[20..shown.len() - 2].windows(2) {
            let gap = window[1].1 - window[0].1;
            assert!(
                gap > PACE / 4,
                "{} {gap:?} after the one before",
                window[1].0
            );
        }
    }

    /// The present thread's wait for a pair: one already sent comes at once, none by a deadline
    /// already past is late at once, and a renderer gone closes it before its deadline.
    #[test]
    fn the_wait_for_a_pair_ends_on_a_pair_its_deadline_or_a_closed_channel() {
        let pair = || Pair {
            first: None,
            second: "real",
            spare: None,
            interval: Duration::from_millis(16),
            sent: Instant::now(),
        };
        let far = Instant::now() + Duration::from_secs(60);
        let (send, receive) = mpsc::sync_channel::<Pair<&'static str>>(1);
        send.send(pair()).unwrap();
        assert!(matches!(next_by(&receive, far), Next::Pair(p) if p.second == "real"));
        let started = Instant::now();
        assert!(matches!(next_by(&receive, started), Next::Late));
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(send);
        assert!(matches!(next_by(&receive, far), Next::Closed));
    }

    /// With VSync, frame generation idles under 85% of a refresh and makes frames again over a
    /// whole one.
    #[test]
    fn frame_generation_idles_while_real_frames_reach_the_refresh_rate() {
        let refresh = Duration::from_micros(3333);
        assert!(idle_at(false, Duration::from_micros(2700), refresh));
        assert!(!idle_at(false, Duration::from_micros(3100), refresh));
        assert!(idle_at(true, Duration::from_micros(3100), refresh));
        assert!(!idle_at(true, Duration::from_micros(3500), refresh));
    }

    /// A swing lands halfway; a hand still on screen while the camera turns stays still;
    /// another item shows as it is.
    #[test]
    fn the_made_frame_s_hand_is_halfway_on_screen() {
        let mut fg = FrameGen::new(true);
        let mut out = Vec::new();
        fg.halfway_hand(
            &[vertex(Vec3::new(0.0, 0.0, -1.0))],
            Mat4::IDENTITY,
            &mut out,
        );
        fg.halfway_hand(
            &[vertex(Vec3::new(0.4, 0.0, -1.0))],
            Mat4::IDENTITY,
            &mut out,
        );
        assert!((Vec3::from(out[1].pos) - Vec3::new(0.2, 0.0, -1.0)).length() < 1e-6);
        // The camera turned: the vertex turned with it, the same on screen.
        let turned = Mat4::from_rotation_y(0.3);
        let on_screen = Vec3::new(0.4, 0.0, -1.0);
        let pos = turned.inverse().transform_point3(on_screen);
        fg.halfway_hand(&[vertex(pos)], turned, &mut out);
        assert!((Vec3::from(out[2].pos) - pos).length() < 1e-6);
        let mut other = vertex(Vec3::ZERO);
        other.uv = [0.5, 0.5];
        fg.halfway_hand(&[other], turned, &mut out);
        assert_eq!(out[3].pos, [0.0; 3]);
    }
}
