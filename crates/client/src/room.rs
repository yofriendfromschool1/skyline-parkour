//! What everybody in a room has in common: the clock of the world, the hour, the weather.

use crate::args::Args;
use crate::binds::Action;
use crate::city_view::CityRes;
use crate::menu::Menu;
use crate::player::Focus;
use crate::session::{NOTICE, Session};
use crate::settings::{Environment, Settings};
use bevy::prelude::*;
use shared::climate::{Air, Choice, Climate, HOURS, Weather};
use shared::net::Status;

#[derive(Resource, Default)]
pub struct Room {
    /// Seconds on the clock of the world. Cars, clouds, rain and lightning go by it.
    pub clock: f64,
    pub climate: Climate,
    /// The hour, and what the air is like, just now.
    pub hour: f32,
    pub air: Air,
    /// Goes up when the hour was changed by hand: light from before is worth nothing.
    pub jumps: u32,
    seed: u64,
}

impl Room {
    pub fn weather(&self) -> Weather {
        self.climate.weather(self.seed, self.clock)
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }
}

impl Environment {
    /// What the settings ask for, from this hour on.
    pub fn choice(&self, hour: f32) -> Choice {
        Choice { hour, cycle: self.cycle.then_some(self.day_minutes), weather: self.weather }
    }
}

/// What a room begins with: the command line's word first, then the settings'.
pub fn first(args: &Args, settings: &Settings) -> Choice {
    let e = &settings.environment;
    let mut c = if args.automated() {
        Choice::default()
    } else if e.live_sync {
        // Initialize immediately from offline local system clock so restarts never flash stale time.
        let (hour, _) = crate::live_weather::local_clock();
        Choice { hour, cycle: None, weather: e.weather }
    } else {
        e.choice(e.hour)
    };
    if let Some(h) = args.hour {
        (c.hour, c.cycle) = (h, None);
    }
    if let Some(m) = args.cycle {
        c.cycle = Some(m);
    }
    if let Some(w) = args.weather {
        c.weather = w;
    }
    c
}

pub fn setup(mut commands: Commands, args: Res<Args>, settings: Res<Settings>) {
    let c = first(&args, &settings);
    commands.insert_resource(Room { climate: Climate { now: c, before: c, ..default() }, clock: args.clock.unwrap_or(0.0), hour: c.hour, ..default() });
}

/// Keep to the server's clock, or run one of our own where there is none.
pub fn tick(mut room: ResMut<Room>, session: Res<Session>, city: Res<CityRes>, args: Res<Args>, time: Res<Time<Real>>) {
    let r = &mut *room;
    r.seed = city.city.seed;
    r.clock = match (&session.net, args.clock) {
        // Pictures to compare are all of the same moment.
        (_, Some(c)) if args.still => c,
        (Some(n), _) if n.status() == Status::Connected => n.world_clock(),
        _ => r.clock + time.delta_secs_f64(),
    };
    (r.hour, r.air) = (r.climate.hour(r.clock), r.climate.air(r.seed, r.clock));
}

/// Choose hour and weather, for everybody here.
pub fn choose(room: &mut Room, session: &mut Session, choice: Choice) {
    match &mut session.net {
        // The answer of the server is what counts.
        Some(n) if n.status() == Status::Connected => n.climate(choice),
        _ => {
            let clock = room.clock;
            hear(room, { let mut c = room.climate; c.choose(choice, clock); c });
        }
    }
}

/// The room's climate is this now.
pub fn hear(room: &mut Room, climate: Climate) {
    let was = room.climate.hour(room.clock);
    room.climate = climate;
    let off = (climate.hour(room.clock) - was + 12.0).rem_euclid(24.0) - 12.0;
    if off.abs() > 0.3 {
        room.jumps += 1;
    }
}

/// The two keys: on to the next hour with a name, and to the next weather.
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    (focus, menu): (Res<Focus>, Res<Menu>),
    mut settings: ResMut<Settings>,
    (mut room, mut session): (ResMut<Room>, ResMut<Session>),
    args: Res<Args>,
) {
    if !focus.game || menu.page != crate::menu::Page::Closed {
        return;
    }
    let hit = |a: Action| settings.binds.just_pressed(a, &keys, &mouse);
    let (hour, weather) = (hit(Action::LightingCycle), hit(Action::WeatherCycle));
    if hour {
        let (name, h) = after(room.hour);
        settings.environment.hour = h;
        session.say(name, NOTICE);
    }
    if weather {
        settings.environment.weather = settings.environment.weather.next();
        session.say(settings.environment.weather.label(), NOTICE);
    }
    if hour || weather {
        let from = if hour { settings.environment.hour } else { room.hour };
        choose(&mut room, &mut session, settings.environment.choice(from));
        crate::menu::save(&settings, &args);
    }
}

/// The next hour with a name.
pub fn after(hour: f32) -> (&'static str, f32) {
    *HOURS.iter().min_by(|a, b| {
        let to = |h: f32| (h - hour - 0.25).rem_euclid(24.0);
        to(a.1).total_cmp(&to(b.1))
    }).expect("there are some")
}

/// The name nearest to an hour, or the time itself between two.
pub fn name_of(hour: f32) -> String {
    let near = HOURS.iter().find(|h| ((h.1 - hour + 12.0).rem_euclid(24.0) - 12.0).abs() < 0.12);
    near.map_or_else(|| format!("{:02}:{:02}", hour as u32, (hour.fract() * 60.0) as u32), |h| h.0.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hour_key_goes_round_the_day() {
        let mut h = 13.0;
        let names: Vec<_> = (0..5).map(|_| { let n = after(h); h = n.1; n.0 }).collect();
        assert_eq!(names, ["Golden Sunset", "Midnight", "Dawn", "Day", "Golden Sunset"]);
        assert_eq!((name_of(13.0), name_of(15.5)), ("Day".into(), "15:30".into()));
        assert_eq!(after(23.0).0, "Midnight");
    }

    #[test]
    fn the_command_line_speaks_before_the_settings() {
        let s = Settings { environment: Environment { hour: 18.95, cycle: true, day_minutes: 20.0, weather: Weather::Snow, ..default() }, ..default() };
        assert_eq!(first(&Args::default(), &s), Choice { hour: 18.95, cycle: Some(20.0), weather: Weather::Snow });
        let a = Args { hour: Some(0.0), weather: Some(Weather::Rain), ..default() };
        assert_eq!(first(&a, &s), Choice { hour: 0.0, cycle: None, weather: Weather::Rain });
        // Pictures and measurements do not depend on somebody's own sky.
        let a = Args { shot: Some("x.png".into()), ..default() };
        assert_eq!(first(&a, &s), Choice::default());
    }
}
