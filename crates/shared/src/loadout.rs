//! Equipment: four slots, colourways, what each piece does to the numbers, and
//! how a loadout travels over the network.

use serde::{Deserialize, Serialize};

macro_rules! slot {
    ($(#[$doc:meta])* $name:ident = $def:ident { $($(#[$vdoc:meta])* $v:ident, $label:literal, $level:literal, $text:literal;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($(#[$vdoc])* $v),* }

        impl Default for $name {
            fn default() -> Self { Self::$def }
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$v),*];
            pub fn name(self) -> &'static str { match self { $(Self::$v => $label),* } }
            /// Player level at which it unlocks.
            pub fn level(self) -> u32 { match self { $(Self::$v => $level),* } }
            pub fn text(self) -> &'static str { match self { $(Self::$v => $text),* } }
            /// Out-of-range values (a newer client, a damaged file) fall back.
            pub fn from_index(i: u32) -> Self { Self::ALL.get(i as usize).copied().unwrap_or_default() }
        }
    };
}

slot! {
    /// Right arm: steady stat upgrades.
    Glove = Wraps {
        Bare, "Bare Hands", 1, "Nothing on. Every climb is shorter: for purists.";
        Wraps, "Street Wraps", 1, "Tape and stubbornness. The baseline.";
        Carbon, "Carbon Grips", 3, "A firmer hold on everything.";
        Kinetic, "Kinetic Gloves", 7, "Springs in the palms, and slides that keep going.";
        Apex, "Apex Tech Gloves", 12, "Walls start to feel like stairs.";
        Vanguard, "Vanguard Master Gloves", 20, "More than twice the climb of taped hands.";
    }
}

slot! {
    /// Left arm: active tools.
    LeftGear = None {
        None, "Gearless", 1, "Nothing but skill. +20% flow and XP.";
        MagRail, "Mag Rail", 5, "Bounce off any wall the way you look, then dash. Longer wallruns, hang on left walls, ride cables both ways.";
        Grappler, "Winch Grappler", 4, "One hard yank toward a wall, ledge, prop or cable nearby. Once per airtime. Jump at once to dash, under something to go high.";
        Pulse, "Pulse Gauntlet", 10, "Punches the air and throws you where you look, grounded or not. Two charges; only one comes back before you land.";
        Clamp, "Clamp Gauntlet", 8, "Climb even while falling, and run up or down walls wherever you look. The arm key switches that hold.";
    }
}

slot! {
    /// On the back or the belt.
    BackGear = None {
        None, "Nothing", 1, "Travel light.";
        Overdrive, "Overdrive Stim", 9, "A third faster at everything while it is in. Pull it late for a short wait; forget it and it kills you.";
        Glider, "Aero Glider", 6, "Ten seconds of gliding between districts. Opens after a mag bounce or a grapple even at deadly speed. Charge pushes it on, Charge then Crouch slams down out of it.";
        Wingsuit, "Apex Wingsuit", 14, "Dive for speed, pull up to spend it. Vaults refill it, dashes throw it forward, landings never hurt.";
        Resetter, "Kinetic Resetter", 11, "Once before you land: both wallruns and both climb boosts back at once.";
        Springs, "Spring Pack", 7, "Up to three spring pads, dropped where you aim. They throw anyone high and catch any fall.";
    }
}

slot! {
    /// On the legs.
    LegGear = None {
        None, "Nothing", 1, "Just shoes.";
        Impact, "Impact Boots", 3, "Take nine metres off every fall, and slam down with the leg key.";
        Thrusters, "Pulse Thrusters", 12, "Crouch and jump in midair for a second jump, with the best speed you had since you left the ground.";
        Phase, "Phase Boots", 16, "Hold the leg key to aim, let go to be there: up to nineteen metres away.";
    }
}

/// A colourway: base, trim and glow, linear RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin {
    pub name: &'static str,
    pub base: [f32; 3],
    pub trim: [f32; 3],
    pub glow: [f32; 3],
    /// Stash bags of at least this rarity needed, and how many.
    pub needs: Option<(crate::city::Rarity, u32)>,
}

use crate::city::Rarity::{Common, Epic, Rare};

pub const SKINS: [Skin; 10] = [
    Skin { name: "Signal Red", base: [0.62, 0.045, 0.03], trim: [0.05, 0.05, 0.06], glow: [1.0, 0.16, 0.06], needs: None },
    Skin { name: "Graphite", base: [0.045, 0.05, 0.06], trim: [0.35, 0.37, 0.40], glow: [0.55, 0.85, 1.0], needs: None },
    Skin { name: "Harbor Blue", base: [0.025, 0.11, 0.42], trim: [0.75, 0.78, 0.82], glow: [0.12, 0.55, 1.0], needs: Some((Common, 3)) },
    Skin { name: "Citrus", base: [0.95, 0.38, 0.02], trim: [0.08, 0.08, 0.09], glow: [1.0, 0.55, 0.05], needs: Some((Common, 8)) },
    Skin { name: "Mint Static", base: [0.20, 0.72, 0.50], trim: [0.92, 0.94, 0.95], glow: [0.15, 1.0, 0.62], needs: Some((Common, 15)) },
    Skin { name: "Night Violet", base: [0.13, 0.04, 0.32], trim: [0.55, 0.20, 0.85], glow: [0.62, 0.18, 1.0], needs: Some((Rare, 2)) },
    Skin { name: "Rose Circuit", base: [0.72, 0.10, 0.30], trim: [0.95, 0.80, 0.84], glow: [1.0, 0.12, 0.45], needs: Some((Rare, 5)) },
    Skin { name: "Ice Line", base: [0.78, 0.88, 0.94], trim: [0.10, 0.32, 0.46], glow: [0.35, 0.95, 1.0], needs: Some((Rare, 9)) },
    Skin { name: "Gold Standard", base: [0.72, 0.42, 0.07], trim: [0.06, 0.05, 0.04], glow: [1.0, 0.70, 0.12], needs: Some((Epic, 2)) },
    Skin { name: "Vanta Prism", base: [0.012, 0.012, 0.018], trim: [0.04, 0.04, 0.06], glow: [1.0, 0.25, 0.95], needs: Some((Epic, 5)) },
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
    pub leg: LegGear,
    pub glove_skin: u8,
    pub left_skin: u8,
}

/// A loadout as found in a file of any age, by name. One name nobody knows any more
/// must not cost somebody the rest of their progress.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Written {
    glove: String,
    left: String,
    back: String,
    leg: String,
    glove_skin: u8,
    left_skin: u8,
}

impl From<Written> for Loadout {
    fn from(w: Written) -> Self {
        fn named<T: Copy + Default + std::fmt::Debug>(all: &[T], name: &str) -> T {
            all.iter().copied().find(|v| format!("{v:?}") == name).unwrap_or_default()
        }
        Self {
            glove: named(Glove::ALL, &w.glove),
            left: named(LeftGear::ALL, &w.left),
            back: named(BackGear::ALL, &w.back),
            // Boots used to share the back slot.
            leg: if w.back == "ShockBoots" { LegGear::Impact } else { named(LegGear::ALL, &w.leg) },
            glove_skin: w.glove_skin,
            left_skin: w.left_skin,
        }
    }
}

/// Multipliers and permissions a loadout gives the controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perks {
    pub climb: f32,
    pub wallrun: f32,
    pub slide: f32,
    /// Metres taken off every fall.
    pub landing: f32,
}

impl Glove {
    /// Wallclimb power, wallrun power, slide, with taped hands as 1. Wallclimb power
    /// is the height of a climb boost and, by its square root, the speed of a climb;
    /// wallrun power is how long a run lasts and how little it sinks.
    fn power(self) -> [f32; 3] {
        match self {
            Self::Bare => [0.76, 0.80, 1.0],
            Self::Wraps => [1.0, 1.0, 1.0],
            Self::Carbon => [1.24, 1.15, 1.0],
            Self::Kinetic => [1.52, 1.30, 1.2],
            Self::Apex => [1.81, 1.50, 1.3],
            Self::Vanguard => [2.21, 1.70, 1.4],
        }
    }
}

impl Loadout {
    pub fn gearless(&self) -> bool {
        self.left == LeftGear::None
    }

    /// Time trials allow no active gear, so everyone runs with the same body.
    pub fn trial_legal(&self) -> bool {
        self.left == LeftGear::None && self.back == BackGear::None && self.leg == LegGear::None
    }

    pub fn perks(&self) -> Perks {
        let [climb, wallrun, slide] = self.glove.power();
        let long = matches!(self.left, LeftGear::MagRail | LeftGear::Clamp);
        Perks {
            climb,
            wallrun: wallrun * if long { 1.5 } else { 1.0 },
            slide,
            landing: if self.leg == LegGear::Impact { 9.0 } else { 0.0 },
        }
    }
}

/// Short-lived things others should see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Active {
    pub gliding: bool,
    pub overdrive: bool,
    /// Counts mag discharges, modulo 4: a change means a fresh burst of sparks. The
    /// same for air punches, blinks, resets and midair jumps.
    pub zaps: u8,
    pub pulses: u8,
    pub blinks: u8,
    pub resets: u8,
    pub jets: u8,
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
        for v in [l.glove as u32, l.left as u32, l.back as u32, l.leg as u32] {
            put(v, 3);
        }
        put(l.glove_skin as u32, 4);
        put(l.left_skin as u32, 4);
        put(a.gliding as u32, 1);
        put(a.overdrive as u32, 1);
        for v in [a.zaps, a.pulses, a.blinks, a.resets, a.jets] {
            put(v as u32, 2);
        }
        put(self.level as u32, 8);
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
        Self {
            loadout: Loadout {
                glove: Glove::from_index(get(3)),
                left: LeftGear::from_index(get(3)),
                back: BackGear::from_index(get(3)),
                leg: LegGear::from_index(get(3)),
                glove_skin: skin(get(4)),
                left_skin: skin(get(4)),
            },
            active: Active {
                gliding: get(1) == 1,
                overdrive: get(1) == 1,
                zaps: get(2) as u8,
                pulses: get(2) as u8,
                blinks: get(2) as u8,
                resets: get(2) as u8,
                jets: get(2) as u8,
            },
            level: get(8) as u8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outfits_survive_packing() {
        for glove in Glove::ALL {
            for left in LeftGear::ALL {
                for back in BackGear::ALL {
                    for leg in LegGear::ALL {
                        let o = Outfit {
                            loadout: Loadout { glove: *glove, left: *left, back: *back, leg: *leg, glove_skin: 9, left_skin: 4 },
                            level: 200,
                            active: Active { gliding: *back == BackGear::Glider, overdrive: true, zaps: 3, pulses: 1, blinks: 2, resets: 3, jets: 1 },
                        };
                        assert_eq!(Outfit::unpack(o.pack()), o);
                    }
                }
            }
        }
        // Anything a hostile client sends still decodes to something drawable.
        for v in [u64::MAX, 0xDEAD_BEEF_DEAD_BEEF, 7] {
            let o = Outfit::unpack(v);
            assert!((o.loadout.glove_skin as usize) < SKINS.len());
        }
    }

    #[test]
    fn gloves_only_ever_get_better() {
        let perks: Vec<Perks> = Glove::ALL.iter().map(|g| Loadout { glove: *g, ..Default::default() }.perks()).collect();
        let wraps = Loadout::default().perks();
        assert_eq!((wraps.climb, wraps.wallrun, wraps.slide), (1.0, 1.0, 1.0), "taped hands are what everything is measured by");
        // No two tiers can be mistaken for each other.
        assert!(perks.windows(2).all(|w| w[1].climb > w[0].climb + 0.2 && w[1].wallrun > w[0].wallrun + 0.14 && w[1].slide >= w[0].slide));
        assert!(Glove::ALL[1..].windows(2).all(|w| w[1].level() > w[0].level()));
    }

    #[test]
    fn files_of_any_age_keep_what_they_can() {
        let read = |t: &str| -> Loadout {
            let get = |k: &str| t.split(',').find_map(|p| p.split_once('=').filter(|(a, _)| a.trim() == k).map(|(_, v)| v.trim().to_string())).unwrap_or_default();
            Written { glove: get("glove"), left: get("left"), back: get("back"), leg: get("leg"), glove_skin: 3, left_skin: 0 }.into()
        };
        // From when boots were worn in the back slot.
        let old = read("glove = Vanguard, left = Clamp, back = ShockBoots");
        assert_eq!((old.glove, old.left, old.back, old.leg, old.glove_skin), (Glove::Vanguard, LeftGear::Clamp, BackGear::None, LegGear::Impact, 3));
        let new = read("glove = Bare, left = Pulse, back = Wingsuit, leg = Phase");
        assert_eq!((new.glove, new.left, new.back, new.leg), (Glove::Bare, LeftGear::Pulse, BackGear::Wingsuit, LegGear::Phase));
        let odd = read("glove = Mittens, left = Grappler, back = Jetpack");
        assert_eq!((odd.glove, odd.left, odd.back), (Glove::Wraps, LeftGear::Grappler, BackGear::None));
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
