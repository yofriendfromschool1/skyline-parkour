//! Rebindable controls: every game action and the keys or mouse buttons on it.

use bevy::prelude::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

/// One physical input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bind {
    Key(KeyCode),
    Mouse(MouseButton),
}

macro_rules! names {
    ($($name:literal => $bind:expr),* $(,)?) => {
        /// Every bindable input with the name used in the file and the menu.
        const NAMES: &[(&str, Bind)] = &[$(($name, $bind)),*];
    };
}

use Bind::{Key as K, Mouse as M};
use KeyCode as C;
names! {
    "A" => K(C::KeyA), "B" => K(C::KeyB), "C" => K(C::KeyC), "D" => K(C::KeyD), "E" => K(C::KeyE), "F" => K(C::KeyF),
    "G" => K(C::KeyG), "H" => K(C::KeyH), "I" => K(C::KeyI), "J" => K(C::KeyJ), "K" => K(C::KeyK), "L" => K(C::KeyL),
    "M" => K(C::KeyM), "N" => K(C::KeyN), "O" => K(C::KeyO), "P" => K(C::KeyP), "Q" => K(C::KeyQ), "R" => K(C::KeyR),
    "S" => K(C::KeyS), "T" => K(C::KeyT), "U" => K(C::KeyU), "V" => K(C::KeyV), "W" => K(C::KeyW), "X" => K(C::KeyX),
    "Y" => K(C::KeyY), "Z" => K(C::KeyZ),
    "0" => K(C::Digit0), "1" => K(C::Digit1), "2" => K(C::Digit2), "3" => K(C::Digit3), "4" => K(C::Digit4),
    "5" => K(C::Digit5), "6" => K(C::Digit6), "7" => K(C::Digit7), "8" => K(C::Digit8), "9" => K(C::Digit9),
    "Space" => K(C::Space), "LeftShift" => K(C::ShiftLeft), "RightShift" => K(C::ShiftRight),
    "LeftControl" => K(C::ControlLeft), "RightControl" => K(C::ControlRight), "LeftAlt" => K(C::AltLeft), "RightAlt" => K(C::AltRight),
    "Tab" => K(C::Tab), "CapsLock" => K(C::CapsLock), "Backspace" => K(C::Backspace), "Enter" => K(C::Enter),
    "Up" => K(C::ArrowUp), "Down" => K(C::ArrowDown), "Left" => K(C::ArrowLeft), "Right" => K(C::ArrowRight),
    "Insert" => K(C::Insert), "Delete" => K(C::Delete), "Home" => K(C::Home), "End" => K(C::End), "PageUp" => K(C::PageUp), "PageDown" => K(C::PageDown),
    "Minus" => K(C::Minus), "Equal" => K(C::Equal), "Comma" => K(C::Comma), "Period" => K(C::Period), "Slash" => K(C::Slash),
    "Semicolon" => K(C::Semicolon), "Quote" => K(C::Quote), "Backquote" => K(C::Backquote), "Backslash" => K(C::Backslash),
    "LeftBracket" => K(C::BracketLeft), "RightBracket" => K(C::BracketRight),
    "F1" => K(C::F1), "F2" => K(C::F2), "F3" => K(C::F3), "F4" => K(C::F4), "F5" => K(C::F5), "F6" => K(C::F6),
    "F7" => K(C::F7), "F8" => K(C::F8), "F9" => K(C::F9), "F10" => K(C::F10), "F11" => K(C::F11), "F12" => K(C::F12),
    "Num0" => K(C::Numpad0), "Num1" => K(C::Numpad1), "Num2" => K(C::Numpad2), "Num3" => K(C::Numpad3), "Num4" => K(C::Numpad4),
    "Num5" => K(C::Numpad5), "Num6" => K(C::Numpad6), "Num7" => K(C::Numpad7), "Num8" => K(C::Numpad8), "Num9" => K(C::Numpad9),
    "NumPlus" => K(C::NumpadAdd), "NumMinus" => K(C::NumpadSubtract), "NumEnter" => K(C::NumpadEnter),
    "MouseLeft" => M(MouseButton::Left), "MouseRight" => M(MouseButton::Right), "MouseMiddle" => M(MouseButton::Middle),
    "MouseBack" => M(MouseButton::Back), "MouseForward" => M(MouseButton::Forward),
}

impl Bind {
    pub fn name(self) -> &'static str {
        NAMES.iter().find(|n| n.1 == self).map_or("?", |n| n.0)
    }

    pub fn parse(name: &str) -> Option<Self> {
        // Mouse buttons also go by number: 3 is the wheel, 4 and 5 the thumb ones.
        let name = match name.trim().to_ascii_lowercase().strip_prefix("mousebutton") {
            Some("1") => "MouseLeft",
            Some("2") => "MouseRight",
            Some("3") => "MouseMiddle",
            Some("4") => "MouseBack",
            Some("5") => "MouseForward",
            _ => name.trim(),
        };
        NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(name)).map(|n| n.1)
    }

    /// Escape always means "back", so it can never be bound; nor can keys we
    /// have no name for, because they could not be saved.
    pub fn allowed(self) -> bool {
        NAMES.iter().any(|n| n.1 == self)
    }
}

macro_rules! actions {
    ($($variant:ident, $label:literal, [$($bind:expr),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Action { $($variant),* }

        impl Action {
            pub const ALL: &'static [Action] = &[$(Action::$variant),*];

            /// Name in the settings file.
            pub fn id(self) -> &'static str {
                match self { $(Action::$variant => stringify!($variant)),* }
            }

            /// Name in the menu.
            pub fn label(self) -> &'static str {
                match self { $(Action::$variant => $label),* }
            }

            fn defaults(self) -> &'static [Bind] {
                match self { $(Action::$variant => &[$($bind),*]),* }
            }
        }
    };
}

actions! {
    MoveForward, "Move forward", [K(C::KeyW)];
    MoveBack, "Move back", [K(C::KeyS)];
    MoveLeft, "Move left", [K(C::KeyA)];
    MoveRight, "Move right", [K(C::KeyD)];
    UpMovement, "Jump / Wallclimb / Wallrun / Vault", [K(C::Space)];
    DownMovement, "Roll / Coil / Slide / Dropdown", [K(C::ShiftLeft)];
    Crouch, "Crouch / Crawl / Downshift", [K(C::ControlLeft)];
    Charge, "Charge", [M(MouseButton::Middle)];
    VaultSwap, "Switch Vault Mode (Monkey / Speed)", [K(C::KeyG), K(C::KeyJ)];
    Quickturn180, "Quickturn 180", [K(C::KeyQ), M(MouseButton::Back)];
    Interact, "Interact (open and close doors)", [K(C::KeyF)];
    UseLeftArmGear, "Left-arm gear", [K(C::KeyE)];
    UseRightArmGear, "Right-arm gear (Anchor Hook)", [M(MouseButton::Left)];
    UseBackGear, "Back gear", [K(C::KeyR)];
    UseRightLeg, "Right-leg gear", [K(C::KeyV)];
    UseLeftLeg, "Left-leg gear", [K(C::KeyX)];
    Thrusters, "Thrusters (if set to a key)", [K(C::KeyC)];
    Loadout, "Gear & Gloves", [K(C::Tab)];
    Walk, "Walk", [K(C::AltLeft)];
    CameraMode, "First / third person", [K(C::F5)];
    DebugOverlay, "Tools overlay", [K(C::F1)];
    LightingCycle, "Time of day", [K(C::F2)];
    WeatherCycle, "Weather", [K(C::F3)];
    HideUi, "Hide all UIs", [K(C::F10), K(C::KeyH)];
    VelocityReadout, "Debug telemetry", [K(C::Equal), K(C::NumpadAdd)];
    Chat, "Chat", [K(C::KeyT)];
    Respawn, "Respawn", [K(C::Backspace)];
    RestartTrial, "Restart trial / mission / race / lesson", [K(C::F4)];
    SavePosition, "Save position (0.5s grounded)", [K(C::KeyK)];
    LoadPosition, "Load saved position", [K(C::KeyL)];
    NextSaveSlot, "Next save position slot", [K(C::KeyO)];
    TrialBoard, "Time trials", [K(C::KeyB)];
    MissionBoard, "Missions", [K(C::KeyM)];
    RaceBoard, "Races, and ready to start", [K(C::KeyN)];
}

impl Action {
    pub fn from_id(id: &str) -> Option<Self> {
        // Its name in files up to version 2.
        let id = if id.eq_ignore_ascii_case("GearLoadout") { "Loadout" } else { id };
        // And while both legs shared one slot.
        let id = if id.eq_ignore_ascii_case("UseLegGear") { "UseRightLeg" } else { id };
        Self::ALL.iter().copied().find(|a| a.id().eq_ignore_ascii_case(id))
    }

    /// What files up to version 2 had for this action unless changed. `Charge` was
    /// also sprint and roll then, and `Crouch` also slide, coil and dropdown.
    fn v2_defaults(self) -> &'static [Bind] {
        match self {
            Action::Charge => &[K(C::ShiftLeft)],
            Action::UseBackGear => &[K(C::KeyQ)],
            Action::Quickturn180 => &[K(C::KeyR), M(MouseButton::Back)],
            Action::Crouch => &[K(C::ControlLeft), K(C::KeyC)],
            Action::Thrusters => &[K(C::KeyF)],
            _ => self.defaults(),
        }
    }
}

/// At most this many inputs per action.
pub const SLOTS: usize = 2;

/// What happened when a bind was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rebind {
    Done,
    /// The input was on another action, which received our old one in exchange.
    Swapped(Action),
    /// The input was on another action, which now has nothing on it.
    Taken(Action),
    /// Not a bindable input.
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binds(BTreeMap<Action, Vec<Bind>>);

impl Default for Binds {
    fn default() -> Self {
        Self(Action::ALL.iter().map(|a| (*a, a.defaults().to_vec())).collect())
    }
}

impl Binds {
    pub fn get(&self, a: Action) -> &[Bind] {
        self.0.get(&a).map_or(&[], Vec::as_slice)
    }

    /// Text for menus and hints: `LeftControl / C`.
    pub fn text(&self, a: Action) -> String {
        let b = self.get(a);
        if b.is_empty() { "unbound".into() } else { b.iter().map(|b| b.name()).collect::<Vec<_>>().join(" / ") }
    }

    /// First input only, for tight spaces.
    pub fn short(&self, a: Action) -> &'static str {
        self.get(a).first().map_or("unbound", |b| match b {
            Bind::Mouse(MouseButton::Left) => "LMB",
            Bind::Mouse(MouseButton::Right) => "RMB",
            Bind::Mouse(MouseButton::Middle) => "MMB",
            Bind::Mouse(MouseButton::Back) => "M4",
            Bind::Mouse(MouseButton::Forward) => "M5",
            Bind::Key(C::ShiftLeft | C::ShiftRight) => "Shift",
            Bind::Key(C::ControlLeft | C::ControlRight) => "Ctrl",
            Bind::Key(C::AltLeft | C::AltRight) => "Alt",
            b => b.name(),
        })
    }

    pub fn owner(&self, bind: Bind) -> Option<Action> {
        self.0.iter().find(|(_, v)| v.contains(&bind)).map(|(a, _)| *a)
    }

    /// Put `bind` in `slot` of an action. An input can only do one thing, so a
    /// clash trades places instead of leaving two actions on one key.
    pub fn set(&mut self, action: Action, slot: usize, bind: Bind) -> Rebind {
        if !bind.allowed() || slot >= SLOTS {
            return Rebind::Refused;
        }
        let old = self.get(action).get(slot).copied();
        if old == Some(bind) {
            return Rebind::Done;
        }
        let owner = self.owner(bind);
        let mut result = Rebind::Done;
        if let Some(other) = owner {
            let theirs = self.0.get_mut(&other).expect("owner has binds");
            let at = theirs.iter().position(|b| *b == bind).expect("owner holds the bind");
            match old {
                Some(o) if other != action => {
                    theirs[at] = o;
                    result = Rebind::Swapped(other);
                }
                _ => {
                    theirs.remove(at);
                    if other != action {
                        result = if self.get(other).is_empty() { Rebind::Taken(other) } else { Rebind::Swapped(other) };
                    }
                }
            }
        }
        let ours = self.0.entry(action).or_default();
        match ours.get_mut(slot) {
            Some(b) => *b = bind,
            None => ours.push(bind),
        }
        result
    }

    pub fn clear(&mut self, action: Action, slot: usize) {
        if let Some(v) = self.0.get_mut(&action)
            && slot < v.len()
        {
            v.remove(slot);
        }
    }

    pub fn pressed(&self, a: Action, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        self.get(a).iter().any(|b| match b {
            Bind::Key(k) => keys.pressed(*k),
            Bind::Mouse(m) => mouse.pressed(*m),
        })
    }

    pub fn just_pressed(&self, a: Action, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        self.get(a).iter().any(|b| match b {
            Bind::Key(k) => keys.just_pressed(*k),
            Bind::Mouse(m) => mouse.just_pressed(*m),
        })
    }

    /// Bring a version 2 file up to date: keys somebody chose stay where they put
    /// them, everything else moves to today's defaults.
    pub fn from_v2(file: &BTreeMap<String, Vec<String>>) -> Self {
        let kept = file.iter().filter(|(id, names)| {
            Action::from_id(id).is_some_and(|a| names.iter().filter_map(|n| Bind::parse(n)).ne(a.v2_defaults().iter().copied()))
        });
        let mut kept: BTreeMap<String, Vec<String>> = kept.map(|(k, v)| (k.clone(), v.clone())).collect();
        // Someone crouching on Shift did it to slide and coil, which is Down now.
        if let Some(keys) = kept.remove("Crouch") {
            let shift = keys.iter().any(|n| Bind::parse(n) == Some(K(C::ShiftLeft)));
            kept.insert(if shift { Action::DownMovement } else { Action::Crouch }.id().into(), keys);
        }
        Self::from_names(&kept)
    }

    /// Files up to version 3 knew no key for doors, and had the thrusters where it is now.
    /// Whoever never touched either gets today's keys: doors on F, thrusters on C, and C no
    /// longer a second key for crouching. A key somebody chose stays where they put it.
    pub fn make_room_for_interact(&mut self, file: &BTreeMap<String, Vec<String>>) {
        if file.is_empty() || file.keys().any(|k| k.eq_ignore_ascii_case(Action::Interact.id())) {
            return;
        }
        let (f, c) = (K(C::KeyF), K(C::KeyC));
        self.0.insert(Action::Interact, vec![]);
        if self.get(Action::Thrusters) == [f] {
            let crouch = self.get(Action::Crouch).to_vec();
            if crouch == [K(C::ControlLeft), c] {
                self.0.insert(Action::Crouch, vec![crouch[0]]);
            }
            // With C on something else they have none of their own; the right-leg key fires
            // them as well.
            let free = self.owner(c).is_none();
            self.0.insert(Action::Thrusters, if free { vec![c] } else { vec![] });
        }
        let key = [C::KeyF, C::KeyZ, C::KeyU, C::KeyI, C::KeyO, C::KeyP, C::KeyK, C::KeyL].map(K).into_iter().find(|b| self.owner(*b).is_none());
        self.0.insert(Action::Interact, key.into_iter().collect());
    }

    /// Build from a file. Missing actions keep their defaults, unknown names are
    /// skipped, and a key listed twice stays with whoever has it first in the menu.
    fn from_names(file: &BTreeMap<String, Vec<String>>) -> Self {
        let mut out: BTreeMap<Action, Vec<Bind>> = BTreeMap::new();
        let mut used: Vec<Bind> = Vec::new();
        let named = |a: Action| file.iter().find(|(k, _)| Action::from_id(k) == Some(a)).map(|(_, v)| v);
        // One slot for both legs had both their keys; the second is the left leg's now.
        let shared = file.keys().any(|k| k.eq_ignore_ascii_case("UseLegGear")) && !file.keys().any(|k| k.eq_ignore_ascii_case("UseLeftLeg"));
        for a in Action::ALL {
            if let Some(names) = named(*a) {
                let mut v = Vec::new();
                let names: Vec<String> = if shared && *a == Action::UseRightLeg { names.iter().filter(|n| Bind::parse(n) != Some(K(C::KeyX))).cloned().collect() } else { names.clone() };
                for b in names.iter().filter_map(|n| Bind::parse(n)).take(SLOTS) {
                    if !used.contains(&b) {
                        used.push(b);
                        v.push(b);
                    }
                }
                out.insert(*a, v);
            }
        }
        // Defaults for actions the file predates. If they are all taken, any free key
        // is better than an action nobody can reach.
        for a in Action::ALL {
            out.entry(*a).or_insert_with(|| {
                let mut v: Vec<Bind> = a.defaults().iter().copied().filter(|b| !used.contains(b)).collect();
                if v.is_empty() {
                    v.extend([C::KeyF, C::KeyX, C::KeyV, C::KeyZ, C::KeyB, C::KeyN].map(K).into_iter().find(|b| !used.contains(b)));
                }
                used.extend(&v);
                v
            });
        }
        Self(out)
    }
}

impl Serialize for Binds {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // Menu order reads better than alphabetical order.
        s.collect_map(Action::ALL.iter().map(|a| (a.id(), self.get(*a).iter().map(|b| b.name()).collect::<Vec<_>>())))
    }
}

impl<'de> Deserialize<'de> for Binds {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::from_names(&BTreeMap::<String, Vec<String>>::deserialize(d)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole mapping, exactly as designed.
    const LEGACY: [(Action, &str); 34] = [
        (Action::MoveForward, "W"),
        (Action::MoveBack, "S"),
        (Action::MoveLeft, "A"),
        (Action::MoveRight, "D"),
        (Action::UpMovement, "Space"),
        (Action::DownMovement, "LeftShift"),
        (Action::Crouch, "LeftControl"),
        (Action::Charge, "MouseMiddle"),
        (Action::VaultSwap, "G / J"),
        (Action::Quickturn180, "Q / MouseBack"),
        (Action::Interact, "F"),
        (Action::UseLeftArmGear, "E"),
        (Action::UseRightArmGear, "MouseLeft"),
        (Action::UseBackGear, "R"),
        (Action::UseRightLeg, "V"),
        (Action::UseLeftLeg, "X"),
        (Action::Thrusters, "C"),
        (Action::Loadout, "Tab"),
        (Action::Walk, "LeftAlt"),
        (Action::CameraMode, "F5"),
        (Action::DebugOverlay, "F1"),
        (Action::LightingCycle, "F2"),
        (Action::WeatherCycle, "F3"),
        (Action::HideUi, "F10 / H"),
        (Action::VelocityReadout, "Equal / NumPlus"),
        (Action::Chat, "T"),
        (Action::Respawn, "Backspace"),
        (Action::RestartTrial, "F4"),
        (Action::SavePosition, "K"),
        (Action::LoadPosition, "L"),
        (Action::NextSaveSlot, "O"),
        (Action::TrialBoard, "B"),
        (Action::MissionBoard, "M"),
        (Action::RaceBoard, "N"),
    ];

    #[test]
    fn defaults_match_the_design_and_never_clash() {
        let b = Binds::default();
        for (a, key) in LEGACY {
            assert_eq!(b.text(a), key);
        }
        assert!(Action::ALL.iter().all(|a| LEGACY.iter().any(|l| l.0 == *a)), "an action is missing from the list");
        // Sprint has no key, and each merged label is gone for good.
        for a in Action::ALL {
            assert!(!a.label().to_lowercase().contains("sprint"), "{}", a.label());
        }
        assert_eq!(Action::Charge.label(), "Charge");
        assert_eq!(Action::DownMovement.label(), "Roll / Coil / Slide / Dropdown");
        assert_eq!(Action::Crouch.label(), "Crouch / Crawl / Downshift");
        let mut all: Vec<Bind> = Action::ALL.iter().flat_map(|a| b.get(*a).to_vec()).collect();
        let n = all.len();
        all.sort_by_key(|b| b.name());
        all.dedup();
        assert_eq!(all.len(), n, "two default actions share a key");
    }

    #[test]
    fn every_input_name_round_trips() {
        for (name, b) in NAMES {
            assert_eq!(Bind::parse(name), Some(*b));
            assert_eq!(b.name(), *name);
        }
        assert!(!Bind::Key(KeyCode::Escape).allowed());
    }

    #[test]
    fn conflicts_swap_instead_of_doubling_up() {
        let mut b = Binds::default();
        let e = Bind::Key(KeyCode::KeyE);
        assert_eq!(b.set(Action::UseBackGear, 0, e), Rebind::Swapped(Action::UseLeftArmGear));
        assert_eq!(b.short(Action::UseBackGear), "E");
        assert_eq!(b.short(Action::UseLeftArmGear), "R");
        assert_eq!(b.owner(e), Some(Action::UseBackGear));
    }

    #[test]
    fn taking_the_only_key_into_an_empty_slot_reports_it() {
        let mut b = Binds::default();
        // Walk has one input; put it in Chat's empty second slot.
        let alt = Bind::Key(KeyCode::AltLeft);
        assert_eq!(b.set(Action::Chat, 1, alt), Rebind::Taken(Action::Walk));
        assert_eq!(b.text(Action::Walk), "unbound");
        assert_eq!(b.text(Action::Chat), "T / LeftAlt");
    }

    #[test]
    fn rebinding_within_one_action_and_refusals() {
        let mut b = Binds::default();
        // C moves from slot 1 to slot 0 of the same action; no duplicate remains.
        b.clear(Action::Thrusters, 0);
        b.set(Action::Crouch, 1, Bind::Key(KeyCode::KeyC));
        assert_eq!(b.set(Action::Crouch, 0, Bind::Key(KeyCode::KeyC)), Rebind::Done);
        assert_eq!(b.get(Action::Crouch).iter().filter(|k| **k == Bind::Key(KeyCode::KeyC)).count(), 1);
        assert_eq!(b.set(Action::Crouch, 0, Bind::Key(KeyCode::Escape)), Rebind::Refused);
        assert_eq!(b.set(Action::Crouch, 0, Bind::Mouse(MouseButton::Other(9))), Rebind::Refused);
    }

    #[test]
    fn mouse_and_keyboard_both_trigger() {
        let b = Binds::default();
        let (mut keys, mut mouse) = (ButtonInput::default(), ButtonInput::default());
        assert!(!b.pressed(Action::Quickturn180, &keys, &mouse));
        mouse.press(MouseButton::Back);
        assert!(b.just_pressed(Action::Quickturn180, &keys, &mouse));
        mouse.release(MouseButton::Back);
        keys.press(KeyCode::KeyQ);
        assert!(b.pressed(Action::Quickturn180, &keys, &mouse));
    }

    #[test]
    fn hand_edited_files_are_repaired() {
        let file: BTreeMap<String, Vec<String>> = [
            ("moveforward", vec!["Up", "NoSuchKey"]),
            ("Chat", vec!["E"]),
            ("UseLeftArmGear", vec!["E", "G"]),
            ("SomethingOld", vec!["R"]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(String::from).collect()))
        .collect();
        let b = Binds::from_names(&file);
        assert_eq!(b.text(Action::MoveForward), "Up");
        // The gear comes first in the menu, so it keeps E.
        assert_eq!(b.text(Action::UseLeftArmGear), "E / G");
        assert_eq!(b.text(Action::Chat), "unbound");
        assert_eq!(b.text(Action::UseBackGear), "R", "actions missing from the file get defaults");
        assert_eq!(b.text(Action::VaultSwap), "J", "a default gives way to a key somebody chose");
    }

    fn file(rows: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        rows.iter().map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect())).collect()
    }

    #[test]
    fn untouched_version_2_binds_become_the_new_defaults() {
        let old = file(&[
            ("MoveForward", &["W"]),
            ("UpMovement", &["Space"]),
            ("Charge", &["LeftShift"]),
            ("Crouch", &["LeftControl", "C"]),
            ("UseLeftArmGear", &["E"]),
            ("UseBackGear", &["Q"]),
            ("Quickturn180", &["R", "MouseBack"]),
            ("GearLoadout", &["Tab"]),
            ("Walk", &["LeftAlt"]),
        ]);
        assert_eq!(Binds::from_v2(&old), Binds::default());
    }

    #[test]
    fn changed_version_2_binds_are_kept() {
        // Half way there by hand: Charge on the wheel, Q and R swapped.
        let old = file(&[("Charge", &["MouseMiddle"]), ("Crouch", &["LeftControl", "C"]), ("UseBackGear", &["R"]), ("Quickturn180", &["Q", "MouseBack"]), ("GearLoadout", &["Tab"])]);
        assert_eq!(Binds::from_v2(&old), Binds::default(), "roll gets its own key back");
        // Somebody's own choices win, even over a new default.
        let old = file(&[("Charge", &["F"]), ("Chat", &["G"]), ("GearLoadout", &["B"]), ("Crouch", &["LeftShift"]), ("Respawn", &[])]);
        let b = Binds::from_v2(&old);
        assert_eq!((b.text(Action::Charge), b.text(Action::Chat), b.text(Action::Loadout)), ("F".into(), "G".into(), "B".into()));
        assert_eq!(b.text(Action::VaultSwap), "J");
        assert_eq!(b.text(Action::Respawn), "unbound", "cleared on purpose stays cleared");
        assert_eq!((b.text(Action::DownMovement), b.text(Action::Crouch)), ("LeftShift".into(), "LeftControl".into()));
        // Nothing that can be played with is ever left without a key.
        let b = Binds::from_v2(&file(&[("Walk", &["LeftShift"]), ("Chat", &["MouseMiddle"])]));
        assert_eq!((b.text(Action::Walk), b.text(Action::DownMovement), b.text(Action::Charge)), ("LeftShift".into(), "F".into(), "X".into()));
    }

    #[test]
    fn numbered_mouse_buttons_are_understood() {
        assert_eq!(Bind::parse("MouseButton3"), Some(Bind::Mouse(MouseButton::Middle)));
        assert_eq!(Bind::parse("mousebutton4"), Some(Bind::Mouse(MouseButton::Back)));
        assert_eq!(Bind::parse("MouseButton9"), None);
    }
}
