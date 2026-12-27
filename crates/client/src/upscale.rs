//! Drawing the city smaller than the window and making it large again.
//!
//! With upscaling on, the camera that sees the city draws into a picture of its own, a
//! share of the window in size: every pass, rays included, then has that many pixels
//! less to do. A second camera fills the window from it with AMD's FSR 1, and carries
//! the interface, which stays as sharp as the screen.

use crate::args::Args;
use crate::player::MainCamera;
use crate::settings::{Settings, Upscaling};
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::camera::{CameraOutputMode, RenderTarget};
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer_sized};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::window::PrimaryWindow;

/// The camera that fills the window.
#[derive(Component)]
pub struct Presenter;

/// On it, for the renderer.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Enlarge {
    source: Handle<Image>,
    from: UVec2,
    to: UVec2,
}

/// How much smaller the city is being drawn; 1 is not at all.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub struct Scale(pub f32);

impl Default for Scale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// What the settings, or the command line in their place, ask for.
pub fn wanted(settings: &Settings, args: &Args) -> f32 {
    let g = &settings.graphics;
    match args.upscale {
        Some(k) => k.clamp(0.33, 1.0),
        None if args.automated() => 1.0,
        None if g.upscaling == Upscaling::Off => 1.0,
        None => g.upscale_quality.scale(),
    }
}

pub struct UpscalePlugin;

impl Plugin for UpscalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "upscale.wesl");
        app.init_resource::<Scale>().add_plugins(ExtractComponentPlugin::<Enlarge>::default());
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

/// Keep the cameras on what is asked for, at any window size.
pub fn fit(
    mut commands: Commands,
    settings: Res<Settings>,
    args: Res<Args>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut scale: ResMut<Scale>,
    main: Query<Entity, With<MainCamera>>,
    mut presenter: Query<(Entity, &mut Enlarge), With<Presenter>>,
    mut held: Local<Option<Handle<Image>>>,
) {
    let (Ok(window), Ok(main)) = (windows.single(), main.single()) else { return };
    let want = wanted(&settings, &args);
    let to = window.physical_size();
    if to.x == 0 || to.y == 0 {
        // Minimised: leave everything as it is.
        return;
    }
    if scale.0 != want {
        scale.0 = want;
    }
    if want >= 0.999 {
        if let Ok((e, _)) = presenter.single() {
            commands.entity(e).despawn();
            commands.entity(main).insert(RenderTarget::default());
            // The picture goes with it.
            *held = None;
        }
        return;
    }
    let from = small(to, want);
    match presenter.single_mut() {
        Ok((_, now)) if now.from == from && now.to == to => {}
        Ok((_, mut now)) => {
            // The same picture at another size, not one more.
            let _ = images.insert(&now.source, canvas(from));
            (now.from, now.to) = (from, to);
        }
        Err(_) => {
            let source = images.add(canvas(from));
            *held = Some(source.clone());
            commands.entity(main).insert(RenderTarget::from(source.clone()));
            commands.spawn((
                Presenter,
                Camera2d,
                Camera { order: 10, clear_color: ClearColorConfig::Custom(Color::BLACK), output_mode: CameraOutputMode::default(), ..default() },
                Msaa::Off,
                Enlarge { source, from, to },
            ));
        }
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
            commands.entity(e).insert(Ready { uniform });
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
        let mut g = Game::playing();
        g.app.init_resource::<Scale>().add_systems(Update, fit);
        let target = |g: &mut Game| g.app.world_mut().query_filtered::<&RenderTarget, With<MainCamera>>().single(g.app.world()).unwrap().as_image().cloned();
        let count = |g: &Game| g.app.world().resource::<Assets<Image>>().len();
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
                assert!(count(&g) <= before + 2, "one picture, whatever its size: {before}, now {}", count(&g));
                // The interface stays on the window, at its full size.
                assert!(g.sees("CHARGE"));
                let at = g.find("CHARGE");
                assert!(at.center().y > 780.0 && (at.center().x - 800.0).abs() < 200.0, "{at:?}");
            }
            g.app.world_mut().resource_mut::<Settings>().graphics.upscaling = Upscaling::Off;
            g.frames(3);
            assert!(target(&mut g).is_none());
            assert!(count(&g) <= before + 1);
        }
    }
}
