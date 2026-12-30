//! Ray traced lighting: the scene rays run into, and the passes that send them.
//!
//! `bevy_solari` keeps the acceleration structures and hands materials to the shader.
//! It takes plain materials and one vertex layout only, so the city has a second set of
//! meshes for it, made when the mode is first switched on. The passes and the clean-up
//! of their noise are ours; see `rays.wesl`.

use crate::args::Args;
use crate::city_view::{CityMaterials, CityPart, CityRes, FacadeMaterial, Look, furniture, lamp_glow, look_of, neon_color, ray_batches};
use crate::clouds::{Maps, Overcast};
use crate::player::MainCamera;
use crate::settings::{Lighting, Settings};
use crate::sky::{Skies, Stamp};
use crate::upscale::{Lens, Scale};
use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::camera::CameraMainTextureUsages;
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::prepass::{PreviousViewData, PreviousViewUniformOffset, PreviousViewUniforms, ViewPrepassTextures};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::Bluenoise;
use bevy::pbr::deferred::{SkipDeferredLighting, deferred_lighting};
use bevy::platform::collections::HashMap;
use bevy::curve::cubic_splines::LinearSpline;
use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureCompensationCurve, AutoExposurePlugin};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, storage_buffer_sized, texture_2d, texture_2d_array, texture_cube, texture_depth_2d, texture_storage_2d, uniform_buffer, uniform_buffer_sized};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::sync_component::SyncComponent;
use bevy::render::texture::GpuImage;
use bevy::render::view::{ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems, init_gpu_resource};
use bevy::shader::ShaderDefVal;
use bevy::solari::prelude::{RaytracingMesh3d, SolariPlugins};
use bevy::solari::scene::{RaytracingSceneBindings, RaytracingScenePlugin};
use shared::world::{Part, Surface};

/// Whether this graphics card can trace rays at all.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Able(pub bool);

/// The lighting in effect: what the settings ask for, if the card can do it.
pub fn lighting(settings: &Settings, args: &Args, able: Able) -> Lighting {
    let want = args.lighting.unwrap_or(settings.graphics.lighting);
    if able.0 { want } else { Lighting::Standard }
}

/// A tube is brighter than any screen can show it. This much of that goes into what it
/// throws on the street.
const GLOW: f32 = 2.5;
/// Colour of the street lamps' light.
const LAMP: Vec3 = Vec3::new(1.0, 0.64, 0.32);

/// Neon strips a frame knows of.
const NEON: usize = 64;

/// One strip of the city's neon: middle, half its length as a vector, breadth, colour.
struct Strip {
    at: Vec3,
    along: Vec3,
    broad: f32,
    color: Vec3,
    kind: Glow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Glow {
    Sign,
    /// A street lamp: far brighter than a sign, and only after dark.
    Street,
    /// A panel on a ceiling, at any hour, and of use to nobody outside that house.
    Ceiling(usize),
}

/// Lamps that go about, of the nearest cars: middle, half the length as a vector, breadth,
/// and light.
#[derive(Resource, Default)]
pub struct Moving(pub Vec<(Vec3, Vec3, f32, Vec3)>);

/// Every strip there is, found once for a city, plus smoothing state so walking slowly
/// never pops lights in/out or snaps indoor/outdoor brightness across a doorway.
#[derive(Resource)]
pub struct Strips {
    all: Vec<Strip>,
    weights: std::collections::HashMap<usize, f32>,
    home_blend: f32,
}

impl Default for Strips {
    fn default() -> Self {
        Self { all: Vec::new(), weights: std::collections::HashMap::new(), home_blend: 0.0 }
    }
}

impl Strips {
    fn of(city: &shared::city::City) -> Self {
        let lamps = if city.is_lava_map { Vec::new() } else { furniture() };
        Self {
            all: city
                .solids
                .iter()
                .map(|s| (s, false))
                .chain(lamps.iter().map(|s| (s, true)))
                .filter_map(|(s, lamp)| {
                    let kind = match s.part {
                        _ if lamp => Glow::Street,
                        Part::Shell(k) | Part::Inside(k) if s.surface == Surface::Lamp => Glow::Ceiling(k as usize),
                        _ => Glow::Sign,
                    };
                    let c = if let Glow::Ceiling(_) = kind { lamp_glow(if s.tint < 0.5 { Look::LampWarm } else { Look::LampCool })? } else { neon_color(look_of(s.surface)?)? };
                    let (x, y, z) = (s.half.x, s.half.y, s.half.z);
                    let (along, broad) = if x >= y && x >= z { (Vec3::X * x, y.max(z)) } else if y >= z { (Vec3::Y * y, x.max(z)) } else { (Vec3::Z * z, x.max(y)) };
                    Some(Strip { at: s.center, along: s.rot * along, broad: broad * 2.0, color: if lamp { LAMP } else { Vec3::new(c.red, c.green, c.blue) }, kind })
                })
                .collect(),
            weights: std::collections::HashMap::new(),
            home_blend: 0.0,
        }
    }

    /// Fill in the ones that matter most from here, with smooth 15 m distance fade,
    /// 12 m selection hysteresis, smooth per-strip gain ramping, deterministic index order,
    /// and smoothed indoor/outdoor gain blending so walking slowly produces zero flicker.
    /// `home` is the house one is in; with `ceilings` only lamps of houses count.
    #[allow(clippy::too_many_arguments)]
    fn nearest(&mut self, from: Vec3, [sign_gain, lamps]: [f32; 2], home: Option<usize>, ceilings: bool, moving: &Moving, dt: f32, u: &mut RaysUniform) {
        let dt = dt.clamp(1.0 / 240.0, 0.1);
        let target_home = if home.is_some() { 1.0 } else { 0.0 };
        self.home_blend += (target_home - self.home_blend) * (dt * 1.2).min(1.0);
        let hb = self.home_blend;
        let gain = |s: &Strip| match s.kind {
            Glow::Ceiling(_) => PANEL_LIGHT,
            _ if ceilings => 0.0,
            Glow::Street => lamps,
            Glow::Sign => sign_gain,
        };
        // Smooth indoor/outdoor multiplier transition avoids 10x single-frame pop at doorways.
        let use_ = |s: &Strip| match (s.kind, home) {
            (Glow::Ceiling(k), Some(h)) if k == h => {
                let indoor = if (-0.5..6.4).contains(&(s.at.y - from.y)) { 1.0 } else { 0.10 };
                0.5 + (indoor - 0.5) * hb
            }
            (Glow::Ceiling(_), Some(_)) => 0.5 + (0.04 - 0.5) * hb,
            (Glow::Ceiling(_), None) => 0.5,
            (_, _) => 1.0 - 0.9 * hb,
        };
        let smooth_fade = |far: f32| {
            let t = ((90.0 - far) / 15.0).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mut best: Vec<(f32, f32, usize, &Strip)> = self
            .all
            .iter()
            .enumerate()
            .filter_map(|(idx, s)| {
                let g = gain(s);
                if g <= 0.0 {
                    return None;
                }
                let along = s.along.length().max(0.01);
                let k = ((from - s.at).dot(s.along) / (along * along)).clamp(-1.0, 1.0);
                let far = from.distance(s.at + s.along * k);
                let prev = self.weights.get(&idx).copied().unwrap_or(0.0);
                let cut = if prev > 0.01 { 102.0 } else { 90.0 };
                if far >= cut {
                    return None;
                }
                // 12 m hysteresis bonus for strips that were already active last frame.
                let eff_far = (far - if prev > 0.01 { 12.0 } else { 0.0 }).max(0.5);
                let score = along * s.broad * g * use_(s) / (eff_far * eff_far + 4.0);
                Some((score, far, idx, s))
            })
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
        let cars = if ceilings { 0 } else { moving.0.len().min(NEON / 4) };
        let cap = NEON - cars;
        let cutoff_score = if best.len() > cap { best[cap].0 } else { 0.0 };
        if best.len() > cap {
            best.truncate(cap);
        }
        let chosen: std::collections::HashSet<usize> = best.iter().map(|b| b.2).collect();
        let ramp = dt * 3.0;
        for &(_, _, idx, _) in &best {
            let w = self.weights.entry(idx).or_insert(0.0);
            *w = (*w + ramp).min(1.0);
        }
        self.weights.retain(|idx, w| {
            if !chosen.contains(idx) {
                *w = (*w - ramp).max(0.0);
            }
            *w > 0.005
        });
        // Deterministic ordering by stable strip index prevents reservoir scrambling while walking.
        best.sort_by_key(|b| b.2);
        // Those of cars first, few as they are.
        for (k, (at, along, broad, light)) in moving.0[..cars].iter().enumerate() {
            u.neon_at[k] = at.extend(*broad);
            u.neon_along[k] = along.extend(0.0);
            u.neon[k] = light.extend(0.0);
        }
        for (k, &(score, far, idx, s)) in best.iter().enumerate() {
            let slot = k + cars;
            let rank_fade = if cutoff_score > 0.0 {
                let t = ((score - cutoff_score) / (cutoff_score * 0.45 + 1e-5)).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            } else {
                1.0
            };
            let fade = smooth_fade(far) * rank_fade * self.weights.get(&idx).copied().unwrap_or(1.0) * use_(s);
            u.neon_at[slot] = s.at.extend(s.broad);
            u.neon_along[slot] = s.along.extend(0.0);
            u.neon[slot] = (s.color * gain(s) * fade).extend(0.0);
        }
        u.more.y = (best.len() + cars) as f32;
    }
}

/// What the shader is told about a frame.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct RaysUniform {
    pub sun: Vec4,
    pub sun_light: Vec4,
    pub sky: Vec4,
    pub ambient: Vec4,
    pub haze: Vec4,
    pub quality: Vec4,
    pub more: Vec4,
    /// Clouds, filled in where the maps of them are; see `rays.wesl`.
    pub clouds: Vec4,
    pub clouds_more: Vec4,
    pub shade_x: Vec4,
    pub shade_y: Vec4,
    /// Strips of neon close by: middle and breadth; half their length along the way they
    /// run; and their light. `more.y` says how many.
    pub neon_at: [Vec4; NEON],
    pub neon_along: [Vec4; NEON],
    pub neon: [Vec4; NEON],
    pub flash_at: [Vec4; 4],
    pub flash: [Vec4; 4],
}

impl Default for RaysUniform {
    fn default() -> Self {
        let no = Vec4::ZERO;
        Self { sun: no, sun_light: no, sky: no, ambient: no, haze: no, quality: no, more: no, clouds: no, clouds_more: no, shade_x: no, shade_y: no, neon_at: [no; NEON], neon_along: [no; NEON], neon: [no; NEON], flash_at: [no; 4], flash: [no; 4] }
    }
}

/// On the camera while rays do the lighting.
#[derive(Component, Clone)]
pub struct Traced {
    pub uniform: RaysUniform,
    pub sky_seen: Handle<Image>,
    pub sky_light: Handle<Image>,
    /// Ray reconstruction cleans the noise.
    pub raw: bool,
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
            .init_resource::<Strips>()
            .init_resource::<Moving>()
            .add_plugins((AutoExposurePlugin, ExtractComponentPlugin::<Traced>::default()))
            .add_systems(PostUpdate, (furnish, follow).chain().after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
        // The scene that rays run into lives on the card. Without one (the tests) there is
        // nowhere to keep it, and Bevy's plugin takes a card for granted.
        if app.get_sub_app(RenderApp).is_some() {
            app.add_plugins(RaytracingScenePlugin);
        }
    }

    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        let able = render.world().get_resource::<RenderDevice>().is_some_and(|d| d.features().contains(SolariPlugins::required_wgpu_features()));
        if able {
            render
                .init_resource::<RaysBuffer>()
                .init_resource::<Table>()
                .add_systems(RenderStartup, pipelines.after(init_gpu_resource::<RaytracingSceneBindings>))
                .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources).after(crate::clouds::prepare))
                .add_systems(Core3d, light.after(deferred_lighting).before(main_opaque_pass_3d).in_set(Core3dSystems::MainPass));
        }
        app.insert_resource(Able(able));
    }
}

// --- the scene ----------------------------------------------------------------------

#[derive(Resource, Default)]
pub struct Scene {
    /// The materials of the city for rays, by look and tint.
    city: Vec<(Look, Handle<StandardMaterial>)>,
    /// Meshes of moving things, converted; nothing where that cannot be done.
    meshes: HashMap<AssetId<Mesh>, Option<(Handle<Mesh>, Vec3)>>,
    tinted: HashMap<(AssetId<StandardMaterial>, AssetId<Mesh>), Handle<StandardMaterial>>,
    /// How many of those there may be before the next look for ones nobody needs.
    kept: usize,
    /// Whether that is a city without things that only stand about.
    cleared: bool,
    /// Dynamic entity -> ray-double entity map; cleared atomically with `Scene::default()`.
    has: HashMap<Entity, Entity>,
}

/// What marks the material of a neon strip for the shader, and that of a panel on a ceiling:
/// a shine nothing else has.
const TUBE: f32 = 0.123;
const PANEL: f32 = 0.131;
/// How bright those panels are for whatever they light. Looked at they are white well below
/// that.
const PANEL_LIGHT: f32 = crate::city_view::LAMP * 5.0;

/// A piece of the city that only rays see.
#[derive(Component)]
pub struct ForRays;

/// Never met by rays: hands, holograms, things that are only light.
#[derive(Component)]
pub struct NotForRays;

/// Part of the city, but not of the pieces made of it for rays: has a double like
/// moving things do.
#[derive(Component)]
pub struct AlsoForRays;

/// Met by rays even while the eyes do not see it: one's own head and arms.
#[derive(Component)]
pub struct AlwaysForRays;

/// What rays meet in place of the mesh the eyes see, which changes with the distance.
#[derive(Component)]
pub struct AsForRays(pub Handle<Mesh>);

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
    (stamp, mut seen, settings): (Res<Stamp>, Local<u32>, Res<Settings>),
    quality: Res<crate::graphics::Quality>,
    facades: Res<Assets<FacadeMaterial>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let wanted = !camera.is_empty();
    if !wanted || ((city.is_changed() || scene.cleared != settings.gameplay.disable_props) && !scene.city.is_empty()) {
        if !scene.city.is_empty() {
            there.iter().for_each(|e| commands.entity(e).try_despawn());
            *scene = Scene::default();
        }
        if !wanted {
            return;
        }
    }
    let of = |look: Look, plain: &Assets<StandardMaterial>| {
        let mut m = if let Some(h) = mats.facades.get(&look) { facades.get(h)?.base.clone() } else { plain.get(mats.plain.get(&look)?)?.clone() };
        if neon_color(look).is_some() {
            m.reflectance = TUBE;
        }
        if lamp_glow(look).is_some() {
            m.reflectance = PANEL;
        }
        Some(m)
    };
    if scene.city.is_empty() {
        let began = std::time::Instant::now();
        scene.cleared = settings.gameplay.disable_props;
        let batches = ray_batches(&city.city, scene.cleared);
        let n = batches.len();
        for (look, mesh) in batches {
            let Some(m) = of(look, &plain) else { continue };
            let known = scene.city.iter().find(|c| c.0 == look).map(|c| c.1.clone());
            let handle = known.unwrap_or_else(|| {
                let h = plain.add(m);
                scene.city.push((look, h.clone()));
                h
            });
            commands.spawn((ForRays, RaytracingMesh3d(meshes.add(mesh)), MeshMaterial3d(handle), Transform::IDENTITY));
        }
        info!("{n} meshes for rays in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    } else if *seen != stamp.0 || quality.is_changed() {
        *seen = stamp.0;
        // Lamps come on, textures change size.
        for (look, h) in &scene.city {
            if let Some(m) = of(*look, &plain) {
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
    // White: the colour is in the material.
    let tan = vec![[1.0f32; 4]; nor.len()];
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
    things: Query<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &GlobalTransform, &InheritedVisibility, Has<AlwaysForRays>, Option<&AsForRays>), (Or<(Without<CityPart>, With<AlsoForRays>)>, Without<NotForRays>)>,
    mut doubles: Query<(Entity, &Double, &mut Transform, &mut GlobalTransform), Without<Mesh3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    if scene.city.is_empty() {
        scene.has.clear();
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
            Ok((_, _, _, at, seen, always, _)) if seen.get() || always => {
                if *g != *at {
                    (*t, *g) = (at.compute_transform(), *at);
                }
            }
            _ => {
                // Switched off in this very picture, it is gone already.
                scene.has.remove(&d.0);
                commands.entity(e).try_despawn();
            }
        }
    }
    let scene = &mut *scene;
    for (e, mesh, mat, at, seen, always, other) in &things {
        let mesh = other.map_or(&mesh.0, |o| &o.0);
        if !(seen.get() || always) || scene.has.contains_key(&e) {
            continue;
        }
        let Some(m) = mats.get(&mat.0) else { continue };
        // One's own runner is as solid in a window as anybody else's, however
        // see-through it is made for one's own eyes. Also include alpha-masked foliage
        // (trees) and emissive unlit signs/lamps in reflections.
        let opaque_or_masked = matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_));
        let emissive_sign = m.emissive.red + m.emissive.green + m.emissive.blue > 0.05;
        if (!opaque_or_masked && !always) || m.alpha_mode == AlphaMode::Add || (m.unlit && !emissive_sign) {
            continue;
        }
        if !scene.meshes.contains_key(&mesh.id()) {
            // Not loaded yet is not the same as cannot be used.
            let Some(source) = meshes.get(mesh) else { continue };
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
        scene.has.insert(e, d);
    }
}

/// Real light makes real darkness: a lane between towers has a tenth of the light of an
/// open street. Eyes get used to that, and so does the camera while rays do the lighting.
/// It never closes down below what the hour asks for, and opens up only so far: by day
/// nearly five stops, after dark one and a half.
fn eyes(used: Vec3) -> AutoExposureCompensationCurve {
    // The usual brightness of the hour, in stops; how much of what is missing below that
    // is made up for; and at most.
    let (usual, share, most) = (used.x, used.y, used.z);
    let knee = usual - most / share;
    let line = [Vec2::new(-12.0, most - 12.0), Vec2::new(knee, knee + most), Vec2::new(usual, usual), Vec2::new(9.0, 9.0)];
    // In sixty-fourths, which add up exactly: a gap of a rounding error counts as one.
    let line = line.map(|p| (p * 64.0).round() / 64.0);
    AutoExposureCompensationCurve::from_curve(LinearSpline::new(line)).unwrap_or_default()
}

/// How fast the eye gets used to less and to more light, stops a second.
pub const GETS_USED: (f32, f32) = (2.2, 3.2);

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
    (mut frame, mut last): (Local<u32>, Local<Option<(Lighting, usize)>>),
    (city, mut strips, moving, from, time): (Res<CityRes>, ResMut<Strips>, Res<Moving>, Query<&GlobalTransform, With<MainCamera>>, Res<Time>),
    (mut curves, mut curve): (Option<ResMut<Assets<AutoExposureCompensationCurve>>>, Local<Option<Handle<AutoExposureCompensationCurve>>>),
    (lens, scale, mut bent): (Query<(Entity, Has<AutoExposure>), With<Lens>>, Res<Scale>, Local<Vec3>),
) {
    let mode = lighting(&settings, &args, *able);
    if mode == Lighting::Standard {
        for (e, _) in lens.iter().filter(|l| l.1) {
            commands.entity(e).try_remove::<AutoExposure>();
        }
    }
    for (e, has) in &camera {
        if mode == Lighting::Standard {
            if has {
                commands.entity(e).try_remove::<(Traced, CameraMainTextureUsages)>();
            }
            continue;
        }
        let Some((mut u, seen, light)) = skies.for_rays() else { continue };
        *frame = frame.wrapping_add(1);
        u.sky.w = (*frame % 4096) as f32;
        let full = mode == Lighting::PathTraced;
        u.ambient.w = full as u8 as f32;
        // Light from before a change of hour or mode is worth nothing.
        let fresh = last.replace((mode, skies.jumps as usize)) != Some((mode, skies.jumps as usize));
        // Higher roughness reach so wet streets, puddles, glass, and brushed metal catch
        // crisp full-asset reflections in both Ray Traced GI and Path Traced modes.
        u.quality = if full { Vec4::new(2.0, 64.0, 0.0, 0.72) } else { Vec4::new(1.0, 40.0, 0.0, 0.68) };
        u.quality.z = fresh as u8 as f32;
        // One is enough for the network of ray reconstruction, which is made for few.
        u.more.x = if full && !scale.0.rays { 2.0 } else { 1.0 };
        // The network of ray reconstruction wants a ray for every pixel.
        u.more.z = !scale.0.rays as u8 as f32;
        if city.is_changed() || strips.all.is_empty() {
            *strips = Strips::of(&city.city);
        }
        let eye = from.single().map_or(Vec3::ZERO, |t| t.translation());
        let home = city.city.house_at(eye);
        if home.is_some() {
            // Where nothing is known, it is a room and not a street.
            u.ambient = (u.ambient.truncate() * 0.22 + Vec3::new(0.10, 0.092, 0.080)).extend(u.ambient.w);
        }
        // Include neon signs, street lamps, ceiling panels, AND moving car lights in BOTH
        // Ray Traced GI and Path Traced reflections so cars, lobbies, and signs shine vividly.
        strips.nearest(eye, [skies.neon() * GLOW, skies.lamps()], home, false, &moving, time.delta_secs(), &mut u);
        for (k, (at, l)) in flashes.iter().take(4).enumerate() {
            u.flash_at[k] = at.translation().extend(l.range);
            // Lumens into all directions.
            u.flash[k] = (l.color.to_linear().to_vec3() * l.intensity / (4.0 * std::f32::consts::PI) * u.sun_light.w).extend(0.0);
        }
        if let Ok((e, open)) = lens.single()
            && (fresh || !open || bent.distance(skies.eyes()) > 0.03)
            && let Some(curves) = &mut curves
        {
            // One curve, bent to the hour.
            let h = curve.get_or_insert_with(|| curves.add(AutoExposureCompensationCurve::default())).clone();
            *bent = skies.eyes();
            let _ = curves.insert(&h, eyes(*bent));
            commands.entity(e).try_insert(AutoExposure { range: -10.0..=4.0, filter: 0.08..=0.62, speed_brighten: GETS_USED.0, speed_darken: GETS_USED.1, compensation_curve: h, ..default() });
        }
        let now = Traced { uniform: u, sky_seen: seen, sky_light: light, raw: scale.0.rays };
        if let Ok(mut t) = traced.get_mut(e) {
            *t = now;
        } else {
            commands.entity(e).try_insert((now, CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)));
        }
    }
}

// --- the passes ---------------------------------------------------------------------

#[derive(Resource, Default)]
struct RaysBuffer(UniformBuffer<RaysUniform>);

/// Cells of the table that path traced light is remembered in; see the shader.
const CELLS: u64 = 1 << 20;

/// The table, on the card only.
#[derive(Resource)]
struct Table {
    key: Buffer,
    sum: Buffer,
    mean: Buffer,
    seen: Buffer,
}

impl FromWorld for Table {
    fn from_world(world: &mut World) -> Self {
        let device = world.resource::<RenderDevice>();
        let make = |label: &'static str, each: u64| device.create_buffer(&BufferDescriptor { label: Some(label), size: CELLS * each, usage: BufferUsages::STORAGE, mapped_at_creation: false });
        Self { key: make("rays_cell_key", 4), sum: make("rays_cell_sum", 16), mean: make("rays_cell_mean", 16), seen: make("rays_cell_seen", 4) }
    }
}

/// Every pass, and with which distance between the samples it takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    Scatter,
    Gather,
    Settle(u32),
    Mirror,
    Shadow,
    Soften(u32),
    Steady,
    Compose,
    Remember,
    /// For ray reconstruction in place of our own cleaning: light for every pixel, the
    /// picture from the bare rays, and what the network wants to know about surfaces.
    ScatterRaw,
    ComposeRaw,
    Paints,
    Ways,
}

const PASSES: [Pass; 18] = [
    Pass::Scatter,
    Pass::Gather,
    Pass::Settle(1),
    Pass::Settle(2),
    Pass::Settle(4),
    Pass::Settle(8),
    Pass::Mirror,
    Pass::Shadow,
    Pass::Soften(1),
    Pass::Soften(2),
    Pass::Soften(4),
    Pass::Steady,
    Pass::Compose,
    Pass::ScatterRaw,
    Pass::ComposeRaw,
    Pass::Paints,
    Pass::Ways,
    Pass::Remember,
];

impl Pass {
    /// Entry point, stride, name in measurements.
    fn of(self) -> (&'static str, u32, &'static str) {
        match self {
            Self::Scatter => ("scatter", 1, "rays/scatter"),
            Self::Gather => ("gather", 1, "rays/gather"),
            Self::Settle(s) => ("settle", s, "rays/settle"),
            Self::Mirror => ("mirror", 1, "rays/mirror"),
            Self::Shadow => ("shadow", 1, "rays/shadow"),
            Self::Soften(s) => ("soften", s, "rays/soften"),
            Self::Steady => ("steady", 1, "rays/steady"),
            Self::Compose => ("compose", 1, "rays/compose"),
            Self::Remember => ("remember", 1, "rays/remember"),
            Self::ScatterRaw => ("scatter", 0, "rays/scatter"),
            Self::ComposeRaw => ("compose_raw", 1, "rays/compose"),
            Self::Paints => ("paints", 1, "rays/paints"),
            Self::Ways => ("ways", 1, "rays/ways"),
        }
    }

    /// Whether it runs: `raw` for ray reconstruction, `whole` for path traced light.
    fn runs(self, raw: bool, whole: bool) -> bool {
        match self {
            // Only path traced light has anything to remember.
            Self::Remember => whole,
            Self::Mirror => true,
            Self::ScatterRaw => raw && whole,
            Self::ComposeRaw | Self::Paints | Self::Ways => raw,
            // One bounce reads what was gathered before: that light stays cleaned by us.
            Self::Scatter | Self::Gather | Self::Settle(_) => !(raw && whole),
            Self::Shadow | Self::Soften(_) | Self::Steady | Self::Compose => !raw,
        }
    }
}

#[derive(Resource)]
struct RaysPipelines {
    common: BindGroupLayoutDescriptor,
    each: BindGroupLayoutDescriptor,
    sampler: Sampler,
    /// In the order of [`PASSES`].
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
                texture_2d_array(TextureSampleType::Float { filterable: true }),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
            ),
        ),
    );
    let read = || texture_2d(TextureSampleType::Float { filterable: true });
    let write = || texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let each = BindGroupLayoutDescriptor::new("rays_each", &BindGroupLayoutEntries::sequential(ShaderStages::COMPUTE, (read(), read(), read(), read(), read(), write(), write())));
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "rays.wesl");
    let ids = PASSES
        .iter()
        .map(|p| {
            let (entry, stride, _) = p.of();
            cache.queue_compute_pipeline(ComputePipelineDescriptor {
                label: Some(format!("rays_{entry}_{stride}").into()),
                layout: vec![scene.bind_group_layout.clone(), common.clone(), each.clone()],
                shader: shader.clone(),
                shader_defs: vec![ShaderDefVal::UInt("STRIDE".into(), stride)],
                entry_point: Some(entry.into()),
                ..default()
            })
        })
        .collect();
    let sampler = device.create_sampler(&SamplerDescriptor { label: Some("rays"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, ..default() });
    commands.insert_resource(RaysPipelines { common, each, sampler, ids });
}

/// Pictures the passes hand to each other, and to the next frame.
#[derive(Component)]
pub struct Canvas {
    size: UVec2,
    /// New light, gathered light twice, how it varies twice, two for smoothing it, the
    /// guide twice.
    scattered: TextureView,
    gathered: [TextureView; 2],
    moments: [TextureView; 2],
    settled: [TextureView; 2],
    guide: [TextureView; 2],
    /// What is mirrored: new, and steadied twice.
    mirrored: TextureView,
    steadied: [TextureView; 2],
    /// Sun and flashes: new; the sun over time twice, and two for smoothing it.
    direct: TextureView,
    shadow: [TextureView; 2],
    soft: [TextureView; 2],
    /// Which tiles of it are unsure.
    unsure: TextureView,
    nothing: TextureView,
    unused: [TextureView; 2],
    odd: bool,
    /// For ray reconstruction only.
    pub guides: Option<Guides>,
}

/// What ray reconstruction wants to know about each pixel: what the surface does with
/// light, matte and glossy, which way it faces and how rough it is, and how what it
/// mirrors moves.
pub struct Guides {
    pub matte: TextureView,
    pub gloss: TextureView,
    pub normal: TextureView,
    pub motion: TextureView,
    /// Bounced light for every pixel, and its guide.
    light: TextureView,
    guide: TextureView,
}

fn prepare(mut commands: Commands, device: Res<RenderDevice>, queue: Res<RenderQueue>, mut buffer: ResMut<RaysBuffer>, maps: Res<Maps>, fg: Option<Res<crate::frame_gen::FgRender>>, mut views: Query<(Entity, &Traced, &Overcast, &ExtractedCamera, Option<&mut Canvas>)>) {
    if fg.as_ref().is_some_and(|f| f.on && !f.even) {
        return;
    }
    for (e, traced, overcast, camera, canvas) in &mut views {
        let Some(size) = camera.physical_viewport_size else { continue };
        let mut uniform = traced.uniform;
        if canvas.as_ref().is_none_or(|c| c.size != size || c.guides.is_some() != traced.raw) {
            // Nothing in the new pictures yet.
            uniform.quality.z = 1.0;
        }
        [uniform.shade_x, uniform.shade_y] = overcast.shadow_axes();
        if let Some((.., moved, share)) = maps.shown() {
            (uniform.clouds, uniform.clouds_more) = (moved, overcast.for_rays(share));
        }
        buffer.0.set(uniform);
        buffer.0.write_buffer(&device, &queue);
        if let Some(mut c) = canvas
            && c.size == size
            && c.guides.is_some() == traced.raw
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
        let two = |name: &'static str, s: UVec2| [make(name, s), make(name, s)];
        commands.entity(e).try_insert(Canvas {
            size,
            scattered: make("rays_scattered", half),
            gathered: two("rays_gathered", half),
            moments: two("rays_moments", half),
            settled: two("rays_settled", half),
            guide: two("rays_guide", half),
            mirrored: make("rays_mirrored", size),
            steadied: two("rays_steadied", size),
            direct: make("rays_direct", size),
            shadow: two("rays_shadow", size),
            soft: two("rays_soft", size),
            unsure: make("rays_unsure", size.map(|v| v.div_ceil(8))),
            nothing: make("rays_nothing", UVec2::ONE),
            unused: two("rays_unused", UVec2::ONE),
            odd: false,
            guides: traced.raw.then(|| Guides {
                matte: make("rays_matte", size),
                gloss: make("rays_gloss", size),
                normal: make("rays_normal", size),
                motion: make("rays_motion", size),
                light: make("rays_raw", size),
                guide: make("rays_raw_guide", size),
            }),
        });
    }
}

fn light(
    view: ViewQuery<(&Traced, &Overcast, &Canvas, &ViewTarget, &ViewPrepassTextures, &ViewUniformOffset, &PreviousViewUniformOffset)>,
    pipes: Option<Res<RaysPipelines>>,
    cache: Res<PipelineCache>,
    scene: Res<RaytracingSceneBindings>,
    (views, previous, buffer, table): (Res<ViewUniforms>, Res<PreviousViewUniforms>, Res<RaysBuffer>, Res<Table>),
    (images, blue, maps): (Res<RenderAssets<GpuImage>>, Res<Bluenoise>, Res<Maps>),
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (traced, overcast, c, target, prepass, at, before) = view.into_inner();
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
    let (Some(seen), Some(sky), Some(blue)) = (images.get(&traced.sky_seen), images.get(&traced.sky_light), images.get(&blue.texture)) else { return };
    let Some(shade) = images.get(&overcast.shadow.0) else { return };
    let (older, newer) = maps.shown().map_or((&c.nothing, &c.nothing), |m| (m.0, m.1));
    let Some(ready) = pipes.ids.iter().map(|id| cache.get_compute_pipeline(*id)).collect::<Option<Vec<_>>>() else { return };
    let common = device.create_bind_group(
        "rays_common",
        &cache.get_bind_group_layout(&pipes.common),
        &BindGroupEntries::sequential((
            gbuffer,
            depth,
            motion,
            views,
            previous,
            rays,
            &seen.texture_view,
            &sky.texture_view,
            &pipes.sampler,
            &blue.texture_view,
            table.key.as_entire_binding(),
            table.sum.as_entire_binding(),
            table.mean.as_entire_binding(),
            table.seen.as_entire_binding(),
            older,
            newer,
            &shade.texture_view,
        )),
    );
    let layout = cache.get_bind_group_layout(&pipes.each);
    let (no, u) = (&c.nothing, &c.unused);
    let group = |read: &[&TextureView], write: &[&TextureView]| {
        let r = |k: usize| read.get(k).copied().unwrap_or(no);
        let w = |k: usize| write.get(k).copied().unwrap_or(&u[k]);
        device.create_bind_group("rays_each", &layout, &BindGroupEntries::sequential((r(0), r(1), r(2), r(3), r(4), w(0), w(1))))
    };
    let (now, last) = (c.odd as usize, !c.odd as usize);
    let half = c.size.map(|v| v.div_ceil(2));
    let whole = traced.uniform.ambient.w > 0.5;
    let mut light = &c.gathered[now];
    let mut sun = &c.shadow[now];
    let (mut k, mut j) = (0, 0);

    let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("rays"), timestamp_writes: None });
    pass.set_bind_group(0, world, &[]);
    pass.set_bind_group(1, &common, &[at.offset, before.offset]);
    for (what, pipe) in PASSES.iter().zip(&ready).filter(|p| p.0.runs(c.guides.is_some(), whole)) {
        let (group, size) = match what {
            Pass::Scatter => (group(&[&c.gathered[last], &c.guide[last]], &[&c.scattered, &c.guide[now]]), half),
            Pass::Gather => (group(&[&c.scattered, &c.guide[now], &c.gathered[last], &c.guide[last], &c.moments[last]], &[&c.gathered[now], &c.moments[now]]), half),
            Pass::Settle(_) => {
                let to = &c.settled[k % 2];
                let g = group(&[light, &c.guide[now], &c.moments[now]], &[to]);
                (light, k) = (to, k + 1);
                (g, half)
            }
            Pass::Mirror => (group(&[&c.gathered[last], &c.guide[last], &c.shadow[last]], &[&c.mirrored, &c.direct]), c.size),
            Pass::Shadow => (group(&[&c.direct, &c.shadow[last], &c.guide[last]], &[&c.shadow[now], &c.unsure]), c.size),
            Pass::Soften(_) => {
                let to = &c.soft[j % 2];
                let g = group(&[sun, &c.unsure, &c.shadow[now]], &[to]);
                (sun, j) = (to, j + 1);
                (g, c.size)
            }
            Pass::Steady => (group(&[&c.mirrored, &c.steadied[last], &c.guide[last], &c.guide[now]], &[&c.steadied[now]]), c.size),
            Pass::Compose => (group(&[light, &c.guide[now], &c.steadied[now], &c.direct, sun], &[target.main_texture_view()]), c.size),
            Pass::Remember => (group(&[], &[]), UVec2::new(CELLS as u32 / 256 * 8, 1)),
            raw => {
                let Some(g) = &c.guides else { continue };
                let lit = if whole { (&g.light, &g.guide) } else { (light, &c.guide[now]) };
                let group = match raw {
                    Pass::ScatterRaw => group(&[&c.gathered[last], &c.guide[last]], &[&g.light, &g.guide]),
                    Pass::ComposeRaw => group(&[lit.0, lit.1, &c.mirrored, &c.direct], &[target.main_texture_view()]),
                    Pass::Paints => group(&[], &[&g.matte, &g.gloss]),
                    _ => group(&[&c.mirrored], &[&g.normal, &g.motion]),
                };
                (group, c.size)
            }
        };
        let span = timing.map(|t| t.time_span(&mut pass, what.of().2));
        pass.set_pipeline(pipe);
        pass.set_bind_group(2, &group, &[]);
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
    fn eyes_open_in_the_dark_and_never_close_below_the_hour() {
        for hour in [Vec3::new(-2.75, 0.86, 4.6), Vec3::new(-3.0, 0.76, 3.4), Vec3::new(-4.8, 0.50, 1.6), Vec3::new(-3.71, 0.644, 2.6)] {
            // A line that could not be made would come out as a flat one.
            let line = format!("{:?}", eyes(hour));
            assert!(!line.contains("min_log_lum: 0.0"), "{line}");
        }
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

    #[test]
    fn walking_past_lit_street_and_lobby_has_bounded_luminance_delta() {
        // Place > 80 overlapping streetlamps, neon signs, and lobby ceiling panels along a corridor.
        let mut all = Vec::new();
        for i in 0..90 {
            let z = -i as f32 * 2.5;
            let kind = if i % 5 == 0 {
                Glow::Ceiling(1)
            } else if i % 2 == 0 {
                Glow::Street
            } else {
                Glow::Sign
            };
            let color = match kind {
                Glow::Street => LAMP,
                Glow::Ceiling(_) => Vec3::new(1.0, 0.96, 0.88),
                Glow::Sign => Vec3::new(0.2, 0.8, 1.0),
            };
            all.push(Strip {
                at: Vec3::new(if i % 2 == 0 { 4.5 } else { -4.5 }, 5.0, z),
                along: Vec3::Z * 1.2,
                broad: 0.4,
                color,
                kind,
            });
        }
        let mut strips = Strips { all, ..default() };
        let moving = Moving::default();
        let mut u = RaysUniform::default();
        let dt = 1.0 / 30.0;
        let speed = 3.0; // 3 m/s slow walk
        let mut prev_lum: Option<f32> = None;
        let mut max_rel_delta = 0.0f32;
        // Warm up 20 frames so cold-start strip weights reach steady state, then step 40 frames
        // walking at 3.0 m/s along the lit street and through the lobby doorway.
        for frame in 0..20 {
            let _ = frame;
            strips.nearest(Vec3::new(0.0, 1.7, 0.0), [2.5, 4.0], None, false, &moving, dt, &mut u);
        }
        for frame in 0..40 {
            let z = -frame as f32 * speed * dt;
            let pos = Vec3::new(0.0, 1.7, z);
            let home = (frame >= 20).then_some(1);
            strips.nearest(pos, [2.5, 4.0], home, false, &moving, dt, &mut u);
            let count = u.more.y as usize;
            let mut irradiance = 0.0f32;
            for k in 0..count {
                let d2 = (u.neon_at[k].truncate() - pos).length_squared().max(4.0);
                let l = u.neon[k].truncate().dot(Vec3::new(0.2126, 0.7152, 0.0722));
                irradiance += l * u.neon_at[k].w * (u.neon_along[k].truncate().length() * 2.0) / d2;
            }
            if let Some(prev) = prev_lum {
                let rel = (irradiance - prev).abs() / prev.max(0.25);
                max_rel_delta = max_rel_delta.max(rel);
            }
            prev_lum = Some(irradiance);
        }
        assert!(max_rel_delta < 0.06, "walking light pop detected: max frame-to-frame luminance delta = {:.1}%", max_rel_delta * 100.0);
    }
}
