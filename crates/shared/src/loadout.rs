//! Equipment: five slots, colourways, what each piece does to the numbers, and
//! how a loadout travels over the network.

use crate::progress::MAX_LEVEL;
use serde::{Deserialize, Serialize};

/// Anything that goes in a slot.
pub trait Item: Copy + PartialEq + Default + std::fmt::Debug + 'static {
    const ALL: &'static [Self];
    fn name(self) -> &'static str;
    /// Player level at which it unlocks.
    fn level(self) -> u32;
    fn text(self) -> &'static str;
    /// Percentage points it takes off the best combo flow there is.
    fn hindrance(self) -> u32;
    /// Out-of-range values (a newer client, a damaged file) fall back.
    fn from_index(i: u32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }
}

macro_rules! slot {
    ($(#[$doc:meta])* $name:ident = $def:ident { $($(#[$vdoc:meta])* $v:ident, $label:literal, $level:literal, $hinder:literal, $text:literal;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($(#[$vdoc])* $v),* }

        impl Default for $name {
            fn default() -> Self { Self::$def }
        }

        impl Item for $name {
            const ALL: &'static [Self] = &[$(Self::$v),*];
            fn name(self) -> &'static str { match self { $(Self::$v => $label),* } }
            fn level(self) -> u32 { match self { $(Self::$v => $level),* } }
            fn text(self) -> &'static str { match self { $(Self::$v => $text),* } }
            fn hindrance(self) -> u32 { match self { $(Self::$v => $hinder),* } }
        }
    };
}

slot! {
    /// Right arm: gloves, each with more grip and less flow than the last, and tools
    /// worn in their place.
    Glove = Runner {
        Bare, "Bare Hands", 1, 0, "Nothing on. The shortest climbs and all of the flow.";
        Runner, "Runner Glove", 1, 5, "Thin, light and honest. What everything is measured by.";
        Obsidian, "Obsidian Glove", 3, 10, "Black rubber from palm to fingertip.";
        Mastery, "Mastery Glove", 7, 15, "Three climb boosts an airtime instead of two. Shows no timing: you should know it by now.";
        Custom, "Pro Custom Glove", 9, 15, "Mastery's grip, two boosts, and your own accent colour.";
        Habit, "Habit Glove", 12, 20, "For people who no longer notice the walls.";
        Prime, "Prime Glove", 16, 25, "Quick hands, long runs.";
        Twin, "Twin Star Glove", 20, 30, "Leaves a trail wherever the hand goes.";
        Artisan, "Artisan Glove", 25, 35, "Stitched by someone who climbs.";
        Luxe, "Luxe Glove", 30, 40, "Far too good for a rooftop.";
        Aegis, "Aegis Glove", 36, 45, "Plated knuckles, featherweight palm.";
        Radiant, "Radiant Glove", 42, 50, "As good as grip gets. Takes every finish.";
        Gilded, "Gilded Glove", 46, 50, "As good as grip gets, in gold thread.";
        Celestial, "Celestial Glove", 50, 50, "As good as grip gets, with a night sky in it.";
        Adaptive, "Adaptive Glove", 5, 50, "Grows with you: from bare hands at level 1 to the best there is.";
        AnchorHook, "Anchor Hook", 6, 20, "Swing from the glowing anchor spots, on a key of its own: the left mouse button. Reaches 28 metres, 47 together with a Tether Rope.";
        CyberArm, "Cyber Arm", 18, 40, "Two wallruns on the same side before landing, no turning round.";
        VaultHook, "Vault Hook", 14, 75, "A spring behind every vault: falling speed comes out forward, the reach is longer, and a press just before an edge still counts.";
    }
}

slot! {
    /// Left arm: active tools.
    LeftGear = None {
        None, "Gearless", 1, 0, "Nothing but skill, and all of the flow.";
        Tether, "Tether Rope", 2, 15, "Swing from glowing anchor spots up to 28 metres away. Hold Down as you catch one to survive any fall.";
        MagRail, "Mag Rail", 5, 60, "Bounce off any wall, then dash. Wallruns stay dead level and last longer, cables pull you along even uphill, and left walls hold you.";
        Grappler, "Winch Grappler", 4, 50, "A steady haul in a straight line to a wall, ledge, prop or cable. Once per airtime. Jump right at the start to dash, under something to go high.";
        Clamp, "Clamp Gauntlet", 8, 40, "Climb even while falling, and run up or down walls wherever you look. The arm key switches that hold.";
        Pulse, "Pulse Gauntlet", 10, 50, "Punches the air and throws you where you look, grounded or not. Two charges; one comes back in midair once both are gone.";
        IceAxe, "Ice Axe", 13, 35, "Thrown into a wall, it reels you in and holds you there. Three throws an airtime.";
        Redirector, "Aero Redirector", 17, 35, "Turns all of your speed, falls included, to where you steer or look. Once per airtime.";
    }
}

slot! {
    /// On the back or the belt.
    BackGear = None {
        None, "Nothing", 1, 0, "Travel light.";
        ZipPack, "Zipline Pack", 9, 25, "Plant a pole where you stand, go to the other end and plant the second: up to three cables of your own. Face one and press again to take it back.";
        Springs, "Spring Pack", 7, 30, "Up to three spring pads, dropped where you aim. They throw anyone high and catch any fall.";
        Glider, "Aero Glider", 6, 30, "Ten seconds of gliding between districts. Charge pushes it straight on, never up. Charge then Crouch slams down out of it.";
        Wingsuit, "Apex Wingsuit", 14, 45, "Dive for speed, pull up to spend it. Charge fires it forward, vaults refill it. Flare before you touch down: it lands as hard as it comes in.";
        Overdrive, "Overdrive Stim", 10, 50, "A third faster at everything while it is in, and long jumps with Crouch held go twice as high. Pull it late for a short wait; forget it and it kills you.";
        Resetter, "Kinetic Resetter", 11, 40, "Once before you land: wallruns, climb boosts and midair gear all back at once.";
        Sword, "Phase Sword", 22, 60, "Just before the ground, turns the fall into speed. At a wall, goes straight through the building. Hold it to slip through props by yourself.";
        Deck, "Street Deck", 15, 30, "Ride the roofs. Pressed in midair, the next landing rolls on instead of hurting.";
        Uncapper, "Uncapper Module", 26, 100, "Takes the limit off speed, and off what every jump and dash adds. Switching it ends the combo.";
        RocketLauncher, "Impulse RPG", 1, 100, "Sandbox concussive propulsion launcher for rocket-jumps and midair boosts. Banned from Ranked & Time Trials.";
    }
}

slot! {
    /// On the right leg.
    LegGear = None {
        None, "Nothing", 1, 0, "Just shoes.";
        Impact, "Impact Boots", 3, 20, "Take nine metres off every fall, and slam down with the leg key.";
        Thrusters, "Pulse Thrusters", 12, 35, "A second jump in midair releasing your best stored speed. Does not cancel fall damage — land with a Roll, Safety Mat, or fall-cancel.";
        Phase, "Phase Boots", 16, 45, "Hold the leg key to aim, let go to be there: up to nineteen metres away, and the fall stays behind.";
        Scope, "Range Scope", 2, 0, "A closer look at towers, routes and stash bags. The wheel zooms. You walk while it is up.";
        Radio, "Pocket Radio", 2, 0, "Music for the run. Each press is the next station.";
    }
}

slot! {
    /// On the left leg.
    HipGear = None {
        None, "Nothing", 1, 0, "Room for a pocket.";
        Can, "Energy Can", 4, 10, "Tap to drink: half your health back, and no more limping. Hold to throw it, and jump off it in midair.";
        CyberLeg, "Cyber Leg", 24, 50, "Kicks you fifteen metres straight up, once in midair. Long jumps and downshifts turn with your keys, and wallruns lose no speed.";
    }
}

/// A colourway: base, trim and glow, linear RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub name: &'static str,
    pub base: [f32; 3],
    pub trim: [f32; 3],
    pub glow: [f32; 3],
    /// What has to be done for it.
    pub needs: Option<Need>,
}

/// What opens a colourway.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Need {
    /// Stash bags of this rarity.
    Bags(crate::city::Rarity, u32),
    /// Medals of gold or better, from trials and races.
    Golds(u32),
    Missions(u32),
    /// Every lesson there is.
    School,
}

impl Need {
    pub fn text(self) -> String {
        let s = |n: u32| if n == 1 { "" } else { "s" };
        match self {
            Self::Bags(r, n) => format!("Find {n} {} stash bag{}.", format!("{r:?}").to_lowercase(), s(n)),
            Self::Golds(n) => format!("Win {n} gold medal{} in time trials or races.", s(n)),
            Self::Missions(n) => format!("Complete {n} mission{}.", s(n)),
            Self::School => "Finish all three stages of the tutorials.".into(),
        }
    }
}

use crate::city::Rarity::{Common, Epic, Rare};

pub const SKINS: [Skin; 14] = [
    Skin { name: "Graphite", base: [0.045, 0.05, 0.06], trim: [0.115, 0.125, 0.145], glow: [0.55, 0.85, 1.0], needs: None },
    Skin { name: "Signal Red", base: [0.40, 0.035, 0.026], trim: [0.05, 0.05, 0.06], glow: [1.0, 0.16, 0.06], needs: None },
    Skin { name: "Harbor Blue", base: [0.025, 0.11, 0.42], trim: [0.75, 0.78, 0.82], glow: [0.12, 0.55, 1.0], needs: Some(Need::Bags(Common, 3)) },
    Skin { name: "Citrus", base: [0.95, 0.38, 0.02], trim: [0.08, 0.08, 0.09], glow: [1.0, 0.55, 0.05], needs: Some(Need::Bags(Common, 8)) },
    Skin { name: "Mint Static", base: [0.20, 0.72, 0.50], trim: [0.92, 0.94, 0.95], glow: [0.15, 1.0, 0.62], needs: Some(Need::Bags(Common, 15)) },
    Skin { name: "Night Violet", base: [0.13, 0.04, 0.32], trim: [0.55, 0.20, 0.85], glow: [0.62, 0.18, 1.0], needs: Some(Need::Bags(Rare, 2)) },
    Skin { name: "Rose Circuit", base: [0.72, 0.10, 0.30], trim: [0.95, 0.80, 0.84], glow: [1.0, 0.12, 0.45], needs: Some(Need::Bags(Rare, 5)) },
    Skin { name: "Ice Line", base: [0.78, 0.88, 0.94], trim: [0.10, 0.32, 0.46], glow: [0.35, 0.95, 1.0], needs: Some(Need::Bags(Rare, 9)) },
    Skin { name: "Gold Standard", base: [0.72, 0.42, 0.07], trim: [0.06, 0.05, 0.04], glow: [1.0, 0.70, 0.12], needs: Some(Need::Bags(Epic, 2)) },
    Skin { name: "Vanta Prism", base: [0.012, 0.012, 0.018], trim: [0.04, 0.04, 0.06], glow: [1.0, 0.25, 0.95], needs: Some(Need::Bags(Epic, 5)) },
    Skin { name: "Podium", base: [0.90, 0.88, 0.84], trim: [0.62, 0.36, 0.05], glow: [1.0, 0.82, 0.30], needs: Some(Need::Golds(5)) },
    Skin { name: "Master Class", base: [0.02, 0.16, 0.15], trim: [0.72, 0.74, 0.76], glow: [0.20, 1.0, 0.90], needs: Some(Need::Golds(15)) },
    Skin { name: "Courier Line", base: [0.42, 0.24, 0.10], trim: [0.86, 0.80, 0.70], glow: [1.0, 0.60, 0.20], needs: Some(Need::Missions(8)) },
    Skin { name: "Graduate", base: [0.06, 0.09, 0.20], trim: [0.80, 0.14, 0.10], glow: [1.0, 0.95, 0.85], needs: Some(Need::School) },
];

pub fn skin(i: u8) -> &'static Skin {
    SKINS.get(i as usize).unwrap_or(&SKINS[0])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Loadout {
    pub glove: Glove,
    pub left: LeftGear,
    pub back: BackGear,
    /// Right leg.
    pub leg: LegGear,
    /// Left leg.
    pub hip: HipGear,
    pub glove_skin: u8,
    pub left_skin: u8,
    /// Hue of the custom glove and of the light in the others, in sixteenths of a
    /// turn round the colour wheel.
    pub accent: u8,
    /// Gloves that light up.
    pub glowing: bool,
    /// How fast the light runs through all colours: 0 holds still, 3 is quickest.
    pub cycle: u8,
}

pub const ACCENTS: u8 = 16;
pub const CYCLES: u8 = 4;

/// A loadout as found in a file of any age, by name. One name nobody knows any more
/// must not cost somebody the rest of their progress.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Written {
    glove: String,
    left: String,
    back: String,
    leg: String,
    hip: String,
    glove_skin: u8,
    left_skin: u8,
    accent: u8,
    glowing: bool,
    cycle: u8,
}

impl From<Written> for Loadout {
    fn from(w: Written) -> Self {
        fn named<T: Item>(name: &str) -> T {
            T::ALL.iter().copied().find(|v| format!("{v:?}") == name).unwrap_or_default()
        }
        // The first five tiers of gloves, before there were fourteen.
        let glove = match w.glove.as_str() {
            "Wraps" => "Runner",
            "Carbon" => "Obsidian",
            "Kinetic" => "Habit",
            "Apex" => "Twin",
            "Vanguard" => "Radiant",
            now => now,
        };
        Self {
            glove: named(glove),
            left: named(&w.left),
            back: named(&w.back),
            // Boots used to share the back slot.
            leg: if w.back == "ShockBoots" { LegGear::Impact } else { named(&w.leg) },
            hip: named(&w.hip),
            glove_skin: w.glove_skin,
            left_skin: w.left_skin,
            accent: w.accent % ACCENTS,
            glowing: w.glowing,
            cycle: w.cycle.min(CYCLES - 1),
        }
    }
}

/// Wallclimb and wallrun power of the glove everything is measured by.
const BASE: (f32, f32) = (14.0, 85.0);

/// Multipliers and permissions a loadout gives the controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perks {
    /// Height of a climb boost and, by its root, speed of a climb.
    pub climb: f32,
    /// How long a wallrun lasts and how little it sinks.
    pub wallrun: f32,
    /// Metres taken off every fall.
    pub landing: f32,
    /// Climb boosts per airtime.
    pub boosts: u8,
    /// Wallruns per arm and airtime.
    pub runs: u8,
    /// Tools worn on the right arm.
    pub anchor: bool,
    pub vault_hook: bool,
}

impl Glove {
    /// Something other than a glove in the right-arm slot.
    pub fn is_tool(self) -> bool {
        self >= Self::AnchorHook
    }

    /// Wallclimb and wallrun power, on the scale of the menu.
    pub fn power(self, level: u32) -> (f32, f32) {
        match self {
            Self::Bare => (12.0, 80.0),
            Self::Runner => BASE,
            Self::Obsidian => (16.0, 90.0),
            Self::Mastery | Self::Custom => (18.0, 94.0),
            Self::Habit => (20.0, 99.0),
            Self::Prime => (21.0, 101.0),
            Self::Twin => (22.0, 103.0),
            Self::Artisan => (23.0, 104.0),
            Self::Luxe => (24.0, 105.0),
            Self::Aegis => (25.0, 106.0),
            Self::Radiant | Self::Gilded | Self::Celestial => (26.0, 107.0),
            Self::Adaptive => {
                let k = (level.clamp(1, MAX_LEVEL) - 1) as f32 / (MAX_LEVEL - 1) as f32;
                (12.0 + 14.0 * k, 80.0 + 27.0 * k)
            }
            Self::AnchorHook => BASE,
            Self::CyberArm => (16.0, 90.0),
            Self::VaultHook => (12.0, 81.0),
        }
    }

    /// Finishes with moving light belong to the best ones.
    pub fn takes_cycle(self) -> bool {
        (Self::Twin..=Self::Adaptive).contains(&self)
    }

    /// Leaves a ribbon behind the hand.
    pub fn trails(self) -> bool {
        matches!(self, Self::Twin | Self::Radiant | Self::Gilded | Self::Celestial)
    }
}

/// Reborn Beta Glove slot: two distinct freerunning vs tower-climbing playstyles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RebornGlove {
    #[default]
    Drifter,
    Climber,
}

impl RebornGlove {
    pub const ALL: [Self; 2] = [Self::Drifter, Self::Climber];

    pub fn name(self) -> &'static str {
        match self {
            Self::Drifter => "Drifter Glove",
            Self::Climber => "Climber Glove",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Drifter => "DRIFTER",
            Self::Climber => "CLIMBER",
        }
    }

    pub fn level(self) -> u32 {
        match self {
            Self::Drifter => 1,
            Self::Climber => 3,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Drifter => "Extended wallrun duration (+38%) and 3 wallruns per airtime for high-speed freerunning & Cornercuts.",
            Self::Climber => "Stronger wallboost (+26%) and longer wallclimb duration (+45%) built for scaling massive Vera challenge towers.",
        }
    }
}

/// Reborn Beta Primary Mobility Gear slot (Left Arm / `E`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RebornPrimary {
    YankGrappler,
    #[default]
    SwingGrappler,
    LaunchRail,
    SpringHook,
}

impl RebornPrimary {
    pub const ALL: [Self; 4] = [Self::YankGrappler, Self::SwingGrappler, Self::LaunchRail, Self::SpringHook];

    pub fn name(self) -> &'static str {
        match self {
            Self::YankGrappler => "Yank Grappler",
            Self::SwingGrappler => "Swing Grappler",
            Self::LaunchRail => "Launch Rail",
            Self::SpringHook => "Spring Hook",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::YankGrappler => "YANK",
            Self::SwingGrappler => "SWING",
            Self::LaunchRail => "LAUNCH RAIL",
            Self::SpringHook => "SPRING HOOK",
        }
    }

    pub fn level(self) -> u32 {
        match self {
            Self::YankGrappler => 1,
            Self::SwingGrappler => 1,
            Self::LaunchRail => 8,
            Self::SpringHook => 5,
        }
    }

    pub fn tier_level(tier: u8) -> u32 {
        match tier.clamp(1, 3) {
            1 => 1,
            2 => 6,
            _ => 12,
        }
    }

    pub fn tier_range_m(self, tier: u8) -> f32 {
        match (self, tier.clamp(1, 3)) {
            (Self::YankGrappler, 1) => 24.0,
            (Self::YankGrappler, 2) => 30.0,
            (Self::YankGrappler, _) => 38.0,
            (Self::SwingGrappler, 1) => 30.0,
            (Self::SwingGrappler, 2) => 38.0,
            (Self::SwingGrappler, _) => 48.0,
            (Self::LaunchRail, _) => 2.4,
            (Self::SpringHook, _) => 2.5,
        }
    }

    pub fn has_tiers(self) -> bool {
        matches!(self, Self::YankGrappler | Self::SwingGrappler)
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::YankGrappler => "Fast straight-line yank pull. Tier III grants 3 air charges + coyote triple-grapple for Gumpy, God Gumpy & Wave Dash.",
            Self::SwingGrappler => "True physical pendulum swing. Tier III grants 3 charges with Swing Gumpy, Windmill whip & Swing Kick wall redirects.",
            Self::LaunchRail => "Click E while wallrunning to rocket to 100% speed and reset the wallrun; tap E at a wall for Mag Boing / Mumpy / Mag Trimp.",
            Self::SpringHook => "Hold Space while ledge-climbing for a spring-loaded upward launch, plus midair fall-catch clutch on E.",
        }
    }
}

/// Reborn Beta Cable & Traversal slot (`R`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RebornCable {
    ZiplineHook,
    #[default]
    CableGlider,
}

impl RebornCable {
    pub const ALL: [Self; 2] = [Self::ZiplineHook, Self::CableGlider];

    pub fn name(self) -> &'static str {
        match self {
            Self::ZiplineHook => "Zipline Hook",
            Self::CableGlider => "Cable Glider",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::ZiplineHook => "ZIP HOOK",
            Self::CableGlider => "CABLE GLIDER",
        }
    }

    pub fn level(self) -> u32 {
        match self {
            Self::ZiplineHook => 1,
            Self::CableGlider => 4,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::ZiplineHook => "Base traversal hook for riding City of Vera ziplines downhill.",
            Self::CableGlider => "Motorized uphill & downhill cable runner plus sleek canyon glider across wide skyscraper gaps [R].",
        }
    }
}

/// Utility toggles in Reborn Beta Kit (`V` Binoculars, `X` Adrenaline Surge).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RebornGear {
    Binoculars,
    AdrenalineSurge,
}

impl RebornGear {
    pub const ALL: [Self; 2] = [Self::Binoculars, Self::AdrenalineSurge];

    pub fn name(self) -> &'static str {
        match self {
            Self::Binoculars => "Binoculars",
            Self::AdrenalineSurge => "Surge",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Binoculars => "Binoculars",
            Self::AdrenalineSurge => "Adrenaline Surge",
        }
    }

    pub fn key_hint(self) -> &'static str {
        match self {
            Self::Binoculars => "V",
            Self::AdrenalineSurge => "X",
        }
    }

    pub fn slot_label(self) -> &'static str {
        match self {
            Self::Binoculars => "ZOOM OPTIC & RANGE",
            Self::AdrenalineSurge => "FLOW RECOVERY",
        }
    }

    pub fn level(self) -> u32 {
        match self {
            Self::Binoculars => 1,
            Self::AdrenalineSurge => 2,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Binoculars => "Crisp futuristic HUD zoom optic (2x-14x scroll wheel) with live laser rangefinder & elevation readout.",
            Self::AdrenalineSurge => "Tactical recovery burst (14 s CD): +35 HP, resets Shift Dash, refills air charges, +50% glide & +45% Flow.",
        }
    }
}

/// Persisted Reborn Beta Gear Kit & runner style (completely isolated from Legacy `Loadout`).
/// Flat TOML-safe fields with `#[serde(default)]` (zero `Option` arrays).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RebornLoadout {
    pub glove: RebornGlove,
    pub primary: RebornPrimary,
    pub yank_tier: u8,
    pub swing_tier: u8,
    pub cable: RebornCable,
    pub binoculars: bool,
    pub surge: bool,
    pub runner_skin: u8,
    pub accent: u8,
}

impl Default for RebornLoadout {
    fn default() -> Self {
        Self {
            glove: RebornGlove::Drifter,
            primary: RebornPrimary::SwingGrappler,
            yank_tier: 1,
            swing_tier: 1,
            cable: RebornCable::CableGlider,
            binoculars: true,
            surge: true,
            runner_skin: 1,
            accent: 0,
        }
    }
}

impl RebornLoadout {
    pub fn primary_tier(self) -> u8 {
        match self.primary {
            RebornPrimary::YankGrappler => self.yank_tier.clamp(1, 3),
            RebornPrimary::SwingGrappler => self.swing_tier.clamp(1, 3),
            _ => 1,
        }
    }

    pub fn set_tier(&mut self, p: RebornPrimary, tier: u8) {
        let t = tier.clamp(1, 3);
        match p {
            RebornPrimary::YankGrappler => self.yank_tier = t,
            RebornPrimary::SwingGrappler => self.swing_tier = t,
            _ => {}
        }
    }

    pub fn max_air_charges(self) -> u8 {
        match self.primary {
            RebornPrimary::YankGrappler => self.yank_tier.clamp(1, 3),
            RebornPrimary::SwingGrappler => self.swing_tier.clamp(1, 3),
            RebornPrimary::LaunchRail => 2,
            RebornPrimary::SpringHook => 1,
        }
    }

    pub fn has(self, g: RebornGear) -> bool {
        match g {
            RebornGear::Binoculars => self.binoculars,
            RebornGear::AdrenalineSurge => self.surge,
        }
    }

    pub fn toggle(&mut self, g: RebornGear) {
        match g {
            RebornGear::Binoculars => self.binoculars = !self.binoculars,
            RebornGear::AdrenalineSurge => self.surge = !self.surge,
        }
    }

    /// Clean neutral visual-only Legacy struct used purely to drive the runner rig colors in Reborn.
    pub fn visual_only(self) -> Loadout {
        Loadout {
            glove: Glove::Runner,
            left: LeftGear::None,
            back: if self.cable == RebornCable::CableGlider { BackGear::Glider } else { BackGear::None },
            leg: LegGear::None,
            hip: HipGear::None,
            glove_skin: self.runner_skin % SKINS.len() as u8,
            left_skin: self.runner_skin % SKINS.len() as u8,
            accent: self.accent % ACCENTS,
            glowing: false,
            cycle: 0,
        }
    }
}

/// The best flow there is, in percent on top of what a move is worth.
pub const FLOW: u32 = 300;

impl Loadout {
    /// Lent to somebody who wears `own`: all of it but the glove, for which one's own stays on.
    /// Unless what is lent is a tool for that arm, or one's own is.
    pub fn lent_to(self, own: &Loadout) -> Self {
        if self.glove != Glove::default() || own.glove.is_tool() {
            return self;
        }
        Self { glove: own.glove, glove_skin: own.glove_skin, accent: own.accent, glowing: own.glowing, cycle: own.cycle, ..self }
    }

    /// Flow the whole loadout can still reach. An adaptive glove hinders as much as
    /// it helps.
    pub fn flow(&self, level: u32) -> u32 {
        let glove = match self.glove {
            Glove::Adaptive => ((self.glove.power(level).0 - 12.0) / 14.0 * self.glove.hindrance() as f32).round() as u32,
            g => g.hindrance(),
        };
        let all = glove + self.left.hindrance() + self.back.hindrance() + self.leg.hindrance() + self.hip.hindrance();
        FLOW.saturating_sub(all)
    }

    /// What a gearless time trial allows: a glove, whichever, and nothing beyond it.
    /// What may be worn up the Floor Is Lava tower: a glove that is not a tool, and
    /// nothing that would carry anyone past a climb.
    pub fn climbers(self) -> Self {
        let glove = if self.glove.is_tool() { Glove::Runner } else { self.glove };
        Self { glove, left: LeftGear::None, back: BackGear::None, leg: LegGear::None, hip: HipGear::None, ..self }
    }

    pub fn trial_legal(&self) -> bool {
        !self.glove.is_tool() && self.left == LeftGear::None && self.back == BackGear::None && self.leg == LegGear::None && self.hip == HipGear::None
    }

    pub fn perks(&self, level: u32) -> Perks {
        let (climb, wallrun) = self.glove.power(level);
        let long = matches!(self.left, LeftGear::MagRail | LeftGear::Clamp);
        Perks {
            // The scale is not a straight line, and steepest at the top: the best gloves
            // are worth three times the height and 1.8 times the wall of the first.
            climb: (climb / BASE.0).powf(1.28) * (1.0 + 0.40 * ((climb - BASE.0) / 12.0).max(0.0).powf(1.5)),
            wallrun: (wallrun / BASE.1).powf(2.5) * if long { 1.5 } else { 1.0 },
            landing: if self.leg == LegGear::Impact { 9.0 } else { 0.0 },
            boosts: if self.glove == Glove::Mastery { 3 } else { 2 },
            runs: if self.glove == Glove::CyberArm { 2 } else { 1 },
            anchor: self.glove == Glove::AnchorHook,
            vault_hook: self.glove == Glove::VaultHook,
        }
    }
}

/// Short-lived things others should see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Active {
    pub gliding: bool,
    pub overdrive: bool,
    pub scoped: bool,
    /// The sword slips through props by itself.
    pub phasing: bool,
    pub uncapped: bool,
    /// Going over things the fast way, not the high one.
    pub speeding: bool,
    /// Uses of the gear in each slot, counted modulo 4: a change means it has just
    /// done what it does.
    pub left: u8,
    pub back: u8,
    pub leg: u8,
    pub hip: u8,
    pub right: u8,
}

/// What a player looks like: loadout, level and active gear in one integer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outfit {
    pub loadout: Loadout,
    pub level: u8,
    pub active: Active,
}

impl Outfit {
    pub fn pack(&self) -> u64 {
        let (l, a) = (&self.loadout, &self.active);
        let mut out = 0;
        let mut at = 0;
        let mut put = |v: u32, bits: u32| {
            out |= ((v & ((1 << bits) - 1)) as u64) << at;
            at += bits;
        };
        for (v, bits) in [(l.glove as u32, 5), (l.left as u32, 4), (l.back as u32, 4), (l.leg as u32, 3), (l.hip as u32, 2)] {
            put(v, bits);
        }
        for v in [l.glove_skin, l.left_skin, l.accent] {
            put(v as u32, 4);
        }
        put(l.glowing as u32, 1);
        put(l.cycle as u32, 2);
        for v in [a.gliding, a.overdrive, a.scoped, a.phasing, a.uncapped] {
            put(v as u32, 1);
        }
        for v in [a.left, a.back, a.leg, a.hip, a.right] {
            put(v as u32, 2);
        }
        put(self.level as u32, 8);
        put(a.speeding as u32, 1);
        out
    }

    pub fn unpack(v: u64) -> Self {
        let mut at = 0;
        let mut get = |bits: u32| {
            let x = (v >> at) as u32 & ((1 << bits) - 1);
            at += bits;
            x
        };
        let skin = |i: u32| if (i as usize) < SKINS.len() { i as u8 } else { 0 };
        let mut out = Self {
            loadout: Loadout {
                glove: Glove::from_index(get(5)),
                left: LeftGear::from_index(get(4)),
                back: BackGear::from_index(get(4)),
                leg: LegGear::from_index(get(3)),
                hip: HipGear::from_index(get(2)),
                glove_skin: skin(get(4)),
                left_skin: skin(get(4)),
                accent: get(4) as u8,
                glowing: get(1) == 1,
                cycle: get(2) as u8,
            },
            active: Active {
                gliding: get(1) == 1,
                overdrive: get(1) == 1,
                scoped: get(1) == 1,
                phasing: get(1) == 1,
                uncapped: get(1) == 1,
                left: get(2) as u8,
                back: get(2) as u8,
                leg: get(2) as u8,
                hip: get(2) as u8,
                right: get(2) as u8,
                speeding: false,
            },
            level: get(8) as u8,
        };
        out.active.speeding = get(1) == 1;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_skips_a_climb_goes_up_the_lava_tower() {
        for &left in LeftGear::ALL {
            for &back in BackGear::ALL {
                let own = Loadout { glove: Glove::AnchorHook, left, back, leg: LegGear::Phase, hip: HipGear::CyberLeg, ..Default::default() };
                let worn = own.climbers();
                assert!(worn.trial_legal(), "{worn:?}");
                assert_eq!(worn.glove, Glove::Runner);
            }
        }
        let gloved = Loadout { glove: Glove::Mastery, back: BackGear::Uncapper, ..Default::default() };
        assert_eq!(gloved.climbers().glove, Glove::Mastery, "a glove of one's own stays on");
    }

    #[test]
    fn outfits_survive_packing() {
        let active = Active { gliding: true, overdrive: false, scoped: true, phasing: false, uncapped: true, speeding: true, left: 3, back: 1, leg: 2, hip: 3, right: 1 };
        let check = |loadout: Loadout| {
            let o = Outfit { loadout, level: 200, active };
            assert_eq!(Outfit::unpack(o.pack()), o);
        };
        let base = Loadout { glove_skin: 9, left_skin: 4, accent: 15, glowing: true, cycle: 3, ..Default::default() };
        Glove::ALL.iter().for_each(|&glove| check(Loadout { glove, ..base }));
        for &left in LeftGear::ALL {
            for &back in BackGear::ALL {
                LegGear::ALL.iter().for_each(|&leg| HipGear::ALL.iter().for_each(|&hip| check(Loadout { left, back, leg, hip, ..base })));
            }
        }
        // Anything a hostile client sends still decodes to something drawable.
        for v in [u64::MAX, 0xDEAD_BEEF_DEAD_BEEF, 7] {
            let o = Outfit::unpack(v);
            assert!((o.loadout.glove_skin as usize) < SKINS.len());
        }
    }

    #[test]
    fn gloves_climb_the_scale_and_give_up_flow() {
        let gloves = &Glove::ALL[..14];
        for w in gloves.windows(2) {
            let ((c0, r0), (c1, r1)) = (w[0].power(1), w[1].power(1));
            // Two pairs share a grip on purpose; everything else is a step up.
            let same = matches!(w[1], Glove::Custom | Glove::Gilded | Glove::Celestial);
            assert!(if same { (c0, r0) == (c1, r1) } else { c1 > c0 && r1 > r0 }, "{:?} to {:?}", w[0], w[1]);
            assert!(w[1].hindrance() >= w[0].hindrance() && w[1].level() >= w[0].level());
        }
        let base = Loadout::default().perks(1);
        assert_eq!((base.climb, base.wallrun), (1.0, 1.0), "the Runner Glove is what everything is measured by");
        let mut last = 0.0;
        for level in 1..=MAX_LEVEL {
            let (c, _) = Glove::Adaptive.power(level);
            assert!(c > last);
            last = c;
        }
        assert_eq!((Glove::Adaptive.power(1), Glove::Adaptive.power(MAX_LEVEL)), ((12.0, 80.0), (26.0, 107.0)));
    }

    #[test]
    fn every_piece_takes_its_share_of_the_flow() {
        let bare = Loadout { glove: Glove::Bare, ..Default::default() };
        assert_eq!(bare.flow(1), 300);
        assert_eq!(Loadout::default().flow(1), 295);
        for &left in LeftGear::ALL {
            assert_eq!(Loadout { left, ..bare }.flow(1), 300 - left.hindrance());
        }
        let l = Loadout { glove: Glove::VaultHook, left: LeftGear::MagRail, back: BackGear::Uncapper, leg: LegGear::Phase, hip: HipGear::CyberLeg, ..Default::default() };
        assert_eq!(l.flow(1), 0, "never below nothing: 75 + 60 + 100 + 45 + 50");
        assert_eq!((Loadout { glove: Glove::Adaptive, ..bare }.flow(1), Loadout { glove: Glove::Adaptive, ..bare }.flow(MAX_LEVEL)), (300, 250));
    }

    #[test]
    fn files_of_any_age_keep_what_they_can() {
        let read = |t: &str| -> Loadout {
            let get = |k: &str| t.split(',').find_map(|p| p.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, v)| v.trim().to_string())).unwrap_or_default();
            Written { glove: get("glove"), left: get("left"), back: get("back"), leg: get("leg"), hip: get("hip"), glove_skin: 3, ..Default::default() }.into()
        };
        // From when boots were worn in the back slot and gloves had other names.
        let old = read("glove = Vanguard, left = Clamp, back = ShockBoots");
        assert_eq!((old.glove, old.left, old.back, old.leg, old.glove_skin), (Glove::Radiant, LeftGear::Clamp, BackGear::None, LegGear::Impact, 3));
        for (was, now) in [("Wraps", Glove::Runner), ("Carbon", Glove::Obsidian), ("Kinetic", Glove::Habit), ("Apex", Glove::Twin), ("Bare", Glove::Bare)] {
            assert_eq!(read(&format!("glove = {was}")).glove, now);
        }
        let new = read("glove = CyberArm, left = IceAxe, back = Sword, leg = Scope, hip = Can");
        assert_eq!((new.glove, new.left, new.back, new.leg, new.hip), (Glove::CyberArm, LeftGear::IceAxe, BackGear::Sword, LegGear::Scope, HipGear::Can));
        let odd = read("glove = Mittens, left = Grappler, back = Jetpack");
        assert_eq!((odd.glove, odd.left, odd.back), (Glove::Runner, LeftGear::Grappler, BackGear::None));
    }

    #[test]
    fn colourways_are_distinct() {
        for (i, a) in SKINS.iter().enumerate() {
            for b in &SKINS[i + 1..] {
                assert_ne!(a.name, b.name);
                let d: f32 = a.base.iter().zip(b.base).map(|(x, y)| (x - y).abs()).sum();
                let g: f32 = a.glow.iter().zip(b.glow).map(|(x, y)| (x - y).abs()).sum();
                assert!(d + g > 0.15, "{} looks like {}", a.name, b.name);
            }
        }
    }
}
