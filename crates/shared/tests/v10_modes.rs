//! V10 competitive & social game mode tests: Tag, Hide & Seek, Ranked ELO & ModeBot.

use shared::GameMode;
use shared::glam::Vec3;
use shared::modes::{
    CAPTURE_RADIUS, HIDE_SECS, HideSeekMatch, HideSeekPhase, ModeBot, PULSE_INTERVAL, PulseTier,
    RankTier, RankedProfile, TAG_IMMUNITY, TAG_RADIUS, TAG_ROUND_SECS, TagMatch, TagVariant,
};
use shared::movement::Tuning;
use shared::progress::Progress;
use shared::world::{Features, Role, Solid, Surface};

#[test]
fn classic_tag_transfers_it_with_immunity_and_picks_lowest_it_time() {
    let players = vec![
        (1, "Alpha".into(), Vec3::new(0.0, 0.0, 0.0)),
        (2, "Bravo".into(), Vec3::new(1.0, 0.0, 0.0)),
        (3, "Charlie".into(), Vec3::new(40.0, 0.0, 0.0)),
    ];
    let mut m = TagMatch::new(TagVariant::Classic, false, players, 1);
    assert!(m.is_it(1));
    assert!(!m.is_it(2));

    // Step within TAG_RADIUS (1.4 m): Alpha tags Bravo.
    let ev = m.step(0.1);
    assert_eq!(ev, Some((1, 2)), "Alpha must tag Bravo within {TAG_RADIUS} m");
    assert!(!m.is_it(1) && m.is_it(2));

    // Tag-back immunity (1.5 s) blocks instant re-tag while Alpha & Bravo still touch.
    assert!(m.step(0.5).is_none(), "tag-back must be blocked during {TAG_IMMUNITY} s immunity");
    assert!(m.is_it(2));

    // After immunity expires, Bravo can tag Alpha back.
    let ev2 = m.step(1.2);
    assert_eq!(ev2, Some((2, 1)), "re-tag should work after immunity expires");

    // Advance to end of 3:00 round: Charlie (0.0 s IT) must win.
    m.update_pos(3, Vec3::new(120.0, 0.0, 0.0));
    m.step(TAG_ROUND_SECS);
    assert!(m.finished);
    assert_eq!(m.winner, "Charlie");
}

#[test]
fn infection_tag_converts_all_runners_and_ends_round() {
    let players = vec![
        (1, "Patient0".into(), Vec3::new(0.0, 0.0, 0.0)),
        (2, "RunnerA".into(), Vec3::new(0.8, 0.0, 0.0)),
        (3, "RunnerB".into(), Vec3::new(10.0, 0.0, 0.0)),
    ];
    let mut m = TagMatch::new(TagVariant::Infection, false, players, 1);
    assert_eq!(m.step(0.1), Some((1, 2)));
    assert!(m.is_it(1) && m.is_it(2) && !m.is_it(3));
    assert!(!m.finished);

    // Wait out immunity, move next to RunnerB, infect final survivor -> round finishes.
    m.step(TAG_IMMUNITY + 0.2);
    m.update_pos(3, Vec3::new(0.5, 0.0, 0.0));
    assert!(m.step(0.1).is_some());
    assert!(m.finished, "infection round must finish once every runner is converted");
}

#[test]
fn hide_and_seek_enforces_hide_veil_35s_pulse_and_capture() {
    let center = Vec3::ZERO;
    let players = vec![
        (1, "Seeker".into(), center),
        (2, "HiderA".into(), Vec3::new(50.0, 0.0, 0.0)),
        (3, "HiderB".into(), Vec3::new(140.0, 0.0, 0.0)),
    ];
    let mut hs = HideSeekMatch::new(center, players, 1);
    assert_eq!(hs.phase, HideSeekPhase::Hide);
    assert!(hs.seeker_veiled(1) && !hs.seeker_veiled(2));

    // Trying to move seeker during hide phase keeps them pinned at hub.
    hs.update_pos(1, Vec3::new(90.0, 0.0, 0.0));
    assert_eq!(hs.players[0].pos, center);

    // After 30 s hide phase transitions to Seek.
    hs.step(HIDE_SECS + 0.1);
    assert_eq!(hs.phase, HideSeekPhase::Seek);
    assert!(!hs.seeker_veiled(1));

    // 35 s pulse fires warm/cold proximity indicator.
    let (pulsed, cap) = hs.step(PULSE_INTERVAL + 0.1);
    assert!(pulsed && cap.is_none());
    assert_eq!(hs.pulse_seq, 1);
    assert_eq!(hs.pulse_tier, PulseTier::Warm, "50 m distance must classify as Warm");

    // Moving seeker within CAPTURE_RADIUS (1.6 m) captures HiderA, then HiderB finishes match.
    hs.update_pos(1, Vec3::new(50.0 + CAPTURE_RADIUS * 0.5, 0.0, 0.0));
    assert_eq!(hs.step(0.1).1, Some(2));
    assert_eq!(hs.phase, HideSeekPhase::Seek);
    hs.update_pos(1, Vec3::new(140.0, 0.0, 0.0));
    assert_eq!(hs.step(0.1).1, Some(3));
    assert_eq!(hs.phase, HideSeekPhase::Finished);
    assert_eq!(hs.winner, "Seekers");
}

#[test]
fn ranked_profile_tracks_separate_legacy_and_reborn_tiers_and_elo() {
    let mut rp = RankedProfile::default();
    assert_eq!(rp.tier(GameMode::Legacy), RankTier::Silver);
    assert_eq!(rp.tier(GameMode::Reborn), RankTier::Silver);

    let gain = rp.apply_match(GameMode::Legacy, 1200, 1.0);
    assert!(gain > 16, "beating higher-rated opponent should grant >16 ELO, got {gain}");
    assert_eq!(rp.reborn_elo, 1000, "Legacy & Reborn ratings must remain strictly isolated");

    let trial_gain = rp.apply_solo_trial(GameMode::Reborn, 30_000, 22_000);
    assert!(trial_gain > 0, "beating solo trial par must award positive ELO");
    assert_eq!(rp.matches(GameMode::Reborn), 1);

    assert_eq!(RankTier::tier_of(800), RankTier::Bronze);
    assert_eq!(RankTier::tier_of(1000), RankTier::Silver);
    assert_eq!(RankTier::tier_of(1150), RankTier::Gold);
    assert_eq!(RankTier::tier_of(1350), RankTier::Platinum);
    assert_eq!(RankTier::tier_of(1600), RankTier::Diamond);
    assert_eq!(RankTier::tier_of(1850), RankTier::Master);
    assert_eq!(RankTier::tier_of(2100), RankTier::SkylineApex);

    // Ensure Progress contains ranked cleanly.
    let prog = Progress { ranked: rp.clone(), ..Default::default() };
    assert_eq!(prog.ranked, rp);
}

#[test]
fn mode_bot_moves_with_real_physics_to_chase_and_evade() {
    let floor = Solid::from_min_max(Vec3::new(-120.0, -1.0, -120.0), Vec3::new(120.0, 0.0, 120.0), Surface::Concrete, Role::Ground);
    let world = shared::BoxWorld::new([&floor]);
    let feat = Features::new(vec![], vec![], vec![]);
    let tune = Tuning::default();

    let mut chaser = ModeBot::new(1, "Chaser", Vec3::new(0.0, 0.0, 0.0), Vec3::ZERO, GameMode::Legacy);
    let start_d = chaser.sim.pos.distance(Vec3::new(20.0, 0.0, 0.0));
    for _ in 0..90 {
        chaser.step_bot(Vec3::new(20.0, 0.0, 0.0), false, false, Vec3::ZERO, &world, &feat, &tune, 1.0 / 120.0);
    }
    assert!(chaser.sim.pos.distance(Vec3::new(20.0, 0.0, 0.0)) < start_d - 2.0, "chasing ModeBot must close distance");
}
