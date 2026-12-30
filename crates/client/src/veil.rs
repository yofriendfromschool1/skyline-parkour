//! See-through hands without seeing the hand through the hand.
//!
//! Blended the plain way, every finger, cuff and strap shows through every other one. So
//! each see-through mesh gets a double that is drawn first and leaves no colour, only its
//! depth. What is blended after it passes the depth test on the nearest layer alone.

use bevy::asset::embedded_asset;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ColorWrites, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Veil {}

impl Material for Veil {
    fn fragment_shader() -> ShaderRef {
        "embedded://client/veil.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    /// In front of nothing further off, and before everything it belongs to: arms and
    /// body are all within this many metres of each other.
    fn depth_bias(&self) -> f32 {
        -2.0
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(f) = &mut d.fragment {
            f.targets.iter_mut().flatten().for_each(|t| {
                t.blend = None;
                t.write_mask = ColorWrites::empty();
            });
        }
        if let Some(z) = &mut d.depth_stencil {
            z.depth_write_enabled = Some(true);
            // A hair further off, so that the surface itself always passes.
            (z.bias.constant, z.bias.slope_scale) = (-4, -0.5);
        }
        Ok(())
    }
}

pub struct VeilPlugin;

impl Plugin for VeilPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "veil.wesl");
        app.add_plugins(MaterialPlugin::<Veil>::default());
    }
}

/// The double of the mesh it is a child of.
#[derive(Component)]
pub struct Veiled;

/// Give `mesh`, on `parent`, its double. One that bends takes the same bones.
pub fn cover(commands: &mut Commands, parent: Entity, mesh: &Handle<Mesh>, skin: Option<&SkinnedMesh>, veil: &Handle<Veil>) {
    let double = commands.spawn((Veiled, Mesh3d(mesh.clone()), MeshMaterial3d(veil.clone()), Transform::IDENTITY, NotShadowCaster, NotShadowReceiver)).id();
    if let Some(s) = skin {
        commands.entity(double).try_insert((s.clone(), NoFrustumCulling));
    }
    crate::safe_cmd::try_add_child(commands, parent, double);
}
