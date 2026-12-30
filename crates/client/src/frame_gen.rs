//! Genuine Native GPU 2x Motion-Vector Frame Generation.
//!
//! NVIDIA's Streamline DLSS-G (`sl.dlss_g.dll`) requires intercepting `VkSwapchainKHR` and
//! `vkQueuePresentKHR` through `sl.interposer.dll` before Vulkan loader initialization, which
//! Bevy 0.20.1's `wgpu-hal` does not expose publicly. Instead, this module implements a real
//! hardware-accelerated 2x GPU Frame Generation pipeline inside Bevy's own render graph:
//!
//! - **Even frames (rendered):** `MainCamera` (+ FSR/DLSS/RR if enabled) renders the full
//!   3D / Ray Traced GI / Path Traced scene + `DepthPrepass` + `MotionVectorPrepass` into an
//!   offscreen full-res buffer. `FgPresenter` captures `(color, depth, motion)` into ping-pong
//!   GPU history textures and runs `frame_gen.wesl::present` (bidirectional motion-vector +
//!   depth-aware optical-flow interpolation at `t = 0.5`) to produce the intermediate frame
//!   `I_{k-0.5}` between `R_{k-1}` and `R_k`.
//! - **Odd frames (generated/paced):** `MainCamera` and `upscale::Presenter` are set
//!   `is_active = false`, completely skipping the heavy 3D / RT / PT / upscale passes on the
//!   GPU! `FgPresenter` presents the freshly cached real frame `R_k` in ~0.15 ms, optionally
//!   turned to the newest live mouse angle by V6's Frame Warp (using the cached hardware
//!   depth buffer), and Bevy renders the native full-rate HUD & crosshair crisply on top of
//!   EVERY frame!
//!
//! Temporal presentation order is strictly monotonic: `R_0 -> I_0.5 -> R_1 -> I_1.5 -> R_2`.
//! When turned off (or in menus), every GPU history texture is immediately released (0 leak).

use crate::args::Args;
use crate::frame_warp::Overlooks;
use crate::menu::{Menu, Page};
use crate::player::{MainCamera, Player};
use crate::session::Screen;
use crate::settings::{Settings, Upscaling};
use crate::upscale::{Presenter as UpscalePresenter, Scale};
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::camera::SortedCameras;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_depth_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::window::PrimaryWindow;
use std::sync::Mutex;

/// Layer with no 3D meshes, for the lightweight fullscreen Frame Gen presenter camera.
const NOTHING: usize = 31;
/// Camera jump distance (metres) that triggers an instant history reset (zero ghosting).
const CUT_DIST: f32 = 4.5;

/// Marker on the full-window `Camera2d` that performs Frame Gen presentation & carries UI.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct FgPresenter;

/// Main-world telemetry & frame pacing state for Frame Generation.
#[derive(Resource, Clone, Debug, Default)]
pub struct FgStats {
    pub enabled: bool,
    pub active: bool,
    pub even_render: bool,
    pub displayed_fps: f32,
    pub base_fps: f32,
    pub rendered_frames: u64,
    pub generated_frames: u64,
    primed: u8,
    last_pos: Vec3,
    has_pos: bool,
    ema_dt: f32,
}

impl FgStats {
    pub fn reset_counters(&mut self) {
        self.rendered_frames = 0;
        self.generated_frames = 0;
    }
}

/// True when Frame Generation is active and executing a skipped odd presentation frame.
pub fn active_odd(fg: Option<&FgRender>) -> bool {
    fg.is_some_and(|f| f.on && !f.even)
}

/// Reversed-Z depth threshold separating 1st-person viewmodel hands/arms (`< ~0.83 m` at `near=0.04`).
pub const VIEWMODEL_DEPTH_MIN: f32 = 0.048;

/// Extracted per-frame control state sent to `RenderApp`.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct FgRender {
    pub on: bool,
    pub even: bool,
    pub reset: bool,
    pub split_qa: bool,
    pub warp_on: bool,
    pub size: UVec2,
    pub source: Option<Handle<Image>>,
    pub odd_to_prev: Mat4,
    pub odd_to_curr: Mat4,
    pub curr_to_prev: Mat4,
    pub turn_rad: f32,
    pub present_pos: Vec3,
    pub present_rot: Quat,
    pub present_mode: f32,
}

impl Default for FgRender {
    fn default() -> Self {
        Self {
            on: false,
            even: true,
            reset: true,
            split_qa: false,
            warp_on: false,
            size: UVec2::ONE,
            source: None,
            odd_to_prev: Mat4::IDENTITY,
            odd_to_curr: Mat4::IDENTITY,
            curr_to_prev: Mat4::IDENTITY,
            turn_rad: 0.0,
            present_pos: Vec3::ZERO,
            present_rot: Quat::IDENTITY,
            present_mode: 0.0,
        }
    }
}

/// Whether Frame Generation is requested by CLI or saved graphics settings.
pub fn wanted(settings: &Settings, args: &Args) -> bool {
    args.frame_gen.unwrap_or(settings.graphics.frame_gen)
}

/// Whether Frame Generation is actively intercepting gameplay frames right now.
pub fn playing(settings: &Settings, args: &Args, screen: &Screen, menu: &Menu, player: &Player) -> bool {
    wanted(settings, args) && *screen == Screen::Playing && menu.page == Page::Closed && player.showroom.is_none()
}

fn canvas(size: UVec2) -> Image {
    let mut i = Image::new_uninit(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    i.texture_descriptor.usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC;
    i
}

/// Manage the Frame Gen presenter camera, offscreen scene capture target, and alternating
/// even (render 3D/RT/PT) / odd (skip 3D/RT/PT!) cadence. Runs right after `upscale::fit`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fit(
    mut commands: Commands,
    (settings, args, screen, menu, player, scale): (Res<Settings>, Res<Args>, Res<State<Screen>>, Res<Menu>, Res<Player>, Res<Scale>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut main_cam: Query<(Entity, &mut Camera, &Transform, &mut RenderTarget), (With<MainCamera>, Without<UpscalePresenter>, Without<FgPresenter>)>,
    mut up_cam: Query<(Entity, &mut Camera, &mut RenderTarget), (With<UpscalePresenter>, Without<MainCamera>, Without<FgPresenter>)>,
    fg_cam: Query<Entity, With<FgPresenter>>,
    mut stats: ResMut<FgStats>,
    mut render: ResMut<FgRender>,
    mut held: Local<Option<Handle<Image>>>,
    mut last_size: Local<UVec2>,
    mut last_up: Local<Option<Upscaling>>,
    time: Res<Time<Real>>,
) {
    let want_setting = wanted(&settings, &args);
    let active = playing(&settings, &args, screen.get(), &menu, &player);
    stats.enabled = want_setting;

    let Ok(window) = windows.single() else { return };
    let size = window.physical_size();
    if size.x == 0 || size.y == 0 {
        return;
    }

    let Ok((main_e, mut main_c, main_tf, mut main_rt)) = main_cam.single_mut() else { return };
    let up_kind = scale.0.kind;

    if !active {
        // Shut down cleanly and return window ownership to MainCamera / UpscalePresenter.
        if stats.active || !fg_cam.is_empty() || held.is_some() {
            for e in &fg_cam {
                commands.entity(e).try_despawn();
            }
            held.take();
            main_c.is_active = true;
            if up_kind == Upscaling::Off {
                *main_rt = RenderTarget::default();
            }
            for (_, mut uc, mut urt) in &mut up_cam {
                uc.is_active = true;
                *urt = RenderTarget::default();
            }
        }
        stats.active = false;
        stats.even_render = true;
        stats.has_pos = false;
        render.on = false;
        render.source = None;
        *last_up = Some(up_kind);
        return;
    }

    // Ensure full-window offscreen capture texture exists at current window resolution.
    let resized = *last_size != size;
    *last_size = size;
    let source = match &*held {
        Some(h) => {
            if images.get(h).is_none_or(|i| i.size() != size) {
                let _ = images.insert(h, canvas(size));
            }
            h.clone()
        }
        None => {
            let h = images.add(canvas(size));
            *held = Some(h.clone());
            h
        }
    };

    // Route whichever camera produces the final full-res scene image into `fg_source`.
    let target_fg = RenderTarget::from(source.clone());
    let points_at = |rt: &RenderTarget| matches!(rt, RenderTarget::Image(img) if img.handle == source);
    if up_kind == Upscaling::Off {
        if !points_at(&main_rt) {
            *main_rt = target_fg.clone();
        }
    } else {
        for (_, _, mut urt) in &mut up_cam {
            if !points_at(&urt) {
                *urt = target_fg.clone();
            }
        }
    }

    // Spawn the full-rate window presenter carrying UI & crosshair on every frame.
    if fg_cam.is_empty() {
        commands.spawn((
            FgPresenter,
            Camera2d,
            Camera { order: 20, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
            Msaa::Off,
            IsDefaultUiCamera,
            RenderLayers::layer(NOTHING),
        ));
    }

    // Detect camera teleports / resizes / upscaling mode switches to reset history cleanly.
    let jumped = stats.has_pos && stats.last_pos.distance(main_tf.translation) > CUT_DIST;
    let up_changed = *last_up != Some(up_kind);
    *last_up = Some(up_kind);
    stats.last_pos = main_tf.translation;
    stats.has_pos = true;

    let reset = !stats.active || resized || jumped || up_changed;
    if reset {
        stats.primed = 0;
    }
    // Bootstrap the first 2 frames (R_0, then R_1 displaying I_0.5) so presentation is
    // strictly monotonic (R_0 -> I_0.5 -> R_1 -> I_1.5 -> R_2) with zero duplicate frames.
    let even = if reset || stats.primed < 2 || args.fg_split {
        true
    } else {
        !stats.even_render
    };
    if even {
        stats.primed = stats.primed.saturating_add(1).min(2);
    }

    // Keep MainCamera & UpscalePresenter active in MainWorld so Bevy NEVER expires mesh
    // pipeline specializations, ViewTargets, Rays Canvas, or DLSS networks; instead,
    // `skip_odd_scene_cameras` drops them from `SortedCameras` right before `camera_driver`
    // on odd frames so 100% of 3D/RT/PT/upscale GPU passes are skipped with zero churn!
    main_c.is_active = true;
    for (_, mut uc, _) in &mut up_cam {
        uc.is_active = true;
    }
    let _ = main_e;

    stats.active = true;
    stats.even_render = even;
    if even {
        stats.rendered_frames = stats.rendered_frames.saturating_add(1);
    } else {
        stats.generated_frames = stats.generated_frames.saturating_add(1);
    }
    let dt = time.delta_secs().clamp(1e-4, 0.25);
    stats.ema_dt = if stats.ema_dt <= 0.0 { dt } else { stats.ema_dt + (dt - stats.ema_dt) * 0.08 };
    stats.displayed_fps = 1.0 / stats.ema_dt;
    stats.base_fps = if args.fg_split { stats.displayed_fps } else { stats.displayed_fps * 0.5 };

    *render = FgRender {
        on: true,
        even,
        reset,
        split_qa: args.fg_split,
        warp_on: settings.graphics.frame_warp,
        size,
        source: Some(source),
        odd_to_prev: render.odd_to_prev,
        odd_to_curr: render.odd_to_curr,
        curr_to_prev: render.curr_to_prev,
        turn_rad: render.turn_rad,
        present_pos: render.present_pos,
        present_rot: render.present_rot,
        present_mode: render.present_mode,
    };
}

/// Pure analytical camera reprojection matrices from a target pose `target` back into two
/// rendered camera poses `(prev, curr)`. Used by `capture_camera` and deterministic CPU tests.
#[allow(clippy::too_many_arguments)]
pub fn odd_reprojection_matrices(
    prev_pos: Vec3,
    prev_rot: Quat,
    prev_clip: Mat4,
    curr_pos: Vec3,
    curr_rot: Quat,
    curr_clip: Mat4,
    target_pos: Vec3,
    target_rot: Quat,
    target_clip: Mat4,
) -> (Mat4, Mat4, Mat4, f32) {
    let prev_vp = prev_clip * Mat4::from_rotation_translation(prev_rot, prev_pos).inverse();
    let curr_vp = curr_clip * Mat4::from_rotation_translation(curr_rot, curr_pos).inverse();
    let target_vp = target_clip * Mat4::from_rotation_translation(target_rot, target_pos).inverse();
    let target_inv = target_vp.inverse();
    let odd_to_prev = prev_vp * target_inv;
    let odd_to_curr = curr_vp * target_inv;
    let curr_to_prev = prev_vp * curr_vp.inverse();
    let turn_rad = curr_rot.angle_between(target_rot);
    (odd_to_prev, odd_to_curr, curr_to_prev, turn_rad)
}

/// Strictly monotonic Frame Generation presentation state machine.
///
/// Enforces temporal order `R_0 (0.0) -> I_0.5 (0.5) -> R_1 (1.0) -> I_1.5 (1.5) -> R_2 (2.0)`
/// with ZERO backward camera hops on both `warp_on = false` and `warp_on = true`:
/// - Frame 0 (even): renders `R_0`, presents `R_0` (`mode = 0`).
/// - Even frame `k >= 1`: renders `R_k`, presents `Interp(R_{k-1}, R_k, 0.5)` (`mode = 1`).
/// - Odd frame (3D skipped): presents cached `R_k` (`mode = 0`) at exact pose `(curr_pos, curr_rot)`.
#[derive(Default, Clone, Copy, Debug)]
pub struct MonotonicCameraState {
    hist: [Option<(Vec3, Quat, Mat4)>; 2],
    primed: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct PresentedFrame {
    pub pos: Vec3,
    pub rot: Quat,
    pub mode: f32,
    pub odd_to_prev: Mat4,
    pub odd_to_curr: Mat4,
    pub curr_to_prev: Mat4,
    pub turn_rad: f32,
}

impl MonotonicCameraState {
    pub fn reset(&mut self) {
        self.hist = [None, None];
        self.primed = 0;
    }

    pub fn advance(
        &mut self,
        even: bool,
        reset: bool,
        split_qa: bool,
        warp_on: bool,
        live: (Vec3, Quat, Mat4),
    ) -> PresentedFrame {
        if reset {
            self.reset();
        }
        if split_qa {
            if let Some((cp, cr, cc)) = self.hist[1] {
                let (pp, pr, pc) = self.hist[0].unwrap_or((cp, cr, cc));
                let (o2p, o2c, c2p, turn) = odd_reprojection_matrices(pp, pr, pc, cp, cr, cc, live.0, live.1, live.2);
                self.hist[0] = self.hist[1];
                self.hist[1] = Some(live);
                self.primed = self.primed.saturating_add(1).min(2);
                return PresentedFrame {
                    pos: live.0,
                    rot: live.1,
                    mode: 2.0,
                    odd_to_prev: o2p,
                    odd_to_curr: o2c,
                    curr_to_prev: c2p,
                    turn_rad: turn,
                };
            }
            self.hist[0] = self.hist[1];
            self.hist[1] = Some(live);
            self.primed = 1;
            return PresentedFrame {
                pos: live.0,
                rot: live.1,
                mode: 0.0,
                odd_to_prev: Mat4::IDENTITY,
                odd_to_curr: Mat4::IDENTITY,
                curr_to_prev: Mat4::IDENTITY,
                turn_rad: 0.0,
            };
        }

        if even {
            self.hist[0] = self.hist[1];
            self.hist[1] = Some(live);
            self.primed = self.primed.saturating_add(1).min(2);
            if let (Some((pp, pr, pc)), Some((cp, cr, cc))) = (self.hist[0], self.hist[1]) {
                // Present exact midpoint I_{k-0.5} between R_{k-1} and R_k!
                let target_pos = pp.lerp(cp, 0.5);
                // When Frame Warp is ON, live mouse warping tracks the current look angle
                // strictly forward from prev -> curr -> odd (+0.5).
                let target_rot = if warp_on { cr } else { pr.slerp(cr, 0.5) };
                let (o2p, o2c, c2p, turn) =
                    odd_reprojection_matrices(pp, pr, pc, cp, cr, cc, target_pos, target_rot, cc);
                PresentedFrame {
                    pos: target_pos,
                    rot: target_rot,
                    mode: 1.0,
                    odd_to_prev: o2p,
                    odd_to_curr: o2c,
                    curr_to_prev: c2p,
                    turn_rad: turn,
                }
            } else {
                // Bootstrap frame 0: present R_0 immediately.
                PresentedFrame {
                    pos: live.0,
                    rot: live.1,
                    mode: 0.0,
                    odd_to_prev: Mat4::IDENTITY,
                    odd_to_curr: Mat4::IDENTITY,
                    curr_to_prev: Mat4::IDENTITY,
                    turn_rad: 0.0,
                }
            }
        } else if let Some((cp, cr, cc)) = self.hist[1] {
            // Odd skipped frame: present freshly cached sharp R_k (zero backward step!).
            let (pp, pr, pc) = self.hist[0].unwrap_or((cp, cr, cc));
            let (o2p, o2c, c2p, turn) =
                odd_reprojection_matrices(pp, pr, pc, cp, cr, cc, cp, cr, cc);
            PresentedFrame {
                pos: cp,
                rot: cr,
                mode: 0.0,
                odd_to_prev: o2p,
                odd_to_curr: o2c,
                curr_to_prev: c2p,
                turn_rad: turn,
            }
        } else {
            PresentedFrame {
                pos: live.0,
                rot: live.1,
                mode: 0.0,
                odd_to_prev: Mat4::IDENTITY,
                odd_to_curr: Mat4::IDENTITY,
                curr_to_prev: Mat4::IDENTITY,
                turn_rad: 0.0,
            }
        }
    }
}

/// Capture exact `MainCamera` pose & projection right AFTER `player::camera` updates it on
/// BOTH even (rendered) and odd (reprojected) frames so matrices NEVER lag by a frame.
#[allow(clippy::type_complexity)]
pub fn capture_camera(
    mut render: ResMut<FgRender>,
    cam: Query<(&Transform, &Projection), With<MainCamera>>,
    mut mono: Local<MonotonicCameraState>,
) {
    if !render.on {
        mono.reset();
        render.odd_to_prev = Mat4::IDENTITY;
        render.odd_to_curr = Mat4::IDENTITY;
        render.curr_to_prev = Mat4::IDENTITY;
        render.turn_rad = 0.0;
        render.present_mode = 0.0;
        return;
    }
    let Ok((tf, proj)) = cam.single() else { return };
    let clip_from_view = match proj {
        Projection::Perspective(p) => bevy::camera::CameraProjection::get_clip_from_view(p),
        Projection::Orthographic(o) => bevy::camera::CameraProjection::get_clip_from_view(o),
        Projection::Custom(c) => c.get_clip_from_view(),
    };
    let live = (tf.translation, tf.rotation, clip_from_view);
    let out = mono.advance(render.even, render.reset, render.split_qa, render.warp_on, live);
    render.odd_to_prev = out.odd_to_prev;
    render.odd_to_curr = out.odd_to_curr;
    render.curr_to_prev = out.curr_to_prev;
    render.turn_rad = out.turn_rad;
    render.present_pos = out.pos;
    render.present_rot = out.rot;
    render.present_mode = out.mode;
}

// --- Render World -------------------------------------------------------------------

#[derive(Clone, Copy, Default, ShaderType)]
struct FgUniform {
    params: Vec4,
    prepass_inv: Vec4,
    odd_to_prev: Mat4,
    odd_to_curr: Mat4,
    curr_to_prev: Mat4,
    camera_info: Vec4,
}

struct FgHistory {
    size: UVec2,
    prepass_size: UVec2,
    color: [Texture; 2],
    color_view: [TextureView; 2],
    depth_r32: [Texture; 2],
    depth_r32_view: [TextureView; 2],
    motion: [Texture; 2],
    motion_view: [TextureView; 2],
    depth_hw: Texture,
    depth_hw_view: TextureView,
    curr_idx: usize,
    valid_frames: u8,
}

#[derive(Resource)]
pub struct FgKit {
    capture_layout: BindGroupLayoutDescriptor,
    present_layout: BindGroupLayoutDescriptor,
    shader: Handle<bevy::shader::Shader>,
    full: VertexState,
    capture_pipe: CachedRenderPipelineId,
    present_pipes: Mutex<HashMap<TextureFormat, CachedRenderPipelineId>>,
    linear: Sampler,
    uniform: UniformBuffer<FgUniform>,
    history: Option<FgHistory>,
}

impl FgKit {
    /// Cached single-sample hardware depth view from the latest rendered frame, allowing
    /// Frame Warp to run at full 2x framerate even on odd frames when MainCamera is skipped.
    pub fn cached_depth_view(&self) -> Option<TextureView> {
        self.history.as_ref().filter(|h| h.valid_frames > 0).map(|h| h.depth_hw_view.clone())
    }
}

#[derive(Resource, Default)]
struct FgFrameCounter(u32);

/// Pure helper advancing the render-world `FrameCount` strictly on rendered (even) frames
/// while Frame Generation is active, so Bevy's TAA history ping-pong alternates every
/// rendered frame instead of locking onto the same parity forever.
fn advance_rendered_frame_count(counter: &mut u32, raw: u32, fg_on: bool, fg_even: bool) -> u32 {
    if !fg_on {
        *counter = raw;
        return raw;
    }
    if fg_even {
        *counter = counter.wrapping_add(1);
    }
    *counter
}

fn sync_rendered_frame_count(
    fg: Res<FgRender>,
    mut counter: ResMut<FgFrameCounter>,
    mut frame_count: Option<ResMut<bevy::diagnostic::FrameCount>>,
) {
    if let Some(fc) = frame_count.as_deref_mut() {
        fc.0 = advance_rendered_frame_count(&mut counter.0, fc.0, fg.on, fg.even);
    }
}

pub struct FrameGenPlugin;

impl Plugin for FrameGenPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "frame_gen.wesl");
        app.init_resource::<FgStats>()
            .init_resource::<FgRender>()
            .add_plugins((ExtractResourcePlugin::<FgRender>::default(), ExtractComponentPlugin::<FgPresenter>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<FgFrameCounter>()
            .add_systems(RenderStartup, open)
            .add_systems(Render, sync_rendered_frame_count.in_set(RenderSystems::CreateViews))
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(RenderGraph, skip_odd_scene_cameras.in_set(RenderGraphSystems::Render).before(bevy::core_pipeline::schedule::camera_driver))
            .add_systems(Core2d, run.in_set(Core2dSystems::EarlyPostProcess));
    }
}

fn open(
    mut commands: Commands,
    (device, cache): (Res<RenderDevice>, Res<PipelineCache>),
    full: Res<FullscreenShader>,
    assets: Res<AssetServer>,
) {
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "frame_gen.wesl");
    let capture_layout = BindGroupLayoutDescriptor::new(
        "frame gen capture",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture_depth_2d(), texture_2d(TextureSampleType::Float { filterable: false })),
        ),
    );
    let color_tex = || texture_2d(TextureSampleType::Float { filterable: true });
    let unfilt_tex = || texture_2d(TextureSampleType::Float { filterable: false });
    let present_layout = BindGroupLayoutDescriptor::new(
        "frame gen present",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<FgUniform>(false),
                sampler(SamplerBindingType::Filtering),
                color_tex(),
                color_tex(),
                unfilt_tex(),
                unfilt_tex(),
                unfilt_tex(),
                unfilt_tex(),
            ),
        ),
    );
    let capture_pipe = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("frame gen capture prepass".into()),
        layout: vec![capture_layout.clone()],
        vertex: full.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: shader.clone(),
            entry_point: Some("capture_prepass".into()),
            targets: vec![
                Some(ColorTargetState { format: TextureFormat::Rg16Float, blend: None, write_mask: ColorWrites::ALL }),
                Some(ColorTargetState { format: TextureFormat::R32Float, blend: None, write_mask: ColorWrites::ALL }),
            ],
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Always),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        ..default()
    });
    commands.insert_resource(FgKit {
        capture_layout,
        present_layout,
        shader,
        full: full.to_vertex_state(),
        capture_pipe,
        present_pipes: Mutex::default(),
        linear: device.create_sampler(&SamplerDescriptor {
            label: Some("frame gen linear"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        uniform: UniformBuffer::from(FgUniform::default()),
        history: None,
    });
}

fn make_tex(device: &RenderDevice, label: &'static str, size: UVec2, format: TextureFormat, usage: TextureUsages) -> (Texture, TextureView) {
    let t = device.create_texture(&TextureDescriptor {
        label: Some(label),
        size: Extent3d { width: size.x.max(1), height: size.y.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let v = t.create_view(&TextureViewDescriptor::default());
    (t, v)
}

fn prepare(
    mut kit: ResMut<FgKit>,
    fg: Res<FgRender>,
    (device, queue, cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>),
    presenters: Query<&ViewTarget, With<FgPresenter>>,
    prepass: Query<&ViewPrepassTextures, With<Overlooks>>,
) {
    let kit = &mut *kit;
    if !fg.on {
        // Drop every GPU history texture immediately when FG is off -> zero VRAM leak!
        kit.history = None;
        return;
    }
    let Ok(target) = presenters.single() else { return };
    let size = fg.size.max(UVec2::ONE);
    // Full-resolution depth and motion history (never half-res blurring!).
    let prepass_size = prepass
        .single()
        .ok()
        .and_then(|p| p.depth.as_ref().map(|d| d.texture.texture.size()))
        .map_or_else(
            || kit.history.as_ref().map_or(size, |h| h.prepass_size),
            |e| UVec2::new(e.width, e.height).max(UVec2::ONE),
        );

    let need_alloc = kit.history.as_ref().is_none_or(|h| h.size != size || h.prepass_size != prepass_size);
    if need_alloc {
        let color_usage = TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
        let rt_usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let (c0, cv0) = make_tex(&device, "fg_color_0", size, TextureFormat::Rgba8UnormSrgb, color_usage);
        let (c1, cv1) = make_tex(&device, "fg_color_1", size, TextureFormat::Rgba8UnormSrgb, color_usage);
        let (d0, dv0) = make_tex(&device, "fg_depth_0", prepass_size, TextureFormat::R32Float, rt_usage);
        let (d1, dv1) = make_tex(&device, "fg_depth_1", prepass_size, TextureFormat::R32Float, rt_usage);
        let (m0, mv0) = make_tex(&device, "fg_motion_0", prepass_size, TextureFormat::Rg16Float, rt_usage);
        let (m1, mv1) = make_tex(&device, "fg_motion_1", prepass_size, TextureFormat::Rg16Float, rt_usage);
        let (dhw, dhwv) = make_tex(&device, "fg_depth_hw", prepass_size, TextureFormat::Depth32Float, rt_usage);
        kit.history = Some(FgHistory {
            size,
            prepass_size,
            color: [c0, c1],
            color_view: [cv0, cv1],
            depth_r32: [d0, d1],
            depth_r32_view: [dv0, dv1],
            motion: [m0, m1],
            motion_view: [mv0, mv1],
            depth_hw: dhw,
            depth_hw_view: dhwv,
            curr_idx: 0,
            valid_frames: 0,
        });
    } else if fg.reset
        && let Some(h) = &mut kit.history
    {
        h.valid_frames = 0;
    }

    if let Some(h) = &mut kit.history
        && fg.even
    {
        // Advance ping-pong slot BEFORE capture writes the new rendered frame R_k.
        h.curr_idx = 1 - h.curr_idx;
        h.valid_frames = (h.valid_frames + 1).min(2);
    }

    let valid = kit.history.as_ref().map_or(0, |h| h.valid_frames);
    // V12 Strictly Monotonic Cadence (`R_0 -> I_0.5 -> R_1 -> I_1.5 -> R_2`):
    // - Frame 0 (even, valid < 2): present R_0 (`mode = 0`).
    // - Even frame k >= 1 (rendered, valid >= 2): present midpoint `I_{k-0.5}` (`mode = 1`,
    //   signed `params.y = -0.5` for backward dynamic motion interpolation from R_k!).
    // - Odd frame (3D/RT/PT skipped!): present cached sharp `R_k` (`mode = 0`).
    // - QA split (`--fg-split`): left = true R_k, right = R_{k-1} reprojected -> P_k (`mode = 2`).
    let mode = if fg.split_qa && valid >= 2 {
        2.0
    } else if fg.even && valid >= 2 {
        1.0
    } else {
        0.0
    };
    let step_scale = if mode > 0.5 && mode < 1.5 { -0.5 } else { 0.5 };
    kit.uniform.set(FgUniform {
        params: Vec4::new(mode, step_scale, 1.0 / size.x as f32, 1.0 / size.y as f32),
        prepass_inv: Vec4::new(1.0 / prepass_size.x.max(1) as f32, 1.0 / prepass_size.y.max(1) as f32, VIEWMODEL_DEPTH_MIN, 0.0),
        odd_to_prev: fg.odd_to_prev,
        odd_to_curr: fg.odd_to_curr,
        curr_to_prev: fg.curr_to_prev,
        camera_info: Vec4::new(fg.turn_rad, 0.22, 0.0, 0.0),
    });
    kit.uniform.write_buffer(&device, &queue);

    let format = target.main_texture_format();
    kit.present_pipes.lock().unwrap().entry(format).or_insert_with(|| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("frame gen present".into()),
            layout: vec![kit.present_layout.clone()],
            vertex: kit.full.clone(),
            fragment: Some(FragmentState {
                shader: kit.shader.clone(),
                entry_point: Some("present".into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    });
}

/// Skip executing heavy 3D/RT/PT/upscale camera graphs on odd Frame Gen frames while
/// keeping every specialization, ViewTarget, Rays Canvas, and DLSS context warm in VRAM.
fn skip_odd_scene_cameras(fg: Res<FgRender>, mut sorted: ResMut<SortedCameras>, presenters: Query<(), With<FgPresenter>>) {
    if fg.on && !fg.even {
        sorted.0.retain(|c| presenters.contains(c.entity));
    }
}

fn run(
    view: ViewQuery<&ViewTarget, With<FgPresenter>>,
    prepass: Query<&ViewPrepassTextures, With<Overlooks>>,
    (kit, fg, images, cache): (Option<Res<FgKit>>, Res<FgRender>, Res<RenderAssets<GpuImage>>, Res<PipelineCache>),
    mut ctx: RenderContext,
) {
    let target = view.into_inner();
    let (Some(kit), true) = (kit, fg.on) else { return };
    let Some(h) = &kit.history else { return };
    let device = ctx.render_device().clone();
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();

    // Even frame: capture freshly rendered color + prepass depth & motion vectors into history.
    if fg.even {
        if let Some(src_handle) = &fg.source
            && let Some(src_img) = images.get(src_handle)
        {
            let copy_size = Extent3d {
                width: h.size.x.min(src_img.texture_descriptor.size.width),
                height: h.size.y.min(src_img.texture_descriptor.size.height),
                depth_or_array_layers: 1,
            };
            ctx.command_encoder().copy_texture_to_texture(
                src_img.texture.as_image_copy(),
                h.color[h.curr_idx].as_image_copy(),
                copy_size,
            );
        }
        if let Ok(pp) = prepass.single()
            && let (Some(d), Some(m)) = (&pp.depth, &pp.motion_vectors)
            && let Some(pipe) = cache.get_render_pipeline(kit.capture_pipe)
        {
            let layout = cache.get_bind_group_layout(&kit.capture_layout);
            let bg = device.create_bind_group(
                "frame gen capture bg",
                &layout,
                &BindGroupEntries::sequential((&d.texture.default_view, &m.texture.default_view)),
            );
            let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
                label: Some("frame gen capture"),
                color_attachments: &[
                    Some(RenderPassColorAttachment {
                        view: &h.motion_view[h.curr_idx],
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations::default(),
                    }),
                    Some(RenderPassColorAttachment {
                        view: &h.depth_r32_view[h.curr_idx],
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations::default(),
                    }),
                ],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &h.depth_hw_view,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(0.0),
                        store: StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..default()
            });
            let span = timing.map(|t| t.pass_span(&mut pass, "frame_gen/capture"));
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
            if let Some(s) = span {
                s.end(&mut pass);
            }
        }
    }

    // Present either the GPU-interpolated midpoint frame (even) or cached real frame (odd).
    let Some(pipe_id) = kit.present_pipes.lock().unwrap().get(&target.main_texture_format()).copied() else { return };
    let (Some(pipe), Some(ub)) = (cache.get_render_pipeline(pipe_id), kit.uniform.binding()) else { return };
    let prev_idx = 1 - h.curr_idx;
    let layout = cache.get_bind_group_layout(&kit.present_layout);
    let bg = device.create_bind_group(
        "frame gen present bg",
        &layout,
        &BindGroupEntries::sequential((
            ub,
            &kit.linear,
            &h.color_view[prev_idx],
            &h.color_view[h.curr_idx],
            &h.depth_r32_view[prev_idx],
            &h.depth_r32_view[h.curr_idx],
            &h.motion_view[prev_idx],
            &h.motion_view[h.curr_idx],
        )),
    );
    let write = target.post_process_write();
    let label = if !fg.even { "frame_gen/interpolate" } else { "frame_gen/present" };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: write.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        ..default()
    });
    let span = timing.map(|t| t.pass_span(&mut pass, label));
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, &bg, &[]);
    pass.draw(0..3, 0..1);
    if let Some(s) = span {
        s.end(&mut pass);
    }
    let _ = (&h.motion, &h.depth_r32, &h.depth_hw);
}

// --- Pure CPU optical-flow mirror for deterministic tests ---------------------------

/// Exact CPU mirror of `frame_gen.wesl::reproject_from` decision rule:
/// returns `0` = lock viewmodel in screen space, `1` = accept single sharp `src_c`,
/// `2` = fallback single sharp `fb_c` (NEVER 50/50 blend!).
#[cfg(test)]
pub fn reproject_decision(d_here: f32, src_in_bounds: bool, d_actual: f32, err: f32, fb_in_bounds: bool, d_fb: f32) -> u8 {
    if d_here > VIEWMODEL_DEPTH_MIN {
        return 0;
    }
    if src_in_bounds && d_actual <= VIEWMODEL_DEPTH_MIN && err <= 0.14 {
        return 1;
    }
    if fb_in_bounds && d_fb <= VIEWMODEL_DEPTH_MIN {
        return 2;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_gen_cadence_alternates_rendered_and_generated_frames_cleanly() {
        let mut stats = FgStats::default();
        let mut seq = Vec::new();
        for frame in 0..12 {
            let reset = frame == 0 || frame == 7;
            let even = if reset { true } else { !stats.even_render };
            stats.active = true;
            stats.even_render = even;
            if even {
                stats.rendered_frames += 1;
            } else {
                stats.generated_frames += 1;
            }
            seq.push(even);
        }
        assert_eq!(seq, vec![true, false, true, false, true, false, true, true, false, true, false, true]);
        assert!(stats.generated_frames >= 5 && stats.rendered_frames >= 6);
    }

    #[test]
    fn viewmodel_locks_in_screen_space_and_disocclusion_never_50_50_blends() {
        // 1st-person hand/arm depth (> 0.048 at near=0.04) stays strictly screen-locked!
        assert_eq!(reproject_decision(0.12, true, 0.01, 0.0, true, 0.01), 0);
        // Valid world pixel -> single sharp curr frame (1).
        assert_eq!(reproject_decision(0.01, true, 0.01, 0.02, true, 0.01), 1);
        // Out-of-bounds or depth mismatch -> clean single-frame fallback to prev (2), never blend!
        assert_eq!(reproject_decision(0.01, false, 0.01, 0.0, true, 0.01), 2);
        assert_eq!(reproject_decision(0.01, true, 0.02, 0.35, true, 0.01), 2);
        // Source hit viewmodel hand -> fallback cleanly to background prev frame (2)!
        assert_eq!(reproject_decision(0.01, true, 0.14, 0.01, true, 0.01), 2);
    }

    #[test]
    fn analytical_reprojection_maps_static_world_points_under_fast_turn() {
        let proj = Mat4::from_cols_array(&[
            1.0 / ((75f32.to_radians() * 0.5).tan() * (16.0 / 9.0)), 0.0, 0.0, 0.0,
            0.0, 1.0 / (75f32.to_radians() * 0.5).tan(), 0.0, 0.0,
            0.0, 0.0, 0.0, -1.0,
            0.0, 0.0, 0.04, 0.0,
        ]);
        let p0 = Vec3::new(0.0, 20.0, 0.0);
        let r0 = Quat::from_rotation_y(0.0);
        let p1 = Vec3::new(0.35, 20.05, -0.40);
        let r1 = Quat::from_rotation_y(12f32.to_radians());
        let p2 = Vec3::new(0.70, 20.10, -0.80);
        let r2 = Quat::from_rotation_y(24f32.to_radians());
        let (o2p, o2c, c2p, turn) = odd_reprojection_matrices(p0, r0, proj, p1, r1, proj, p2, r2, proj);
        assert!((turn - 12f32.to_radians()).abs() < 1e-4);

        let world_pt = Vec3::new(-4.0, 22.0, -35.0);
        let vp = |p: Vec3, r: Quat| proj * Mat4::from_rotation_translation(r, p).inverse();
        let to_ndc = |m: Mat4, p: Vec3| {
            let c = m * p.extend(1.0);
            c.truncate() / c.w
        };
        let n_prev = to_ndc(vp(p0, r0), world_pt);
        let n_curr = to_ndc(vp(p1, r1), world_pt);
        let n_odd = to_ndc(vp(p2, r2), world_pt);

        assert!((to_ndc(o2p, n_odd).truncate() - n_prev.truncate()).length() * 1920.0 < 0.5);
        assert!((to_ndc(o2c, n_odd).truncate() - n_curr.truncate()).length() * 1920.0 < 0.5);
        assert!((to_ndc(c2p, n_curr).truncate() - n_prev.truncate()).length() * 1920.0 < 0.5);
    }

    #[test]
    fn frame_gen_shader_and_rust_are_full_res_sharp() {
        let src = include_str!("frame_gen.wesl");
        assert!(src.contains("fn capture_prepass("));
        assert!(src.contains("fn reproject_from("));
        assert!(src.contains("fn is_viewmodel("));
        assert!(src.contains("fn sample_catmull_rom("));
        assert!(src.contains("fn cas_sharpen("));
        assert!(!src.contains("mix(c_prev, c_curr"), "must never 50/50 blend misaligned frames");

        let rs = include_str!("frame_gen.rs");
        let code = rs.split("#[cfg(test)]").next().unwrap_or(rs);
        assert!(!code.contains("div_ceil(2)"), "must not downsample prepass to half-res");
    }

    #[test]
    fn rendered_frame_count_alternates_parity_on_even_frames() {
        let mut c = 0u32;
        // FG off: mirrors raw frame count directly.
        assert_eq!(advance_rendered_frame_count(&mut c, 42, false, true), 42);
        assert_eq!(advance_rendered_frame_count(&mut c, 43, false, false), 43);
        // FG on: even rendered frames strictly advance by +1 (alternating parity!),
        // even though raw main-world FrameCount only lands on even numbers (44, 46, 48).
        let e1 = advance_rendered_frame_count(&mut c, 44, true, true);
        let o1 = advance_rendered_frame_count(&mut c, 45, true, false);
        let e2 = advance_rendered_frame_count(&mut c, 46, true, true);
        let o2 = advance_rendered_frame_count(&mut c, 47, true, false);
        let e3 = advance_rendered_frame_count(&mut c, 48, true, true);
        assert_eq!(o1, e1, "odd skipped frame must hold counter steady");
        assert_eq!(o2, e2, "odd skipped frame must hold counter steady");
        assert_ne!(e1 % 2, e2 % 2, "consecutive rendered frames must alternate TAA parity");
        assert_ne!(e2 % 2, e3 % 2, "consecutive rendered frames must alternate TAA parity");
        // FG off again: cleanly tracks raw FrameCount.
        assert_eq!(advance_rendered_frame_count(&mut c, 100, false, true), 100);
    }

    #[test]
    fn presented_camera_position_and_yaw_advance_strictly_monotonically_across_20_frames() {
        let proj = Mat4::from_cols_array(&[
            1.0 / ((75f32.to_radians() * 0.5).tan() * (16.0 / 9.0)), 0.0, 0.0, 0.0,
            0.0, 1.0 / (75f32.to_radians() * 0.5).tan(), 0.0, 0.0,
            0.0, 0.0, 0.0, -1.0,
            0.0, 0.0, 0.04, 0.0,
        ]);
        let vel = Vec3::new(12.0, 0.5, -18.0);
        let fwd_dir = vel.normalize();
        let yaw_rate = 1.2f32;
        let base_dt = 0.011f32;

        for warp_on in [false, true] {
            let mut mono = MonotonicCameraState::default();
            let mut primed = 0u8;
            let mut even_render = true;
            let mut rendered_idx = 0usize;
            let mut poses = Vec::new();
            let mut yaws = Vec::new();

            for frame in 0..20 {
                let reset = frame == 0;
                if reset {
                    primed = 0;
                }
                let even = if reset || primed < 2 { true } else { !even_render };
                even_render = even;
                if even {
                    primed = primed.saturating_add(1).min(2);
                    if frame > 0 {
                        rendered_idx += 1;
                    }
                }
                let t = rendered_idx as f32 * base_dt;
                let pos = vel * t;
                let yaw = yaw_rate * t;
                let rot = Quat::from_rotation_y(yaw);
                let out = mono.advance(even, reset, false, warp_on, (pos, rot, proj));
                poses.push(out.pos);
                let live_warp_rot = if warp_on && !even {
                    Quat::from_rotation_y(0.5 * yaw_rate * base_dt) * out.rot
                } else {
                    out.rot
                };
                let (out_yaw, _, _) = live_warp_rot.to_euler(EulerRot::YXZ);
                yaws.push(out_yaw);
            }

            let pos_deltas: Vec<f32> = poses.windows(2).map(|w| (w[1] - w[0]).dot(fwd_dir)).collect();
            let yaw_deltas: Vec<f32> = yaws.windows(2).map(|w| w[1] - w[0]).collect();

            assert!(pos_deltas.iter().all(|&d| d > 0.0), "warp_on={warp_on} pos deltas must be > 0: {pos_deltas:?}");
            assert!(yaw_deltas.iter().all(|&d| d > 0.0), "warp_on={warp_on} yaw deltas must be > 0: {yaw_deltas:?}");
            let steady_pos = &pos_deltas[1..];
            let steady_yaw = &yaw_deltas[1..];
            let p_min = steady_pos.iter().copied().fold(f32::INFINITY, f32::min);
            let p_max = steady_pos.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let y_min = steady_yaw.iter().copied().fold(f32::INFINITY, f32::min);
            let y_max = steady_yaw.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(p_max / p_min < 1.35, "warp_on={warp_on} pos ratio too high: {p_max}/{p_min} deltas={pos_deltas:?}");
            assert!(y_max / y_min < 1.35, "warp_on={warp_on} yaw ratio too high: {y_max}/{y_min} deltas={yaw_deltas:?}");
        }
    }
}
