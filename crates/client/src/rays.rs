//! Ray traced lighting: the scene rays run into, and the passes that send them.
//!
//! `bevy_solari` keeps the acceleration structures and hands materials to the shader.
//! It takes plain materials and one vertex layout only, so the city has a second set of
//! meshes for it, made when the mode is first switched on. The passes and the clean-up
//! of their noise are ours; see `rays.wesl`.

use crate::args::Args;
use crate::city_view::{CityMaterials, CityPart, CityRes, FacadeMaterial, Look, ray_batches};
use crate::player::MainCamera;
use crate::settings::{Lighting, Settings};
use crate::sky::Skies;
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::camera::CameraMainTextureUsages;
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::prepass::{PreviousViewData, PreviousViewUniformOffset, PreviousViewUniforms, ViewPrepassTextures};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::deferred::{SkipDeferredLighting, deferred_lighting};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, texture_cube, texture_depth_2d, texture_storage_2d, uniform_buffer, uniform_buffer_sized};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_component::SyncComponent;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems, init_gpu_resource};
use bevy::shader::ShaderDefVal;
use bevy::solari::prelude::{RaytracingMesh3d, SolariPlugins};
use bevy::solari::scene::{RaytracingSceneBindings, RaytracingScenePlugin};

/// Whether this graphics card can trace rays at all.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Able(pub bool);

/// The lighting in effect: what the settings ask for, if the card can do it.
pub fn lighting(settings: &Settings, args: &Args, able: Able) -> Lighting {
    let want = args.lighting.unwrap_or(settings.graphics.lighting);
    if able.0 { want } else { Lighting::Standard }
}

/// What the shader is told about a frame.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct RaysUniform {
    pub sun: Vec4,
    pub sun_light: Vec4,
    pub sky: Vec4,
    pub ambient: Vec4,
    pub haze: Vec4,
    pub quality: Vec4,
    pub flash_at: [Vec4; 4],
    pub flash: [Vec4; 4],
}

/// On the camera while rays do the lighting.
#[derive(Component, Clone)]
pub struct Traced {
    pub uniform: RaysUniform,
    pub sky_seen: Handle<Image>,
    pub sky_light: Handle<Image>,
}

impl SyncComponent<RenderApp> for Traced {
    type Target = (Self, Canvas, SkipDeferredLighting);
}

impl ExtractComponent<RenderApp> for Traced {
    type QueryData = &'static Self;
    type QueryFilter = ();
    type Out = (Self, SkipDeferredLighting);

    fn extract_component(t: &Self) -> Option<Self::Out> {
        Some((t.clone(), SkipDeferredLighting))
    }
}

pub struct RaysPlugin;

impl Plugin for RaysPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "rays.wesl");
        app.init_resource::<Able>()
            .init_resource::<Scene>()
            .add_plugins((RaytracingScenePlugin, ExtractComponentPlugin::<Traced>::default()))
            .add_systems(PostUpdate, (furnish, follow).chain().after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    }

    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        let able = render.world().get_resource::<RenderDevice>().is_some_and(|d| d.features().contains(SolariPlugins::required_wgpu_features()));
        if able {
            render
                .init_resource::<RaysBuffer>()
                .add_systems(RenderStartup, pipelines.after(init_gpu_resource::<RaytracingSceneBindings>))
                .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
                .add_systems(Core3d, light.after(deferred_lighting).before(main_opaque_pass_3d).in_set(Core3dSystems::MainPass));
        }
        app.insert_resource(Able(able));
    }
}

// --- the scene ----------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct Scene {
    /// The materials of the city for rays, by look and tint.
    city: Vec<(Look, Vec3, Handle<StandardMaterial>)>,
    /// Meshes of moving things, converted; nothing where that cannot be done.
    meshes: HashMap<AssetId<Mesh>, Option<(Handle<Mesh>, Vec3)>>,
    tinted: HashMap<(AssetId<StandardMaterial>, AssetId<Mesh>), Handle<StandardMaterial>>,
    /// How many of those there may be before the next look for ones nobody needs.
    kept: usize,
}

/// A piece of the city that only rays see.
#[derive(Component)]
pub struct ForRays;

/// Never met by rays: hands, holograms, things that are only light.
#[derive(Component)]
pub struct NotForRays;

/// Met by rays even while the eyes do not see it: one's own head and arms.
#[derive(Component)]
pub struct AlwaysForRays;

/// Stand-in for a moving thing, which may itself be drawn with another layout.
#[derive(Component)]
pub struct Double(Entity);

/// Bring the city into the scene when rays are wanted, and clear it out after.
pub(crate) fn furnish(
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    camera: Query<(), (With<MainCamera>, With<Traced>)>,
    there: Query<Entity, Or<(With<ForRays>, With<Double>)>>,
    city: Res<CityRes>,
    mats: Res<CityMaterials>,
    skies: Res<Skies>,
    quality: Res<crate::graphics::Quality>,
    facades: Res<Assets<FacadeMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let wanted = !camera.is_empty();
    if !wanted || (city.is_changed() && !scene.city.is_empty()) {
        if !scene.city.is_empty() {
            there.iter().for_each(|e| commands.entity(e).despawn());
            *scene = Scene::default();
        }
        if !wanted {
            return;
        }
    }
    let of = |look: Look, tint: Vec3, plain: &Assets<StandardMaterial>| {
        let mut m = if let Some(h) = mats.facades.get(&look) { facades.get(h)?.base.clone() } else { plain.get(mats.plain.get(&look)?)?.clone() };
        let c = m.base_color.to_linear();
        m.base_color = Color::linear_rgb(c.red * tint.x, c.green * tint.y, c.blue * tint.z);
        Some(m)
    };
    if scene.city.is_empty() {
        let began = std::time::Instant::now();
        let batches = ray_batches(&city.city);
        let n = batches.len();
        for ((look, tint), mesh) in batches {
            let Some(m) = of(look, tint, &plain) else { continue };
            let known = scene.city.iter().find(|c| c.0 == look && c.1 == tint).map(|c| c.2.clone());
            let handle = known.unwrap_or_else(|| {
                let h = plain.add(m);
                scene.city.push((look, tint, h.clone()));
                h
            });
            commands.spawn((ForRays, RaytracingMesh3d(meshes.add(mesh)), MeshMaterial3d(handle), Transform::IDENTITY));
        }
        info!("{n} meshes for rays in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    } else if skies.is_changed() || quality.is_changed() {
        // Lamps come on, textures change size.
        for (look, tint, h) in &scene.city {
            if let Some(m) = of(*look, *tint, &plain) {
                let _ = plain.insert(h, m);
            }
        }
    }
}

/// The one layout rays can read, and the mean of whatever colours were painted on.
fn convert(m: &Mesh) -> Option<(Mesh, Vec3)> {
    let VertexAttributeValues::Float32x3(pos) = m.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else { return None };
    let VertexAttributeValues::Float32x3(nor) = m.try_attribute(Mesh::ATTRIBUTE_NORMAL).ok()? else { return None };
    if m.primitive_topology() != PrimitiveTopology::TriangleList || pos.is_empty() {
        return None;
    }
    let tint = match m.try_attribute(Mesh::ATTRIBUTE_COLOR) {
        Ok(VertexAttributeValues::Float32x4(c)) => c.iter().map(|c| Vec3::new(c[0], c[1], c[2])).sum::<Vec3>() / c.len() as f32,
        _ => Vec3::ONE,
    };
    let idx: Vec<u32> = match m.try_indices().ok() {
        Some(i) => i.iter().map(|i| i as u32).collect(),
        None => (0..pos.len() as u32).collect(),
    };
    let tan = nor.iter().map(|n| Vec3::from(*n).any_orthonormal_vector().extend(1.0).to_array()).collect::<Vec<_>>();
    let out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; pos.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tan)
        .with_inserted_indices(Indices::U32(idx));
    Some((out, tint))
}

/// Give everything that moves a double for rays, and keep it in step.
#[allow(clippy::type_complexity)]
pub(crate) fn follow(
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    things: Query<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &GlobalTransform, &InheritedVisibility, Has<AlwaysForRays>), (Without<CityPart>, Without<NotForRays>)>,
    mut doubles: Query<(Entity, &Double, &mut Transform, &mut GlobalTransform), Without<Mesh3d>>,
    mut has: Local<HashMap<Entity, Entity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    if scene.city.is_empty() {
        has.clear();
        return;
    }
    // What was made for a mesh or a paint that is gone goes too.
    if scene.meshes.len() + scene.tinted.len() > scene.kept {
        scene.meshes.retain(|id, _| meshes.contains(*id));
        scene.tinted.retain(|(mat, mesh), _| mats.contains(*mat) && meshes.contains(*mesh));
        scene.kept = scene.meshes.len() + scene.tinted.len() + 64;
    }
    for (e, d, mut t, mut g) in &mut doubles {
        match things.get(d.0) {
            Ok((_, _, _, at, seen, always)) if seen.get() || always => {
                if *g != *at {
                    (*t, *g) = (at.compute_transform(), *at);
                }
            }
            _ => {
                has.remove(&d.0);
                commands.entity(e).despawn();
            }
        }
    }
    let scene = &mut *scene;
    for (e, mesh, mat, at, seen, always) in &things {
        if !(seen.get() || always) || has.contains_key(&e) {
            continue;
        }
        let Some(m) = mats.get(&mat.0) else { continue };
        if m.alpha_mode != AlphaMode::Opaque || m.unlit {
            continue;
        }
        if !scene.meshes.contains_key(&mesh.id()) {
            // Not loaded yet is not the same as cannot be used.
            let Some(source) = meshes.get(&mesh.0) else { continue };
            let made = convert(source).map(|(m, tint)| (meshes.add(m), tint));
            scene.meshes.insert(mesh.id(), made);
        }
        let Some((shape, tint)) = scene.meshes[&mesh.id()].clone() else { continue };
        let material = if tint.abs_diff_eq(Vec3::ONE, 0.02) {
            mat.0.clone()
        } else {
            scene
                .tinted
                .entry((mat.id(), mesh.id()))
                .or_insert_with(|| {
                    let mut m = mats.get(&mat.0).cloned().unwrap_or_default();
                    let c = m.base_color.to_linear();
                    m.base_color = Color::linear_rgb(c.red * tint.x, c.green * tint.y, c.blue * tint.z);
                    mats.add(m)
                })
                .clone()
        };
        let d = commands.spawn((Double(e), RaytracingMesh3d(shape), MeshMaterial3d(material), at.compute_transform(), *at)).id();
        has.insert(e, d);
    }
}

/// Switch the camera between lamps of the old kind and rays.
pub fn switch(
    mut commands: Commands,
    camera: Query<(Entity, Has<Traced>), With<MainCamera>>,
    settings: Res<Settings>,
    args: Res<Args>,
    able: Res<Able>,
    flashes: Query<(&GlobalTransform, &PointLight)>,
    mut traced: Query<&mut Traced>,
    skies: Res<Skies>,
    mut frame: Local<u32>,
) {
    let mode = lighting(&settings, &args, *able);
    for (e, has) in &camera {
        if mode == Lighting::Standard {
            if has {
                commands.entity(e).remove::<(Traced, CameraMainTextureUsages)>();
            }
            continue;
        }
        let Some((mut u, seen, light)) = skies.for_rays() else { continue };
        *frame = frame.wrapping_add(1);
        u.sky.w = (*frame % 4096) as f32;
        let full = mode == Lighting::PathTraced;
        u.ambient.w = if full { 3.0 } else { 1.0 };
        u.quality = if full { Vec4::new(2.0, 64.0, 0.0, 0.62) } else { Vec4::new(1.0, 40.0, 0.0, 0.60) };
        for (k, (at, l)) in flashes.iter().take(4).enumerate() {
            u.flash_at[k] = at.translation().extend(l.range);
            // Lumens into all directions.
            u.flash[k] = (l.color.to_linear().to_vec3() * l.intensity / (4.0 * std::f32::consts::PI) * u.sun_light.w).extend(0.0);
        }
        let now = Traced { uniform: u, sky_seen: seen, sky_light: light };
        if let Ok(mut t) = traced.get_mut(e) {
            *t = now;
        } else {
            commands.entity(e).insert((now, CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)));
        }
    }
}

// --- the passes ---------------------------------------------------------------------

#[derive(Resource, Default)]
struct RaysBuffer(UniformBuffer<RaysUniform>);

const PASSES: [&str; 6] = ["scatter", "gather", "settle", "mirror", "steady", "compose"];
const LABELS: [&str; 9] = ["rays/scatter", "rays/gather", "rays/mirror", "rays/steady", "rays/compose", "rays/settle", "rays/settle", "rays/settle", "rays/settle"];
/// Texels between the samples of each smoothing round.
const STRIDES: [u32; 4] = [1, 2, 4, 8];

#[derive(Resource)]
struct RaysPipelines {
    common: BindGroupLayoutDescriptor,
    each: BindGroupLayoutDescriptor,
    sampler: Sampler,
    /// By pass; smoothing has one for every stride.
    ids: Vec<CachedComputePipelineId>,
}

fn pipelines(mut commands: Commands, cache: Res<PipelineCache>, device: Res<RenderDevice>, scene: Option<Res<RaytracingSceneBindings>>, assets: Res<AssetServer>) {
    let Some(scene) = scene else { return };
    let common = BindGroupLayoutDescriptor::new(
        "rays_common",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_2d(TextureSampleType::Uint),
                texture_depth_2d(),
                texture_2d(TextureSampleType::Float { filterable: true }),
                uniform_buffer::<ViewUniform>(true),
                uniform_buffer::<PreviousViewData>(true),
                uniform_buffer_sized(false, Some(RaysUniform::min_size())),
                texture_cube(TextureSampleType::Float { filterable: true }),
                texture_cube(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let read = || texture_2d(TextureSampleType::Float { filterable: true });
    let write = || texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let each = BindGroupLayoutDescriptor::new("rays_each", &BindGroupLayoutEntries::sequential(ShaderStages::COMPUTE, (read(), read(), read(), read(), write(), write())));
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "rays.wesl");
    let queue = |entry: &'static str, stride: u32| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(format!("rays_{entry}_{stride}").into()),
            layout: vec![scene.bind_group_layout.clone(), common.clone(), each.clone()],
            shader: shader.clone(),
            shader_defs: vec![ShaderDefVal::UInt("STRIDE".into(), stride)],
            entry_point: Some(entry.into()),
            ..default()
        })
    };
    let ids = PASSES.iter().filter(|p| **p != "settle").map(|p| queue(p, 1)).chain(STRIDES.iter().map(|s| queue("settle", *s))).collect();
    let sampler = device.create_sampler(&SamplerDescriptor { label: Some("rays"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..default() });
    commands.insert_resource(RaysPipelines { common, each, sampler, ids });
}

/// Pictures the passes hand to each other, and to the next frame.
#[derive(Component)]
pub struct Canvas {
    size: UVec2,
    /// New light, gathered light twice, its two smoothing stages, the guide twice.
    scattered: TextureView,
    gathered: [TextureView; 2],
    settled: [TextureView; 2],
    guide: [TextureView; 2],
    /// What is mirrored: new, and steadied twice; sun and flashes.
    mirrored: TextureView,
    steadied: [TextureView; 2],
    direct: TextureView,
    nothing: TextureView,
    unused: [TextureView; 2],
    odd: bool,
}

fn prepare(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut buffer: ResMut<RaysBuffer>, mut views: Query<(Entity, &Traced, &ExtractedCamera, Option<&mut Canvas>)>) {
    for (e, traced, camera, canvas) in &mut views {
        let Some(size) = camera.physical_viewport_size else { continue };
        buffer.0.set(traced.uniform);
        buffer.0.write_buffer(&device, &queue);
        if let Some(mut c) = canvas
            && c.size == size
        {
            c.odd = !c.odd;
            continue;
        }
        let make = |name: &'static str, s: UVec2| {
            let t = device.create_texture(&TextureDescriptor {
                label: Some(name),
                size: Extent3d { width: s.x.max(1), height: s.y.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba16Float,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            });
            t.create_view(&TextureViewDescriptor::default())
        };
        let half = size.map(|v| v.div_ceil(2));
        commands.entity(e).insert(Canvas {
            size,
            scattered: make("rays_scattered", half),
            gathered: [make("rays_gathered_a", half), make("rays_gathered_b", half)],
            settled: [make("rays_settled_a", half), make("rays_settled_b", half)],
            guide: [make("rays_guide_a", half), make("rays_guide_b", half)],
            mirrored: make("rays_mirrored", size),
            steadied: [make("rays_steadied_a", size), make("rays_steadied_b", size)],
            direct: make("rays_direct", size),
            nothing: make("rays_nothing", UVec2::ONE),
            unused: [make("rays_unused_a", UVec2::ONE), make("rays_unused_b", UVec2::ONE)],
            odd: false,
        });
    }
}

fn light(
    view: ViewQuery<(&Traced, &Canvas, &ViewTarget, &ViewPrepassTextures, &ViewUniformOffset, &PreviousViewUniformOffset)>,
    pipes: Option<Res<RaysPipelines>>,
    cache: Res<PipelineCache>,
    scene: Res<RaytracingSceneBindings>,
    (views, previous, buffer): (Res<ViewUniforms>, Res<PreviousViewUniforms>, Res<RaysBuffer>),
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (traced, c, target, prepass, at, before) = view.into_inner();
    let color = target.get_unsampled_color_attachment();
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();
    let encoder = ctx.command_encoder();
    if matches!(color.ops.load, LoadOp::Clear(_)) {
        // First to draw this frame.
        encoder.begin_render_pass(&RenderPassDescriptor { label: Some("rays_clear"), color_attachments: &[Some(color.clone())], ..default() });
    }
    let (Some(pipes), Some(world), Some(gbuffer), Some(depth), Some(motion)) = (pipes, &scene.bind_group, prepass.deferred_view(), prepass.depth_only_view(), prepass.motion_vectors_view()) else { return };
    let (Some(views), Some(previous), Some(rays)) = (views.uniforms.binding(), previous.uniforms.binding(), buffer.0.binding()) else { return };
    let (Some(seen), Some(sky)) = (images.get(&traced.sky_seen), images.get(&traced.sky_light)) else { return };
    let Some(ready) = pipes.ids.iter().map(|id| cache.get_compute_pipeline(*id)).collect::<Option<Vec<_>>>() else { return };
    let common = device.create_bind_group(
        "rays_common",
        &cache.get_bind_group_layout(&pipes.common),
        &BindGroupEntries::sequential((gbuffer, depth, motion, views, previous, rays, &seen.texture_view, &sky.texture_view, &pipes.sampler)),
    );
    let layout = cache.get_bind_group_layout(&pipes.each);
    let group = |read: [&TextureView; 4], write: [&TextureView; 2]| device.create_bind_group("rays_each", &layout, &BindGroupEntries::sequential((read[0], read[1], read[2], read[3], write[0], write[1])));
    let (now, last) = (c.odd as usize, !c.odd as usize);
    let (no, u) = (&c.nothing, &c.unused);
    let half = c.size.map(|v| v.div_ceil(2));
    let mut steps = vec![
        (0, group([&c.gathered[last], &c.guide[last], no, no], [&c.scattered, &c.guide[now]]), half),
        (1, group([&c.scattered, &c.guide[now], &c.gathered[last], &c.guide[last]], [&c.gathered[now], &u[1]]), half),
    ];
    let mut from = &c.gathered[now];
    for k in 0..STRIDES.len() {
        let to = &c.settled[k % 2];
        steps.push((5 + k, group([from, &c.guide[now], no, no], [to, &u[1]]), half));
        from = to;
    }
    steps.push((2, group([&c.gathered[last], &c.guide[last], no, no], [&c.mirrored, &c.direct]), c.size));
    steps.push((3, group([&c.mirrored, &c.steadied[last], &c.guide[last], &c.direct], [&c.steadied[now], &u[1]]), c.size));
    steps.push((4, group([from, &c.guide[now], &c.steadied[now], &c.direct], [target.main_texture_view(), &u[1]]), c.size));

    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("rays"), timestamp_writes: None });
    pass.set_bind_group(0, world, &[]);
    pass.set_bind_group(1, &common, &[at.offset, before.offset]);
    for (id, group, size) in &steps {
        let span = timing.map(|t| t.time_span(&mut pass, LABELS[*id]));
        pass.set_pipeline(ready[*id]);
        pass.set_bind_group(2, group, &[]);
        pass.dispatch_workgroups(size.x.div_ceil(8), size.y.div_ceil(8), 1);
        if let Some(s) = span {
            s.end(&mut pass);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshes_come_out_in_the_layout_rays_need() {
        let m = Mesh::from(Cuboid::from_length(1.0));
        let n = m.count_vertices();
        let (out, tint) = convert(&m).unwrap();
        assert_eq!((out.count_vertices(), tint), (n, Vec3::ONE));
        let ids: Vec<_> = out.attributes().map(|a| a.0.id).collect();
        assert_eq!(ids, [Mesh::ATTRIBUTE_POSITION.id, Mesh::ATTRIBUTE_NORMAL.id, Mesh::ATTRIBUTE_UV_0.id, Mesh::ATTRIBUTE_TANGENT.id]);
        assert!(matches!(out.indices(), Some(Indices::U32(_))) && out.enable_raytracing);
        // Painted vertices become one colour.
        let painted = m.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, (0..n).map(|i| if i % 2 == 0 { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] }).collect::<Vec<_>>());
        assert!(convert(&painted).unwrap().1.abs_diff_eq(Vec3::new(0.5, 0.0, 0.5), 0.01));
        // Lines cannot be hit.
        assert!(convert(&Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())).is_none());
    }

    #[test]
    fn a_card_without_rays_keeps_the_standard_lighting() {
        let mut s = Settings::default();
        for want in Lighting::ALL {
            s.graphics.lighting = want;
            assert_eq!(lighting(&s, &Args::default(), Able(false)), Lighting::Standard);
            assert_eq!(lighting(&s, &Args::default(), Able(true)), want);
        }
    }
}
