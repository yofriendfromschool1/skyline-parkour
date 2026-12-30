//! Client integration for **Tag** (Classic & Infection), **Hide & Seek** (30 s hide veil +
//! 35 s proximity pulse + Solo as Hider or Seeker), and **Ranked** (persistent ELO across
//! 7 tiers with strict fair-play lockout).
//!
//! Spawns real-physics `ModeBot` runner rigs in Solo play (tagged `CityPart` and cleanly
//! despawned when returning to Free Roam or switching cities so `--soak 50` VRAM stays flat).

use crate::audio::{self, Sfx, Sounds};
use crate::city_view::{CityMaterials, CityPart, CityRes, spawn_city};
use crate::contest::{Contest, Now};
use crate::hud::text;
use crate::player::Player;
use crate::profile::Profile;
use crate::rig::{self, Skin};
use crate::session::Session;
use crate::settings::Settings;
use crate::trials::Trials;
use crate::ui::{AMBER, CYAN, DIM, GREEN, ONE_LINE, PALE, REBORN_CRIMSON, REBORN_CYAN, RED, SLATE, micro};
use bevy::prelude::*;
use shared::GameMode;
use shared::bot::Bot;
use shared::city::{City, District};
use shared::modes::{
    ActivityMode, HideSeekMatch, HideSeekPhase, LavaMatch, LavaPhase, ModeAsk, ModeBot, RankedKind,
    SnapKind, SnapPhase, TagMatch, TagVariant,
};
use shared::movement::{MoveState, PlayerSim, Tuning};

/// Marker on spawned Solo AI mode-bot runner rigs.
#[derive(Component)]
pub struct ModeBotRig(pub u16);

/// Smoothed visual facing yaw for an AI bot rig (always oriented along travel or climb normal).
#[derive(Component, Default)]
pub struct BotVisualYaw(pub f32);

#[derive(Component)]
struct ModePill;

#[derive(Component)]
struct ModePillText;

#[derive(Component)]
struct SeekerVeil;

#[derive(Component)]
struct SeekerVeilText;

/// Queued request to start or leave an activity mode (executed with full rig assets inside `tick_modes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingMode {
    Tag(TagVariant),
    HideSeek { player_seeker: bool },
    RankedTrial(usize),
    RankedTag,
    FloorIsLava,
    Leave,
}

/// Active Solo/Multiplayer competitive mode state.
#[derive(Resource, Default)]
pub struct ActiveMode {
    pub mode: ActivityMode,
    pub pending: Option<PendingMode>,
    pub tag: Option<TagMatch>,
    pub hide_seek: Option<HideSeekMatch>,
    pub lava: Option<LavaMatch>,
    pub bots: Vec<ModeBot>,
    pub lava_bots: Vec<(u16, String, Bot, PlayerSim)>,
    pub bot_entities: Vec<Entity>,
    pub last_pulse_seq: u32,
    pub ranked_trial_active: Option<usize>,
    pub ranked_banner: Option<(String, f32)>,
    pub city_mode: Option<GameMode>,
    pub rank_sent: bool,
    lava_recorded: bool,
    lava_elim_played: bool,
    lava_sub_acc: f32,
}

impl ActiveMode {
    pub fn is_ranked(&self) -> bool {
        self.mode.is_ranked()
            || matches!(
                self.tag.as_ref().map(|t| t.ranked),
                Some(true)
            )
    }

    pub fn leave(&mut self, commands: &mut Commands, session: &mut Session) {
        self.mode = ActivityMode::FreeRoam;
        self.tag = None;
        self.hide_seek = None;
        self.lava = None;
        self.bots.clear();
        self.lava_bots.clear();
        self.ranked_trial_active = None;
        self.last_pulse_seq = 0;
        self.lava_recorded = false;
        self.lava_elim_played = false;
        self.lava_sub_acc = 0.0;
        for e in self.bot_entities.drain(..) {
            commands.entity(e).try_despawn();
        }
        session.mode_snapshot = None;
        if let Some(net) = &mut session.net {
            net.mode(ModeAsk::Leave);
        }
    }

    pub fn start_solo_tag(
        &mut self,
        variant: TagVariant,
        ranked: bool,
        commands: &mut Commands,
        city: &CityRes,
        player: &Player,
        session: &mut Session,
        meshes: &rig::RigMeshes,
        mats: &mut Assets<StandardMaterial>,
    ) {
        self.leave(commands, session);
        self.mode = if ranked { ActivityMode::Ranked(RankedKind::MatchTag) } else { ActivityMode::Tag(variant) };
        self.city_mode = Some(city.city.mode);
        if let Some(net) = &mut session.net
            && net.players.keys().any(|&id| id != net.id)
        {
            net.mode(if ranked { ModeAsk::StartRankedTag } else { ModeAsk::StartTag(variant) });
            return;
        }
        let center = player.sim.pos;
        let fwd = Vec3::new(-player.sim.yaw.sin(), 0.0, -player.sim.yaw.cos());
        let right = Vec3::new(fwd.z, 0.0, -fwd.x);
        let offsets = [
            fwd * 7.5 + right * 2.5,
            fwd * 6.5 - right * 3.0,
            fwd * 10.0 + right * 0.5,
        ];
        let mut roster = vec![(0u16, "You".into(), center)];
        for (i, off) in offsets.into_iter().enumerate() {
            let id = (i + 1) as u16;
            let name = format!("Runner {}", id);
            let pos = center + off;
            let hide = center + off * 3.5;
            self.bots.push(ModeBot::new(id, name.clone(), pos, hide, city.city.mode));
            let c = rig::accent((i as u8 + 2) * 2);
            let root = rig::spawn(commands, meshes, mats, Skin::Solid(c));
            commands.entity(root).try_insert((ModeBotRig(id), BotVisualYaw(player.sim.yaw), CityPart, rig::Dress::default()));
            self.bot_entities.push(root);
            roster.push((id, name, pos));
        }
        // Start bot #1 as IT so the player can experience being chased immediately.
        self.tag = Some(TagMatch::new(variant, ranked, roster, 1));
    }

    pub fn start_solo_hide_seek(
        &mut self,
        player_seeker: bool,
        commands: &mut Commands,
        city: &CityRes,
        player: &Player,
        session: &mut Session,
        meshes: &rig::RigMeshes,
        mats: &mut Assets<StandardMaterial>,
    ) {
        self.leave(commands, session);
        self.mode = ActivityMode::HideAndSeek { player_seeker };
        self.city_mode = Some(city.city.mode);
        if let Some(net) = &mut session.net
            && net.players.keys().any(|&id| id != net.id)
        {
            net.mode(ModeAsk::StartHideSeek);
            return;
        }
        let center = player.sim.pos;
        let fwd = Vec3::new(-player.sim.yaw.sin(), 0.0, -player.sim.yaw.cos());
        let right = Vec3::new(fwd.z, 0.0, -fwd.x);
        let offsets = [
            fwd * 7.5 + right * 2.5,
            fwd * 6.5 - right * 3.0,
            fwd * 10.0 + right * 0.5,
        ];
        let hide_spots = [
            center + Vec3::new(62.0, 0.0, 48.0),
            center + Vec3::new(-74.0, 0.0, 56.0),
            center + Vec3::new(18.0, 0.0, -82.0),
        ];
        let mut roster = vec![(0u16, "You".into(), center)];
        for (i, (off, hide)) in offsets.into_iter().zip(hide_spots).enumerate() {
            let id = (i + 1) as u16;
            let name = format!("Runner {}", id);
            let pos = center + off;
            self.bots.push(ModeBot::new(id, name.clone(), pos, hide, city.city.mode));
            let c = rig::accent((i as u8 + 4) * 2);
            let root = rig::spawn(commands, meshes, mats, Skin::Solid(c));
            commands.entity(root).try_insert((ModeBotRig(id), BotVisualYaw(player.sim.yaw), CityPart, rig::Dress::default()));
            self.bot_entities.push(root);
            roster.push((id, name, pos));
        }
        let seeker_id = if player_seeker { 0 } else { 1 };
        self.hide_seek = Some(HideSeekMatch::new(center, roster, seeker_id));
    }

    pub fn start_solo_ranked_trial(
        &mut self,
        course_idx: usize,
        commands: &mut Commands,
        session: &mut Session,
    ) {
        self.leave(commands, session);
        self.mode = ActivityMode::Ranked(RankedKind::SoloTrial(course_idx));
        self.ranked_trial_active = Some(course_idx);
    }
}

pub struct ModesPlugin;

impl Plugin for ModesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveMode>()
            .add_systems(Startup, spawn_hud)
            .add_systems(Update, (enforce_ranked_fair_play, update_hud));
    }
}

fn spawn_hud(mut commands: Commands) {
    // Compact top-center active mode pill (auto-hidden during Free Roam).
    commands
        .spawn((
            ModePill,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: px(50),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(px(18), px(6)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(4)),
                    ..default()
                },
                BackgroundColor(SLATE),
                BorderColor::all(CYAN.with_alpha(0.45)),
                Pickable::IGNORE,
            ))
            .with_child((ModePillText, Text::default(), ONE_LINE, text(15.0, 600, CYAN), Pickable::IGNORE));
        });
    commands.spawn((
        SeekerVeil,
        GlobalZIndex(5),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            ..default()
        },
        BackgroundColor(Color::srgba(0.015, 0.022, 0.036, 0.96)),
        Visibility::Hidden,
        Pickable::IGNORE,
    )).with_children(|p| {
        p.spawn((Text::new("HIDING PHASE"), micro(16.0, REBORN_CRIMSON)));
        p.spawn((SeekerVeilText, Text::new("30 s"), ONE_LINE, text(58.0, 700, PALE), Pickable::IGNORE));
        p.spawn((Text::new("Wait while runners scatter into interiors & rooftops"), text(18.0, 400, DIM), Pickable::IGNORE));
    });
}

/// Enforce strict Ranked fair-play lockout (`F1` tuning locked to default, Sandbox ignored).
fn enforce_ranked_fair_play(active: Res<ActiveMode>, mut player: ResMut<Player>) {
    if active.is_ranked() && player.tune != Tuning::default() {
        player.tune = Tuning::default();
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_modes(
    mut commands: Commands,
    time: Res<Time>,
    mut city: ResMut<CityRes>,
    mut player: ResMut<Player>,
    mut active: ResMut<ActiveMode>,
    mut session: ResMut<Session>,
    mut profile: ResMut<Profile>,
    (mut trials, mut contest, mut jobs, mut racing, mut school, settings, sounds, rig_meshes): (
        ResMut<Trials>,
        ResMut<Contest>,
        ResMut<crate::missions::Jobs>,
        ResMut<crate::races::Racing>,
        ResMut<crate::school::School>,
        Res<Settings>,
        Option<Res<Sounds>>,
        Option<Res<rig::RigMeshes>>,
    ),
    (city_mats, mut meshes, mut std_mats): (
        Res<CityMaterials>,
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
    ),
    city_parts: Query<Entity, (With<CityPart>, Without<ModeBotRig>)>,
    mut bot_tfs: Query<(&ModeBotRig, &mut Transform, &mut rig::Drive, &mut BotVisualYaw)>,
) {
    if let Some(req) = active.pending.take() {
        match req {
            PendingMode::Tag(v) => {
                if let Some(rm) = rig_meshes.as_ref() {
                    active.start_solo_tag(v, false, &mut commands, &city, &player, &mut session, rm, &mut std_mats);
                }
            }
            PendingMode::RankedTag => {
                if let Some(rm) = rig_meshes.as_ref() {
                    active.start_solo_tag(TagVariant::Classic, true, &mut commands, &city, &player, &mut session, rm, &mut std_mats);
                }
            }
            PendingMode::HideSeek { player_seeker } => {
                if let Some(rm) = rig_meshes.as_ref() {
                    active.start_solo_hide_seek(player_seeker, &mut commands, &city, &player, &mut session, rm, &mut std_mats);
                }
            }
            PendingMode::RankedTrial(idx) => {
                active.start_solo_ranked_trial(idx, &mut commands, &mut session);
            }
            PendingMode::FloorIsLava => {
                active.leave(&mut commands, &mut session);
                let seed = city.city.seed;
                let mode = settings.gameplay.mode;
                if !city.city.is_lava_map || city.city.mode != mode {
                    for e in &city_parts {
                        commands.entity(e).try_despawn();
                    }
                    trials.cancel();
                    contest.now = Now::Free;
                    *jobs = default();
                    racing.mine = None;
                    *school = default();
                    city.replace(City::generate_lava(seed, mode));
                    spawn_city(&mut commands, &mut meshes, &city_mats, &city.city, settings.gameplay.disable_props);
                }
                active.mode = ActivityMode::FloorIsLava;
                active.city_mode = Some(mode);
                let sp = city.city.spawn(District::Starter);
                player.sim.mode = mode;
                player.sim.health = 100.0;
                player.spectate = None;
                player.teleport(sp.pos, sp.yaw);
                let summit = city.city.lava_summit.unwrap_or(Vec3::new(0.0, 286.5, 0.0));
                if let Some(net) = &mut session.net
                    && net.players.keys().any(|&id| id != net.id)
                {
                    net.mode(ModeAsk::StartFloorIsLava);
                } else {
                    let mut roster = vec![(0u16, "You".into(), sp.pos)];
                    let offsets = [
                        Vec3::new(-2.8, 0.0, 1.5),
                        Vec3::new(2.8, 0.0, 1.5),
                        Vec3::new(0.0, 0.0, 3.6),
                    ];
                    let path = city.city.courses.first().map(|c| c.path.clone()).unwrap_or_default();
                    for (i, off) in offsets.into_iter().enumerate() {
                        let id = (i + 1) as u16;
                        let name = format!("Climber {}", id);
                        let start = sp.pos + off;
                        let mut sim = PlayerSim::new(start, sp.yaw);
                        sim.mode = mode;
                        if mode == GameMode::Reborn {
                            sim.reborn_loadout = shared::loadout::RebornLoadout::default();
                        }
                        let bot = Bot::new(path.clone(), start);
                        active.lava_bots.push((id, name.clone(), bot, sim));
                        if let Some(rm) = rig_meshes.as_ref() {
                            let c = rig::accent((i as u8 + 1) * 3);
                            let root = rig::spawn(&mut commands, rm, &mut std_mats, Skin::Solid(c));
                            commands.entity(root).try_insert((
                                ModeBotRig(id),
                                BotVisualYaw(sp.yaw),
                                CityPart,
                                rig::Dress {
                                    reborn: (mode == GameMode::Reborn).then(shared::loadout::RebornLoadout::default),
                                    ..default()
                                },
                            ));
                            active.bot_entities.push(root);
                        }
                        roster.push((id, name, start));
                    }
                    active.lava = Some(LavaMatch::new(summit, roster));
                }
            }
            PendingMode::Leave => {
                let was_lava = city.city.is_lava_map;
                let seed = city.city.seed;
                let mode = settings.gameplay.mode;
                active.leave(&mut commands, &mut session);
                player.spectate = None;
                if was_lava {
                    for e in &city_parts {
                        commands.entity(e).try_despawn();
                    }
                    trials.cancel();
                    contest.now = Now::Free;
                    *jobs = default();
                    racing.mine = None;
                    *school = default();
                    city.replace(City::generate_mode(seed, mode));
                    spawn_city(&mut commands, &mut meshes, &city_mats, &city.city, settings.gameplay.disable_props);
                    let sp = city.city.spawn(District::Starter);
                    player.sim.mode = mode;
                    player.sim.health = 100.0;
                    player.teleport(sp.pos, sp.yaw);
                }
            }
        }
    }
    let dt = time.delta_secs().min(0.05);
    if session.net.is_none() {
        active.rank_sent = false;
    } else if !active.rank_sent {
        let tier = profile.data.ranked.tier(city.city.mode) as u8;
        if let Some(net) = &mut session.net {
            net.mode(ModeAsk::SetRank(tier));
        }
        active.rank_sent = true;
    }
    if let Some((_, age)) = &mut active.ranked_banner {
        *age -= dt;
        if *age <= 0.0 {
            active.ranked_banner = None;
        }
    }

    // Despawn bots cleanly if the city mode switched underneath us.
    if active.city_mode.is_some() && active.city_mode != Some(city.city.mode) {
        active.leave(&mut commands, &mut session);
        return;
    }

    // Check Solo Ranked Trial finish → apply ELO adjustment.
    if let Some(course_idx) = active.ranked_trial_active
        && trials.active.is_none()
        && contest.now == Now::Free
        && let Some(best) = trials.best.get(course_idx)
    {
        let run_ms = best[0].ms;
        if run_ms > 0 {
            let par_ms = (city.city.courses.get(course_idx).map_or(30, |c| c.gates.len() * 6)) as u32 * 1000;
            let delta = profile.data.ranked.apply_solo_trial(city.city.mode, par_ms, run_ms);
            profile.touch();
            let tier = profile.data.ranked.tier(city.city.mode);
            let sign = if delta >= 0 { "+" } else { "" };
            active.ranked_banner = Some((format!("RANKED {sign}{delta} ELO  ->  {} ({})", tier.label(), profile.data.ranked.elo(city.city.mode)), 5.0));
            if let Some(s) = sounds.as_ref() {
                audio::play(&mut commands, s, if delta >= 0 { Sfx::Ring } else { Sfx::Miss }, settings.audio.master, 1.0);
            }
        }
        active.ranked_trial_active = None;
        active.mode = ActivityMode::FreeRoam;
    }

    // Step Solo Tag match & AI bots.
    if let Some(mut tag) = active.tag.take() {
        tag.update_pos(0, player.sim.pos);
        tag.update_dropkick(0, player.sim.state == MoveState::Dropkick);
        let it_pos = tag.players.iter().find(|p| p.is_it).map_or(player.sim.pos, |p| p.pos);
        for bot in &mut active.bots {
            let bot_it = tag.is_it(bot.id);
            let target = if bot_it {
                tag.players
                    .iter()
                    .filter(|p| !p.is_it && p.immunity <= 0.0)
                    .min_by(|a, b| a.pos.distance(bot.sim.pos).total_cmp(&b.pos.distance(bot.sim.pos)))
                    .map_or(player.sim.pos, |p| p.pos)
            } else {
                it_pos
            };
            bot.step_bot(target, !bot_it, false, player.sim.pos, &city.world, &city.city.features, &player.tune, dt);
            tag.update_pos(bot.id, bot.sim.pos);
        }
        if let Some((from, to)) = tag.step(dt)
            && let Some(s) = sounds.as_ref()
        {
            audio::play(&mut commands, s, if to == 0 { Sfx::Miss } else { Sfx::Ring }, settings.audio.master, if from == 0 { 1.15 } else { 0.9 });
        }
        if tag.finished && tag.ranked {
            let player_it = tag.players.iter().find(|p| p.id == 0).map_or(180.0, |p| p.it_secs);
            let won = tag.players.iter().all(|p| p.id == 0 || player_it <= p.it_secs);
            let delta = profile.data.ranked.apply_match(city.city.mode, 1000, if won { 1.0 } else { 0.0 });
            profile.touch();
            let sign = if delta >= 0 { "+" } else { "" };
            active.ranked_banner = Some((format!("RANKED TAG {sign}{delta} ELO  ({})", profile.data.ranked.tier(city.city.mode).label()), 5.0));
            tag.ranked = false;
        }
        active.tag = Some(tag);
    }

    // Step Solo Hide & Seek match & AI bots.
    if let Some(mut hs) = active.hide_seek.take() {
        hs.update_pos(0, player.sim.pos);
        let veiled = hs.seeker_veiled(0);
        if veiled {
            player.held = true;
        }
        let seekers: Vec<Vec3> = hs.players.iter().filter(|p| p.is_seeker || p.caught).map(|p| p.pos).collect();
        for bot in &mut active.bots {
            let is_seeker = hs.players.iter().any(|p| p.id == bot.id && (p.is_seeker || p.caught));
            if hs.phase == HideSeekPhase::Hide {
                if !is_seeker {
                    bot.step_bot(bot.hide_spot, false, true, hs.center, &city.world, &city.city.features, &player.tune, dt);
                }
            } else {
                let target = if is_seeker {
                    hs.players
                        .iter()
                        .filter(|p| !p.is_seeker && !p.caught)
                        .min_by(|a, b| a.pos.distance(bot.sim.pos).total_cmp(&b.pos.distance(bot.sim.pos)))
                        .map_or(hs.center, |p| p.pos)
                } else {
                    seekers.first().copied().unwrap_or(hs.center)
                };
                bot.step_bot(target, !is_seeker, false, hs.center, &city.world, &city.city.features, &player.tune, dt);
            }
            hs.update_pos(bot.id, bot.sim.pos);
        }
        let (pulsed, captured) = hs.step(dt);
        if (pulsed || captured.is_some()) && let Some(s) = sounds.as_ref() {
            audio::play(&mut commands, s, if captured.is_some() { Sfx::Ring } else { Sfx::Click }, settings.audio.master, if captured.is_some() { 1.1 } else { 0.85 });
        }
        active.hide_seek = Some(hs);
    }

    // Step Solo Floor Is Lava match & AI climber bots.
    if let Some(mut lava) = active.lava.take() {
        lava.update_pos(0, player.sim.pos);
        let sub_dt = 1.0 / 120.0;
        active.lava_sub_acc += dt;
        while active.lava_sub_acc >= sub_dt {
            active.lava_sub_acc -= sub_dt;
            for (id, _, bot, sim) in &mut active.lava_bots {
                if lava.is_alive(*id) && lava.phase != LavaPhase::Finished {
                    let input = bot.think(sim, &city.world, sub_dt);
                    sim.step(&input, &city.world, &city.city.features, &player.tune, sub_dt);
                    lava.update_pos(*id, sim.pos);
                }
            }
            let (elim, won) = lava.step(sub_dt);
            if elim.contains(&0) && !active.lava_elim_played {
                active.lava_elim_played = true;
                player.sim.state = MoveState::Dead;
                player.sim.health = 0.0;
                if let Some(s) = sounds.as_ref() {
                    audio::play(&mut commands, s, Sfx::Slam, settings.audio.master, 0.72);
                }
            }
            if won == Some(0) && !active.lava_recorded {
                active.lava_recorded = true;
                profile.data.lava.record_win(city.city.mode, lava.finish_ms);
                profile.touch();
                let secs = lava.finish_ms as f32 / 1000.0;
                active.ranked_banner = Some((format!("FLOOR IS LAVA VICTORY!  {secs:.1}s"), 6.0));
                if let Some(s) = sounds.as_ref() {
                    audio::play(&mut commands, s, Sfx::Finish, settings.audio.master, 1.0);
                }
            }
        }
        if !lava.is_alive(0) {
            let best_target = lava
                .players
                .iter()
                .filter(|p| p.alive && p.id != 0)
                .max_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
                .map(|p| p.pos);
            player.spectate = best_target;
        } else {
            player.spectate = None;
        }
        active.lava = Some(lava);
    } else if let Some(mp) = &session.mode_snapshot
        && mp.kind == SnapKind::FloorIsLava
        && let Some(net) = &session.net
    {
        if mp.caught_ids.contains(&net.id) {
            player.sim.state = MoveState::Dead;
            player.sim.health = 0.0;
            player.spectate = session
                .remotes
                .iter()
                .filter(|(id, _)| **id != net.id && !mp.caught_ids.contains(id))
                .filter_map(|(_, r)| r.shown.map(|s| s.pos))
                .max_by(|a, b| a.y.total_cmp(&b.y));
        } else {
            player.spectate = None;
        }
    }

    // Update spawned AI bot rig transforms, facing yaw, and full articulated runner animations!
    for (rig_id, mut tf, mut drive, mut vis_yaw) in &mut bot_tfs {
        let sim_opt = active
            .bots
            .iter()
            .find(|b| b.id == rig_id.0)
            .map(|b| &b.sim)
            .or_else(|| active.lava_bots.iter().find(|(id, _, _, _)| *id == rig_id.0).map(|(_, _, _, s)| s));
        if let Some(sim) = sim_opt {
            vis_yaw.0 = shared::modes::bot_facing_yaw(sim, vis_yaw.0, dt);
            tf.translation = sim.anchor();
            tf.rotation = Quat::from_rotation_y(vis_yaw.0 + sim.spin());
            drive.0 = rig::RigInput {
                state: sim.state,
                vel: sim.vel,
                yaw: vis_yaw.0,
                pitch: sim.pitch,
                since: sim.state_t,
                spin: sim.spin(),
                riding: sim.deck.is_some(),
                vault: sim.vault_pose(),
                show: 0.0,
            };
        }
    }
}

fn update_hud(
    active: Res<ActiveMode>,
    session: Res<Session>,
    city: Res<CityRes>,
    mut veil: Query<(&mut Visibility, Option<&Children>), With<SeekerVeil>>,
    mut veil_t: Query<&mut Text, With<SeekerVeilText>>,
    mut pill_vis: Query<&mut Visibility, (With<ModePill>, Without<SeekerVeil>)>,
    mut pill_t: Query<&mut Text, (With<ModePillText>, Without<SeekerVeilText>)>,
    mut pill_c: Query<&mut TextColor, With<ModePillText>>,
) {
    // Seeker hide-phase veil check (Solo or Multiplayer — only the Seeker is veiled, never Hiders!).
    let my_id = session.net.as_ref().map(|n| n.id);
    let mp_hide = session
        .mode_snapshot
        .as_ref()
        .is_some_and(|m| m.kind == SnapKind::HideSeek && m.phase == SnapPhase::Hide && my_id.is_some_and(|id| m.it_ids.contains(&id)));
    let solo_veiled = active.hide_seek.as_ref().is_some_and(|h| h.seeker_veiled(0));
    let show_veil = solo_veiled || mp_hide;
    for (mut v, _) in &mut veil {
        v.set_if_neq(if show_veil { Visibility::Inherited } else { Visibility::Hidden });
    }
    if show_veil {
        let secs = active
            .hide_seek
            .as_ref()
            .map(|h| h.time_left.ceil() as u32)
            .or_else(|| session.mode_snapshot.as_ref().map(|m| m.time_left_ms.div_ceil(1000)))
            .unwrap_or(0);
        for mut t in &mut veil_t {
            t.set_if_neq(Text(format!("{secs} s")));
        }
    }

    // Match pill readout string (also picks up multiplayer snapshot or Ranked banner).
    let reborn = city.city.mode == GameMode::Reborn;
    let info: Option<(String, Color)> = if let Some((banner, _)) = &active.ranked_banner {
        Some((banner.clone(), GREEN))
    } else if let Some(tag) = &active.tag {
        let secs = tag.time_left.ceil() as u32;
        let role = if tag.finished {
            format!("WINNER: {}", tag.winner)
        } else if tag.is_it(0) {
            "YOU ARE IT!".into()
        } else {
            "EVADE IT".into()
        };
        let col = if tag.is_it(0) { RED } else if reborn { REBORN_CYAN } else { CYAN };
        Some((format!("{}  |  {}:{:02}  |  {}", tag.variant.label().to_uppercase(), secs / 60, secs % 60, role), col))
    } else if let Some(hs) = &active.hide_seek {
        let secs = hs.time_left.ceil() as u32;
        let pulse = if hs.pulse_seq > 0 { format!("  |  {} ({:.0}m)", hs.pulse_tier.label(), hs.pulse_dist_m) } else { String::new() };
        let phase = match hs.phase {
            HideSeekPhase::Hide => "HIDE",
            HideSeekPhase::Seek => "SEEK",
            HideSeekPhase::Finished => "DONE",
        };
        Some((format!("HIDE & SEEK [{phase}]  |  {}:{:02}{pulse}", secs / 60, secs % 60), AMBER))
    } else if let Some(lava) = &active.lava {
        let alive = lava.alive_count();
        let (msg, col) = match lava.phase {
            LavaPhase::Countdown => (format!("FLOOR IS LAVA  |  HEAD START {:.0}s  |  {alive} alive  |  gear stowed", lava.countdown_left.ceil()), AMBER),
            LavaPhase::Rising => {
                let col = if !lava.is_alive(0) { RED } else { AMBER };
                let tag = if !lava.is_alive(0) { "ELIMINATED — SPECTATING" } else { "CLIMB TO SUMMIT!" };
                (format!("FLOOR IS LAVA  |  LAVA {:.0}m  |  {alive} alive  |  {tag}", lava.lava_y.max(0.0)), col)
            }
            LavaPhase::Finished => (format!("FLOOR IS LAVA  |  WINNER: {}", lava.winner), GREEN),
        };
        Some((msg, col))
    } else if let Some(mp) = &session.mode_snapshot
        && mp.kind != SnapKind::None
    {
        let secs = mp.time_left_ms.div_ceil(1000);
        let col = if mp.kind == SnapKind::RankedTag {
            REBORN_CRIMSON
        } else if mp.kind == SnapKind::FloorIsLava {
            AMBER
        } else {
            CYAN
        };
        let title = match mp.kind {
            SnapKind::TagClassic => "CLASSIC TAG",
            SnapKind::TagInfection => "INFECTION TAG",
            SnapKind::HideSeek => "HIDE & SEEK",
            SnapKind::RankedTag => "RANKED TAG",
            SnapKind::FloorIsLava => "FLOOR IS LAVA",
            SnapKind::None => "MODE",
        };
        Some((format!("{title}  |  {}:{:02}  |  {}", secs / 60, secs % 60, mp.score_line), col))
    } else {
        None
    };

    for mut v in &mut pill_vis {
        v.set_if_neq(if info.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    }
    if let Some((s, c)) = info {
        for mut t in &mut pill_t {
            t.set_if_neq(Text(s.clone()));
        }
        for mut tc in &mut pill_c {
            tc.set_if_neq(TextColor(c));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bones::Bone;
    use crate::pose;

    #[test]
    fn bot_rig_joints_actively_animate_across_run_air_wallrun_slide_and_truss() {
        let idle = pose::target(&rig::RigInput::default(), 0.0, 0.0);
        let run_a = pose::target(
            &rig::RigInput { state: MoveState::Run, vel: Vec3::new(0.0, 0.0, -10.5), since: 0.2, ..Default::default() },
            0.3,
            0.0,
        );
        let run_b = pose::target(
            &rig::RigInput { state: MoveState::Run, vel: Vec3::new(0.0, 0.0, -10.5), since: 0.5, ..Default::default() },
            2.4,
            0.0,
        );
        let air = pose::target(
            &rig::RigInput { state: MoveState::Air, vel: Vec3::new(0.0, 5.0, -12.0), since: 0.2, ..Default::default() },
            0.5,
            0.0,
        );
        let wr = pose::target(
            &rig::RigInput { state: MoveState::WallrunR, vel: Vec3::new(0.0, 2.0, -13.0), since: 0.3, ..Default::default() },
            1.1,
            0.15,
        );
        let slide = pose::target(
            &rig::RigInput { state: MoveState::Slide, vel: Vec3::new(0.0, 0.0, -15.0), since: 0.2, ..Default::default() },
            0.0,
            0.0,
        );
        let truss = pose::target(
            &rig::RigInput { state: MoveState::Truss, vel: Vec3::new(0.0, 6.8, 0.0), since: 0.4, ..Default::default() },
            1.6,
            0.0,
        );

        let diff = |a: &crate::bones::Pose, b: &crate::bones::Pose| -> f32 {
            [Bone::ThighL, Bone::ThighR, Bone::ShinL, Bone::ShinR, Bone::ArmL, Bone::ArmR, Bone::ForeL, Bone::ForeR]
                .into_iter()
                .map(|j| a.of(j).angle_between(b.of(j)))
                .sum()
        };

        assert!(diff(&run_a, &run_b) > 0.8, "running gait must actively swing limbs");
        assert!(diff(&idle, &run_a) > 0.5, "run pose must differ from idle");
        assert!(diff(&idle, &air) > 0.5, "air pose must differ from idle");
        assert!(diff(&idle, &wr) > 0.5, "wallrun pose must differ from idle");
        assert!(diff(&idle, &slide) > 0.5, "slide pose must differ from idle");
        assert!(diff(&idle, &truss) > 0.5, "truss climb pose must differ from idle");
    }
}
