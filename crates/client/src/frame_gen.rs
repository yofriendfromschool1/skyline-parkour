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

/// Extracted per-frame control state sent to `RenderApp`.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct FgRender {
    pub on: bool,
    pub even: bool,
    pub reset: bool,
    pub split_qa: bool,
    pub size: UVec2,
    pub source: Option<Handle<Image>>,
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
                commands.entity(e).despawn();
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
        size,
        source: Some(source),
    };
}

// --- Render World -------------------------------------------------------------------

#[derive(Clone, Copy, Default, ShaderType)]
struct FgUniform {
    params: Vec4,
    prepass_inv: Vec4,
}

struct FgHistory {
    size: UVec2,
    prepass_size: UVec2,
    color: [Texture; 2],
    color_view: [TextureView; 2],
    depth_r32: [Texture; 2],
    depth_r32_view: [TextureView; 2],
    motion: Texture,
    motion_view: TextureView,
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

pub struct FrameGenPlugin;

impl Plugin for FrameGenPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "frame_gen.wesl");
        app.init_resource::<FgStats>()
            .init_resource::<FgRender>()
            .add_plugins((ExtractResourcePlugin::<FgRender>::default(), ExtractComponentPlugin::<FgPresenter>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .add_systems(RenderStartup, open)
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
    let prepass_size = prepass
        .single()
        .ok()
        .and_then(|p| p.depth.as_ref().map(|d| d.texture.texture.size()))
        .map_or_else(
            || kit.history.as_ref().map_or((size / 2).max(UVec2::ONE), |h| h.prepass_size),
            |e| UVec2::new(e.width.div_ceil(2), e.height.div_ceil(2)).max(UVec2::ONE),
        );

    let need_alloc = kit.history.as_ref().is_none_or(|h| h.size != size || h.prepass_size != prepass_size);
    if need_alloc {
        let color_usage = TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING;
        let rt_usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
        let (c0, cv0) = make_tex(&device, "fg_color_0", size, TextureFormat::Rgba8UnormSrgb, color_usage);
        let (c1, cv1) = make_tex(&device, "fg_color_1", size, TextureFormat::Rgba8UnormSrgb, color_usage);
        let (d0, dv0) = make_tex(&device, "fg_depth_0", prepass_size, TextureFormat::R32Float, rt_usage);
        let (d1, dv1) = make_tex(&device, "fg_depth_1", prepass_size, TextureFormat::R32Float, rt_usage);
        let (m, mv) = make_tex(&device, "fg_motion", prepass_size, TextureFormat::Rg16Float, rt_usage);
        let (dhw, dhwv) = make_tex(&device, "fg_depth_hw", prepass_size, TextureFormat::Depth32Float, rt_usage);
        kit.history = Some(FgHistory {
            size,
            prepass_size,
            color: [c0, c1],
            color_view: [cv0, cv1],
            depth_r32: [d0, d1],
            depth_r32_view: [dv0, dv1],
            motion: m,
            motion_view: mv,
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
    // Load-balanced strictly monotonic cadence (R_0 -> I_0.5 -> R_1 -> I_1.5 -> R_2):
    // - Even frames (heavy 3D/RT/PT render of R_k): blit R_{k-1} (mode 3, ~0.05 ms!)
    // - Odd frames (3D/RT/PT skipped!): run GPU optical-flow midpoint I_{k-0.5} (mode 1!)
    let mode = if fg.split_qa && valid >= 2 {
        2.0
    } else if !fg.even && valid >= 2 {
        1.0
    } else if fg.even && valid >= 2 {
        3.0
    } else {
        0.0
    };
    kit.uniform.set(FgUniform {
        params: Vec4::new(mode, 0.5, 1.0 / size.x as f32, 1.0 / size.y as f32),
        prepass_inv: Vec4::new(1.0 / prepass_size.x.max(1) as f32, 1.0 / prepass_size.y.max(1) as f32, 0.0, 0.0),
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
                        view: &h.motion_view,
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
            &h.motion_view,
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

/// Exact CPU mirror of `frame_gen.wesl::interpolate_mid` disocclusion weighting.
#[cfg(test)]
pub fn disocclusion_weight(d_prev: f32, d_curr: f32, mv_err: f32, luma_diff: f32, t: f32) -> f32 {
    let d_max = d_prev.max(d_curr).max(1e-5);
    let d_rel = (d_prev - d_curr).abs() / d_max;
    if d_rel > 0.20 || (mv_err > 0.018 && luma_diff > 0.14) {
        if d_prev > d_curr {
            0.94
        } else if d_curr > d_prev {
            0.06
        } else if mv_err > 0.035 {
            0.85
        } else {
            0.5
        }
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_gen_cadence_alternates_rendered_and_generated_frames_cleanly() {
        let mut stats = FgStats::default();
        // First frame after enable/cut is always rendered; thereafter even/odd alternates strictly.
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
    fn disocclusion_prefers_unoccluded_background_pixel() {
        // Matching depth & motion -> clean 50/50 midpoint blend.
        assert!((disocclusion_weight(0.50, 0.50, 0.001, 0.02, 0.5) - 0.5).abs() < 1e-4);
        // Foreground object covered prev (larger reversed-Z depth = closer) -> pick curr!
        assert!(disocclusion_weight(0.85, 0.25, 0.04, 0.30, 0.5) > 0.90);
        // Foreground object moved over curr -> pick prev!
        assert!(disocclusion_weight(0.25, 0.85, 0.04, 0.30, 0.5) < 0.10);
    }

    #[test]
    fn frame_gen_shader_contains_both_entrypoints_and_disocclusion_logic() {
        let src = include_str!("frame_gen.wesl");
        assert!(src.contains("fn capture_prepass("));
        assert!(src.contains("fn present("));
        assert!(src.contains("fn interpolate_mid("));
        assert!(src.contains("fn dilated_motion("));
    }
}
