//! Legacy <-> Reborn and every activity mode, over and over, in the whole game as `main`
//! wires it, by way of its own menus, with everything on that hangs things on runners:
//! faded arms and body, glove trails, traced light, bots. A command for something that is
//! gone panics here just as it would under a player, and whatever a switch leaves behind
//! is counted.
//!
//! The crash this was written for: with see-through arms or body, the fade was laid over a
//! garment in the same frame the other mode's clothes replaced it.

use crate::city_view::{CityRes, FacadeMaterial, OutdoorMaterial};
use crate::harness::Game;
use crate::modes_client::ActiveMode;
use crate::player::Player;
use crate::session::{Screen, Session};
use crate::settings::{Lighting, Settings};
use crate::veil::{Veil, Veiled};
use crate::audio::Pcm;
use bevy::audio::AudioPlayer;
use bevy::prelude::*;
use shared::GameMode;
use shared::loadout::Glove;

fn city(w: &World) -> &shared::city::City {
    &w.resource::<CityRes>().city
}

fn playing(w: &World) -> bool {
    *w.resource::<State<Screen>>().get() == Screen::Playing
}

fn set(g: &mut Game, change: impl FnOnce(&mut Settings)) {
    change(&mut g.app.world_mut().resource_mut::<Settings>());
}

/// How see-through the arms and the body are.
fn fade(g: &mut Game, arms: f32, body: f32) {
    set(g, |s| (s.visuals.arms_transparency, s.visuals.body_transparency) = (arms, body));
}

/// Another pair of gloves: clothes change without the city changing.
fn wear(g: &mut Game, glove: Glove) {
    g.app.world_mut().resource_mut::<Player>().loadout.glove = glove;
    g.frames(6);
}

/// Escape, then the row with this on it.
fn pause(g: &mut Game, row: &str) {
    g.tap(KeyCode::Escape);
    g.frames(10);
    g.click(row);
}

fn switch_mode(g: &mut Game) {
    let want = city(g.app.world()).mode.toggle();
    pause(g, "Switch Mode");
    g.until("the other city, with its session", |w| city(w).mode == want && !city(w).is_lava_map && playing(w) && w.resource::<Session>().net.is_some());
    g.frames(40);
}

fn lava(g: &mut Game) {
    pause(g, "Floor Is Lava");
    g.until("the lava city", |w| city(w).is_lava_map && w.resource::<ActiveMode>().lava.is_some());
    g.frames(90);
    let worn = g.app.world().resource::<Player>().sim.loadout;
    // Reborn's look carries no perks of its own; in Legacy the glove may be anything but a tool.
    assert!(worn.trial_legal(), "gear that skips a climb went up the tower: {worn:?}");
}

fn play_mode(g: &mut Game, row: &str, started: impl Fn(&ActiveMode) -> bool) {
    pause(g, "Play Modes");
    g.frames(10);
    g.click(row);
    g.until(row, |w| started(w.resource::<ActiveMode>()));
    g.frames(90);
}

/// A lap through everything that rebuilds a city, hands out bots or changes clothes.
/// Starts and ends in Legacy, free roam.
fn lap(g: &mut Game) {
    // Arms mostly gone and no body: what the player this crashed under had set.
    fade(g, 0.8, 1.0);
    wear(g, Glove::Radiant);
    g.press(KeyCode::KeyW);
    switch_mode(g); // Reborn
    set(g, |s| (s.visuals.third_person, s.graphics.lighting) = (true, Lighting::Traced));
    switch_mode(g); // Legacy
    set(g, |s| s.visuals.third_person = false);
    wear(g, Glove::default());
    lava(g);
    switch_mode(g); // out of the lava into Reborn
    lava(g);
    pause(g, "Leave Floor Is Lava");
    g.until("free roam again", |w| !city(w).is_lava_map);
    g.frames(40);
    // Now the body is there to be faded as well.
    fade(g, 0.35, 0.25);
    set(g, |s| s.gameplay.disable_props = true);
    wear(g, Glove::Radiant);
    play_mode(g, "Tag — Classic", |a| a.tag.is_some());
    switch_mode(g); // Legacy, with bots about
    set(g, |s| s.gameplay.disable_props = false);
    play_mode(g, "Hide & Seek — Hider", |a| a.hide_seek.is_some());
    switch_mode(g); // Reborn
    play_mode(g, "Tag — Infection", |a| a.tag.is_some());
    play_mode(g, "Return to Free Roam", |a| a.tag.is_none());
    // The other way of changing cities: from the main menu.
    g.release(KeyCode::KeyW);
    pause(g, "Leave to main menu");
    g.until("the main menu", |w| !playing(w));
    g.frames(10);
    set(g, |s| s.gameplay.mode = GameMode::Legacy);
    g.until("Legacy behind the menu", |w| city(w).mode == GameMode::Legacy);
    g.frames(10);
    g.click("Play solo");
    g.until("playing again", |w| playing(w) && w.resource::<Session>().net.is_some());
    g.frames(40);
}

/// What there is once everything has been put away again and things have settled.
fn left_over(g: &mut Game) -> Vec<(&'static str, usize)> {
    fade(g, 0.0, 0.0);
    set(g, |s| {
        s.visuals.third_person = false;
        s.graphics.lighting = Lighting::Standard;
    });
    // Longer than any message, spark or ghost of an effect lasts.
    g.frames(900);
    let w = g.app.world_mut();
    let meshes = w.query::<&Mesh3d>().iter(w).count();
    let ui = w.query::<&Node>().iter(w).count();
    // Without speakers no sound ever ends, so sounds are not counted.
    let entities = w.query_filtered::<Entity, (Without<AudioPlayer>, Without<AudioPlayer<Pcm>>)>().iter(w).count();
    let orphans = w.query_filtered::<(), (With<Veiled>, Without<ChildOf>)>().iter(w).count();
    assert_eq!(orphans, 0, "veils left hanging in the world");
    vec![
        ("entities", entities),
        ("meshes drawn", meshes),
        ("ui nodes", ui),
        ("mesh assets", w.resource::<Assets<Mesh>>().len()),
        ("materials", w.resource::<Assets<StandardMaterial>>().len()),
        ("images", w.resource::<Assets<Image>>().len()),
        ("facades", w.resource::<Assets<FacadeMaterial>>().len()),
        ("outdoor", w.resource::<Assets<OutdoorMaterial>>().len()),
        ("veils", w.resource::<Assets<Veil>>().len()),
    ]
}

#[test]
fn switching_cities_and_modes_in_the_whole_game_never_panics_or_leaks() {
    let mut g = Game::whole();
    let mut seen = vec![];
    for k in 0..4 {
        lap(&mut g);
        let now = left_over(&mut g);
        println!("lap {k}: {now:?}");
        seen.push(now);
    }
    // The first lap fills what is meant to stay; after that every lap ends the same.
    assert_eq!(seen[3], seen[2], "a lap leaves something behind");
}
