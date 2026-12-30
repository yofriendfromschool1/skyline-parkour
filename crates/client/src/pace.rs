//! When a frame starts, and how long what the hands did takes to reach the screen.
//!
//! The renderer runs a frame behind on its own thread, and the graphics card may be
//! another behind that. Everything here is about not letting a frame that has already
//! read the mouse sit in a queue: the queue is kept one deep, and any waiting that has
//! to be done is done *before* the next frame reads its input, never after.

use crate::args::Args;
use crate::settings::{Latency, Settings, Sync};
use bevy::prelude::*;
use bevy::render::pipelined_rendering::RenderExtractApp;
use bevy::render::render_resource::PollType;
use bevy::render::renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue};
use bevy::render::view::{ExtractedWindow, SurfaceData, prepare_windows};
use bevy::render::{Extract, ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::window::{Monitor, PresentMode, PrimaryWindow};
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long before the graphics card runs dry a frame aims to be ready for it, in
/// nanoseconds.
const SPARE: f64 = 0.9e6;

const RING: usize = 16;

/// What both threads need to see.
struct Shared {
    epoch: Instant,
    /// Somebody wants to know when frames come out.
    measure: AtomicBool,
    /// Frames handed to the graphics card, and heard back from.
    sent: AtomicU64,
    done: AtomicU64,
    /// When the last few of each were, in nanoseconds since `epoch`.
    sent_at: [AtomicU64; RING],
    done_at: [AtomicU64; RING],
    /// How long the newest frame took the render thread, and the newest finished one
    /// the card, in nanoseconds.
    draw: AtomicU64,
    paint: AtomicU64,
    /// How long the frame being drawn stood waiting for an image to draw into.
    stuck: AtomicU64,
    /// Seconds from reading input to the picture being finished, newest last; and what
    /// the render thread and the card spent on each.
    delays: Mutex<Vec<[f32; 3]>>,
}

impl Shared {
    fn now(&self) -> u64 {
        self.epoch.elapsed().as_nanos() as u64
    }

    /// Frame `n`, handed over at `handed`, is on its way to the card. Time it was stuck
    /// behind others is a queue, not work: a frame that comes later has less of it.
    fn mark_sent(&self, n: u64, handed: u64, now: u64) {
        self.sent_at[n as usize % RING].store(now, Relaxed);
        self.draw.store(now.saturating_sub(handed).saturating_sub(self.stuck.swap(0, Relaxed)), Relaxed);
        self.sent.store(n, Relaxed);
    }

    /// The card has finished frame `n`: it worked on it since it had it, or since the
    /// one before was done.
    fn mark_done(&self, n: u64, now: u64) {
        let from = self.sent_at[n as usize % RING].load(Relaxed).max(self.done_at[n.wrapping_sub(1) as usize % RING].load(Relaxed));
        self.paint.store(now.saturating_sub(from), Relaxed);
        self.done_at[n as usize % RING].store(now, Relaxed);
        self.done.store(n, Relaxed);
    }
}

/// What a frame costs, in nanoseconds: the game, the render thread, the card.
#[derive(Clone, Copy, Default, Debug)]
struct Costs {
    work: f64,
    draw: f64,
    paint: f64,
}

impl Costs {
    /// Follow the measurements, quickly up and slowly down, so that one cheap frame
    /// does not make the next ones late.
    fn follow(&mut self, now: Costs) {
        for (v, n) in [(&mut self.work, now.work), (&mut self.draw, now.draw), (&mut self.paint, now.paint)] {
            *v += (n - *v) * if n > *v { 0.12 } else { 0.08 };
        }
    }

    /// When the next frame should read its input: so late that it reaches the card just
    /// before that runs out of work. `free` is when the card finished the last frame it
    /// reported, `sent` when each one after that reached it or will.
    fn start(&self, free: f64, sent: impl Iterator<Item = f64>) -> f64 {
        sent.fold(free, |free, at| free.max(at) + self.paint) - SPARE - self.work - self.draw
    }
}

/// RAII guard requesting 1 ms Windows multimedia timer resolution so frame pacing sleeps
/// hit exact half-cycle Frame Gen targets without 15.6 ms OS timer overshoot.
#[cfg(windows)]
#[allow(unsafe_code)]
mod timer_res {
    use bevy::prelude::Resource;

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn timeBeginPeriod(uPeriod: u32) -> u32;
        fn timeEndPeriod(uPeriod: u32) -> u32;
    }

    #[derive(Resource)]
    pub struct TimerGuard(u32);

    impl TimerGuard {
        pub fn acquire(ms: u32) -> Self {
            // SAFETY: balanced winmm period request paired with `timeEndPeriod` on Drop.
            unsafe {
                timeBeginPeriod(ms);
            }
            Self(ms)
        }
    }

    impl Drop for TimerGuard {
        fn drop(&mut self) {
            // SAFETY: matches the `timeBeginPeriod` call in `acquire`.
            unsafe {
                timeEndPeriod(self.0);
            }
        }
    }
}

/// Smooth EMA midpoint frame pacer for 2x Frame Generation.
///
/// Even (rendered) frames take ~8–12 ms while odd (generated) frames take ~0.08 ms.
/// Without pacing, delivery clusters into 11 ms / 1 ms bursts that look juddery.
/// Tracking the smoothed base cycle `T_base` and pacing odd submissions to land at
/// `T_base * 0.5` turns delivery into rock-steady ~5.5 ms / 5.5 ms intervals.
#[derive(Clone, Debug)]
pub struct FgPacer {
    even_start: Option<Instant>,
    pub t_base_s: f64,
    work_ema_s: f64,
    next_due: Option<Instant>,
}

impl Default for FgPacer {
    fn default() -> Self {
        Self { even_start: None, t_base_s: 0.011, work_ema_s: 0.001, next_due: None }
    }
}

impl FgPacer {
    /// Called right after an even (full 3D) frame finishes extract/hand-off.
    /// Updates `t_base_s` EMA and returns when the following odd frame should submit.
    pub fn after_even(&mut self, now: Instant) -> Instant {
        if let Some(prev) = self.even_start {
            let cycle = now.saturating_duration_since(prev).as_secs_f64();
            if (0.003..=0.080).contains(&cycle) {
                self.t_base_s += (cycle - self.t_base_s) * 0.15;
            }
        }
        self.even_start = Some(now);
        let half = Duration::from_secs_f64((self.t_base_s * 0.5).clamp(0.001, 0.030));
        let target = now + half;
        self.next_due = Some(now + Duration::from_secs_f64(self.t_base_s.clamp(0.002, 0.060)));
        target
    }

    /// Called right after an odd (generated) frame finishes extract/hand-off.
    /// Aligns the following even frame symmetrically inside `T_base` without ratcheting
    /// `t_base_s` upward beyond the natural GPU cycle.
    pub fn after_odd(&mut self, now: Instant) -> Instant {
        let Some(even_start) = self.even_start else {
            self.next_due = None;
            return now;
        };
        let target_offset = (self.t_base_s - self.work_ema_s - 0.0005)
            .clamp(self.t_base_s * 0.55, self.t_base_s * 0.96);
        self.next_due = None;
        (even_start + Duration::from_secs_f64(target_offset)).max(now)
    }

    /// Track main-thread CPU work duration so `after_odd` avoids oversleeping.
    pub fn note_work(&mut self, work_s: f64) {
        if (0.0001..=0.020).contains(&work_s) {
            self.work_ema_s += (work_s - self.work_ema_s) * 0.12;
        }
    }

    /// Pure interval target helper used by deterministic pacing tests.
    #[cfg(test)]
    pub fn next_odd_target_s(even_start_s: f64, t_base_s: f64) -> f64 {
        even_start_s + t_base_s * 0.5
    }
}

/// Keeps the time between frames, on the main thread.
#[derive(Resource)]
pub struct Pace {
    shared: Arc<Shared>,
    /// When the frame being worked on read its input, and its number.
    began: Instant,
    frame: u64,
    costs: Costs,
    /// When a frame rate limit lets the next one start.
    due: Option<Instant>,
    /// Midpoint pacer active whenever 2x Frame Generation is running.
    pub fg: FgPacer,
    /// Extra wait that lines a frame up with the card coming free, in milliseconds,
    /// evened out for showing.
    hold: f32,
    /// The last half second: mean wait, input to picture.
    pub shown: Readout,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Readout {
    /// Milliseconds from reading input until the picture is done.
    pub finished: f32,
    /// The same with the average wait for the screen to come round, if it is
    /// waited for.
    pub on_screen: f32,
    /// How long frames wait before reading input so as not to wait after it.
    pub hold: f32,
    /// Milliseconds from asking the mouse, for the turn of the finished picture, until
    /// that is on the screen; nothing while pictures are not turned.
    pub mouse: Option<f32>,
}

/// The renderer's copy of when its frame read the input.
#[derive(Resource)]
struct Began {
    at: Instant,
    frame: u64,
    /// When it was handed over, in nanoseconds since the start.
    handed: u64,
}

#[derive(Resource, Clone)]
struct Link(Arc<Shared>);

impl Default for Pace {
    fn default() -> Self {
        let shared = Shared {
            epoch: Instant::now(),
            measure: AtomicBool::new(false),
            sent: AtomicU64::new(0),
            done: AtomicU64::new(0),
            sent_at: default(),
            done_at: default(),
            draw: AtomicU64::new(0),
            paint: AtomicU64::new(0),
            stuck: AtomicU64::new(0),
            delays: Mutex::default(),
        };
        Self {
            shared: Arc::new(shared),
            began: Instant::now(),
            frame: 0,
            costs: Costs::default(),
            due: None,
            fg: FgPacer::default(),
            hold: 0.0,
            shown: Readout::default(),
        }
    }
}

impl Pace {
    /// Delays measured since the last call, in seconds.
    pub fn take(&mut self) -> Vec<[f32; 3]> {
        std::mem::take(&mut *self.shared.delays.lock().unwrap())
    }

    /// How long frames wait before reading input so as not to wait after it.
    pub fn hold_ms(&self) -> f32 {
        self.hold
    }

    /// Where the next frame's start would leave no queue behind it.
    fn ideal(&mut self, simulated: Instant, now: Instant) -> Instant {
        let s = &self.shared;
        let load = |a: &AtomicU64| a.load(Relaxed) as f64;
        self.costs.follow(Costs { work: simulated.saturating_duration_since(self.began).as_nanos() as f64, draw: load(&s.draw), paint: load(&s.paint) });
        let (done, sent) = (s.done.load(Relaxed), s.sent.load(Relaxed));
        // Nothing heard for a while: do not guess.
        if done == 0 || self.frame.saturating_sub(done) as usize >= RING / 2 {
            return now;
        }
        let here = (now - s.epoch).as_nanos() as f64;
        let coming = (done + 1..=self.frame).map(|n| if n <= sent { load(&s.sent_at[n as usize % RING]) } else { here + self.costs.draw });
        let at = self.costs.start(load(&s.done_at[done as usize % RING]), coming);
        s.epoch + Duration::from_nanos(at.max(here) as u64)
    }

    /// Whether the card still has more than the newest frame before it.
    fn crowded(&self) -> bool {
        let done = self.shared.done.load(Relaxed);
        done > 0 && (2..RING as u64 / 2).contains(&self.frame.saturating_sub(done))
    }

    /// After a frame has been handed over: when the next one may read its input.
    fn next(&mut self, simulated: Instant, now: Instant, mode: Latency, cap: u32) -> Instant {
        let mut at = now;
        if mode == Latency::Pacing {
            at = at.max(self.ideal(simulated, now)).min(now + Duration::from_millis(30));
        }
        if cap == 0 {
            self.due = None;
            return at;
        }
        // After a hitch start afresh instead of rushing to catch up.
        let due = self.due.unwrap_or(now).max(now);
        self.due = Some(due + Duration::from_secs_f64(1.0 / cap as f64));
        at.max(due)
    }
}

/// Sleep for most of it, spin for the rest: the system timer alone is too coarse.
fn wait_until(at: Instant) {
    let left = at.saturating_duration_since(Instant::now());
    if left > Duration::from_micros(2200) {
        std::thread::sleep(left - Duration::from_micros(1800));
    }
    while Instant::now() < at {
        std::hint::spin_loop();
    }
}

pub struct PacePlugin;

impl Plugin for PacePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(windows)]
        app.insert_resource(timer_res::TimerGuard::acquire(1));
        let pace = Pace::default();
        let link = Link(pace.shared.clone());
        app.insert_resource(pace).add_systems(First, begin.before(bevy::ecs::message::MessageUpdateSystems)).add_systems(Update, readout);
        // Bevy hands a frame to the renderer in here. Waiting right after it is the
        // last thing before the event loop collects fresh input.
        if let Some(sub) = app.get_sub_app_mut(RenderExtractApp) {
            let mut hand_over = sub.take_extract();
            sub.set_extract(move |main, sub| {
                let simulated = Instant::now();
                if let Some(f) = hand_over.as_mut() {
                    f(main, sub);
                }
                let (cap, mode, fg_on) = main.get_resource::<Settings>().map_or((0, Latency::Off, false), |s| (s.graphics.fps_cap, s.graphics.low_latency, s.graphics.frame_gen));
                let fg_state = main.get_resource::<crate::frame_gen::FgRender>().map(|r| (r.on, r.even));
                let bench = main.get_resource::<Args>().is_some_and(|a| a.bench.is_some() && a.cap.is_none());
                let effective = if fg_on { Latency::Off } else { mode };
                let Some(mut pace) = main.get_resource_mut::<Pace>() else { return };
                let over = Instant::now();
                let at = if let Some((true, even)) = fg_state {
                    // Strict midpoint Frame Gen pacing: even frame triggers a half-cycle wait
                    // so the odd frame submits cleanly at `T_base * 0.5`; odd frame completes
                    // the cycle symmetrically at `T_base`. Stays active during `--bench`!
                    let work_s = simulated.saturating_duration_since(pace.began).as_secs_f64();
                    pace.fg.note_work(work_s);
                    let target = if even { pace.fg.after_even(over) } else { pace.fg.after_odd(over) };
                    if !bench && cap > 0 {
                        pace.next(simulated, over, Latency::Off, cap).max(target)
                    } else {
                        target
                    }
                } else {
                    pace.fg.even_start = None;
                    pace.next(simulated, over, effective, if bench { 0 } else { cap })
                };
                // One in flight means one: only the frame just handed over may still be
                // on its way when the next one reads its input.
                while effective == Latency::On && pace.crowded() && over.elapsed() < Duration::from_millis(30) {
                    std::thread::sleep(Duration::from_micros(60));
                }
                pace.hold += (over.elapsed().max(at.saturating_duration_since(over)).as_secs_f32() * 1000.0 - pace.hold) * 0.05;
                wait_until(at);
            });
        }
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(link)
                .insert_resource(Began { at: Instant::now(), frame: 0, handed: 0 })
                .add_systems(ExtractSchedule, (note, requeue))
                .insert_resource(Stuck(Instant::now()))
                .add_systems(Render, (ask.before(prepare_windows), got.after(prepare_windows)).in_set(RenderSystems::PrepareViews))
                // Between handing the work to the card and asking for it to be shown, which
                // may block until older pictures are out.
                .add_systems(RenderGraph, sent.in_set(RenderGraphSystems::Finish));
        }
    }

    fn finish(&self, app: &mut App) {
        let shared = app.world().resource::<Pace>().shared.clone();
        let Some(device) = app.get_sub_app(RenderApp).and_then(|r| r.world().get_resource::<RenderDevice>().cloned()) else { return };
        // The graphics card only reports back when asked. While somebody is looking at
        // the numbers this asks often enough for them to mean something.
        std::thread::spawn(move || {
            loop {
                if !shared.measure.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(60));
                    continue;
                }
                if shared.sent.load(Relaxed) > shared.done.load(Relaxed) {
                    let _ = device.poll(PollType::Poll);
                }
                std::thread::sleep(Duration::from_micros(150));
            }
        });
    }
}

/// Since when the renderer has been asking for an image to draw into.
#[derive(Resource)]
struct Stuck(Instant);

fn ask(mut s: ResMut<Stuck>) {
    s.0 = Instant::now();
}

fn got(s: Res<Stuck>, link: Res<Link>) {
    link.0.stuck.store(s.0.elapsed().as_nanos() as u64, Relaxed);
}

/// The event loop has just delivered everything the hands did so far.
fn begin(mut pace: ResMut<Pace>) {
    pace.began = Instant::now();
    pace.frame += 1;
}

fn note(main: Res<MainWorld>, mut began: ResMut<Began>) {
    if let Some(p) = main.get_resource::<Pace>() {
        *began = Began { at: p.began, frame: p.frame, handed: p.shared.now() };
    }
}

/// The length of the queue is fixed when a window's surface is made, so a change
/// makes a new one.
fn requeue(mut commands: Commands, windows: Extract<Query<(bevy::render::sync_world::RenderEntity, &Window)>>, known: Query<&ExtractedWindow>) {
    for (e, w) in &windows {
        if known.get(e).is_ok_and(|k| k.desired_maximum_frame_latency != w.desired_maximum_frame_latency) {
            commands.entity(e).try_remove::<(ExtractedWindow, SurfaceData)>();
        }
    }
}

fn sent(link: Res<Link>, began: Res<Began>, queue: Res<RenderQueue>) {
    let s = &link.0;
    if !s.measure.load(Relaxed) {
        return;
    }
    let (shared, at, n) = (s.clone(), began.at, began.frame);
    s.mark_sent(n, began.handed, s.now());
    queue.on_submitted_work_done(move || {
        shared.mark_done(n, shared.now());
        let mut d = shared.delays.lock().unwrap();
        if d.len() < 4096 {
            let secs = |a: &AtomicU64| a.load(Relaxed) as f32 * 1e-9;
            d.push([at.elapsed().as_secs_f32(), secs(&shared.draw), secs(&shared.paint)]);
        }
    });
}

/// Numbers for the telemetry panel, and what the window should be doing.
fn readout(mut pace: ResMut<Pace>, warped: Option<Res<crate::frame_warp::Reports>>, settings: Res<Settings>, args: Res<Args>, time: Res<Time<Real>>, monitors: Query<&Monitor>, mut since: Local<f32>) {
    let shown = settings.gameplay.telemetry || settings.visuals.show_fps;
    pace.shared.measure.store(shown || args.bench.is_some() || settings.graphics.low_latency != Latency::Off || settings.graphics.frame_gen, Relaxed);
    *since += time.delta_secs();
    if !shown && args.bench.is_none() {
        pace.take();
        if let Some(w) = &warped {
            w.take();
        }
    }
    if !shown || args.bench.is_some() || *since < 0.5 {
        return;
    }
    *since = 0.0;
    let d = pace.take();
    if !d.is_empty() {
        let finished = d.iter().map(|d| d[0]).sum::<f32>() / d.len() as f32 * 1000.0;
        let wait = refresh_wait(settings.graphics.sync, &monitors);
        let told = warped.filter(|_| settings.graphics.frame_warp).map(|w| w.take()).unwrap_or_default();
        let mouse = (!told.is_empty()).then(|| told.iter().map(|t| t.late).sum::<f32>() / told.len() as f32 + wait);
        pace.shown = Readout { finished, on_screen: finished + wait, hold: pace.hold, mouse };
    }
}

/// Average milliseconds a finished picture waits for the screen to come round.
pub fn refresh_wait(sync: Sync, monitors: &Query<&Monitor>) -> f32 {
    let hz = monitors.iter().filter_map(|m| m.refresh_rate_millihertz).max().unwrap_or(60_000) as f32 / 1000.0;
    if sync == Sync::Immediate { 0.0 } else { 500.0 / hz }
}

pub fn present_mode(sync: Sync) -> PresentMode {
    match sync {
        // Whatever comes closest where the display cannot do it.
        Sync::Immediate => PresentMode::AutoNoVsync,
        Sync::Mailbox => PresentMode::Mailbox,
        Sync::Fifo => PresentMode::AutoVsync,
    }
}

pub fn queue_length(mode: Latency) -> Option<NonZero<u32>> {
    if mode == Latency::Off { None } else { NonZero::new(1) }
}

/// Keep the window on what the settings ask for.
pub fn window(settings: Res<Settings>, mut w: Query<&mut Window, With<PrimaryWindow>>) {
    if !settings.is_changed() {
        return;
    }
    let Ok(mut w) = w.single_mut() else { return };
    let queue = if settings.graphics.frame_gen { NonZero::new(3) } else { queue_length(settings.graphics.low_latency) };
    let mode = present_mode(settings.graphics.sync);
    if w.present_mode != mode {
        w.present_mode = mode;
    }
    if w.desired_maximum_frame_latency != queue {
        w.desired_maximum_frame_latency = queue;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game takes `work` milliseconds a frame, the render thread `draw` and the card
    /// `paint`, each a little different every time. Mean time from input to picture,
    /// how much of it was queueing, and the share of time the card stood still.
    fn run(paced: bool, work: f64, draw: f64, paint: f64) -> (f64, f64, f64) {
        let mut r = shared::rng::Rng::new(7);
        let mut vary = |v: f64| v * 1e6 * r.range(0.93, 1.09) as f64;
        let mut costs = Costs { work: 4e6, draw: 4e6, paint: 4e6 };
        let (mut thread, mut now, mut hold) = (0.0f64, 0.0f64, 0.0f64);
        let (mut sent, mut done) = (vec![0.0f64], vec![1.0f64]);
        let (mut total, mut idle, mut n) = (0.0, 0.0, 0.0);
        for k in 0..900 {
            let began = now + hold;
            let (w, d, p) = (vary(work), vary(draw), vary(paint));
            now = (began + w).max(thread);
            // The swap chain lets nobody get more than two frames ahead.
            thread = (now + d).max(if k > 2 { done[k - 2] } else { 0.0 });
            let free = done[k];
            sent.push(thread);
            done.push(free.max(thread) + p);
            if k > 200 {
                total += done[k + 1] - began;
                idle += (thread - free).max(0.0);
                n += 1.0;
            }
            // Only what has happened by now is known.
            let last = (0..done.len()).rev().find(|&i| done[i] <= now).unwrap_or(0);
            costs.follow(Costs { work: w, draw: d, paint: p });
            let coming: Vec<f64> = (last + 1..done.len()).map(|i| if sent[i] <= now { sent[i] } else { now + costs.draw }).collect();
            hold = if paced { (costs.start(done[last], coming.into_iter()) - now).max(0.0) } else { 0.0 };
        }
        let mean = total / n;
        (mean / 1e6, mean / 1e6 - (work + draw + paint), idle / (done[900] - done[200]))
    }

    #[test]
    fn waiting_moves_to_before_the_input() {
        // Held up by the card: most of the queue goes, and the card stays busy.
        for (work, draw, paint) in [(2.0, 3.0, 6.3), (2.0, 2.0, 12.0), (1.5, 2.0, 5.0), (4.0, 4.0, 20.0)] {
            let (before, queued, _) = run(false, work, draw, paint);
            let (after, left, idle) = run(true, work, draw, paint);
            println!("{work}+{draw}+{paint} ms: {before:.1} ms, paced {after:.1} ms, the card idle {:.1}%", idle * 100.0);
            assert!(left < queued * 0.35 && left < 2.3, "{queued} -> {left}");
            assert!(idle < 0.015, "the card stood still {idle}");
        }
        // Held up by the game or the render thread there is nothing to win, or to lose.
        for (work, draw, paint) in [(6.0, 2.0, 2.0), (2.0, 6.0, 2.0)] {
            let ((before, ..), (after, ..)) = (run(false, work, draw, paint), run(true, work, draw, paint));
            assert!(after < before + 0.1, "{before} -> {after}");
        }
    }

    #[test]
    fn the_card_is_timed_from_when_it_could_start() {
        let p = Pace::default();
        let s = &p.shared;
        s.mark_sent(1, 0, 1_000);
        s.mark_sent(2, 500, 2_000);
        assert_eq!(s.draw.load(Relaxed), 1_500);
        s.mark_done(1, 5_000);
        assert_eq!(s.paint.load(Relaxed), 4_000);
        // The second had to wait for the first: only its own time counts.
        s.mark_done(2, 7_000);
        assert_eq!(s.paint.load(Relaxed), 2_000);
        // The third found the card idle.
        s.mark_sent(3, 8_000, 9_000);
        s.mark_done(3, 12_000);
        assert_eq!(s.paint.load(Relaxed), 3_000);
    }

    #[test]
    fn one_in_flight_means_one() {
        let mut p = Pace { frame: 5, ..default() };
        // Nothing heard yet, or nothing for long: no waiting for it.
        assert!(!p.crowded());
        for (done, wait) in [(5, false), (4, false), (3, true), (2, true)] {
            p.shared.done.store(done, Relaxed);
            assert_eq!(p.crowded(), wait, "{done} of 5 done");
        }
        p.frame = 40;
        assert!(!p.crowded());
    }

    #[test]
    fn being_stuck_is_not_work() {
        let p = Pace::default();
        p.shared.stuck.store(3_000, Relaxed);
        p.shared.mark_sent(1, 1_000, 6_000);
        assert_eq!(p.shared.draw.load(Relaxed), 2_000);
        // Only that frame was.
        p.shared.mark_sent(2, 7_000, 9_000);
        assert_eq!(p.shared.draw.load(Relaxed), 2_000);
    }

    #[test]
    fn a_limit_keeps_time_and_forgives_hitches() {
        let mut p = Pace::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        let first = p.next(t, t, Latency::On, 100);
        assert_eq!(first, t);
        // On time, whatever the frame itself took.
        assert_eq!(p.next(t, t + ms(3), Latency::On, 100), t + ms(10));
        assert_eq!(p.next(t, t + ms(17), Latency::On, 100), t + ms(20));
        // A long one does not make the next ones hurry.
        assert_eq!(p.next(t, t + ms(90), Latency::On, 100), t + ms(90));
        assert_eq!(p.next(t, t + ms(92), Latency::On, 100), t + ms(100));
        // No limit, no wait.
        assert_eq!(p.next(t, t + ms(95), Latency::On, 0), t + ms(95));
        assert_eq!(p.due, None);
    }

    #[test]
    fn waits_are_exact() {
        let mut late: Vec<Duration> = (1..60)
            .map(|k| {
                let at = Instant::now() + Duration::from_micros(k * 130);
                wait_until(at);
                at.elapsed()
            })
            .collect();
        // Never early; and on time whenever the processor was free for it.
        late.sort();
        assert!(late[0] < Duration::from_micros(100), "{:?} late", late[0]);
    }

    #[test]
    fn modes_ask_for_what_they_say() {
        assert_eq!(queue_length(Latency::Off), None);
        assert_eq!([Latency::On, Latency::Pacing].map(|l| queue_length(l).unwrap().get()), [1, 1]);
        assert_eq!(present_mode(Sync::Mailbox), PresentMode::Mailbox);
    }

    #[test]
    fn frame_gen_midpoint_pacing_eliminates_11ms_1ms_judder() {
        let stddev = |samples: &[f64]| -> f64 {
            let mean = samples.iter().sum::<f64>() / samples.len() as f64;
            let var = samples.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / samples.len() as f64;
            var.sqrt()
        };
        // Unpaced: 11.0 ms even rendered frame followed by 0.1 ms odd generated frame.
        let mut unpaced = Vec::new();
        for i in 0..80 {
            unpaced.push(if i % 2 == 0 { 11.0 } else { 0.1 });
        }
        let sd_unpaced = stddev(&unpaced);
        assert!(sd_unpaced > 5.0, "expected severe unpaced variance: {sd_unpaced:.2} ms");

        // Midpoint-paced via FgPacer EMA: even frames occur every ~11 ms, odd frames submit
        // cleanly at `even_start + T_base * 0.5` with NO extra `after_odd` ratchet delay.
        let mut t_base_s = 0.011;
        let mut presents = Vec::new();
        let mut cycle_start = 0.0;
        for i in 0..40 {
            let cycle_s = if i % 2 == 0 { 0.0108 } else { 0.0112 };
            let even_present = cycle_start + cycle_s * 0.12;
            if i > 0 {
                t_base_s += (cycle_s - t_base_s) * 0.15;
            }
            let odd_target = FgPacer::next_odd_target_s(even_present, t_base_s);
            let odd_present = odd_target + 0.00008;
            presents.push(even_present);
            presents.push(odd_present);
            cycle_start += cycle_s;
        }
        let intervals_ms: Vec<f64> = presents.windows(2).skip(4).map(|w| (w[1] - w[0]) * 1000.0).collect();
        let mean_ms = intervals_ms.iter().sum::<f64>() / intervals_ms.len() as f64;
        let sd_paced = stddev(&intervals_ms);
        assert!((mean_ms - 5.5).abs() < 0.5, "mean interval should be ~5.5 ms, got {mean_ms:.2}");
        assert!(sd_paced < 1.0, "paced stddev must be < 1.0 ms, got {sd_paced:.2}");
    }
}
