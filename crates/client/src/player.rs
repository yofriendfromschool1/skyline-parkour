//! Local player: input, the 120 Hz controller, and the first-person camera.

use crate::args::{Args, Settings};
use crate::city_view::CityRes;
use crate::collision::AvianWorld;
use bevy::camera::Hdr;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::pbr::ContactShadows;
use bevy::prelude::*;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use shared::bot::Bot;
use shared::movement::*;
use shared::protocol::PlayerState;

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
    pub gear: Gear,
    // Input latched between fixed ticks so quick taps are never missed.
    jump_tap: bool,
    crouch_tap: bool,
    gear_tap: bool,
    pub cam: CameraFeel,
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
            gear: Gear::None,
            jump_tap: false,
            crouch_tap: false,
            gear_tap: false,
            cam: CameraFeel::default(),
        }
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

    /// Feet position blended between ticks.
    pub fn smooth_pos(&self, alpha: f32) -> Vec3 {
        self.prev.lerp(self.sim.pos, alpha)
    }

    pub fn net_state(&self) -> PlayerState {
        PlayerState {
            pos: self.sim.pos,
            vel: self.sim.vel,
            yaw: self.sim.yaw,
            pitch: self.sim.pitch,
            state: self.sim.state,
            tier: self.sim.flow.tier,
            warp: self.warp,
            hook: self.sim.hook.map(|h| h.anchor),
        }
    }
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
    sway: Vec2,
}

pub fn spawn_camera(mut commands: Commands, settings: Res<Settings>) {
    commands.spawn((
        MainCamera,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: settings.fov.to_radians() * 0.7,
            near: 0.04,
            far: 4000.0,
            ..default()
        }),
        Hdr,
        Tonemapping::AcesFitted,
        ColorGrading {
            global: ColorGradingGlobal { post_saturation: 1.12, ..default() },
            shadows: ColorGradingSection { contrast: 1.04, ..default() },
            midtones: ColorGradingSection { contrast: 1.04, ..default() },
            highlights: ColorGradingSection::default(),
        },
        Msaa::Sample4,
        ContactShadows { linear_steps: 12, thickness: 0.25, length: 0.55 },
        Transform::from_xyz(0.0, 60.0, 0.0),
    ));
}

/// Mouse look and tap latching: once per rendered frame.
pub fn look(
    mut player: ResMut<Player>,
    motion: Res<AccumulatedMouseMotion>,
    settings: Res<Settings>,
    focus: Res<Focus>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if !focus.game {
        return;
    }
    if player.bot.is_none() {
        let k = settings.sensitivity * 0.01f32.to_radians();
        player.yaw = (player.yaw - motion.delta.x * k).rem_euclid(std::f32::consts::TAU);
        player.pitch = (player.pitch - motion.delta.y * k).clamp(-1.54, 1.54);
        player.cam.sway += motion.delta * 0.0006;
    }
    player.jump_tap |= keys.just_pressed(KeyCode::Space);
    player.crouch_tap |= keys.any_just_pressed([KeyCode::ControlLeft, KeyCode::KeyC]);
    player.gear_tap |= keys.just_pressed(KeyCode::KeyE) || mouse.just_pressed(MouseButton::Right);
    for (k, g) in [(KeyCode::Digit1, Gear::None), (KeyCode::Digit2, Gear::Hook), (KeyCode::Digit3, Gear::MagGlove)] {
        if keys.just_pressed(k) {
            player.gear = g;
        }
    }
}

/// One controller step at 120 Hz.
pub fn simulate(
    mut player: ResMut<Player>,
    world: AvianWorld,
    city: Res<CityRes>,
    focus: Res<Focus>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut settle: Local<u32>,
) {
    // Give the collider trees a moment after a city swap.
    if city.is_changed() {
        *settle = 30;
    }
    if *settle > 0 {
        *settle -= 1;
        return;
    }
    let p = &mut *player;
    let held = |k: &[KeyCode]| focus.game && keys.any_pressed(k.iter().copied());
    let axis = |a: &[KeyCode], b: &[KeyCode]| held(a) as i32 as f32 - held(b) as i32 as f32;
    let mut input = MoveInput {
        wish: Vec2::new(
            axis(&[KeyCode::KeyD, KeyCode::ArrowRight], &[KeyCode::KeyA, KeyCode::ArrowLeft]),
            axis(&[KeyCode::KeyW, KeyCode::ArrowUp], &[KeyCode::KeyS, KeyCode::ArrowDown]),
        ),
        yaw: p.yaw,
        pitch: p.pitch,
        jump: held(&[KeyCode::Space]) || p.jump_tap,
        crouch: held(&[KeyCode::ControlLeft, KeyCode::KeyC]) || p.crouch_tap,
        walk: held(&[KeyCode::ShiftLeft]),
        gear: held(&[KeyCode::KeyE]) || (focus.game && mouse.pressed(MouseButton::Right)) || p.gear_tap,
    };
    p.jump_tap = false;
    p.crouch_tap = false;
    p.gear_tap = false;
    p.sim.gear = p.gear;

    if let Some(bot) = &mut p.bot {
        if bot.done() {
            p.bot = None;
        } else {
            input = bot.think(&p.sim, &world, shared::SIM_DT);
            // Turn the view smoothly even though the bot snaps its heading.
            let want = input.yaw;
            p.yaw = shared::interp::lerp_angle(p.yaw, want, 0.07);
            p.pitch += (-0.06 - p.pitch) * 0.03;
        }
    }
    p.prev = p.sim.pos;
    p.sim.step(&input, &world, &city.city.features, &p.tune, shared::SIM_DT);
    if p.sim.events.contains(&MoveEvent::Respawned) {
        p.prev = p.sim.pos;
        p.yaw = p.sim.safe_yaw;
        p.pitch = 0.0;
        p.warp = p.warp.wrapping_add(1);
    }
    let mut ev = std::mem::take(&mut p.sim.events);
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
    session: Res<crate::session::Session>,
) {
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
            p.fov = vertical_fov(settings.fov, p.aspect_ratio);
        }
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let p = &mut *player;
    let feet = p.smooth_pos(fixed.overstep_fraction());
    let shake = settings.shake;
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    for e in &p.events {
        match e {
            MoveEvent::Land { impact } => p.cam.dip_v -= (impact * 0.11).min(3.4),
            MoveEvent::HardLanding { damage } => {
                p.cam.dip_v -= 4.5;
                p.cam.kick += (damage * 0.003).min(0.2);
            }
            MoveEvent::MatLanding => p.cam.dip_v -= 3.0,
            MoveEvent::Trick(Trick::LongJump | Trick::Springboard | Trick::DashVault | Trick::Wcb | Trick::DoubleWcb) => {
                p.cam.dip_v += 1.1;
            }
            MoveEvent::Trick(Trick::WallKick) => p.cam.dip_v += 0.7,
            _ => {}
        }
    }
    let c = &mut p.cam;
    c.eye += (p.sim.eye_height() - c.eye) * ease(if p.sim.eye_height() < c.eye { 20.0 } else { 13.0 });

    // Steps and vaults move the feet abruptly; let the view catch up.
    let jump = feet.y - c.last_y;
    let scripted = matches!(p.sim.state, MoveState::Vault | MoveState::Mantle) || p.sim.grounded;
    if scripted && jump > 0.02 && jump < 1.2 {
        c.lag -= jump * 0.75;
    }
    c.last_y = feet.y;
    c.lag = c.lag.clamp(-1.0, 0.0) * (1.0 - ease(12.0));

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
    let amp = if running { (speed / 11.0).min(1.2) } else if wall { 0.8 } else { 0.0 } * shake;
    let bob = Vec2::new(c.bob.cos() * 0.022, (c.bob * 2.0).sin() * 0.030) * amp;

    // Lean: twelve degrees away from a wall, a little into strafes and slides.
    let right = Vec3::new(p.yaw.cos(), 0.0, -p.yaw.sin());
    let lean = match p.sim.state {
        MoveState::WallrunL => -12.0,
        MoveState::WallrunR => 12.0,
        MoveState::Slide => 2.5,
        MoveState::Swing | MoveState::Zipline => -p.sim.vel.dot(right) * 0.5,
        _ => -p.sim.vel.dot(right) * 0.22,
    };
    c.roll += (lean.to_radians() - c.roll) * ease(if wall { 11.0 } else { 8.0 });

    // Rolling tips the view forward and back instead of spinning it.
    let tuck = if p.sim.state == MoveState::Roll {
        let k = (p.sim.state_t / 0.42).min(1.0);
        -(k * std::f32::consts::PI).sin() * 0.42 * shake.min(1.0)
    } else {
        0.0
    };
    c.sway *= 1.0 - ease(10.0);

    let look = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch + tuck + c.dip * 0.10 * shake + c.kick * shake, c.roll);
    let eye = feet + Vec3::Y * (c.eye + c.lag + c.dip * 0.62 + bob.y) + right * bob.x;
    *tf = Transform::from_translation(eye).with_rotation(look);

    // Field of view opens up with speed and flow.
    let v = p.sim.vel.length();
    let boost = ((v - 8.0) / 14.0).clamp(0.0, 1.0);
    let want = settings.fov + (boost * boost * (3.0 - 2.0 * boost) * 17.0 + p.sim.flow.tier as f32 * 0.6) * shake.min(1.0);
    if c.fov == 0.0 {
        c.fov = want;
    }
    c.fov += (want - c.fov) * ease(if want > c.fov { 8.0 } else { 4.0 });
    if let Projection::Perspective(pp) = &mut *proj {
        pp.fov = vertical_fov(c.fov, pp.aspect_ratio);
    }
}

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
    use avian3d::prelude::*;
    use shared::city::{City, District};

    /// Keyboard in, movement out, through the same systems the game runs.
    #[test]
    fn keys_drive_the_player() {
        let city = City::generate(shared::DEFAULT_SEED);
        let spawn = city.spawn(District::Starter);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), bevy::mesh::MeshPlugin, PhysicsPlugins::default()));
        // Just the roof underfoot: enough world for this.
        for s in city.solids.iter().filter(|s| s.collides() && s.center.distance(spawn.pos) < 60.0) {
            app.world_mut().spawn((
                RigidBody::Static,
                Collider::cuboid(s.half.x * 2.0, s.half.y * 2.0, s.half.z * 2.0),
                Transform::from_translation(s.center).with_rotation(s.rot),
            ));
        }
        app.insert_resource(CityRes { city })
            .insert_resource(Player::new(spawn.pos, spawn.yaw))
            .insert_resource(Settings::default())
            .insert_resource(Focus { game: true })
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, (look, simulate).chain());
        app.finish();
        app.cleanup();
        for _ in 0..40 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let start = app.world().resource::<Player>().sim.pos;
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyW);
        for _ in 0..50 {
            app.update();
        }
        let p = app.world().resource::<Player>();
        let ahead = (p.sim.pos - start).dot(look_flat(spawn.yaw));
        assert!(ahead > 1.5 && p.sim.speed() > 7.0, "W moved {ahead} m, now {} m/s", p.sim.speed());

        // A tap that is already released again when the tick runs still jumps.
        {
            let mut p = app.world_mut().resource_mut::<Player>();
            p.jump_tap = true;
            p.events.clear();
        }
        app.update();
        let p = app.world().resource::<Player>();
        assert!(p.events.contains(&MoveEvent::Jump) || p.sim.vel.y > 4.0, "tap was lost: {:?}", p.events);

        // Mouse right turns right.
        let yaw = p.yaw;
        app.world_mut().resource_mut::<AccumulatedMouseMotion>().delta = Vec2::new(40.0, 0.0);
        app.update();
        let turned = shared::interp::lerp_angle(yaw, app.world().resource::<Player>().yaw, 1.0) - yaw;
        assert!(turned < -0.01, "{turned}");
    }
}
