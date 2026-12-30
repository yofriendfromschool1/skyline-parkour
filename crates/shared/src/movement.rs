//! First-person kinematic parkour controller.
//!
//! A pure state machine: `step` takes last state + input + a [`CollisionWorld`]
//! and advances exactly one [`crate::SIM_DT`]. No engine types, no randomness,
//! no wall-clock time, so the same inputs always give the same run.

mod blades;
mod cars;
mod drops;
mod gear;
mod kit;
mod harm;
mod legs;
mod lines;
mod reborn;
mod ropes;
mod stride;
mod truss;
mod vaults;
mod walls;
pub use blades::Deck;
pub use drops::{DownshiftMode, FallRisk};
pub use gear::{Senses, mag_spin};
pub use harm::{RollGrade, RollTime};
pub use kit::SPRING_RADIUS;
pub use legs::{Can, GLASS_SHATTER_SPEED, RUSH, STATIONS};
pub use lines::POLE;
pub use reborn::{AfterboostGrade, AfterboostHud, AfterboostSource, AfterboostState, REBORN_PERKS, REBORN_SURGE_CD, REBORN_SURGE_DUR, SHIFT_DASH_CD};
pub use ropes::{Rope, RopeKind};
pub use truss::TRUSS_CATCH_WINDOW;
pub use vaults::{VAULT_POSE, VaultControl, VaultMode};
pub use walls::{Boost, BoostGrade, Dash, Denied, boost_height, dash_fade, kick};

use crate::loadout::{BackGear, HipGear, LeftGear, LegGear, Loadout, Perks};
pub use crate::tricks::{Flow, Grade, MAX_TIER, Trick};
use crate::world::{Capsule, CollisionWorld, Door, DoorKind, Features, Hit, Zipline};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveState {
    #[default]
    Idle,
    Run,
    Air,
    /// Legs tucked in midair.
    Coil,
    /// Going over an edge and down the wall below it, under control.
    Dropdown,
    Crouch,
    Slide,
    Roll,
    Vault,
    Mantle,
    WallrunL,
    WallrunR,
    WallClimb,
    Zipline,
    /// Pulled along by the winch.
    Swing,
    /// Holding still on a wall by rail or clamp.
    MagHang,
    /// Coming down a wall under control.
    WallSlide,
    Glide,
    Stagger,
    Dead,
    /// The first moments of a climb boost, arms thrown up.
    Boost,
    /// Slamming down, feet first.
    Downshift,
    /// Flying flat out in the suit.
    Wingsuit,
    /// Falling for so long that the body lies on the air.
    Skydive,
    /// Swinging on a rope from an anchor spot.
    Tether,
    /// Hanging from an axe in a wall, or on the way up to it.
    AxeHang,
    /// On the board.
    Skate,
    /// Inside something solid, on the way through.
    Phase,
    /// Head first and down on purpose, for as long as Crouch is held.
    Dive,
    /// Swinging forward on a horizontal Reborn Swing Bar.
    SwingBar,
    /// Climbing an industrial steel lattice Truss or vertical pipe.
    Truss,
    /// Hanging and shimmying along a roof edge or balcony in Reborn mode.
    LedgeHang,
    /// Midair athletic Dropkick (smashes glass/doors & extends Reborn Tag lunge).
    Dropkick,
}

impl MoveState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Run => "RUN",
            Self::Air => "AIR",
            Self::Coil => "COIL",
            Self::Dropdown => "DROPDOWN",
            Self::Crouch => "CROUCH",
            Self::Slide => "SLIDE",
            Self::Roll => "ROLL",
            Self::Vault => "VAULT",
            Self::Mantle => "LEDGE",
            Self::WallrunL => "WALLRUN L",
            Self::WallrunR => "WALLRUN R",
            Self::WallClimb => "WALL CLIMB",
            Self::Zipline => "ZIPLINE",
            Self::Swing => "GRAPPLE",
            Self::MagHang => "WALL HANG",
            Self::WallSlide => "WALL SLIDE",
            Self::Glide => "GLIDE",
            Self::Stagger => "STAGGER",
            Self::Dead => "DOWN",
            Self::Boost => "BOOST",
            Self::Downshift => "DOWNSHIFT",
            Self::Wingsuit => "WINGSUIT",
            Self::Skydive => "SKYDIVE",
            Self::Tether => "SWING",
            Self::AxeHang => "ICE AXE",
            Self::Skate => "DECK",
            Self::Phase => "PHASE",
            Self::Dive => "DIVE",
            Self::SwingBar => "SWING BAR",
            Self::Truss => "TRUSS",
            Self::LedgeHang => "LEDGE HANG",
            Self::Dropkick => "DROPKICK",
        }
    }

    /// In the air with nothing but momentum: free to start any technique.
    pub fn is_air(self) -> bool {
        matches!(self, Self::Air | Self::Coil | Self::Boost | Self::Downshift | Self::Dropdown | Self::Skydive | Self::Dive | Self::Dropkick)
    }

    pub fn is_wallrun(self) -> bool {
        matches!(self, Self::WallrunL | Self::WallrunR)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveEvent {
    Trick(Trick),
    /// Charge was pressed and is ready to be used.
    Charged,
    Jump,
    /// A climb boost, with its timing.
    Boost(Boost),
    /// The vault key was pressed: what vaults are now.
    VaultMode(VaultMode),
    /// Asked for more than this airtime has left.
    Denied(Denied),
    /// A combo ended and its points are safe: score and number of moves.
    Banked { score: f32, chain: u32 },
    Step,
    Land { impact: f32 },
    HardLanding { damage: f32 },
    /// Run over by a car: where, and how fast it was.
    Struck { at: Vec3, vel: Vec3 },
    /// A roll out of a fall that hurts, and how well it was timed.
    Rolled(RollTime),
    MatLanding,
    Died,
    /// Head first and down.
    Dive,
    /// Into the water; it does not end well.
    Splash,
    Respawned,
    /// Electrical discharge at a wall.
    Spark(Vec3),
    /// Gear refused: nothing in reach, too fast, or not recharged.
    GearDenied,
    /// The stim went in; came out, and the wait it earned; or was left in too long.
    StimIn,
    StimOut(f32),
    Overdose,
    /// The clamp's climbing hold on wallruns was switched.
    Powergrip(bool),
    /// A punch of air, this way.
    Pulse(Vec3),
    /// Every wall charge back.
    Reset,
    /// Thrusters fired in midair.
    Jets,
    Blink { from: Vec3, to: Vec3 },
    SpringSet(Vec3),
    HookFired(Vec3),
    HookMissed,
    HookReleased,
    /// A rope caught an anchor spot, or an axe a wall.
    Roped(Vec3),
    AxeStuck(Vec3),
    /// All speed turned this way.
    Pierce(Vec3),
    /// A pole of the zipline pack: the first one, the finished cable, one taken back.
    LinePole(Vec3),
    LineSet(Vec3, Vec3),
    LineBack(Vec3),
    /// The sword: a fall turned into speed, a way through something, and the switch
    /// for doing that alone.
    Parry(Vec3),
    Through { from: Vec3, to: Vec3 },
    AutoPhase(bool),
    /// Onto the board or off it, and ready to land on it.
    Deck(bool),
    DeckArmed(bool),
    Uncapped(bool),
    Scope(bool),
    /// Station, or 0 for silence.
    Radio(u8),
    Drink,
    CanThrown { at: Vec3, vel: Vec3 },
    Upshift,
    /// Something was done to a door.
    Door { index: usize, act: DoorAct },
    /// High/lethal fall caught cleanly on a Metal Truss with timed Shift.
    TrussCatch,
    /// Reborn Mag-Grip / Rail Assist toggled on or off.
    RebornMagGrip(bool),
    /// Reborn Adrenaline Surge burst activated.
    RebornSurge,
    /// Impulse RPG concussive blast at world position.
    RocketBlast(Vec3),
    /// Lifted upward inside a Legacy rooftop updraft fan column.
    Updraft,
    /// Reborn Afterboost timing bar resolved (`good = true` awarded 1.15x speed).
    Afterboost { good: bool, speed: f32 },
    /// Safe landing inside a rooftop architectural swimming pool.
    PoolSplash(Vec3),
    /// Reborn Dropkick smashed glass/door or tagged a runner.
    DropkickHit(Vec3),
    /// Foundry interactive red lever pulled to open a blast door.
    LeverPulled { lever: usize, door: usize },
    /// Spring Hook launched or clutched.
    SpringHook,
}

/// Active concussive rocket projectile fired by the Impulse RPG (`BackGear::RocketLauncher`).
#[derive(Clone, Copy, Debug)]
pub struct Rocket {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
}

/// What can be done to a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DoorAct {
    Open,
    Shut,
    /// Off its hinges, or in pieces. It is back after a while.
    Smash,
}

/// Seconds until a smashed door or breakable glass pane is back.
pub const DOOR_BACK: f32 = 45.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct MoveInput {
    /// x = strafe right, y = forward; magnitude is clamped to 1.
    pub wish: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    /// Up: jump, climb, wallrun, vault.
    pub jump: bool,
    /// Down: roll, coil, slide, dropdown.
    pub down: bool,
    /// Crouch and crawl; after `charge` in the air, a downshift. Nothing else.
    pub crouch: bool,
    /// Primes a high or long jump, a wall jump or a downshift. Nothing else.
    pub charge: bool,
    /// Right mouse button (Reborn Powerslide / Sidestep modifier, kept independent of Legacy binds).
    pub rmb: bool,
    pub walk: bool,
    /// Switch between Monkey and Speed vaults.
    pub swap: bool,
    /// Left-arm gear.
    pub left: bool,
    /// Right-arm gear: the anchor hook.
    pub right: bool,
    /// Back gear.
    pub back: bool,
    /// Right-leg gear.
    pub leg: bool,
    /// Left-leg gear.
    pub hip: bool,
    /// Pulse: the view just flipped 180 degrees.
    pub quickturn: bool,
    /// Open or shut the door at hand.
    pub interact: bool,
}

/// Every number that shapes the feel. Metres, seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub gravity_up: f32,
    pub gravity_down: f32,
    pub terminal: f32,
    pub run_speed: f32,
    pub flow_speed: f32,
    pub walk_speed: f32,
    pub jump_vy: f32,
    pub coyote: f32,
    pub buffer: f32,
    /// In the air: how hard the keys push and brake (m/s each second), how fast speed
    /// turns toward them at a run (radians a second), and the most that strafing
    /// alone ever reaches.
    pub air_control: f32,
    pub air_strafe_turn: f32,
    pub air_speed: f32,
    pub long_min: f32,
    pub long_add: f32,
    pub long_vy: f32,
    pub long_vy_max: f32,
    /// In open air, speed above a run fades: by this share of itself each second, once
    /// nothing has pushed for `air_calm` seconds, and in full `air_calm` twice over later.
    pub air_drag: f32,
    pub air_calm: f32,
    /// On foot above running speed without sliding: how fast the surplus goes, as a
    /// share of itself each second and on top of that in m/s each second, and what a
    /// plain jump keeps of it. What it gives up goes up: take-off speed for each m/s
    /// above a run, and at most, which only the uncapper lifts.
    pub brake: f32,
    pub brake_least: f32,
    pub hop_keep: f32,
    pub hop_lift: f32,
    pub hop_lift_max: f32,
    pub climb_vy: f32,
    pub climb_time: f32,
    /// Climb boosts: height of a perfect one with bare hands, and how it is timed
    /// (seconds since the hands went on).
    pub wcb_height: f32,
    pub wcb_min: f32,
    pub wcb_crisp: f32,
    pub wcb_fail: f32,
    /// Push off the wall, and how fast strafing through one moves along it.
    pub wcb_out: f32,
    pub wcb_steer: f32,
    pub fail_height: f32,
    pub fail_out: f32,
    pub wallrun_time: f32,
    pub wallrun_gravity: f32,
    pub wallrun_min: f32,
    /// Speed a wallrun sinks at from the start. It never rises: that takes a clamp.
    pub wallrun_sink: f32,
    /// Shortest hold before a kick or dash registers.
    pub wallrun_hold: f32,
    /// Share of its speed a wallrun loses if held to the end.
    pub wallrun_bleed: f32,
    /// Speed off the wall that a kick or dash makes sure of. The rest goes where the
    /// view points.
    pub kick_out: f32,
    pub kick_vy: f32,
    pub slj_speed: f32,
    pub slj_vy: f32,
    /// Height a wall jump adds when no direction is held.
    pub slj_height: f32,
    /// Fastest fall it can still catch.
    pub slj_fall: f32,
    /// Take-off speed of a high jump.
    pub high_vy: f32,
    /// Falling this fast becomes skydiving; what then can be steered, and the fastest
    /// fall lying flat and diving head first.
    pub skydive: f32,
    pub skydive_drift: f32,
    pub skydive_flat: f32,
    pub skydive_dive: f32,
    /// Anchor spots: reach of one rope, how hard the legs pump, and what letting go
    /// adds.
    pub tether_range: f32,
    /// The same with a rope and the hook together, how fast a rope that would drag its
    /// runner over the street is taken in, and how far above it they then pass.
    pub tether_both: f32,
    pub tether_reel: f32,
    pub tether_clear: f32,
    pub tether_pump: f32,
    pub tether_launch: f32,
    /// The axe: reach, how fast it reels in, and the leap off it.
    pub axe_range: f32,
    pub axe_reel: f32,
    pub axe_leap: f32,
    pub pierce_cd: f32,
    /// Vaults with the hook: falling speed that comes out forward, metres forgiven
    /// afterwards, extra reach and height, and how early Up may come.
    pub hook_convert: f32,
    pub hook_cushion: f32,
    pub hook_reach: f32,
    pub hook_height: f32,
    pub hook_buffer: f32,
    /// Cables of the zipline pack: longest, and how far off a pole can be set.
    pub line_max: f32,
    pub line_throw: f32,
    /// From how far one's own cable can be taken back.
    pub line_take: f32,
    /// The sword: thickest thing it goes through, pace on the way, wait after, how
    /// early a parry may come and the thickest prop it slips through by itself, from
    /// this speed.
    pub phase_depth: f32,
    pub phase_pace: f32,
    pub phase_cd: f32,
    pub parry_window: f32,
    pub prop_depth: f32,
    pub prop_speed: f32,
    /// The board: how fast it can be pushed, how hard, how it turns, and its ollie.
    pub deck_speed: f32,
    pub deck_accel: f32,
    pub deck_steer: f32,
    pub deck_ollie: f32,
    /// Nobody goes faster than this without the uncapper.
    pub speed_cap: f32,
    /// The can: health it gives back, the wait, how hard it is thrown, how far it may
    /// be from the feet, and the hop off it.
    pub can_heal: f32,
    pub can_cd: f32,
    pub can_throw: f32,
    pub can_reach: f32,
    pub can_hop: f32,
    /// The leg: height of its kick, the wait on the ground, and what a long jump off
    /// it is worth.
    pub upshift: f32,
    pub upshift_cd: f32,
    pub kinetic: f32,
    /// Charge: how long a press is good for, and how long until the next.
    pub charge_window: f32,
    pub charge_cooldown: f32,
    /// Speed a wallrun dash adds by itself, and straight out of something charged.
    pub dash_bare: f32,
    pub dash_charged: f32,
    /// Added to that for a second arm, a coil or a hook just before.
    pub dash_double: f32,
    pub dash_coil: f32,
    pub dash_hooked: f32,
    /// Worth all of it until here, this much of it at the end of the crisp window,
    /// and this much when it stops being a dash. Times in seconds.
    pub dash_fresh: f32,
    pub dash_crisp_time: f32,
    pub dash_crisp: f32,
    pub dash_close: f32,
    pub dash_late: f32,
    /// Dashes add their full speed up to the knee, then ever less: half as much
    /// this far above it.
    pub dash_knee: f32,
    pub dash_ease: f32,
    pub dash_vy: f32,
    /// How much of the fall into a wallrun a dash turns into speed.
    pub drop_convert: f32,
    /// Vaults: how early Up may be pressed; the nudge a monkey vault gives, and its
    /// take-off speed tapped and held; and how fast and how long a speed vault, which adds
    /// nothing, turns momentum toward the view.
    pub vault_buffer: f32,
    /// Edges of roofs, from the air: how early Up may be pressed, how far above the
    /// feet they may be in Speed and in Monkey mode, and how far below. And the leap
    /// of a speed vault off an edge underfoot.
    pub lip_buffer: f32,
    pub lip_up: f32,
    pub lip_up_monkey: f32,
    pub lip_down: f32,
    pub edge_vy: f32,
    /// Up right at the edge of a roof: what it multiplies speed by, up to which pace, and
    /// how near the edge is (metres, and seconds of running).
    pub edge_jump: f32,
    pub edge_cap: f32,
    pub edge_near: f32,
    pub edge_time: f32,
    pub monkey_bump: f32,
    pub monkey_tap: f32,
    pub monkey_vy: f32,
    pub vault_turn: f32,
    pub vault_turn_time: f32,
    pub slide_boost: f32,
    pub slide_friction: f32,
    pub slide_steer: f32,
    /// Seconds of sliding in full legs with the first glove, and how long they take to
    /// come back.
    pub slide_time: f32,
    pub slide_rest: f32,
    /// Extra take-off speed per m/s of slide, and at most.
    pub slide_jump: f32,
    pub slide_jump_max: f32,
    /// Take-off speed from an obstacle kicked in midair.
    pub spring_vy: f32,
    /// Rolls: how early Down may come at all, until when that is worth everything, and
    /// how long after touching down it still helps a little.
    pub roll_window: f32,
    pub roll_crisp: f32,
    pub roll_late: f32,
    /// Landing speeds: hurting from here, deadly without a roll from there. A crisp roll
    /// takes as much off a fall as kills without one.
    pub safe_impact: f32,
    pub lethal_impact: f32,
    /// Falls that hands only stop when they were ready for them, and that gear calls deep.
    pub hard_fall: f32,
    pub deep_fall: f32,
    /// Share of the pace that is gone with the last of the health, how long after a blow
    /// healing begins, and how much comes back each second.
    pub limp: f32,
    pub heal_after: f32,
    pub heal_rate: f32,
    /// Ducked down, the wait is this short, and it mends so many times as fast.
    pub heal_after_low: f32,
    pub heal_low: f32,
    pub zip_speed: f32,
    /// What a mag rail drives along any cable at.
    pub zip_rail: f32,
    /// The winch: reach at a standstill, what speed adds to it and at most, how far
    /// off the aim it still finds something (radians), the speed of its yank and
    /// how long that lasts, and when a jump is still a dash.
    pub hook_range: f32,
    pub hook_range_speed: f32,
    pub hook_range_max: f32,
    pub hook_snap: f32,
    pub hook_speed: f32,
    /// How quickly the pull takes hold: this share of what is missing each second.
    pub hook_pull: f32,
    pub hook_time: f32,
    pub hook_window: f32,
    pub hook_dash: f32,
    pub hook_high: f32,
    /// Speed of the slow reel with Crouch held, and how long it may last.
    pub hook_crawl: f32,
    pub hook_crawl_time: f32,
    /// Out of a deadly fall: how fast the winch hauls to the wall it was aimed at and how
    /// quickly that takes hold, how near the wall has to be for the feet to reach it, and
    /// how long before and after that moment Up catches it.
    pub save_speed: f32,
    pub save_pull: f32,
    pub save_reach: f32,
    pub save_early: f32,
    pub save_late: f32,
    /// The rail: how fast a bounce goes out and up, looking along the wall and
    /// looking up; how long its speed holds; and the fall it stops working at,
    /// which a wallrun straight after can still stretch to `mag_rescue` times.
    pub mag_out: f32,
    pub mag_out_up: f32,
    pub mag_vy: f32,
    pub mag_vy_up: f32,
    pub mag_hold: f32,
    pub mag_limit: f32,
    pub mag_rescue: f32,
    pub mag_dash: f32,
    /// How fast a dash off the rail leaves its wall while the view goes along it: near
    /// enough that turning back has it again.
    pub mag_dash_out: f32,
    pub mag_cd: f32,
    /// How soon after a bounce a jump turns it into a dash.
    pub mag_link: f32,
    /// Climbing and descending a wallrun with the clamp, looking all the way.
    pub grip_up: f32,
    pub grip_down: f32,
    /// Air punches: how hard, how many, and how long one takes to come back.
    pub pulse_push: f32,
    pub pulse_charges: u8,
    pub pulse_cd: f32,
    /// No piece of gear pushes anyone past this.
    pub speed_limit: f32,
    /// Wingsuit: seconds of flight, turn rate, drag per speed squared, the speed
    /// below which the nose drops, deploy stamina cost, fast-fall threshold, and
    /// redeploy cooldown after folding.
    pub wing_time: f32,
    pub wing_open_cost: f32,
    pub wing_fast_fall: f32,
    pub wing_redeploy_cd: f32,
    /// Speed a charge adds in the suit, and how long drag then stays away.
    pub wing_burst: f32,
    pub wing_hold: f32,
    pub wing_turn: f32,
    pub wing_drag: f32,
    pub wing_stall: f32,
    /// Take-off speed from a deployed pad, and of a midair jump.
    pub spring_pad: f32,
    pub jet_vy: f32,
    pub blink_range: f32,
    pub blink_cd: f32,
    pub glide_time: f32,
    pub glide_sink: f32,
    /// Speed a charge adds in midglide, all of it level, and how long that, or whatever was
    /// brought into the glide, is kept whole. Then how fast the charge's share fades, and
    /// the most of it there can be.
    pub glide_burst: f32,
    pub glide_hold: f32,
    pub glide_fade: f32,
    pub glide_push: f32,
    /// The stim: how long until an overdose, what it multiplies speed by, the wait
    /// after pulling it at once and at the last moment, and what of the gauge
    /// has to be gone for a perfect pull and its even shorter wait.
    pub overdrive_time: f32,
    pub overdrive_speed: f32,
    pub overdrive_cd: f32,
    pub overdrive_cd_min: f32,
    pub overdrive_perfect: f32,
    pub overdrive_reset: f32,
    /// Share of a fall that still hurts with it in, if the fall would not kill.
    pub overdrive_hurt: f32,
    /// Downward speed of a straight downshift, a forward one and a downslam, and
    /// what the forward one adds along the way it points.
    pub downshift: f32,
    pub downshift_new: f32,
    pub downshift_burst: f32,
    pub downslam: f32,
    /// Share of forward speed a downslam keeps.
    pub downslam_keep: f32,
    /// Speed multiplier for a forward downshift off a cable.
    pub cable_dive: f32,
    /// Dropdown: how near an edge has to be, how deep the drop beyond it, how
    /// long the controlled part lasts and how fast it begins.
    pub dropdown_reach: f32,
    pub dropdown_min: f32,
    pub dropdown_time: f32,
    pub dropdown_vy: f32,
    /// Share of speed kept over the edge, and metres of fall it forgives on top of
    /// the 2.5 m the slow start is worth.
    pub dropdown_keep: f32,
    pub dropdown_cushion: f32,
    /// Down held on, the wall is held on to: for how many seconds, how much longer with a
    /// rail or claws, how long arms rest for the next time, and how fast that goes down.
    pub drop_length: f32,
    pub drop_gear: f32,
    pub drop_rest: f32,
    pub drop_pace: f32,
    /// A dive: how hard it pulls down from a standstill, on top of gravity, and the pace
    /// at which only half of that is left.
    pub plunge: f32,
    pub plunge_ease: f32,
    /// How long after flying into a wall its edge still gives the pace back.
    pub bump_grace: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            gravity_up: 20.0,
            gravity_down: 23.0,
            terminal: 62.0,
            run_speed: 10.7,
            flow_speed: 0.55,
            walk_speed: 3.4,
            jump_vy: 7.7,
            coyote: 0.12,
            buffer: 0.15,
            air_control: 36.0,
            air_strafe_turn: 5.5,
            air_speed: 9.0,
            long_min: 15.0,
            long_add: 3.6,
            long_vy: 6.7,
            long_vy_max: 8.5,
            brake: 8.0,
            brake_least: 8.0,
            hop_keep: 0.5,
            hop_lift: 0.34,
            hop_lift_max: 4.6,
            air_drag: 0.45,
            air_calm: 0.45,
            climb_vy: 7.4,
            climb_time: 0.70,
            wcb_height: 5.1,
            wcb_min: 0.030,
            wcb_crisp: 0.140,
            wcb_fail: 0.220,
            wcb_out: 1.5,
            wcb_steer: 5.0,
            fail_height: 1.0,
            fail_out: 1.5,
            wallrun_time: 1.35,
            wallrun_gravity: 1.4,
            wallrun_sink: 0.3,
            wallrun_min: 9.6,
            wallrun_hold: 0.015,
            wallrun_bleed: 0.25,
            kick_out: 1.9,
            kick_vy: 7.7,
            slj_speed: 13.8,
            slj_vy: 6.6,
            slj_height: 2.75,
            slj_fall: 20.0,
            high_vy: 9.9,
            skydive: 32.0,
            skydive_drift: 16.0,
            skydive_flat: 50.0,
            skydive_dive: 74.0,
            tether_range: 28.0,
            tether_both: 47.0,
            tether_reel: 13.0,
            tether_clear: 2.2,
            tether_pump: 9.0,
            tether_launch: 1.06,
            axe_range: 9.0,
            axe_reel: 17.0,
            axe_leap: 9.0,
            pierce_cd: 0.8,
            hook_convert: 1.7,
            hook_cushion: 6.0,
            hook_reach: 0.8,
            hook_height: 0.5,
            hook_buffer: 0.5,
            line_max: 60.0,
            line_throw: 2.8,
            line_take: 9.0,
            phase_depth: 45.0,
            phase_pace: 20.0,
            phase_cd: 5.0,
            parry_window: 0.30,
            prop_depth: 6.0,
            prop_speed: 12.0,
            deck_speed: 17.0,
            deck_accel: 9.0,
            deck_steer: 2.6,
            deck_ollie: 8.2,
            speed_cap: 75.0,
            can_heal: 100.0,
            can_cd: 8.0,
            can_throw: 8.0,
            can_reach: 2.0,
            can_hop: 11.0,
            upshift: 15.0,
            upshift_cd: 1.5,
            kinetic: 0.25,
            charge_window: 0.5,
            charge_cooldown: 1.35,
            dash_bare: 4.4,
            dash_charged: 8.5,
            dash_double: 3.2,
            dash_coil: 2.0,
            dash_hooked: 2.0,
            dash_fresh: 0.10,
            dash_crisp_time: 0.18,
            dash_crisp: 0.85,
            dash_close: 0.45,
            dash_late: 0.35,
            dash_knee: 22.0,
            dash_ease: 20.0,
            dash_vy: 3.8,
            drop_convert: 0.20,
            vault_buffer: 0.18,
            lip_buffer: 0.22,
            lip_up: 1.95,
            lip_up_monkey: 1.45,
            lip_down: 0.65,
            edge_vy: 3.0,
            edge_jump: 1.75,
            edge_cap: 38.0,
            edge_near: 0.35,
            edge_time: 0.060,
            monkey_bump: 0.6,
            monkey_tap: 6.0,
            monkey_vy: 10.4,
            vault_turn: 7.0,
            vault_turn_time: 0.45,
            slide_boost: 2.6,
            slide_friction: 3.4,
            slide_steer: 4.2,
            slide_time: 1.5,
            slide_rest: 2.2,
            slide_jump: 0.32,
            slide_jump_max: 4.2,
            spring_vy: 10.8,
            roll_window: 0.38,
            roll_crisp: 0.110,
            roll_late: 0.10,
            // Thirteen metres and thirty-one and a half: forty-three and a hundred and five
            // studs.
            safe_impact: 24.45,
            lethal_impact: 38.07,
            hard_fall: 14.5,
            deep_fall: 29.0,
            limp: 0.5,
            heal_after: 3.0,
            heal_rate: 9.0,
            heal_after_low: 0.75,
            heal_low: 2.75,
            zip_speed: 21.0,
            zip_rail: 19.0,
            // Forty-eight studs standing, eighty at full speed.
            hook_range: 14.5,
            hook_range_speed: 0.45,
            hook_range_max: 24.0,
            hook_snap: 0.13,
            hook_speed: 14.0,
            hook_pull: 7.0,
            hook_time: 1.5,
            hook_window: 0.28,
            hook_dash: 15.5,
            hook_high: 13.0,
            hook_crawl: 6.0,
            hook_crawl_time: 3.0,
            save_speed: 24.0,
            save_pull: 11.0,
            save_reach: 1.7,
            save_early: 0.100,
            save_late: 0.120,
            mag_out: 4.15,
            mag_out_up: 2.45,
            mag_vy: 7.8,
            mag_vy_up: 16.2,
            mag_hold: 0.35,
            mag_limit: 31.5,
            // Twice the height is the root of two in speed.
            mag_rescue: std::f32::consts::SQRT_2,
            mag_dash: 14.5,
            mag_dash_out: 1.15,
            mag_cd: 1.5,
            mag_link: 0.32,
            grip_up: 6.5,
            grip_down: 10.0,
            pulse_push: 13.5,
            pulse_charges: 2,
            pulse_cd: 1.0,
            speed_limit: 65.0,
            wing_time: 12.0,
            wing_open_cost: 0.06,
            wing_fast_fall: 14.0,
            wing_redeploy_cd: 0.85,
            wing_burst: 11.0,
            wing_hold: 1.0,
            wing_turn: 2.3,
            wing_drag: 0.0085,
            wing_stall: 13.0,
            spring_pad: 17.0,
            jet_vy: 9.4,
            blink_range: 19.0,
            blink_cd: 4.0,
            glide_time: 10.0,
            glide_sink: 2.3,
            glide_burst: 8.0,
            glide_hold: 1.5,
            glide_fade: 0.9,
            glide_push: 12.0,
            overdrive_time: 15.0,
            overdrive_speed: 1.3,
            overdrive_cd: 26.0,
            overdrive_cd_min: 5.0,
            overdrive_perfect: 0.92,
            overdrive_reset: 2.0,
            overdrive_hurt: 0.25,
            downshift: 24.0,
            downshift_new: 18.0,
            downshift_burst: 7.0,
            downslam: 32.0,
            downslam_keep: 0.3,
            cable_dive: 1.35,
            dropdown_reach: 1.15,
            dropdown_min: 2.0,
            dropdown_time: 0.55,
            dropdown_vy: 3.2,
            dropdown_keep: 0.75,
            dropdown_cushion: 5.0,
            drop_length: 2.2,
            drop_gear: 1.5,
            drop_rest: 2.2,
            drop_pace: 4.5,
            plunge: 36.0,
            plunge_ease: 10.0,
            bump_grace: 0.16,
        }
    }
}

pub const STAND: Capsule = Capsule { radius: 0.35, height: 1.8 };
pub const LOW: Capsule = Capsule { radius: 0.35, height: 0.95 };
/// Legs tucked: the head stays where it was and the feet come up by [`TUCK`].
pub const COILED: Capsule = Capsule { radius: 0.35, height: 1.2 };
pub const TUCK: f32 = 0.6;
pub const EYE_STAND: f32 = 1.64;
pub const EYE_LOW: f32 = 0.78;
/// Hands sit this far above the feet when hanging from a cable.
pub const ZIP_HANG: f32 = 2.15;
/// How far the hands reach for a cable by themselves, and with the arm key.
const ZIP_REACH: f32 = 1.35;
const ZIP_GRAB: f32 = 2.6;
/// Cables that climb less than this count as level.
const LEVEL: f32 = 0.06;
/// Down this long before catching hold of something stops any fall.
const CATCH: f32 = 0.35;
const STEP: f32 = 0.46;
/// Lowest walkable normal, about 48 degrees.
const WALKABLE: f32 = 0.66;
/// Climb boosts per airtime.
pub const MAX_WCB: u8 = 2;
/// Shots of the winch per airtime; one fired from the ground is free.
pub const HOOK_AIR: u8 = 1;
/// Throws of the axe per airtime.
pub const AXE_AIR: u8 = 3;
/// Downward speed that still counts as "not falling": about a fortieth of a
/// second past the top of a jump.
const APEX: f32 = 0.5;
/// A boost still works this long after a climb ends.
const CLIMB_GRACE: f32 = 0.22;
/// How far behind the back a wall may be for a wall jump.
const SLJ_REACH: f32 = 1.3;
/// How far a wall may be to catch it again with the other arm.
const SECOND_REACH: f32 = 2.4;
/// A downshift this soon after coiling is a downslam.
const COIL_LINGER: f32 = 0.25;
/// Keys that point this far round from the way things go (the cosine) are for going back.
const TURN_BACK: f32 = -0.2;
/// Share of the pace that turning on the spot in midair keeps.
const AIR_TURN: f32 = 0.55;
/// Letting go of one key and pressing the opposite one takes about this long.
const TURN_GAP: f32 = 0.14;
/// Landing speed from which a roll is worth doing.
const ROLL_FROM: f32 = 7.0;

#[derive(Clone, Copy, Debug)]
struct Wall {
    normal: Vec3,
    /// Signed plane offset, used to tell one facade from the next.
    offset: f32,
}

impl Wall {
    fn new(h: &Hit) -> Self {
        let normal = Vec3::new(h.normal.x, 0.0, h.normal.z).normalize_or(Vec3::X);
        Self { normal, offset: h.point.dot(normal) }
    }
    fn same_as(&self, o: &Wall) -> bool {
        self.normal.dot(o.normal) > 0.8 && (self.offset - o.offset).abs() < 0.8
    }
}

/// Scripted (but still swept) motion for vaults, ledge pulls and dropdowns.
#[derive(Clone, Copy, Debug)]
struct Path {
    points: [Vec3; 3],
    next: usize,
    speed: [f32; 3],
    exit: Vec3,
    kind: PathKind,
}

#[derive(Clone, Copy, Debug)]
enum PathKind {
    /// Up onto a ledge.
    Pull,
    /// Over an edge and down.
    Drop,
    /// One foot on an obstacle.
    Spring,
    Vault(vaults::Vaulting),
    /// Straight through something solid.
    Phase,
}

#[derive(Clone, Copy, Debug)]
pub struct ZipRide {
    pub line: Zipline,
    /// Set by a player: goes either way.
    pub placed: bool,
    pub t: f32,
    pub sign: f32,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub anchor: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Ledge {
    top: f32,
    normal: Vec3,
    /// Distance from the capsule surface to the wall face.
    gap: f32,
    /// Thickness, when there is a drop on the far side within vaulting range.
    thin: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct PlayerSim {
    /// Feet position.
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub state: MoveState,
    pub state_t: f32,
    pub grounded: bool,
    pub ground_normal: Vec3,
    pub health: f32,
    /// Share of the usual pace that the legs have, eased after `health`.
    vigor: f32,
    /// Legs left to slide on, 1 to 0.
    slide_fuel: f32,
    /// Arms left to hang on a wall by, going down it, 1 to 0.
    drop_fuel: f32,
    /// Diving, and where the fall that it hurries began: height and vertical speed.
    diving: bool,
    dived_from: Option<(f32, f32)>,
    /// How fast the body was going when a wall last stopped it.
    bump: Vec3,
    /// This press of Crouch has been used for something else than a dive.
    crouch_spent: bool,
    /// The car under the feet, and how far it has turned them since anybody asked.
    riding: Option<usize>,
    pub turned: f32,
    /// Seconds in open air since anything last pushed.
    adrift: f32,
    /// A winch turned a fall that kills: until a wallrun has taken it, it still does.
    hook_debt: bool,
    /// Preserved fall-danger debt after firing Legacy Pulse Thrusters midair.
    pub(super) thrust_fall_debt: bool,
    /// Whether that shot was aimed well enough to turn it at all, the wall it leads to, and
    /// how long ago the feet came within reach of that wall.
    hook_turns: bool,
    hook_wall: Option<Wall>,
    save_open: Option<f32>,
    /// The way and the pace of the legs while keys were last held, and how long ago.
    stride: (Vec3, f32),
    /// The movement keys that were last held, as a direction.
    keys: Vec2,
    /// The last roll out of a fall.
    pub last_roll: Option<RollTime>,
    pub flow: Flow,
    pub loadout: Loadout,
    /// For gear that grows with the player.
    pub level: u32,
    perks: Perks,
    pub hook: Option<Hook>,
    /// Waits, and how long each was to begin with.
    left_cd: f32,
    left_cd_from: f32,
    back_cd: f32,
    back_cd_from: f32,
    /// Seconds until the stim turns deadly; 0 while it is out.
    pub overdrive: f32,
    /// The clamp takes wallruns up and down where the player looks.
    pub powergrip: bool,
    /// Left of a glide or a flight, 1 to 0, and what is still flowing back into it.
    glide_fuel: f32,
    glide_refill: f32,
    /// Share of the speed that a charge under the glider gave. It only ever goes forward:
    /// pulling up trades the rest for height, never this.
    glide_thrust: f32,
    leg_cd: f32,
    leg_cd_from: f32,
    pulse_ready: u8,
    pulse_t: f32,
    /// Punches that came back since the last landing.
    pulse_air: u8,
    reset_used: bool,
    jet_used: bool,
    /// Midair shots left in the winch.
    pub grapple_air_ammo: u8,
    /// Throws left of the axe, and whether the redirector and the leg's kick are.
    pub axe_ammo: u8,
    pub pierce_ready: bool,
    pub upshift_ready: bool,
    /// Runs left for each arm on top of its first.
    spare_runs: [u8; 2],
    /// Rope to an anchor spot, or axe in a wall.
    pub rope: Option<Rope>,
    /// One tap throws the axe and holds on, instead of holding the key. A setting.
    pub axe_tap: bool,
    /// Cables of the zipline pack: this player's, everyone else's, and a pole that is
    /// still waiting for its other end.
    pub lines: Vec<Zipline>,
    pub other_lines: Vec<Zipline>,
    pub line_start: Option<Vec3>,
    /// The sword goes through props by itself.
    pub auto_phase: bool,
    /// How long the back key has been down with nothing to show for it.
    back_hold: Option<f32>,
    pub deck: Option<Deck>,
    pub deck_armed: bool,
    /// No limit on speed.
    pub uncapped: bool,
    pub scoped: bool,
    /// Station playing, or 0.
    pub radio: u8,
    pub can: Option<Can>,
    hip_hold: Option<f32>,
    hip_cd: f32,
    hip_cd_from: f32,
    /// Fastest this airtime.
    air_best: f32,
    /// Peak stored total speed (H+V `vel.length()`) for Pulse Thrusters Momentum Capacitor.
    pub thrust_cap: f32,
    thrust_hold_t: f32,
    /// Corner persistence timer (up to 0.20 s past a building corner for Cut Dashes / Wrap-Arounds).
    wallrun_corner_t: f32,
    /// Edge Jump coyote grace timer (~0.10 s after leaving a roof edge).
    edge_coyote_t: f32,
    /// Flat Slide-Stop / Roll-Cancel Jump window (~0.18 s).
    slide_cancel_t: f32,
    /// Pogo bounce window after a crisp Skydive roll.
    pogo_t: f32,
    pogo_speed: f32,
    /// Grapple B-Hop counter (up to 3 chained ground hops keeping speed).
    pub grapple_bhops: u8,
    grapple_bhop_t: f32,
    hook_on_prop: bool,
    hook_on_zip: bool,
    hook_hold_t: f32,
    /// Active Impulse RPG projectile in Sandbox / Free-Roam.
    pub rocket: Option<Rocket>,
    fan_trick_t: f32,
    blink_aim: Option<Vec3>,
    counts: kit::Counts,
    /// Spring pads that are out: this player's, oldest first, and everyone else's.
    pub springs: Vec<Vec3>,
    pub other_springs: Vec<Vec3>,
    grip: Option<gear::Grip>,
    /// Speed, wall and side at the last discharge, for the dash that may follow.
    mag_from: (f32, Wall, f32),
    dash_ready: bool,
    /// Which rules downshifts follow. A setting, not something that wears off.
    pub downshift_mode: DownshiftMode,
    /// Active ruleset (`Legacy` vs `Reborn`).
    pub mode: crate::GameMode,
    /// Pure Reborn-only kit (completely isolated from Legacy `Loadout`).
    pub reborn_loadout: crate::loadout::RebornLoadout,
    pub reborn_mag_grip_on: bool,
    pub reborn_surge_cd: f32,
    pub reborn_surge_t: f32,
    ledge_hang: Option<reborn::LedgeHold>,
    bar: Option<reborn::SwingHold>,
    pub reborn_dash_cd: f32,
    pub reborn_flow: f32,
    bar_cd: f32,
    // --- V11b Reborn Beta movement tech state ---
    pub afterboost: reborn::AfterboostState,
    pub powerslide: bool,
    powerslide_t: f32,
    powerslide_peak: f32,
    powerslide_coyote: f32,
    reborn_cse_t: f32,
    coil_trimp_stack: u8,
    coil_trimp_t: f32,
    reborn_upward_boost_t: f32,
    reborn_wumpy_chain: u8,
    reborn_grapple_down_seen: bool,
    reborn_grapple_up_seen: bool,
    mumpy_window_t: f32,
    boing_t: f32,
    capy_active: bool,
    zigzag_last_y: i8,
    zigzag_flips: u8,
    zigzag_t: f32,
    last_wr_normal: Option<Vec3>,
    last_wr_end_t: f32,
    reborn_air_wallruns: u8,
    reborn_air_grapples: u8,
    reborn_coyote_grapple_ok: bool,
    reborn_spring_hold: f32,
    reborn_clutch_used: bool,
    dropkick_t: f32,
    dropkick_cd: f32,
    wr_jump_t: f32,
    wr_coiled: bool,
    rmb_was: bool,
    truss: Option<truss::TrussHold>,
    truss_cd: f32,
    /// Continuous seconds spent standing on solid walkable ground (resets on jump/air/vehicle).
    pub grounded_time: f32,
    /// Downshifts only with Shock Boots on.
    pub downshift_boots: bool,
    /// Whether a downshift out of a coil slams. A setting; without it, it is a plain one.
    pub allow_downslam: bool,
    dive: Option<drops::Dive>,
    /// Wallruns last as long as Up is held, and letting go kicks off. A setting.
    pub hold_to_wallrun: bool,
    /// Thrusters fire with the leg key, not with Crouch and Up. A setting.
    pub thrusters_key: bool,
    /// How vaults are done, and how that is chosen. Settings, like the above.
    pub vault_mode: VaultMode,
    pub vault_control: VaultControl,
    /// Time left in which momentum follows the view after a speed vault.
    redirecting: f32,
    /// Each arm has one wallrun per airtime.
    pub left_wallrun_used: bool,
    pub right_wallrun_used: bool,
    /// Climb boosts left this airtime.
    pub wcb_charges: u8,
    /// The most recent boost and wallrun dash, for the HUD.
    pub last_boost: Option<Boost>,
    pub last_dash: Option<Dash>,
    /// One climb each time the ground, an arm or a boost is used.
    climb_ready: bool,
    /// Upward speed beyond what the current climb makes itself, what is left of the
    /// upward speed brought into it, and how far the body still is from its wall.
    climb_extra: f32,
    climb_lift: f32,
    climb_gap: f32,
    /// Speed held back by a dropdown for the next move.
    carry: f32,
    /// Metres of the current fall that will not hurt.
    cushion: f32,
    /// World-space movement input of this tick, and the strafing part by itself.
    wish: Vec3,
    strafe: Vec3,
    pub zip: Option<ZipRide>,
    /// Where a respawn puts the player.
    pub safe_pos: Vec3,
    pub safe_yaw: f32,
    /// Set by the client while a trial runs so respawns go to its checkpoint.
    pub lock_safe: bool,
    pub events: Vec<MoveEvent>,
    cap: Capsule,
    wall: Option<Wall>,
    /// The last wallrun: its wall, arm (0 left, 1 right), pace and fall going in,
    /// and the distance to the wall.
    run_wall: Option<Wall>,
    run_side: usize,
    run_fall: f32,
    run_entry: f32,
    run_gap: f32,
    /// How long it lasted so far, and whether it was the second arm's.
    run_held: f32,
    run_double: bool,
    /// Its own pace, which going up or down a wall borrows from without spending.
    run_pace: f32,
    coil_spent: bool,
    /// Left of the charge under way, and of the wait for the next one.
    charge_left: f32,
    charge_wait: f32,
    /// A speed vault flows into a slide on touchdown, within this many seconds.
    vault_slide: bool,
    vault_slide_for: f32,
    /// The vault under way began in a slide, or goes over the edge of a roof.
    sliding_vault: bool,
    over_edge: bool,
    /// The style of the last vault, for whoever draws it.
    vault_style: VaultMode,
    /// Where the keys pointed when the feet last pushed off a wall.
    kick_wish: Vec3,
    /// Off a monkey vault with Up still down: how long it has been held.
    hop_open: Option<f32>,
    path: Option<Path>,
    clock: [f32; T::Count as usize],
    last_climb: Option<Wall>,
    slide_cd: f32,
    long_cd: f32,
    step_dist: f32,
    safe_t: f32,
    fall_peak: f32,
    pending: Option<(Vec3, f32)>,
    jump_was: bool,
    down_was: bool,
    crouch_was: bool,
    charge_was: bool,
    left_was: bool,
    right_was: bool,
    back_was: bool,
    leg_was: bool,
    hip_was: bool,
    swap_was: bool,
    interact_was: bool,
}

const LONG_AGO: f32 = 100.0;

/// Things whose recency matters.
#[derive(Clone, Copy)]
enum T {
    /// Hands on a wall right now, or until just now.
    Climb,
    /// When they went on.
    Grab,
    /// The last climb, whatever came of it.
    Climbed,
    /// The last push off one, good or bad.
    Pushed,
    /// Running on a wall, whatever came of it.
    LastRun,
    Coiled,
    Wallrun,
    Wcb,
    Kick,
    Ground,
    Jump,
    JumpPress,
    DownPress,
    CrouchPress,
    /// Charge was pressed and is ready.
    Primed,
    /// Charge was put into something: a jump off an edge or a wall, a downshift.
    Charged,
    /// The glider opened, or was pushed on.
    GlideKick,
    Dive,
    Zip,
    Pad,
    Hurt,
    Vault,
    Coil,
    /// A long jump taken straight out of a coil.
    CoilJump,
    CoilDash,
    Slj,
    Dropdown,
    SpeedVault,
    /// Hands on an obstacle.
    VaultStart,
    Land,
    LeftPress,
    Mag,
    MagTry,
    /// Blocked by too fast a fall, though a wallrun may still save it.
    MagBlocked,
    StimOut,
    Pulse,
    /// Hooked while already falling hard.
    HookFall,
    MagDash,
    Hook,
    /// The sword was swung at the ground.
    Parry,
    /// The sword was swung near a wall at high speed.
    WallParry,
    /// The view just flipped 180 degrees via Quickturn.
    Quickturn,
    /// Wanted to slide with no legs left for it.
    Tired,
    /// Ran or flew into something upright.
    Bump,
    /// Scraped or skimmed over the edge of a roof without hands.
    Scraped,
    /// Began to dive.
    Dived,
    /// Other movement keys than before.
    Keys,
    Count,
}

/// How far the view leans, in degrees, for a body moving sideways at `side` m/s:
/// away from walls, a little into strafes. Under a glider and in the suit the horizon
/// stays level, however hard the turn.
pub fn view_lean(state: MoveState, side: f32) -> f32 {
    match state {
        MoveState::WallrunL => -12.0,
        MoveState::WallrunR => 12.0,
        MoveState::Glide | MoveState::Wingsuit => 0.0,
        MoveState::Slide => 2.5,
        MoveState::Zipline => -side * 0.5,
        _ => -side * 0.22,
    }
}

pub fn look_flat(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

pub fn look_dir(yaw: f32, pitch: f32) -> Vec3 {
    look_flat(yaw) * pitch.cos() + Vec3::Y * pitch.sin()
}

/// Yaw that faces along `d`.
pub fn yaw_of(d: Vec3) -> f32 {
    (-d.x).atan2(-d.z)
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn rotate_toward(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let angle = from.dot(to).clamp(-1.0, 1.0).acos();
    if angle <= max {
        return to;
    }
    let side = if from.cross(to).y >= 0.0 { 1.0 } else { -1.0 };
    let (s, c) = (max * side).sin_cos();
    Vec3::new(from.x * c + from.z * s, 0.0, -from.x * s + from.z * c)
}

/// Speed gains shrink as speed grows instead of stopping at a wall: a chain can
/// always go faster, just ever more slowly.
fn soft_gain(speed: f32, gain: f32) -> f32 {
    gain / (1.0 + (speed - 22.0).max(0.0) / 18.0)
}

/// Extra clearance kept on top of the skin, so sliding along a surface is never
/// mistaken for hitting it.
const GAP: f32 = 0.003;

/// Sweep that shrugs off surfaces it is merely sliding along.
fn sweep(world: &impl CollisionWorld, cap: Capsule, feet: &mut Vec3, dir: Vec3, len: f32) -> Option<Hit> {
    for _ in 0..3 {
        match world.cast_capsule(cap, *feet, dir, len) {
            Some(h) if h.normal.dot(dir) > -0.03 => *feet += h.normal * GAP,
            other => return other,
        }
    }
    world.cast_capsule(cap, *feet, dir, len)
}

/// How deep something is behind a point on its face: only if there is a drop on the
/// far side within vaulting range.
fn thickness(world: &impl CollisionWorld, face: Vec3, normal: Vec3, top: f32) -> Option<f32> {
    for i in 1..=9 {
        let d = 0.12 + i as f32 * 0.25;
        let p = face - normal * d;
        match world.cast_ray(Vec3::new(p.x, top + 0.3, p.z), Vec3::NEG_Y, 0.3 + 0.35) {
            Some(h) if h.dist <= 0.0 => return None,
            Some(_) => {}
            None => return Some(d),
        }
    }
    None
}

impl PlayerSim {
    pub fn new(pos: Vec3, yaw: f32) -> Self {
        Self {
            pos,
            vel: Vec3::ZERO,
            yaw,
            pitch: 0.0,
            state: MoveState::Air,
            state_t: 0.0,
            grounded: false,
            ground_normal: Vec3::Y,
            health: 100.0,
            vigor: 1.0,
            slide_fuel: 1.0,
            drop_fuel: 1.0,
            diving: false,
            dived_from: None,
            bump: Vec3::ZERO,
            crouch_spent: false,
            riding: None,
            turned: 0.0,
            adrift: 0.0,
            hook_debt: false,
            thrust_fall_debt: false,
            hook_turns: false,
            hook_wall: None,
            save_open: None,
            stride: (Vec3::ZERO, LONG_AGO),
            keys: Vec2::ZERO,
            last_roll: None,
            flow: Flow::default(),
            loadout: Loadout::default(),
            level: 1,
            perks: Loadout::default().perks(1),
            hook: None,
            left_cd: 0.0,
            left_cd_from: 1.0,
            back_cd: 0.0,
            back_cd_from: 1.0,
            overdrive: 0.0,
            powergrip: true,
            glide_fuel: 1.0,
            glide_refill: 0.0,
            glide_thrust: 0.0,
            leg_cd: 0.0,
            leg_cd_from: 1.0,
            pulse_ready: 2,
            pulse_t: 0.0,
            pulse_air: 0,
            reset_used: false,
            jet_used: false,
            grapple_air_ammo: HOOK_AIR,
            axe_ammo: AXE_AIR,
            pierce_ready: true,
            upshift_ready: true,
            spare_runs: [0; 2],
            rope: None,
            axe_tap: true,
            lines: Vec::new(),
            other_lines: Vec::new(),
            line_start: None,
            auto_phase: false,
            back_hold: None,
            deck: None,
            deck_armed: false,
            uncapped: false,
            scoped: false,
            radio: 0,
            can: None,
            hip_hold: None,
            hip_cd: 0.0,
            hip_cd_from: 1.0,
            air_best: 0.0,
            thrust_cap: 0.0,
            thrust_hold_t: 0.0,
            wallrun_corner_t: 0.0,
            edge_coyote_t: 0.0,
            slide_cancel_t: 0.0,
            pogo_t: 0.0,
            pogo_speed: 0.0,
            grapple_bhops: 0,
            grapple_bhop_t: 0.0,
            hook_on_prop: false,
            hook_on_zip: false,
            hook_hold_t: 0.0,
            rocket: None,
            fan_trick_t: 0.0,
            blink_aim: None,
            counts: kit::Counts::default(),
            springs: Vec::new(),
            other_springs: Vec::new(),
            grip: None,
            mag_from: (0.0, Wall { normal: Vec3::X, offset: 0.0 }, 0.0),
            dash_ready: false,
            downshift_mode: DownshiftMode::default(),
            mode: crate::GameMode::Legacy,
            reborn_loadout: crate::loadout::RebornLoadout::default(),
            reborn_mag_grip_on: false,
            reborn_surge_cd: 0.0,
            reborn_surge_t: 0.0,
            ledge_hang: None,
            bar: None,
            reborn_dash_cd: 0.0,
            reborn_flow: 0.0,
            bar_cd: 0.0,
            afterboost: reborn::AfterboostState::default(),
            powerslide: false,
            powerslide_t: 0.0,
            powerslide_peak: 0.0,
            powerslide_coyote: 0.0,
            reborn_cse_t: 0.0,
            coil_trimp_stack: 0,
            coil_trimp_t: 0.0,
            reborn_upward_boost_t: 0.0,
            reborn_wumpy_chain: 0,
            reborn_grapple_down_seen: false,
            reborn_grapple_up_seen: false,
            mumpy_window_t: 0.0,
            boing_t: 0.0,
            capy_active: false,
            zigzag_last_y: 0,
            zigzag_flips: 0,
            zigzag_t: 0.0,
            last_wr_normal: None,
            last_wr_end_t: 100.0,
            reborn_air_wallruns: 0,
            reborn_air_grapples: 0,
            reborn_coyote_grapple_ok: false,
            reborn_spring_hold: 0.0,
            reborn_clutch_used: false,
            dropkick_t: 0.0,
            dropkick_cd: 0.0,
            wr_jump_t: 0.0,
            wr_coiled: false,
            rmb_was: false,
            truss: None,
            truss_cd: 0.0,
            grounded_time: 0.0,
            downshift_boots: false,
            allow_downslam: true,
            dive: None,
            hold_to_wallrun: false,
            thrusters_key: false,
            vault_mode: VaultMode::default(),
            vault_control: VaultControl::default(),
            redirecting: 0.0,
            left_wallrun_used: false,
            right_wallrun_used: false,
            wcb_charges: MAX_WCB,
            last_boost: None,
            last_dash: None,
            climb_ready: true,
            climb_extra: 0.0,
            climb_lift: 0.0,
            climb_gap: 0.0,
            carry: 0.0,
            cushion: 0.0,
            wish: Vec3::ZERO,
            strafe: Vec3::ZERO,
            zip: None,
            safe_pos: pos,
            safe_yaw: yaw,
            lock_safe: false,
            events: Vec::new(),
            cap: STAND,
            wall: None,
            run_wall: None,
            run_side: 0,
            run_fall: 0.0,
            run_entry: 0.0,
            run_gap: 0.0,
            run_held: 0.0,
            run_double: false,
            run_pace: 0.0,
            coil_spent: false,
            charge_left: 0.0,
            charge_wait: 0.0,
            vault_slide: false,
            vault_slide_for: 1.2,
            sliding_vault: false,
            over_edge: false,
            hop_open: None,
            vault_style: VaultMode::default(),
            kick_wish: Vec3::ZERO,
            path: None,
            clock: [LONG_AGO; T::Count as usize],
            last_climb: None,
            slide_cd: 0.0,
            long_cd: 0.0,
            step_dist: 0.0,
            safe_t: 0.0,
            fall_peak: 0.0,
            pending: None,
            jump_was: false,
            down_was: false,
            crouch_was: false,
            charge_was: false,
            left_was: false,
            right_was: false,
            back_was: false,
            leg_was: false,
            hip_was: false,
            swap_was: false,
            interact_was: false,
        }
    }

    /// What the gear being worn is worth right now, as the rules apply it.
    pub fn powers(&self) -> Perks {
        if self.is_reborn() { REBORN_PERKS } else { self.loadout.perks(self.level) }
    }

    pub fn speed(&self) -> f32 {
        flat(self.vel).length()
    }

    pub fn capsule(&self) -> Capsule {
        self.cap
    }

    /// Fire the Sandbox / Free-Roam Impulse RPG (`BackGear::RocketLauncher`).
    pub(super) fn fire_rocket(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.back_cd > 0.0 || self.rocket.is_some() || self.state == MoveState::Dead {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let dir = look_dir(self.yaw, self.pitch);
        self.wait_back(2.2);
        self.counts.back = self.counts.back.wrapping_add(1);
        // Immediate concussive rocket-jump blast if fired straight at nearby ground/wall!
        if let Some(hit) = world.cast_ray(eye, dir, 2.6) {
            self.detonate_rocket(hit.point, tune);
        } else {
            self.rocket = Some(Rocket { pos: eye + dir * 0.65, vel: dir * 42.0, age: 0.0 });
        }
    }

    fn detonate_rocket(&mut self, blast: Vec3, tune: &Tuning) {
        self.rocket = None;
        let center = self.pos + Vec3::Y * 0.9;
        let to = center - blast;
        let dist = to.length();
        if dist < 6.5 {
            let falloff = (1.0 - dist / 6.5).clamp(0.25, 1.0);
            let dir = if dist > 0.1 { to / dist } else { Vec3::Y };
            let push = (19.0 + 5.0 * falloff) * falloff;
            let boost = (dir * push + Vec3::Y * (7.5 * falloff)).clamp_length_max(self.top_speed(tune));
            self.vel = if self.uncapped {
                self.vel + boost
            } else {
                (self.vel + boost).clamp_length_max(tune.speed_cap.min(tune.speed_limit))
            };
            self.vel.y = self.vel.y.max(11.5 * falloff);
            self.fall_over();
            self.leave_ground();
            self.trick(Trick::RocketJump);
        }
        self.events.push(MoveEvent::RocketBlast(blast));
    }

    fn step_rocket(&mut self, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut r) = self.rocket else { return };
        r.age += dt;
        let step = r.vel * dt;
        let len = step.length();
        if len > 1e-4
            && let Some(hit) = world.cast_ray(r.pos, step / len, len)
        {
            self.detonate_rocket(hit.point, tune);
            return;
        }
        r.pos += step;
        if r.age > 3.5 {
            self.rocket = None;
        } else {
            self.rocket = Some(r);
        }
    }

    /// Functional rooftop updraft fans & Foundry giant wind-tunnel fans (`updraft == true`).
    /// Real mechanical updraft fans (NOT glowing sci-fi trampoline discs).
    fn step_fans(&mut self, features: &Features, dt: f32) {
        if self.state == MoveState::Dead || self.path.is_some() || features.fans.is_empty() {
            return;
        }
        for fan in &features.fans {
            if !fan.updraft || fan.radius < 1.1 {
                continue;
            }
            let dx = self.pos.x - fan.pos.x;
            let dz = self.pos.z - fan.pos.z;
            let horiz = (dx * dx + dz * dz).sqrt();
            let dy = self.pos.y - fan.pos.y;
            let reach_h = 8.0 + fan.radius * 9.0;
            if horiz <= fan.radius * 1.25 && dy >= -0.35 && dy <= reach_h {
                let falloff = (1.0 - (dy.max(0.0) / reach_h).powi(2)).clamp(0.2, 1.0);
                let target_vy = (8.5 + fan.radius * 4.5) * falloff;
                if self.vel.y < target_vy {
                    self.vel.y = (self.vel.y + 60.0 * dt).min(target_vy);
                }
                if self.grounded {
                    self.pos.y += 0.08;
                    self.leave_ground();
                }
                self.fall_over();
                if self.fan_trick_t <= 0.0 && fan.radius >= 1.2 {
                    self.fan_trick_t = 1.6;
                    self.events.push(MoveEvent::Updraft);
                    self.trick(Trick::Updraft);
                }
                break;
            }
        }
    }

    /// Target eye height for the current stance; the camera eases toward it.
    pub fn eye_height(&self) -> f32 {
        if self.cap == LOW { EYE_LOW } else { EYE_STAND }
    }

    /// Where the feet would be with the legs down. Unlike `pos` this does not
    /// jump when the player coils, so cameras and other players track it.
    pub fn anchor(&self) -> Vec3 {
        if self.cap == COILED { self.pos - Vec3::Y * TUCK } else { self.pos }
    }

    /// Whether the body goes where it is sent, and not along a vault or a ledge.
    pub fn path_free(&self) -> bool {
        self.path.is_none()
    }

    /// Move the player somewhere else with a clean slate.
    pub fn teleport(&mut self, pos: Vec3, yaw: f32) {
        let (loadout, events, lock) = (self.loadout, std::mem::take(&mut self.events), self.lock_safe);
        let (downshift_mode, downshift_boots, vault_mode, vault_control) = (self.downshift_mode, self.downshift_boots, self.vault_mode, self.vault_control);
        let (allow_downslam, powergrip) = (self.allow_downslam, self.powergrip);
        let (springs, other_springs, counts) = (std::mem::take(&mut self.springs), std::mem::take(&mut self.other_springs), self.counts);
        let (lines, other_lines) = (std::mem::take(&mut self.lines), std::mem::take(&mut self.other_lines));
        let (level, axe_tap, auto_phase, uncapped, radio) = (self.level, self.axe_tap, self.auto_phase, self.uncapped, self.radio);
        let (hold_to_wallrun, thrusters_key, mode, reborn_loadout) = (self.hold_to_wallrun, self.thrusters_key, self.mode, self.reborn_loadout);
        *self = Self {
            hold_to_wallrun,
            thrusters_key,
            mode,
            reborn_loadout,
            downshift_mode,
            downshift_boots,
            allow_downslam,
            powergrip,
            vault_mode,
            vault_control,
            springs,
            other_springs,
            counts,
            lines,
            other_lines,
            level,
            axe_tap,
            auto_phase,
            uncapped,
            radio,
            ..Self::new(pos, yaw)
        };
        self.loadout = loadout;
        self.perks = loadout.perks(self.level);
        self.wcb_charges = self.perks.boosts;
        self.spare_runs = [self.perks.runs - 1; 2];
        self.events = events;
        self.lock_safe = lock;
        self.events.push(MoveEvent::Respawned);
    }

    pub fn respawn(&mut self) {
        self.teleport(self.safe_pos, self.safe_yaw);
    }

    /// What a gain is worth at this speed: ever less, unless the cap is off.
    fn gain(&self, speed: f32, gain: f32) -> f32 {
        (if self.uncapped { gain } else { soft_gain(speed, gain) }) * self.vigor
    }

    /// The same for dashes.
    fn kicked(&self, tune: &Tuning, speed: f32, gain: f32) -> f32 {
        let gain = gain * self.vigor;
        if self.uncapped { speed + gain } else { walls::kick(tune, speed, gain) }
    }

    /// Where the rope or cable in use is fixed, for drawing it.
    pub fn cable(&self) -> Option<Vec3> {
        self.hook.map(|h| h.anchor).or(self.rope.map(|r| r.anchor))
    }

    /// Whatever fall there was has ended, and counts for nothing any more: not its height,
    /// not its speed, not what a winch still owed, nor a landing that was about to hurt.
    fn fall_over(&mut self) {
        self.fall_peak = 0.0;
        self.hook_debt = false;
        self.thrust_fall_debt = false;
        self.save_open = None;
        self.dive = None;
        self.pending = None;
    }

    /// Off everything that could be holding on.
    fn let_loose(&mut self) {
        self.hook = None;
        self.zip = None;
        self.wall = None;
        self.grip = None;
        self.dive = None;
        self.rope = None;
        self.bar = None;
        self.truss = None;
        self.ledge_hang = None;
    }

    /// Seconds since something last happened.
    fn ago(&self, t: T) -> f32 {
        self.clock[t as usize]
    }
    fn mark(&mut self, t: T) {
        self.clock[t as usize] = 0.0;
    }
    /// Make sure something no longer counts as recent.
    fn forget(&mut self, t: T) {
        self.clock[t as usize] = LONG_AGO;
    }

    fn enter(&mut self, s: MoveState) {
        if self.state != s {
            self.state = s;
            self.state_t = 0.0;
        }
    }

    fn trick(&mut self, t: Trick) {
        self.flow.add(t);
        self.events.push(MoveEvent::Trick(t));
    }

    /// What the stim multiplies speed by right now.
    fn stim(&self, tune: &Tuning) -> f32 {
        if self.overdrive > 0.0 { tune.overdrive_speed } else { 1.0 }
    }

    fn run_cap(&self, tune: &Tuning) -> f32 {
        let reborn = if self.is_reborn() { self.reborn_flow * 4.2 } else { 0.0 };
        (tune.run_speed + reborn + tune.flow_speed * self.flow.tier as f32) * self.stim(tune) * self.vigor
    }

    /// Advance one fixed tick.
    pub fn step(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        self.yaw = input.yaw;
        self.pitch = input.pitch;
        self.state_t += dt;
        self.clock.iter_mut().for_each(|t| *t += dt);
        self.stride.1 += dt;
        if let Some(keys) = input.wish.try_normalize() {
            if self.keys != Vec2::ZERO && self.keys.dot(keys) < 0.5 {
                self.mark(T::Keys);
            }
            self.keys = keys;
        }
        // What is worn is what counts, always: in Reborn mode use fixed neutral baseline
        // (zero Legacy glove tier scaling) and forced contextual Auto vaulting.
        if self.is_reborn() {
            // Fixed neutral baseline — ZERO Legacy glove scaling! Reborn's own Drifter/Climber
            // gloves are applied strictly inside `reborn.rs` / `walls.rs`.
            self.perks = REBORN_PERKS;
            self.vault_control = VaultControl::Auto;
            self.flow.best = crate::loadout::FLOW as f32;
            self.wcb_charges = 0;
            let limit = self.reborn_wallrun_limit().saturating_sub(1);
            self.spare_runs = self.spare_runs.map(|s| s.min(limit));
        } else {
            self.perks = self.loadout.perks(self.level);
            self.flow.best = self.loadout.flow(self.level) as f32;
            // Gloves changed on the way down take their extras with them.
            self.wcb_charges = self.wcb_charges.min(self.perks.boosts);
            self.spare_runs = self.spare_runs.map(|s| s.min(self.perks.runs - 1));
        }
        self.stow_kit();
        for t in [&mut self.slide_cd, &mut self.long_cd, &mut self.truss_cd, &mut self.edge_coyote_t, &mut self.slide_cancel_t, &mut self.pogo_t, &mut self.grapple_bhop_t, &mut self.fan_trick_t] {
            *t = (*t - dt).max(0.0);
        }
        let jump_press = input.jump && !self.jump_was;
        if jump_press {
            self.mark(T::JumpPress);
        }
        let down_press = input.down && !self.down_was;
        if down_press {
            self.mark(T::DownPress);
        }
        if input.crouch && !self.crouch_was {
            self.mark(T::CrouchPress);
        }
        if input.quickturn {
            self.mark(T::Quickturn);
        }
        let charge_press = input.charge && !self.charge_was;
        if !self.is_reborn() {
            self.step_charge(charge_press, tune, dt);
        }
        self.charge_was = input.charge;
        self.jump_was = input.jump;
        self.down_was = input.down;
        self.crouch_was = input.crouch;
        self.crouch_spent &= input.crouch;
        if !self.is_reborn() && input.swap && !self.swap_was && self.vault_control == VaultControl::Toggle {
            self.vault_mode = if self.vault_mode == VaultMode::Monkey { VaultMode::Speed } else { VaultMode::Monkey };
            self.events.push(MoveEvent::VaultMode(self.vault_mode));
        }
        self.swap_was = input.swap;

        if self.state == MoveState::Dead {
            if self.state_t > 1.1 {
                self.respawn();
            } else {
                self.tumble(world, tune, dt);
            }
            return;
        }
        if self.pos.y < -20.0 {
            self.die();
            return;
        }

        // Never start a tick inside geometry (teleports, stance changes).
        let through = self.path.is_some_and(|p| matches!(p.kind, PathKind::Phase));
        let fix = if through { Vec3::ZERO } else { world.depenetrate(self.cap, self.pos) };
        if fix != Vec3::ZERO {
            self.pos += fix.clamp_length_max(0.6);
        }

        let (mut wish, strafe) = {
            let w = input.wish.clamp_length_max(1.0);
            let f = look_flat(self.yaw);
            let side = Vec3::new(-f.z, 0.0, f.x) * w.x;
            (f * w.y + side, side)
        };
        if self.state == MoveState::Stagger {
            wish *= 0.2;
        }
        self.wish = wish;
        self.strafe = strafe;
        self.tick_reborn_flow(wish, dt);
        self.tick_reborn_tech(input, wish, jump_press, down_press, world, features, dt);
        if self.is_reborn()
            && !self.powerslide
            && ((charge_press && !input.down && !(jump_press && input.wish.x.abs() > 0.5))
                || (down_press && self.grounded && self.speed() <= 5.2 && !input.rmb && !input.charge && !matches!(self.state, MoveState::Dead | MoveState::LedgeHang)))
        {
            self.try_reborn_dash(wish, tune);
        }

        self.step_gear(input, world, features, tune, dt);
        self.step_thrust(dt);
        self.step_rocket(world, tune, dt);
        self.step_fans(features, dt);
        if self.state == MoveState::Dead {
            return;
        }
        self.redirect(tune, dt);
        if input.interact && !self.interact_was {
            self.use_door(world, features);
        }
        self.interact_was = input.interact;
        self.rush_doors(world, features, dt);

        match self.state {
            _ if self.path.is_some() => self.step_path(input, world, tune, dt),
            MoveState::Truss => self.step_truss(input, world, tune, dt),
            MoveState::LedgeHang => self.step_ledge_hang(input, world, tune, dt),
            MoveState::SwingBar => self.step_swing_bar(input, world, tune, dt),
            MoveState::Zipline => self.step_zip(world, tune, dt),
            MoveState::Swing => {
                if self.is_reborn() {
                    self.step_reborn_yank(input, world, features, tune, dt);
                } else {
                    self.step_yank(input, world, features, tune, dt);
                }
            }
            MoveState::WallClimb => self.step_climb(input, world, tune, dt),
            MoveState::WallrunL | MoveState::WallrunR => {
                self.step_wallrun(input, world, tune, dt);
                self.reborn_wallrun_boost(world, features, dt);
            }
            MoveState::MagHang | MoveState::WallSlide => self.step_grip(input, world, tune, dt),
            MoveState::Glide => {
                self.step_glide(input, wish, world, features, tune, dt);
                self.reborn_glide_lift(dt);
            }
            MoveState::Wingsuit => self.step_wingsuit(input, wish, world, features, tune, dt),
            MoveState::Tether => {
                if self.is_reborn() {
                    self.step_reborn_swing(input, world, tune, dt);
                } else {
                    self.step_tether(input, world, tune, dt);
                }
            }
            MoveState::AxeHang => self.step_axe(input, world, tune, dt),
            MoveState::Skate if self.grounded => self.step_skate(input, world, tune, dt),
            _ if self.grounded => {
                if !self.try_truss(input, features, tune) && !self.try_reborn_slide_vault(world, tune) {
                    self.rush_doors(world, features, dt);
                    self.step_ground(input, wish, world, tune, dt);
                }
            }
            _ => self.step_air(input, wish, world, features, tune, dt),
        }

        self.late_landing(world, tune);
        self.check_pads(features, tune);
        self.check_springs(tune);
        self.settle_gear(tune);
        // A dive is over with the air it was in, and what it hurried counts no longer once
        // something has ended the fall.
        self.diving &= !self.grounded && self.path.is_none() && self.state.is_air();
        if !self.diving && (self.grounded || self.path.is_some() || !self.state.is_air() || self.vel.y >= 0.0) {
            self.dived_from = None;
        }
        self.heal(tune, dt);
        self.rest(tune, dt);
        if matches!(self.state, MoveState::Glide | MoveState::Wingsuit) {
            // Flying is part of the run, not a pause in it.
            self.flow.idle = 0.0;
        }
        if let Some((score, chain)) = self.flow.tick(dt, self.vel.length()) {
            self.events.push(MoveEvent::Banked { score, chain });
        }
        self.track_safe(world, dt);
        let solid_ground = self.grounded
            && self.riding.is_none()
            && self.path.is_none()
            && self.ground_normal.y >= WALKABLE
            && !matches!(self.state, MoveState::Dead | MoveState::Stagger | MoveState::Truss | MoveState::LedgeHang);
        self.grounded_time = if solid_ground { self.grounded_time + dt } else { 0.0 };
    }

    // --- charge ------------------------------------------------------------------

    /// One press is good for a moment, then it takes a while to come back.
    fn step_charge(&mut self, press: bool, tune: &Tuning, dt: f32) {
        self.charge_wait = (self.charge_wait - dt).max(0.0);
        if self.charge_left > 0.0 {
            self.charge_left -= dt;
            if self.charge_left <= 0.0 {
                self.spend_charge(tune);
            }
        }
        if press && self.charge_left <= 0.0 {
            if self.charge_wait <= 0.0 {
                self.charge_left = tune.charge_window;
                self.mark(T::Primed);
                self.events.push(MoveEvent::Charged);
            } else {
                self.events.push(MoveEvent::Denied(Denied::Charge));
            }
        }
    }

    /// `Charge`, then something: whether the something may use it now.
    fn primed(&self) -> bool {
        self.charge_left > 0.0
    }

    /// Used or run out: the wait begins.
    fn spend_charge(&mut self, tune: &Tuning) {
        self.charge_left = 0.0;
        self.charge_wait = tune.charge_cooldown;
    }

    /// For the bar: what is left of an active charge, 1 to 0, and how far the next
    /// one has come back, 0 to 1.
    pub fn charge_bar(&self, tune: &Tuning) -> (f32, f32) {
        ((self.charge_left / tune.charge_window).clamp(0.0, 1.0), 1.0 - (self.charge_wait / tune.charge_cooldown).clamp(0.0, 1.0))
    }

    // --- shared motion helpers -------------------------------------------------

    /// Collide-and-slide along `vel * dt`. Returns the last wall-ish hit.
    fn slide_move(&mut self, world: &impl CollisionWorld, dt: f32) -> Option<Hit> {
        let mut remaining = self.vel * dt;
        let mut planes: [Vec3; 5] = [Vec3::ZERO; 5];
        let mut n = 0;
        let mut wall = None;
        while n < planes.len() {
            let len = remaining.length();
            if len < 1e-6 {
                break;
            }
            let dir = remaining / len;
            let Some(hit) = world.cast_capsule(self.cap, self.pos, dir, len) else {
                self.pos += remaining;
                break;
            };
            self.pos += dir * hit.dist + hit.normal * GAP;
            remaining = dir * (len - hit.dist);
            if hit.normal.y.abs() < 0.5 {
                wall = Some(hit);
            }
            planes[n] = hit.normal;
            n += 1;
            // Clip against every plane touched this tick; in a crease, follow it.
            let clip = |v: Vec3| {
                let mut out = v;
                for (i, p) in planes[..n].iter().enumerate() {
                    if out.dot(*p) < 0.0 {
                        out -= *p * out.dot(*p);
                        for q in &planes[..i] {
                            if out.dot(*q) < -1e-5 {
                                let axis = p.cross(*q).normalize_or_zero();
                                out = axis * v.dot(axis);
                            }
                        }
                    }
                }
                out
            };
            remaining = clip(remaining);
            self.vel = clip(self.vel);
        }
        wall
    }

    /// Find walkable ground within `dist` below the feet.
    fn probe_ground(&self, world: &impl CollisionWorld, dist: f32) -> Option<(f32, Vec3)> {
        let hit = world.cast_capsule(self.cap, self.pos, Vec3::NEG_Y, dist)?;
        if hit.normal.y > 0.999 {
            return Some((hit.dist, hit.normal));
        }
        // On an edge the contact normal leans outward. Look at the real face, or a kerb met
        // at speed would be a ramp.
        if hit.normal.y > 0.05 {
            let inward = -flat(hit.normal).normalize_or_zero() * 0.03;
            let ray = world.cast_ray(hit.point + inward + Vec3::Y * 0.1, Vec3::NEG_Y, 0.3).filter(|r| r.dist > 0.0);
            if let Some(ray) = ray.filter(|r| r.normal.y >= WALKABLE) {
                return Some((hit.dist, ray.normal));
            }
        }
        (hit.normal.y >= WALKABLE).then_some((hit.dist, hit.normal))
    }

    fn set_stance(&mut self, world: &impl CollisionWorld, low: bool) -> bool {
        if self.cap == COILED && !self.grounded {
            return self.uncoil(world);
        }
        if low {
            self.cap = LOW;
            true
        } else if self.cap == STAND || !world.overlaps(STAND, self.pos + Vec3::Y * 0.01) {
            self.cap = STAND;
            true
        } else {
            false
        }
    }

    fn coil(&mut self) {
        // The tucked body fits inside the standing one, so this never collides.
        self.pos.y += TUCK;
        self.cap = COILED;
        self.coil_spent = true;
        self.mark(T::Coil);
        self.mark(T::Coiled);
        self.enter(MoveState::Coil);
        self.trick(Trick::Coil);
    }

    /// Put the legs back down if there is room.
    fn uncoil(&mut self, world: &impl CollisionWorld) -> bool {
        let feet = self.pos - Vec3::Y * TUCK;
        if world.overlaps(STAND, feet) {
            return false;
        }
        self.pos = feet;
        self.cap = STAND;
        true
    }

    /// Out of a coil as soon as there is room; until then the body stays tucked.
    fn legs_down(&mut self, world: &impl CollisionWorld) {
        if self.cap == COILED {
            self.uncoil(world);
        }
    }

    /// Out of a coil for something that needs the whole body: legs down, or where a
    /// floor or ledge is in their way, up onto them. False only without any room.
    fn unfold(&mut self, world: &impl CollisionWorld) -> bool {
        if self.cap != COILED || self.uncoil(world) {
            return true;
        }
        let Some(feet) = [0.4, 0.2, 0.0].into_iter().map(|d| self.pos - Vec3::Y * d).find(|p| !world.overlaps(STAND, *p)) else {
            return false;
        };
        self.pos = feet;
        self.cap = STAND;
        true
    }

    /// Down or Crouch asked for on a wall. A coil held on the way in, or tapped just as
    /// the wall was caught, is not that.
    fn wants_off(&self, input: &MoveInput) -> bool {
        let since = |t: T| self.state_t - self.ago(t) > 0.2;
        (input.down && since(T::DownPress)) || (input.crouch && since(T::CrouchPress))
    }

    /// Look for something to climb onto or over in direction `dir`.
    fn probe_ledge(&self, world: &impl CollisionWorld, dir: Vec3, reach: f32, max_h: f32) -> Option<Ledge> {
        // Start with a small upward offset so kerbs do not register as walls.
        let feet = self.pos + Vec3::Y * 0.12;
        // A tall probe finds thin platforms overhead; if what it finds cannot be
        // climbed (a lintel, say) look again at body height only.
        let tall = (max_h > 1.5).then(|| self.probe_ledge_with(world, feet, dir, reach, max_h, max_h - 0.1));
        tall.flatten().or_else(|| self.probe_ledge_with(world, feet, dir, reach, max_h, 1.0))
    }

    fn probe_ledge_with(
        &self,
        world: &impl CollisionWorld,
        feet: Vec3,
        dir: Vec3,
        reach: f32,
        max_h: f32,
        probe_h: f32,
    ) -> Option<Ledge> {
        let hit = world.cast_capsule(Capsule { height: probe_h, ..self.cap }, feet, dir, reach)?;
        let normal = flat(hit.normal).try_normalize()?;
        if hit.normal.y.abs() > 0.4 || normal.dot(dir) > -0.45 {
            return None;
        }
        let start_h = max_h + 0.35;
        let inside = hit.point - normal * 0.12;
        let from = Vec3::new(inside.x, self.pos.y + start_h, inside.z);
        let down = world.cast_ray(from, Vec3::NEG_Y, start_h)?;
        if down.dist <= 0.0 || down.normal.y < WALKABLE {
            return None;
        }
        let top = from.y - down.dist;
        let height = top - self.pos.y;
        if height > max_h || height < 0.05 {
            return None;
        }
        // It has to be the top of what was met. Behind a sheet of glass there may be a floor or
        // a table at just this height, and that is no hold for anybody.
        let over = Vec3::new(self.pos.x, top + 0.06, self.pos.z);
        if world.cast_ray(over, dir, hit.dist + self.cap.radius + 0.16).is_some_and(|h| h.normal.dot(dir) < -0.4) {
            return None;
        }
        Some(Ledge { top, normal, gap: hit.dist, thin: thickness(world, hit.point, normal, top) })
    }

    /// Start a ledge pull if there is room for the body.
    fn pull_up(&mut self, world: &impl CollisionWorld, l: Ledge, min_speed: f32) -> bool {
        if self.cap == COILED {
            self.uncoil(world);
        }
        // Straight in: platforms can be narrow.
        let into = -l.normal;
        // All the way over something thin, or just onto it if there is a wall behind.
        let Some([up, over]) = self.way_over(world, &l, into, false).or_else(|| self.way_over(world, &Ledge { thin: None, ..l }, into, false)) else {
            return false;
        };
        let exit = into * self.speed().max(min_speed);
        self.path = Some(Path { points: [up, over, over], next: 0, speed: [6.6, 6.0, 6.0], exit, kind: PathKind::Pull });
        self.cap = LOW;
        self.grounded = false;
        self.vel = exit;
        self.fall_peak = 0.0;
        self.enter(MoveState::Mantle);
        true
    }

    fn step_path(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut path) = self.path else { return };
        let mut budget = dt;
        while budget > 0.0 && path.next < path.points.len() {
            let to = path.points[path.next] - self.pos;
            let len = to.length();
            let step = (path.speed[path.next] * budget).min(len);
            if len > 1e-4 {
                self.pos += to / len * step;
            }
            budget -= step / path.speed[path.next];
            if len - step < 1e-3 {
                path.next += 1;
            }
        }
        if self.steer_vault(&mut path, input, world, tune, dt) {
            return;
        }
        if path.next < path.points.len() {
            self.path = Some(path);
            return;
        }
        self.vel = path.exit;
        self.path = None;
        self.set_stance(world, false);
        if self.is_reborn() {
            self.reborn_on_path_end(path.kind);
        }
        match path.kind {
            PathKind::Drop => {
                // From here it is a descent close to the wall.
                self.state_t = 0.0;
                self.mark(T::Dropdown);
            }
            PathKind::Spring => {
                self.refill();
                self.leave_ground();
            }
            PathKind::Phase => self.come_out(input),
            PathKind::Pull | PathKind::Vault(_) => {
                if self.state == MoveState::Vault && self.ago(T::SpeedVault) < 1.0 {
                    self.redirecting = tune.vault_turn_time;
                }
                self.mark(T::Vault);
                self.mark(T::Ground);
                self.climb_ready = true;
                self.enter(MoveState::Air);
            }
        }
    }

    // --- ground ----------------------------------------------------------------

    fn step_ground(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        self.mark(T::Ground);
        self.refill();
        self.reload();
        self.wall = None;
        self.dive = None;
        let speed = self.speed();
        // Before anything else Down might mean: over the edge, if there is one.
        if self.try_dropdown(world, tune) {
            return;
        }

        // Transitions out of the current ground state.
        #[allow(clippy::collapsible_match)] // a guard may not borrow `self` mutably
        match self.state {
            // Held through the roll, it comes out as a slide with nothing lost.
            MoveState::Roll if input.down && self.state_t > 0.24 && speed > 3.4 => self.start_slide(tune),
            MoveState::Roll if self.state_t > 0.42 => self.enter(MoveState::Run),
            MoveState::Stagger if self.state_t > 0.75 && self.pending.is_none() => self.enter(MoveState::Run),
            MoveState::Slide => {
                // Pressing Charge during a slide roll-cancels it for a flat momentum-preserving jump.
                if self.primed() && self.ago(T::Primed) < dt * 1.5 {
                    self.slide_cancel_t = 0.18;
                    if self.set_stance(world, false) {
                        self.enter(MoveState::Run);
                    }
                } else {
                    // Let go, too slow, or no legs left for it: up on the feet.
                    let up = (!input.down && self.state_t > 0.22) || self.slide_fuel <= 0.0;
                    if (up && self.set_stance(world, false)) || speed < 3.4 {
                        if !input.down && speed >= 5.0 {
                            self.slide_cancel_t = 0.18;
                        }
                        self.enter(if input.crouch { MoveState::Crouch } else { MoveState::Run });
                    }
                }
            }
            MoveState::Run | MoveState::Idle | MoveState::Air if input.down && speed > 5.2 && self.ago(T::DownPress) < 0.25 => {
                if self.is_reborn() && (input.rmb || input.charge) && speed >= 6.5 {
                    self.start_powerslide(tune);
                } else {
                    self.start_slide(tune);
                }
            }
            MoveState::Run | MoveState::Idle if input.crouch => self.enter(MoveState::Crouch),
            MoveState::Crouch if !input.crouch => {
                if self.set_stance(world, false) {
                    self.enter(MoveState::Run);
                }
            }
            _ => {}
        }
        let low = matches!(self.state, MoveState::Slide | MoveState::Roll | MoveState::Crouch);
        if !self.set_stance(world, low) && !low {
            // No headroom: stay down until there is.
            self.enter(MoveState::Crouch);
        }

        // Jumping cancels nearly everything.
        if self.is_reborn() && self.try_reborn_ground_tech(input, self.ago(T::JumpPress) < tune.buffer, world, tune) {
            return;
        }
        let can_jump = self.pending.is_none() && !(self.state == MoveState::Roll && self.state_t < 0.12);
        if self.ago(T::JumpPress) < tune.buffer && can_jump && self.try_jump(input, wish, world, tune) {
            return;
        }
        self.ground_velocity(input, wish, tune, dt);

        if self.slip_through(world, tune) {
            return;
        }
        self.ground_move(world, tune, dt);

        let speed = self.speed();
        if matches!(self.state, MoveState::Idle | MoveState::Run) {
            self.enter(if speed > 0.4 { MoveState::Run } else { MoveState::Idle });
        }
        if self.grounded && matches!(self.state, MoveState::Run) {
            self.step_dist += speed * dt;
            if self.step_dist > 1.5 + speed * 0.09 {
                self.step_dist = 0.0;
                self.events.push(MoveEvent::Step);
            }
        }
    }

    fn start_slide(&mut self, tune: &Tuning) {
        let speed = self.speed();
        let boots = self.dive.take().is_some_and(|d| d.boots);
        if self.slide_fuel < harm::SLIDE_LEAST {
            // Nothing left to slide on.
            if self.ago(T::Tired) > 0.4 {
                self.events.push(MoveEvent::Denied(Denied::Slide));
            }
            self.mark(T::Tired);
            self.vault_slide = false;
            self.enter(MoveState::Run);
            return;
        }
        if self.slide_cd <= 0.0 || boots {
            let dir = flat(self.vel).normalize_or_zero();
            let slam = if boots { 3.2 } else { 0.0 };
            self.vel += dir * self.gain(speed, tune.slide_boost + slam);
            self.trick(Trick::Slide);
        }
        self.vault_slide = false;
        self.slide_cd = 0.9;
        self.cap = LOW;
        self.enter(MoveState::Slide);
    }

    fn ground_velocity(&mut self, input: &MoveInput, wish: Vec3, tune: &Tuning, dt: f32) {
        let mut v = flat(self.vel);
        let mut speed = v.length();
        let n = self.ground_normal;
        // Downhill direction, scaled by steepness.
        let downhill = flat(n);
        match self.state {
            MoveState::Slide => {
                v += downhill * 26.0 * dt;
                speed = v.length();
                let steep = downhill.length();
                let base_friction = if steep > 0.08 && v.dot(downhill) > 0.0 { 0.5 } else { tune.slide_friction };
                let friction = if self.is_reborn() {
                    if self.powerslide && self.powerslide_t > 0.12 && steep <= 0.08 {
                        // Powerslide rapidly decays if held on flat ground!
                        14.5
                    } else {
                        base_friction * 0.45
                    }
                } else {
                    base_friction
                };
                let slowed = (speed - friction * dt).max(0.0);
                v = v.normalize_or_zero() * slowed;
                if wish.length() > 0.1 && slowed > 1.0 {
                    v = rotate_toward(v / slowed, wish.normalize(), tune.slide_steer * dt) * slowed;
                }
            }
            MoveState::Roll => {
                if wish.length() > 0.1 && speed > 1.0 {
                    v = rotate_toward(v / speed, wish.normalize(), 2.4 * dt) * speed;
                }
                // Not pushing onward digs the heels in: rolls end before edges.
                if speed > 0.5 && !input.down && wish.dot(v / speed) < 0.2 {
                    v *= (speed - 26.0 * dt).max(0.0) / speed;
                }
            }
            _ => {
                let cap = match self.state {
                    MoveState::Crouch => tune.walk_speed,
                    _ if input.walk || self.scoped => tune.walk_speed,
                    _ => self.run_cap(tune),
                } * wish.length();
                if wish.length() < 0.05 {
                    // No keys means stop, except while a speed vault carries on.
                    if self.redirecting <= 0.0 {
                        speed = (speed - 32.0 * dt).max(0.0);
                        v = v.normalize_or_zero() * speed;
                    }
                } else {
                    let dir = wish.normalize();
                    // Round on the heel: the other way at once, with the pace the legs had a
                    // moment ago. Nobody comes to a stop in between, not even while one key
                    // is let go and the next not yet down.
                    let had = if self.stride.1 < TURN_GAP { self.stride.0 } else { v };
                    if had.length() > 0.5 && had.normalize().dot(dir) < TURN_BACK {
                        v = dir * had.length().max(speed).min(cap);
                        speed = v.length();
                    }
                    // As the last tick left it, so a wall run into has taken it already.
                    self.stride = (v, 0.0);
                    if speed > 0.5 {
                        let cur = v / speed;
                        // Carve: redirect speed instead of losing it.
                        let turned = rotate_toward(cur, dir, (13.0 - speed * 0.35).max(5.5) * dt);
                        let angle = cur.dot(turned).clamp(-1.0, 1.0).acos();
                        if self.redirecting <= 0.0 {
                            speed *= 1.0 - 0.22 * angle;
                        }
                        v = turned * speed;
                    }
                    if speed < cap {
                        // Punchy off the line, then a smooth build to top speed.
                        let k = ((speed - 5.0) / (cap - 5.0).max(0.5)).clamp(0.0, 1.0);
                        let accel = if self.overdrive > 0.0 { 160.0 } else { 48.0 + (7.0 - 48.0) * k.powf(0.7) };
                        let add = accel * dt;
                        v = if speed > 0.5 { v / speed * (speed + add).min(cap) } else { v + dir * add };
                    } else {
                        // Legs cannot keep up with more than they run: only a slide
                        // carries speed. There is a moment to go into one after landing.
                        let fresh = self.ago(T::Land).min(self.ago(T::Vault)) < 0.12;
                        let bleed = match self.state {
                            MoveState::Crouch => 24.0,
                            _ if input.walk || self.scoped => 24.0,
                            _ if fresh => 0.0,
                            _ => tune.brake_least + (speed - cap) * tune.brake,
                        };
                        v = v / speed * (speed - bleed * dt).max(cap);
                    }
                }
            }
        }
        // Follow the slope.
        self.vel = v - Vec3::Y * (v.dot(n) / n.y.max(0.3));
    }

    fn ground_move(&mut self, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let before = self.pos;
        let vel = self.vel;
        let hit = self.slide_move(world, dt).is_some();
        // The round feet ride up the edge of a kerb as if it were a ramp, and at speed off
        // it. On a level floor nothing lifts them but a step.
        let ridden = !hit && self.vel.y > vel.y + 0.3;
        if hit || ridden {
            // Blocked: try again from one step height up.
            let blocked = (self.pos, self.vel);
            self.pos = before;
            let head = sweep(world, self.cap, &mut self.pos, Vec3::Y, STEP).map_or(STEP, |h| h.dist);
            self.pos.y += head;
            self.vel = vel;
            self.slide_move(world, dt);
            let landed = self.probe_ground(world, head + 0.02);
            let gained = flat(self.pos - before).length() > flat(blocked.0 - before).length() + 1e-4;
            // The rounded feet would find a hold on the edge of more than a step, and
            // slide on up from there. That takes hands.
            let toe = self.pos + flat(vel).normalize_or_zero() * (self.cap.radius + 0.05);
            let from = Vec3::new(toe.x, before.y + 1.0, toe.z);
            let tall = world.cast_ray(from, Vec3::NEG_Y, 1.0 - STEP - 0.03).is_some();
            // A ramp lifts by as much as it slopes. Anything that lifts more is an edge, be it
            // of something level or of a ramp that does not begin quite at the floor.
            let edge = |n: Vec3| {
                let (rise, way) = (blocked.1.y / flat(blocked.1).length().max(0.1), flat(blocked.1).normalize_or_zero());
                n.y > 0.999 && self.ground_normal.y > 0.999 || rise > -n.dot(way) / n.y + 0.06
            };
            match landed {
                Some((d, n)) if gained && !tall && (hit || edge(n)) => {
                    self.pos.y -= d - GAP;
                    if !hit {
                        // Up along what is there now, with nothing lost.
                        self.vel = flat(vel) - Vec3::Y * (flat(vel).dot(n) / n.y);
                    }
                }
                _ => (self.pos, self.vel) = blocked,
            }
            self.bumped(vel, tune);
        }
        // Stick to the ground over small drops and down slopes.
        let snap = 0.12 + self.speed() * dt * 1.2;
        match self.probe_ground(world, snap) {
            Some((d, n)) => {
                self.pos.y -= d - GAP;
                self.ground_normal = n;
                self.grounded = true;
            }
            None => {
                let was_powerslide = self.powerslide;
                self.grounded = false;
                self.ground_normal = Vec3::Y;
                self.fall_peak = 0.0;
                // Walking/running off a roof edge grants ~100 ms Edge Jump coyote frames!
                self.edge_coyote_t = 0.10;
                if self.is_reborn() && was_powerslide {
                    self.reborn_powerslide_ledge_cancel();
                }
                if self.state != MoveState::Roll {
                    self.set_stance(world, false);
                }
                self.enter(MoveState::Air);
            }
        }
    }

    /// Nothing held, or pushing the way the view points: free to use whatever is
    /// ahead. Holding another way means that way.
    fn onward(&self) -> bool {
        self.wish.length() < 0.1 || self.wish.dot(look_flat(self.yaw)) > 0.3
    }

    fn try_jump(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let speed = self.speed();
        let facing = look_flat(self.yaw);
        if self.late_lip(world, tune) {
            return true;
        }
        // Facing something, Up goes over it or up it, with or without a direction held.
        if self.onward() && !input.crouch && self.try_vault(facing, world, tune) {
            return true;
        }
        if self.onward() && !input.down && !input.crouch {
            if let Some(l) = self.probe_ledge(world, facing, 0.55, 2.35)
                && l.top - self.pos.y > 0.4
            {
                let h = l.top - self.pos.y;
                if h > 1.4 && self.pull_up(world, l, 5.0) {
                    self.forget(T::JumpPress);
                    self.trick(Trick::Ledge);
                    return true;
                }
            }
            if self.try_climb(input, world, tune) {
                return true;
            }
        }
        let sliding = self.state == MoveState::Slide;
        if !self.set_stance(world, false) {
            return false;
        }
        let facing_wish = if wish.length() > 0.1 { wish.normalize() } else { facing };
        let ramp = self.vel.y.max(0.0) * 0.6;
        let coiled = self.ago(T::Coil) < 1.6;
        let coil_add = if coiled { 1.0 } else { 0.0 };
        let heading = if speed > 4.0 { rotate_toward(flat(self.vel) / speed, facing_wish, 0.5) } else { facing_wish };
        let primed = self.primed();
        // Pogo bounce: Skydive -> Perfect Land -> Charge + Jump scales height & carry with impact speed.
        if primed && self.pogo_t > 0.0 {
            let pogo_v = self.pogo_speed.max(speed);
            self.pogo_t = 0.0;
            let up = (tune.high_vy + (pogo_v - 16.0).max(0.0) * 0.28).min(if self.uncapped { f32::INFINITY } else { 22.0 });
            let fwd = speed.max((pogo_v * 0.65).min(if self.uncapped { f32::INFINITY } else { 32.0 }));
            self.vel = heading * fwd + Vec3::Y * (up + ramp);
            self.spend_charge(tune);
            self.trick(Trick::Pogo);
            self.leave_ground();
            return true;
        }
        if !primed && self.edge_jump(world, heading, tune) {
            return true;
        }
        if primed && self.near_edge(world, heading, 0.9 + speed * 0.1) {
            // Charge then jump at an edge: all that an edge gives at any pace, and more.
            let from = self.off_edge_full(speed, tune);
            let target = (from + self.gain(from, tune.long_add + coil_add)).max(tune.long_min + coil_add);
            // With the stim in and Crouch held it goes twice as high.
            let leap = self.overdrive > 0.0 && input.crouch;
            // The classic arc: thirty-eight up for every eighty-five forward, as far as legs
            // can lift that.
            let up = (target * 38.0 / 85.0).clamp(tune.long_vy, tune.long_vy_max);
            self.vel = heading * target + Vec3::Y * (up + ramp) * if leap { std::f32::consts::SQRT_2 } else { 1.0 };
            self.crouch_spent |= leap;
            self.trick(if leap { Trick::StimLeap } else { Trick::LongJump });
            self.kinetic(tune);
            self.spend_charge(tune);
            self.mark(T::Charged);
            if coiled {
                self.mark(T::CoilJump);
                self.forget(T::Coil);
            }
        } else if primed {
            // Anywhere else it goes up instead.
            self.vel.y = tune.high_vy + ramp;
            self.trick(Trick::HighJump);
            self.spend_charge(tune);
        } else if sliding {
            // Speed becomes height, and the longer flight becomes distance.
            let extra = ((speed - 5.0) * tune.slide_jump).max(0.6).min(if self.uncapped { f32::INFINITY } else { tune.slide_jump_max });
            self.vel.y = tune.jump_vy + ramp + extra;
            self.trick(Trick::SlideJump);
        } else if self.slide_cancel_t > 0.0 {
            // Flat Slide-Stop / Roll-Cancel Jump: stays low while preserving >= 96% horizontal speed.
            self.slide_cancel_t = 0.0;
            self.vel.x *= 0.98;
            self.vel.z *= 0.98;
            self.vel.y = tune.jump_vy + ramp;
            self.events.push(MoveEvent::Jump);
        } else if self.grapple_bhops > 0 && self.grapple_bhop_t > 0.0 {
            // Grapple B-Hop: up to 3 chained ground hops keeping full horizontal momentum!
            self.grapple_bhops -= 1;
            self.grapple_bhop_t = 0.0;
            self.vel.y = tune.jump_vy + ramp;
            self.events.push(MoveEvent::Jump);
        } else {
            // Hopping along is running: it does not carry more than that either. What it
            // gives up is height.
            let cap = self.run_cap(tune);
            let mut lift = 0.0;
            if speed > cap && matches!(self.state, MoveState::Run | MoveState::Idle | MoveState::Crouch) {
                let over = speed - cap;
                let k = (cap + over * tune.hop_keep) / speed;
                (self.vel.x, self.vel.z) = (self.vel.x * k, self.vel.z * k);
                lift = over * tune.hop_lift;
                if !self.uncapped {
                    // Ever less for ever more speed.
                    lift = tune.hop_lift_max * (1.0 - (-lift / tune.hop_lift_max).exp());
                }
            }
            self.vel.y = tune.jump_vy + ramp + lift + if self.overdrive > 0.0 { 1.1 } else { 0.0 };
            self.events.push(MoveEvent::Jump);
        }
        self.stim_hop(tune);
        self.leave_ground();
        true
    }

    /// Whether the floor ends within `reach` in a direction.
    fn near_edge(&self, world: &impl CollisionWorld, dir: Vec3, reach: f32) -> bool {
        (0..=5).any(|k| world.cast_ray(self.pos + dir * (reach * k as f32 / 5.0) + Vec3::Y * 0.5, Vec3::NEG_Y, 1.7).is_none())
    }

    /// Tossing the stim aside and jumping in the same breath.
    fn stim_hop(&mut self, tune: &Tuning) {
        let speed = self.speed();
        if self.ago(T::StimOut) < 0.25 && speed > 5.0 {
            self.forget(T::StimOut);
            self.vel = flat(self.vel) / speed * self.kicked(tune, speed, 5.0) + Vec3::Y * (self.vel.y + 2.0);
            self.trick(Trick::StimHop);
        }
    }

    fn leave_ground(&mut self) {
        self.forget(T::JumpPress);
        self.forget(T::Ground);
        self.mark(T::Jump);
        self.grounded = false;
        self.grounded_time = 0.0;
        self.ground_normal = Vec3::Y;
        self.fall_peak = 0.0;
        self.diving = false;
        self.enter(MoveState::Air);
    }

    // --- air -------------------------------------------------------------------

    fn step_air(
        &mut self,
        input: &MoveInput,
        wish: Vec3,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        if self.late_lip(world, tune) {
            return;
        }
        // Coyote jump: ran off an edge a moment ago.
        if self.ago(T::JumpPress) < tune.buffer
            && (self.ago(T::Ground) < tune.coyote || self.edge_coyote_t > 0.0)
            && self.pending.is_none()
        {
            let heading = if wish.length() > 0.1 { wish.normalize() } else { look_flat(self.yaw) };
            if self.edge_coyote_t > 0.0 && !self.primed() && self.edge_jump(world, heading, tune) {
                self.edge_coyote_t = 0.0;
                return;
            }
            if self.ago(T::Ground) < tune.coyote && self.try_jump(input, wish, world, tune) {
                return;
            }
        }
        if self.ago(T::JumpPress) < tune.buffer && self.late_wall_jump(world, tune) {
            return;
        }
        if self.is_reborn() && self.try_reborn_air_tech(input, world, features, tune) {
            return;
        }
        if self.cap == LOW {
            self.set_stance(world, false);
        }
        if self.dive_pressed() && self.try_dive(world, tune, self.ago(T::Zip) < 0.6) {
            return;
        }
        self.dive_on(input, dt);
        if self.cap == COILED {
            self.mark(T::Coiled);
            if !input.down || self.diving || self.ago(T::Coil) > 0.9 {
                self.uncoil(world);
            }
        } else if !self.coil_spent && !self.diving && self.dive.is_none() && (self.vel.y > 0.0 || (self.is_reborn() && self.reborn_cse_t > 0.0)) && self.ago(T::DownPress) < dt * 1.5 && self.ago(T::Jump) > 0.05 && !self.about_to_land(world) {
            // Legacy Coil Dash rule: coil ONLY while rising (`vel.y > 0.0`).
            // Reborn CSE (Coil Slide Ending): allows midair Coil even with downward velocity!
            let is_cse = self.is_reborn() && self.reborn_cse_t > 0.0 && self.vel.y <= 0.0;
            self.coil();
            if self.is_reborn() {
                self.reborn_on_coil(is_cse);
            }
        }
        if self.is_reborn() && self.dropkick_t > 0.0 {
            self.enter(MoveState::Dropkick);
        } else {
            self.enter(if self.cap == COILED {
                MoveState::Coil
            } else if self.dive.is_some() {
                MoveState::Downshift
            } else if self.diving {
                MoveState::Dive
            } else if self.dropping(input, tune) {
                MoveState::Dropdown
            } else if self.ago(T::Wcb) < 0.4 && self.vel.y > 0.0 {
                MoveState::Boost
            } else if self.vel.y < -tune.skydive {
                MoveState::Skydive
            } else {
                MoveState::Air
            });
        }
        if self.slip_through(world, tune) || self.try_truss(input, features, tune) || self.try_reborn_ledge_hang(world) || self.try_swing_bar(features) || self.try_zip(world, features, tune, ZIP_REACH) {
            return;
        }
        // Down a wall: stay by it and come down gently.
        if self.state != MoveState::Dropdown
            && let Some(w) = self.wall.take()
            && self.drop_fuel <= 0.0
        {
            // Arms spent: clear of the wall, or the feet would scrape down it.
            self.vel += w.normal * 0.9;
        }
        let hug = self.hugging(input, world, tune);
        if hug.is_none() && self.state == MoveState::Dropdown && self.hung_long(tune) {
            // The wall ended before the arms did.
            self.wall = None;
            self.enter(MoveState::Air);
        }
        let mut wish = wish;
        if let Some(w) = hug {
            wish -= w.normal * wish.dot(w.normal).max(0.0);
            self.vel -= w.normal * (self.vel.dot(w.normal) + 1.0);
        }
        if self.ago(T::Pushed) < 0.6 {
            wish = self.settle(wish);
        }
        if self.ago(T::Pushed) < 1.2 && wish.length() < 0.05 {
            // Hands off the keys after a boost: up along the wall and nowhere else.
            let keep = (-2.6 * dt).exp();
            (self.vel.x, self.vel.z) = (self.vel.x * keep, self.vel.z * keep);
        }
        // A dive goes where it was going; a forward one or Cyber Leg can be steered in midair.
        if let Some(d) = self.dive {
            let speed = self.speed();
            if (d.mode == DownshiftMode::New || self.loadout.hip == HipGear::CyberLeg) && speed > 1.0 && wish.length() > 0.1 {
                let rate = if self.loadout.hip == HipGear::CyberLeg { 3.2 } else { 1.8 };
                let v = rotate_toward(flat(self.vel) / speed, wish.normalize(), rate * dt) * speed;
                (self.vel.x, self.vel.z) = (v.x, v.z);
            }
            wish = Vec3::ZERO;
        }
        self.finish_hop(input, tune, dt);

        self.air_steer(input, wish, tune, dt);
        self.air_drag(tune, dt);

        if (self.state == MoveState::Skydive || self.diving && self.vel.y < -tune.skydive) && wish.length() > 0.1 {
            // Lying on the air there is something to push against.
            let want = wish.normalize() * self.speed().max(tune.skydive_drift);
            let v = flat(self.vel) + (want - flat(self.vel)).clamp_length_max(20.0 * dt);
            (self.vel.x, self.vel.z) = (v.x, v.z);
        }

        let facing = look_flat(self.yaw);
        let forward = self.wish.dot(facing) > 0.3;
        // A press beside a wall is for running along it, if that can still be done.
        let pressed = self.ago(T::JumpPress) < 0.2;
        let said = self.events.len();
        // A fall that a winch has only turned is not over: hands find nothing to hold.
        let owing = self.hook_debt;
        // Except in Speed mode with the edge of the roof already at the hands.
        if pressed && self.deck.is_none() && !owing && self.lip_at_hand(world, tune) && self.try_lip(world, tune) {
            return;
        }
        if pressed && self.deck.is_none() && self.try_wallrun(world, tune) {
            return;
        }
        // Skydive Speedvault: allow vaulting straight out of a skydive in Speed mode,
        // cancelling fall damage and preserving forward momentum!
        if self.state == MoveState::Skydive && self.vault_mode == VaultMode::Speed && self.deck.is_none() && !owing {
            let way = flat(self.vel).normalize_or(facing);
            if self.try_vault(way, world, tune) {
                self.fall_over();
                return;
            }
        }
        // Over whatever is ahead, if Up was pressed for it. A hook also catches edges
        // the view is not on.
        if self.deck.is_none() && !owing && (self.onward() || self.perks.vault_hook) {
            let way = if self.perks.vault_hook { flat(self.vel).normalize_or(facing) } else { facing };
            if self.try_vault(way, world, tune) {
                return;
            }
        }
        // The edge of a roof beside, above or just below: over it the same way.
        if self.deck.is_none() && !owing && self.try_lip(world, tune) {
            // That an arm is spent is no news to somebody already going over the top.
            let mut k = 0;
            self.events.retain(|e| {
                k += 1;
                k <= said || !matches!(e, MoveEvent::Denied(_))
            });
            return;
        }
        // Nothing grabs an edge by itself while it is being dropped from.
        let fresh = self.ago(T::JumpPress) < 0.2;
        if self.deck.is_some() {
            // On the board, nothing is grabbed on the way.
        } else if self.dive.is_some() && self.onward() {
            if input.jump && !pressed && self.try_wallrun(world, tune) {
                return;
            }
        } else if self.onward() && !owing {
            // Ledge first, then climb, then wallrun: whichever fits. Without a
            // direction held it takes Up to say so.
            if self.ago(T::Kick) > 0.12 && (hug.is_none() || fresh) && (forward || input.jump) {
                // A foot can go on something at any point of a jump, hands only
                // once it slows down, and only with Up down.
                if self.try_spring(wish, input, world, tune) {
                    return;
                }
                if self.vel.y < 5.5
                    && (input.jump || fresh)
                    && let Some(l) = self.probe_ledge(world, facing, 0.38, 2.3)
                    && l.top - self.pos.y > 0.3
                    && self.pull_up(world, l, 5.0)
                {
                    self.trick(Trick::Ledge);
                    return;
                }
            }
            if (input.jump || fresh) && (self.try_climb(input, world, tune) || (!pressed && self.try_wallrun(world, tune))) {
                return;
            }
        }

        if hug.is_some() {
            self.hold_on(input, tune, dt);
        }
        // Gravity, integrated with the midpoint rule for accurate arcs.
        let g = if self.vel.y > 0.0 { tune.gravity_up } else { tune.gravity_down } * match hug {
            Some(_) if self.loadout.left == LeftGear::Clamp => 0.2,
            Some(_) => 0.45,
            // A bounce hangs in the air for a moment, speed and all.
            None if self.ago(T::Mag) < tune.mag_hold && self.vel.y < 6.0 && !self.diving => 0.35,
            None => 1.0,
        } + self.plunge(tune);
        let top = match self.state {
            MoveState::Skydive => tune.skydive_flat + (tune.skydive_dive - tune.skydive_flat) * (-self.pitch / 1.2).clamp(0.0, 1.0),
            MoveState::Dive => tune.skydive_dive,
            _ => tune.terminal,
        };
        // Spreading out again slows a dive, but not at once.
        let vy = if self.uncapped { self.vel.y - g * dt } else { (self.vel.y - g * dt).max(-top).min((self.vel.y + 30.0 * dt).max(-top)) };
        self.vel.y = (self.vel.y + vy) * 0.5;
        let fall_before = -vy;
        // Pre-collision glass shatter sweep right before solid wall resolution so jumping,
        // dashing, vaulting, wallkicking, or swinging into glass breaks it on the first tick!
        self.rush_doors(world, features, dt);
        let applied = self.vel;
        let before = self.pos;
        let touched = self.slide_move(world, dt);
        let hit = touched.is_some();
        if let Some(h) = touched {
            // Phase Sword timed Wall Parry: deflect high-speed wall impact into burst speed + lift!
            if self.loadout.back == BackGear::Sword && self.ago(T::WallParry) < 0.22 && flat(applied).length() >= 12.0 {
                let n = flat(h.normal).normalize_or(Vec3::Z);
                let along = (flat(applied) - n * flat(applied).dot(n)).normalize_or(look_flat(self.yaw));
                let boost = (flat(applied).length() * 1.08 + 3.0).min(self.top_speed(tune));
                self.vel = (along * 0.78 + n * 0.62).normalize() * boost + Vec3::Y * 7.5;
                self.fall_over();
                self.forget(T::WallParry);
                self.wait_back(tune.phase_cd * 0.6);
                self.events.push(MoveEvent::Parry(h.point));
                self.trick(Trick::WallParry);
            }
            self.bumped(applied, tune);
            // Feet against the rim of something flat on top: that is scraping over it.
            let rim = || world.cast_ray(h.point - flat(h.normal).normalize_or_zero() * 0.1 + Vec3::Y * 0.4, Vec3::NEG_Y, 0.5).is_some_and(|r| r.dist > 0.0 && r.normal.y > WALKABLE);
            if h.point.y - self.pos.y < self.cap.radius && self.ago(T::Bump) == 0.0 && rim() {
                self.mark(T::Scraped);
            }
        }
        if hit && applied.y <= 1.0 && self.cap != COILED && self.step_onto(before, applied, world, dt) {
            self.fall_peak = self.fall_peak.max(fall_before);
            self.mark(T::Scraped);
            self.land(self.ground_normal, features, input, tune, world);
            return;
        }
        if (self.vel.y - applied.y).abs() < 1e-4 {
            self.vel.y = vy;
        }
        self.fall_peak = self.fall_peak.max(fall_before);

        if self.vel.y <= 0.5
            && self.ago(T::Pad) > 0.1
            && let Some((d, n)) = self.probe_ground(world, 0.04)
        {
            self.pos.y -= d - GAP;
            self.land(n, features, input, tune, world);
        }
    }

    /// Coming down a hand's breadth short of a roof is a step up, as it is on foot.
    /// Anything higher takes hands, and Up.
    fn step_onto(&mut self, before: Vec3, vel: Vec3, world: &impl CollisionWorld, dt: f32) -> bool {
        let blocked = (self.pos, self.vel);
        self.pos = before;
        let head = sweep(world, self.cap, &mut self.pos, Vec3::Y, STEP).map_or(STEP, |h| h.dist);
        self.pos.y += head;
        self.vel = flat(vel);
        self.slide_move(world, dt);
        // Far enough over the edge to stand on it.
        let way = flat(vel).normalize_or_zero();
        let inside = self.pos + way * (self.cap.radius + 0.05) + Vec3::Y * 0.1;
        if flat(self.pos - before).length() > flat(blocked.0 - before).length() + 1e-4
            && world.cast_ray(inside, Vec3::NEG_Y, head + 0.15).is_some_and(|h| h.dist > 0.0 && h.normal.y > WALKABLE)
            && let Some((d, n)) = self.probe_ground(world, head + 0.02)
        {
            self.pos.y -= d - GAP;
            self.ground_normal = n;
            return true;
        }
        (self.pos, self.vel) = blocked;
        false
    }

    /// Keys in the air. Speed there is turns to where they point without losing any;
    /// against the flight they brake; and from nothing they build up to a jog, never
    /// more, so only moves make speed.
    fn air_steer(&mut self, input: &MoveInput, wish: Vec3, tune: &Tuning, dt: f32) {
        let amount = wish.length().min(1.0);
        // Out of a speed vault the view alone steers, and does it already.
        if amount < 0.05 || (self.redirecting > 0.0 && input.wish.y > 0.1) {
            return;
        }
        let dir = wish.normalize();
        let stim = self.stim(tune);
        // Just off a wall the push away from it comes first: a little longer while
        // the keys only repeat what they said then, hardly at all once they or the
        // view ask for something new.
        if self.ago(T::Kick) < dt * 1.5 {
            self.kick_wish = dir;
        }
        let kicked = self.ago(T::Kick);
        // A climb boost goes straight up: nothing to keep apart there.
        let same = self.ago(T::Pushed) > kicked + 0.01 && self.kick_wish.dot(dir) > 0.96;
        let grip = if same { (kicked - 0.35) / 0.3 } else { (kicked - 0.12) / 0.2 }.clamp(0.0, 1.0) * stim * amount;
        let mut v = flat(self.vel);
        let mut speed = v.length();
        if speed > 1.0 {
            // Looking round with the keys still forward steers, however far; pulling
            // back on them brakes.
            // Turning back to a wall just left is a return, not a wide curve, and so is a key
            // pressed for it.
            let back = self.ago(T::LastRun) < 0.9 || self.ago(T::Pushed) < 0.6 || self.ago(T::Keys) < 0.3;
            if v.dot(dir) < -0.3 * speed && (input.wish.y < 0.1 || back) {
                // Out of a dash it brakes down to what legs can turn, and from there it is
                // the other way at once: never slowly through nothing. Some of the pace goes
                // with it, which the keys make good in a tenth of a second, so that tapping
                // to and fro still brakes for a landing.
                let most = self.run_cap(tune) * 1.05;
                if speed > most {
                    speed = (speed - tune.air_control * 1.6 * grip * dt).max(0.0);
                    v = v.normalize() * speed;
                }
                if speed <= most && grip >= 0.5 * amount {
                    speed = speed.min(most * amount) * AIR_TURN;
                    v = dir * speed;
                }
            } else {
                // Faster flight takes a wider curve.
                let turn = tune.air_strafe_turn * (13.0 / speed).clamp(0.45, 1.0);
                v = rotate_toward(v / speed, dir, turn * grip * dt) * speed;
            }
        }
        // Down along a wall there is less to push off from.
        let pace = if self.state == MoveState::Dropdown { 6.0 } else { tune.air_speed } * stim * amount * self.vigor;
        let limit = speed.max(pace);
        let short = (pace - v.dot(dir)).max(0.0);
        // Pushing sideways or on, never against what the turn above is keeping.
        if speed < pace || v.dot(dir) >= 0.0 {
            v += dir * short.min(tune.air_control * grip * dt);
        }
        v = v.clamp_length_max(limit);
        (self.vel.x, self.vel.z) = (v.x, v.z);
    }

    /// A wall jump pressed in midair: out of a climb or wallrun that has only just
    /// ended, or off whatever wall is behind.
    fn late_wall_jump(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if self.ago(T::Climb) < CLIMB_GRACE
            && self.hands_hold()
            && let Some(w) = self.last_climb
        {
            return self.climb_jump(w, tune);
        }
        // Turned round after a run: that is for the other arm, not a kick.
        if self.ago(T::LastRun) < 0.9 && !self.arm_used(1 - self.run_side) && self.onward() && self.try_wallrun(world, tune) {
            return true;
        }
        if self.try_slj(world, tune) {
            return true;
        }
        if self.ago(T::Wallrun) < 0.16
            && let Some(w) = self.run_wall
        {
            self.run_exit(w, tune);
            return true;
        }
        false
    }

    /// Falling onto something within the next moment: Down now means a roll, not
    /// a coil.
    fn about_to_land(&self, world: &impl CollisionWorld) -> bool {
        let debt = (self.thrust_fall_debt || self.hook_debt) && self.vel.y < -0.5;
        let reach = 0.3 + (-self.vel.y).max(if debt { 12.0 } else { 0.0 }) * 0.25;
        (self.vel.y < -ROLL_FROM || debt) && world.cast_ray(self.pos + Vec3::Y * 0.3, Vec3::NEG_Y, reach).is_some()
    }

    fn land(&mut self, normal: Vec3, features: &Features, input: &MoveInput, tune: &Tuning, world: &impl CollisionWorld) {
        let raw = self.fall_peak;
        self.hook_debt = false;
        self.thrust_fall_debt = false;
        let impact = self.judged(self.pos.y, raw, tune);
        self.fall_peak = 0.0;
        self.grounded = true;
        self.ground_normal = normal;
        self.mark(T::Ground);
        self.mark(T::Land);
        if self.grapple_bhops > 0 {
            self.grapple_bhop_t = 0.18;
        }
        self.vel.y = 0.0;
        if self.ago(T::SpeedVault) > self.vault_slide_for {
            self.vault_slide = false;
        }
        // Skimmed in just over the edge of a roof: Up may still be on its way for it.
        let behind = self.pos - flat(self.vel).normalize_or_zero() * 0.9 + Vec3::Y * 0.5;
        if raw < 6.0 && self.speed() > 5.0 && world.cast_ray(behind, Vec3::NEG_Y, 2.5).is_none() {
            self.mark(T::Scraped);
        }
        if features.pad_at(self.pos).is_some() {
            // The pad will throw us before anything else matters.
            return;
        }
        if features.pool_at(self.pos).is_some() {
            self.reborn_pool_splash();
            return;
        }
        if features.mat_at(self.pos).is_some() {
            if raw > 9.0 {
                self.events.push(MoveEvent::MatLanding);
            }
            self.enter(MoveState::Run);
            return;
        }
        self.events.push(MoveEvent::Land { impact: raw });
        // Speed held back over an edge comes out where the player runs next.
        if self.carry > self.speed() && self.ago(T::Dropdown) < 1.5 && self.wish.length() > 0.3 {
            self.vel = self.wish.normalize() * self.carry;
        }
        let honest = self.honest_fall(raw, tune);
        if self.parried(honest, tune) || self.ride_on(honest, tune) {
            return;
        }
        if let Some(d) = self.dive {
            if d.boots {
                // The boots take the hit; momentum goes straight into a slide.
                if self.speed() > 4.0 {
                    self.start_slide(tune);
                } else {
                    self.enter(MoveState::Run);
                }
                return;
            }
            if (input.down || self.ago(T::DownPress) < tune.roll_window) && impact <= tune.safe_impact {
                // Down on the way in: roll, then slide, with nothing lost.
                if self.speed() > 3.4 {
                    self.start_roll(flat(self.vel), world);
                } else {
                    self.set_stance(world, true);
                    self.enter(MoveState::Crouch);
                }
                return;
            }
        }
        let lead = self.ago(T::DownPress);
        if lead < tune.roll_window && impact > ROLL_FROM {
            self.roll_out(flat(self.vel), impact, lead, tune, world);
        } else if impact > tune.safe_impact {
            self.pending = Some((flat(self.vel), impact));
            self.enter(MoveState::Stagger);
        } else if (input.down || (self.vault_slide && self.ago(T::DownPress) < 0.75)) && self.speed() > 5.2 {
            self.start_slide(tune);
        } else {
            self.enter(MoveState::Run);
        }
    }

    fn start_roll(&mut self, vel: Vec3, world: &impl CollisionWorld) {
        // Horizontal speed survives, plus a touch extra for the timing.
        self.vel = vel + vel.normalize_or_zero() * 0.6;
        self.forget(T::DownPress);
        self.set_stance(world, true);
        self.enter(MoveState::Roll);
        self.trick(Trick::Roll);
    }

    /// A hard landing is judged a few frames late so a roll pressed just after
    /// touching down still counts.
    fn late_landing(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        let Some((vel, impact)) = self.pending else { return };
        if self.ago(T::DownPress) < self.state_t {
            self.pending = None;
            let late = self.ago(T::DownPress) - self.state_t;
            self.roll_out(vel, impact, late, tune, world);
        } else if self.state_t >= tune.roll_late {
            self.pending = None;
            self.vel = vel * 0.22;
            self.flow.reset();
            let damage = self.fall_damage(impact, 0.0, tune);
            self.take_blow(damage);
        }
    }

    fn die(&mut self) {
        self.health = 0.0;
        self.vel = Vec3::ZERO;
        self.pending = None;
        self.path = None;
        self.let_loose();
        self.overdrive = 0.0;
        (self.deck, self.deck_armed, self.can, self.line_start, self.scoped) = (None, false, None, None, false);
        self.flow.reset();
        self.enter(MoveState::Dead);
        self.events.push(MoveEvent::Died);
    }

    // --- pads, cables, gear ------------------------------------------------------

    fn check_pads(&mut self, features: &Features, tune: &Tuning) {
        if self.ago(T::Pad) < 0.3 || self.vel.y > 1.0 || matches!(self.state, MoveState::Dead | MoveState::Zipline) {
            return;
        }
        let Some(pad) = features.pad_at(self.pos) else { return };
        let push = flat(pad.launch);
        self.pos.y = self.pos.y.max(pad.pos.y + 0.03);
        let dash = self.primed();
        if dash {
            // Charging into a pad bends the launch forward.
            self.spend_charge(tune);
            let v = self.speed().max(push.length());
            self.vel = look_flat(self.yaw) * (v + self.gain(v, pad.launch.y * 0.42)) + Vec3::Y * pad.launch.y * 0.55;
        } else if push.length() > 0.5 {
            // Directional pads aim: line the run up with the pad and guarantee
            // its designed speed, so the landing spot is dependable.
            self.vel = pad.launch;
        } else {
            self.vel.y = pad.launch.y;
        }
        self.path = None;
        self.pending = None;
        self.dive = None;
        self.refill();
        self.reload();
        self.leave_ground();
        self.mark(T::Pad);
        self.trick(if dash { Trick::SpringboardDash } else { Trick::Springboard });
    }

    /// The cable nearest to the hands, whether somebody set it, and how far along.
    fn line_near(&self, features: &Features, reach: f32) -> Option<(Zipline, bool, f32)> {
        let hands = self.pos + Vec3::Y * ZIP_HANG;
        let city = features.zip_near(hands, reach).map(|(i, t, d)| (features.zips[i], false, t, d));
        let placed = self.lines.iter().chain(&self.other_lines).map(|z| {
            let t = (hands - z.a).dot(z.dir()).clamp(0.0, z.length());
            (*z, true, t, hands.distance(z.a + z.dir() * t))
        });
        placed.filter(|l| l.3 < reach).chain(city).min_by(|a, b| a.3.total_cmp(&b.3)).map(|l| (l.0, l.1, l.2))
    }

    /// Hands on a cable within `reach`: one of the city's, or one somebody set.
    fn try_zip(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning, reach: f32) -> bool {
        if self.ago(T::Zip) < 0.7 {
            return false;
        }
        let Some((line, placed, t)) = self.line_near(features, reach) else {
            return false;
        };
        // Uphill takes a run at it, a Legacy Mag Rail, or Reborn Cable Glider.
        let rail = self.loadout.left == LeftGear::MagRail
            || (self.is_reborn() && self.reborn_loadout.cable == crate::loadout::RebornCable::CableGlider);
        let along = look_dir(self.yaw, self.pitch).dot(line.dir());
        let mut sign = if along < if placed { 0.0 } else { -0.1 } { -1.0 } else { 1.0 };
        // Uphill takes a run at it, or a rail. Without either it goes down at once.
        let pace = self.vel.dot(line.dir() * sign);
        if line.dir().y * sign > LEVEL && pace < 3.0 && !rail {
            sign = -sign;
        }
        if (if sign < 0.0 { t } else { line.length() - t }) < 3.0 {
            return false;
        }
        // Any cable stops a fall, and all of the fall goes through the arms: it hurts as
        // much as the ground would, and kills as surely, unless hands were made ready for it
        // with Down just before.
        let fall = self.falling(tune);
        let deadly = fall > tune.deep_fall;
        let jolt = self.softened(fall.max(0.0), tune);
        let torn = jolt > tune.safe_impact && self.ago(T::DownPress) > CATCH;
        if self.cap == COILED {
            self.uncoil(world);
        }
        let dir = line.dir() * sign;
        let least = if dir.y > LEVEL && !rail { 0.0 } else { 8.0 };
        self.zip = Some(ZipRide { line, placed, t, sign, speed: self.vel.dot(dir).clamp(least, 24.0) });
        self.fall_over();
        self.shed_dive(tune);
        self.deck = None;
        self.climb_ready = true;
        self.reload();
        self.enter(MoveState::Zipline);
        if torn {
            self.events.push(MoveEvent::Denied(Denied::Catch));
            self.flow.reset();
            let damage = self.fall_damage(jolt, 0.0, tune);
            self.take_blow(damage);
            return true;
        }
        self.trick(if deadly { Trick::ZipCancel } else { Trick::Zipline });
        true
    }

    fn step_zip(&mut self, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut ride) = self.zip else {
            self.enter(MoveState::Air);
            return;
        };
        let z = ride.line;
        let powered = self.loadout.left == LeftGear::MagRail
            || (self.is_reborn() && self.reborn_loadout.cable == crate::loadout::RebornCable::CableGlider);
        if powered {
            // Magnets / Cable Glider motor drive uphill or downhill smoothly!
            let goal_spd = if self.is_reborn() {
                if z.dir().y * ride.sign > LEVEL { 25.5 } else { 29.0 }
            } else {
                tune.zip_rail
            };
            let off = goal_spd - ride.speed;
            ride.speed += off.clamp(-6.0 * dt, 28.0 * dt);
            if self.is_reborn() && self.state_t < dt * 2.0 {
                self.trick(Trick::CableBoost);
            }
        } else if z.dir().y * ride.sign > LEVEL {
            // Uphill there is only the run-up. Used up, it goes back down.
            ride.speed -= (z.dir().y * ride.sign * 12.0 + 0.3) * dt;
            if ride.speed <= 0.0 {
                (ride.sign, ride.speed) = (-ride.sign, 0.0);
            }
        } else {
            ride.speed += (7.0 - z.dir().y * ride.sign * 14.0) * dt;
            if ride.placed && z.dir().y.abs() <= LEVEL {
                // Level ones still get there.
                ride.speed = ride.speed.max(7.0);
            }
        }
        let dir = z.dir() * ride.sign;
        let max_zip = if self.is_reborn() && self.reborn_loadout.cable == crate::loadout::RebornCable::CableGlider {
            29.0
        } else {
            tune.zip_speed
        };
        ride.speed = ride.speed.min(max_zip.max(ride.speed - 6.0 * dt));
        // Brake into the end post so the landing stays on the roof.
        let left = |t: f32| if ride.sign > 0.0 { z.length() - t } else { t };
        ride.speed = ride.speed.min(11.0 + left(ride.t).max(0.0) * 0.8);
        ride.t += ride.speed * ride.sign * dt;
        let target = z.a + z.dir() * ride.t - Vec3::Y * ZIP_HANG;
        // Ease onto the cable instead of snapping.
        let k = if self.state_t < 0.15 { 1.0 - (-24.0 * dt).exp() } else { 1.0 };
        let offset = target - self.pos;
        let along = dir * ride.speed * dt;
        let delta = along + (offset - along) * k;
        let len = delta.length();
        self.vel = dir * ride.speed;
        let mut done = left(ride.t) <= 1.3;
        if len > 1e-5 {
            let d = delta / len;
            match sweep(world, self.cap, &mut self.pos, d, len) {
                // Feet on a floor under the cable: skim along it.
                Some(h) if h.normal.y > WALKABLE => {
                    self.pos += d * h.dist + h.normal * GAP;
                    let rest = delta - d * h.dist;
                    let rest = rest - h.normal * rest.dot(h.normal);
                    let (way, len) = (rest.normalize_or_zero(), rest.length());
                    if len > 1e-5 {
                        let free = sweep(world, self.cap, &mut self.pos, way, len).map_or(len, |h| h.dist);
                        self.pos += way * free;
                        done |= free < len * 0.3;
                    }
                }
                Some(h) => {
                    self.pos += d * h.dist;
                    // The edge of a roof at shin height: legs up and over it.
                    let over = [0.3, 0.6, 0.9].into_iter().map(|up| self.pos + Vec3::Y * up).find(|p| !world.overlaps(self.cap, *p) && world.cast_capsule(self.cap, *p, flat(dir).normalize_or(dir), 0.6).is_none());
                    match over {
                        Some(p) if ride.placed => self.pos = p,
                        _ => done |= h.normal.dot(dir) < -0.5,
                    }
                }
                None => self.pos += delta,
            }
        }
        self.zip = Some(ride);
        if self.dive_pressed() && self.state_t > 0.15 {
            // Straight off the cable and down.
            let v = flat(self.vel);
            self.zip = None;
            self.mark(T::Zip);
            self.leave_ground();
            self.vel = v;
            if self.try_dive(world, tune, true) {
                return;
            }
        }
        let hop = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.15;
        if hop || done {
            self.zip = None;
            self.mark(T::Zip);
            self.vel = flat(dir * ride.speed) * if hop { 1.0 } else { 0.85 } + Vec3::Y * if hop { 7.2 } else { 3.4 };
            self.leave_ground();
        }
    }

    // --- upkeep ----------------------------------------------------------------

    fn heal(&mut self, tune: &Tuning, dt: f32) {
        // The stim goes on mending what it mended when it went in.
        if self.overdrive > 0.0 {
            self.health = (self.health + 40.0 * dt).min(100.0);
        } else {
            // Ducked down it goes faster, and begins sooner.
            let (after, rate) = if self.catching_breath() { (tune.heal_after_low, tune.heal_low) } else { (tune.heal_after, 1.0) };
            if self.ago(T::Hurt) > after {
                self.health = (self.health + tune.heal_rate * rate * dt).min(100.0);
            }
        }
        // Hurt legs are slow legs, until they are better.
        let want = 1.0 - tune.limp * (1.0 - self.health / 100.0).clamp(0.0, 1.0);
        self.vigor += (want - self.vigor) * (1.0 - (-7.0 * dt).exp());
    }

    /// Remember the last solid footing, well away from edges.
    fn track_safe(&mut self, world: &impl CollisionWorld, dt: f32) {
        let steady = self.grounded && matches!(self.state, MoveState::Idle | MoveState::Run) && self.ground_normal.y > 0.97;
        self.safe_t = if steady { self.safe_t + dt } else { 0.0 };
        if self.lock_safe || self.safe_t < 0.2 || self.pos.y < 2.0 || self.riding.is_some() {
            return;
        }
        self.safe_t = 0.0;
        let solid = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .iter()
            .all(|o| world.cast_ray(self.pos + *o * 0.9 + Vec3::Y * 0.4, Vec3::NEG_Y, 0.8).is_some());
        if solid && !world.overlaps(STAND, self.pos + Vec3::Y * 0.03) {
            self.safe_pos = self.pos + Vec3::Y * 0.03;
            self.safe_yaw = self.yaw;
        }
    }
}
