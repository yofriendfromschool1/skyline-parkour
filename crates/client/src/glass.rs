//! Panes of smoked glass for menus and the display.
//!
//! What stands behind a pane is the city itself, soft: once a frame, while there is a pane
//! to see, the finished picture is made small in four steps and spread again in two. Every
//! pane shows its part of that, darkened, with a sheen and a rim. All of it costs less
//! than a twentieth of a millisecond, and nothing at all while no pane is up.

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset, uuid_handle};
use bevy::core_pipeline::upscaling::upscaling;
use bevy::core_pipeline::{Core2d, Core2dSystems, Core3d, Core3dSystems, FullscreenShader};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::ViewSortedRenderPhases;
use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{RenderApp, RenderStartup};
use bevy::shader::ShaderRef;
use bevy::ui_render::{ExtractedUiMaterialNodes, TransparentUi, UiCameraView, ui_pass};

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct Look {
    pub tint: Vec4,
    pub edge: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Glass {
    #[uniform(0)]
    pub look: Look,
    #[texture(1)]
    #[sampler(2)]
    behind: Handle<Image>,
}

impl UiMaterial for Glass {
    fn fragment_shader() -> ShaderRef {
        "embedded://client/glass.wesl".into()
    }
}

/// The kinds of pane there are. On the display while running; the ground of a whole page;
/// and a card lying on that.
pub const HUD: Handle<Glass> = uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9c01");
pub const PAGE: Handle<Glass> = uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9c02");
pub const CARD: Handle<Glass> = uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9c03");
/// Panes that come and go one by one, each with a look of its own.
pub const FADES: [Handle<Glass>; 8] = [
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d00"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d01"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d02"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d03"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d04"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d05"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d06"),
    uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9d07"),
];
/// The soft picture behind them.
const SOFT: Handle<Image> = uuid_handle!("6d1f0a35-7f0b-4b0e-9d51-6a1f6b0a9c04");

/// Sizes of the steps down; the second is also the last step up.
const STEPS: [UVec2; 4] = [UVec2::new(640, 360), UVec2::new(320, 180), UVec2::new(160, 90), UVec2::new(80, 45)];
const FORMAT: TextureFormat = TextureFormat::Rgba8UnormSrgb;

fn looks() -> [(Handle<Glass>, Look); 3] {
    [
        (HUD, Look { tint: Vec4::new(0.0050, 0.0072, 0.0105, 0.090), edge: Vec4::new(0.34, 0.10, 0.0045, 1.0) }),
        (PAGE, Look { tint: Vec4::new(0.0034, 0.0050, 0.0076, 0.060), edge: Vec4::new(0.26, 0.05, 0.0030, 1.0) }),
        (CARD, Look { tint: Vec4::new(0.0085, 0.0118, 0.0165, 0.070), edge: Vec4::new(0.32, 0.08, 0.0065, 1.0) }),
    ]
}

/// How far the page now open has come up, from 0 to 1.
#[derive(Resource, Default, PartialEq)]
pub struct Rising(pub f32);

/// Making the soft picture: whatever changes the picture itself comes before.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Soften;

pub struct GlassPlugin;

impl Plugin for GlassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "glass.wesl");
        embedded_asset!(app, "frost.wesl");
        app.add_plugins(UiMaterialPlugin::<Glass>::default()).add_systems(Startup, panes).add_systems(PostUpdate, rise.run_if(resource_exists_and_changed::<Rising>));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .add_systems(RenderStartup, pipelines)
            .add_systems(Core3d, soften.in_set(Soften).after(Core3dSystems::PostProcess).before(ui_pass).before(upscaling))
            .add_systems(Core2d, soften.in_set(Soften).after(Core2dSystems::PostProcess).before(ui_pass).before(upscaling));
    }
}

fn panes(mut glass: ResMut<Assets<Glass>>, mut images: ResMut<Assets<Image>>) {
    let size = Extent3d { width: STEPS[1].x, height: STEPS[1].y, depth_or_array_layers: 1 };
    let mut soft = Image::new_fill(size, TextureDimension::D2, &[24, 28, 34, 255], FORMAT, RenderAssetUsages::RENDER_WORLD);
    soft.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_DST;
    let _ = images.insert(&SOFT, soft);
    for (h, look) in looks() {
        let _ = glass.insert(&h, Glass { look, behind: SOFT });
    }
    for h in &FADES {
        let look = looks()[0].1;
        let _ = glass.insert(h, Glass { look: Look { edge: look.edge.with_w(0.0), ..look }, behind: SOFT });
    }
}

/// Make one of those that come and go as solid as this.
pub fn fade(glass: &mut Assets<Glass>, n: usize, alpha: f32) {
    if let Some(mut g) = FADES.get(n).and_then(|h| glass.get_mut(h)) {
        g.look.edge.w = alpha;
    }
}

/// Pages come up out of nothing; the display is simply there.
fn rise(rising: Res<Rising>, mut glass: ResMut<Assets<Glass>>) {
    for (h, look) in looks().into_iter().skip(1) {
        if let Some(mut g) = glass.get_mut(&h) {
            g.look.edge.w = look.edge.w * rising.0;
        }
    }
}

#[derive(Resource)]
struct Kit {
    layout: BindGroupLayoutDescriptor,
    smooth: Sampler,
    /// Down and up.
    pipes: [CachedRenderPipelineId; 2],
    steps: [TextureView; 4],
}

fn pipelines(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>, full: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let layout = BindGroupLayoutDescriptor::new("frost", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(TextureSampleType::Float { filterable: true }), sampler(SamplerBindingType::Filtering))));
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "frost.wesl");
    let pipes = ["down", "up"].map(|entry| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("frost {entry}").into()),
            layout: vec![layout.clone()],
            vertex: full.to_vertex_state(),
            fragment: Some(FragmentState { shader: shader.clone(), entry_point: Some(entry.into()), targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })], ..default() }),
            ..default()
        })
    });
    let smooth = device.create_sampler(&SamplerDescriptor { label: Some("frost"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    let steps = STEPS.map(|s| {
        let t = device.create_texture(&TextureDescriptor {
            label: Some("frost"),
            size: Extent3d { width: s.x, height: s.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        t.create_view(&default())
    });
    commands.insert_resource(Kit { layout, smooth, pipes, steps });
}

/// Make the small soft picture, if this view is about to draw panes over a finished one.
fn soften(
    view: ViewQuery<(&UiCameraView, &ViewTarget)>,
    panels: Query<&ExtractedView>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    panes: Res<ExtractedUiMaterialNodes<Glass>>,
    (kit, cache, images): (Option<Res<Kit>>, Res<PipelineCache>, Res<RenderAssets<GpuImage>>),
    mut ctx: RenderContext,
) {
    let (ui, target) = view.into_inner();
    let drawn = panels.get(ui.0).ok().and_then(|v| phases.get(&v.retained_view_entity)).is_some_and(|p| !p.items.is_empty());
    if !drawn || panes.uinodes.is_empty() {
        return;
    }
    let (Some(kit), Some(soft)) = (kit, images.get(&SOFT)) else { return };
    let (Some(down), Some(up)) = (cache.get_render_pipeline(kit.pipes[0]), cache.get_render_pipeline(kit.pipes[1])) else { return };
    let device = ctx.render_device().clone();
    let layout = cache.get_bind_group_layout(&kit.layout);
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();
    let [a, b, c, d] = &kit.steps;
    let whole = target.main_texture_view();
    for (n, (pipe, from, to)) in [(down, whole, a), (down, a, b), (down, b, c), (down, c, d), (up, d, c), (up, c, &soft.texture_view)].into_iter().enumerate() {
        let group = device.create_bind_group("frost", &layout, &BindGroupEntries::sequential((from, &kit.smooth)));
        let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
            label: Some("frost"),
            color_attachments: &[Some(RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: Operations::default() })],
            ..default()
        });
        let span = timing.filter(|_| n == 0).map(|t| t.pass_span(&mut pass, "frost"));
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        if let Some(s) = span {
            s.end(&mut pass);
        }
    }
}
