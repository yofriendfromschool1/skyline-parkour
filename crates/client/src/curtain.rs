//! Until the card has built every pass, a picture lacks its light, its sky or half the
//! city. A curtain hides that, and lifts once nothing is missing any more.

use crate::clouds::Maps;
use crate::hud::text;
use crate::ui::{DIM, ORANGE, PALE, WELL, fill, groove};
use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Pipelines still being built, and all there are, as the render world last saw them.
#[derive(Resource, Clone, Default)]
struct Building(Arc<[AtomicU32; 2]>);

/// Whether the world can be shown.
#[derive(Resource, Default, Debug)]
pub struct Curtain {
    pub up: bool,
    /// Pictures in a row with nothing missing, and seconds since the start.
    whole: u32,
    waited: f32,
    /// Share that is done, which never goes back.
    share: f32,
}

/// New things come into view for a few pictures after the first complete one.
const WHOLE: u32 = 6;
/// Whatever is missing by then is not coming.
const PATIENCE: f32 = 25.0;

impl Curtain {
    fn step(&mut self, left: u32, all: u32, dt: f32) {
        if self.up {
            return;
        }
        self.waited += dt;
        self.whole = if all > 0 && left == 0 { self.whole + 1 } else { 0 };
        if all > 0 {
            self.share = self.share.max(1.0 - left as f32 / all as f32);
        }
        self.up = self.whole >= WHOLE || self.waited > PATIENCE;
    }
}

#[derive(Component)]
struct Cloth;

#[derive(Component)]
struct Done;

pub struct CurtainPlugin;

impl Plugin for CurtainPlugin {
    fn build(&self, app: &mut App) {
        let shared = Building::default();
        app.insert_resource(shared.clone()).init_resource::<Curtain>().add_systems(Startup, hang).add_systems(Update, lift);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.insert_resource(shared).add_systems(Render, count.in_set(RenderSystems::Cleanup));
        }
    }
}

fn count(cache: Res<PipelineCache>, to: Res<Building>, sky: Res<Maps>) {
    // One that failed waits no longer; the log has said why. The first map of the clouds
    // counts as one more.
    to.0[0].store(cache.waiting_pipelines().count() as u32 + sky.shown().is_none() as u32, Ordering::Relaxed);
    to.0[1].store(cache.pipelines().count() as u32, Ordering::Relaxed);
}

fn hang(mut commands: Commands) {
    commands
        .spawn((
            Cloth,
            // Over the city and what is written on it, under the menus.
            GlobalZIndex(5),
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, row_gap: px(10), ..default() },
            BackgroundColor(Color::srgb(0.030, 0.040, 0.054)),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((Text::new("SKYLINE"), text(44.0, 600, PALE)));
            p.spawn((Text::new("Building light and city"), text(18.0, 400, DIM)));
            p.spawn((Node { width: px(260), margin: UiRect::top(px(8)), ..groove(4.0).0 }, BackgroundColor(WELL))).with_child((Done, fill(ORANGE)));
        });
}

fn lift(mut commands: Commands, building: Res<Building>, mut curtain: ResMut<Curtain>, time: Res<Time<Real>>, cloth: Query<Entity, With<Cloth>>, mut done: Query<&mut Node, With<Done>>) {
    if curtain.up {
        cloth.iter().for_each(|e| commands.entity(e).try_despawn());
        return;
    }
    let [left, all] = [0, 1].map(|k| building.0[k].load(Ordering::Relaxed));
    curtain.step(left, all, time.delta_secs().min(0.25));
    for mut n in &mut done {
        n.width = percent(curtain.share * 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lifts_once_nothing_is_missing_and_never_falls_again() {
        let mut c = Curtain::default();
        // Before the first pipeline is asked for, none is missing either.
        (0..50).for_each(|_| c.step(0, 0, 0.016));
        assert!(!c.up);
        for left in [40, 25, 25, 3, 0, 0, 2, 0] {
            c.step(left, 60, 0.016);
            assert!(!c.up);
        }
        (0..WHOLE).for_each(|_| c.step(0, 62, 0.016));
        assert!(c.up);
        c.step(9, 71, 0.016);
        assert!(c.up, "a change of settings is no reason to hide the city");
    }

    #[test]
    fn it_does_not_wait_for_ever() {
        let mut c = Curtain::default();
        (0..((PATIENCE / 0.1) as usize + 2)).for_each(|_| c.step(1, 60, 0.1));
        assert!(c.up);
    }
}
