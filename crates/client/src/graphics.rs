//! Quality presets: which parts of the renderer run, and how hard.

use crate::args::Args;
use crate::player::MainCamera;
use crate::settings::{Preset, Settings};
use crate::sky::{Skies, Sun};
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, VolumetricFog, VolumetricLight};
use bevy::pbr::{AtmosphereSettings, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel as Ssao};
use bevy::prelude::*;

/// Everything a preset decides.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub preset: Preset,
    /// Facade texture size in pixels; other surfaces use half.
    pub texture: usize,
    pub shadow_map: usize,
    pub cascades: usize,
    pub shadow_range: f32,
    /// Small props are drawn up to this distance.
    pub detail: f32,
    pub ssao: Option<u8>,
    pub taa: bool,
    /// Physically based sky and aerial haze instead of the painted one.
    pub atmosphere: bool,
    /// Light shafts and ground haze: ray steps.
    pub shafts: Option<u32>,
    pub traffic: usize,
    pub fans: bool,
}

impl Quality {
    pub fn of(p: Preset) -> Self {
        match p {
            Preset::Low => Self {
                preset: p,
                texture: 512,
                shadow_map: 1024,
                cascades: 2,
                shadow_range: 130.0,
                detail: 190.0,
                ssao: None,
                taa: false,
                atmosphere: false,
                shafts: None,
                traffic: 60,
                fans: false,
            },
            Preset::Medium => Self {
                preset: p,
                texture: 1024,
                shadow_map: 2048,
                cascades: 3,
                shadow_range: 240.0,
                detail: 290.0,
                ssao: None,
                taa: false,
                atmosphere: true,
                shafts: None,
                traffic: 160,
                fans: true,
            },
            Preset::High => Self {
                preset: p,
                texture: 2048,
                shadow_map: 2048,
                cascades: 4,
                shadow_range: 420.0,
                detail: 370.0,
                ssao: Some(1),
                taa: true,
                atmosphere: true,
                shafts: None,
                traffic: 280,
                fans: true,
            },
            Preset::Ultra => Self {
                preset: p,
                texture: 2048,
                // Every fog step also reads this map, so 4096 costs a third of the
                // frame rate at 1440p for a difference nobody could point to.
                shadow_map: 2048,
                cascades: 4,
                shadow_range: 420.0,
                detail: 460.0,
                ssao: Some(2),
                taa: true,
                atmosphere: true,
                shafts: Some(20),
                traffic: 420,
                fans: true,
            },
        }
    }
}

/// `--quality` wins over the settings, for benchmarks.
pub fn wanted(settings: &Settings, args: &Args) -> Preset {
    args.quality.unwrap_or(settings.graphics.preset)
}

/// Follow the preset live.
pub fn apply(
    mut commands: Commands,
    settings: Res<Settings>,
    args: Res<Args>,
    mut quality: ResMut<Quality>,
    mut skies: ResMut<Skies>,
    fresh: Query<(), Added<MainCamera>>,
    camera: Query<Entity, With<MainCamera>>,
    sun: Query<Entity, With<Sun>>,
) {
    let q = Quality::of(wanted(&settings, &args));
    if *quality == q && fresh.is_empty() {
        return;
    }
    *quality = q;
    commands.insert_resource(DirectionalLightShadowMap { size: q.shadow_map });
    for e in &sun {
        commands.entity(e).insert(
            CascadeShadowConfigBuilder {
                num_cascades: q.cascades,
                minimum_distance: 0.1,
                maximum_distance: q.shadow_range,
                first_cascade_far_bound: 18.0,
                overlap_proportion: 0.15,
            }
            .build(),
        );
        if q.shafts.is_some() {
            commands.entity(e).insert(VolumetricLight);
        } else {
            commands.entity(e).remove::<VolumetricLight>();
        }
    }
    for e in &camera {
        let mut c = commands.entity(e);
        c.remove::<(Smaa, TemporalAntiAliasing, ScreenSpaceAmbientOcclusion, VolumetricFog, AtmosphereSettings)>();
        // Both screen-space passes need single-sample buffers.
        c.insert(if q.taa || q.ssao.is_some() || q.preset == Preset::Low { Msaa::Off } else { Msaa::Sample4 });
        if q.taa {
            c.insert(TemporalAntiAliasing::default());
        } else if q.preset == Preset::Low {
            c.insert(Smaa { preset: SmaaPreset::Low });
        }
        if let Some(level) = q.ssao {
            c.insert(ScreenSpaceAmbientOcclusion {
                quality_level: if level >= 2 { Ssao::High } else { Ssao::Medium },
                radius: 1.6,
                constant_object_thickness: 0.35,
            });
        }
        if q.atmosphere {
            c.insert(AtmosphereSettings {
                // The city is a kilometre wide: spend the haze volume there.
                aerial_view_lut_max_distance: 4000.0,
                ..default()
            });
        }
    }
    // Sky, fog, shafts and exposure depend on the quality too.
    skies.set_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_only_ever_add() {
        let q: Vec<Quality> = Preset::ALL.iter().map(|p| Quality::of(*p)).collect();
        for w in q.windows(2) {
            assert!(w[1].texture >= w[0].texture && w[1].shadow_map >= w[0].shadow_map && w[1].cascades >= w[0].cascades);
            assert!(w[1].detail > w[0].detail && w[1].traffic > w[0].traffic && w[1].shadow_range >= w[0].shadow_range);
            assert!(w[1].ssao >= w[0].ssao && w[1].shafts >= w[0].shafts && w[1].atmosphere >= w[0].atmosphere);
        }
        assert!(q.iter().all(|q| q.texture.is_power_of_two() && q.shadow_map.is_power_of_two()));
    }
}
