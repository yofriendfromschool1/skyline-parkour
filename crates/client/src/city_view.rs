//! Turns the shared city into batched meshes and materials.

use crate::textures::{self, FACADE_M, Kind, SurfaceMaps};
use bevy::asset::{RenderAssetUsages, uuid_handle};
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use shared::city::City;
use shared::rng::Rng;
use shared::world::{BoxWorld, CLOTHS, PAINTS, Part, Role, Shape, Solid, Surface};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// The generated city and all there is in it to bump into: the very world the tests run on.
#[derive(Resource)]
pub struct CityRes {
    pub city: City,
    pub world: BoxWorld,
    /// Monotonically incremented every time the city is rebuilt so every cached
    /// system resets atomically — even if `(seed, mode, is_lava_map)` matches.
    pub generation: u64,
}

impl CityRes {
    pub fn new(city: City) -> Self {
        Self { world: city.world(), city, generation: 1 }
    }

    pub fn replace(&mut self, city: City) {
        self.world = city.world();
        self.city = city;
        self.generation = self.generation.wrapping_add(1).max(1);
    }
}

mod cells;
mod holo;
mod house;
mod shore;
mod street;
pub use cells::{Grade, SHADES, ray_batches, refine, tidy};
use house::{House, houses};
pub use street::{Signals, furnish, furniture, prune, switch_signals};

/// Everything spawned for the current city, so it can be swapped for another seed.
#[derive(Component)]
pub struct CityPart;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Look {
    Concrete,
    Glass,
    Brick,
    Frame,
    Panel,
    Paint,
    Steel,
    Duct,
    RoofLight,
    RoofDark,
    Asphalt,
    Sidewalk,
    Grass,
    Mat,
    Skylight,
    Solar,
    Sign,
    CueRed,
    CueOrange,
    CueCyan,
    CueYellow,
    NeonPink,
    NeonCyan,
    NeonAmber,
    NeonGreen,
    Beacon,
    /// Baked contact shadows.
    Contact,
    /// Street light on roads and lower walls, added on top after dark.
    Pool,
    Crates,
    Water,
    Net,
    Grate,
    Pane,
    Plate,
    /// Glass of a shop, with the shop behind it.
    Shop,
    /// Outer walls of a house one can go into, and its panes as seen from afar.
    Clad,
    Vista,
    Plaster,
    Marble,
    Wood,
    Carpet,
    LampWarm,
    LampCool,
    /// Pictures made of light before the houses.
    Holo,
}

const LOOKS: [Look; 44] = [
    Look::Holo,
    Look::Clad,
    Look::Vista,
    Look::Plaster,
    Look::Marble,
    Look::Wood,
    Look::Carpet,
    Look::LampWarm,
    Look::LampCool,
    Look::Shop,
    Look::Net,
    Look::Grate,
    Look::Pane,
    Look::Plate,
    Look::Frame,
    Look::Crates,
    Look::Water,
    Look::Concrete,
    Look::Glass,
    Look::Brick,
    Look::Panel,
    Look::Paint,
    Look::Steel,
    Look::Duct,
    Look::RoofLight,
    Look::RoofDark,
    Look::Asphalt,
    Look::Sidewalk,
    Look::Grass,
    Look::Mat,
    Look::Skylight,
    Look::Solar,
    Look::Sign,
    Look::CueRed,
    Look::CueOrange,
    Look::CueCyan,
    Look::CueYellow,
    Look::NeonPink,
    Look::NeonCyan,
    Look::NeonAmber,
    Look::NeonGreen,
    Look::Beacon,
    Look::Contact,
    Look::Pool,
];

impl Look {
    /// The texture set it uses, if any.
    fn kind(self) -> Option<Kind> {
        Some(match self {
            Look::Concrete => Kind::Concrete,
            Look::Glass => Kind::Glass,
            Look::Brick => Kind::Brick,
            Look::Panel => Kind::Panel,
            Look::Frame => Kind::Frame,
            Look::Crates => Kind::Crates,
            Look::Water => Kind::Paint,
            Look::Net | Look::Grate => Kind::Net,
            Look::Plate => Kind::Plates,
            Look::Paint => Kind::Paint,
            Look::Steel => Kind::Steel,
            Look::Duct => Kind::Duct,
            Look::RoofLight => Kind::RoofLight,
            Look::RoofDark => Kind::RoofDark,
            Look::Asphalt => Kind::Asphalt,
            Look::Sidewalk => Kind::Sidewalk,
            Look::Grass => Kind::Grass,
            Look::Mat => Kind::Mat,
            Look::Skylight => Kind::Skylight,
            Look::Solar => Kind::Solar,
            Look::Sign | Look::Holo => Kind::Signs,
            Look::Clad => Kind::Paint,
            Look::Plaster => Kind::Plaster,
            Look::Marble => Kind::Marble,
            Look::Wood => Kind::Wood,
            Look::Carpet => Kind::Carpet,
            Look::CueRed | Look::CueOrange | Look::CueCyan | Look::CueYellow => Kind::Cue,
            _ => return None,
        })
    }

    pub fn is_facade(self) -> bool {
        self <= Look::Panel
    }

    /// Roofs that hold rain.
    pub fn is_roof(self) -> bool {
        matches!(self, Look::RoofLight | Look::RoofDark)
    }

    /// Everything one walks or drives on, worn in the shader: 1 for roofs, 2 for roads,
    /// 3 for pavements, 4 for water.
    pub fn floor(self) -> Option<f32> {
        match self {
            Look::Asphalt => Some(2.0),
            Look::Sidewalk => Some(3.0),
            Look::Water => Some(4.0),
            _ => self.is_roof().then_some(1.0),
        }
    }

    /// Plain things out in the weather. Lamps and shadows are not things.
    pub fn outdoor(self) -> bool {
        !self.special() && neon_color(self).is_none() && !matches!(self, Look::Contact | Look::Pool | Look::Beacon | Look::Skylight | Look::Sign | Look::Plate | Look::LampWarm | Look::LampCool | Look::Holo) && !self.open()
    }

    /// One sees through it: only drawn from close by, and nothing to rays.
    pub fn open(self) -> bool {
        matches!(self, Look::Net | Look::Grate | Look::Pane)
    }

    /// Drawn by our own shader instead of the plain one.
    fn special(self) -> bool {
        self.is_facade() || self.floor().is_some() || matches!(self, Look::Shop | Look::Clad | Look::Vista)
    }
}

/// Facades extend the standard material with rooms behind their windows.
pub type FacadeMaterial = ExtendedMaterial<StandardMaterial, Rooms>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct Rooms {
    #[texture(100)]
    #[sampler(101)]
    glow: Handle<Image>,
    #[texture(102)]
    #[sampler(103)]
    orm: Handle<Image>,
    #[uniform(104)]
    pub scene: Scene,
}

/// The same for every wall and roof at one time of day; see the shader.
#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct Scene {
    /// Lamp brightness, daylight indoors, mip holding one texel per window, and
    /// what kind of floor this is, if it is one.
    pub power: Vec4,
    pub sky_top: Vec4,
    pub sky_low: Vec4,
    pub sun: Vec4,
    pub sun_color: Vec4,
    pub city: Vec4,
    /// Water on the ground, snow on it, rain falling, wind.
    pub ground: Vec4,
}

/// Our two shaders for the city. Both have rain and snow appended, so they are put
/// together here instead of being loaded as they are.
const FACADE: Handle<Shader> = uuid_handle!("5d0f6f1e-9a43-4d0b-8b57-1f3b0c6a7a11");
const OUTDOOR: Handle<Shader> = uuid_handle!("5d0f6f1e-9a43-4d0b-8b57-1f3b0c6a7a12");

impl MaterialExtension for Rooms {
    fn fragment_shader() -> ShaderRef {
        FACADE.into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        FACADE.into()
    }
}

/// Rails, props, trees: the plain material, out in the weather.
pub type OutdoorMaterial = ExtendedMaterial<StandardMaterial, Outdoor>;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Outdoor {
    /// As [`Scene::ground`].
    #[uniform(100)]
    pub ground: Vec4,
    /// Indoors: lamplight on what it falls on, and the share of sky that gets in.
    #[uniform(101)]
    pub room: Vec4,
}

impl MaterialExtension for Outdoor {
    fn fragment_shader() -> ShaderRef {
        OUTDOOR.into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        OUTDOOR.into()
    }
}

pub struct CityMaterialsPlugin;

impl Plugin for CityMaterialsPlugin {
    fn build(&self, app: &mut App) {
        const GROUND: &str = include_str!("ground.wesl");
        let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
        let _ = shaders.insert(&FACADE, Shader::from_wesl(format!("{}{GROUND}", include_str!("facade.wesl")), "embedded://client/facade.wesl"));
        let _ = shaders.insert(&OUTDOOR, Shader::from_wesl(format!("{}{GROUND}", include_str!("outdoor.wesl")), "embedded://client/outdoor.wesl"));
        app.add_plugins((MaterialPlugin::<FacadeMaterial>::default(), MaterialPlugin::<OutdoorMaterial>::default()));
    }
}

/// Paint colour of the runner cues. They glow after dark so routes stay readable. Deep, for
/// in full sun the film-like curve takes colour off whatever is bright: a paler orange
/// comes out as salmon.
pub fn cue_color(l: Look) -> Option<LinearRgba> {
    Some(match l {
        Look::CueRed => LinearRgba::rgb(0.66, 0.016, 0.012),
        Look::CueOrange => LinearRgba::rgb(0.80, 0.175, 0.002),
        Look::CueCyan => LinearRgba::rgb(0.010, 0.43, 0.56),
        Look::CueYellow => LinearRgba::rgb(0.80, 0.37, 0.003),
        _ => return None,
    })
}

/// One material per look; facades live in their own asset type.
#[derive(Resource, Default)]
pub struct CityMaterials {
    pub plain: BTreeMap<Look, Handle<StandardMaterial>>,
    pub facades: BTreeMap<Look, Handle<FacadeMaterial>>,
    /// Doubles of the plain ones that rain and snow show on. The plain ones stay what
    /// everything else goes by, rays among them.
    pub outdoor: BTreeMap<Look, Handle<OutdoorMaterial>>,
    /// Facade texture size the images were made at.
    size: usize,
}

pub fn neon_color(l: Look) -> Option<LinearRgba> {
    Some(match l {
        Look::NeonPink => LinearRgba::rgb(1.0, 0.09, 0.42),
        Look::NeonCyan => LinearRgba::rgb(0.05, 0.85, 1.0),
        Look::NeonAmber => LinearRgba::rgb(1.0, 0.48, 0.08),
        Look::NeonGreen => LinearRgba::rgb(0.08, 1.0, 0.22),
        Look::Beacon => LinearRgba::rgb(1.0, 0.12, 0.06),
        _ => return None,
    })
}

/// Paint on walls indoors, in the order the houses count them: white, pale grey, greige,
/// slate, a cold grey for stores and garages, deep green, charcoal in the shafts, sand.
const PAINT: [Vec3; PAINTS] = [
    Vec3::new(0.78, 0.775, 0.76),
    Vec3::new(0.56, 0.565, 0.57),
    Vec3::new(0.60, 0.555, 0.49),
    Vec3::new(0.155, 0.185, 0.215),
    Vec3::new(0.42, 0.425, 0.42),
    Vec3::new(0.150, 0.185, 0.170),
    Vec3::new(0.135, 0.14, 0.15),
    Vec3::new(0.62, 0.50, 0.36),
];

/// Of four or so sorts of a thing, the one a tint stands for.
fn pick<const N: usize>(from: [[f32; 3]; N], tint: f32) -> Vec3 {
    from[((tint * N as f32) as usize).min(N - 1)].into()
}

/// Colours for [`Surface::Cloth`], in its order.
const CLOTH: [Vec3; CLOTHS] = [
    Vec3::new(0.050, 0.053, 0.060),
    Vec3::new(0.560, 0.500, 0.400),
    Vec3::new(0.035, 0.095, 0.060),
    Vec3::new(0.030, 0.055, 0.120),
    Vec3::new(0.150, 0.028, 0.035),
    Vec3::new(0.130, 0.160, 0.190),
    Vec3::new(0.105, 0.070, 0.045),
    Vec3::new(0.040, 0.075, 0.055),
];

/// Material family, tint and texture scale (metres per repeat) of a surface.
fn style(s: Surface, tint: f32) -> (Look, Vec3, f32) {
    let v = 0.90 + 0.16 * tint;
    // Gentle hue drift so neighbouring buildings differ.
    let warm = Vec3::new(1.0 + (tint - 0.5) * 0.10, 1.0, 1.0 - (tint - 0.5) * 0.14);
    let (look, color) = match s {
        Surface::FacadeConcrete => (Look::Concrete, warm * v),
        Surface::FacadeGlass => (Look::Glass, Vec3::new(0.86 + 0.2 * tint, 0.95, 1.08 - 0.12 * tint)),
        Surface::FacadeBrick => (Look::Brick, warm * (0.92 + 0.2 * tint)),
        Surface::FacadePanel => (Look::Panel, warm * v),
        Surface::Concrete => (Look::Paint, Vec3::new(0.42, 0.415, 0.40)),
        Surface::White => (Look::Paint, Vec3::new(0.60, 0.595, 0.58)),
        Surface::Grass => (Look::Grass, Vec3::new(0.16, 0.34, 0.10)),
        Surface::MatRed => (Look::Mat, Vec3::new(0.62, 0.030, 0.026)),
        // Indoors it comes in black, grey and bright.
        Surface::Metal => (Look::Steel, Vec3::new(0.46, 0.48, 0.51) * (tint * 2.0).clamp(0.12, 1.5)),
        Surface::Duct => (Look::Duct, Vec3::new(0.60, 0.61, 0.62)),
        Surface::RunnerRed => (Look::CueRed, Vec3::ONE),
        Surface::RunnerOrange => (Look::CueOrange, Vec3::ONE),
        Surface::RunnerCyan => (Look::CueCyan, Vec3::ONE),
        Surface::RunnerYellow => (Look::CueYellow, Vec3::ONE),
        Surface::RoofLight => (Look::RoofLight, Vec3::ONE),
        Surface::RoofDark => (Look::RoofDark, Vec3::ONE),
        Surface::Asphalt => (Look::Asphalt, Vec3::ONE),
        Surface::Sidewalk => (Look::Sidewalk, Vec3::ONE),
        Surface::Skylight => (Look::Skylight, Vec3::ONE),
        Surface::Sign => (Look::Sign, Vec3::ONE),
        Surface::NeonPink => (Look::NeonPink, Vec3::ONE),
        Surface::NeonCyan => (Look::NeonCyan, Vec3::ONE),
        Surface::NeonAmber => (Look::NeonAmber, Vec3::ONE),
        Surface::NeonGreen => (Look::NeonGreen, Vec3::ONE),
        Surface::Beacon => (Look::Beacon, Vec3::ONE),
        Surface::Solar => (Look::Solar, Vec3::ONE),
        Surface::FacadeFrame => (Look::Frame, Vec3::splat(0.92 + 0.16 * tint)),
        Surface::Crates => (Look::Crates, Vec3::ONE),
        Surface::Net => (Look::Net, Vec3::new(1.0, 0.27, 0.03)),
        Surface::Grate => (Look::Grate, Vec3::new(0.30, 0.31, 0.33)),
        Surface::Pane => (Look::Pane, Vec3::ONE),
        Surface::Plate => (Look::Plate, Vec3::ONE),
        Surface::Shop => (Look::Shop, Vec3::ONE),
        Surface::Water => (Look::Water, if tint > 0.5 { Vec3::new(0.08, 0.72, 0.90) } else { Vec3::new(0.018, 0.045, 0.052) }),
        // Charcoal, cream, forest, navy, wine, slate; bark, and the green of bins.
        // Not the paint of walls outside: that has rain and chips in it.
        Surface::Cloth => (Look::Plaster, CLOTH[((tint * CLOTHS as f32) as usize).min(CLOTHS - 1)]),
        Surface::Plaster => (Look::Plaster, PAINT[((tint * PAINTS as f32) as usize).min(PAINTS - 1)]),
        // Black granite, travertine, pale terrazzo, sealed concrete.
        Surface::Marble => (Look::Marble, pick([[0.085, 0.088, 0.095], [0.66, 0.585, 0.485], [0.70, 0.70, 0.69], [0.33, 0.33, 0.325]], tint)),
        // Oak, ash, walnut, and nearly black.
        Surface::Wood => (Look::Wood, pick([[0.42, 0.275, 0.165], [0.50, 0.385, 0.265], [0.215, 0.125, 0.075], [0.085, 0.062, 0.050]], tint)),
        Surface::Carpet => (Look::Carpet, pick([[0.105, 0.108, 0.118], [0.120, 0.142, 0.172], [0.215, 0.200, 0.180], [0.150, 0.150, 0.146]], tint)),
        Surface::Lamp => (if tint < 0.5 { Look::LampWarm } else { Look::LampCool }, Vec3::ONE),
    };
    (look, color, scale_of(look))
}

/// The material family of a surface that glows by itself.
pub fn look_of(s: Surface) -> Option<Look> {
    Some(style(s, 0.5).0).filter(|l| neon_color(*l).is_some())
}

/// How bright a panel on a ceiling is. At any hour: nobody switches them off.
pub const LAMP: f32 = 5.5;

/// Colour of the light of ceiling lamps.
pub fn lamp_glow(l: Look) -> Option<LinearRgba> {
    Some(match l {
        Look::LampWarm => LinearRgba::rgb(1.0, 0.76, 0.50),
        Look::LampCool => LinearRgba::rgb(0.86, 0.94, 1.0),
        _ => return None,
    })
}

/// Metres per texture repeat.
fn scale_of(look: Look) -> f32 {
    look.kind().map_or(1.0, |k| k.tile().x)
}

/// Create the materials, or give the existing ones new textures when the quality
/// preset asks for another size.
pub fn make_materials(
    mut set: ResMut<CityMaterials>,
    quality: Res<crate::graphics::Quality>,
    mut images: ResMut<Assets<Image>>,
    mut plain: ResMut<Assets<StandardMaterial>>,
    mut facades: ResMut<Assets<FacadeMaterial>>,
    mut outdoor: ResMut<Assets<OutdoorMaterial>>,
) {
    if set.size == quality.texture {
        return;
    }
    set.size = quality.texture;
    let size = quality.texture;
    let began = std::time::Instant::now();
    let dir = crate::settings::home().join("cache").join("textures");
    textures::prune(&dir);
    let mut kinds: Vec<Kind> = Vec::new();
    for k in LOOKS.iter().filter_map(|l| l.kind()) {
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    let maps: Vec<(Kind, SurfaceMaps)> = std::thread::scope(|s| {
        let dir = &dir;
        let jobs: Vec<_> = kinds.iter().map(|&k| s.spawn(move || (k, textures::surface(k, size, Some(dir), 4)))).collect();
        jobs.into_iter().map(|j| j.join().expect("texture thread")).collect()
    });
    let mut handles: Vec<(Kind, [Handle<Image>; 3], Option<Handle<Image>>)> = Vec::new();
    for (k, m) in maps {
        handles.push((k, [images.add(m.color), images.add(m.normal), images.add(m.orm)], m.glow.map(|g| images.add(g))));
    }
    info!("surfaces at {size} px ready in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
    for l in LOOKS {
        let mut mat = StandardMaterial { perceptual_roughness: 0.85, reflectance: 0.35, ..default() };
        let mut rooms = None;
        if let Some(k) = l.kind() {
            let (_, [color, normal, orm], glow) = handles.iter().find(|h| h.0 == k).expect("every kind was made");
            mat.base_color_texture = Some(color.clone());
            mat.normal_map_texture = Some(normal.clone());
            mat.metallic_roughness_texture = Some(orm.clone());
            mat.occlusion_texture = Some(orm.clone());
            mat.emissive_texture = glow.clone();
            mat.perceptual_roughness = 1.0;
            mat.metallic = 1.0;
            mat.reflectance = 0.45;
            if l.is_facade() {
                // Coated glass mirrors far more of the sky than plain glass.
                mat.reflectance = 0.95;
                rooms = Some(Rooms { glow: glow.clone().expect("facades glow"), orm: orm.clone(), scene: Scene::default() });
            }
            if l.floor().is_some() || l == Look::Clad {
                // Floors have no light of their own; they look at their picture twice instead.
                rooms = Some(Rooms { glow: color.clone(), orm: orm.clone(), scene: Scene::default() });
            }
            if l == Look::Skylight {
                mat.reflectance = 0.9;
            }
        }
        if let Some(c) = cue_color(l) {
            mat.base_color = Color::LinearRgba(c);
        }
        if let Some(c) = neon_color(l) {
            mat.base_color = Color::LinearRgba(c * 0.8);
        }
        if matches!(l, Look::Net | Look::Grate) {
            mat.alpha_mode = AlphaMode::Mask(0.42);
            mat.cull_mode = None;
            mat.double_sided = true;
            mat.metallic = if l == Look::Grate { 0.7 } else { 0.0 };
        }
        if l == Look::Pane {
            mat.base_color = Color::linear_rgba(0.55, 0.70, 0.74, 0.16);
            mat.alpha_mode = AlphaMode::Blend;
            mat.perceptual_roughness = 0.05;
            mat.reflectance = 0.85;
        }
        if l == Look::Contact {
            mat.unlit = true;
            mat.alpha_mode = AlphaMode::Blend;
            mat.depth_bias = 40.0;
        }
        if l == Look::Pool {
            mat.unlit = true;
            mat.alpha_mode = AlphaMode::Add;
            mat.depth_bias = 40.0;
            mat.fog_enabled = false;
            mat.base_color = Color::BLACK;
        }
        if let Some(c) = lamp_glow(l) {
            mat.base_color = Color::LinearRgba(c);
            mat.emissive = LinearRgba { alpha: 1.0, ..c * LAMP };
        }
        if l == Look::Holo {
            // Nothing but light: added to whatever is behind it.
            mat = StandardMaterial { base_color: Color::BLACK, base_color_texture: mat.emissive_texture.take(), unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, double_sided: true, ..default() };
        }
        if matches!(l, Look::Marble | Look::Wood) {
            mat.reflectance = 0.35;
        }
        if matches!(l, Look::Shop | Look::Vista) {
            mat.perceptual_roughness = 0.06;
            mat.reflectance = 0.9;
            // It paints everything itself; the pictures are only there because the others
            // have some.
            let any = handles[0].1[2].clone();
            rooms = Some(Rooms { glow: any.clone(), orm: any, scene: Scene::default() });
        }
        if let Some(extension) = rooms {
            let m = FacadeMaterial { base: mat, extension };
            match set.facades.get(&l).cloned() {
                Some(h) => drop(facades.insert(&h, m)),
                None => {
                    set.facades.insert(l, facades.add(m));
                }
            }
        } else {
            if l.outdoor() {
                let m = OutdoorMaterial { base: mat.clone(), extension: default() };
                match set.outdoor.get(&l).cloned() {
                    Some(h) => drop(outdoor.insert(&h, m)),
                    None => {
                        set.outdoor.insert(l, outdoor.add(m));
                    }
                }
            }
            match set.plain.get(&l).cloned() {
                Some(h) => drop(plain.insert(&h, mat)),
                None => {
                    set.plain.insert(l, plain.add(mat));
                }
            }
        }
    }
}

#[derive(Default)]
struct Batch {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    tan: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Batch {
    /// `t` and `b` point along the texture's u and v.
    fn quad(&mut self, p: [Vec3; 4], n: Vec3, (t, b): (Vec3, Vec3), uv: [Vec2; 4], c: Vec3) {
        let hand = if n.cross(t).dot(b) >= 0.0 { 1.0 } else { -1.0 };
        let first = self.pos.len() as u32;
        for k in 0..4 {
            self.pos.push(p[k].to_array());
            self.nor.push(n.to_array());
            self.tan.push([t.x, t.y, t.z, hand]);
            self.uv.push(uv[k].to_array());
            self.col.push([c.x, c.y, c.z, 1.0]);
        }
        self.idx.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    /// A corner cut off, or any other small triangle, facing `n`.
    fn tri(&mut self, p: [Vec3; 3], n: Vec3, uv: Vec2, c: Vec3) {
        let first = self.pos.len() as u32;
        let t = n.any_orthonormal_vector();
        for q in p {
            self.pos.push(q.to_array());
            self.nor.push(n.to_array());
            self.tan.push([t.x, t.y, t.z, 1.0]);
            self.uv.push(uv.to_array());
            self.col.push([c.x, c.y, c.z, 1.0]);
        }
        let out = (p[1] - p[0]).cross(p[2] - p[0]).dot(n) > 0.0;
        self.idx.extend(if out { [first, first + 1, first + 2] } else { [first, first + 2, first + 1] });
    }

    fn append(&mut self, b: Batch) {
        let first = self.pos.len() as u32;
        self.pos.extend(b.pos);
        self.nor.extend(b.nor);
        self.tan.extend(b.tan);
        self.uv.extend(b.uv);
        self.col.extend(b.col);
        self.idx.extend(b.idx.iter().map(|i| i + first));
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tan)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    /// Always drawn, casts shadows.
    Main,
    /// Small things that fade out with distance.
    Detail,
    /// Far scenery beyond the playable area.
    Far,
}

fn layer(s: &Solid) -> Layer {
    let size = s.half.max_element();
    match s.role {
        Role::Decor if size > 14.0 && s.surface.is_facade() => Layer::Far,
        Role::Ground | Role::Building => Layer::Main,
        Role::Route => Layer::Main,
        Role::Prop if size > 4.5 => Layer::Main,
        Role::Decor if size > 9.0 => Layer::Main,
        _ => Layer::Detail,
    }
}

type Key = (i32, i32, Layer, Look);

/// Chunk edge in metres. Big enough to keep draw calls low, small enough to cull.
fn chunk(l: Layer) -> f32 {
    match l {
        Layer::Far => 700.0,
        Layer::Main | Layer::Detail => cells::CELL,
    }
}

/// How much of a block's edges is taken off, metres. A little on everything, so that
/// edges catch the light the way real ones do.
fn bevel(s: &Solid) -> f32 {
    let least = s.half.min_element();
    // In a room there are thousands of small things, and their edges are never in the sun.
    if matches!(s.part, Part::Inside(_)) && s.half.max_element() < 0.6 {
        return 0.0;
    }
    if s.shape != Shape::Box || s.role == Role::Ground || least < 0.05 || matches!(s.surface, Surface::Sign | Surface::Plate | Surface::Net | Surface::Grate | Surface::Pane | Surface::Asphalt | Surface::Sidewalk | Surface::Crates | Surface::Water) {
        0.0
    } else if s.surface.is_facade() {
        0.14
    } else {
        (least * 0.22).min(0.05)
    }
}

/// The strips along the edges of a block, and the triangles where they meet.
fn edges(batches: &mut BTreeMap<Key, Batch>, s: &Solid, key: Key, color: Vec3, scale: f32) {
    let b = bevel(s);
    if b <= 0.0 {
        return;
    }
    let turn = Mat3::from_quat(s.rot);
    let axis = |i: usize, v: f32| {
        let mut a = Vec3::ZERO;
        a[i] = v;
        a
    };
    let hidden = |y: f32| y < 0.0 && s.center.y - s.half.y < 0.5;
    // Corners of a house are plain posts, and its rim a coping.
    let (key, color, scale) = if s.surface.is_facade() { ((key.0, key.1, key.2, Look::Paint), if s.surface == Surface::FacadeGlass { Vec3::splat(0.34) } else { Vec3::splat(0.62) }, scale_of(Look::Paint)) } else { (key, color, scale) };
    let batch = batches.entry(key).or_default();
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        for (si, sj) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0f32)] {
            let y = if i == 1 { si } else if j == 1 { sj } else { 0.0 };
            if hidden(y) {
                continue;
            }
            let (one, two) = (axis(i, si * s.half[i]) + axis(j, sj * (s.half[j] - b)), axis(i, si * (s.half[i] - b)) + axis(j, sj * s.half[j]));
            let long = axis(k, s.half[k] - b);
            let n = (axis(i, si) + axis(j, sj)).normalize();
            let mut p = [one - long, one + long, two + long, two - long];
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(n) < 0.0 {
                p.swap(1, 3);
            }
            let at = |q: Vec3| Vec2::new((q + s.center)[k], (q + s.center)[i] + (q + s.center)[j]) / scale;
            batch.quad(p.map(|q| s.center + turn * q), turn * n, (turn * axis(k, 1.0), turn * n.cross(axis(k, 1.0))), p.map(at), color);
        }
    }
    for c in 0..8 {
        let g = Vec3::new(if c & 1 == 0 { -1.0 } else { 1.0 }, if c & 2 == 0 { -1.0 } else { 1.0 }, if c & 4 == 0 { -1.0 } else { 1.0 });
        if hidden(g.y) {
            continue;
        }
        let inner = s.half - b;
        let p = [0, 1, 2].map(|i| g * (inner + axis(i, b)));
        batch.tri(p.map(|q| s.center + turn * q), turn * g.normalize(), (s.center.xy() + p[0].xy()) / scale, color);
    }
}

/// Relief on the walls of houses, lined up with their windows: fins on glass, piers on
/// concrete, courses of stone on brick, joints on panels, and a coping round the roof.
/// Nothing here is thicker than a hand, and nobody can bump into it.
fn relief(batches: &mut BTreeMap<Key, Batch>, s: &Solid) {
    if !s.surface.is_facade() || s.shape != Shape::Box || s.rot != Quat::IDENTITY || layer(s) == Layer::Far || s.half.min_element() < 1.5 {
        return;
    }
    let (look, _, _) = style(s.surface, s.tint);
    let mut bar = |center: Vec3, half: Vec3, stuff: Look, shade: f32| {
        let size = chunk(Layer::Detail);
        let key = ((center.x / size).floor() as i32, (center.z / size).floor() as i32, Layer::Detail, stuff);
        let batch = batches.entry(key).or_default();
        let scale = scale_of(stuff);
        for i in 0..3 {
            for g in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[i] = g;
                // The side against the wall is never seen, nor the ends of long bars.
                let out = (center - s.center) * Vec3::new(1.0, 0.0, 1.0);
                let inward = i != 1 && n.dot(out) < 0.0 && (out[i].abs() - s.half[i]).abs() < 0.4;
                if inward {
                    continue;
                }
                let (u, v) = (if i == 0 { Vec3::Z } else { Vec3::X }, if i == 1 { Vec3::Z } else { Vec3::Y });
                let (hu, hv) = (u * half, v * half);
                let c = center + n * half;
                let mut p = [c - hu - hv, c + hu - hv, c + hu + hv, c - hu + hv];
                if (p[1] - p[0]).cross(p[2] - p[0]).dot(n) < 0.0 {
                    p.swap(1, 3);
                }
                batch.quad(p, n, (u, -v), p.map(|q| Vec2::new(q.dot(u), -q.dot(v)) / scale), Vec3::splat(shade));
            }
        }
    };
    let (roof, foot) = (s.center.y + s.half.y, (s.center.y - s.half.y).max(0.0));
    let storey = FACADE_M.y / 8.0;
    let tall = roof - foot;
    for side in 0..4 {
        let (axis, g) = (if side < 2 { 0 } else { 2 }, if side % 2 == 0 { -1.0f32 } else { 1.0 });
        let along = 2 - axis;
        let wide = s.half[along] * 2.0;
        let cells = (wide / (FACADE_M.x / 8.0)).round().max(1.0) as i32;
        let place = |a: f32, y: f32, deep: f32| {
            let mut p = s.center;
            p[axis] += g * (s.half[axis] + deep);
            p[along] += a;
            p.y = y;
            p
        };
        let size = |a: f32, y: f32, deep: f32| {
            let mut h = Vec3::splat(deep);
            h[along] = a;
            h.y = y;
            h
        };
        let line = |i: i32| (i as f32 / cells as f32 - 0.5) * wide;
        let mid = foot + tall * 0.5;
        match look {
            Look::Glass => {
                for i in 1..cells {
                    bar(place(line(i), mid, 0.045), size(0.030, tall * 0.5 - 0.15, 0.045), Look::Steel, 0.50);
                }
                // Every fourth floor a heavier transom.
                let mut y = roof - storey * 4.0;
                while y > foot + 2.0 {
                    bar(place(0.0, y, 0.055), size(wide * 0.5 - 0.15, 0.075, 0.055), Look::Steel, 0.42);
                    y -= storey * 4.0;
                }
            }
            Look::Concrete => {
                for i in (0..=cells).step_by(2).filter(|i| *i > 0 && *i < cells) {
                    bar(place(line(i), mid, 0.060), size(0.21, tall * 0.5 - 0.15, 0.060), Look::Paint, 0.60);
                }
            }
            Look::Brick => {
                let mut y = roof - storey;
                while y > foot + 2.0 {
                    bar(place(0.0, y, 0.045), size(wide * 0.5 - 0.02, 0.085, 0.045), Look::Paint, 0.58);
                    y -= storey * 3.0;
                }
            }
            _ => {
                let mut y = roof - storey * 2.0;
                while y > foot + 2.0 {
                    bar(place(0.0, y, 0.025), size(wide * 0.5 - 0.15, 0.035, 0.025), Look::Steel, 0.36);
                    y -= storey * 2.0;
                }
            }
        }
        // Coping: a lip right at the edge of the roof, clear of the lights below it.
        bar(place(0.0, roof - 0.215, 0.040), size(wide * 0.5 + 0.04, 0.065, 0.040), Look::Paint, if look == Look::Glass { 0.40 } else { 0.72 });
    }
}

/// The way a roof is laid, in the top three bits, and a number of its own below them;
/// see `laid` in the shader. Pale roofs are concrete, membrane or mastic, dark ones gravel,
/// rolls of bitumen or mastic.
fn laid(look: Look, index: u64) -> u8 {
    let mut r = Rng::new(index ^ 0x0700_F1E5);
    let kinds: &[u8] = if look == Look::RoofLight { &[3, 3, 3, 4, 5] } else { &[1, 1, 1, 2, 2, 5] };
    kinds[r.below(kinds.len())] << 5 | r.below(32) as u8
}

/// A stack of containers, each side in strips one container wide.
fn stack(batches: &mut BTreeMap<Key, Batch>, s: &Solid, index: usize, key: Key) {
    let mut r = Rng::new(index as u64 ^ 0x00C2_A7E5);
    let batch = batches.entry(key).or_default();
    let box_ = textures::CRATE;
    let (lo, hi) = s.aabb();
    // Long side along the longer way.
    let along = if s.half.x >= s.half.z { 0 } else { 2 };
    let across = 2 - along;
    let rows = ((hi.y - lo.y) / box_.y).round().max(1.0);
    for (axis, wide, ends) in [(across, along, false), (along, across, true)] {
        let n = (s.half[wide] * 2.0 / if ends { box_.z } else { box_.x }).round().max(1.0) as i32;
        for g in [-1.0f32, 1.0] {
            let mut normal = Vec3::ZERO;
            normal[axis] = g;
            // To the right, seen from outside.
            let right = Vec3::Y.cross(normal);
            for k in 0..n {
                let (a, b) = (k as f32 / n as f32 * 2.0 - 1.0, (k + 1) as f32 / n as f32 * 2.0 - 1.0);
                let at = |e: f32, y: f32| {
                    let mut p = s.center + normal * s.half[axis] + right * (e * s.half[wide]);
                    p.y = y;
                    p
                };
                let (u0, u1) = if ends { let e = r.below(5) as f32; (0.5 + e * 0.1, 0.6 + e * 0.1) } else { (0.0, 0.5) };
                let v = r.below(8) as f32 / 8.0;
                let low = v + rows / 8.0;
                batch.quad([at(a, lo.y), at(b, lo.y), at(b, hi.y), at(a, hi.y)], normal, (right, -Vec3::Y), [Vec2::new(u0, low), Vec2::new(u1, low), Vec2::new(u1, v), Vec2::new(u0, v)], Vec3::ONE);
            }
        }
    }
    // Their tops: the same ribs, seen from above.
    let (n, m) = ((s.half[along] * 2.0 / box_.x).round().max(1.0) as i32, (s.half[across] * 2.0 / box_.z).round().max(1.0) as i32);
    let (mut u, mut w) = (Vec3::ZERO, Vec3::ZERO);
    (u[along], w[across]) = (1.0, 1.0);
    for i in 0..n {
        for j in 0..m {
            let at = |a: f32, b: f32| {
                let mut p = s.center + u * ((i as f32 + a) / n as f32 * 2.0 - 1.0) * s.half[along] + w * ((j as f32 + b) / m as f32 * 2.0 - 1.0) * s.half[across];
                p.y = hi.y;
                p
            };
            let v = r.below(8) as f32 / 8.0;
            let mut p = [at(0.0, 1.0), at(1.0, 1.0), at(1.0, 0.0), at(0.0, 0.0)];
            let mut t = [Vec2::new(0.0, v + 0.125), Vec2::new(0.5, v + 0.125), Vec2::new(0.5, v), Vec2::new(0.0, v)];
            if (p[1] - p[0]).cross(p[2] - p[0]).y < 0.0 {
                p.swap(1, 3);
                t.swap(1, 3);
            }
            batch.quad(p, Vec3::Y, (u, -w), t, Vec3::splat(0.8));
        }
    }
}

/// What a shop front has in common with the shader that looks through its glass, metres.
const HEAD: f32 = 0.46;

/// The front of a shop: a sheet of glass set back in a frame of metal, a plinth below, a
/// band for the name above, and a door. From further off the glass alone, on which the
/// shader draws the rest.
fn shop(batches: &mut BTreeMap<Key, Batch>, s: &Solid, grade: Grade, (cx, cz, lay): (i32, i32, Layer)) {
    let thin = if s.half.x < s.half.z { 0 } else { 2 };
    let along = 2 - thin;
    let (wide, tall) = (s.half[along] * 2.0, s.half.y * 2.0);
    let bays = (wide / 1.12).round().max(2.0);
    let own = s.tint.clamp(0.0, 0.999);
    let door = ((own * 977.0).fract() * bays).floor();
    let mut unit = Vec3::ZERO;
    unit[along] = 1.0;
    let mut out = Vec3::ZERO;
    out[thin] = 1.0;
    let foot = s.center.y - s.half.y;
    // Both ways, for the shop does not know which side the street is on; the other side is
    // in the wall.
    for g in [-1.0f32, 1.0] {
        let n = out * g;
        let right = Vec3::Y.cross(n);
        // Counted from the left as one stands before it. What the shader is told is no
        // colour, and rays would take it for one.
        let from_left = if right.dot(unit) > 0.0 { door } else { bays - 1.0 - door };
        let told = if grade == Grade::Ray { Vec3::ONE } else { Vec3::new(wide, own, from_left + bays * 16.0) };
        let at = |u: f32, y: f32| s.center + right * (u - wide * 0.5) + Vec3::Y * (foot + y - s.center.y) - n * 0.005;
        let top = tall - HEAD * 0.5;
        let b = batches.entry((cx, cz, lay, Look::Shop)).or_default();
        // Metres to the right and down from the head of the glass; how wide, what is sold,
        // and which bay is the door.
        let uv = [Vec2::new(0.0, tall - HEAD), Vec2::new(wide, tall - HEAD), Vec2::new(wide, -HEAD * 0.5), Vec2::new(0.0, -HEAD * 0.5)];
        b.quad([at(0.0, 0.0), at(wide, 0.0), at(wide, top), at(0.0, top)], n, (right, Vec3::NEG_Y), uv, told);
    }
    // The band above is there at any distance, and so is what rays see of it.
    const BANDS: [Vec3; 6] = [Vec3::new(0.030, 0.032, 0.036), Vec3::new(0.035, 0.070, 0.055), Vec3::new(0.110, 0.030, 0.030), Vec3::new(0.030, 0.045, 0.085), Vec3::new(0.300, 0.280, 0.240), Vec3::new(0.120, 0.080, 0.050)];
    let band = BANDS[((own * 311.0).fract() * BANDS.len() as f32) as usize % BANDS.len()];
    let mut bar = |look: Look, color: Vec3, u: [f32; 2], y: [f32; 2], deep: f32| {
        let mut half = Vec3::splat(s.half[thin] * deep);
        half[along] = (u[1] - u[0]) * 0.5;
        half.y = (y[1] - y[0]) * 0.5;
        let c = s.center + unit * ((u[0] + u[1]) * 0.5 - wide * 0.5) + Vec3::Y * (foot + (y[0] + y[1]) * 0.5 - s.center.y);
        let b = batches.entry((cx, cz, lay, look)).or_default();
        for axis in 0..3 {
            for g in [-1.0f32, 1.0] {
                if axis == 1 && g < 0.0 && y[0] < 0.05 {
                    continue;
                }
                let mut n = Vec3::ZERO;
                n[axis] = g;
                let (p, q) = (if axis == 0 { Vec3::Z } else { Vec3::X }, if axis == 1 { Vec3::Z } else { Vec3::Y });
                let (hp, hq) = (p * half, q * half);
                let m = c + n * half;
                let mut v = [m - hp - hq, m + hp - hq, m + hp + hq, m - hp + hq];
                if (v[1] - v[0]).cross(v[2] - v[0]).dot(n) < 0.0 {
                    v.swap(1, 3);
                }
                b.quad(v, n, (p, -q), v.map(|w| Vec2::new(w.dot(p), -w.dot(q)) / scale_of(look)), color);
            }
        }
    };
    bar(Look::Paint, band, [0.0, wide], [tall - HEAD, tall], 1.0);
    if grade != Grade::Fine {
        return;
    }
    let metal = if own > 0.35 { Vec3::splat(0.055) } else { Vec3::new(0.42, 0.42, 0.43) };
    let bay = wide / bays;
    let head = tall - HEAD;
    // Jambs, and a thin lip below the band that throws its shadow on the glass.
    bar(Look::Steel, metal, [0.0, 0.075], [0.0, head], 1.0);
    bar(Look::Steel, metal, [wide - 0.075, wide], [0.0, head], 1.0);
    bar(Look::Steel, metal, [0.0, wide], [head - 0.05, head], 1.25);
    // Plinth on either side of the door, and the bars between the panes.
    let from = door * bay;
    for u in [[0.075, from], [from + bay, wide - 0.075]] {
        if u[1] - u[0] > 0.12 {
            bar(Look::Paint, band * 0.8 + Vec3::splat(0.02), u, [0.0, 0.36], 0.9);
            bar(Look::Steel, metal, u, [0.36, 0.40], 1.1);
        }
    }
    for k in 1..bays as i32 {
        let u = k as f32 * bay;
        bar(Look::Steel, metal, [u - 0.024, u + 0.024], [0.0, head], 0.72);
    }
    // The door: its own frame, a transom, and a long handle.
    let (l, r) = (from.max(0.075), (from + bay).min(wide - 0.075));
    bar(Look::Steel, metal, [l, r], [0.0, 0.13], 0.72);
    bar(Look::Steel, metal, [l, r], [2.14, 2.20], 0.72);
    bar(Look::Steel, Vec3::splat(0.62), [r - 0.17, r - 0.14], [0.82, 1.52], 1.45);
}

fn emit(batches: &mut BTreeMap<Key, Batch>, s: &Solid, index: usize, grade: Grade) {
    // For the eyes there is one sea; rays have it in pieces. Rooftop pools (y >= 0) always draw.
    if s.role == Role::Hidden || grade.skips(s) || (s.surface == Surface::Water && s.center.y < 0.0 && grade != Grade::Ray) {
        return;
    }
    let lay = layer(s);
    let size = chunk(lay);
    let (cx, cz) = ((s.center.x / size).floor() as i32, (s.center.z / size).floor() as i32);
    let (look, color, scale) = style(s.surface, s.tint);
    if s.surface == Surface::Crates {
        return stack(batches, s, index, (cx, cz, lay, look));
    }
    if s.surface == Surface::Shop {
        return shop(batches, s, grade, (cx, cz, lay));
    }
    let facade = s.surface.is_facade();
    // Offset facades by whole windows so lit patterns differ per building.
    let mut r = Rng::new(index as u64);
    let shift = Vec2::new(r.below(8) as f32, r.below(8) as f32) / 8.0;
    let r3 = Mat3::from_quat(s.rot);
    let fine = grade == Grade::Fine;
    if fine {
        edges(batches, s, (cx, cz, lay, look), color, scale);
    }
    let off = if fine { bevel(s) } else { 0.0 };
    let half = if grade == Grade::Ray { s.half - bevel(s) * 0.5 } else { s.half };
    match s.shape {
        Shape::Box => {
            for axis in 0..3 {
                for sign in [-1.0f32, 1.0] {
                    let mut n = Vec3::ZERO;
                    n[axis] = sign;
                    let wn = r3 * n;
                    // Undersides at ground level are never seen.
                    if (s.role == Role::Ground || (s.surface == Surface::Water && s.center.y < 0.0)) && axis != 1 || (sign < 0.0 && axis == 1 && s.center.y - s.half.y < 0.5) {
                        continue;
                    }
                    let (ua, va) = match axis {
                        0 => (Vec3::Z * -sign, Vec3::Y),
                        1 => (Vec3::X, Vec3::Z * -sign),
                        _ => (Vec3::X * sign, Vec3::Y),
                    };
                    let (hu, hv) = ((ua.abs() * half).element_sum(), (va.abs() * half).element_sum());
                    let c = n * half;
                    let p = [c - ua * hu - va * hv, c + ua * hu - va * hv, c + ua * hu + va * hv, c - ua * hu + va * hv];
                    let top = facade && axis == 1;
                    // Billboards have art on their two broad faces only.
                    let atlas = matches!(s.surface, Surface::Sign | Surface::Plate);
                    let art = atlas && s.half[axis] == s.half.min_element();
                    let slab = matches!(s.surface, Surface::Concrete | Surface::White) && matches!(s.part, Part::City | Part::Clutter);
                    let (look, color, scale) = if slab && wn.y > 0.93 && hu.min(hv) > 0.95 {
                        // Large enough to walk about on: poured like a roof, not painted.
                        (Look::RoofLight, Vec3::ONE, scale_of(Look::RoofLight))
                    } else if slab && s.surface == Surface::White && axis != 1 && hu.min(hv) > 1.1 {
                        // A white wall is finished smooth: no board marks, no runs of dirt.
                        (Look::Plaster, color, scale_of(Look::Plaster))
                    } else if slab && s.rot == Quat::IDENTITY && axis != 1 && hu.min(hv) > 1.1 && grade == Grade::Fine {
                        // And a wall of that size shows the boards it was cast between.
                        (Look::Clad, color, scale_of(Look::Clad))
                    } else if top {
                        let l = if s.tint > 0.45 { Look::RoofLight } else { Look::RoofDark };
                        (l, Vec3::ONE, scale_of(l))
                    } else if atlas && !art {
                        (Look::Steel, Vec3::splat(0.12), scale_of(Look::Steel))
                    } else {
                        (look, color, scale)
                    };
                    let mut dirs = (r3 * ua, r3 * -va);
                    let uv = if art && s.surface == Surface::Sign {
                        let k = ((s.tint * textures::SIGNS as f32) as usize).min(textures::SIGNS - 1);
                        let o = Vec2::new((k % 4) as f32 * 0.25, (k / 4) as f32 * 0.25);
                        [Vec2::new(0.0, 0.25), Vec2::new(0.25, 0.25), Vec2::new(0.25, 0.0), Vec2::ZERO].map(|q| q + o)
                    } else if art {
                        let k = ((s.tint * 8.0) as usize).min(7);
                        let o = Vec2::new((k % 2) as f32 * 0.5, (k / 2) as f32 * 0.25);
                        [Vec2::new(0.0, 0.25), Vec2::new(0.5, 0.25), Vec2::new(0.5, 0.0), Vec2::ZERO].map(|q| q + o)
                    } else if facade && !top {
                        // Fit whole windows across the wall; floors count from the top so
                        // roof lines are always clean.
                        let cells = (hu * 2.0 / (FACADE_M.x / 8.0)).round().max(1.0) / 8.0;
                        let h = hv * 2.0 / FACADE_M.y;
                        let o = shift + Vec2::new(axis as f32 * 0.25 + (sign + 1.0) * 0.125, 0.0);
                        [Vec2::new(0.0, h), Vec2::new(cells, h), Vec2::new(cells, 0.0), Vec2::ZERO].map(|q| q + o)
                    } else {
                        // World-aligned so neighbouring pieces line up.
                        dirs = (r3 * ua.abs(), r3 * -va.abs());
                        let w = |q: Vec3| {
                            let q = if s.rot == Quat::IDENTITY { q + s.center } else { q };
                            Vec2::new(q.dot(ua.abs()), -q.dot(va.abs())) / scale
                        };
                        [w(p[0]), w(p[1]), w(p[2]), w(p[3])]
                    };
                    // What the edges took is missing here, picture and all.
                    let (iu, iv) = (off / (hu * 2.0).max(0.01), off / (hv * 2.0).max(0.01));
                    let within = |q: [Vec2; 4]| {
                        let (du, dv) = ((q[1] - q[0]) * iu, (q[3] - q[0]) * iv);
                        [q[0] + du + dv, q[1] - du + dv, q[2] - du - dv, q[3] + du - dv]
                    };
                    let inner = [p[0] + ua * off + va * off, p[1] - ua * off + va * off, p[2] - ua * off - va * off, p[3] + ua * off - va * off];
                    let b = batches.entry((cx, cz, lay, look)).or_default();
                    b.quad(inner.map(|q| s.center + r3 * q), wn, dirs, within(uv), color);
                    if facade && !top {
                        // The habits of the house: a number, whether people live there, and
                        // what kind of lamps they have; see the shader.
                        let mut r = Rng::new(index as u64 ^ 0x7E11_0A57);
                        let homes = match look {
                            Look::Brick => r.chance(0.75),
                            Look::Concrete => r.chance(0.55),
                            Look::Panel => r.chance(0.15),
                            _ => false,
                        };
                        let code = r.below(32) as u8 | (homes as u8) << 5 | (r.below(4) as u8) << 6;
                        b.col.iter_mut().rev().take(4).for_each(|c| c[3] = code as f32 / 255.0);
                    }
                    if look == Look::Clad {
                        let own = Rng::new(index as u64 ^ 0x51AB).below(32) as u8;
                        b.col.iter_mut().rev().take(4).for_each(|c| c[3] = own as f32 / 255.0);
                    }
                    if look.is_roof() {
                        // How this roof is laid travels where nobody looks: in the alpha.
                        let code = laid(look, index as u64);
                        b.col.iter_mut().rev().take(4).for_each(|c| c[3] = code as f32 / 255.0);
                    }
                }
            }
        }
        Shape::Cylinder => {
            let (rad, h) = (s.half.x, s.half.y);
            let sides = grade.sides(rad);
            let b = batches.entry((cx, cz, lay, look)).or_default();
            let at = |k: usize| {
                let a = k as f32 / sides as f32 * TAU;
                Vec3::new(a.cos(), 0.0, a.sin())
            };
            for k in 0..sides {
                let (d0, d1) = (at(k), at(k + 1));
                let base = b.pos.len() as u32;
                for (d, y) in [(d1, -h), (d0, -h), (d0, h), (d1, h)] {
                    let u = if d == d0 { k } else { k + 1 } as f32 / sides as f32 * (TAU * rad / scale).max(1.0).round();
                    b.pos.push((s.center + r3 * (d * rad + Vec3::Y * y)).to_array());
                    b.nor.push((r3 * d).to_array());
                    let t = r3 * Vec3::new(-d.z, 0.0, d.x);
                    b.tan.push([t.x, t.y, t.z, if (r3 * d).cross(t).dot(r3 * Vec3::Y) >= 0.0 { 1.0 } else { -1.0 }]);
                    b.uv.push([u, y / scale]);
                    b.col.push([color.x, color.y, color.z, 1.0]);
                }
                b.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                for sign in [-1.0f32, 1.0] {
                    let c = Vec3::Y * h * sign;
                    let base = b.pos.len() as u32;
                    let (e, f) = if sign > 0.0 { (d1, d0) } else { (d0, d1) };
                    for q in [c, c + e * rad, c + f * rad] {
                        b.pos.push((s.center + r3 * q).to_array());
                        b.nor.push((r3 * Vec3::Y * sign).to_array());
                        let t = r3 * Vec3::X;
                        b.tan.push([t.x, t.y, t.z, -sign]);
                        b.uv.push([q.x / scale, q.z / scale]);
                        b.col.push([color.x, color.y, color.z, 1.0]);
                    }
                    b.idx.extend([base, base + 1, base + 2]);
                }
            }
        }
    }
}

/// Something small on its own, with its place: hidden when far away.
#[derive(Component)]
pub struct Detail(Vec2);

/// Whole pieces come and go at a range where they are a few pixels tall and already
/// softened by haze.
pub fn lod(quality: Res<crate::graphics::Quality>, cam: Query<&Transform, With<crate::player::MainCamera>>, mut q: Query<(&Detail, &mut Visibility)>) {
    let Ok(cam) = cam.single() else { return };
    let eye = Vec2::new(cam.translation.x, cam.translation.z);
    for (d, mut v) in &mut q {
        let near = eye.distance(d.0) < quality.detail;
        v.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Soft dark skirt where something meets the roof it stands on. Baked rather
/// than screen-space: Bevy's contact shadows speckle walls lit at a shallow angle.
fn contact(batches: &mut BTreeMap<Key, Batch>, s: &Solid, grade: Grade) {
    let fine = grade == Grade::Fine;
    if !fine && s.role != Role::Building && s.half.max_element() < 1.2 {
        return;
    }
    let low = s.center.y - s.half.y;
    let (base, reach, dark) = match s.role {
        // Towers are sunk half a metre into the roof below.
        Role::Building if low > 2.0 => (low + 0.5, 1.5, 0.50),
        Role::Prop | Role::Hidden if s.rot == Quat::IDENTITY && s.half.y > 0.12 && s.half.max_element() < 4.5 => (low, 0.25 + s.half.y.min(1.2) * 0.4, 0.55),
        _ => return,
    };
    let size = chunk(Layer::Detail);
    let key = ((s.center.x / size).floor() as i32, (s.center.z / size).floor() as i32, Layer::Detail, Look::Contact);
    let b = batches.entry(key).or_default();
    let c = Vec3::new(s.center.x, base + 0.014, s.center.z);
    let round = s.shape == Shape::Cylinder;
    let n = if !round { 4 } else if fine { 16 } else { 8 };
    // Corner k of the footprint, grown by `r`.
    let at = |k: usize, r: f32| {
        if round {
            let a = k as f32 / n as f32 * TAU;
            c + Vec3::new(a.cos(), 0.0, a.sin()) * (s.half.x + r)
        } else {
            let (x, z) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][k % 4];
            c + Vec3::new(x * (s.half.x + r), 0.0, z * (s.half.z + r))
        }
    };
    for k in 0..n {
        // Two bands approximate a smooth falloff.
        let bands: &[(f32, f32, f32, f32)] = if fine { &[(0.0, 0.35, 1.0, 0.36), (0.35, 1.0, 0.36, 0.0)] } else { &[(0.0, 0.8, 0.75, 0.0)] };
        for (r0, r1, a0, a1) in bands.iter().map(|b| (b.0 * reach, b.1 * reach, b.2 * dark, b.3 * dark)) {
            let i = b.pos.len() as u32;
            for (p, a) in [(at(k, r0), a0), (at(k + 1, r0), a0), (at(k + 1, r1), a1), (at(k, r1), a1)] {
                b.pos.push(p.to_array());
                b.nor.push([0.0, 1.0, 0.0]);
                b.tan.push([1.0, 0.0, 0.0, -1.0]);
                b.uv.push([0.0, 0.0]);
                b.col.push([0.01, 0.015, 0.03, a]);
            }
            b.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    }
}

/// Glow without texture: corners with a brightness each.
fn glow_quad(batches: &mut BTreeMap<Key, Batch>, p: [Vec3; 4], k: [f32; 4]) {
    let size = chunk(Layer::Main);
    let c = (p[0] + p[2]) * 0.5;
    let b = batches.entry(((c.x / size).floor() as i32, (c.z / size).floor() as i32, Layer::Main, Look::Pool)).or_default();
    let i = b.pos.len() as u32;
    let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
    for (p, k) in p.into_iter().zip(k) {
        b.pos.push(p.to_array());
        b.nor.push(n.to_array());
        b.tan.push([1.0, 0.0, 0.0, 1.0]);
        b.uv.push([0.0, 0.0]);
        b.col.push([k, k, k, 1.0]);
    }
    b.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
}

/// Street light climbing the bottom of a building.
fn wall_wash(batches: &mut BTreeMap<Key, Batch>, s: &Solid) {
    if s.role != Role::Building || s.center.y - s.half.y > 1.0 || s.rot != Quat::IDENTITY {
        return;
    }
    let (c, h) = (Vec3::new(s.center.x, 0.0, s.center.z), s.half + Vec3::splat(0.05));
    let top = (s.center.y + s.half.y).min(26.0);
    for (n, t) in [(Vec3::X, Vec3::NEG_Z), (Vec3::NEG_X, Vec3::Z), (Vec3::Z, Vec3::X), (Vec3::NEG_Z, Vec3::NEG_X)] {
        let (out, along) = (c + n * h, t * h);
        // Three bands approximate the falloff with height.
        for (y0, y1, a, b) in [(0.0, 0.18, 0.55, 0.30), (0.18, 0.48, 0.30, 0.10), (0.48, 1.0, 0.10, 0.0)] {
            let (lo, hi) = (Vec3::Y * y0 * top, Vec3::Y * y1 * top);
            glow_quad(batches, [out - along + lo, out + along + lo, out + along + hi, out - along + hi], [a, a, b, b]);
        }
    }
}

pub fn spawn_city(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &CityMaterials, city: &City, cleared: bool) {
    let began = std::time::Instant::now();
    let legacy = city.mode == shared::GameMode::Legacy;
    cells::spawn(commands, meshes, mats, city, cleared);
    let extra_meshes = if city.is_lava_map {
        holo::build(city)
    } else {
        shore::build(city.seed, city.mode).into_iter().chain(holo::build(city)).collect()
    };
    for (look, b) in extra_meshes {
        let mut e = commands.spawn((CityPart, crate::rays::NotForRays, Mesh3d(meshes.add(b.mesh())), Transform::IDENTITY, NotShadowCaster));
        cells::dress(&mut e, mats, look);
    }
    let mut batches = BTreeMap::new();
    for s in city.solids.iter().filter(|s| matches!(s.part, Part::City | Part::Hull(_))) {
        wall_wash(&mut batches, s);
    }
    let zip_surf = if legacy { Surface::RunnerYellow } else { Surface::RunnerCyan };
    for z in &city.features.zips {
        // Two-tone cable: bright enough to read from far away.
        let d = z.b - z.a;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
        let c = Solid::cylinder((z.a + z.b) * 0.5, 0.045, d.length() * 0.5, zip_surf, Role::Route).rotated(rot);
        emit(&mut batches, &c, 0, Grade::Fine);
    }
    // Climbable industrial steel lattice Trusses & Reborn yellow vertical climb pipes.
    for (ti, t) in city.features.trusses.iter().enumerate() {
        let side = Vec3::new(-t.normal.z, 0.0, t.normal.x);
        let center_y = t.base.y + t.height * 0.5;
        let out = t.normal * 0.14;
        if t.pipe {
            let p = Solid::cylinder(Vec3::new(t.base.x, center_y, t.base.z) + out, 0.10, t.height * 0.5, Surface::RunnerYellow, Role::Decor);
            emit(&mut batches, &p, ti, Grade::Plain);
            let mut y = t.base.y + 0.6;
            while y < t.base.y + t.height {
                let bracket = Solid::block(Vec3::new(t.base.x, y, t.base.z) + t.normal * 0.07, Vec3::new(0.06, 0.04, 0.08), Surface::Metal, Role::Decor)
                    .rotated(Quat::from_rotation_y(f32::atan2(-t.normal.z, t.normal.x)));
                emit(&mut batches, &bracket, ti, Grade::Plain);
                y += 1.6;
            }
        } else {
            let yaw = f32::atan2(-side.z, side.x);
            let rot = Quat::from_rotation_y(yaw);
            // Twin outer galvanized steel rails.
            for s in [-t.half_width, t.half_width] {
                let rail = Solid::block(Vec3::new(t.base.x, center_y, t.base.z) + out + side * s, Vec3::new(0.058, t.height * 0.5, 0.058), Surface::Metal, Role::Decor).rotated(rot).tinted(0.28);
                emit(&mut batches, &rail, ti, Grade::Fine);
            }
            // Horizontal rungs every 0.45 m for clear visual rhythm (Grade::Fine so Grade::Plain never culls them!).
            let mut y = t.base.y + 0.35;
            while y < t.base.y + t.height - 0.1 {
                let rung = Solid::block(Vec3::new(t.base.x, y, t.base.z) + out, Vec3::new(t.half_width, 0.036, 0.036), Surface::Metal, Role::Decor).rotated(rot).tinted(0.32);
                emit(&mut batches, &rung, ti, Grade::Fine);
                y += 0.45;
            }
            // Diagonal steel X-bracing bays every 1.4 m (crisp industrial lattice silhouette).
            let mut by = t.base.y;
            let bay = 1.4;
            while by + 0.5 < t.base.y + t.height {
                let top = (by + bay).min(t.base.y + t.height);
                let h = top - by;
                let a = Vec3::new(t.base.x, by, t.base.z) + out - side * t.half_width;
                let b = Vec3::new(t.base.x, top, t.base.z) + out + side * t.half_width;
                let d1 = b - a;
                let diag1 = Solid::block((a + b) * 0.5, Vec3::new(0.028, d1.length() * 0.5, 0.028), Surface::Metal, Role::Decor)
                    .rotated(Quat::from_rotation_arc(Vec3::Y, d1.normalize_or(Vec3::Y)))
                    .tinted(0.32);
                emit(&mut batches, &diag1, ti, Grade::Fine);
                if h > 0.8 {
                    let c = Vec3::new(t.base.x, by, t.base.z) + out + side * t.half_width;
                    let d = Vec3::new(t.base.x, top, t.base.z) + out - side * t.half_width;
                    let d2 = d - c;
                    let diag2 = Solid::block((c + d) * 0.5, Vec3::new(0.028, d2.length() * 0.5, 0.028), Surface::Metal, Role::Decor)
                        .rotated(Quat::from_rotation_arc(Vec3::Y, d2.normalize_or(Vec3::Y)))
                        .tinted(0.32);
                    emit(&mut batches, &diag2, ti, Grade::Fine);
                }
                by += bay;
            }
            // Standoff wall brackets + subtle amber/orange safety cap at top for readability.
            let cap = Solid::block(Vec3::new(t.base.x, t.base.y + t.height - 0.08, t.base.z) + out, Vec3::new(t.half_width + 0.05, 0.06, 0.09), Surface::RunnerOrange, Role::Decor).rotated(rot);
            emit(&mut batches, &cap, ti, Grade::Fine);
        }
    }
    if legacy && !city.is_lava_map {
        street::road(&mut batches, city.seed);
        street::pools(&mut batches);
    }
    for ((cx, cz, layer, look), b) in batches {
        let mut e = commands.spawn((CityPart, Mesh3d(meshes.add(b.mesh())), Transform::IDENTITY, NotShadowCaster));
        if look.special() {
            e.try_insert(MeshMaterial3d(mats.facades[&look].clone()));
        } else if let Some(m) = mats.outdoor.get(&look) {
            e.try_insert(MeshMaterial3d(m.clone()));
        } else {
            e.try_insert(MeshMaterial3d(mats.plain[&look].clone()));
        }
        if layer == Layer::Detail {
            e.try_insert(Detail(Vec2::new(cx as f32 + 0.5, cz as f32 + 0.5) * chunk(layer)));
        }
    }
    info!("city drawn up in {:.0} ms", began.elapsed().as_secs_f32() * 1000.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_stay_closed_when_their_edges_go() {
        // Free in the air, so that all sides are there: what faces out has to add up.
        for (surface, half) in [(Surface::Concrete, Vec3::new(1.0, 0.5, 2.0)), (Surface::FacadeGlass, Vec3::new(9.0, 20.0, 7.0)), (Surface::RunnerRed, Vec3::new(3.0, 0.08, 0.2))] {
            let s = Solid::block(Vec3::Y * 40.0, half, surface, Role::Prop);
            let mut b = BTreeMap::new();
            emit(&mut b, &s, 0, Grade::Fine);
            let mut volume = 0.0;
            for b in b.values() {
                for t in b.idx.chunks(3) {
                    let [p, q, r] = [t[0], t[1], t[2]].map(|i| Vec3::from(b.pos[i as usize]) - s.center);
                    volume += p.dot(q.cross(r)) / 6.0;
                }
            }
            let (whole, cut) = (half.x * half.y * half.z * 8.0, bevel(&s));
            // Twelve edges, each half a square of the cut.
            let want = whole - cut * cut * 0.5 * 4.0 * (half.element_sum() * 2.0 - 6.0 * cut) - cut.powi(3) * 8.0 * 5.0 / 6.0;
            assert!((volume - want).abs() < whole * 0.002 + 1e-4, "{surface:?}: {volume} of {want}");
        }
    }
}
