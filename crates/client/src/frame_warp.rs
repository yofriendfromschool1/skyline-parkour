//! Frame Warp: the finished picture is turned to where the mouse is *now*.
//!
//! A picture takes the game, the render thread and the card ten milliseconds and more from
//! reading the mouse to being done. Here the mouse is asked once more at the very end: a
//! thread of its own keeps the sum of its movement in memory the card can look into
//! (`hand.rs`), and when the picture is finished the card itself takes the newest number,
//! turns the picture by what has been added since, and only then comes the display on top.
//! No waiting is involved, and nothing about what is shown is guessed: it is the turn that the
//! next pictures will be drawn with.
//!
//! What can be guessed is where that will be, and a hand on its way mostly goes on. So the
//! city is drawn from the start as it will be seen when the picture is done, and only what
//! the guess was off by is left to turn. Otherwise a strip along the edge would be missing
//! in every picture of a fast turn, several degrees wide.
//!
//! This is our own. NVIDIA's Reflex 2 does the same with a library that is not in its public
//! SDK; see the report. The shader says how hands stay in place and gaps are filled.

use crate::hand::{self, Hand};
use crate::player::{Focus, MainCamera, Player};
use crate::settings::Settings;
use crate::viewmodel::{Arm, OwnBody};
use bevy::asset::{embedded_asset, load_embedded_asset};
use bevy::core_pipeline::upscaling::upscaling;
use bevy::core_pipeline::{Core2d, Core2dSystems, Core3d, Core3dSystems, FullscreenShader};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::camera::NormalizedRenderTarget;
use bevy::render::camera::ExtractedCamera;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, storage_buffer_sized, texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue, ViewQuery};
use bevy::render::view::{ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex};

/// What the shader needs to know of the picture; explained there.
#[derive(Clone, Copy, Default, ShaderType)]
struct Turn {
    back: Mat4,
    tilt: Mat4,
    bank: Mat4,
    past: Mat4,
    rate: Vec4,
    seen: IVec4,
    lens: Vec4,
    pivot: Vec4,
    own: [Vec4; 8],
    touch: [Vec4; 2],
}

/// How the picture now being made looks at the city, and by what the mouse turns it.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Aim {
    on: bool,
    turn: Turn,
    eye: Vec3,
    look: Quat,
    /// Counts up when there is no going from the last picture to this one.
    cuts: u32,
    /// What was foreseen in this picture, and how fast the hand was, counts a second.
    ahead: IVec2,
    pace: Vec2,
}

/// The view whose depth tells near from far.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct Overlooks;

/// How long ago the hand was asked, for pictures of late, and how much it had to add.
#[derive(Clone, Copy, Default, Debug)]
pub struct Told {
    /// Milliseconds from there until everything was on the picture.
    pub late: f32,
    /// Counts of the mouse that came after the picture was begun.
    pub added: IVec2,
    /// Those of them that were not foreseen: what the finished picture was turned by.
    pub turned: IVec2,
}

/// Seconds from asking the hand to asking it again, as pictures of late have taken; bits of
/// an f32. The card tells, whenever the mouse is moving.
static LEAD: AtomicU32 = AtomicU32::new(0);

/// What a picture says about [`LEAD`]: so much came while it was made, at such a pace.
fn learn(lead: f32, came: Vec2, pace: Vec2) -> f32 {
    // From slow movement there is nothing to learn: one count more or less is a lot.
    if pace.length() < 1500.0 {
        return lead;
    }
    let took = (came.dot(pace) / pace.length_squared()).clamp(0.0, 0.050);
    if lead == 0.0 { took } else { lead + (took - lead) * 0.06 }
}

/// Before the camera and the hands find their places: look where the mouse will be.
pub fn foresee(mut hand: ResMut<Hand>, mut player: ResMut<Player>, settings: Res<Settings>, focus: Res<Focus>, mut kept: ResMut<Kept>, state: Res<State<crate::session::Screen>>, fg: Option<Res<crate::frame_gen::FgRender>>) {
    kept.0 = None;
    hand.ahead = IVec2::ZERO;
    if !settings.graphics.frame_warp || !hand::listening() || !turns(&player, &focus, &state) || crate::frame_gen::active_odd(fg.as_deref()) {
        return;
    }
    let ahead = hand.after(f32::from_bits(LEAD.load(Acquire)));
    if ahead == IVec2::ZERO {
        return;
    }
    kept.0 = Some((player.yaw, player.pitch));
    player.glance(ahead.as_vec2(), &settings.controls);
    hand.ahead = ahead;
    if player.pitch.abs() >= crate::player::STEEP {
        // Straight up or down the view stops, however far the hand goes on.
        let c = &settings.controls;
        let k = player.count(c.sensitivity) * if c.invert_y { -1.0 } else { 1.0 };
        let went = kept.0.map_or(0.0, |v| v.1 - player.pitch);
        hand.ahead.y = (went / k).round() as i32;
    }
}

/// The true view while [`foresee`]'s is in place.
#[derive(Resource, Default)]
pub struct Kept(Option<(f32, f32)>);

/// When all pictures have taken what they need, the game gets its own view back, to the bit.
pub fn forget(mut player: ResMut<Player>, mut kept: ResMut<Kept>) {
    if let Some((yaw, pitch)) = kept.0.take() {
        (player.yaw, player.pitch) = (yaw, pitch);
    }
}

/// The mouse turns the view while running, and at no other time.
fn turns(player: &Player, focus: &Focus, state: &State<crate::session::Screen>) -> bool {
    focus.game && player.bot.is_none() && player.showroom.is_none() && *state.get() == crate::session::Screen::Playing
}

/// What comes back from the card, for whoever shows or checks it.
#[derive(Resource, Clone, Default)]
pub struct Reports(Arc<Mutex<Vec<Told>>>);

impl Reports {
    pub fn take(&self) -> Vec<Told> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Whether the card can look at the hand while it works, and not only when a picture is
/// handed to it.
static WATCHES: AtomicBool = AtomicBool::new(false);

pub struct FrameWarpPlugin;

impl Plugin for FrameWarpPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "frame_warp.wesl");
        let reports = Reports::default();
        app.init_resource::<Aim>().init_resource::<Kept>().insert_resource(reports.clone()).add_plugins((ExtractResourcePlugin::<Aim>::default(), ExtractComponentPlugin::<Overlooks>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .insert_resource(reports)
            .add_systems(RenderStartup, open)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(Core3d, (warp.after(Core3dSystems::PostProcess).before(crate::glass::Soften), over.after(upscaling)))
            .add_systems(Core2d, (warp.after(Core2dSystems::PostProcess).before(crate::glass::Soften), over.after(upscaling)))
            .add_systems(RenderGraph, collect.in_set(RenderGraphSystems::Finish));
    }
}

/// Round a point ahead of the camera, a view turned by `yaw` and `pitch`: from the new
/// one's directions into the old one's. The shader does the same.
#[cfg(test)]
fn turned(t: &Turn, yaw: f32, pitch: f32) -> Mat3 {
    let m = Mat3::from_mat4;
    m(t.back) * Mat3::from_rotation_y(yaw) * m(t.tilt) * Mat3::from_rotation_x(pitch) * m(t.bank)
}

fn taken_apart(look: Quat) -> (Mat4, Mat4, Mat4) {
    let (_, pitch, roll) = look.to_euler(EulerRot::YXZ);
    let (tilt, bank) = (Mat4::from_rotation_x(pitch), Mat4::from_rotation_z(roll));
    ((tilt * bank).inverse(), tilt, bank)
}

/// After the camera and the hands have found their places.
pub fn aim(
    mut aim: ResMut<Aim>,
    (settings, focus, player, hand, fg): (Res<Settings>, Res<Focus>, Res<Player>, Res<Hand>, Option<Res<crate::frame_gen::FgRender>>),
    cam: Query<(&Transform, &Projection), With<MainCamera>>,
    arms: Query<(&Arm, &InheritedVisibility)>,
    body: Query<&InheritedVisibility, With<OwnBody>>,
    windows: Query<&Window>,
    state: Res<State<crate::session::Screen>>,
) {
    let on = settings.graphics.frame_warp;
    if aim.on != on {
        aim.on = on;
    }
    if crate::frame_gen::active_odd(fg.as_deref()) {
        // Keep the even rendered frame's exact base pose & `hand.seen` so Frame Warp
        // rotates cached R_k strictly forward to the newest mouse input without double-stepping.
        return;
    }
    let (Ok((at, Projection::Perspective(lens))), Ok(window)) = (cam.single(), windows.single()) else { return };
    if !on {
        return;
    }
    let c = &settings.controls;
    let k = if turns(&player, &focus, &state) { player.count(c.sensitivity) } else { 0.0 };
    let (back, tilt, bank) = taken_apart(at.rotation);
    let outside = player.seen_from_outside(&settings);
    let tall = (lens.fov * 0.5).tan();
    let wide = tall * window.width() / window.height().max(1.0);
    let mut own = [Vec4::ZERO; 8];
    let mut put = |n: usize, a: Vec3, b: Vec3, radius: f32, kind: f32| (own[n * 2], own[n * 2 + 1]) = (a.extend(radius), b.extend(kind));
    let into = |p: Vec3| at.rotation.inverse() * (p - at.translation);
    let feet = player.sim.pos;
    if outside {
        // The runner turns with the view and keeps their place in the picture.
        put(0, into(feet), into(feet + Vec3::Y * 1.65), 0.62, 1.0);
    } else {
        for (n, (arm, seen)) in arms.iter().take(2).enumerate() {
            if seen.get() {
                let (elbow, tips) = arm.reach();
                put(n, elbow, tips, 0.17, 1.0);
            }
        }
        if body.iter().any(|v| v.get()) {
            put(2, into(feet), into(feet + Vec3::Y * (player.sim.eye_height() - 0.42).max(0.1)), 0.42, 2.0);
        }
    }
    // What the runner stands on or runs along comes close to them and is not theirs.
    let mut touch = [Vec4::new(0.0, 0.0, 0.0, -1.0); 2];
    let mut plane = |n: usize, normal: Vec3, on: Vec3, thick: f32| {
        let facing = at.rotation.inverse() * normal;
        touch[n] = facing.extend(facing.dot(into(on)) + thick);
    };
    if player.sim.grounded {
        plane(0, Vec3::Y, feet, 0.035);
    }
    if let Some(n) = player.sim.wall_normal() {
        plane(1, n, feet - n * (player.sim.capsule().radius + 0.02), 0.03);
    }
    let flip = if c.invert_y { -1.0 } else { 1.0 };
    let room = [player.pitch - crate::player::STEEP, player.pitch + crate::player::STEEP];
    let pivot = if outside { into(player.pivot).extend(1.0) } else { Vec4::ZERO };
    if aim.eye.distance(at.translation) > 4.0 {
        aim.cuts = aim.cuts.wrapping_add(1);
    }
    aim.turn = Turn {
        back,
        tilt,
        bank,
        past: Mat4::IDENTITY,
        // Down is a smaller pitch; the lowest there is may be less than all of it away.
        rate: Vec4::new(k, k * flip, -room[1], -room[0]),
        seen: hand.seen.wrapping_add(hand.ahead).extend(0).extend(0),
        lens: Vec4::new(wide, tall, lens.near, 0.0),
        pivot,
        own,
        touch,
    };
    (aim.eye, aim.look) = (at.translation, at.rotation);
    (aim.ahead, aim.pace) = (hand.ahead, hand.pace[0]);
}

// --- on the card -------------------------------------------------------------------------

/// Slots for what comes back: a few pictures can be on their way at once.
const SLOTS: usize = 4;

struct Slot {
    buffer: Buffer,
    /// 0 free, 1 written to in this picture, 2 waited for.
    state: Arc<AtomicU64>,
}

#[derive(Resource)]
struct Kit {
    first: BindGroupLayoutDescriptor,
    hand: BindGroupLayoutDescriptor,
    /// For one sample a pixel, and for several.
    old: [BindGroupLayoutDescriptor; 2],
    shader: Handle<bevy::shader::Shader>,
    full: VertexState,
    latch: CachedComputePipelineId,
    /// By the format of the picture, and whether depth has several samples: turning, and
    /// remembering.
    pipes: Mutex<HashMap<(TextureFormat, bool), [CachedRenderPipelineId; 2]>>,
    smooth: bevy::render::render_resource::Sampler,
    turn: UniformBuffer<Turn>,
    /// The sum of the hand's movement, where the hand writes it itself or else we do.
    watched: Buffer,
    latched: Buffer,
    /// The last picture, half as large.
    past: Option<(UVec2, TextureView)>,
    /// How the last picture was looked at.
    was: Option<(Vec3, Quat, u32)>,
    times: Option<(QuerySet, Buffer)>,
    slots: Vec<Slot>,
    period: f32,
}

/// Memory that a thread can go on writing to while the card reads it.
///
/// Nothing that comes with Bevy offers that: a buffer belongs to one of the two at a time.
/// So this one is made with Vulkan itself. The card takes one number out of it, once a
/// picture, and whichever it gets is a sum that was true a moment ago.
#[allow(unsafe_code)]
fn watched(device: &RenderDevice) -> Option<Buffer> {
    use ash::vk;
    use wgpu::hal::api::Vulkan;
    const SIZE: u64 = 64;
    let device = device.wgpu_device();
    // SAFETY: the handles belong to this very device, which lives until the program ends. The
    // buffer has the size and at least the uses that are told to wgpu, is filled before
    // anybody reads it, and its memory is never given back: the thread keeps writing to it.
    // It is coherent, so that no flushing is needed, and written in one piece of eight bytes.
    unsafe {
        let raw = {
            let hal = device.as_hal::<Vulkan>()?;
            let vulkan = hal.raw_device();
            let info = vk::BufferCreateInfo::default().size(SIZE).usage(vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST).sharing_mode(vk::SharingMode::EXCLUSIVE);
            let raw = vulkan.create_buffer(&info, None).ok()?;
            let needs = vulkan.get_buffer_memory_requirements(raw);
            let kinds = hal.shared_instance().raw_instance().get_physical_device_memory_properties(hal.raw_physical_device());
            let want = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let fits = |k: &u32| needs.memory_type_bits & (1 << k) != 0 && kinds.memory_types[*k as usize].property_flags.contains(want);
            // The computer's own memory rather than the card's: closest to the hand.
            let own = |k: &u32| !kinds.memory_types[*k as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL);
            let kind = (0..kinds.memory_type_count).find(|k| fits(k) && own(k)).or_else(|| (0..kinds.memory_type_count).find(fits))?;
            let memory = vulkan.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(kind), None).ok()?;
            vulkan.bind_buffer_memory(raw, memory, 0).ok()?;
            let place = vulkan.map_memory(memory, 0, SIZE, vk::MemoryMapFlags::empty()).ok()?;
            std::ptr::write_bytes(place.cast::<u8>(), 0, SIZE as usize);
            hand::show(place.cast::<AtomicU64>());
            wgpu::hal::vulkan::Buffer::from_raw(raw)
        };
        let told = wgpu::BufferDescriptor { label: Some("hand"), size: SIZE, usage: BufferUsages::STORAGE | BufferUsages::COPY_DST, mapped_at_creation: false };
        Some(device.create_buffer_from_hal::<Vulkan>(raw, &told).into())
    }
}

fn open(mut commands: Commands, (device, queue, cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>), full: Res<FullscreenShader>, assets: Res<AssetServer>) {
    let color = || texture_2d(TextureSampleType::Float { filterable: true });
    let stages = ShaderStages::FRAGMENT | ShaderStages::COMPUTE;
    let first = BindGroupLayoutDescriptor::new("frame warp", &BindGroupLayoutEntries::sequential(stages, (uniform_buffer::<Turn>(false), color())));
    let hand = BindGroupLayoutDescriptor::new("frame warp hand", &BindGroupLayoutEntries::sequential(ShaderStages::COMPUTE, (storage_buffer_read_only_sized(false, None), storage_buffer_sized(false, None))));
    let old = [false, true].map(|many| {
        let deep = if many { texture_depth_2d_multisampled() } else { texture_depth_2d() };
        BindGroupLayoutDescriptor::new("frame warp city", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (storage_buffer_read_only_sized(false, None), sampler(SamplerBindingType::Filtering), color(), deep)))
    });
    let shader: Handle<bevy::shader::Shader> = load_embedded_asset!(assets.as_ref(), "frame_warp.wesl");
    let latch = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("frame warp latch".into()),
        layout: vec![first.clone(), hand.clone()],
        shader: shader.clone(),
        entry_point: Some("latch".into()),
        ..default()
    });
    let plain = |label: &'static str, size: u64, usage: BufferUsages| device.create_buffer(&BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
    let watched = watched(&device).inspect(|_| WATCHES.store(true, Release)).unwrap_or_else(|| plain("hand", 64, BufferUsages::STORAGE | BufferUsages::COPY_DST));
    let can = device.features();
    let times = can.contains(WgpuFeatures::TIMESTAMP_QUERY | WgpuFeatures::TIMESTAMP_QUERY_INSIDE_ENCODERS).then(|| {
        let set = device.wgpu_device().create_query_set(&wgpu::QuerySetDescriptor { label: Some("frame warp"), ty: wgpu::QueryType::Timestamp, count: 2 });
        (QuerySet(set), plain("frame warp times", 16, BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC))
    });
    commands.insert_resource(Kit {
        first,
        hand,
        old,
        shader,
        full: full.to_vertex_state(),
        latch,
        pipes: Mutex::default(),
        smooth: device.create_sampler(&SamplerDescriptor { label: Some("frame warp"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() }),
        turn: UniformBuffer::from(Turn::default()),
        watched,
        latched: plain("frame warp latched", 128, BufferUsages::STORAGE | BufferUsages::COPY_SRC),
        past: None,
        was: None,
        times,
        slots: (0..SLOTS).map(|_| Slot { buffer: plain("frame warp report", 32, BufferUsages::MAP_READ | BufferUsages::COPY_DST), state: Arc::default() }).collect(),
        period: queue.get_timestamp_period(),
    });
}

/// Everything there is, for one picture.
struct QuerySet(wgpu::QuerySet);

fn prepare(mut kit: ResMut<Kit>, aim: Res<Aim>, (device, queue, cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>), views: Query<(&ViewTarget, &ExtractedCamera)>, eye: Query<&ViewDepthStencilTexture, With<Overlooks>>) {
    let kit = &mut *kit;
    if !aim.on {
        // What is not used takes no room.
        (kit.past, kit.was) = (None, None);
        return;
    }
    let Some((target, camera)) = views.iter().find(|v| on_window(v.1)) else { return };
    let whole = camera.physical_target_size.unwrap_or(UVec2::ONE);
    let half = (whole / 2).max(UVec2::ONE);
    if kit.past.as_ref().is_none_or(|p| p.0 != half) {
        let t = device.create_texture(&TextureDescriptor {
            label: Some("frame warp past"),
            size: Extent3d { width: half.x, height: half.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        kit.past = Some((half, t.create_view(&default())));
        kit.was = None;
    }
    let mut turn = aim.turn;
    if let Some((eye, look, cuts)) = kit.was.replace((aim.eye, aim.look, aim.cuts))
        && cuts == aim.cuts
    {
        let back = look.inverse();
        turn.past = Mat4::from_rotation_translation(back * aim.look, back * (aim.eye - eye));
        turn.lens.w = 1.0;
    }
    kit.turn.set(turn);
    kit.turn.write_buffer(&device, &queue);
    let many = eye.single().is_ok_and(|d| d.texture().sample_count() > 1);
    let format = target.main_texture_format();
    kit.pipes.lock().unwrap().entry((format, many)).or_insert_with(|| {
        let pipe = |entry: &'static str, format: TextureFormat| {
            cache.queue_render_pipeline(RenderPipelineDescriptor {
                label: Some(format!("frame {entry}").into()),
                layout: vec![kit.first.clone(), kit.old[many as usize].clone()],
                vertex: kit.full.clone(),
                fragment: Some(FragmentState {
                    shader: kit.shader.clone(),
                    shader_defs: if many { vec!["MANY".into()] } else { vec![] },
                    entry_point: Some(entry.into()),
                    targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                    ..default()
                }),
                ..default()
            })
        };
        [pipe("warp", format), pipe("remember", TextureFormat::Rgba16Float)]
    });
}

fn on_window(c: &ExtractedCamera) -> bool {
    matches!(c.target, Some(NormalizedRenderTarget::Window(_)))
}

fn warp(view: ViewQuery<(&ViewTarget, &ExtractedCamera)>, eye: Query<&ViewDepthStencilTexture, With<Overlooks>>, (kit, fg_kit, fg_render, aim, cache, queue): (Option<Res<Kit>>, Option<Res<crate::frame_gen::FgKit>>, Option<Res<crate::frame_gen::FgRender>>, Res<Aim>, Res<PipelineCache>, Res<RenderQueue>), mut ctx: RenderContext) {
    let (target, camera) = view.into_inner();
    let Some(kit) = kit else { return };
    if !aim.on || !on_window(camera) {
        return;
    }
    let fg_odd = fg_render.as_ref().is_some_and(|f| f.on && !f.even);
    let Some((many, deep)) = (if fg_odd {
        fg_kit.as_ref().and_then(|k| k.cached_depth_view()).map(|v| (false, v))
    } else if let Ok(deep) = eye.single() {
        Some((deep.texture().sample_count() > 1, deep.texture().create_view(&TextureViewDescriptor { aspect: TextureAspect::DepthOnly, ..default() })))
    } else {
        fg_kit.as_ref().and_then(|k| k.cached_depth_view()).map(|v| (false, v))
    }) else {
        return;
    };
    let ids = kit.pipes.lock().unwrap().get(&(target.main_texture_format(), many)).copied();
    let (Some([warp, remember]), Some((_, past)), Some(turn), Some(latch)) = (ids, &kit.past, kit.turn.binding(), cache.get_compute_pipeline(kit.latch)) else { return };
    let (Some(warp), Some(remember)) = (cache.get_render_pipeline(warp), cache.get_render_pipeline(remember)) else { return };
    if !WATCHES.load(Acquire) {
        // The next best: the newest there is when the picture is handed over.
        let now = hand::total();
        queue.write_buffer(&kit.watched, 0, bytemuck::cast_slice(&[now.x, now.y]));
    }
    let device = ctx.render_device().clone();
    let timing = ctx.diagnostic_recorder();
    let timing = timing.as_deref();
    let first = cache.get_bind_group_layout(&kit.first);
    let step = target.post_process_write();
    let group = device.create_bind_group("frame warp", &first, &BindGroupEntries::sequential((turn.clone(), step.source)));
    let own = device.create_bind_group("frame warp hand", &cache.get_bind_group_layout(&kit.hand), &BindGroupEntries::sequential((kit.watched.as_entire_binding(), kit.latched.as_entire_binding())));
    // The past is read by the first and written by the second, which must not hold it.
    let city = [past, step.source].map(|before| device.create_bind_group("frame warp city", &cache.get_bind_group_layout(&kit.old[many as usize]), &BindGroupEntries::sequential((kit.latched.as_entire_binding(), &kit.smooth, before, &deep))));
    let encoder = ctx.command_encoder();
    {
        let writes = kit.times.as_ref().map(|t| wgpu::ComputePassTimestampWrites { query_set: &t.0.0, beginning_of_pass_write_index: None, end_of_pass_write_index: Some(0) });
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("frame warp latch"), timestamp_writes: writes });
        pass.set_pipeline(latch);
        pass.set_bind_group(0, &group, &[]);
        pass.set_bind_group(1, &own, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    for (label, pipe, to, city) in [("frame warp", warp, step.destination, &city[0]), ("frame warp past", remember, past, &city[1])] {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: Operations::default() })],
            ..default()
        });
        let span = timing.map(|t| t.pass_span(&mut pass, label));
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.set_bind_group(1, city, &[]);
        pass.draw(0..3, 0..1);
        if let Some(s) = span {
            s.end(&mut pass);
        }
    }
}

/// When everything is on the picture: how long ago the hand was asked.
fn over(view: ViewQuery<&ExtractedCamera>, (kit, aim): (Option<Res<Kit>>, Res<Aim>), mut ctx: RenderContext) {
    let Some(kit) = kit else { return };
    if !aim.on || !on_window(view.into_inner()) || kit.past.is_none() {
        return;
    }
    let Some(slot) = kit.slots.iter().find(|s| s.state.load(Acquire) == 0) else { return };
    let encoder = ctx.command_encoder();
    if let Some((set, times)) = &kit.times {
        encoder.write_timestamp(&set.0, 1);
        encoder.resolve_query_set(&set.0, 0..2, times, 0);
        encoder.copy_buffer_to_buffer(times, 0, &slot.buffer, 0, 16);
    }
    encoder.copy_buffer_to_buffer(&kit.latched, 112, &slot.buffer, 16, 16);
    slot.state.store(1, Release);
}

/// After the picture is handed over, ask for what it has to tell.
fn collect(kit: Option<Res<Kit>>, reports: Res<Reports>, aim: Res<Aim>) {
    let Some(kit) = kit else { return };
    for slot in kit.slots.iter().filter(|s| s.state.load(Acquire) == 1) {
        slot.state.store(2, Release);
        let (buffer, state, reports, period) = (slot.buffer.clone(), slot.state.clone(), reports.0.clone(), kit.period);
        let (ahead, pace) = (aim.ahead, aim.pace);
        slot.buffer.slice(..).map_async(MapMode::Read, move |ok| {
            if ok.is_ok() {
                if let Ok(raw) = buffer.slice(..).get_mapped_range() {
                    let word = |k: usize| i64::from_le_bytes(raw[k * 8..k * 8 + 8].try_into().unwrap());
                    let half = |k: usize| i32::from_le_bytes(raw[k * 4..k * 4 + 4].try_into().unwrap());
                    let late = (word(1) - word(0)) as f32 * period * 1e-6;
                    let turned = IVec2::new(half(4), half(5)).wrapping_sub(IVec2::new(half(6), half(7)));
                    let told = Told { late: if (0.0..100.0).contains(&late) { late } else { 0.0 }, added: turned.wrapping_add(ahead), turned };
                    LEAD.store(learn(f32::from_bits(LEAD.load(Acquire)), told.added.as_vec2(), pace).to_bits(), Release);
                    let mut all = reports.lock().unwrap();
                    if all.len() < 4096 {
                        all.push(told);
                    }
                }
                buffer.unmap();
            }
            state.store(0, Release);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::encase;
    use wgpu::util::DeviceExt;

    const W: u32 = 640;
    const H: u32 = 360;
    /// One count of the mouse in these tests.
    const COUNT: f32 = 0.001;
    const NEAR: f32 = 0.04;

    /// The shader itself, on a card, without the rest of the game.
    struct Bench {
        device: wgpu::Device,
        queue: wgpu::Queue,
        latch: wgpu::ComputePipeline,
        warp: wgpu::RenderPipeline,
        remember: wgpu::RenderPipeline,
        depth: wgpu::RenderPipeline,
        smooth: wgpu::Sampler,
    }

    /// A picture: colours, and how far off everything is.
    struct Shot {
        color: Vec<[f32; 4]>,
        far: Vec<f32>,
    }

    impl Bench {
        /// Nothing on a computer without a graphics card.
        fn new() -> Option<Self> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
            let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
            let (device, queue) = bevy::tasks::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
            // The one thing in it that is not plain WGSL: how many samples depth has.
            let source: String = include_str!("frame_warp.wesl").lines().filter(|l| !l.starts_with("@if(MANY)")).map(|l| format!("{}\n", l.replace("@if(!MANY) ", ""))).collect();
            // And depth, which nobody may write to but by drawing.
            let source = source
                + "
                @group(0) @binding(0) var far_: texture_2d<f32>;
                struct Out { @builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32> }
                @vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
                    let uv = vec2<f32>(f32(i >> 1u), f32(i & 1u)) * 2.0;
                    return Out(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), uv);
                }
                @fragment fn deepen(@builtin(position) at: vec4<f32>) -> @builtin(frag_depth) f32 {
                    return 0.04 / textureLoad(far_, vec2<i32>(at.xy), 0).x;
                }";
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) });
            let pipe = |entry: &str, format: Option<wgpu::TextureFormat>| {
                let targets = format.map(|format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL }));
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    vertex: wgpu::VertexState { module: &module, entry_point: Some("whole"), compilation_options: Default::default(), buffers: &[] },
                    primitive: Default::default(),
                    depth_stencil: format.is_none().then(|| wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(entry), compilation_options: Default::default(), targets: targets.as_slice() }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let latch = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("latch"), compilation_options: Default::default(), cache: None });
            let (warp, remember, depth) = (pipe("warp", Some(wgpu::TextureFormat::Rgba32Float)), pipe("remember", Some(wgpu::TextureFormat::Rgba16Float)), pipe("deepen", None));
            let smooth = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
            Some(Self { device, queue, latch, warp, remember, depth, smooth })
        }

        fn texture(&self, format: wgpu::TextureFormat, size: (u32, u32), usage: wgpu::TextureUsages, data: Option<&[u8]>) -> wgpu::Texture {
            let d = wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: usage | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] };
            match data {
                Some(data) => self.device.create_texture_with_data(&self.queue, &d, Default::default(), data),
                None => self.device.create_texture(&d),
            }
        }

        /// Turn a picture for a hand that has moved by so many counts; `past` is what was
        /// remembered of the picture before, and is made anew.
        fn turn(&self, shot: &Shot, turn: Turn, moved: IVec2, past: &wgpu::Texture) -> Vec<[f32; 4]> {
            let d = &self.device;
            let half: Vec<u8> = shot.color.iter().flatten().flat_map(|v| half_of(*v).to_le_bytes()).collect();
            let picture = self.texture(wgpu::TextureFormat::Rgba16Float, (W, H), wgpu::TextureUsages::empty(), Some(&half));
            let far = self.texture(wgpu::TextureFormat::R32Float, (W, H), wgpu::TextureUsages::empty(), Some(bytemuck::cast_slice(&shot.far)));
            let deep = self.texture(wgpu::TextureFormat::Depth32Float, (W, H), wgpu::TextureUsages::RENDER_ATTACHMENT, None);
            let out = self.texture(wgpu::TextureFormat::Rgba32Float, (W, H), wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, None);
            let view = |t: &wgpu::Texture| t.create_view(&Default::default());
            let mut bytes = encase::UniformBuffer::new(Vec::new());
            bytes.write(&turn).unwrap();
            let how = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes.into_inner(), usage: wgpu::BufferUsages::UNIFORM });
            let hand = turn.seen.xy() + moved;
            let hand = d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&[hand.x, hand.y, 0, 0]), usage: wgpu::BufferUsages::STORAGE });
            let latched = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: 128, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
            let back = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: (W * H * 16) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let bind = |layout: wgpu::BindGroupLayout, what: &[wgpu::BindingResource]| {
                let entries: Vec<_> = what.iter().enumerate().map(|(k, r)| wgpu::BindGroupEntry { binding: k as u32, resource: r.clone() }).collect();
                d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &entries })
            };
            let (picture, deep, past_view, out_view, far) = (view(&picture), view(&deep), view(past), view(&out), view(&far));
            let tv = wgpu::BindingResource::TextureView;
            let mut e = d.create_command_encoder(&Default::default());
            {
                let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &deep, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }), stencil_ops: None }), ..Default::default() });
                p.set_pipeline(&self.depth);
                p.set_bind_group(0, &bind(self.depth.get_bind_group_layout(0), &[tv(&far)]), &[]);
                p.draw(0..3, 0..1);
            }
            {
                let mut p = e.begin_compute_pass(&Default::default());
                p.set_pipeline(&self.latch);
                p.set_bind_group(0, &bind(self.latch.get_bind_group_layout(0), &[how.as_entire_binding(), tv(&picture)]), &[]);
                p.set_bind_group(1, &bind(self.latch.get_bind_group_layout(1), &[hand.as_entire_binding(), latched.as_entire_binding()]), &[]);
                p.dispatch_workgroups(1, 1, 1);
            }
            for (pipe, to) in [(&self.warp, &out_view), (&self.remember, &past_view)] {
                let first = std::ptr::eq(pipe, &self.warp);
                let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store };
                let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops })], ..Default::default() });
                p.set_pipeline(pipe);
                p.set_bind_group(0, &bind(pipe.get_bind_group_layout(0), &[how.as_entire_binding(), tv(&picture)]), &[]);
                let layout = pipe.get_bind_group_layout(1);
                let group = if first {
                    bind(layout, &[latched.as_entire_binding(), wgpu::BindingResource::Sampler(&self.smooth), tv(&past_view), tv(&deep)])
                } else {
                    d.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &layout,
                        entries: &[wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.smooth) }, wgpu::BindGroupEntry { binding: 3, resource: tv(&deep) }],
                    })
                };
                p.set_bind_group(1, &group, &[]);
                p.draw(0..3, 0..1);
            }
            e.copy_texture_to_buffer(out.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &back, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 16), rows_per_image: None } }, out.size());
            self.queue.submit([e.finish()]);
            back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let raw = back.slice(..).get_mapped_range().unwrap();
            bytemuck::cast_slice::<u8, [f32; 4]>(&raw).to_vec()
        }

        fn nothing_yet(&self) -> wgpu::Texture {
            self.texture(wgpu::TextureFormat::Rgba16Float, (W / 2, H / 2), wgpu::TextureUsages::RENDER_ATTACHMENT, None)
        }
    }

    /// Half as many bits, for numbers as they are in pictures.
    fn half_of(v: f32) -> u16 {
        if v <= 0.0 {
            return 0;
        }
        let b = v.to_bits();
        let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
        if e <= 0 { 0 } else { ((e as u32) << 10 | (b >> 13) & 0x3ff) as u16 }
    }

    /// A city of colours all round, never dark: what stands in each direction.
    fn city(d: Vec3) -> Vec3 {
        let (round, up) = (d.x.atan2(-d.z), d.y.asin());
        let w = |a: f32, b: f32| 0.55 + 0.17 * (round * a + up * 3.0).sin() + 0.13 * (up * b + round * 5.0).cos();
        Vec3::new(w(9.0, 7.0), w(13.0, 11.0), w(6.0, 15.0))
    }

    const TALL: f32 = 0.70;
    const WIDE: f32 = TALL * W as f32 / H as f32;

    fn ray(k: usize) -> Vec3 {
        let (x, y) = ((k as u32 % W) as f32 + 0.5, (k as u32 / W) as f32 + 0.5);
        Vec3::new((x / W as f32 * 2.0 - 1.0) * WIDE, (1.0 - y / H as f32 * 2.0) * TALL, -1.0)
    }

    fn look(yaw: f32, pitch: f32, roll: f32) -> Quat {
        Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll)
    }

    /// The city seen like this, with a hand in front of it if there is one.
    fn seen(at: Quat, hand: Option<(Vec3, Vec3, f32)>) -> Shot {
        let all = (0..(W * H) as usize).map(|k| {
            let d = ray(k);
            if let Some((a, b, r)) = hand {
                // Where the ray first meets the stick.
                if let Some(z) = (20..200).map(|n| n as f32 * 0.01).find(|z| {
                    let p = d * *z;
                    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                    p.distance(a + (b - a) * t) < r
                }) {
                    return (Vec4::new(1.0, 0.0, 0.0, 1.0), z);
                }
            }
            (city((at * d).normalize()).extend(1.0), 200.0)
        });
        let (color, far): (Vec<Vec4>, Vec<f32>) = all.unzip();
        Shot { color: color.into_iter().map(|c| c.to_array()).collect(), far }
    }

    fn plain(at: Quat) -> Turn {
        let (back, tilt, bank) = taken_apart(at);
        Turn { back, tilt, bank, rate: Vec4::new(COUNT, COUNT, -1.5, 1.5), seen: IVec4::new(1000, -500, 0, 0), lens: Vec4::new(WIDE, TALL, NEAR, 0.0), touch: [Vec4::new(0.0, 0.0, 0.0, -1.0); 2], ..default() }
    }

    fn rgb(c: &[f32; 4]) -> Vec3 {
        Vec3::new(c[0], c[1], c[2])
    }

    /// How long pictures take is learnt from the hand, whichever way it goes, and never from
    /// one that hardly moves.
    #[test]
    fn the_lead_is_learnt_from_what_came_too_late() {
        let mut lead = 0.0;
        for k in 0..200 {
            let turn = k as f32 * 0.37;
            let pace = Vec2::new(turn.cos(), turn.sin()) * 6000.0;
            lead = learn(lead, (pace * 0.0125).round(), pace);
        }
        assert!((lead - 0.0125).abs() < 0.0002, "{lead}");
        assert_eq!(learn(lead, Vec2::new(90.0, 0.0), Vec2::new(200.0, 0.0)), lead);
        // Somebody turned round in the middle: no time runs backwards.
        assert!(learn(0.0, Vec2::new(-50.0, 0.0), Vec2::new(9000.0, 0.0)) == 0.0);
        // One hitch does not make all the next pictures look far ahead.
        assert!(learn(lead, Vec2::new(9000.0, 0.0), Vec2::new(9000.0, 0.0)) < lead + 0.003);
    }

    /// Pictures look ahead, and the game does not hear of it, not by one bit.
    #[test]
    fn the_game_keeps_its_own_view() {
        use bevy::ecs::system::RunSystemOnce;
        let mut w = World::new();
        w.insert_resource(Player::new(Vec3::ZERO, 0.0));
        w.init_resource::<Kept>();
        let c = crate::settings::Controls::default();
        for (yaw, pitch) in [(0.1234567f32, 0.3f32), (6.2, 1.5399), (3.0, -1.54), (0.0, 0.0)] {
            let mut p = w.resource_mut::<Player>();
            (p.yaw, p.pitch) = (yaw, pitch);
            p.glance(Vec2::new(-321.0, 77.0), &c);
            assert!(p.yaw != yaw && p.pitch.abs() <= crate::player::STEEP);
            w.resource_mut::<Kept>().0 = Some((yaw, pitch));
            // Twice: the second time there is nothing left to give back.
            for _ in 0..2 {
                w.run_system_once(forget).unwrap();
                let p = w.resource::<Player>();
                assert_eq!((p.yaw.to_bits(), p.pitch.to_bits()), (yaw.to_bits(), pitch.to_bits()));
            }
        }
    }

    #[test]
    fn a_hand_at_rest_changes_not_one_bit() {
        let Some(b) = Bench::new() else { return };
        let at = look(0.7, -0.2, 0.05);
        let shot = seen(at, Some((Vec3::new(0.3, -0.5, -0.3), Vec3::new(0.2, -0.2, -0.7), 0.06)));
        let out = b.turn(&shot, plain(at), IVec2::ZERO, &b.nothing_yet());
        for (a, o) in shot.color.iter().zip(&out) {
            assert_eq!(a.map(half_of), o.map(half_of));
        }
    }

    #[test]
    fn a_flick_shows_what_the_next_picture_would() {
        let Some(b) = Bench::new() else { return };
        // Right and left, fifteen and thirty degrees, looking down and leaning as well.
        for (at, by) in [(look(0.0, 0.0, 0.0), Vec2::new(15.0, 0.0)), (look(1.1, 0.0, 0.0), Vec2::new(-30.0, 0.0)), (look(-0.4, -0.5, 0.0), Vec2::new(30.0, 0.0)), (look(2.0, 0.3, 0.2), Vec2::new(-15.0, 8.0))] {
            let counts = (by * std::f32::consts::PI / 180.0 / COUNT).round().as_ivec2();
            let (yaw, pitch, roll) = at.to_euler(EulerRot::YXZ);
            let to = look(yaw - counts.x as f32 * COUNT, pitch - counts.y as f32 * COUNT, roll);
            let (out, want) = (b.turn(&seen(at, None), plain(at), counts, &b.nothing_yet()), seen(to, None));
            let (mut worst, mut sum, mut known) = (0.0f32, 0.0, 0);
            for (k, (o, w)) in out.iter().zip(&want.color).enumerate() {
                assert!(rgb(o).min_element() > 0.15, "a black pixel at {k} for {by}");
                // Where the old picture had it, it must be what is there.
                let old = at.inverse() * (to * ray(k));
                let q = Vec2::new(old.x / (-old.z * WIDE), old.y / (-old.z * TALL));
                if old.z < 0.0 && q.abs().max_element() < 0.99 {
                    let off = (rgb(o) - rgb(w)).abs().max_element();
                    (worst, sum, known) = (worst.max(off), sum + off, known + 1);
                }
            }
            println!("{by} degrees: {:.0}% was in the old picture, off by {:.5} on average and {worst:.4} at most", known as f32 / out.len() as f32 * 100.0, sum / known as f32);
            assert!(known > out.len() / 3 && sum / (known as f32) < 0.002 && worst < 0.03, "{by}: {worst}");
            // The same sum as on this side.
            let m = turned(&plain(at), -counts.x as f32 * COUNT, -counts.y as f32 * COUNT);
            assert!((m * ray(777)).distance(at.inverse() * (to * ray(777))) < 1e-4);
        }
    }

    #[test]
    fn hands_stay_and_leave_no_copies() {
        let Some(b) = Bench::new() else { return };
        let at = look(0.2, -0.1, 0.0);
        let stick = (Vec3::new(0.34, -0.42, -0.45), Vec3::new(0.12, -0.10, -0.80), 0.07);
        let shot = seen(at, Some(stick));
        let mut t = plain(at);
        (t.own[0], t.own[1]) = (stick.0.extend(0.12), stick.1.extend(1.0));
        for by in [-260, 90, 420] {
            let out = b.turn(&shot, t, IVec2::new(by, 40), &b.nothing_yet());
            let red = |c: &[f32; 4]| c[0] > 0.93 && c[1] < 0.1;
            let hand = |k: usize| shot.far[k] < 10.0;
            let (mut kept, mut copies, mut all) = (0, 0, 0);
            for (k, o) in out.iter().enumerate() {
                if hand(k) {
                    all += 1;
                    kept += (*o == shot.color[k]) as usize;
                } else {
                    copies += red(o) as usize;
                    assert!(rgb(o).max_element() > 0.2, "black at {k}");
                }
            }
            println!("{by} counts: {kept} of {all} pixels of the hand kept, {copies} copies of it");
            assert_eq!(kept, all);
            assert_eq!(copies, 0);
        }
    }

    #[test]
    fn flicking_back_finds_what_was_seen_before() {
        let Some(b) = Bench::new() else { return };
        let past = b.nothing_yet();
        let (one, two) = (look(0.0, 0.05, 0.0), look(0.25, 0.05, 0.0));
        b.turn(&seen(one, None), plain(one), IVec2::ZERO, &past);
        // The next picture looks to the left; the hand has already come back most of the way.
        let mut t = plain(two);
        (t.past, t.lens.w) = (Mat4::from_quat(one.inverse() * two), 1.0);
        let counts = IVec2::new(200, 0);
        let to = look(0.05, 0.05, 0.0);
        let (out, want) = (b.turn(&seen(two, None), t, counts, &past), seen(to, None));
        // Wherever one of the two had been looking.
        let had = |at: Quat, k: usize| {
            let old = at.inverse() * (to * ray(k));
            Vec2::new(old.x / (-old.z * WIDE), old.y / (-old.z * TALL)).abs().max_element() < 0.98
        };
        let (mut worst, mut came) = (0.0f32, 0);
        for (k, (o, w)) in out.iter().zip(&want.color).enumerate() {
            if had(one, k) || had(two, k) {
                let e = (rgb(o) - rgb(w)).abs().max_element();
                worst = worst.max(e);
                came += !had(two, k) as usize;
            }
        }
        println!("{came} pixels came out of the picture before, off by {worst} at most");
        assert!(came > 15_000 && worst < 0.03, "{came} {worst}");
    }

    /// From behind, the camera goes round the runner: near things move more than far ones.
    #[test]
    fn going_round_the_runner_moves_near_things_more() {
        let Some(b) = Bench::new() else { return };
        // Pillars all round the pivot, three metres ahead of the camera, before a far city.
        let pivot = Vec3::new(0.0, 0.0, -3.0);
        let scene = |eye: Vec3, at: Quat| {
            let all = (0..(W * H) as usize).map(|k| {
                let d = at * ray(k);
                // A wall some way behind the runner.
                let z = (-9.0 - eye.z) / d.z;
                if z > 0.0 {
                    let p = eye + d * z;
                    let c = Vec3::new(0.5 + 0.3 * (p.x * 1.7).sin(), 0.5 + 0.3 * (p.y * 2.1).cos(), 0.6);
                    (c.extend(1.0).to_array(), z)
                } else {
                    ([0.5, 0.5, 0.5, 1.0], 500.0)
                }
            });
            let (color, far) = all.unzip();
            Shot { color, far }
        };
        let round = |yaw: f32| {
            let at = look(yaw, 0.0, 0.0);
            (pivot - at * pivot, at)
        };
        let (eye, at) = round(0.0);
        let mut t = plain(at);
        t.pivot = pivot.extend(1.0);
        let (to_eye, to) = round(-0.12);
        let (out, want) = (b.turn(&scene(eye, at), t, IVec2::new(120, 0), &b.nothing_yet()), scene(to_eye, to));
        let (mut sum, mut n) = (0.0, 0);
        for (k, (o, w)) in out.iter().zip(&want.color).enumerate() {
            let x = (k as u32 % W) as f32 / W as f32;
            if (0.2..0.8).contains(&x) {
                (sum, n) = (sum + (rgb(o) - rgb(w)).abs().max_element(), n + 1);
            }
        }
        println!("off by {} on average", sum / n as f32);
        assert!(sum / (n as f32) < 0.012, "{}", sum / n as f32);
    }
}
