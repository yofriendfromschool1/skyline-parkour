//! Clouds as volumes, and the shadows they throw. The marching is done in
//! `clouds.wesl`; here is who gets marched when.
//!
//! A map of the whole sky is marched a few rows a picture, over some seconds, while the
//! last two finished ones are shown, one fading into the other. Since the field of
//! clouds only ever moves as a whole, each map is simply shifted to where the wind and
//! the camera have got to since.

use crate::args::Args;
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::room::Room;
use crate::sky::{Skies, Sun};
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Transparent3d, TransparentSortingInfo3d};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::core_pipeline::FullscreenShader;
use bevy::ecs::query::ROQueryItem;
use bevy::ecs::system::SystemParamItem;
use bevy::ecs::system::lifetimeless::{Read, SRes};
use bevy::light::DirectionalLightTexture;
use bevy::pbr::resources::AtmosphereTextures;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_phase::{AddRenderCommand, DrawFunctions, PhaseItem, PhaseItemExtraIndex, RenderCommand, RenderCommandResult, SetItemPipeline, TrackedRenderPass, ViewSortedRenderPhases};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_3d, texture_cube, texture_storage_2d, texture_storage_3d, uniform_buffer, uniform_buffer_sized};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_component::SyncComponent;
use bevy::render::sync_world::MainEntity;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Lower and upper end of the clouds, metres.
const DECK: (f32, f32) = (1250.0, 3100.0);
/// Metres a second, east and south.
const WIND: Vec2 = Vec2::new(13.0, -7.0);
/// Steps through the clouds. Fewer show as bands, and it is spread over seconds.
const STEPS: f32 = 96.0;
/// Seconds from one map of the sky to the next.
const EVERY: f32 = 3.0;
/// From the middle of the picture of shadows to its edge, metres, and texels across.
const REACH: f32 = 3000.0;
const SHADE: u32 = 512;
/// How far the wind carries that picture before it is made anew.
const DRIFT: f32 = 500.0;
/// Texels across the two kinds of noise.
const NOISE: [u32; 2] = [128, 32];

/// Light on the clouds at an hour, in units of the painted sky.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub sun_dir: Vec3,
    pub sun: Vec3,
    pub above: Vec3,
    pub below: Vec3,
    pub haze: Vec3,
    pub cover: f32,
    pub gain: f32,
    /// How dark their shadows are.
    pub shadow: f32,
}

#[derive(Clone, Copy, Default, Debug, ShaderType)]
struct SkyUniform {
    sun: Vec4,
    sun_light: Vec4,
    above: Vec4,
    below: Vec4,
    haze: Vec4,
    from: Vec4,
    moved: Vec4,
    work: Vec4,
    right: Vec4,
    up: Vec4,
    middle: Vec4,
    /// Way to the moon, and how bright it is.
    moon: Vec4,
    /// How many stars can be seen, how far they have turned, and seconds.
    stars: Vec4,
    /// Height of the sea; brightness of the painted sky; metres until the air hides what is
    /// on the horizon; whether the sky is that of an atmosphere.
    edge: Vec4,
}

/// On the camera that sees the sky: what it looks like now.
#[derive(Component, Clone)]
pub struct Overcast {
    air: Air,
    moon: Vec4,
    stars: Vec4,
    /// The painted sky, and what there is to know about the horizon.
    painted: Handle<Image>,
    edge: Vec4,
    hour: usize,
    /// Texels across the map.
    size: u32,
    /// Where in the field of clouds the camera is, and seconds since the start.
    at: Vec2,
    clock: f32,
    /// Across the light and up it.
    across: (Vec3, Vec3),
    /// A picture of shadows to make: where to, around which place, and its number.
    shade: Option<(Handle<Image>, Vec2, u32)>,
    /// The one in use, and its middle in the world.
    pub shadow: (Handle<Image>, Vec3),
    done: Arc<AtomicU32>,
}

impl Overcast {
    /// What rays need to know of the maps, besides how far to shift them.
    pub fn for_rays(&self, share: f32) -> Vec4 {
        Vec4::new(share, DECK.0 + (DECK.1 - DECK.0) * 0.25, self.air.gain, 1.0)
    }

    /// What rays need to find the shadow of the clouds: two axes, each with its offset,
    /// that lead to the texture, for `dot(p, xyz) + w`.
    pub fn shadow_axes(&self) -> [Vec4; 2] {
        let (r, u) = self.across;
        let k = 0.5 / REACH;
        [(-r * k).extend(0.5 + r.dot(self.shadow.1) * k), (u * k).extend(0.5 - u.dot(self.shadow.1) * k)]
    }
}

impl SyncComponent<RenderApp> for Overcast {
    type Target = Self;
}

impl ExtractComponent<RenderApp> for Overcast {
    type QueryData = &'static Self;
    type QueryFilter = ();
    type Out = Self;

    fn extract_component(o: &Self) -> Option<Self> {
        Some(o.clone())
    }
}

/// The two pictures of shadows: one in use, one to make.
#[derive(Default)]
pub struct Shadows {
    images: Vec<Handle<Image>>,
    /// Their middles in the field of clouds.
    middle: [Vec2; 2],
    used: usize,
    /// Number of the last one asked for, and pictures since it was done.
    asked: u32,
    settled: u32,
    hour: Option<usize>,
    /// Which way the light came from for the last one asked for.
    sun: Vec3,
    done: Arc<AtomicU32>,
}

/// Follow the hour, the wind and the camera.
pub fn follow(
    mut commands: Commands,
    (skies, room): (Res<Skies>, Res<Room>),
    quality: Res<Quality>,
    args: Res<Args>,
    mut images: ResMut<Assets<Image>>,
    mut camera: Query<(Entity, &GlobalTransform, Option<&mut Overcast>), With<MainCamera>>,
    mut sun: Query<(Entity, &mut Transform, Has<DirectionalLightTexture>), With<Sun>>,
    mut s: Local<Shadows>,
) {
    let air = skies.air();
    // The same clouds for everybody in the room.
    let clock = (room.clock % 200_000.0) as f32 + args.sky_clock;
    let hour = skies.jumps as usize;
    let wind = WIND * clock;
    if s.images.is_empty() {
        s.images = (0..2).map(|_| images.add(clear())).collect();
    }
    // A new picture once the wind has carried this one too far, or the light is another.
    if s.hour != Some(hour) || (s.asked == s.done.load(Ordering::Relaxed) && s.settled > 4 && ((s.middle[s.used] + wind).length() > DRIFT || s.sun.distance(air.sun_dir) > 0.025)) {
        let next = 1 - s.used;
        s.middle[next] = -wind;
        s.hour = Some(hour);
        s.sun = air.sun_dir;
        s.asked += 1;
        s.settled = 0;
    }
    if s.settled <= 4 && s.done.load(Ordering::Relaxed) == s.asked {
        s.settled += 1;
        if s.settled == 4 {
            s.used = 1 - s.used;
        }
    }
    let used = s.images[s.used].clone();
    let p = s.middle[s.used] + wind;
    let middle = Vec3::new(p.x, 0.0, p.y);
    let mut across = (Vec3::X, Vec3::Y);
    for (e, mut t, has) in &mut sun {
        across = (*t.right(), *t.up());
        // The light itself comes from everywhere; only the picture on it has a place.
        (t.translation, t.scale) = (middle, Vec3::splat(REACH));
        if !has || s.settled == 4 {
            commands.entity(e).try_insert(DirectionalLightTexture { image: used.clone(), tiled: true });
        }
    }
    let next = 1 - s.used;
    let shade = (s.done.load(Ordering::Relaxed) != s.asked).then(|| (s.images[next].clone(), s.middle[next], s.asked));
    for (e, t, old) in &mut camera {
        let eye = t.translation();
        let (painted, bright, haze) = skies.edge(quality.atmosphere, room.hour);
        let edge = Vec4::new(shared::city::WATER, bright, haze, quality.atmosphere as u8 as f32);
        let now = Overcast { painted, edge, air, moon: skies.moon(room.hour), stars: skies.stars(room.hour).extend((room.clock % 1000.0) as f32).extend(if quality.atmosphere { 0.0 } else { skies.disc() }), hour, size: quality.sky, at: Vec2::new(eye.x, eye.z) - wind, clock, across, shade: shade.clone(), shadow: (used.clone(), middle), done: s.done.clone() };
        match old {
            Some(mut o) => *o = now,
            None => {
                commands.entity(e).try_insert(now);
            }
        }
    }
}

/// No shadow anywhere.
fn clear() -> Image {
    let size = Extent3d { width: SHADE, height: SHADE, depth_or_array_layers: 1 };
    let mut i = Image::new_fill(size, TextureDimension::D2, &[255; 4], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_DST;
    i
}

pub struct CloudsPlugin;

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "clouds.wesl");
        app.add_plugins(ExtractComponentPlugin::<Overcast>::default());
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_resource::<SpecializedRenderPipelines<Pipes>>()
            .init_resource::<Maps>()
            .add_render_command::<Transparent3d, (SetItemPipeline, Lay)>()
            .add_systems(RenderStartup, pipelines)
            .add_systems(Render, (prepare.in_set(RenderSystems::PrepareResources), queue.in_set(RenderSystems::Queue), bind.in_set(RenderSystems::PrepareBindGroups)))
            .add_systems(Core3d, march.before(Core3dSystems::Prepass));
    }
}

// --- in the render world ------------------------------------------------------------

#[derive(Resource, Clone)]
pub struct Pipes {
    /// What the compute passes see, each with its own picture to fill.
    noise: BindGroupLayoutDescriptor,
    map: BindGroupLayoutDescriptor,
    shade: BindGroupLayoutDescriptor,
    lay: BindGroupLayoutDescriptor,
    around: Sampler,
    smooth: Sampler,
    billows: CachedComputePipelineId,
    wisps: CachedComputePipelineId,
    march: CachedComputePipelineId,
    shadow: CachedComputePipelineId,
    full: FullscreenShader,
    shader: Handle<Shader>,
}

fn pipelines(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>, full: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let shader: Handle<Shader> = load_embedded_asset!(assets.as_ref(), "clouds.wesl");
    let float = TextureSampleType::Float { filterable: true };
    let write = StorageTextureAccess::WriteOnly;
    let sky = || uniform_buffer_sized(false, Some(SkyUniform::min_size()));
    let noise = BindGroupLayoutDescriptor::new("clouds_noise", &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((6, texture_storage_3d(TextureFormat::Rgba8Unorm, write)),)));
    let map = BindGroupLayoutDescriptor::new(
        "clouds_map",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, sky()), (1, texture_3d(float)), (2, texture_3d(float)), (3, sampler(SamplerBindingType::Filtering)), (4, texture_storage_2d(TextureFormat::Rgba16Float, write)))),
    );
    let shade = BindGroupLayoutDescriptor::new(
        "clouds_shade",
        &BindGroupLayoutEntries::with_indices(ShaderStages::COMPUTE, ((0, sky()), (1, texture_3d(float)), (2, texture_3d(float)), (3, sampler(SamplerBindingType::Filtering)), (5, texture_storage_2d(TextureFormat::Rgba8Unorm, write)))),
    );
    let lay = BindGroupLayoutDescriptor::new(
        "clouds_lay",
        &BindGroupLayoutEntries::with_indices(ShaderStages::FRAGMENT, ((0, sky()), (7, uniform_buffer::<ViewUniform>(true)), (8, texture_2d(float)), (9, texture_2d(float)), (10, sampler(SamplerBindingType::Filtering)), (11, texture_cube(float)), (12, texture_2d(float)))),
    );
    let make = |entry: &'static str, layout: &BindGroupLayoutDescriptor| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("clouds_{entry}").into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(entry.into()),
            ..default()
        })
    };
    let (billows, wisps, march, shadow) = (make("make_billows", &noise), make("make_wisps", &noise), make("march", &map), make("shade", &shade));
    let linear = SamplerDescriptor { label: Some("clouds"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() };
    let r = AddressMode::Repeat;
    let around = device.create_sampler(&SamplerDescriptor { address_mode_u: r, address_mode_v: r, address_mode_w: r, ..linear });
    let smooth = device.create_sampler(&linear);
    commands.insert_resource(Pipes { noise, map, shade, lay, around, smooth, billows, wisps, march, shadow, full: full.clone(), shader });
}

impl SpecializedRenderPipeline for Pipes {
    /// And whether it is the far end of the sea instead of the clouds.
    type Key = (TextureFormat, u32, bool);

    fn specialize(&self, (format, samples, melt): Self::Key) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some(if melt { "sea_melt" } else { "clouds_lay" }.into()),
            layout: vec![self.lay.clone()],
            vertex: self.full.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                entry_point: Some(if melt { "melt" } else { "lay" }.into()),
                targets: vec![Some(ColorTargetState {
                    format,
                    // Their own light, and what gets through from behind.
                    blend: Some(BlendState { color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::SrcAlpha, operation: BlendOperation::Add }, alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add } }),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            // Behind everything: only where nothing was drawn at all.
            depth_stencil: Some(DepthStencilState { format: CORE_3D_DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(CompareFunction::GreaterEqual), stencil: default(), bias: default() }),
            multisample: MultisampleState { count: samples, ..default() },
            ..default()
        }
    }
}

/// The maps of the sky, and how far the next one is.
#[derive(Resource, Default)]
pub struct Maps {
    noise: Vec<TextureView>,
    noise_done: bool,
    size: u32,
    hour: usize,
    /// Older, newer, and the one in the making.
    maps: Vec<TextureView>,
    /// Where in the field each was looked at from.
    at: [Vec2; 3],
    /// First row not marched yet.
    row: u32,
    /// Pictures until the light of another hour is in place: hurry.
    hurry: bool,
    /// When the newer one was finished.
    since: f32,
    clock: f32,
    /// Rows the clock says are due, and what this picture does of them.
    owed: f32,
    rows: u32,
    share: f32,
    moved: Vec4,
    ready: bool,
    uniform: UniformBuffer<SkyUniform>,
}

impl Maps {
    /// Move on to the rows of this picture, and to the next map after the last of them.
    fn step(&mut self, hour: usize, size: u32, at: Vec2, clock: f32) {
        let passed = (clock - self.clock).clamp(0.0, 0.1);
        self.clock = clock;
        self.row += self.rows;
        self.rows = 0;
        if self.row >= size {
            // The oldest is done with and becomes the next one.
            let one = 1.min(self.maps.len());
            self.maps.rotate_left(one);
            self.at.rotate_left(1);
            self.since = clock;
            self.row = 0;
            if self.hurry {
                // The one before shows another hour, or nothing.
                self.since = clock - EVERY;
            }
            (self.hurry, self.ready) = (false, true);
        }
        if self.hour != hour || (!self.ready && !self.hurry) {
            (self.hour, self.hurry, self.row) = (hour, true, 0);
        }
        if self.row == 0 {
            self.at[2] = at;
        }
        // Whole groups of eight rows, and none in a picture that follows close on another.
        self.owed = if self.hurry { size as f32 / 16.0 } else { (self.owed + size as f32 * passed / EVERY).min(size as f32 / 16.0) };
        self.rows = if self.hurry { size.div_ceil(16).next_multiple_of(8) } else { self.owed as u32 / 8 * 8 };
        self.owed -= self.rows as f32;
        self.share = ((clock - self.since) / EVERY).clamp(0.0, 1.0);
        let (a, b) = (at - self.at[0], at - self.at[1]);
        self.moved = Vec4::new(a.x, a.y, b.x, b.y);
    }

    /// For rays: the two maps, how far to shift them, and what share the newer one has.
    pub fn shown(&self) -> Option<(&TextureView, &TextureView, Vec4, f32)> {
        self.ready.then(|| (&self.maps[0], &self.maps[1], self.moved, self.share))
    }
}

fn picture(device: &RenderDevice, name: &'static str, size: Extent3d, dimension: TextureDimension, format: TextureFormat) -> TextureView {
    let t = device.create_texture(&TextureDescriptor { label: Some(name), size, mip_level_count: 1, sample_count: 1, dimension, format, usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING, view_formats: &[] });
    t.create_view(&TextureViewDescriptor::default())
}

pub fn prepare(device: Res<RenderDevice>, queue: Res<RenderQueue>, cache: Res<PipelineCache>, pipes: Option<Res<Pipes>>, fg: Option<Res<crate::frame_gen::FgRender>>, mut m: ResMut<Maps>, views: Query<&Overcast, With<ExtractedCamera>>) {
    if fg.as_ref().is_some_and(|f| f.on && !f.even) {
        return;
    }
    let (Ok(o), Some(pipes)) = (views.single(), pipes) else { return };
    let m = &mut *m;
    if m.noise.is_empty() {
        m.noise = NOISE.iter().map(|n| picture(&device, "clouds_noise", Extent3d { width: *n, height: *n, depth_or_array_layers: *n }, TextureDimension::D3, TextureFormat::Rgba8Unorm)).collect();
    }
    if m.size != o.size {
        let size = Extent3d { width: o.size, height: o.size, depth_or_array_layers: 1 };
        m.maps = (0..3).map(|_| picture(&device, "clouds_map", size, TextureDimension::D2, TextureFormat::Rgba16Float)).collect();
        (m.size, m.row, m.rows, m.ready, m.hurry) = (o.size, 0, 0, false, false);
    }
    // Shaders are still being built in the first moments.
    if ![pipes.billows, pipes.wisps, pipes.march, pipes.shadow].iter().all(|p| cache.get_compute_pipeline(*p).is_some()) {
        m.rows = 0;
        return;
    }
    m.step(o.hour, o.size, o.at, o.clock);
    let a = &o.air;
    let middle = o.shade.as_ref().map_or(Vec2::ZERO, |s| s.1);
    m.uniform.set(SkyUniform {
        sun: a.sun_dir.extend(a.cover),
        sun_light: a.sun.extend(0.021),
        above: a.above.extend(DECK.0),
        below: a.below.extend(DECK.1),
        haze: a.haze.extend(17_000.0),
        from: m.at[2].extend(0.0).extend(0.0),
        moved: m.moved,
        work: Vec4::new(m.row as f32, o.size as f32, STEPS, m.share),
        right: o.across.0.extend(REACH),
        up: o.across.1.extend(a.shadow),
        middle: Vec4::new(middle.x, middle.y, a.gain, 0.0),
        moon: o.moon,
        stars: o.stars,
        edge: o.edge,
    });
    m.uniform.write_buffer(&device, &queue);
}

fn march(view: ViewQuery<&Overcast>, pipes: Option<Res<Pipes>>, cache: Res<PipelineCache>, images: Res<RenderAssets<GpuImage>>, mut maps: ResMut<Maps>, mut ctx: RenderContext) {
    let (o, m) = (view.into_inner(), &*maps);
    let Some(pipes) = pipes else { return };
    let pipe = |id| cache.get_compute_pipeline(id);
    let (Some(billows), Some(wisps), Some(march), Some(shadow), Some(sky)) = (pipe(pipes.billows), pipe(pipes.wisps), pipe(pipes.march), pipe(pipes.shadow), m.uniform.binding()) else { return };
    if m.rows == 0 {
        return;
    }
    let device = ctx.render_device().clone();
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();
    let mut pass = ctx.command_encoder().begin_compute_pass(&ComputePassDescriptor { label: Some("clouds"), timestamp_writes: None });
    let span = timing.map(|t| t.time_span(&mut pass, "clouds"));
    if !m.noise_done {
        for (k, p) in [billows, wisps].into_iter().enumerate() {
            let group = device.create_bind_group("clouds_noise", &cache.get_bind_group_layout(&pipes.noise), &BindGroupEntries::with_indices(((6, &m.noise[k]),)));
            pass.set_pipeline(p);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(NOISE[k] / 4, NOISE[k] / 4, NOISE[k] / 4);
        }
    }
    let group = device.create_bind_group("clouds_map", &cache.get_bind_group_layout(&pipes.map), &BindGroupEntries::with_indices(((0, sky.clone()), (1, &m.noise[0]), (2, &m.noise[1]), (3, &pipes.around), (4, &m.maps[2]))));
    pass.set_pipeline(march);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(m.size.div_ceil(8), m.rows / 8, 1);
    if let Some((image, _, number)) = &o.shade
        && let Some(image) = images.get(image)
    {
        let group = device.create_bind_group("clouds_shade", &cache.get_bind_group_layout(&pipes.shade), &BindGroupEntries::with_indices(((0, sky), (1, &m.noise[0]), (2, &m.noise[1]), (3, &pipes.around), (5, &image.texture_view))));
        pass.set_pipeline(shadow);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(SHADE / 8, SHADE / 8, 1);
        o.done.store(*number, Ordering::Relaxed);
    }
    if let Some(s) = span {
        s.end(&mut pass);
    }
    drop(pass);
    maps.noise_done = true;
}

#[derive(Resource)]
struct Bound(BindGroup);

#[allow(clippy::too_many_arguments)]
fn bind(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    pipes: Option<Res<Pipes>>,
    m: Res<Maps>,
    views: Res<ViewUniforms>,
    (images, none): (Res<RenderAssets<GpuImage>>, Res<bevy::render::texture::FallbackImage>),
    camera: Query<(&Overcast, Option<&AtmosphereTextures>)>,
) {
    let (Some(pipes), Some(view), Some(sky), Some((a, b, ..))) = (pipes, views.uniforms.binding(), m.uniform.binding(), m.shown()) else {
        commands.remove_resource::<Bound>();
        return;
    };
    let Ok((o, air)) = camera.single() else { return };
    let painted = images.get(&o.painted).map_or(&none.cube.texture_view, |i| &i.texture_view);
    let low = air.map_or(&none.d2.texture_view, |a| &a.sky_view_lut.default_view);
    let group = device.create_bind_group("clouds_lay", &cache.get_bind_group_layout(&pipes.lay), &BindGroupEntries::with_indices(((0, sky), (7, view), (8, a), (9, b), (10, &pipes.smooth), (11, painted), (12, low))));
    commands.insert_resource(Bound(group));
}

/// The sky is the furthest of all things one can see through.
fn queue(
    cache: Res<PipelineCache>,
    draws: Res<DrawFunctions<Transparent3d>>,
    pipes: Option<Res<Pipes>>,
    mut special: ResMut<SpecializedRenderPipelines<Pipes>>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    views: Query<(Entity, &MainEntity, &ExtractedView, &Msaa), With<Overcast>>,
) {
    let (Some(pipes), Some(draw)) = (pipes, draws.read().get_id::<(SetItemPipeline, Lay)>()) else { return };
    for (e, main, view, msaa) in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else { continue };
        // First the clouds, then the far end of the sea, and then all the rest.
        // Each under a name of its own, or the second would take the place of the first.
        for (melt, depth_bias, entity) in [(false, -1e9, (e, *main)), (true, -0.9e9, (e, MainEntity::from(Entity::PLACEHOLDER)))] {
            phase.add_transient(Transparent3d {
                pipeline: special.specialize(&cache, &pipes, (view.target_format, msaa.samples(), melt)),
                entity,
                draw_function: draw,
                distance: f32::NEG_INFINITY,
                batch_range: 0..1,
                extra_index: PhaseItemExtraIndex::None,
                indexed: false,
                sorting_info: TransparentSortingInfo3d::Sorted { mesh_center: Vec3::ZERO, depth_bias },
            });
        }
    }
}

struct Lay;

impl<P: PhaseItem> RenderCommand<P> for Lay {
    type Param = Option<SRes<Bound>>;
    type ViewQuery = Read<ViewUniformOffset>;
    type ItemQuery = ();

    fn render<'w>(_: &P, view: ROQueryItem<'w, '_, Self::ViewQuery>, _: Option<()>, bound: SystemParamItem<'w, '_, Self::Param>, pass: &mut TrackedRenderPass<'w>) -> RenderCommandResult {
        let Some(bound) = bound else { return RenderCommandResult::Skip };
        pass.set_bind_group(0, &bound.into_inner().0, &[view.offset]);
        pass.draw(0..3, 0..1);
        RenderCommandResult::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without a card: only the bookkeeping, with numbers in place of pictures.
    fn run(m: &mut Maps, hour: usize, size: u32, from: f32, seconds: f32) -> Vec<(u32, u32)> {
        (0..(seconds * 60.0) as u32)
            .map(|k| {
                let t = from + k as f32 / 60.0;
                m.step(hour, size, WIND * -t, t);
                (m.row, m.rows)
            })
            .collect()
    }

    #[test]
    fn every_row_of_the_sky_is_marched_once_a_round() {
        let mut m = Maps::default();
        let done = run(&mut m, 0, 1536, 0.0, 12.0);
        // Each picture goes on where the last one stopped, or starts at the top.
        for w in done.windows(2) {
            let (row, rows) = w[0];
            assert!(w[1].0 == row + rows || (w[1].0 == 0 && row + rows >= 1536), "{w:?}");
        }
        assert!(m.ready && done.iter().filter(|d| d.0 == 0).count() >= 3);
        // Nobody notices the work: a thirtieth of the map a picture, once it is there.
        assert!(done[30..].iter().all(|d| d.1 <= 1536 / 30));
    }

    /// A map that is done before the last one has faded in would make the sky jump.
    #[test]
    fn a_map_is_done_when_the_last_one_has_faded_in() {
        for fps in [30.0, 60.0, 150.0, 400.0] {
            let mut m = Maps::default();
            let (mut before, mut worked, mut turns) = (1.0, 0, 0);
            for k in 0..(20.0 * fps) as u32 {
                let t = k as f32 / fps;
                let row = m.row;
                m.step(0, 1536, Vec2::ZERO, t);
                if t > 4.0 {
                    worked += m.rows;
                    if m.row < row {
                        turns += 1;
                        assert!(before > 0.97, "{fps} pictures a second: the sky jumps at {before}");
                    }
                }
                before = m.share;
            }
            // And as much work a second however many pictures there are.
            assert!(turns >= 4 && (7700..8800).contains(&worked), "{fps}: {turns} turns, {worked} rows in 16 s");
        }
    }

    #[test]
    fn another_hour_is_there_within_a_blink() {
        let mut m = Maps::default();
        run(&mut m, 0, 1024, 0.0, 6.0);
        m.step(1, 1024, Vec2::ZERO, 6.0);
        assert!(m.hurry && m.row == 0);
        let n = (1..60).find(|k| {
            m.step(1, 1024, Vec2::ZERO, 6.0 + *k as f32 / 60.0);
            !m.hurry
        });
        assert!(n.is_some_and(|n| n <= 17), "{n:?} pictures");
        // And nothing of the hour before shines through.
        assert_eq!(m.share, 1.0);
    }

    #[test]
    fn shadows_lie_where_the_light_throws_them() {
        let t = Transform::IDENTITY.looking_to(-Vec3::new(0.3, 0.6, -0.5).normalize(), Vec3::Y);
        let middle = Vec3::new(120.0, 0.0, -40.0);
        let o = Overcast {
            painted: default(),
            edge: Vec4::ZERO,
            air: Skies::blank().air(),
            moon: Vec4::ZERO,
            stars: Vec4::ZERO,
            hour: 0,
            size: 8,
            at: Vec2::ZERO,
            clock: 0.0,
            across: (*t.right(), *t.up()),
            shade: None,
            shadow: (Handle::default(), middle),
            done: default(),
        };
        // The way the engine reads the picture on a light, and the way rays do.
        let light = Mat4::from_scale_rotation_translation(Vec3::splat(REACH), t.rotation, middle).inverse();
        for p in [Vec3::ZERO, Vec3::new(500.0, 80.0, -300.0), Vec3::new(-700.0, 3.0, 650.0)] {
            let l = light.transform_point3(p);
            let engine = Vec2::new(l.x * -0.5 + 0.5, l.y * 0.5 + 0.5);
            let ours = o.shadow_axes().map(|a| p.dot(a.xyz()) + a.w);
            assert!(engine.distance(Vec2::from(ours)) < 1e-4, "{engine} {ours:?}");
        }
    }
}
