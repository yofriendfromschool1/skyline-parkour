//! `--soak <n>`: switch every graphics mode live, over and over, and watch what stays
//! behind on the graphics card. Coming back to the same mode has to come back to the
//! same amount of memory.

use crate::args::Args;
use crate::session::Screen;
use crate::settings::{Latency, Lighting, Preset, Settings, Sync, Upscaling};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;

/// The round every lap makes. It starts and ends with the heaviest.
/// Every way of upscaling is switched on and off again on the way, DLSS with and without
/// rays where the card has it, and Frame Warp with every other one.
const ROUND: [(Preset, Lighting, Upscaling); 10] = [
    (Preset::Ultra, Lighting::PathTraced, Upscaling::Off),
    (Preset::Ultra, Lighting::Standard, Upscaling::Fsr),
    (Preset::Low, Lighting::Standard, Upscaling::Off),
    (Preset::High, Lighting::Traced, Upscaling::Dlss),
    (Preset::Medium, Lighting::Standard, Upscaling::Off),
    (Preset::Medium, Lighting::PathTraced, Upscaling::Fsr),
    (Preset::High, Lighting::Standard, Upscaling::Dlss),
    (Preset::Ultra, Lighting::Standard, Upscaling::Off),
    (Preset::Ultra, Lighting::PathTraced, Upscaling::Dlss),
    (Preset::Ultra, Lighting::Traced, Upscaling::Off),
];
/// Seconds in each.
const STAY: f32 = 0.9;

/// How much may come on top once everything has been seen: megabytes on the card, and
/// pictures (sizes of text that come up for the first time).
const SPARE_MB: f32 = 12.0;
/// Rays get a copy of each kind of car when the first of it comes near, so the count of
/// meshes and materials follows the traffic a little. There are 24 switches between what
/// is compared: one thing lost at every other of them is already too many.
const SPARE_THINGS: usize = 12;
const SPARE_IMAGES: usize = 6;

#[derive(Default)]
pub struct Soak {
    clock: f32,
    step: usize,
    laps: Vec<Lap>,
}

struct Lap {
    mb: f32,
    reserved: f32,
    assets: [usize; 3],
    names: HashMap<String, (usize, u64)>,
}

/// Names without the numbers in them, so that the many of a kind count as one.
fn kind(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
    while s.contains("##") {
        s = s.replace("##", "#");
    }
    if s.contains("AssetId") { "mesh structure".into() } else { s }
}

pub fn run(
    args: Res<Args>,
    screen: Res<State<Screen>>,
    time: Res<Time<Real>>,
    mut settings: ResMut<Settings>,
    device: Option<Res<RenderDevice>>,
    (images, meshes, mats): (Res<Assets<Image>>, Res<Assets<Mesh>>, Res<Assets<StandardMaterial>>),
    mut s: Local<Soak>,
    mut active: Option<ResMut<crate::modes_client::ActiveMode>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(times) = args.soak else { return };
    if *screen.get() != Screen::Playing {
        return;
    }
    s.clock += time.delta_secs().min(0.1);
    let first = 5.0;
    if s.clock < first + s.step as f32 * STAY {
        return;
    }
    // At the end of its stay, a mode has what it needs and has let go of the last one's.
    if s.step > 0 && (s.step - 1).is_multiple_of(ROUND.len()) {
        let mut lap = Lap { mb: 0.0, reserved: 0.0, assets: [images.len(), meshes.len(), mats.len()], names: default() };
        if let Some(r) = device.as_ref().and_then(|d| d.wgpu_device().generate_allocator_report()) {
            (lap.mb, lap.reserved) = (r.total_allocated_bytes as f32 / 1048576.0, r.total_reserved_bytes as f32 / 1048576.0);
            for a in &r.allocations {
                let e = lap.names.entry(kind(&a.name)).or_default();
                *e = (e.0 + 1, e.1 + a.size);
            }
        }
        println!("soak: after {} switches {:.0} MB in use, {:.0} MB reserved; {} images, {} meshes, {} materials", s.step - 1, lap.mb, lap.reserved, lap.assets[0], lap.assets[1], lap.assets[2]);
        if let Some(old) = s.laps.last() {
            let mut grown: Vec<_> = lap.names.iter().map(|(n, v)| (n, v.0 as i64 - old.names.get(n).map_or(0, |o| o.0 as i64), v.1 as i64 - old.names.get(n).map_or(0, |o| o.1 as i64))).filter(|g| g.1 != 0 || g.2.abs() > 100_000).collect();
            grown.sort_by_key(|g| -g.2);
            for (n, count, bytes) in grown.iter().take(14) {
                println!("    {count:+} {:+.1} MB  {n}", *bytes as f32 / 1048576.0);
            }
        }
        s.laps.push(lap);
    }
    if s.step > times && (s.step - 1).is_multiple_of(ROUND.len()) {
        // The first two laps fill caches that are meant to stay.
        let base = s.laps.len().min(3) - 1;
        let flat = |a: &Lap, b: &Lap| b.mb - a.mb < SPARE_MB && b.assets[0] <= a.assets[0] + SPARE_IMAGES && (1..3).all(|k| b.assets[k] < a.assets[k] + SPARE_THINGS);
        let n = s.laps.len();
        let (a, b) = (&s.laps[base], &s.laps[n - 1]);
        let mut ok = n < 4 || flat(a, b);
        // A pool that had to grow once looks like a leak from close up. A leak goes on:
        // whatever has grown gets up to four more laps to show that it has stopped.
        if !ok {
            let still = n >= 6 && flat(&s.laps[n - 3], b);
            if !still && s.step <= times + ROUND.len() * 4 {
                println!("soak: grown by {:+.1} MB, one more lap to see whether it goes on", b.mb - a.mb);
            } else {
                ok = still && b.mb - a.mb < SPARE_MB * 4.0;
            }
            if still || s.step > times + ROUND.len() * 4 {
                println!("soak: {} {:+.1} MB in one step, assets {:?} then {:?}", if ok { "PASSED" } else { "FAILED" }, b.mb - a.mb, a.assets, b.assets);
                exit.write(if ok { AppExit::Success } else { AppExit::error() });
                return;
            }
        } else {
            println!("soak: PASSED {:+.1} MB, assets {:?} then {:?}", b.mb - a.mb, a.assets, b.assets);
            exit.write(AppExit::Success);
            return;
        }
    }
    let g = &mut settings.graphics;
    let k = s.step % ROUND.len();
    match args.ui.as_deref() {
        Some("sync") => (g.preset, g.lighting, g.sync) = (Preset::Low, Lighting::Standard, Sync::ALL[k % 3]),
        Some("latency") => (g.preset, g.lighting, g.low_latency) = (Preset::Low, Lighting::Standard, Latency::ALL[k % 3]),
        Some("all") => (g.sync, g.low_latency, g.lighting, g.preset) = (Sync::ALL[k / 3 % 3], Latency::ALL[k % 3], Lighting::ALL[k / 2 % 3], Preset::ALL[k / 5 % 4]),
        _ => {
            (g.preset, g.lighting, g.upscaling) = ROUND[k];
            g.frame_warp = k.is_multiple_of(2);
            g.frame_gen = k.is_multiple_of(3);
            // Exercise live Legacy <-> Reborn AND Free Roam <-> Floor Is Lava <-> Tag <-> Hide & Seek swaps
            // while returning cleanly to Free Roam Legacy for each apples-to-apples lap check.
            if let Some(a) = active.as_deref_mut() {
                a.pending = match k {
                    2 => Some(crate::modes_client::PendingMode::Tag(shared::modes::TagVariant::Classic)),
                    3 => Some(crate::modes_client::PendingMode::FloorIsLava),
                    6 => Some(crate::modes_client::PendingMode::HideSeek { player_seeker: false }),
                    7 => Some(crate::modes_client::PendingMode::Leave),
                    _ => a.pending,
                };
            }
            settings.gameplay.mode = if (4..=5).contains(&k) { shared::GameMode::Reborn } else { shared::GameMode::Legacy };
            settings.environment.weather = match k % 4 {
                0 => shared::climate::Weather::Clear,
                1 => shared::climate::Weather::Snow,
                2 => shared::climate::Weather::Rain,
                _ => shared::climate::Weather::Storm,
            };
        }
    }
    s.step += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Phase;
    use crate::city_view::{self, CityMaterials, FacadeMaterial};
    use crate::graphics::{self, Quality};
    use crate::harness::Game;
    use crate::rays::{self, Able, ForRays};
    use crate::sky::{self, Skies};
    use bevy::post_process::auto_exposure::AutoExposureCompensationCurve;

    /// The same switching without a graphics card, so that every test run does it.
    #[test]
    fn switching_modes_forty_times_leaves_nothing_behind() {
        let mut g = Game::playing();
        g.app.init_asset::<FacadeMaterial>().init_asset::<city_view::OutdoorMaterial>().init_resource::<CityMaterials>().init_resource::<rays::Scene>().init_resource::<rays::Strips>().init_resource::<rays::Moving>().init_asset::<AutoExposureCompensationCurve>();
        g.app.init_resource::<crate::upscale::Scale>().insert_resource(Able(true)).insert_resource(Skies::blank()).insert_resource(Quality::of(Preset::Low));
        g.app.add_systems(Update, (graphics::apply, city_view::make_materials, sky::follow, sky::apply, rays::switch, rays::furnish, rays::follow).chain().in_set(Phase::World));
        let count = |g: &mut Game| {
            let pieces = g.app.world_mut().query_filtered::<(), With<ForRays>>().iter(g.app.world()).count();
            let w = g.app.world();
            ([w.resource::<Assets<Image>>().len(), w.resource::<Assets<Mesh>>().len(), w.resource::<Assets<StandardMaterial>>().len(), w.resource::<Assets<FacadeMaterial>>().len(), w.resource::<Assets<AutoExposureCompensationCurve>>().len()], pieces)
        };
        let mut seen: Vec<([usize; 5], usize)> = vec![];
        for k in 0..40 {
            let (preset, lighting, _) = ROUND[k % ROUND.len()];
            let mut s = g.app.world_mut().resource_mut::<Settings>();
            (s.graphics.preset, s.graphics.lighting) = (preset, lighting);
            g.frames(6);
            let now = count(&mut g);
            assert_eq!(now.1 > 500, lighting != Lighting::Standard, "{} pieces of the city for rays in {lighting:?}", now.1);
            assert_eq!(g.app.world().resource::<Quality>().preset, preset);
            // Every round is the same as the one before, not a little more.
            if k >= 2 * ROUND.len() {
                assert_eq!(now, seen[k - ROUND.len()], "after {k} switches, {preset:?} {lighting:?}");
            }
            seen.push(now);
        }
    }

    /// Everything that only stands about, away and back again, over and over: the same city
    /// each time, and not one mesh more on the card.
    #[test]
    fn clearing_props_again_and_again_leaves_nothing_behind() {
        let mut g = Game::playing();
        g.app.init_asset::<FacadeMaterial>().init_asset::<city_view::OutdoorMaterial>().init_resource::<CityMaterials>().insert_resource(Quality::of(Preset::Low));
        g.app.add_systems(Update, (city_view::make_materials, build.run_if(run_once), city_view::tidy).chain().in_set(Phase::World));
        fn build(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mats: Res<CityMaterials>, city: Res<city_view::CityRes>) {
            city_view::spawn_city(&mut commands, &mut meshes, &mats, &city.city, false);
        }
        let mut seen: Vec<(usize, usize)> = vec![];
        for k in 0..10 {
            g.app.world_mut().resource_mut::<Settings>().gameplay.disable_props = k % 2 == 1;
            g.frames(4);
            let drawn = g.app.world_mut().query::<&Mesh3d>().iter(g.app.world()).count();
            let now = (g.app.world().resource::<Assets<Mesh>>().len(), drawn);
            if k == 1 {
                assert!(now.0 < seen[0].0, "nothing was cleared: {now:?} of {:?}", seen[0]);
            }
            if k >= 2 {
                assert_eq!(now, seen[k - 2], "after {k} times");
            }
            // The rules know as well, in the same moment.
            assert_eq!(g.app.world().resource::<city_view::CityRes>().world.clutter_cleared(), k % 2 == 1);
            seen.push(now);
        }
    }
}
