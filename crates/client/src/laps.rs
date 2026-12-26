//! Where each frame's main-thread time goes, for `--bench`.

use bevy::app::MainScheduleOrder;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use std::time::Instant;

const STAGES: [&str; 6] = ["first+pre", "fixed", "update", "post", "last", "render sync"];

#[derive(Resource)]
pub struct Laps {
    at: Instant,
    pub sums: [f64; 6],
    pub worst: [f64; 6],
    pub frames: u32,
}

impl Laps {
    fn mark(&mut self, i: usize) {
        let now = Instant::now();
        let ms = (now - self.at).as_secs_f64() * 1000.0;
        self.sums[i] += ms;
        self.worst[i] = self.worst[i].max(ms);
        self.at = now;
    }

    pub fn reset(&mut self) {
        (self.sums, self.worst, self.frames) = ([0.0; 6], [0.0; 6], 0);
    }

    pub fn report(&self) -> String {
        (0..6).map(|i| format!("{} {:.2}/{:.1}", STAGES[i], self.sums[i] / self.frames.max(1) as f64, self.worst[i])).collect::<Vec<_>>().join("   ")
    }
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct Lap(usize);

pub struct LapsPlugin;

impl Plugin for LapsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Laps { at: Instant::now(), sums: [0.0; 6], worst: [0.0; 6], frames: 0 });
        app.add_systems(First, start.before(bevy::ecs::message::MessageUpdateSystems));
        let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
        order.insert_after(PreUpdate, Lap(0));
        order.insert_after(RunFixedMainLoop, Lap(1));
        order.insert_after(Update, Lap(2));
        order.insert_after(PostUpdate, Lap(3));
        order.insert_after(Last, Lap(4));
        for i in 0..5 {
            app.add_systems(Lap(i), move |mut l: ResMut<Laps>| l.mark(i));
        }
    }
}

/// The gap between the end of one frame and the start of the next is extraction
/// plus waiting for the render thread.
fn start(mut l: ResMut<Laps>) {
    l.mark(5);
    l.frames += 1;
}
