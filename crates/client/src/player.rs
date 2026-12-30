//! Local player: input, the 120 Hz controller, and the first-person camera.

use crate::life::Streets;
use crate::room::Room;
use crate::args::Args;
use crate::binds::Action;
use crate::profile::Profile;
use crate::settings::{Settings, Thrusters};
use crate::city_view::CityRes;
use bevy::camera::Hdr;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use shared::bot::Bot;
use bevy::input::mouse::AccumulatedMouseScroll;
use shared::loadout::{Item, LeftGear, LegGear, Loadout};
use crate::loadout_ui::Slot;
use shared::movement::*;
use shared::world::CollisionWorld;
use shared::protocol::PlayerState;
use std::f32::consts::{PI, TAU};

#[derive(Component)]
pub struct MainCamera;

/// Whether gameplay input is live (no menu, not typing).
#[derive(Resource, Default)]
pub struct Focus {
    pub game: bool,
}

#[derive(Resource)]
pub struct Player {
    pub sim: PlayerSim,
    pub tune: Tuning,
    pub warp: u8,
    /// View angles, updated every frame rather than every tick.
    pub yaw: f32,
    pub pitch: f32,
    prev: Vec3,
    /// Moves done this frame, for sound, effects and the HUD.
    pub events: Vec<MoveEvent>,
    pub bot: Option<Bot>,
    pub loadout: Loadout,
    /// Worn instead of one's own for a trial, a race or a lesson.
    pub lent: Option<Loadout>,
    /// Where the events of the last tick begin.
    pub fresh: usize,
    /// Held in place until the start of a race.
    pub held: bool,
    level: u32,
    // Input latched between fixed ticks so quick taps are never missed.
    taps: Taps,
    /// Angle still to sweep in a smooth quickturn.
    turning: f32,
    /// The mouse has just been given back by a menu. The click that did it is no order
    /// to the gear, however long it is held.
    stale: bool,
    pub cam: CameraFeel,
    /// Being dressed: the camera walks round the runner.
    pub showroom: Option<Stage>,
    /// What the camera goes round in third person.
    pub pivot: Vec3,
    /// Follow-spectator camera target (e.g. surviving runner after lava elimination).
    pub spectate: Option<Vec3>,
}

/// The camera of the loadout screen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stage {
    /// What it should be looking at.
    pub slot: Option<Slot>,
    age: f32,
    /// Round from the front, how high, and how far off, as they are now.
    round: f32,
    high: f32,
    far: f32,
}

impl Stage {
    pub fn new(slot: Option<Slot>) -> Self {
        Self { slot, ..default() }
    }

    /// Where each slot is best seen from: to the side, height, distance.
    fn goal(slot: Option<Slot>, age: f32) -> (f32, f32, f32) {
        // Never quite still, so that the light plays on it.
        let sway = (age * 0.45).sin();
        match slot {
            None => (0.42 + sway * 0.50, 0.93, 4.9),
            // Close enough to see the weave of a glove, and what is strapped to the arm.
            Some(Slot::RightArm) => (-0.50 + sway * 0.20, 1.20, 1.95),
            Some(Slot::LeftArm) => (0.50 + sway * 0.20, 1.20, 1.95),
            Some(Slot::Back) => (PI - 0.55 + sway * 0.25, 1.24, 2.7),
            Some(Slot::RightLeg) => (-0.72 + sway * 0.22, 0.47, 2.5),
            Some(Slot::LeftLeg) => (0.72 + sway * 0.22, 0.47, 2.5),
        }
    }
}

impl Player {
    pub fn new(pos: Vec3, yaw: f32) -> Self {
        Self {
            sim: PlayerSim::new(pos, yaw),
            tune: Tuning::default(),
            warp: 0,
            yaw,
            pitch: 0.0,
            prev: pos,
            events: Vec::new(),
            bot: None,
            loadout: Loadout::default(),
            lent: None,
            fresh: 0,
            held: false,
            level: 1,
            taps: Taps::default(),
            turning: 0.0,
            stale: false,
            cam: CameraFeel::default(),
            showroom: None,
            pivot: pos,
            spectate: None,
        }
    }

    /// Radians the view turns for one count of the mouse.
    pub fn count(&self, sensitivity: f32) -> f32 {
        sensitivity * 0.01f32.to_radians() / self.cam.zoom.max(1.0)
    }

    /// Turn the eyes by so many counts of the mouse.
    pub fn glance(&mut self, counts: Vec2, c: &crate::settings::Controls) {
        let k = self.count(c.sensitivity);
        let flip = if c.invert_y { -1.0 } else { 1.0 };
        self.yaw = (self.yaw - counts.x * k).rem_euclid(TAU);
        self.pitch = (self.pitch - counts.y * k * flip).clamp(-STEEP, STEEP);
    }

    pub fn teleport(&mut self, pos: Vec3, yaw: f32) {
        self.sim.teleport(pos, yaw);
        self.prev = pos;
        (self.yaw, self.pitch) = (yaw, 0.0);
        self.warp = self.warp.wrapping_add(1);
        self.cam.eye = EYE_STAND;
        self.cam.lag = 0.0;
        self.bot = None;
    }

    #[cfg(test)]
    pub fn respawn_here(&mut self) {
        let (at, yaw) = (self.sim.safe_pos, self.sim.safe_yaw);
        self.teleport(at, yaw);
    }

    /// Whether the camera is behind the runner right now. Through a scope it never is.
    pub fn seen_from_outside(&self, settings: &Settings) -> bool {
        self.showroom.is_some() || settings.visuals.third_person && !self.sim.scoped
    }

    /// Feet position blended between ticks.
    pub fn smooth_pos(&self, alpha: f32) -> Vec3 {
        self.prev.lerp(self.sim.anchor(), alpha)
    }

    pub fn net_state(&self) -> PlayerState {
        PlayerState {
            pos: self.sim.anchor(),
            vel: self.sim.vel,
            yaw: self.sim.yaw,
            pitch: self.sim.pitch,
            state: self.sim.state,
            tier: self.sim.flow.tier,
            warp: self.warp,
            hook: self.sim.cable(),
            outfit: self.sim.outfit(self.level).pack(),
        }
    }
}

/// Presses waiting for the next tick.
#[derive(Clone, Copy, Default)]
struct Taps {
    jump: bool,
    down: bool,
    crouch: bool,
    charge: bool,
    rmb: bool,
    swap: bool,
    left: bool,
    right: bool,
    back: bool,
    leg: bool,
    hip: bool,
    interact: bool,
    quickturn: bool,
}

#[derive(Default)]
pub struct CameraFeel {
    eye: f32,
    /// Vertical smoothing left over from steps and vaults.
    lag: f32,
    last_y: f32,
    roll: f32,
    fov: f32,
    dip: f32,
    dip_v: f32,
    pub bob: f32,
    kick: f32,
    /// Short field-of-view kick on a dash.
    pub punch: f32,
    sway: Vec2,
    /// How far behind the runner the camera is right now, in third person.
    back: f32,
    /// How much closer the scope brings things, and how far that has got.
    pub scope: f32,
    zoom: f32,
}

pub fn spawn_camera(mut commands: Commands, settings: Res<Settings>) {
    commands.spawn((
        MainCamera,
        crate::upscale::Lens,
        crate::frame_warp::Overlooks,
        // Its depth is asked for once more at the very end.
        Camera3d { depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING).into(), ..default() },
        Projection::Perspective(PerspectiveProjection {
            fov: settings.view.fov.to_radians() * 0.7,
            near: 0.04,
            far: 10_000.0,
            ..default()
        }),
        Hdr,
        crate::sky::TONE,
        Transform::from_xyz(0.0, 60.0, 0.0),
    ));
}

/// How far up and down one can look.
pub const STEEP: f32 = 1.54;

/// Mouse look and tap latching: once per rendered frame.
pub fn look(
    mut player: ResMut<Player>,
    (motion, wheel): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    mut settings: ResMut<Settings>,
    focus: Res<Focus>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    time: Res<Time>,
    mut profile: ResMut<Profile>,
    (args, tools): (Res<Args>, Res<crate::debug::Overlay>),
) {
    if !focus.game {
        player.stale = true;
        return;
    }
    let first = player.stale;
    player.stale &= settings.binds.pressed(Action::UseRightArmGear, &keys, &mouse);
    // With the tools open, the main keyboard's = belongs to live tuning.
    let tuning = tools.open && keys.just_pressed(KeyCode::Equal);
    if settings.binds.just_pressed(Action::VelocityReadout, &keys, &mouse) && !tuning {
        settings.gameplay.telemetry = !settings.gameplay.telemetry;
        crate::menu::save(&settings, &args);
    }
    if settings.binds.just_pressed(Action::CameraMode, &keys, &mouse) {
        settings.visuals.third_person = !settings.visuals.third_person;
        crate::menu::save(&settings, &args);
    }
    let settings = &*settings;
    let hit = |a: Action| settings.binds.just_pressed(a, &keys, &mouse);
    if player.bot.is_none() {
        if player.sim.scoped {
            // The wheel zooms, by the same factor with every notch.
            player.cam.scope = (player.cam.scope.max(2.0) * 1.2f32.powf(wheel.delta.y.clamp(-4.0, 4.0))).clamp(2.0, 14.0);
        }
        player.glance(motion.delta, &settings.controls);
        player.cam.sway += motion.delta * 0.0006;
        if hit(Action::Quickturn180) {
            player.taps.quickturn = true;
            if settings.controls.smooth_quickturn {
                player.turning = PI;
            } else {
                player.yaw = (player.yaw + PI).rem_euclid(TAU);
            }
        }
        // The smooth version is over in twenty milliseconds.
        let sweep = player.turning.min(PI / QUICKTURN * time.delta_secs());
        player.turning -= sweep;
        player.yaw = (player.yaw + sweep).rem_euclid(TAU);
    }
    let own_key = settings.gameplay.thrusters_input == Thrusters::Dedicated;
    let taps = &mut player.taps;
    taps.right |= hit(Action::UseRightArmGear) && !first;
    taps.leg |= own_key && hit(Action::Thrusters);
    taps.jump |= hit(Action::UpMovement);
    taps.down |= hit(Action::DownMovement);
    taps.crouch |= hit(Action::Crouch);
    taps.charge |= hit(Action::Charge);
    taps.rmb |= mouse.just_pressed(MouseButton::Right);
    taps.swap |= hit(Action::VaultSwap);
    taps.left |= hit(Action::UseLeftArmGear);
    taps.back |= hit(Action::UseBackGear);
    taps.leg |= hit(Action::UseRightLeg);
    taps.hip |= hit(Action::UseLeftLeg);
    taps.interact |= hit(Action::Interact);
    // Number keys swap the left arm ONLY in Legacy mode (in Reborn Digit1..5 select Save Slots).
    if settings.gameplay.mode == shared::GameMode::Legacy {
        for (k, g) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8].into_iter().zip(LeftGear::ALL) {
            if keys.just_pressed(k) && profile.data.has(*g) && profile.data.loadout.left != *g {
                profile.data.loadout.left = *g;
                profile.touch();
            }
        }
    }
}

/// One controller step at 120 Hz.
pub fn simulate(
    mut player: ResMut<Player>,
    city: Res<CityRes>,
    focus: Res<Focus>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    settings: Res<Settings>,
    profile: Res<Profile>,
    (streets, room, fixed): (Option<Res<Streets>>, Res<Room>, Res<Time<Fixed>>),
    mut clock: Local<f64>,
) {
    let p = &mut *player;
    let world = &city.world;
    let held = |a: Action| focus.game && settings.binds.pressed(a, &keys, &mouse);
    let axis = |a: Action, b: Action| held(a) as i32 as f32 - held(b) as i32 as f32;
    let taps = std::mem::take(&mut p.taps);
    let own_key = settings.gameplay.thrusters_input == Thrusters::Dedicated;
    let mut input = MoveInput {
        wish: Vec2::new(axis(Action::MoveRight, Action::MoveLeft), axis(Action::MoveForward, Action::MoveBack)),
        yaw: p.yaw,
        pitch: p.pitch,
        jump: held(Action::UpMovement) || taps.jump,
        down: held(Action::DownMovement) || taps.down,
        crouch: held(Action::Crouch) || taps.crouch,
        charge: held(Action::Charge) || taps.charge,
        rmb: (city.city.mode == shared::GameMode::Reborn && focus.game && mouse.pressed(MouseButton::Right)) || taps.rmb,
        swap: held(Action::VaultSwap) || taps.swap,
        walk: held(Action::Walk),
        left: held(Action::UseLeftArmGear) || taps.left,
        right: (held(Action::UseRightArmGear) && !p.stale) || taps.right,
        back: held(Action::UseBackGear) || taps.back,
        leg: held(Action::UseRightLeg) || (own_key && p.loadout.leg == LegGear::Thrusters && held(Action::Thrusters)) || taps.leg,
        hip: held(Action::UseLeftLeg) || taps.hip,
        interact: held(Action::Interact) || taps.interact,
        quickturn: taps.quickturn,
    };
    if p.held {
        // On the grid: looking round is all one can do.
        input = MoveInput { yaw: p.yaw, pitch: p.pitch, ..default() };
    }
    let own = profile.data.loadout;
    p.sim.mode = city.city.mode;
    p.sim.reborn_loadout = profile.data.reborn_loadout;
    let lava = city.city.is_lava_map;
    if lava {
        // Skill alone up the tower: no gear key does anything, in either city.
        (input.left, input.right, input.back, input.leg, input.hip, input.rmb) = (false, false, false, false, false, false);
        p.sim.reborn_loadout.primary = shared::loadout::RebornPrimary::SwingGrappler;
        p.sim.reborn_loadout.surge = false;
    }
    if city.city.mode == shared::GameMode::Reborn {
        // Pure Reborn mode: neutral visual-only appearance struct, ZERO Legacy perks/gear!
        let vis = profile.data.reborn_loadout.visual_only();
        let vis = if lava { vis.climbers() } else { vis };
        p.loadout = vis;
        p.sim.loadout = vis;
        p.sim.vault_control = VaultControl::Auto;
    } else {
        p.loadout = p.lent.map_or(own, |l| l.lent_to(&own));
        if lava {
            p.loadout = p.loadout.climbers();
        }
        p.sim.loadout = p.loadout;
        p.sim.vault_control = settings.gameplay.vault_control;
    }
    p.sim.level = profile.data.gear_level();
    p.sim.axe_tap = settings.gameplay.tap_to_ice_axe;
    p.sim.downshift_mode = settings.gameplay.downshift_mode;
    p.sim.downshift_boots = settings.gameplay.downshift_requires_boots;
    p.sim.allow_downslam = settings.gameplay.allow_downslam;
    if world.clutter_cleared() != settings.gameplay.disable_props {
        world.clear_clutter(settings.gameplay.disable_props);
    }
    p.sim.thrusters_key = own_key;
    // The runner lets go of Up when it likes.
    p.sim.hold_to_wallrun = settings.gameplay.hold_to_wallrun && p.bot.is_none();
    p.level = profile.data.level();

    if let Some(bot) = &mut p.bot {
        if bot.done() {
            p.bot = None;
        } else {
            input = bot.think(&p.sim, world, shared::SIM_DT);
            // Turn the view smoothly even though the bot snaps its heading.
            let want = input.yaw;
            p.yaw = shared::interp::lerp_angle(p.yaw, want, 0.07);
            let look = if input.pitch == 0.0 { -0.06 } else { input.pitch };
            p.pitch += (look - p.pitch) * if look > 0.0 { 0.10 } else { 0.03 };
        }
    }
    p.prev = p.sim.anchor();
    // The clock of the world at the end of this tick: a tick at a time, kept from drifting
    // away from what the server says.
    let now = room.clock - fixed.overstep().as_secs_f64();
    *clock = if (*clock - now).abs() > 0.2 { now } else { *clock + shared::SIM_DT as f64 + (now - *clock).clamp(-0.02, 0.02) * 0.05 };
    if city.city.mode == shared::GameMode::Reborn {
        p.sim.step_with_trams(&input, world, &city.city.features, &p.tune, shared::SIM_DT, &city.city.trams, *clock);
    } else if let Some(s) = &streets {
        p.sim.step_among(&input, world, &city.city.features, &p.tune, shared::SIM_DT, &s.0, *clock);
    } else {
        p.sim.step(&input, world, &city.city.features, &p.tune, shared::SIM_DT);
    }
    // On the roof of a car that turns, the view turns too.
    p.yaw = (p.yaw + std::mem::take(&mut p.sim.turned)).rem_euclid(TAU);
    if p.sim.events.contains(&MoveEvent::Respawned) {
        p.prev = p.sim.anchor();
        p.yaw = p.sim.safe_yaw;
        p.pitch = 0.0;
        p.warp = p.warp.wrapping_add(1);
    }
    if p.sim.events.iter().any(|e| matches!(e, MoveEvent::Blink { .. })) {
        // Here now, not on the way: for our eyes and for everyone else's.
        p.prev = p.sim.anchor();
        p.warp = p.warp.wrapping_add(1);
        p.cam.lag = 0.0;
        p.cam.punch = 1.0;
    }
    let mut ev = std::mem::take(&mut p.sim.events);
    p.fresh = p.events.len();
    p.events.append(&mut ev);
}

/// Place the camera with everything that makes speed and impact felt.
pub fn camera(
    mut player: ResMut<Player>,
    mut cam: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    settings: Res<Settings>,
    args: Res<Args>,
    shot: Res<crate::debug::ShotIndex>,
    (session, city): (Res<crate::session::Session>, Res<CityRes>),
) {
    let world = &city.world;
    let Ok((mut tf, mut proj)) = cam.single_mut() else { return };
    if args.follow > 0 {
        // Chase camera, for watching how other players look.
        if let Some(s) = session.remotes.values().filter_map(|r| r.shown).max_by(|a, b| a.vel.length().total_cmp(&b.vel.length())) {
            let side = look_flat(s.yaw + 0.75 + shot.0 as f32 * 0.5);
            *tf = Transform::from_translation(s.pos - side * 3.6 + Vec3::Y * 1.9).looking_at(s.pos + Vec3::Y * 0.95, Vec3::Y);
        }
        return;
    }
    if let Some(&[x, y, z, yaw, pitch]) = args.views.get(shot.0) {
        *tf = Transform::from_xyz(x, y, z).with_rotation(Quat::from_euler(EulerRot::YXZ, yaw.to_radians(), pitch.to_radians(), 0.0));
        if let Projection::Perspective(p) = &mut *proj {
            p.fov = vertical_fov(settings.view.fov, p.aspect_ratio);
        }
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let p = &mut *player;
    let outside = p.seen_from_outside(&settings);
    let feet = p.smooth_pos(fixed.overstep_fraction());
    let (shake, lean_k, bob_k) = (settings.view.shake, settings.view.roll, settings.view.bob);
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    for e in &p.events {
        match e {
            MoveEvent::Land { impact } => p.cam.dip_v -= (impact * 0.11).min(3.4),
            MoveEvent::HardLanding { damage } => {
                p.cam.dip_v -= 4.5;
                p.cam.kick += (damage * 0.003).min(0.2);
            }
            MoveEvent::MatLanding => p.cam.dip_v -= 3.0,
            MoveEvent::Trick(t) if t.grade() == Grade::Dash => {
                p.cam.dip_v += 0.9;
                p.cam.punch = 1.0;
            }
            MoveEvent::Spark(_) => {
                p.cam.dip_v += 1.4;
                p.cam.punch = 0.8;
            }
            MoveEvent::HookFired(_) | MoveEvent::Roped(_) | MoveEvent::AxeStuck(_) => p.cam.punch = 0.5,
            MoveEvent::Pierce(_) => {
                p.cam.dip_v += 1.0;
                p.cam.punch = 1.0;
            }
            MoveEvent::Parry(_) => {
                p.cam.dip_v -= 2.6;
                p.cam.punch = 1.2;
            }
            MoveEvent::Through { .. } => p.cam.punch = 1.4,
            MoveEvent::Upshift => {
                p.cam.dip_v += 2.4;
                p.cam.punch = 0.9;
            }
            MoveEvent::Door { act: DoorAct::Smash, .. } => p.cam.dip_v -= 0.9,
            MoveEvent::Trick(Trick::SpringVault | Trick::DeckLanding | Trick::StimLeap | Trick::CanHop | Trick::AxeLeap | Trick::TetherLaunch) => {
                p.cam.dip_v += 1.3;
                p.cam.punch = 0.8;
            }
            MoveEvent::Pulse(_) => {
                p.cam.dip_v += 1.6;
                p.cam.punch = 0.9;
            }
            MoveEvent::Jets => p.cam.dip_v += 1.3,
            MoveEvent::Trick(Trick::SpringPad) => p.cam.dip_v += 1.8,
            // Weight dropping: the view sinks and opens up.
            MoveEvent::Trick(Trick::Downshift | Trick::Downslam) => {
                p.cam.dip_v -= 2.2;
                p.cam.punch = 0.6;
            }
            MoveEvent::Trick(Trick::LongJump | Trick::HighJump | Trick::Slj | Trick::Springboard | Trick::MonkeyHop | Trick::Wcb | Trick::DoubleWcb) => p.cam.dip_v += 1.1,
            MoveEvent::Trick(Trick::WingBoost | Trick::GlideBoost) => p.cam.punch = 1.2,
            MoveEvent::Trick(Trick::SpeedVault) => p.cam.punch = p.cam.punch.max(0.7),
            MoveEvent::Trick(Trick::WallKick) => p.cam.dip_v += 0.7,
            _ => {}
        }
    }
    let c = &mut p.cam;
    c.eye += (p.sim.eye_height() - c.eye) * ease(if p.sim.eye_height() < c.eye { 20.0 } else { 13.0 });

    // Steps and vaults move the feet abruptly; let the view catch up.
    let jump = feet.y - c.last_y;
    let scripted = matches!(p.sim.state, MoveState::Vault | MoveState::Mantle | MoveState::Dropdown) || p.sim.grounded;
    if scripted && jump > 0.02 && jump < 1.2 {
        c.lag -= jump * 0.75;
    }
    c.last_y = feet.y;
    c.lag = c.lag.clamp(-1.0, 0.0) * (1.0 - ease(12.0));

    // Over an obstacle: a dip onto the hands that comes up with the hop, or a quick lean
    // toward the planted palm.
    let mut tip = 0.0;
    if let Some((style, a)) = p.sim.vault_pose() {
        let swell = |len: f32| (a / len).clamp(0.0, 1.0);
        match style {
            VaultMode::Monkey => c.dip_v -= (swell(0.11) * PI).sin() * 26.0 * dt * shake.min(1.0),
            VaultMode::Speed => tip = (swell(0.36) * PI).sin() * 0.115 * lean_k,
        }
    }

    // Spring for landings.
    c.dip_v += (-c.dip * 190.0 - c.dip_v * 19.0) * dt;
    c.dip = (c.dip + c.dip_v * dt).clamp(-0.55, 0.3);
    c.kick *= 1.0 - ease(7.0);

    let speed = p.sim.speed();
    let running = p.sim.grounded && p.sim.state == MoveState::Run;
    let wall = p.sim.state.is_wallrun();
    if running || wall {
        c.bob += dt * (4.4 + speed * 0.62);
    }
    let amp = if running { (speed / 11.0).min(1.2) } else if wall { 0.8 } else { 0.0 } * bob_k;
    let bob = Vec2::new(c.bob.cos() * 0.022, (c.bob * 2.0).sin() * 0.030) * amp;

    // Lean: away from walls, a little into strafes, never under the glider / Reborn Aero-Wing.
    let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
    let lean = if p.sim.is_reborn() && p.sim.state == MoveState::Glide { 0.0 } else { view_lean(p.sim.state, p.sim.vel.dot(right)) };
    // The view does not spin with the body off a wall, but it feels it.
    let spin = p.sim.spin();
    let whip = (spin.abs() / TAU * PI).sin() * spin.signum() * 0.20;
    c.roll += (lean.to_radians() * lean_k + whip * lean_k - c.roll) * ease(if wall { 11.0 } else if spin != 0.0 { 20.0 } else { 8.0 });
    let roll = c.roll + tip;

    // Rolling tips the view forward and back instead of spinning it.
    let tuck = if p.sim.state == MoveState::Roll {
        let k = (p.sim.state_t / 0.42).min(1.0);
        -(k * std::f32::consts::PI).sin() * 0.42 * shake.min(1.0)
    } else {
        0.0
    };
    c.sway *= 1.0 - ease(10.0);

    let look = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch + tuck + c.dip * 0.10 * shake + c.kick * shake, roll);
    let eye = feet + Vec3::Y * (c.eye + c.lag + c.dip * 0.62 + bob.y) + right * bob.x;
    *tf = Transform::from_translation(eye).with_rotation(look);
    if outside {
        // Over the right shoulder, as far back as there is room for.
        let look = Quat::from_euler(EulerRot::YXZ, p.yaw + args.orbit, p.pitch, c.roll * 0.4);
        let pivot = feet + Vec3::Y * (1.15 + c.eye * 0.28 + c.lag);
        let way = look * Vec3::new(0.16, 0.10, 1.0).normalize();
        let want = args.close.unwrap_or(3.5 + (p.sim.vel.length() * 0.035).min(1.2));
        let room = world.cast_ray(pivot, way, want + 0.35).map_or(want, |h| (h.dist - 0.35).max(0.4));
        // In at once when something is in the way, out again gently.
        c.back = if room < c.back { room } else { c.back + (room - c.back) * ease(6.0) };
        *tf = Transform::from_translation(pivot + way * c.back).with_rotation(look);
        p.pivot = pivot;
    } else if let Some(target) = p.spectate {
        // Smooth follow-spectator orbit around a surviving runner after elimination.
        let look = Quat::from_euler(EulerRot::YXZ, p.yaw + args.orbit, p.pitch.clamp(-1.1, 0.35), 0.0);
        let pivot = target + Vec3::Y * 1.6;
        let way = look * Vec3::new(0.0, 0.22, 1.0).normalize();
        let dist = 6.8;
        let room = world.cast_ray(pivot, way, dist + 0.4).map_or(dist, |h| (h.dist - 0.4).max(1.2));
        *tf = Transform::from_translation(pivot + way * room).with_rotation(look);
        p.pivot = pivot;
    } else {
        c.back = 0.4;
    }

    // Field of view opens up with speed and flow.
    let v = p.sim.vel.length();
    let boost = ((v - 8.0) / 14.0).clamp(0.0, 1.0);
    let k = (boost * boost * (3.0 - 2.0 * boost) + p.sim.flow.tier as f32 * 0.03).min(1.0);
    let punch = c.punch * 7.0 * shake.min(1.0);
    c.punch *= 1.0 - ease(5.0);
    let want = settings.view.fov + (settings.view.fov_max - settings.view.fov) * k + punch;
    if c.fov == 0.0 {
        c.fov = want;
    }
    c.fov += (want - c.fov) * ease(if want > c.fov { 11.0 } else { 4.0 });
    let zoom = if p.sim.scoped { c.scope.max(2.0) } else { 1.0 };
    c.zoom = c.zoom.max(1.0);
    c.zoom += (zoom - c.zoom) * ease(16.0);
    if let Projection::Perspective(pp) = &mut *proj {
        pp.fov = 2.0 * ((vertical_fov(c.fov, pp.aspect_ratio) * 0.5).tan() / c.zoom).atan();
    }

    let front = p.yaw + PI;
    if let Some(s) = &mut p.showroom
        && let Projection::Perspective(pp) = &mut *proj
    {
        const FOV: f32 = 0.52;
        let (mut round, high, far) = Stage::goal(s.slot, s.age);
        let chest = feet + Vec3::Y * 1.1;
        // From wherever around there nothing stands in between.
        let free = |a: f32| world.cast_ray(chest, Quat::from_rotation_y(front + a) * Vec3::Z, far + 0.3).is_none();
        round += [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.3, -2.3].into_iter().find(|d| free(round + d)).unwrap_or(0.0);
        if s.age == 0.0 {
            (s.round, s.high, s.far) = (round, high, far + 0.6);
        }
        s.age += dt;
        let k = 1.0 - (-5.0 * dt).exp();
        s.round += ((round - s.round + PI).rem_euclid(TAU) - PI) * k;
        (s.high, s.far) = (s.high + (high - s.high) * k, s.far + (far - s.far) * k);
        pp.fov = FOV;
        // Right of the glass, and a little above the card with the details.
        let half = (FOV * 0.5).tan() * s.far;
        let look = Quat::from_euler(EulerRot::YXZ, front + s.round, -0.05, 0.0);
        let at = feet + Vec3::Y * (s.high - half * 0.16) + look * Vec3::new(-0.67 * half * pp.aspect_ratio, 0.0, 0.0);
        let way = look * Vec3::Z;
        let room = world.cast_ray(chest, (at + way * s.far - chest).normalize(), s.far + 0.3).map_or(s.far, |h| (h.dist - 0.3).max(1.0));
        *tf = Transform::from_translation(at + way * room.min(s.far)).with_rotation(look);
    }
}

/// Seconds a smooth quickturn takes.
const QUICKTURN: f32 = 0.020;

/// Settings use horizontal FOV at 16:9, as players expect.
fn vertical_fov(horizontal: f32, _aspect: f32) -> f32 {
    2.0 * ((horizontal.to_radians() * 0.5).tan() * 9.0 / 16.0).atan()
}

pub fn clear_events(mut player: ResMut<Player>) {
    player.events.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;
    use shared::city::District;

    /// Keyboard and mouse in, movement out, through the systems the game runs.
    #[test]
    fn keys_drive_the_player() {
        let mut g = Game::playing();
        let start = g.player().sim.pos;
        let yaw = g.app.world().resource::<CityRes>().city.spawn(District::Starter).yaw;
        g.press(KeyCode::KeyW);
        g.frames(50);
        let p = g.player();
        let ahead = (p.sim.pos - start).dot(look_flat(yaw));
        assert!(ahead > 1.5 && p.sim.speed() > 7.0, "W moved {ahead} m, now {} m/s", p.sim.speed());

        // Down and up again between two frames still jumps.
        g.quick_tap(KeyCode::Space);
        g.frames(2);
        assert!(g.player().sim.vel.y > 4.0, "tap was lost: {}", g.player().sim.vel);

        // Mouse right turns right.
        let yaw = g.player().yaw;
        g.look(Vec2::new(40.0, 0.0));
        let turned = shared::interp::lerp_angle(yaw, g.player().yaw, 1.0) - yaw;
        assert!(turned < -0.01, "{turned}");

        // The downshift setting reaches the controller on the next tick, and the
        // telemetry key flips its setting.
        assert_eq!((g.player().sim.downshift_mode, g.player().sim.downshift_boots), (DownshiftMode::Legacy, false));
        let mut s = g.app.world_mut().resource_mut::<Settings>();
        (s.gameplay.downshift_mode, s.gameplay.downshift_requires_boots) = (DownshiftMode::New, true);
        g.tap(KeyCode::NumpadAdd);
        assert_eq!((g.player().sim.downshift_mode, g.player().sim.downshift_boots), (DownshiftMode::New, true));
        assert!(g.settings().gameplay.telemetry);
    }

    /// Every action's own key does its own job, straight from the hardware event.
    #[test]
    fn each_default_key_reaches_the_controller() {
        let states = |key: KeyCode, run: bool| {
            let mut g = Game::playing();
            if run {
                g.press(KeyCode::KeyW);
                g.frames(60);
            }
            g.press(key);
            g.frames(8);
            g.player().sim.state
        };
        assert_eq!(states(KeyCode::ShiftLeft, true), MoveState::Slide);
        assert_eq!(states(KeyCode::ControlLeft, true), MoveState::Crouch);
        assert_eq!(states(KeyCode::ControlLeft, false), MoveState::Crouch);
        assert_eq!(states(KeyCode::ShiftLeft, false), MoveState::Idle);
        // The wheel button and Space together are a high jump; Q turns round.
        let mut g = Game::playing();
        g.press_mouse(MouseButton::Middle);
        g.frames(2);
        g.tap(KeyCode::Space);
        assert!(g.player().sim.vel.y > 8.0, "{}", g.player().sim.vel);
        // Off a jump, the wheel button and then Control slams down.
        let mut g = Game::playing();
        g.tap(KeyCode::Space);
        g.frames(4);
        g.press_mouse(MouseButton::Middle);
        g.press(KeyCode::ControlLeft);
        assert_eq!(g.player().sim.state, MoveState::Downshift, "{}", g.player().sim.vel);
        assert!(g.player().sim.vel.y < -20.0);
        let mut g = Game::playing();
        let yaw = g.player().yaw;
        g.tap(KeyCode::KeyQ);
        assert!((shared::interp::lerp_angle(yaw, g.player().yaw, 1.0) - yaw).abs() > 3.0);
    }

    /// Instant, or a sweep that is over in twenty milliseconds: right round either way.
    #[test]
    fn a_quickturn_is_a_snap() {
        for smooth in [false, true] {
            let mut g = Game::playing();
            g.app.world_mut().resource_mut::<Settings>().controls.smooth_quickturn = smooth;
            let yaw = g.player().yaw;
            g.press(KeyCode::KeyQ);
            // The harness runs at sixty frames a second: two are more than twenty
            // milliseconds, one is not quite.
            g.frames(2);
            let turned = (g.player().yaw - yaw).rem_euclid(TAU);
            assert!((turned - PI).abs() < 0.01, "smooth {smooth}: turned {turned}");
        }
        assert_eq!(QUICKTURN, 0.020);
    }

    /// The two leg keys, the scope and its wheel, through the real input.
    #[test]
    fn both_legs_have_a_key_and_the_wheel_zooms_the_scope() {
        use shared::loadout::{HipGear, LegGear};
        let mut g = Game::playing();
        {
            let mut p = g.app.world_mut().resource_mut::<Profile>();
            p.data.sandbox = true;
            (p.data.loadout.leg, p.data.loadout.hip) = (LegGear::Scope, HipGear::CyberLeg);
        }
        g.frames(2);
        let wide = g.fov();
        g.tap(KeyCode::KeyV);
        assert!(g.player().sim.scoped);
        g.frames(40);
        let near = g.fov();
        assert!(near < wide * 0.65, "{wide} -> {near}");
        g.scroll(3.0);
        g.frames(40);
        assert!(g.fov() < near * 0.75, "the wheel does nothing: {near} -> {}", g.fov());
        // From behind the runner it still looks out of the runner's own eyes.
        g.tap(KeyCode::F5);
        g.frames(2);
        let head = |g: &Game| g.player().sim.pos + Vec3::Y * EYE_STAND;
        assert!(g.camera().translation.distance(head(&g)) < 0.4);
        g.tap(KeyCode::KeyV);
        g.frames(60);
        assert!(g.camera().translation.distance(head(&g)) > 2.0);
        g.tap(KeyCode::KeyX);
        assert!(g.player().sim.vel.y > 18.0, "no kick: {}", g.player().sim.vel);
    }

    /// Through the real camera, in both views: a hard turn under the glider must not
    /// tip the picture by even a tenth of a degree.
    #[test]
    fn neither_glider_nor_suit_ever_tilts_the_view() {
        use shared::loadout::BackGear;
        for (third, back) in [(false, BackGear::Glider), (true, BackGear::Glider), (false, BackGear::Wingsuit), (true, BackGear::Wingsuit)] {
            let mut g = Game::playing();
            g.app.world_mut().resource_mut::<Settings>().visuals.third_person = third;
            let mut p = g.app.world_mut().resource_mut::<Player>();
            p.sim.pos.y += 90.0;
            p.sim.vel = look_flat(p.yaw) * 20.0;
            p.sim.state = MoveState::Air;
            p.sim.grounded = false;
            g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
            g.app.world_mut().resource_mut::<Profile>().data.loadout.back = back;
            g.frames(12);
            g.tap(KeyCode::KeyR);
            let state = if back == BackGear::Glider { MoveState::Glide } else { MoveState::Wingsuit };
            assert_eq!(g.player().sim.state, state);
            g.press(KeyCode::KeyD);
            let mut side = 0f32;
            for k in 0..90 {
                g.look(Vec2::new(if k < 45 { 60.0 } else { -60.0 }, 0.0));
                let (yaw, vel) = (g.player().yaw, g.player().sim.vel);
                side = side.max(vel.dot(Vec3::new(yaw.cos(), 0.0, -yaw.sin())).abs());
                if k > 5 {
                    let tilt = g.camera().right().y.asin().to_degrees();
                    assert!(tilt.abs() < 0.1, "{back:?} tilted by {tilt} degrees in frame {k}, third person {third}");
                }
            }
            assert!(side > 4.0 && g.player().sim.state == state, "{side} {:?}", g.player().sim.state);
        }
    }

    /// What the telemetry says of the glove, through everything that used to make it forget:
    /// a trial begun by brushing its first ring, another cancelled, falls, the sandbox, other
    /// gloves, a profile read again.
    #[test]
    fn the_glove_on_the_display_is_the_glove_on_the_hand() {
        use crate::contest::{Now, Stage};
        use bevy::ecs::system::SystemState;
        use shared::loadout::Glove;
        use shared::progress::Progress;
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Settings>().gameplay.telemetry = true;
        let mut p = Progress::default();
        while p.level() < 12 {
            p.earn(200);
        }
        g.app.world_mut().resource_mut::<Profile>().data = p;
        let said = |g: &mut Game, why: &str| {
            g.frames(3);
            let profile = &g.app.world().resource::<Profile>().data;
            let (level, glove) = (profile.gear_level(), g.player().loadout.glove);
            let want = Loadout { glove, ..default() }.perks(level);
            let sim = g.player().sim.powers();
            assert_eq!((sim.climb, sim.wallrun), (want.climb, want.wallrun), "{why}: {glove:?} at level {level}");
            let words = format!("{:.0}% / {:.0}%", want.climb * 100.0, want.wallrun * 100.0);
            assert!(g.sees(&words), "{why}: no \"{words}\" for {glove:?}, level {level}");
            words
        };
        let wear = |g: &mut Game, glove: Glove, sandbox: bool| {
            let mut p = g.app.world_mut().resource_mut::<Profile>();
            (p.data.loadout.glove, p.data.sandbox) = (glove, sandbox);
        };
        let start = |g: &mut Game, now: Now| {
            let mut state = SystemState::<Stage>::new(g.app.world_mut());
            state.get_mut(g.app.world_mut()).expect("the stage").table().start(now);
        };
        for round in 0..2 {
            for (glove, sandbox) in [(Glove::Adaptive, true), (Glove::Celestial, true), (Glove::Adaptive, false), (Glove::Radiant, true), (Glove::Adaptive, true)] {
                wear(&mut g, glove, sandbox);
                let before = said(&mut g, "put on");
                assert_ne!(before, "100% / 100%", "{glove:?}");
                // The very thing on the picture: into the first ring of a trial, with gear on.
                let gate = g.app.world().resource::<CityRes>().city.courses[round].gates.clone();
                g.app.world_mut().resource_mut::<Player>().teleport(gate[0] + Vec3::Y * 0.05, 0.0);
                g.frames(10);
                g.app.world_mut().resource_mut::<Player>().sim.pos += (gate[1] - gate[0]).normalize() * 6.0;
                g.frames(4);
                assert!(g.app.world().resource::<crate::trials::Trials>().active.is_some(), "no trial began");
                assert_eq!(said(&mut g, "in a trial"), before);
                g.app.world_mut().resource_mut::<Player>().sim.strike(500.0);
                g.frames(90);
                assert_eq!(said(&mut g, "after a fall in it"), before);
                for now in [Now::Trial(1, true), Now::Trial(2, false), Now::Mission(0), Now::Lesson(0, 0), Now::Free] {
                    start(&mut g, now);
                    assert_eq!(said(&mut g, &format!("{now:?}")), before);
                }
                // Read back from what is saved.
                let text = toml::to_string_pretty(&g.app.world().resource::<Profile>().data).unwrap();
                g.app.world_mut().resource_mut::<Profile>().data = toml::from_str(&text).unwrap();
                assert_eq!(said(&mut g, "after reading the file"), before);
            }
        }
        wear(&mut g, Glove::Adaptive, true);
        assert_eq!(said(&mut g, "at last"), "309% / 178%");
    }

    /// Both new switches of the gameplay page do what they say while playing.
    #[test]
    fn the_downslam_and_the_clutter_follow_their_switches() {
        let mut g = Game::playing();
        assert!(g.player().sim.allow_downslam && !g.app.world().resource::<CityRes>().world.clutter_cleared());
        let mut s = g.app.world_mut().resource_mut::<Settings>();
        (s.gameplay.allow_downslam, s.gameplay.disable_props) = (false, true);
        g.frames(2);
        assert!(!g.player().sim.allow_downslam && g.app.world().resource::<CityRes>().world.clutter_cleared());
        g.app.world_mut().resource_mut::<Settings>().gameplay.disable_props = false;
        g.frames(2);
        assert!(!g.app.world().resource::<CityRes>().world.clutter_cleared());
    }

    #[test]
    fn f5_steps_behind_the_runner_and_back() {
        let mut g = Game::playing();
        let head = |g: &Game| g.player().sim.pos + Vec3::Y * EYE_STAND;
        let off = |g: &mut Game| g.camera().translation - head(g);
        assert!(off(&mut g).length() < 0.4);
        g.tap(KeyCode::F5);
        g.frames(60);
        assert!(g.settings().visuals.third_person);
        let d = off(&mut g);
        assert!((2.0..5.0).contains(&d.length()) && d.dot(look_flat(g.player().yaw)) < -1.8, "camera at {d}");
        g.tap(KeyCode::F5);
        g.frames(2);
        assert!(off(&mut g).length() < 0.4);
    }

    #[test]
    fn the_charge_bar_shows_the_window_and_the_wait() {
        let mut g = Game::playing();
        assert!(!g.sees("CHARGE"), "nothing to say yet");
        g.press_mouse(MouseButton::Middle);
        g.frames(2);
        assert!(g.sees("CHARGED"));
        g.frames(40);
        assert!(!g.sees("CHARGED") && !g.sees("READY"), "the wait shows its seconds instead");
        assert!(g.sees("CHARGE  [MMB]"));
        g.frames(110);
        assert!(!g.sees("CHARGE"), "back at one, and gone");
    }

    #[test]
    fn the_vault_key_switches_modes_on_the_hud() {
        let mut g = Game::playing();
        assert!(g.sees("VAULT: MONKEY") && !g.sees("VAULT: SPEED"));
        for (key, mode, words) in [(KeyCode::KeyG, VaultMode::Speed, "VAULT: SPEED"), (KeyCode::KeyJ, VaultMode::Monkey, "VAULT: MONKEY")] {
            g.tap(key);
            assert_eq!(g.player().sim.vault_mode, mode);
            // In the corner for good, and in the middle for a moment.
            let shown = |g: &mut Game| g.texts().iter().filter(|t| t.1.contains(words)).count();
            assert_eq!(shown(&mut g), 2, "{words}");
            g.frames(150);
            assert_eq!(shown(&mut g), 1, "{words}");
        }
        // Wherever the key is moved to, the HUD names it.
        g.app.world_mut().resource_mut::<Settings>().binds.set(Action::VaultSwap, 0, crate::binds::Bind::Mouse(MouseButton::Forward));
        g.tap_mouse(MouseButton::Forward);
        assert!(g.player().sim.vault_mode == VaultMode::Speed && g.sees("[M5]"));
        // On automatic there is nothing to switch.
        g.app.world_mut().resource_mut::<Settings>().gameplay.vault_control = VaultControl::Auto;
        g.frames(2);
        assert!(g.sees("VAULT: BY PRESS"));
        g.tap_mouse(MouseButton::Forward);
        assert_eq!(g.player().sim.vault_mode, VaultMode::Speed);
        assert!(g.sees("Tab  Gear & Gloves"));
    }
}
