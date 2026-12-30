//! Drawing the city smaller than the window and making it large again.
//!
//! With upscaling on, the camera that sees the city draws into a picture of its own, a
//! share of the window in size: every pass, rays included, then has that many pixels
//! less to do. A second camera fills the window from it, with AMD's FSR 1 or NVIDIA's
//! DLSS, and carries the interface, which stays as sharp as the screen.
//!
//! FSR takes the finished picture. DLSS takes it while it is still light, so with it the
//! second camera also does what comes last: glow, exposure and tone, all at full size.

use crate::args::Args;
use crate::dlss::Support;
use crate::player::MainCamera;
use crate::rays::{Able, lighting};
use crate::settings::{DlssQuality, Lighting, Settings, Upscaling};
use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{CameraMainTextureUsages, Hdr, RenderTarget};
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::cluster::ClusterConfig;
use bevy::post_process::auto_exposure::AutoExposure;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ColorGrading, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::window::PrimaryWindow;

/// The camera that fills the window.
#[derive(Component)]
pub struct Presenter;

/// The camera that finishes the picture, with glow, exposure and tone: the one that sees
/// the city, unless DLSS comes between.
#[derive(Component)]
pub struct Lens;

/// On the camera that sees the city while DLSS makes its picture large.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Small;

/// On the presenter, for FSR.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Enlarge {
    source: Handle<Image>,
    from: UVec2,
    to: UVec2,
}

/// On the presenter, for DLSS.
#[derive(Component, Clone, Debug, ExtractComponent)]
#[extract_app(RenderApp)]
#[cfg_attr(not(dlss), allow(dead_code))]
pub struct Rebuild {
    pub from: UVec2,
    pub to: UVec2,
    pub quality: DlssQuality,
    /// Clean the noise of rays as well.
    pub rays: bool,
    /// The view has jumped: nothing from before is of use.
    pub reset: bool,
}

impl Rebuild {
    /// Whether the same network can do it.
    #[cfg_attr(not(dlss), allow(dead_code))]
    pub fn same(&self, o: &Self) -> bool {
        (self.from, self.to, self.quality, self.rays) == (o.from, o.to, o.quality, o.rays)
    }
}

/// How the city is drawn smaller: with what, at which share of the window's size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Want {
    pub kind: Upscaling,
    pub share: f32,
    pub quality: DlssQuality,
    /// Ray reconstruction.
    pub rays: bool,
}

impl Want {
    pub const NATIVE: Self = Self { kind: Upscaling::Off, share: 1.0, quality: DlssQuality::Dlaa, rays: false };

    fn fsr(share: f32) -> Self {
        // Nothing to enlarge is nothing to do.
        if share > 0.999 { Self::NATIVE } else { Self { kind: Upscaling::Fsr, share, ..Self::NATIVE } }
    }

    fn dlss(quality: DlssQuality, rays: bool) -> Self {
        Self { kind: Upscaling::Dlss, share: quality.scale(), quality, rays }
    }

    /// By its name on the command line.
    pub fn named(name: &str) -> Option<Self> {
        let (name, rays) = name.strip_suffix("-rr").map_or((name, false), |n| (n, true));
        Some(match name {
            "off" => Self::NATIVE,
            "dlaa" => Self::dlss(DlssQuality::Dlaa, rays),
            "dlss" => Self::dlss(DlssQuality::Quality, rays),
            "dlss-balanced" => Self::dlss(DlssQuality::Balanced, rays),
            "dlss-performance" => Self::dlss(DlssQuality::Performance, rays),
            n => Self::fsr((n.parse::<f32>().ok()? / 100.0).clamp(0.33, 1.0)),
        })
    }
}

/// What is in effect.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct Scale(pub Want);

impl Default for Scale {
    fn default() -> Self {
        Self(Want::NATIVE)
    }
}

/// What the settings, or the command line in their place, ask for, as far as this card
/// can do it. `traced`: whether rays do the lighting.
pub fn wanted(settings: &Settings, args: &Args, can: Support, traced: bool, clock: f32) -> Want {
    let g = &settings.graphics;
    let mut w = match g.upscaling {
        _ if !args.upscale.is_empty() => args.upscale[((clock / 1.5) as usize).min(args.upscale.len() - 1)],
        _ if args.automated() && args.soak.is_none() => Want::NATIVE,
        Upscaling::Off => Want::NATIVE,
        Upscaling::Fsr => Want::fsr(g.upscale_quality.scale()),
        Upscaling::Dlss => Want::dlss(g.dlss_quality, g.ray_reconstruction),
    };
    if w.kind == Upscaling::Dlss && !can.scaling {
        w = Want::NATIVE;
    }
    // Without rays there is no noise of theirs to clean.
    w.rays &= can.rays && traced;
    w
}

pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "upscale.wesl");
        app.init_resource::<Scale>().add_plugins((ExtractComponentPlugin::<Enlarge>::default(), ExtractComponentPlugin::<Rebuild>::default(), ExtractComponentPlugin::<Small>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .add_systems(RenderStartup, pipelines)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(Core2d, enlarge.in_set(Core2dSystems::EarlyPostProcess));
    }
}

/// Size of the small picture for a window.
fn small(window: UVec2, scale: f32) -> UVec2 {
    (window.as_vec2() * scale).round().as_uvec2().max(UVec2::splat(16))
}

fn canvas(size: UVec2) -> Image {
    let mut i = Image::new_uninit(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    // AMD's passes want it as the eye sees it.
    i.texture_descriptor.view_formats = &[TextureFormat::Rgba8Unorm];
    i
}

/// A layer nothing is on, for a camera that only passes a picture on.
const NOTHING: usize = 31;

/// Farther than anybody gets from one picture to the next: the view has jumped.
const JUMP: f32 = 12.0;

/// Keep the cameras on what is asked for, at any window size.
pub fn fit(
    mut commands: Commands,
    (settings, args, can, able): (Res<Settings>, Res<Args>, Res<Support>, Res<Able>),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut scale: ResMut<Scale>,
    mut main: Query<(Entity, &mut Projection, &Transform, Has<Lens>), With<MainCamera>>,
    mut presenter: Query<(Entity, Option<&mut Enlarge>, Option<&mut Rebuild>), With<Presenter>>,
    mut held: Local<Option<Handle<Image>>>,
    (time, mut was): (Res<Time<Real>>, Local<Vec3>),
) {
    let (Ok(window), Ok((eye, mut projection, at, lens))) = (windows.single(), main.single_mut()) else { return };
    let traced = lighting(&settings, &args, *able) != Lighting::Standard;
    let want = wanted(&settings, &args, *can, traced, time.elapsed_secs());
    let to = window.physical_size();
    if to.x == 0 || to.y == 0 {
        // Minimised: leave everything as it is.
        return;
    }
    let before = scale.0;
    if before != want {
        scale.0 = want;
    }
    let from = small(to, want.share);
    let reset = was.distance(at.translation) > JUMP;
    *was = at.translation;
    // Another kind of presenter, or none any more.
    let mut have = presenter.single_mut().ok();
    if let Some((e, enlarge, rebuild)) = &have
        && match want.kind {
            Upscaling::Off => true,
            Upscaling::Fsr => enlarge.is_none(),
            Upscaling::Dlss => rebuild.is_none(),
        }
    {
        commands.entity(*e).try_despawn();
        have = None;
    }
    if want.kind == Upscaling::Off {
        if held.take().is_some() {
            commands.entity(eye).try_insert(RenderTarget::default()).try_remove::<Small>();
        }
    } else {
        let source = match &*held {
            Some(source) => {
                if images.get(source).is_none_or(|i| i.size() != from) {
                    // The same picture at another size, not one more.
                    let _ = images.insert(source, canvas(from));
                }
                source.clone()
            }
            None => {
                let source = images.add(canvas(from));
                *held = Some(source.clone());
                commands.entity(eye).try_insert(RenderTarget::from(source.clone()));
                source
            }
        };
        match have {
            Some((_, Some(mut now), _)) => {
                if (now.from, now.to) != (from, to) {
                    (now.from, now.to) = (from, to);
                }
            }
            Some((_, _, Some(mut now))) => *now = Rebuild { from, to, quality: want.quality, rays: want.rays, reset },
            _ => {
                let c = Camera { order: 10, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() };
                if want.kind == Upscaling::Fsr {
                    commands.entity(eye).try_remove::<Small>();
                            commands.spawn((Presenter, Camera2d, c, Msaa::Off, Enlarge { source, from, to }));
                } else {
                    commands.entity(eye).try_insert(Small);
                    commands.spawn((
                        ContrastAdaptiveSharpening { enabled: true, sharpening_strength: 0.25, denoise: false },
                        (Presenter, Lens, Camera3d::default(), c, Msaa::Off, Hdr, crate::sky::TONE, RenderLayers::layer(NOTHING), ClusterConfig::Single),
                        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
                        Rebuild { from, to, quality: want.quality, rays: want.rays, reset: true },
                    ));
                }
            }
        }
    }
    // Whoever finishes the picture has the glow and the tone, and nobody else.
    let own = want.kind != Upscaling::Dlss;
    if lens != own {
        if own {
            commands.entity(eye).try_insert((Lens, crate::sky::TONE));
        } else {
            commands.entity(eye).try_remove::<(Lens, Bloom, ColorGrading, AutoExposure)>().try_insert(Tonemapping::None);
        }
    }
    if before != want {
        // Bevy measures a camera again when its window or its picture changes, but not
        // when it is handed another one. Coming back from a small picture, the city, and
        // the menu with it, would go on being drawn that small on the large window. In a
        // session the runner's camera happens to touch its projection for every picture,
        // which counts; in the main menu nobody did.
        projection.set_changed();
    }
}

// --- the passes ---------------------------------------------------------------------

#[derive(Clone, Copy, Default, ShaderType)]
struct Setup {
    from_size: Vec2,
    to_size: Vec2,
    sharp: Vec2,
    spare: Vec2,
}

#[derive(Resource)]
struct Pipes {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    easu: CachedRenderPipelineId,
    rcas: CachedRenderPipelineId,
}

#[derive(Component)]
struct Ready {
    uniform: UniformBuffer<Setup>,
}

fn pipelines(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>, full: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let layout = BindGroupLayoutDescriptor::new(
        "upscale",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering), uniform_buffer_sized(false, Some(Setup::min_size())))),
    );
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "upscale.wesl");
    let queue = |entry: &'static str| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout: vec![layout.clone()],
            vertex: full.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba8UnormSrgb, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    };
    let (easu, rcas) = (queue("easu"), queue("rcas"));
    let sampler = device.create_sampler(&SamplerDescriptor { label: Some("upscale"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    commands.insert_resource(Pipes { layout, sampler, easu, rcas });
}

fn prepare(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut views: Query<(Entity, &Enlarge, Option<&mut Ready>)>, mut frame: Local<u32>) {
    *frame = (*frame + 1) % 64;
    for (e, n, ready) in &mut views {
        // Three tenths of a stop below the sharpest: crisp, without halos.
        let now = Setup { from_size: n.from.as_vec2(), to_size: n.to.as_vec2(), sharp: Vec2::new((-0.3f32).exp2(), *frame as f32), spare: Vec2::ZERO };
        if let Some(mut r) = ready {
            r.uniform.set(now);
            r.uniform.write_buffer(&device, &queue);
        } else {
            let mut uniform = UniformBuffer::from(now);
            uniform.write_buffer(&device, &queue);
            commands.entity(e).try_insert(Ready { uniform });
        }
    }
}

fn enlarge(view: ViewQuery<(&Enlarge, &Ready, &ViewTarget)>, pipes: Option<Res<Pipes>>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>, mut ctx: RenderContext) {
    let (n, ready, target) = view.into_inner();
    let Some(pipes) = pipes else { return };
    let (Some(easu), Some(rcas), Some(source), Some(setup)) = (cache.get_render_pipeline(pipes.easu), cache.get_render_pipeline(pipes.rcas), images.get(&n.source), ready.uniform.binding()) else { return };
    let device = ctx.render_device().clone();
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();
    // The bytes as they are, without turning them back into light first.
    let plain = source.texture.create_view(&TextureViewDescriptor { format: Some(TextureFormat::Rgba8Unorm), ..default() });
    let layout = cache.get_bind_group_layout(&pipes.layout);
    for (label, pipe, first) in [("upscale/easu", easu, true), ("upscale/rcas", rcas, false)] {
        let step = target.post_process_write();
        let from = if first { &plain } else { step.source };
        let group = device.create_bind_group("upscale", &layout, &BindGroupEntries::sequential((from, &pipes.sampler, setup.clone())));
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(RenderPassColorAttachment { view: step.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
            ..default()
        });
        let span = timing.map(|t| t.pass_span(&mut pass, label));
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        if let Some(s) = span {
            s.end(&mut pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;
    use crate::session::Screen;
    use crate::settings::UpscaleQuality;

    #[test]
    fn the_small_picture_has_the_share_it_says() {
        for (q, share) in [(UpscaleQuality::UltraQuality, 0.77), (UpscaleQuality::Quality, 0.67), (UpscaleQuality::Balanced, 0.59), (UpscaleQuality::Performance, 0.50)] {
            let s = small(UVec2::new(2560, 1440), q.scale()).as_vec2() / Vec2::new(2560.0, 1440.0);
            assert!((s - share).abs().max_element() < 0.006, "{q:?} {s}");
        }
        assert_eq!(small(UVec2::new(2560, 1440), 0.5), UVec2::new(1280, 720));
    }

    /// The setting moves the city onto a small picture, and back, and never leaves one.
    #[test]
    fn switching_upscaling_moves_the_camera_and_keeps_one_picture() {
        for screen in [Screen::Playing, Screen::Menu] {
            switching_in(screen);
        }
    }

    fn switching_in(screen: Screen) {
        let mut g = Game::playing();
        g.app.init_resource::<Scale>().init_resource::<Support>().init_resource::<Able>().add_systems(Update, fit);
        let target = |g: &mut Game| g.app.world_mut().query_filtered::<&RenderTarget, With<MainCamera>>().single(g.app.world()).unwrap().as_image().cloned();
        // What the city is really drawn at: Bevy keeps that number to itself, and for a
        // while kept the small one after the small picture was gone.
        let drawn = |g: &mut Game| g.app.world_mut().query_filtered::<&Camera, With<MainCamera>>().single(g.app.world()).unwrap().physical_target_size().unwrap();
        let count = |g: &Game| g.app.world().resource::<Assets<Image>>().len();
        g.app.world_mut().resource_mut::<NextState<Screen>>().set(screen);
        // Long enough for every size of text to have its letters.
        g.frames(120);
        assert!(target(&mut g).is_none(), "off by default");
        let before = count(&g);
        for _ in 0..12 {
            for q in UpscaleQuality::ALL {
                let mut s = g.app.world_mut().resource_mut::<Settings>();
                (s.graphics.upscaling, s.graphics.upscale_quality) = (Upscaling::Fsr, q);
                g.frames(3);
                let image = target(&mut g).expect("the city is still drawn straight to the window");
                let size = g.app.world().resource::<Assets<Image>>().get(&image).unwrap().size();
                assert_eq!(size, small(UVec2::new(1600, 900), q.scale()));
                assert_eq!(drawn(&mut g), size);
                assert!(count(&g) <= before + 2, "one picture, whatever its size: {before}, now {}", count(&g));
                // The interface stays on the window, at its full size.
                if screen == Screen::Playing {
                    let at = g.find("m/s");
                    assert!(at.center().y > 600.0 && at.center().x > 1300.0, "{at:?}");
                }
            }
            g.app.world_mut().resource_mut::<Settings>().graphics.upscaling = Upscaling::Off;
            g.frames(3);
            assert!(target(&mut g).is_none());
            assert_eq!(drawn(&mut g), UVec2::new(1600, 900), "native is native again, {screen:?}");
            assert!(count(&g) <= before + 1);
        }
    }

    /// With DLSS the second camera finishes the picture, and only one ever does.
    #[test]
    fn dlss_hands_the_finish_to_the_large_picture_and_back() {
        let mut g = Game::playing();
        g.app.init_resource::<Scale>().insert_resource(Support { scaling: true, rays: true, why: "" }).init_resource::<Able>().add_systems(Update, fit);
        let look = |g: &mut Game| {
            let w = g.app.world_mut();
            let main = w.query_filtered::<(Has<Lens>, Has<Small>, &Tonemapping, &Camera), With<MainCamera>>().single(w).map(|(l, s, t, c)| (l, s, *t, c.physical_target_size().unwrap())).unwrap();
            let lenses = w.query_filtered::<(), With<Lens>>().iter(w).count();
            let kinds = (w.query_filtered::<(), (With<Presenter>, With<Enlarge>)>().iter(w).count(), w.query_filtered::<(), (With<Presenter>, With<Rebuild>)>().iter(w).count());
            (main, lenses, kinds)
        };
        let whole = UVec2::new(1600, 900);
        for _ in 0..3 {
            for (kind, want) in [
                (Upscaling::Dlss, ((false, true, Tonemapping::None, small(whole, 1.0 / 1.5)), 1, (0, 1))),
                (Upscaling::Fsr, ((true, false, crate::sky::TONE, small(whole, 1.0 / 1.5)), 1, (1, 0))),
                (Upscaling::Dlss, ((false, true, Tonemapping::None, small(whole, 1.0 / 1.5)), 1, (0, 1))),
                (Upscaling::Off, ((true, false, crate::sky::TONE, whole), 1, (0, 0))),
            ] {
                g.app.world_mut().resource_mut::<Settings>().graphics.upscaling = kind;
                g.frames(3);
                assert_eq!(look(&mut g), want, "{kind:?}");
            }
        }
    }

    #[test]
    fn what_cannot_be_done_is_not_pretended() {
        let (mut s, args) = (Settings::default(), Args::default());
        s.graphics.upscaling = Upscaling::Dlss;
        let can = Support { scaling: true, rays: true, why: "" };
        assert_eq!(wanted(&s, &args, Support::default(), true, 0.0), Want::NATIVE, "no DLSS here: drawn at full size");
        for q in DlssQuality::ALL {
            s.graphics.dlss_quality = q;
            assert_eq!(wanted(&s, &args, can, true, 0.0), Want::dlss(q, true));
            assert!(!wanted(&s, &args, can, false, 0.0).rays, "no rays, no noise to clean");
            assert!(!wanted(&s, &args, Support { rays: false, ..can }, true, 0.0).rays);
        }
        s.graphics.ray_reconstruction = false;
        assert!(!wanted(&s, &args, can, true, 0.0).rays);
        assert_eq!(Want::named("dlss-balanced-rr"), Some(Want::dlss(DlssQuality::Balanced, true)));
        assert_eq!((Want::named("off"), Want::named("100"), Want::named("great")), (Some(Want::NATIVE), Some(Want::NATIVE), None));
    }
}
