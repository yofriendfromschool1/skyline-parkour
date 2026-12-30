//! Quality presets: which parts of the renderer run, and how hard.

use crate::args::Args;
use crate::city_view::FacadeMaterial;
use crate::player::MainCamera;
use crate::rays::{Able, lighting};
use crate::settings::{Lighting, Preset, Settings, Upscaling};
use crate::sky::Sun;
use crate::upscale::{Scale, Want};
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, VolumetricFog, VolumetricLight};
use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::core_pipeline::prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::pbr::{AtmosphereSettings, DefaultOpaqueRendererMethod, ScreenSpaceAmbientOcclusion, ScreenSpaceReflections, ScreenSpaceAmbientOcclusionQualityLevel as Ssao};
use bevy::prelude::*;
use bevy::render::camera::{MipBias, TemporalJitter};
use bevy::shader::Shader;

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
    pub ssao: bool,
    pub taa: bool,
    /// Reflections marched through the picture itself: steps. They need the deferred
    /// renderer, and it comes with them.
    pub ssr: Option<u32>,
    /// Physically based sky and aerial haze instead of the painted one.
    pub atmosphere: bool,
    /// Light shafts and ground haze: ray steps.
    pub shafts: Option<u32>,
    pub traffic: usize,
    pub fans: bool,
    /// Map of the clouds: texels across.
    pub sky: u32,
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
                ssao: false,
                taa: false,
                ssr: None,
                atmosphere: false,
                shafts: None,
                traffic: 60,
                fans: false,
                sky: 640,
            },
            Preset::Medium => Self {
                preset: p,
                texture: 1024,
                shadow_map: 2048,
                cascades: 3,
                shadow_range: 240.0,
                detail: 290.0,
                ssao: false,
                taa: false,
                ssr: None,
                atmosphere: true,
                shafts: None,
                traffic: 160,
                fans: true,
                sky: 896,
            },
            Preset::High => Self {
                preset: p,
                texture: 2048,
                shadow_map: 2048,
                cascades: 4,
                shadow_range: 420.0,
                detail: 370.0,
                ssao: true,
                taa: true,
                ssr: Some(44),
                atmosphere: true,
                shafts: None,
                traffic: 280,
                fans: true,
                sky: 1280,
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
                ssao: true,
                taa: true,
                ssr: Some(64),
                atmosphere: true,
                shafts: Some(6),
                traffic: 420,
                fans: true,
                sky: 1536,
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
    fresh: Query<(), Added<MainCamera>>,
    camera: Query<Entity, With<MainCamera>>,
    sun: Query<Entity, With<Sun>>,
    (mut plain, mut facades): (ResMut<Assets<StandardMaterial>>, ResMut<Assets<FacadeMaterial>>),
    (able, scale): (Res<Able>, Res<Scale>),
    mut was: Local<Option<(bool, Want, bool)>>,
) {
    let mode = lighting(&settings, &args, *able);
    let traced = mode != Lighting::Standard;
    let fg = crate::frame_gen::wanted(&settings, &args);
    let mut q = Quality::of(wanted(&settings, &args));
    if traced {
        // Rays find reflections and the shade in corners by themselves.
        (q.taa, q.ssr, q.ssao) = (true, None, false);
        // And who is in the sun. Only the haze still asks the shadow maps, and it is soft.
        (q.shadow_map, q.cascades) = (q.shadow_map / 2, 2);
    }
    if *quality == q && fresh.is_empty() && *was == Some((traced, scale.0, fg)) {
        return;
    }
    let deferred = q.ssr.is_some() || traced;
    if (quality.ssr.is_some() || was.is_some_and(|w| w.0)) != deferred || !fresh.is_empty() {
        commands.insert_resource(if deferred { DefaultOpaqueRendererMethod::deferred() } else { DefaultOpaqueRendererMethod::forward() });
        // Materials decide which way they are drawn when they are prepared.
        plain.iter_mut().for_each(|_| ());
        facades.iter_mut().for_each(|_| ());
    }
    *was = Some((traced, scale.0, fg));
    // DLSS smooths edges by itself, from pictures shifted by parts of a pixel.
    let dlss = scale.0.kind == Upscaling::Dlss;
    *quality = q;
    commands.insert_resource(DirectionalLightShadowMap { size: q.shadow_map });
    for e in &sun {
        commands.entity(e).try_insert(
            CascadeShadowConfigBuilder {
                num_cascades: q.cascades,
                minimum_distance: 0.1,
                maximum_distance: q.shadow_range,
                first_cascade_far_bound: if traced { 90.0 } else { 18.0 },
                overlap_proportion: 0.15,
            }
            .build(),
        );
        if q.shafts.is_some() {
            commands.entity(e).try_insert(VolumetricLight);
        } else {
            commands.entity(e).try_remove::<VolumetricLight>();
        }
    }
    for e in &camera {
        let mut c = commands.entity(e);
        c.try_remove::<(Smaa, TemporalAntiAliasing, ContrastAdaptiveSharpening, ScreenSpaceAmbientOcclusion, ScreenSpaceReflections, DeferredPrepass, VolumetricFog, AtmosphereSettings, TemporalJitter, MipBias)>();
        // Whoever needs these brings them along again.
        c.try_remove::<(DepthPrepass, NormalPrepass, MotionVectorPrepass)>();
        // Both screen-space passes and Frame Generation prepasses need single-sample buffers.
        c.try_insert(if dlss || fg || q.taa || q.ssao || q.preset == Preset::Low { Msaa::Off } else { Msaa::Sample4 });
        if dlss {
            // As fine as the large picture needs its textures.
            c.try_insert((TemporalJitter::default(), MipBias(scale.0.share.log2()), DepthPrepass, MotionVectorPrepass));
        } else if q.taa {
            // The usual bias for a small picture too: with a finer one, the windows of
            // far towers fall between its pixels and take pieces of the tower along.
            c.try_insert((TemporalAntiAliasing::default(), MipBias::default()));
            if scale.0.kind == Upscaling::Off {
                // What blending frames softens, sharpening brings back. The upscaler has
                // a pass of its own for it.
                c.try_insert(ContrastAdaptiveSharpening { enabled: true, sharpening_strength: 0.45, denoise: false });
            }
        } else if q.preset == Preset::Low {
            c.try_insert(Smaa { preset: SmaaPreset::Low });
        }
        if traced || fg {
            c.try_insert((DepthPrepass, MotionVectorPrepass));
        }
        if traced {
            c.try_insert(DeferredPrepass);
        }
        if let Some(steps) = q.ssr {
            c.try_insert(ScreenSpaceReflections {
                // High-detail screen-space reflections across glass, wet streets, and glossy metal.
                min_perceptual_roughness: 0.0..0.0,
                max_perceptual_roughness: 0.36..0.52,
                linear_steps: steps,
                linear_march_exponent: 1.35,
                bisection_steps: if steps >= 60 { 8 } else { 6 },
                use_secant: true,
                thickness: if steps >= 60 { 0.45 } else { 0.55 },
                edge_fadeout: 0.0..0.05,
            });
        }
        if q.ssao {
            c.try_insert(ScreenSpaceAmbientOcclusion {
                quality_level: Ssao::Medium,
                // Close corners rather than whole rooms: more looks for each hand of space.
                radius: 1.25,
                constant_object_thickness: 0.26,
            });
        }
        if q.atmosphere {
            c.try_insert(AtmosphereSettings {
                // The city is a kilometre wide: spend the haze volume there.
                aerial_view_lut_max_distance: 4000.0,
                // Worked out anew each frame, for a sky without sharp edges.
                transmittance_lut_size: UVec2::new(128, 64),
                transmittance_lut_samples: 24,
                multiscattering_lut_dirs: 32,
                multiscattering_lut_samples: 12,
                sky_view_lut_size: UVec2::new(256, 128),
                ..default()
            });
        }
    }
}

/// Bevy's screen-space reflections march a ray, from a random starting point, for every
/// pixel, also where the result is then multiplied by nothing. That costs a lot and
/// makes smooth glass sparkle. It also adds the shine of the surroundings to surfaces
/// too rough for it, which have it from the lighting already. Three lines of the shader
/// are changed as it is loaded: no march where it cannot show, no dice for mirrors, and
/// no second helping.
///
/// The shader of the ground haze marches every ray twice, the second time for lamps that
/// shine into the haze. No lamp here does, and what the second march would find out
/// besides, the first one knows. How much of the sun the air lets through does not change
/// along a ray through one city either.
pub fn calm_shaders(mut shaders: ResMut<Assets<Shader>>, assets: Res<AssetServer>, mut held: Local<Vec<Handle<Shader>>>, mut done: Local<[bool; 2]>) {
    const CHANGED: [(&str, fn(&str) -> Option<String>); 2] = [("embedded://bevy_pbr/ssr.wesl", calmed), ("embedded://bevy_pbr/volumetric_fog/volumetric_fog.wesl", one_march)];
    if done.iter().all(|d| *d) {
        return;
    }
    if held.is_empty() {
        *held = CHANGED.iter().map(|(p, _)| assets.load(*p)).collect();
    }
    for (k, (path, change)) in CHANGED.iter().enumerate() {
        let Some(s) = shaders.get(&held[k]).filter(|_| !done[k]) else { continue };
        done[k] = true;
        match change(s.source.as_str()) {
            Some(source) => {
                let at = s.path.clone();
                let _ = shaders.insert(&held[k], Shader::from_wesl(source, at));
            }
            None => warn!("{path} is left as Bevy has it: it has changed"),
        }
    }
}

fn one_march(source: &str) -> Option<String> {
    let source = source.replace("\r\n", "\n");
    let again = "    background_alpha = 1.0;

    // Start raymarching.
    for (var step = 0u; step < step_count; step += 1u) {";
    let unless = "    let known = directional_light_count > 0u && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_VOLUMETRIC_BIT) != 0u;
    background_alpha = select(1.0, background_alpha, known);

    // Start raymarching.
    for (var step = 0u; step < select(step_count, 0u, known); step += 1u) {";
    let from = source.find("@if(ATMOSPHERE) {\n                // attenuate by atmospheric scattering")?;
    let end = "light_factors_per_step *= transmittance * sun_visibility;\n}";
    let to = from + source[from..].find(end)? + end.len();
    let start = "        // Start raymarching.\n";
    (source.matches(again).count() == 1 && source.matches(start).count() == 1).then(|| {
        let through = source[from..to].replace("P_world + depth_offset", "Ro_world + depth_offset").replace("light_factors_per_step *= ", "air_light = ");
        source.replace(&source[from..to], "light_factors_per_step *= air_light;").replace(again, unless).replace(start, &format!("        var air_light = vec3<f32>(1.0);\n{through}\n{start}"))
    })
}

fn calmed(source: &str) -> Option<String> {
    let march = "    let ssr_specular = evaluate_ssr(R_stochastic, world_position, raymarch_jitter);";
    // The hands before the eyes, known by their mark (`viewmodel::HAND`), take the
    // panorama: what few rays find glitters on them.
    let after = "    fade *= select(1.0, 0.0, abs(pbr_input.material.clearcoat_perceptual_roughness - 0.1) < 0.02);
    var ssr_specular = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if fade > 0.0 {
        let even = perceptual_roughness < 0.18;
        ssr_specular = evaluate_ssr(select(R_stochastic, reflect(-V, N), even), world_position, select(raymarch_jitter, 0.5, even));
    }";
    let shine = "    indirect_light += (view.exposure * environment_light.specular * specular_occlusion) * (1.0 - (1.0 - ssr_specular.a) * fade);";
    let once = "    if perceptual_roughness <= ssr_settings.max_perceptual_roughness && perceptual_roughness >= ssr_settings.min_perceptual_roughness {
        indirect_light += (view.exposure * environment_light.specular * specular_occlusion) * (1.0 - (1.0 - ssr_specular.a) * fade);
    }";
    // One's own hands float right before the eyes: no pane shows them. Known by the same
    // mark, not by distance, which cut a round hole into glass close by.
    let hit = "    if (raymarch_result.hit) {";
    let far = "    let met = pbr_deferred_types::unpack_unorm4x8_(textureLoad(deferred_prepass_texture, vec2<i32>(raymarch_result.hit_uv * depth_size), 0).b);
    if (raymarch_result.hit && (u32(round(met.a * 255.0)) >> 4u) != 3u) {";
    [march, shine, hit].iter().all(|l| source.matches(l).count() == 1).then(|| source.replace(march, after).replace(shine, once).replace(hit, far))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reflection_shader_is_changed_or_left_alone() {
        let known = "fn f() {\n    if (raymarch_result.hit) {\n    let ssr_specular = evaluate_ssr(R_stochastic, world_position, raymarch_jitter);\n    indirect_light += (view.exposure * environment_light.specular * specular_occlusion) * (1.0 - (1.0 - ssr_specular.a) * fade);\n}";
        let new = calmed(known).unwrap();
        assert!(new.contains("if fade > 0.0") && new.contains("evaluate_ssr(select(") && new.contains("if perceptual_roughness <=") && new.contains("!= 3u"));
        assert_eq!(calmed("something else entirely"), None);
    }

    #[test]
    fn the_haze_is_marched_once_or_left_alone() {
        let home = std::env::var("CARGO_HOME").map(std::path::PathBuf::from).unwrap_or_else(|_| std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join(".cargo"));
        // The very file the engine brings, where it can be found.
        let real = std::fs::read_dir(home.join("registry/src")).into_iter().flatten().flatten().find_map(|d| std::fs::read_to_string(d.path().join("bevy_pbr-0.20.1/src/volumetric_fog/volumetric_fog.wesl")).ok());
        if let Some(real) = real {
            let new = one_march(&real).expect("the shader of the haze has changed");
            assert_eq!(new.matches("select(step_count, 0u, known)").count(), 1);
            assert_eq!(new.matches("sample_transmittance_lut(r, mu_light)").count(), 1);
            assert!(new.find("sample_transmittance_lut(r, mu_light)").unwrap() < new.find("for (var step").unwrap(), "worked out before the march, not in it");
            assert_eq!(new.matches('{').count(), new.matches('}').count());
        }
        assert_eq!(one_march("something else entirely"), None);
    }

    #[test]
    fn presets_only_ever_add() {
        let q: Vec<Quality> = Preset::ALL.iter().map(|p| Quality::of(*p)).collect();
        for w in q.windows(2) {
            assert!(w[1].texture >= w[0].texture && w[1].shadow_map >= w[0].shadow_map && w[1].cascades >= w[0].cascades);
            assert!(w[1].detail > w[0].detail && w[1].traffic > w[0].traffic && w[1].shadow_range >= w[0].shadow_range);
            assert!(w[1].ssao >= w[0].ssao && w[1].shafts >= w[0].shafts && w[1].ssr >= w[0].ssr && w[1].atmosphere >= w[0].atmosphere);
        }
        assert!(q.iter().all(|q| q.texture.is_power_of_two() && q.shadow_map.is_power_of_two()));
    }
}
