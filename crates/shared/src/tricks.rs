//! Named techniques and the combo meter they feed.

use serde::{Deserialize, Serialize};

/// What the HUD move feed colours a technique by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    /// Everyday movement.
    Basic,
    /// Links that keep a chain alive.
    Link,
    /// Converts energy into speed.
    Dash,
    /// Needs equipment.
    Gear,
}

macro_rules! tricks {
    ($($(#[$doc:meta])* $name:ident, $label:literal, $points:literal, $grade:ident;)*) => {
        /// Named tricks: these feed the combo meter and the HUD move feed.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Trick { $($(#[$doc])* $name),* }

        impl Trick {
            pub fn label(self) -> &'static str {
                match self { $(Self::$name => $label),* }
            }
            /// Worth on the flow meter when fresh.
            pub fn points(self) -> f32 {
                match self { $(Self::$name => $points),* }
            }
            pub fn grade(self) -> Grade {
                match self { $(Self::$name => Grade::$grade),* }
            }
        }
    };
}

tricks! {
    Vault, "MONKEY VAULT", 16.0, Basic;
    /// Up held on the way over: a kick off the top.
    MonkeyHop, "MONKEY HOP", 22.0, Link;
    Ledge, "LEDGE", 13.0, Basic;
    WallClimb, "WALL CLIMB", 13.0, Basic;
    Slide, "SLIDE", 13.0, Basic;
    Dropdown, "DROPDOWN", 16.0, Basic;
    Springboard, "SPRINGBOARD", 19.0, Basic;
    Zipline, "ZIPLINE", 19.0, Basic;
    HighJump, "HIGH JUMP", 12.0, Basic;
    /// A climb boost that came too late.
    Failboost, "FAILBOOST", 6.0, Basic;
    /// Midair leg tuck.
    Coil, "COIL", 12.0, Link;
    /// Static long jump: off a wall behind the back.
    Slj, "SLJ", 21.0, Link;
    LongJump, "LONG JUMP", 25.0, Link;
    Wallrun, "WALLRUN", 25.0, Link;
    WallKick, "WALL KICK", 28.0, Link;
    Roll, "ROLL", 25.0, Link;
    SlideJump, "SLIDE JUMP", 22.0, Link;
    Downshift, "DOWNSHIFT", 30.0, Link;
    /// Downshift out of a coil: heavier, and nearly straight down.
    Downslam, "DOWNSLAM", 26.0, Link;
    Wcb, "WCB", 36.0, Link;
    DoubleWcb, "DOUBLE WCB", 48.0, Link;
    /// Turned round on one wall: the other arm runs back along it.
    DoubleWallrun, "DOUBLE WALLRUN", 34.0, Link;
    SpeedVault, "SPEED VAULT", 30.0, Dash;
    WallrunDash, "WALLRUN DASH", 32.0, Dash;
    /// Out of a charged jump, or a forward downshift, onto the wall and off again.
    ChargedDash, "CHARGED DASH", 46.0, Dash;
    DownshiftDash, "DOWNSHIFT DASH", 48.0, Dash;
    DoubleWallrunDash, "DOUBLE WALLRUN DASH", 46.0, Dash;
    CoilDash, "COIL DASH", 50.0, Dash;
    DropDash, "DROP DASH", 52.0, Dash;
    SpringboardDash, "SPRINGBOARD DASH", 42.0, Dash;
    /// Speed vaults straight out of a dash.
    DropdownDash, "DROPDOWN VAULT DASH", 62.0, Dash;
    CoilVaultDash, "COIL VAULT DASH", 56.0, Dash;
    MagBounce, "MAG BOUNCE", 26.0, Gear;
    MagDash, "MAG DASH", 40.0, Gear;
    /// Climb boost straight into a bounce.
    MagBoost, "MAG BOOST", 46.0, Gear;
    /// Static long jump straight into a bounce.
    MagJump, "MAG JUMP", 42.0, Gear;
    MagVaultDash, "MAG VAULT DASH", 50.0, Gear;
    GrappleVaultDash, "GRAPPLE VAULT DASH", 50.0, Gear;
    /// A wallrun straight after the rail caught a fall it could not stop.
    MagFallCancel, "MAG FALL CANCEL", 60.0, Gear;
    RailHang, "RAIL HANG", 12.0, Gear;
    Clamp, "CLAMP", 12.0, Gear;
    Grapple, "GRAPPLE", 22.0, Gear;
    GrappleDash, "GRAPPLE DASH", 40.0, Gear;
    /// Hooked out of a hard fall and onto a wall.
    GrappleCancel, "GRAPPLE CANCEL", 46.0, Gear;
    GrappleHigh, "GRAPPLE HIGH JUMP", 36.0, Gear;
    GrappleWallDash, "GRAPPLE WALLRUN DASH", 52.0, Gear;
    /// Legs tucked as the cable lets go.
    GrappleCoil, "GRAPPLE COIL", 34.0, Gear;
    Glide, "GLIDE", 14.0, Gear;
    /// A charge spent under the canopy.
    GlideBoost, "GLIDE BOOST", 22.0, Gear;
    FallCancel, "FALL CANCEL", 20.0, Gear;
    Pulse, "PULSE", 24.0, Gear;
    Wingsuit, "WINGSUIT", 16.0, Gear;
    /// Hands on something on the way past: the suit has its lift back.
    WingVault, "WING VAULT", 34.0, Gear;
    WingDash, "WING DASH", 46.0, Gear;
    Reset, "RESET", 20.0, Gear;
    SpringPad, "SPRING PAD", 18.0, Gear;
    JetJump, "THRUST JUMP", 26.0, Gear;
    Blink, "PHASE BLINK", 24.0, Gear;
    StimHop, "STIM HOP", 24.0, Gear;
    /// Pulled at the last moment.
    StimReset, "STIM RESET", 30.0, Gear;
}

pub const MAX_TIER: u8 = 5;

/// Combo meter. `meter` fills 0..100, overflow raises `tier`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flow {
    pub meter: f32,
    pub tier: u8,
    pub chain: u32,
    pub idle: f32,
    /// Points gathered since the combo began, for banking.
    pub score: f32,
    recent: [Option<Trick>; 4],
}

impl Flow {
    pub fn add(&mut self, t: Trick, bonus: f32) {
        let repeats = self.recent.iter().filter(|r| **r == Some(t)).count();
        self.recent.rotate_right(1);
        self.recent[0] = Some(t);
        let gain = t.points() * bonus * [1.0, 0.45, 0.2, 0.1, 0.05][repeats];
        self.meter += gain;
        self.score += gain * (1.0 + self.tier as f32 * 0.25);
        self.chain += 1;
        self.idle = 0.0;
        if self.meter >= 100.0 {
            if self.tier < MAX_TIER {
                self.tier += 1;
                self.meter = (self.meter - 100.0).max(25.0);
            } else {
                self.meter = 100.0;
            }
        }
    }

    /// The move before the current one.
    pub fn last(&self) -> Option<Trick> {
        self.recent[0]
    }

    /// Decay when idle. Returns the finished combo's `(score, chain)` as it ends.
    pub fn tick(&mut self, dt: f32, speed: f32) -> Option<(f32, u32)> {
        self.idle += dt;
        let moving = speed > 7.0;
        if self.idle > if moving { 2.6 } else { 1.0 } {
            self.meter -= if moving { 16.0 } else { 55.0 } * dt;
            if self.meter < 0.0 {
                if self.tier > 0 {
                    self.tier -= 1;
                    self.meter = 70.0;
                } else {
                    let done = (self.score, self.chain);
                    *self = Self::default();
                    return (done.1 > 0).then_some(done);
                }
            }
        }
        None
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
