//! The runner as others see them: the skinned body and its clothes on a skeleton, moved
//! by `pose`, and whatever gear is worn on it. Used for other players, ghosts, one's own
//! shadow and one's own body.

use crate::bones::{self, ALL, BONES, Bone, Pose};
use crate::flesh::{PARTS, Part, Person, Piece, Skin as Cloth};
use crate::models::{self, Form, Layer, Paint, rod};
use crate::pose::{self, BAR};
pub use crate::pose::RigInput;
use crate::rays::{AlwaysForRays, NotForRays};
use crate::sculpt::{chamfered, joined, sweep};
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::camera::visibility::RenderLayers;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use shared::loadout::{BackGear, Glove, HipGear, LegGear, Loadout, skin};
use shared::movement::MoveState;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::LazyLock;

/// Accent colours handed out by the server, in join order.
pub const ACCENTS: [(f32, f32, f32); 10] = [
    (1.0, 0.10, 0.06),
    (0.02, 0.62, 0.95),
    (1.0, 0.56, 0.02),
    (0.16, 0.80, 0.24),
    (0.78, 0.14, 0.90),
    (1.0, 0.18, 0.50),
    (0.02, 0.78, 0.66),
    (0.95, 0.82, 0.05),
    (0.36, 0.30, 1.0),
    (0.92, 0.92, 0.95),
];

pub fn accent(i: u8) -> LinearRgba {
    let (r, g, b) = ACCENTS[i as usize % ACCENTS.len()];
    LinearRgba::rgb(r, g, b)
}

#[derive(Component)]
pub struct Rig {
    joints: [Entity; BONES],
    pose: Pose,
    phase: f32,
    lean: f32,
    last_yaw: f32,
    /// How far the knees give after a landing, and how fast; and the fall before it.
    dip: f32,
    dip_v: f32,
    fall: f32,
    /// Skins of the body, by what they are.
    skins: Vec<(Entity, Part)>,
    /// Shown from further off: which of its two sets of meshes it wears.
    far: bool,
}

/// Latest input for a rig; systems elsewhere fill this in.
#[derive(Component, Default)]
pub struct Drive(pub RigInput);

#[derive(Clone, Copy, PartialEq)]
pub enum Skin {
    Solid(LinearRgba),
    Ghost,
    /// Only seen by the sun: the local player's shadow.
    Shadow,
    /// The local player's own body: in first person without head and arms, from
    /// outside all of it.
    Own(LinearRgba),
}

/// A stiff double of a part of a body, there for rays alone.
#[derive(Component)]
pub struct Stiff;

/// Seen by no camera and no lamp: stiff doubles of a body, for rays alone.
const UNSEEN: usize = 30;
/// From this far off a runner wears the coarser meshes.
const FAR: f32 = 15.0;

/// What is made once, before there is a window even: everything a runner is made of.
struct Wardrobe {
    near: HashMap<Part, Cloth>,
    far: HashMap<Part, Cloth>,
    /// Hands, gloves and sleeve for one's own eyes, as a right arm in the hand's frame.
    own: HashMap<Part, Cloth>,
    /// All of a body in one, drawn in a little: only the sun sees it. Cloth that threw its
    /// own shadow would be striped by it, and a dozen garments are a dozen to draw.
    shade: Cloth,
}

static WARDROBE: LazyLock<Wardrobe> = LazyLock::new(|| {
    // Tests look at how things hang together, not at how smooth they are.
    let fine: f32 = if cfg!(test) { 3.0 } else { 1.0 };
    let made = |coarse: f32, which: &dyn Fn(Part) -> bool, worn: bool| {
        let who = Person::new(coarse);
        PARTS.into_iter().filter(|p| which(*p)).map(|p| (p, if worn { p.worn(&p.make(&who, coarse)) } else { p.make(&who, coarse) })).collect::<HashMap<_, _>>()
    };
    let far = made(2.6 * fine.min(1.6), &|p| !matches!(p, Part::Sleeve | Part::Vest | Part::Zip | Part::Buckle | Part::Thread | Part::Cords | Part::Frame | Part::Outsole | Part::Laces | Part::Sock | Part::Strap | Part::Guard | Part::Grip), true);
    let shade = [(Part::Jacket, 0.0060), (Part::Trousers, 0.0060), (Part::Face, 0.0040), (Part::Upper, 0.0025), (Part::Midsole, 0.0020), (Part::Hand, 0.0015)].map(|(p, by)| far[&p].clone().shrunk(by));
    Wardrobe {
        shade: shade.into_iter().reduce(|a, b| a.with(&b)).unwrap_or_default(),
        near: made(1.35 * fine, &|p| p != Part::Sleeve, true),
        far,
        own: made(1.0 * fine, &|p| p.on_hand() || p == Part::Sleeve, false),
    }
});

/// Begin making it on another thread, so that nobody waits for it later.
pub fn prepare() {
    std::thread::spawn(|| LazyLock::force(&WARDROBE));
}

/// For the graphics card. Nobody needs it here afterwards.
fn mesh_of(c: &Cloth) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, if cfg!(test) { RenderAssetUsages::default() } else { RenderAssetUsages::RENDER_WORLD })
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, c.pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, c.nor.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, c.tan.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, c.uv.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, c.color.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(c.bones.clone()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, c.weights.clone())
        .with_inserted_indices(Indices::U32(c.idx.clone()))
}

/// A stiff piece for rays: only places and which way they face.
fn stiff(Piece { pos, nor, tone, .. }: Piece) -> Mesh {
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[tone.x, tone.y, tone.z, 1.0]; n])
        .with_inserted_indices(Indices::U32((0..n as u32).collect()))
}

#[derive(Resource)]
pub struct RigMeshes {
    near: HashMap<Part, Handle<Mesh>>,
    far: HashMap<Part, Handle<Mesh>>,
    /// The own arms: right and left.
    own: [HashMap<Part, Handle<Mesh>>; 2],
    /// Doubles for rays: whose bone, what of, and the mesh.
    stiff: Vec<(Bone, Part, Handle<Mesh>)>,
    shade: Handle<Mesh>,
    binds: Handle<SkinnedMeshInverseBindposes>,
    own_binds: [Handle<SkinnedMeshInverseBindposes>; 2],
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    ring: Handle<Mesh>,
    pill: Handle<Mesh>,
    cone: Handle<Mesh>,
    /// The glider: cloth and frame.
    wing: [Handle<Mesh>; 2],
    /// The sword: its light and its core.
    blade: [Handle<Mesh>; 2],
    /// Wingsuit cloth, wrist to hip on both sides and between the legs.
    suit_panels: Handle<Mesh>,
    /// What each part is made of, for everybody but oneself.
    stuff: HashMap<Part, Handle<StandardMaterial>>,
    ghost: Handle<StandardMaterial>,
    weave: Handle<Image>,
    wear: Handle<Image>,
    dye: Handle<Image>,
    carbon: Handle<Image>,
    carbon_bumps: Handle<Image>,
}

impl RigMeshes {
    /// Give a material the surface of cloth; coated and metallic ones less of it.
    pub fn woven(&self, m: &mut StandardMaterial, metal: f32) {
        if metal < 0.3 {
            m.normal_map_texture = Some(self.weave.clone());
            m.metallic_roughness_texture = Some(self.wear.clone());
            m.base_color_texture = Some(self.dye.clone());
            // Bodies count in tiles already.
            m.uv_transform = bevy::math::Affine2::IDENTITY;
        }
    }

    /// The same for something whose cloth is measured in metres.
    pub fn sailcloth(&self, m: &mut StandardMaterial) {
        self.woven(m, 0.0);
        m.uv_transform = bevy::math::Affine2::from_scale(Vec2::splat(1.0 / crate::textures::CLOTH_TILE));
    }

    pub fn wing(&self) -> (Handle<Mesh>, Handle<Mesh>) {
        (self.wing[0].clone(), self.wing[1].clone())
    }

    /// Or of carbon fibre.
    pub fn fibre(&self, m: &mut StandardMaterial) {
        m.base_color_texture = Some(self.carbon.clone());
        m.normal_map_texture = Some(self.carbon_bumps.clone());
        m.uv_transform = bevy::math::Affine2::from_scale(Vec2::splat(0.6 / crate::textures::FIBRE_TILE));
    }

    /// A part of the own arm, right or left, and what binds it to its bones.
    pub fn own_arm(&self, p: Part, right: bool) -> (Handle<Mesh>, Handle<SkinnedMeshInverseBindposes>) {
        let k = !right as usize;
        (self.own[k][&p].clone(), self.own_binds[k].clone())
    }

    pub fn material(&self, p: Part) -> Handle<StandardMaterial> {
        self.stuff[&p].clone()
    }
}

/// What a part of the body is made of: colour, roughness, metal, how much it shines, and
/// whether it is woven.
fn stuff(p: Part) -> (Color, f32, f32, f32, bool) {
    let c = |r: f32, g: f32, b: f32| Color::linear_rgb(r, g, b);
    match p {
        // As dyed: the dye in the picture takes a quarter off again.
        Part::Jacket | Part::Vest | Part::Sleeve => (c(0.560, 0.530, 0.480), 0.92, 0.0, 0.30, true),
        Part::Zip => (c(0.035, 0.037, 0.042), 0.42, 0.55, 0.5, false),
        Part::Cords => (c(0.35, 0.33, 0.30), 0.80, 0.0, 0.3, false),
        Part::Trousers => (c(0.074, 0.079, 0.092), 0.95, 0.0, 0.28, true),
        Part::Face | Part::Hand => (c(0.420, 0.245, 0.165), 0.52, 0.0, 0.42, false),
        Part::Hair => (c(0.020, 0.015, 0.012), 0.46, 0.0, 0.45, false),
        Part::Gaiter => (c(0.026, 0.028, 0.034), 0.95, 0.0, 0.25, true),
        Part::Lens => (c(0.012, 0.010, 0.009), 0.045, 0.0, 1.0, false),
        Part::Frame => (c(0.018, 0.019, 0.022), 0.55, 0.0, 0.4, false),
        Part::Sling | Part::Straps => (c(0.052, 0.055, 0.064), 0.82, 0.0, 0.35, true),
        Part::Pouch => (c(0.072, 0.079, 0.094), 0.86, 0.0, 0.32, true),
        Part::Buckle => (c(0.020, 0.021, 0.023), 0.38, 0.0, 0.50, false),
        Part::Thread => (c(1.0, 1.0, 1.0), 0.70, 0.0, 0.40, false),
        Part::Upper => (c(0.640, 0.620, 0.580), 0.86, 0.0, 0.32, true),
        Part::Midsole => (c(0.700, 0.685, 0.650), 0.72, 0.0, 0.36, false),
        Part::Outsole => (c(0.045, 0.046, 0.050), 0.86, 0.0, 0.35, false),
        Part::Laces => (c(0.620, 0.600, 0.560), 0.88, 0.0, 0.3, false),
        Part::Sock => (c(0.040, 0.042, 0.048), 0.95, 0.0, 0.25, false),
        Part::HalfGlove | Part::Glove => (c(0.040, 0.043, 0.050), 0.72, 0.0, 0.38, true),
        Part::Strap | Part::Guard | Part::Grip => (c(0.022, 0.023, 0.026), 0.62, 0.0, 0.4, false),
    }
}

/// Gloves are dressed by `attire`; the rest of the body is always there.
fn of_the_body(p: Part) -> bool {
    !p.on_hand() && !matches!(p, Part::Sleeve | Part::Sling | Part::Pouch | Part::Straps | Part::Buckle)
}

/// Double-sided cloth in the plane of the chest, as if the arms were held out: taut at
/// its seams, bellied between them, with a stiffening rib along each.
fn suit_mesh() -> Mesh {
    const N: usize = 8;
    let mut parts = Vec::new();
    let v = Vec3::new;
    for s in [-1.0f32, 1.0] {
        let (shoulder, wrist, hip, ankle) = (v(s * 0.17, 0.26, 0.0), v(s * 0.72, 0.14, 0.02), v(s * 0.15, -0.26, 0.0), v(s * 0.32, -1.06, 0.03));
        let knee = v(0.0, -0.80, 0.01);
        for [a, b, c] in [[shoulder, wrist, hip], [v(0.0, -0.30, 0.0), hip, knee], [hip, ankle, knee]] {
            // Rows from one side to the corner opposite.
            let rows: Vec<Vec<Vec3>> = (0..=N)
                .map(|i| {
                    let t = i as f32 / N as f32;
                    (0..=N)
                        .map(|k| {
                            let u = k as f32 / N as f32;
                            let (l, r) = (a.lerp(c, t), b.lerp(c, t));
                            l.lerp(r, u) + Vec3::Z * 0.055 * (u * PI).sin() * (t * PI).sin()
                        })
                        .collect()
                })
                .collect();
            parts.push(crate::sculpt::sheet(&rows, Vec3::Z));
            parts.push(crate::sculpt::sheet(&rows, Vec3::NEG_Z));
        }
        for (a, b) in [(shoulder, wrist), (wrist, hip), (hip, ankle), (v(s * 0.15, 0.02, 0.0), v(s * 0.52, 0.02, 0.045))] {
            parts.push(sweep(&[(a, 0.007, 0.007), (a.lerp(b, 0.5) + Vec3::Z * 0.004, 0.007, 0.007), (b, 0.007, 0.007)], Vec3::Z, 8, 2.0));
        }
    }
    joined(parts)
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>) {
    let c = crate::textures::cloths();
    let (weave, wear, dye, carbon, carbon_bumps) = (images.add(c.weave), images.add(c.wear), images.add(c.dye), images.add(c.carbon), images.add(c.carbon_bumps));
    let w = &*WARDROBE;
    let mut add = |m: Mesh| meshes.add(m);
    // Rays meet the coarse one, in stiff pieces, without what is too small to matter.
    let mut pieces = Vec::new();
    for (p, cloth) in &w.far {
        if matches!(p, Part::Sling | Part::Straps | Part::Glove | Part::HalfGlove | Part::Pouch) {
            continue;
        }
        for piece in cloth.pieces() {
            pieces.push((piece.bone, *p, add(stiff(piece))));
        }
    }
    let stuff = PARTS
        .into_iter()
        .map(|p| {
            let (color, rough, metal, shine, cloth) = stuff(p);
            let mut m = StandardMaterial { base_color: color, perceptual_roughness: rough, metallic: metal, reflectance: shine, ..default() };
            if cloth {
                (m.normal_map_texture, m.metallic_roughness_texture, m.base_color_texture) = (Some(weave.clone()), Some(wear.clone()), Some(dye.clone()));
            }
            (p, mats.add(m))
        })
        .collect();
    // From the pose everything was made in back to each bone.
    let bind = binds.add(SkinnedMeshInverseBindposes::from(bones::rest().map(|m| m.inverse()).to_vec()));
    let own_binds = [1.0f32, -1.0].map(|s| {
        // The own hands stay in the hand's frame, and only fingers move in it.
        let at = |b: Bone| {
            let p = match b {
                Bone::FingL | Bone::FingR => bones::KNUCKLES,
                Bone::TipsL | Bone::TipsR => bones::MIDDLES,
                Bone::ThumbL | Bone::ThumbR => bones::THUMB,
                _ => Vec3::ZERO,
            };
            Mat4::from_translation(-Vec3::new(p.x * s, p.y, p.z))
        };
        binds.add(SkinnedMeshInverseBindposes::from(ALL.map(at).to_vec()))
    });
    commands.insert_resource(RigMeshes {
        near: w.near.iter().map(|(p, c)| (*p, add(mesh_of(c)))).collect(),
        far: w.far.iter().map(|(p, c)| (*p, add(mesh_of(c)))).collect(),
        own: [w.own.iter().map(|(p, c)| (*p, add(mesh_of(c)))).collect(), w.own.iter().map(|(p, c)| (*p, add(mesh_of(&c.mirrored())))).collect()],
        stiff: pieces,
        shade: add(mesh_of(&w.shade)),
        binds: bind,
        own_binds,
        cube: add(chamfered(0.07)),
        ball: add(Sphere::new(0.5).mesh().uv(28, 18)),
        rod: add(rod()),
        ring: add(Torus { minor_radius: 0.07, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(28).build()),
        pill: add(Capsule3d::new(0.5, 1.0).mesh().longitudes(16).latitudes(8).build()),
        cone: add(Cone { radius: 0.5, height: 1.0 }.mesh().resolution(16).build()),
        wing: {
            let (cloth, frame) = models::canopy();
            [add(cloth), add(frame)]
        },
        blade: {
            let (light, core) = models::blade();
            [add(light), add(core)]
        },
        suit_panels: add(suit_mesh()),
        stuff,
        weave,
        wear,
        dye,
        carbon,
        carbon_bumps,
        ghost: mats.add(StandardMaterial {
            base_color: Color::srgba(0.35, 0.95, 1.0, 0.20),
            emissive: LinearRgba::rgb(0.05, 0.7, 1.0) * 0.5,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

/// Spawn a rig and return its root. The root sits at the feet.
pub fn spawn(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, skin: Skin) -> Entity {
    build(commands, m, mats, skin, &m.ghost)
}

/// A ghost in a material of its own, so it can fade by itself.
pub fn echo(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, glass: &Handle<StandardMaterial>) -> Entity {
    build(commands, m, mats, Skin::Ghost, glass)
}

/// Room for any pose: skins move without their entity, and what looks for them has to know
/// how far they may reach.
fn roomy() -> Aabb {
    Aabb { center: Vec3::new(0.0, 0.95, 0.0).into(), half_extents: Vec3::splat(1.45).into() }
}

fn build(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, skin: Skin, glass: &Handle<StandardMaterial>) -> Entity {
    let tint = match skin {
        Skin::Solid(c) | Skin::Own(c) => Some(c),
        _ => None,
    };
    let root = commands.spawn((Transform::default(), Visibility::default(), Drive::default())).id();
    let mut joints = [Entity::PLACEHOLDER; BONES];
    for b in ALL {
        let at = Transform::from_translation(b.at()).with_rotation(Quat::IDENTITY);
        let e = commands.spawn((at, Visibility::default())).id();
        crate::safe_cmd::try_add_child(commands, b.parent().map_or(root, |p| joints[p as usize]), e);
        joints[b as usize] = e;
    }
    // Whoever is solid has a body for the sun, and so has one's own shadow, which is that.
    if matches!(skin, Skin::Solid(_) | Skin::Shadow) {
        wear(commands, root, joints, &m.shade, &m.binds, &m.stuff[&Part::Jacket], Skin::Shadow);
    }
    // Ghosts are outlines: nothing small, nothing under something else.
    let outline = matches!(skin, Skin::Ghost | Skin::Shadow);
    let mut skins = Vec::new();
    for p in PARTS.into_iter().filter(|p| of_the_body(*p) && skin != Skin::Shadow) {
        if outline && !matches!(p, Part::Jacket | Part::Trousers | Part::Upper | Part::Midsole | Part::Gaiter) || (p == Part::Vest && !matches!(skin, Skin::Own(_))) {
            continue;
        }
        let mat = match (skin, tint) {
            // The player's own are copies, because theirs can be faded.
            (Skin::Own(_), _) if p != Part::Cords => mats.get(&m.stuff[&p]).cloned().map_or_else(|| m.stuff[&p].clone(), |c| mats.add(c)),
            // The cords are in the runner's colour, dyed and not lit.
            (_, Some(c)) if p == Part::Cords => {
                let mut own = mats.get(&m.stuff[&p]).cloned().unwrap_or_default();
                own.base_color = Color::LinearRgba(c).mix(&Color::linear_rgb(0.20, 0.20, 0.20), 0.35);
                mats.add(own)
            }
            (_, Some(_)) => m.stuff[&p].clone(),
            _ => glass.clone(),
        };
        skins.push((wear(commands, root, joints, if outline { &m.far[&p] } else { &m.near[&p] }, &m.binds, &mat, skin), p));
    }
    // And for rays, which cannot bend anything, stiff pieces.
    if tint.is_some() {
        // Hands come with what they wear: see `attire`.
        for (bone, p, mesh) in m.stiff.iter().filter(|s| s.1 != Part::Hand) {
            let mat = m.stuff[p].clone();
            let mut e = commands.spawn((Stiff, Mesh3d(mesh.clone()), MeshMaterial3d(mat), Transform::IDENTITY, RenderLayers::layer(UNSEEN), NotShadowCaster));
            if matches!(skin, Skin::Own(_)) {
                e.try_insert(AlwaysForRays);
            }
            let e = e.id();
            crate::safe_cmd::try_add_child(commands, joints[*bone as usize], e);
        }
    }
    commands.entity(root).try_insert(Rig { joints, pose: Pose::default(), phase: 0.0, lean: 0.0, last_yaw: 0.0, dip: 0.0, dip_v: 0.0, fall: 0.0, skins, far: outline });
    root
}

/// Put a skin on a skeleton.
fn wear(commands: &mut Commands, root: Entity, joints: [Entity; BONES], mesh: &Handle<Mesh>, binds: &Handle<SkinnedMeshInverseBindposes>, mat: &Handle<StandardMaterial>, skin: Skin) -> Entity {
    let mut e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), SkinnedMesh { inverse_bindposes: binds.clone(), joints: joints.to_vec() }, Transform::IDENTITY, roomy(), NoAutoAabb, NotForRays));
    match skin {
        Skin::Ghost => {
            e.try_insert((NotShadowCaster, NotShadowReceiver));
        }
        Skin::Shadow => {
            e.try_insert(RenderLayers::layer(1));
        }
        // Their shadow is another body's.
        Skin::Own(_) | Skin::Solid(_) => {
            e.try_insert(NotShadowCaster);
        }
    }
    let id = e.id();
    crate::safe_cmd::try_add_child(commands, root, id);
    id
}

impl Rig {
    /// What would be in the way of one's own eyes, or is only for them: every entity, and
    /// whether it belongs to the look from outside.
    pub fn in_the_way(&self) -> Vec<(Entity, bool)> {
        // Gear on head and arms hangs from their joints.
        let mut v: Vec<(Entity, bool)> = [Bone::Head, Bone::ArmL, Bone::ArmR].map(|b| (self.joints[b as usize], true)).to_vec();
        v.extend(self.skins.iter().filter_map(|(e, p)| match p {
            Part::Jacket | Part::Face | Part::Hair | Part::Gaiter | Part::Lens | Part::Frame | Part::Cords => Some((*e, true)),
            p if p.on_hand() => Some((*e, true)),
            Part::Vest => Some((*e, false)),
            _ => None,
        }));
        v
    }

    /// Where the neck is in the current pose, as seen from the feet facing -Z.
    pub fn neck(&self) -> Vec3 {
        self.pose.globals()[Bone::Head as usize].w_axis.truncate()
    }
}

/// Runners further off wear coarser meshes.
pub fn lod(mut rigs: Query<(&mut Rig, &GlobalTransform), Without<crate::viewmodel::OwnBody>>, mut worn: Query<(&mut Mesh3d, &mut Visibility)>, m: Res<RigMeshes>, cam: Query<&GlobalTransform, With<crate::player::MainCamera>>) {
    let Ok(cam) = cam.single() else { return };
    for (mut rig, at) in &mut rigs {
        // Outlines have one set only.
        if rig.skins.len() <= 5 {
            continue;
        }
        let d = at.translation().distance(cam.translation());
        let far = if rig.far { d > FAR - 2.0 } else { d > FAR };
        if far == rig.far {
            continue;
        }
        rig.far = far;
        for (e, p) in &rig.skins {
            let Ok((mut mesh, mut vis)) = worn.get_mut(*e) else { continue };
            match if far { m.far.get(p) } else { m.near.get(p) } {
                Some(h) => {
                    mesh.0 = h.clone();
                    vis.set_if_neq(Visibility::Inherited);
                }
                None => {
                    vis.set_if_neq(Visibility::Hidden);
                }
            }
        }
    }
}

pub fn animate(mut rigs: Query<(&mut Rig, &Drive, &mut Transform)>, mut joints: Query<&mut Transform, Without<Rig>>, time: Res<Time>) {
    let dt = time.delta_secs().min(0.05);
    for (mut rig, drive, mut root) in &mut rigs {
        let d = drive.0;
        let speed = Vec2::new(d.vel.x, d.vel.z).length();
        rig.phase = (rig.phase + pose::cadence(d.state, speed) * dt).rem_euclid(TAU * 8.0);
        // Bank into turns.
        let turn = (d.yaw - rig.last_yaw + PI).rem_euclid(TAU) - PI;
        rig.last_yaw = d.yaw;
        // Under the canopy everything hangs level.
        let bank = if d.state == MoveState::Glide { 0.0 } else { (speed / 8.0).min(1.0) };
        let want = (turn / dt.max(1e-3) * 0.05).clamp(-0.35, 0.35) * bank;
        rig.lean += (want - rig.lean) * (1.0 - (-7.0 * dt).exp());
        let goal = pose::target(&d, rig.phase, rig.lean);
        let k = 1.0 - (-pose::quickness(&d) * dt).exp();
        rig.pose.toward(&goal, k);
        // Knees give when a jump ends, the more the harder it was.
        let down = matches!(d.state, MoveState::Run | MoveState::Idle | MoveState::Crouch);
        if d.state.is_air() {
            rig.fall = -d.vel.y;
        } else if down && rig.fall > 3.0 {
            rig.dip_v += (rig.fall * 0.11).min(1.7);
            rig.fall = 0.0;
        }
        rig.dip_v += (-rig.dip * 260.0 - rig.dip_v * 25.0) * dt;
        rig.dip = (rig.dip + rig.dip_v * dt).clamp(-0.02, 0.20);
        let mut now = rig.pose;
        if down && rig.dip > 0.002 && d.vault.is_none() {
            // The feet stay where they are.
            let g = now.globals();
            let feet = [Bone::FootL, Bone::FootR].map(|b| (g[b as usize].w_axis.truncate(), Quat::from_mat4(&g[b as usize])));
            now.hips.y -= rig.dip;
            for ((at, sole), s) in feet.into_iter().zip([-1.0, 1.0]) {
                if at.y < 0.22 {
                    now.plant(s, at, Vec3::new(s * 0.25, 0.0, -1.0), sole);
                }
            }
        }
        root.rotation = Quat::from_rotation_y(d.yaw + d.spin);
        for b in ALL {
            let Ok(mut t) = joints.get_mut(rig.joints[b as usize]) else { continue };
            t.rotation = now.of(b);
            if b == Bone::Hips {
                t.translation = now.hips;
                if d.state == MoveState::Roll {
                    // Over one shoulder.
                    t.rotation = Quat::from_rotation_z(-0.18) * Quat::from_rotation_x(-pose::tumble(d.since)) * Quat::from_rotation_z(0.18);
                }
            }
        }
    }
}

/// Light on somebody's gloves that runs through the colours.
#[derive(Component)]
pub struct Shimmer {
    pub lit: Handle<StandardMaterial>,
    pub wash: Handle<StandardMaterial>,
    /// 0 stands still.
    pub cycle: u8,
    pub light: f32,
    pub washed: f32,
}

pub fn shimmer(q: Query<&Shimmer>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>) {
    for s in &q {
        if s.cycle == 0 {
            continue;
        }
        let c = Color::hsl((time.elapsed_secs() * [0.0, 24.0, 70.0, 180.0][s.cycle as usize % 4]).rem_euclid(360.0), 0.95, 0.55).to_linear();
        for (h, k) in [(&s.lit, s.light), (&s.wash, s.washed)] {
            if k > 0.0
                && let Some(mut m) = mats.get_mut(h)
            {
                m.emissive = c * k;
            }
        }
    }
}

/// Ribbon behind the right hand, for gloves that leave one.
#[derive(Component)]
pub struct Trail {
    ribbon: Entity,
    points: std::collections::VecDeque<Vec3>,
    age: f32,
}

/// The strip itself, and whose hand it follows.
#[derive(Component)]
pub struct RibbonOf(Entity);

/// Lay the ribbon along where the hand has been.
#[allow(clippy::type_complexity)]
pub fn trails(
    mut commands: Commands,
    assets: Res<crate::session::RemoteAssets>,
    mut q: Query<(Entity, &Rig, &Dress, &InheritedVisibility, Option<&mut Trail>)>,
    joints: Query<&GlobalTransform>,
    mut strips: Query<(Entity, &RibbonOf, &Mesh3d, &mut Visibility), Without<Rig>>,
    mut meshes: ResMut<Assets<Mesh>>,
    cam: Query<&Transform, With<crate::player::MainCamera>>,
    (settings, player): (Res<crate::settings::Settings>, Res<crate::player::Player>),
    own: Query<(), With<crate::viewmodel::OwnBody>>,
    time: Res<Time>,
) {
    let Ok(cam) = cam.single() else { return };
    // Whoever left takes theirs along.
    for (e, of, ..) in &strips {
        if !q.contains(of.0) {
            commands.entity(e).try_despawn();
        }
    }
    for (root, rig, dress, seen, trail) in &mut q {
        let l = &dress.loadout;
        let Some(mut t) = trail else {
            if l.glove.trails() {
                let ribbon = commands
                    .spawn((RibbonOf(root), Mesh3d(meshes.add(crate::session::empty_ribbon())), MeshMaterial3d(assets.ribbon_material()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, bevy::camera::visibility::NoCpuCulling))
                    .id();
                commands.entity(root).try_insert(Trail { ribbon, points: default(), age: 0.0 });
            }
            continue;
        };
        if !l.glove.trails() {
            commands.entity(t.ribbon).try_despawn();
            commands.entity(root).try_remove::<Trail>();
            continue;
        }
        t.age += time.delta_secs();
        let Ok(hand) = joints.get(rig.joints[Bone::HandR as usize]) else { continue };
        let at = hand.transform_point(Vec3::new(0.0, -0.08, 0.0));
        // Not in front of one's own eyes, and not across a teleport.
        let shown = seen.get() && (player.seen_from_outside(&settings) || !own.contains(root));
        if !shown || t.points.front().is_some_and(|p| p.distance(at) > 6.0) {
            t.points.clear();
        }
        if shown && t.age > 1.0 / 90.0 {
            t.age = 0.0;
            t.points.push_front(at);
            t.points.truncate(34);
        }
        let Ok((_, _, mesh, mut vis)) = strips.get_mut(t.ribbon) else { continue };
        let long = t.points.len() > 3 && t.points.front().zip(t.points.back()).is_some_and(|(a, b)| a.distance(*b) > 0.35);
        vis.set_if_neq(if long { Visibility::Inherited } else { Visibility::Hidden });
        if long && let Some(mut m) = meshes.get_mut(&mesh.0) {
            let look = models::finish(l);
            let c = if l.cycle > 0 { Color::hsl((time.elapsed_secs() * [0.0, 24.0, 70.0, 180.0][l.cycle as usize % 4]).rem_euclid(360.0), 0.95, 0.55).to_linear() } else { LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]) };
            crate::session::fill_ribbon(&mut m, t.points.make_contiguous(), cam.translation, c, 0.035);
        }
    }
}

/// What a rig is wearing; changing it rebuilds the attached gear.
#[derive(Component, Default)]
pub struct Dress {
    pub loadout: Loadout,
    /// Gear that grows goes by it.
    pub level: u32,
    /// When `Some`, mounts Reborn Beta left-forearm gear (Yank/Swing I–III, Launch Rail, Spring Hook).
    pub reborn: Option<shared::loadout::RebornLoadout>,
}

/// Entities added by the last [`Dress`].
#[derive(Component, Default)]
pub struct Worn {
    parts: Vec<Entity>,
    /// Pieces that are only there some of the time.
    sometimes: Vec<(Entity, When)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// In flight under a wing or in the suit.
    Flying,
    /// Riding the board, or not.
    Riding,
    Walking,
    /// The sword out, or in its sheath.
    Cutting,
    Sheathed,
}

/// Hangs pieces on joints and remembers them.
struct Fitter<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    root: Entity,
    joints: [Entity; BONES],
    parts: Vec<Entity>,
    skins: Vec<(Entity, Part)>,
    /// The local player's: rays meet all of it, also what is hidden from their eyes.
    own: bool,
}

impl RigMeshes {
    fn form(&self, f: Form) -> &Handle<Mesh> {
        match f {
            Form::Cube => &self.cube,
            Form::Rod => &self.rod,
            Form::Ring => &self.ring,
            Form::Ball => &self.ball,
            Form::Pill => &self.pill,
            Form::Cone => &self.cone,
        }
    }
}

impl Fitter<'_, '_, '_> {
    fn put(&mut self, j: Bone, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, at: [f32; 3], size: [f32; 3]) {
        self.set(j, mesh, mat, Transform::from_translation(at.into()).with_scale(size.into()));
    }
    fn set(&mut self, j: Bone, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform) {
        let e = self.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf)).id();
        if self.own {
            self.commands.entity(e).try_insert(AlwaysForRays);
        }
        crate::safe_cmd::try_add_child(self.commands, self.joints[j as usize], e);
        self.parts.push(e);
    }
    /// A skin of the body: gloves, straps.
    fn skin(&mut self, m: &RigMeshes, p: Part, mat: &Handle<StandardMaterial>) {
        let look = if self.own { Skin::Own(LinearRgba::WHITE) } else { Skin::Solid(LinearRgba::WHITE) };
        let e = wear(self.commands, self.root, self.joints, &m.near[&p], &m.binds, mat, look);
        self.skins.push((e, p));
    }
    /// Something that only shows in flight.
    fn cloth(&mut self, parent: Entity, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform) -> Entity {
        let e = self.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf, Visibility::Hidden)).id();
        crate::safe_cmd::try_add_child(self.commands, parent, e);
        e
    }
    /// The same for something made of several parts.
    fn group(&mut self, parent: Entity, tf: Transform, bits: &[(&Handle<Mesh>, &Handle<StandardMaterial>, [f32; 3], [f32; 3])]) -> Entity {
        let e = self.commands.spawn((tf, Visibility::Hidden)).id();
        crate::safe_cmd::try_add_child(self.commands, parent, e);
        for (mesh, mat, at, size) in bits {
            let b = self.commands.spawn((Mesh3d((*mesh).clone()), MeshMaterial3d((*mat).clone()), Transform::from_translation((*at).into()).with_scale((*size).into()))).id();
            crate::safe_cmd::try_add_child(self.commands, e, b);
        }
        e
    }
}

/// Attach gloves, arm gear, back gear and leg gear to rigs whose outfit changed.
pub fn attire(
    mut commands: Commands,
    mut q: Query<(Entity, &mut Rig, &Dress, Option<&mut Worn>, Has<crate::viewmodel::OwnBody>), Changed<Dress>>,
    m: Res<RigMeshes>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let shapes = &*m;
    for (root, mut rig, dress, worn, own) in &mut q {
        if let Some(w) = worn {
            for e in w.parts.iter().chain(w.sometimes.iter().map(|s| &s.0)) {
                commands.entity(*e).try_despawn();
            }
        }
        // The body's own skins stay; what was worn with it goes.
        let (kept, gone): (Vec<_>, Vec<_>) = rig.skins.drain(..).partition(|s| of_the_body(s.1));
        gone.iter().for_each(|s| commands.entity(s.0).try_despawn());
        rig.skins = kept;
        // Dressed in the finer set; `lod` changes that again.
        rig.far = false;
        let l = dress.loadout;
        let (look, ls) = (models::finish(&l), skin(l.left_skin));
        let c = |v: [f32; 3]| Color::linear_rgb(v[0], v[1], v[2]);
        let mut mat = |v: [f32; 3], rough: f32, metal: f32, glow: f32| {
            mats.add(StandardMaterial {
                base_color: c(v),
                perceptual_roughness: rough,
                metallic: metal,
                emissive: LinearRgba::rgb(v[0], v[1], v[2]) * glow,
                ..default()
            })
        };
        let (glove, glove_trim, glove_glow) = (mat(look.base, look.rough, look.metal, 0.05), mat(look.trim, 0.4, 0.4, 0.0), mat(look.glow, 0.4, 0.0, look.light * 1.4));
        let (base, trim, glow) = (mat(ls.base, 0.4, 0.5, 0.03), mat(ls.trim, 0.35, 0.7, 0.0), mat(ls.glow, 0.4, 0.0, 5.0));
        let tape = mat([0.70, 0.66, 0.56], 0.9, 0.0, 0.0);
        let (steel, dark) = (mat([0.40, 0.42, 0.46], 0.3, 0.9, 0.0), mat([0.02, 0.022, 0.028], 0.5, 0.3, 0.0));
        let (cyan, green) = (mat([0.05, 0.85, 1.0], 0.3, 0.0, 6.0), mat([0.05, 1.0, 0.35], 0.3, 0.0, 5.0));
        let (flame, violet) = (mat([1.0, 0.45, 0.10], 0.3, 0.0, 6.0), mat([0.35, 0.20, 1.0], 0.3, 0.0, 7.0));
        if let Some(mut m) = mats.get_mut(&glove) {
            m.emissive = LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]) * look.wash;
            shapes.woven(&mut m, look.metal);
        }
        for h in [&dark, &base] {
            if let Some(mut m) = mats.get_mut(h) {
                shapes.fibre(&mut m);
            }
        }
        // One's own are copies, because they can be faded.
        let [bare, sling, pouch, straps] = [Part::Hand, Part::Sling, Part::Pouch, Part::Straps].map(|p| {
            let h = m.stuff[&p].clone();
            if !own {
                return h;
            }
            let copy = mats.get(&h).cloned().unwrap_or_default();
            mats.add(copy)
        });
        // Cloth is seen from both sides.
        let canvas = mats.add(StandardMaterial { base_color: c(ls.base).mix(&Color::WHITE, 0.08), perceptual_roughness: 0.75, double_sided: true, cull_mode: None, ..default() });
        commands.entity(root).try_insert(Shimmer { lit: glove_glow.clone(), wash: glove.clone(), cycle: if l.glove.takes_cycle() { l.cycle } else { 0 }, light: look.light * 1.4, washed: look.wash });
        let mut worn = Worn::default();
        let mut fit = Fitter { commands: &mut commands, root, joints: rig.joints, parts: Vec::new(), skins: Vec::new(), own };
        let of = |p: Paint| match p {
            Paint::Base => &glove,
            Paint::Trim => &glove_trim,
            Paint::Glow | Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &glove_glow,
            Paint::Dark => &dark,
            Paint::Steel => &steel,
        };
        for (p, layer) in models::layers(l.glove, dress.level, true) {
            let mat = match layer {
                Layer::Skin => &bare,
                Layer::Tape => &tape,
                Layer::Paint(p) => of(p),
            };
            fit.skin(shapes, p, mat);
        }
        let whole = models::layers(l.glove, dress.level, true)[0].0 == Part::Glove;
        for (bone, p, mesh) in &m.stiff {
            if *p == Part::Hand {
                let e = fit.commands.spawn((Stiff, Mesh3d(mesh.clone()), MeshMaterial3d(if whole { glove.clone() } else { bare.clone() }), Transform::IDENTITY, RenderLayers::layer(UNSEEN), NotShadowCaster)).id();
                if own {
                    fit.commands.entity(e).try_insert(AlwaysForRays);
                }
                crate::safe_cmd::try_add_child(fit.commands, fit.joints[*bone as usize], e);
                fit.parts.push(e);
            }
        }
        for side in [-1.0f32, 1.0] {
            if !l.glove.is_tool() {
                for p in models::glove(l.glove, dress.level) {
                    let (bone, tf) = models::on_hand(&p, side);
                    fit.set(bone, m.form(p.form), of(p.paint), tf);
                }
            }
            if side > 0.0 {
                for p in models::right_tool(l.glove) {
                    let (bone, tf) = models::on_forearm(&p, side, l.glove == Glove::CyberArm);
                    fit.set(bone, m.form(p.form), of(p.paint), tf);
                }
            }
        }
        if let Some(rl) = dress.reborn {
            use shared::loadout::RebornPrimary;
            let (rb_c, rt_c, rg_c) = match rl.primary {
                RebornPrimary::YankGrappler if rl.yank_tier >= 3 => ([0.14, 0.16, 0.19], [0.46, 0.50, 0.56], [1.0, 0.72, 0.16]),
                RebornPrimary::YankGrappler => ([0.14, 0.16, 0.19], [0.46, 0.50, 0.56], [0.08, 0.86, 1.0]),
                RebornPrimary::SwingGrappler => ([0.08, 0.09, 0.11], [0.88, 0.24, 0.12], [1.0, 0.34, 0.14]),
                RebornPrimary::LaunchRail => ([0.12, 0.14, 0.18], [0.58, 0.64, 0.72], [0.06, 0.90, 1.0]),
                RebornPrimary::SpringHook => ([0.10, 0.15, 0.26], [0.44, 0.52, 0.64], [0.22, 0.64, 1.0]),
            };
            let mk = |mats: &mut Assets<StandardMaterial>, v: [f32; 3], rough: f32, metal: f32, glow: f32| {
                mats.add(StandardMaterial {
                    base_color: c(v),
                    perceptual_roughness: rough,
                    metallic: metal,
                    emissive: LinearRgba::rgb(v[0], v[1], v[2]) * glow,
                    ..default()
                })
            };
            let (rb, rt, rg) = (mk(&mut mats, rb_c, 0.32, 0.62, 0.03), mk(&mut mats, rt_c, 0.28, 0.80, 0.0), mk(&mut mats, rg_c, 0.3, 0.0, 5.5));
            for p in models::reborn_left_tool(rl.primary, rl.primary_tier())
                .into_iter()
                .chain(models::reborn_left_at_rest(rl.primary, rl.primary_tier()))
            {
                let paint = match p.paint {
                    Paint::Base => &rb,
                    Paint::Trim => &rt,
                    Paint::Glow | Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &rg,
                    Paint::Dark => &dark,
                    Paint::Steel => &steel,
                };
                let (bone, tf) = models::on_forearm(&p, -1.0, false);
                fit.set(bone, m.form(p.form), paint, tf);
            }
        } else {
            for p in models::left_tool(l.left).into_iter().chain(models::left_at_rest(l.left)) {
                let paint = match p.paint {
                    Paint::Base => &base,
                    Paint::Trim => &trim,
                    Paint::Glow | Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &glow,
                    Paint::Dark => &dark,
                    Paint::Steel => &steel,
                };
                let (bone, tf) = models::on_forearm(&p, -1.0, false);
                fit.set(bone, m.form(p.form), paint, tf);
            }
        }
        // A sling bag when there is nothing technical on the back, or the straps of what is.
        match l.back {
            BackGear::None | BackGear::Overdrive => {
                fit.skin(shapes, Part::Sling, &sling);
                fit.skin(shapes, Part::Pouch, &pouch);
            }
            _ => {
                fit.skin(shapes, Part::Straps, &straps);
                if let Some(shape) = shapes.stuff.get(&Part::Buckle).cloned() {
                    fit.skin(shapes, Part::Buckle, &shape);
                }
            }
        }
        match l.back {
            BackGear::None => {}
            BackGear::Glider => {
                fit.put(Bone::Chest, &m.cube, &trim, [0.0, 0.120, 0.165], [0.17, 0.40, 0.07]);
                for x in [-0.11, 0.11] {
                    fit.put(Bone::Chest, &m.rod, &base, [x, 0.100, 0.160], [0.045, 0.52, 0.045]);
                }
                worn.sometimes.push((fit.cloth(root, &m.wing[0], &canvas, Transform::from_xyz(0.0, 2.34, -0.15).with_rotation(Quat::from_rotation_x(-0.20))), When::Flying));
                worn.sometimes.push((fit.cloth(root, &m.wing[1], &steel, Transform::from_xyz(0.0, 2.34, -0.15).with_rotation(Quat::from_rotation_x(-0.20))), When::Flying));
                // Its bar, and lines up to it.
                let bar = fit.group(
                    root,
                    Transform::from_translation(BAR),
                    &[
                        (&m.cube, &steel, [0.0, 0.0, 0.0], [0.80, 0.020, 0.020]),
                        (&m.cube, &trim, [-0.30, 0.0, 0.0], [0.13, 0.028, 0.028]),
                        (&m.cube, &trim, [0.30, 0.0, 0.0], [0.13, 0.028, 0.028]),
                        (&m.cube, &dark, [-0.39, 0.425, 0.0], [0.010, 0.85, 0.010]),
                        (&m.cube, &dark, [0.39, 0.425, 0.0], [0.010, 0.85, 0.010]),
                        // What the runner hangs from.
                        (&m.cube, &dark, [0.0, 0.52, 0.59], [0.022, 0.70, 0.010]),
                    ],
                );
                worn.sometimes.push((bar, When::Flying));
            }
            BackGear::Overdrive => {
                fit.put(Bone::Hips, &m.rod, &trim, [0.0, 0.005, 0.006], [0.330, 0.040, 0.256]);
                for x in [-0.12, 0.0, 0.12] {
                    fit.put(Bone::Hips, &m.rod, &glow, [x * 0.75, 0.010, 0.140], [0.036, 0.085, 0.036]);
                }
            }
            BackGear::Wingsuit => {
                // A slim pack, with panels from wrist to hip that only show in flight.
                fit.put(Bone::Chest, &m.cube, &base, [0.0, 0.120, 0.205], [0.20, 0.34, 0.06]);
                fit.put(Bone::Chest, &m.cube, &glow, [0.0, 0.120, 0.238], [0.03, 0.26, 0.008]);
                worn.sometimes.push((fit.cloth(rig.joints[Bone::Chest as usize], &m.suit_panels, &canvas, Transform::from_xyz(0.0, 0.03, 0.02)), When::Flying));
            }
            BackGear::Resetter => {
                fit.put(Bone::Chest, &m.cube, &trim, [0.0, 0.120, 0.205], [0.24, 0.24, 0.05]);
                for (r, mat, z) in [(0.21, &base, 0.235), (0.15, &cyan, 0.244), (0.09, &base, 0.252), (0.05, &cyan, 0.262)] {
                    fit.set(Bone::Chest, &m.rod, mat, Transform::from_xyz(0.0, 0.12, z - 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(r, 0.02, r)));
                }
            }
            BackGear::Springs => {
                fit.put(Bone::Chest, &m.cube, &base, [0.0, -0.020, 0.20], [0.26, 0.06, 0.10]);
                for y in [0.17, 0.25, 0.33] {
                    fit.put(Bone::Chest, &m.rod, &trim, [0.0, y - 0.12, 0.225], [0.25, 0.035, 0.25]);
                    fit.put(Bone::Chest, &m.rod, &green, [0.0, y - 0.10, 0.225], [0.16, 0.008, 0.16]);
                }
            }
            BackGear::ZipPack | BackGear::Sword | BackGear::Deck | BackGear::Uncapper | BackGear::RocketLauncher => {}
        }
        match l.back {
            BackGear::ZipPack => {
                // Three reels on a frame, one for each cable.
                fit.put(Bone::Chest, &m.cube, &dark, [0.0, 0.110, 0.180], [0.22, 0.36, 0.05]);
                for y in [-0.02, 0.11, 0.24] {
                    fit.set(Bone::Chest, &m.rod, &base, Transform::from_xyz(0.0, y, 0.245).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.105, 0.17, 0.105)));
                    for x in [-0.092, 0.092] {
                        fit.set(Bone::Chest, &m.rod, &steel, Transform::from_xyz(x, y, 0.245).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.128, 0.012, 0.128)));
                    }
                }
                fit.put(Bone::Chest, &m.rod, &glow, [0.125, 0.110, 0.200], [0.022, 0.52, 0.022]);
            }
            BackGear::Sword => {
                // Across the back in its sheath, or in the hand.
                let tilt = Transform::from_xyz(0.0, 0.08, 0.165).with_rotation(Quat::from_rotation_z(0.72));
                let hilt = [(&m.rod, &dark, [0.0, 0.40, 0.0], [0.030, 0.17, 0.030]), (&m.cube, &trim, [0.0, 0.305, 0.0], [0.095, 0.018, 0.030])];
                let sheath = [(&m.cube, &dark, [0.0, -0.10, 0.0], [0.055, 0.78, 0.022]), (&m.cube, &violet, [0.0, -0.10, 0.012], [0.010, 0.66, 0.004])];
                fit.set(Bone::Chest, &m.cube, &dark, tilt * Transform::from_xyz(0.0, -0.10, 0.0).with_scale(Vec3::new(0.055, 0.78, 0.022)));
                let resting: Vec<_> = hilt.iter().chain(&sheath[1..]).copied().collect();
                worn.sometimes.push((fit.group(rig.joints[Bone::Chest as usize], tilt, &resting), When::Sheathed));
                let held = Transform::from_translation(bones::hand_to_bone(1.0, Vec3::new(0.0, 0.082, -0.022))).with_rotation(Quat::from_rotation_x(-1.9));
                worn.sometimes.push((fit.group(rig.joints[Bone::HandR as usize], held, &[(&m.rod, &dark, [0.0, -0.02, 0.0], [0.030, 0.17, 0.030]), (&m.cube, &trim, [0.0, 0.075, 0.0], [0.095, 0.018, 0.030]), (&m.blade[0], &violet, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), (&m.blade[1], &cyan, [0.0, 0.0, 0.0], [1.6, 1.0, 1.6])]), When::Cutting));
            }
            BackGear::Deck => {
                // Round at nose and tail, both turned up.
                let board = [
                    (&m.cube, &base, [0.0, 0.0, 0.0], [0.21, 0.016, 0.50]),
                    (&m.cube, &dark, [0.0, 0.010, 0.0], [0.19, 0.005, 0.48]),
                    (&m.cube, &base, [0.0, 0.012, -0.275], [0.21, 0.015, 0.07]),
                    (&m.cube, &base, [0.0, 0.012, 0.275], [0.21, 0.015, 0.07]),
                    (&m.rod, &base, [0.0, 0.024, -0.305], [0.21, 0.015, 0.17]),
                    (&m.rod, &base, [0.0, 0.024, 0.305], [0.21, 0.015, 0.17]),
                    // The printed underside: two bands in the runner's colour.
                    (&m.cube, &trim, [0.0, -0.009, -0.11], [0.212, 0.003, 0.045]),
                    (&m.cube, &trim, [0.0, -0.009, 0.11], [0.212, 0.003, 0.045]),
                    (&m.cube, &steel, [0.0, -0.032, -0.22], [0.17, 0.022, 0.030]),
                    (&m.cube, &steel, [0.0, -0.032, 0.22], [0.17, 0.022, 0.030]),
                    (&m.ball, &trim, [-0.088, -0.050, -0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [0.088, -0.050, -0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [-0.088, -0.050, 0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [0.088, -0.050, 0.22], [0.030, 0.056, 0.056]),
                    (&m.cube, &glow, [0.0, -0.011, 0.0], [0.022, 0.004, 0.34]),
                ];
                worn.sometimes.push((fit.group(root, Transform::from_xyz(0.0, 0.082, 0.0), &board), When::Riding));
                // Wheels and print outwards: from behind it has to read as a board.
                let stowed = Transform::from_xyz(0.0, 0.05, 0.188).with_rotation(Quat::from_rotation_x(-FRAC_PI_2));
                worn.sometimes.push((fit.group(rig.joints[Bone::Chest as usize], stowed, &board), When::Walking));
            }
            BackGear::Uncapper => {
                // A core that looks as if it should not be opened.
                fit.put(Bone::Chest, &m.cube, &dark, [0.0, 0.110, 0.185], [0.20, 0.26, 0.06]);
                fit.put(Bone::Chest, &m.ball, &flame, [0.0, 0.120, 0.225], [0.10, 0.10, 0.05]);
                for a in [0.0, 1.05, 2.09] {
                    fit.set(Bone::Chest, &m.ring, &steel, Transform::from_xyz(0.0, 0.120, 0.226).with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_x(1.05)).with_scale(Vec3::new(0.15, 0.10, 0.15)));
                }
                for x in [-0.085, 0.085] {
                    fit.put(Bone::Chest, &m.cube, &flame, [x, 0.110, 0.218], [0.010, 0.20, 0.006]);
                }
            }
            BackGear::RocketLauncher => {
                // Compact clean-room concussive propulsion tube stowed diagonally across the back.
                let tilt = Transform::from_xyz(0.04, 0.10, 0.19).with_rotation(Quat::from_rotation_z(0.58));
                fit.set(Bone::Chest, &m.rod, &dark, tilt.with_scale(Vec3::new(0.105, 0.72, 0.105)));
                fit.set(Bone::Chest, &m.rod, &steel, tilt * Transform::from_xyz(0.0, 0.34, 0.0).with_scale(Vec3::new(0.125, 0.06, 0.125)));
                fit.set(Bone::Chest, &m.rod, &flame, tilt * Transform::from_xyz(0.0, -0.22, 0.0).with_scale(Vec3::new(0.115, 0.04, 0.115)));
            }
            _ => {}
        }
        match l.hip {
            HipGear::None => {}
            HipGear::Can => {
                fit.put(Bone::Hips, &m.cube, &dark, [-0.182, -0.085, 0.02], [0.026, 0.090, 0.080]);
                fit.put(Bone::Hips, &m.rod, &green, [-0.214, -0.070, 0.02], [0.056, 0.118, 0.056]);
                fit.put(Bone::Hips, &m.rod, &steel, [-0.214, -0.070, 0.02], [0.049, 0.126, 0.049]);
            }
            HipGear::CyberLeg => {
                // The whole left leg, from the thigh down.
                fit.put(Bone::ThighL, &m.rod, &steel, [0.0, -0.225, 0.0], [0.186, 0.25, 0.196]);
                for y in [-0.105, -0.345] {
                    fit.put(Bone::ThighL, &m.rod, &dark, [0.0, y, 0.0], [0.194, 0.022, 0.204]);
                }
                fit.put(Bone::ThighL, &m.cube, &glow, [-0.094, -0.225, 0.0], [0.008, 0.17, 0.024]);
                fit.put(Bone::HalfKneeL, &m.ball, &dark, [0.0, 0.0, -0.006], [0.150, 0.150, 0.158]);
                fit.put(Bone::ShinL, &m.rod, &steel, [0.0, -0.165, 0.012], [0.138, 0.22, 0.150]);
                fit.put(Bone::ShinL, &m.rod, &steel, [0.0, -0.325, 0.006], [0.104, 0.075, 0.108]);
                fit.put(Bone::ShinL, &m.cube, &glow, [0.0, -0.165, -0.065], [0.016, 0.17, 0.006]);
                fit.put(Bone::FootL, &m.cube, &flame, [0.0, -0.070, 0.066], [0.050, 0.016, 0.020]);
            }
        }
        match l.leg {
            LegGear::None => {}
            LegGear::Scope => {
                // On the right hip, lens forward.
                fit.put(Bone::ThighR, &m.cube, &dark, [0.096, -0.075, 0.0], [0.026, 0.10, 0.10]);
                for (z, d) in [(0.045, 0.046), (-0.030, 0.054), (-0.095, 0.064)] {
                    fit.set(Bone::ThighR, &m.rod, &trim, Transform::from_xyz(0.128, -0.075, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(d, 0.07, d)));
                }
                fit.set(Bone::ThighR, &m.rod, &cyan, Transform::from_xyz(0.128, -0.075, -0.133).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(0.050, 0.004, 0.050)));
            }
            LegGear::Radio => {
                fit.put(Bone::ThighR, &m.cube, &base, [0.104, -0.085, 0.0], [0.036, 0.110, 0.072]);
                fit.set(Bone::ThighR, &m.rod, &dark, Transform::from_xyz(0.123, -0.103, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.050, 0.006, 0.050)));
                fit.put(Bone::ThighR, &m.cube, &glow, [0.123, -0.050, 0.0], [0.004, 0.012, 0.046]);
                fit.put(Bone::ThighR, &m.rod, &steel, [0.108, 0.020, 0.024], [0.005, 0.12, 0.005]);
            }
            LegGear::Impact => {
                for j in [Bone::ShinL, Bone::ShinR] {
                    fit.put(j, &m.rod, &trim, [0.0, -0.3175, 0.006], [0.104, 0.085, 0.108]);
                    fit.put(j, &m.rod, &base, [0.0, -0.272, 0.006], [0.112, 0.018, 0.116]);
                    fit.put(j, &m.rod, &base, [0.0, -0.362, 0.006], [0.108, 0.018, 0.114]);
                }
                for j in [Bone::FootL, Bone::FootR] {
                    fit.put(j, &m.cube, &glow, [0.0, -0.066, -0.048], [0.099, 0.006, 0.200]);
                }
            }
            LegGear::Thrusters => {
                for j in [Bone::ShinL, Bone::ShinR] {
                    fit.put(j, &m.rod, &base, [0.0, -0.175, 0.098], [0.060, 0.17, 0.060]);
                    fit.put(j, &m.rod, &trim, [0.0, -0.270, 0.098], [0.074, 0.040, 0.074]);
                    fit.put(j, &m.rod, &flame, [0.0, -0.293, 0.098], [0.050, 0.010, 0.050]);
                    fit.put(j, &m.rod, &trim, [0.0, -0.140, 0.012], [0.140, 0.022, 0.150]);
                }
            }
            LegGear::Phase => {
                for (j, x) in [(Bone::ShinL, -1.0), (Bone::ShinR, 1.0)] {
                    fit.put(j, &m.rod, &base, [0.0, -0.325, 0.006], [0.106, 0.070, 0.110]);
                    fit.put(j, &m.cube, &violet, [x * 0.060, -0.245, 0.012], [0.006, 0.20, 0.026]);
                }
                for j in [Bone::FootL, Bone::FootR] {
                    fit.put(j, &m.cube, &violet, [0.0, -0.066, -0.048], [0.099, 0.005, 0.200]);
                }
            }
        }
        worn.parts = fit.parts;
        let new = fit.skins;
        rig.skins.extend(new);
        commands.entity(root).try_insert(worn);
    }
}

/// Wings open in flight, the board is under the feet or on the back, the sword in the
/// hand or in its sheath.
pub fn sometimes(q: Query<(&Drive, &Worn)>, mut vis: Query<(&mut Visibility, &mut Transform)>) {
    for (d, w) in &q {
        let flying = matches!(d.0.state, MoveState::Glide | MoveState::Wingsuit);
        let riding = d.0.state == MoveState::Skate || d.0.riding;
        let cutting = d.0.state == MoveState::Phase;
        for (e, when) in &w.sometimes {
            let on = match when {
                When::Flying => flying,
                When::Riding => riding,
                When::Walking => !riding,
                When::Cutting => cutting,
                When::Sheathed => !cutting,
            };
            if let Ok((mut v, mut t)) = vis.get_mut(*e) {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
                if on && *when == When::Flying {
                    t.scale = models::unfold(d.0.since);
                }
            }
        }
    }
}

