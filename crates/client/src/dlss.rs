//! NVIDIA DLSS: one picture out of many small ones, by a network on the graphics card.
//!
//! The city is drawn into a small picture, shifted by a part of a pixel each time (see
//! `upscale::fit`). DLSS puts it together with those before, at the size of the window,
//! before glow and tone are added, which the second camera does at full size. For ray
//! traced light there is Ray Reconstruction, which takes the rays' bare noise and does
//! the work of our own cleaning passes as well.
//!
//! NVIDIA's library comes under its own licence and only builds with its SDK, so all of
//! this exists in builds with the `dlss` switch; see `build.rs`. Without it, or on other
//! cards, [`Support`] says no and the menu does not offer it.

use bevy::prelude::*;

/// What this card and this build can do.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Support {
    pub scaling: bool,
    pub rays: bool,
    /// Why not, for the menu.
    pub why: &'static str,
}

impl Default for Support {
    fn default() -> Self {
        Self { scaling: false, rays: false, why: "This build is without NVIDIA's DLSS library" }
    }
}

#[cfg(not(dlss))]
pub struct DlssPlugin;

#[cfg(not(dlss))]
impl DlssPlugin {
    pub fn prepare_card(_: &mut App) {}
}

#[cfg(not(dlss))]
impl Plugin for DlssPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Support>();
    }
}

#[cfg(dlss)]
pub use real::DlssPlugin;

#[cfg(dlss)]
mod real {
    use super::Support;
    use crate::rays::Canvas;
    use crate::settings::DlssQuality;
    use crate::upscale::{Rebuild, Small};
    use bevy::core_pipeline::prepass::ViewPrepassTextures;
    use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
    use bevy::diagnostic::FrameCount;
    use bevy::prelude::*;
    use bevy::render::camera::TemporalJitter;
    use bevy::render::diagnostic::RecordDiagnostics;
    use bevy::render::renderer::raw_vulkan_init::{AdditionalVulkanFeatures, RawVulkanInitSettings};
    use bevy::render::renderer::{RenderAdapter, RenderContext, RenderDevice, RenderQueue, ViewQuery};
    use bevy::render::view::{ViewTarget, prepare_view_targets};
    use bevy::render::{Render, RenderApp, RenderSystems};
    use dlss_wgpu::ray_reconstruction::{DlssRayReconstruction, DlssRayReconstructionDepthMode, DlssRayReconstructionRenderParameters, DlssRayReconstructionRoughnessMode, DlssRayReconstructionSpecularGuide};
    use dlss_wgpu::super_resolution::{DlssSuperResolution, DlssSuperResolutionExposure, DlssSuperResolutionRenderParameters};
    use dlss_wgpu::{DlssError, DlssFeatureFlags, DlssPerfQualityMode, DlssSdk, FeatureSupport};
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    /// NVIDIA tells programs apart by this. It is nothing but a random number.
    const PROJECT: Uuid = Uuid::from_u128(0x6f0d_4a52_9c1b_4e37_a8d4_51c2_e07b_93af);

    /// Marks in Bevy's list of what the card was opened with.
    struct Scaling;
    struct Rays;

    pub struct DlssPlugin;

    impl DlssPlugin {
        /// The card has to be opened with a few more extensions. To be called before Bevy
        /// opens it.
        pub fn prepare_card(app: &mut App) {
            let mut settings = app.world_mut().get_resource_or_init::<RawVulkanInitSettings>();
            // SAFETY: both only add extensions that the driver says it has.
            #[allow(unsafe_code)]
            unsafe {
                settings.add_create_instance_callback(|args, features| {
                    let mut can = FeatureSupport::default();
                    let ok = dlss_wgpu::register_instance_extensions(PROJECT, args, &mut can).is_ok();
                    note(features, ok, &can);
                });
                settings.add_create_device_callback(|args, adapter, features| {
                    let mut can = FeatureSupport::default();
                    let ok = dlss_wgpu::register_device_extensions(PROJECT, args, adapter, &mut can).is_ok();
                    // Both have to agree.
                    let (scaling, rays) = (features.has::<Scaling>(), features.has::<Rays>());
                    can.super_resolution_supported &= scaling;
                    can.ray_reconstruction_supported &= rays;
                    note(features, ok, &can);
                });
            }
        }
    }

    fn note(features: &mut AdditionalVulkanFeatures, ok: bool, can: &FeatureSupport) {
        features.remove::<Scaling>();
        features.remove::<Rays>();
        if ok && can.super_resolution_supported {
            features.insert::<Scaling>();
        }
        if ok && can.ray_reconstruction_supported {
            features.insert::<Rays>();
        }
    }

    #[derive(Resource)]
    struct Sdk(Arc<Mutex<DlssSdk>>);

    impl Plugin for DlssPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<Support>();
        }

        fn finish(&self, app: &mut App) {
            let no = |why: &'static str| Support { scaling: false, rays: false, why };
            let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
            let (scaling, rays) = render.world().get_resource::<AdditionalVulkanFeatures>().map_or((false, false), |f| (f.has::<Scaling>(), f.has::<Rays>()));
            let device = render.world().get_resource::<RenderDevice>().map(|d| d.wgpu_device().clone());
            let support = match device {
                Some(device) if scaling => match DlssSdk::new(PROJECT, device) {
                    Ok(sdk) => {
                        render
                            .insert_resource(Sdk(sdk))
                            .init_resource::<Held>()
                            .add_systems(Render, prepare.in_set(RenderSystems::PrepareViews).before(prepare_view_targets))
                            .add_systems(Core3d, rebuild.in_set(Core3dSystems::EarlyPostProcess));
                        Support { scaling: true, rays, why: "" }
                    }
                    Err(e) => {
                        warn!("DLSS does not start: {e}");
                        no("NVIDIA's DLSS library does not start here: is nvngx_dlss.dll beside the game?")
                    }
                },
                _ => no("DLSS needs a GeForce RTX card and a driver of today"),
            };
            app.insert_resource(support);
        }
    }

    /// The network with its memory of past pictures, made for one size and quality.
    enum Network {
        Scaling(DlssSuperResolution),
        Rays(DlssRayReconstruction),
    }

    #[derive(Resource, Default)]
    struct Held {
        now: Option<(Rebuild, Mutex<Network>)>,
        /// Asked for once and refused: no use in asking for every picture.
        refused: Option<Rebuild>,
    }

    fn create(want: &Rebuild, sdk: &Sdk, device: &RenderDevice, queue: &RenderQueue) -> Result<Network, DlssError> {
        let quality = match want.quality {
            DlssQuality::Dlaa => DlssPerfQualityMode::Dlaa,
            DlssQuality::Quality => DlssPerfQualityMode::Quality,
            DlssQuality::Balanced => DlssPerfQualityMode::Balanced,
            DlssQuality::Performance => DlssPerfQualityMode::Performance,
        };
        let flags = DlssFeatureFlags::LowResolutionMotionVectors | DlssFeatureFlags::InvertedDepth | DlssFeatureFlags::HighDynamicRange;
        let to = want.to.to_array();
        let (sdk, device, queue) = (Arc::clone(&sdk.0), device.wgpu_device(), &**queue);
        Ok(if want.rays {
            Network::Rays(DlssRayReconstruction::new(to, quality, flags, DlssRayReconstructionRoughnessMode::Packed, DlssRayReconstructionDepthMode::Hardware, sdk, device, queue)?)
        } else {
            Network::Scaling(DlssSuperResolution::new(to, quality, flags | DlssFeatureFlags::AutoExposure, sdk, device, queue)?)
        })
    }

    /// Have the right network ready, and shift the small picture the way it wants.
    fn prepare(mut held: ResMut<Held>, sdk: Res<Sdk>, device: Res<RenderDevice>, queue: Res<RenderQueue>, frame: Res<FrameCount>, fg: Res<crate::frame_gen::FgRender>, wanted: Query<&Rebuild>, mut small: Query<&mut TemporalJitter, With<Small>>) {
        if fg.on && !fg.even {
            return;
        }
        let Ok(want) = wanted.single() else {
            // Its memory goes back to the card.
            (held.now, held.refused) = (None, None);
            return;
        };
        if held.now.as_ref().is_none_or(|h| !h.0.same(want)) && held.refused.as_ref().is_none_or(|r| !r.same(want)) {
            held.now = None;
            match create(want, &sdk, &device, &queue) {
                Ok(n) => held.now = Some((want.clone(), Mutex::new(n))),
                Err(e) => {
                    error!("DLSS cannot make a picture of {} from {}: {e}", want.to, want.from);
                    held.refused = Some(want.clone());
                }
            }
        }
        let Some((_, network)) = &held.now else { return };
        let from = want.from.to_array();
        let offset = match &*network.lock().unwrap() {
            Network::Scaling(n) => n.suggested_jitter(frame.0, from),
            Network::Rays(n) => n.suggested_jitter(frame.0, from),
        };
        for mut j in &mut small {
            j.offset = offset.into();
        }
    }

    fn rebuild(view: ViewQuery<(&Rebuild, &ViewTarget)>, small: Query<(&ViewTarget, &ViewPrepassTextures, &TemporalJitter, Option<&Canvas>), With<Small>>, held: Res<Held>, adapter: Res<RenderAdapter>, mut ctx: RenderContext) {
        let (want, target) = view.into_inner();
        let Ok((source, prepass, jitter, canvas)) = small.single() else { return };
        let (Some((now, network)), Some(depth), Some(motion)) = (&held.now, &prepass.depth, &prepass.motion_vectors) else { return };
        if !now.same(want) {
            return;
        }
        let (color, depth, motion) = (source.main_texture_view(), &depth.texture.default_view, &motion.texture.default_view);
        let jitter_offset = (-jitter.offset).to_array();
        let size = Some(want.from.to_array());
        let scale = Some((-want.from.as_vec2()).to_array());
        let timing = ctx.diagnostic_recorder();
        let timing = timing.as_deref();
        let span = timing.map(|t| t.time_span(ctx.command_encoder(), if want.rays { "dlss/rays" } else { "dlss/scaling" }));
        let output = target.post_process_write().destination;
        let done = match &mut *network.lock().unwrap() {
            Network::Scaling(n) => n.render(
                DlssSuperResolutionRenderParameters { color, depth, motion_vectors: motion, exposure: DlssSuperResolutionExposure::Automatic, bias: None, dlss_output: output, reset: want.reset, jitter_offset, partial_texture_size: size, motion_vector_scale: scale },
                ctx.command_encoder(),
                &adapter,
            ),
            Network::Rays(n) => {
                // The passes that fill these run once rays do.
                let Some(guides) = canvas.and_then(|c| c.guides.as_ref()) else { return };
                n.render(
                    DlssRayReconstructionRenderParameters {
                        diffuse_albedo: &guides.matte,
                        specular_albedo: &guides.gloss,
                        normals: &guides.normal,
                        roughness: None,
                        color,
                        depth,
                        motion_vectors: motion,
                        specular_guide: DlssRayReconstructionSpecularGuide::SpecularMotionVectors(&guides.motion),
                        transparency_overlay: None,
                        color_before_transparency: None,
                        screen_space_subsurface_scattering_guide: None,
                        depth_of_field_guide: None,
                        responsivity_mask: None,
                        alpha: None,
                        dlss_output_alpha: None,
                        dlss_output: output,
                        reset: want.reset,
                        jitter_offset,
                        partial_texture_size: size,
                        motion_vector_scale: scale,
                    },
                    ctx.command_encoder(),
                    &adapter,
                )
            }
        };
        match done {
            Ok(commands) => ctx.add_command_buffer(commands),
            Err(e) => error_once!("DLSS: {e}"),
        }
        if let Some(s) = span {
            s.end(ctx.command_encoder());
        }
    }
}
