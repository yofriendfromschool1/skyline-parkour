//! What the hand on the mouse has done so far, known at any moment and to everybody.
//!
//! Windows hands mouse movement to the game's window only when the game asks, once a
//! picture. That is early enough to draw the city, and too early for turning the finished
//! picture (see `frame_warp.rs`). So a thread of its own listens to the mouse itself, does
//! nothing else, and keeps the sum of all movement in one place: for the game, and in
//! memory that the graphics card can look into while it works.

use crate::args::Args;
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering::*};

/// All movement since the start, in counts of the mouse: right in the lower half, down in
/// the upper. One number, so that nobody ever sees half a movement.
static TOTAL: AtomicU64 = AtomicU64::new(0);
/// The same, where the graphics card can see it.
static WINDOW: AtomicPtr<AtomicU64> = AtomicPtr::new(std::ptr::null_mut());
/// Somebody is listening to the mouse.
static LISTENING: AtomicBool = AtomicBool::new(false);

fn pack(v: IVec2) -> u64 {
    v.x as u32 as u64 | (v.y as u32 as u64) << 32
}

fn unpack(v: u64) -> IVec2 {
    IVec2::new(v as u32 as i32, (v >> 32) as u32 as i32)
}

pub fn total() -> IVec2 {
    unpack(TOTAL.load(Acquire))
}

pub fn listening() -> bool {
    LISTENING.load(Acquire)
}

fn moved(by: IVec2) {
    let add = |v: u64| pack(unpack(v).wrapping_add(by));
    let now = add(TOTAL.try_update(AcqRel, Acquire, |v| Some(add(v))).unwrap_or_default());
    let w = WINDOW.load(Acquire);
    if !w.is_null() {
        // SAFETY: `show` only takes places that stay for as long as the program runs.
        #[allow(unsafe_code)]
        unsafe { &*w }.store(now, Release);
    }
}

/// From now on keep the sum here as well.
///
/// # Safety
/// The place must be mapped, aligned, and stay so until the program ends.
#[allow(unsafe_code)]
pub unsafe fn show(place: *mut AtomicU64) {
    // SAFETY: as promised by the caller.
    unsafe { &*place }.store(TOTAL.load(Acquire), Release);
    WINDOW.store(place, Release);
    // Whatever came in between.
    // SAFETY: as above.
    unsafe { &*place }.store(TOTAL.load(Acquire), Release);
}

/// What the picture being made knows of it.
#[derive(Resource, Default)]
pub struct Hand {
    /// The sum that went into the game for this picture.
    pub seen: IVec2,
    /// How far on the hand is thought to be when the picture is done; see
    /// [`crate::frame_warp::foresee`]. Pictures are drawn with that, the game never hears of it.
    pub ahead: IVec2,
    /// Counts a second lately, and before that.
    pub pace: [Vec2; 2],
    at: Option<std::time::Instant>,
}

impl Hand {
    /// Where the hand will be after so many seconds: on as it went, by the slower of its last
    /// two steps. Whoever sets off or slows down is not overtaken, and at rest nobody guesses.
    pub fn after(&self, seconds: f32) -> IVec2 {
        let [now, before] = self.pace;
        let steady = |a: f32, b: f32| if a * b > 0.0 { a.signum() * a.abs().min(b.abs()) } else { 0.0 };
        (Vec2::new(steady(now.x, before.x), steady(now.y, before.y)) * seconds).round().as_ivec2()
    }

    fn step(&mut self, by: Vec2) {
        let now = std::time::Instant::now();
        let took = self.at.replace(now).map_or(1.0, |t| (now - t).as_secs_f32());
        self.pace = [by / took.max(1e-3), self.pace[0]];
    }
}

/// Once a picture, before anybody looks: everything up to this moment.
pub fn gather(mut hand: ResMut<Hand>, mut motion: ResMut<AccumulatedMouseMotion>) {
    if !listening() {
        // Nobody listens to the mouse itself: the window's word is all there is, and there
        // is nothing newer than it.
        if motion.delta != Vec2::ZERO {
            moved(motion.delta.round().as_ivec2());
        }
        hand.seen = total();
        hand.pace = default();
        return;
    }
    if motion.delta != Vec2::ZERO && total() == hand.seen {
        // The window has heard something and the listener has not: somebody else asked for
        // the mouse since. Looking round must work whatever happens.
        moved(motion.delta.round().as_ivec2());
    }
    let now = total();
    motion.delta = now.wrapping_sub(hand.seen).as_vec2();
    hand.seen = now;
    hand.step(motion.delta);
}

/// Begin to listen, once. Pictures for checks turn at an even pace instead.
pub fn listen(args: &Args) {
    if let Some(rate) = args.flick {
        if !LISTENING.swap(true, AcqRel) {
            std::thread::spawn(move || pretend(rate));
        }
        return;
    }
    if args.automated() || LISTENING.load(Acquire) {
        return;
    }
    #[cfg(windows)]
    mouse::listen();
}

/// As soon as pictures are to be turned, somebody has to listen.
pub fn keep(settings: Res<crate::settings::Settings>, args: Res<Args>) {
    if settings.graphics.frame_warp || args.flick.is_some() {
        listen(&args);
    }
}

/// A hand as steady as a machine: so many counts a second, a thousand times a second. Or, with
/// a third number, to and fro so many times a second, that fast in the middle.
fn pretend(rate: Vec3) {
    let began = std::time::Instant::now();
    let mut done = IVec2::ZERO;
    loop {
        let t = began.elapsed().as_secs_f32();
        let round = rate.z * std::f32::consts::TAU;
        let want = (rate.truncate() * if round > 0.0 { (t * round).sin() / round } else { t }).as_ivec2();
        if want != done {
            moved(want - done);
            done = want;
        }
        std::thread::sleep(std::time::Duration::from_micros(500));
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod mouse {
    use super::{LISTENING, moved};
    use bevy::math::IVec2;
    use bevy::prelude::{info, warn};
    use std::mem::size_of;
    use std::sync::atomic::Ordering::*;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    use windows_sys::Win32::UI::Input::{GetRawInputData, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, RegisterClassW, WM_INPUT, WNDCLASSW};

    /// A window that is never seen, on a thread that comes before all others: Windows
    /// wakes it for every movement of the mouse, a thousand times a second and more.
    pub fn listen() {
        std::thread::Builder::new()
            .name("mouse".into())
            .spawn(|| {
                // SAFETY: plain calls into Windows with structures that live as long as they are
                // used; the window and its class belong to this thread and are never handed out.
                unsafe {
                    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                    let name: Vec<u16> = "skyline mouse\0".encode_utf16().collect();
                    let here = GetModuleHandleW(std::ptr::null());
                    let class = WNDCLASSW { lpfnWndProc: Some(heard), hInstance: here, lpszClassName: name.as_ptr(), ..std::mem::zeroed() };
                    RegisterClassW(&class);
                    let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), here, std::ptr::null());
                    let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
                    if window.is_null() || RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
                        // The game's own window goes on hearing it.
                        warn!("nobody listens to the mouse itself: pictures will not be turned after they are drawn");
                        return;
                    }
                    LISTENING.store(true, Release);
                    info!("listening to the mouse itself");
                    let mut m: MSG = std::mem::zeroed();
                    while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                        DispatchMessageW(&m);
                    }
                }
            })
            .map_or_else(|e| warn!("no thread for the mouse: {e}"), drop);
    }

    unsafe extern "system" fn heard(window: HWND, what: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: Windows calls this with a message for our window; the structure is large
        // enough for what a mouse sends, and its size goes along.
        unsafe {
            if what == WM_INPUT {
                let mut said: RAWINPUT = std::mem::zeroed();
                let mut size = size_of::<RAWINPUT>() as u32;
                let got = GetRawInputData(l as HRAWINPUT, RID_INPUT, (&raw mut said).cast(), &mut size, size_of::<RAWINPUTHEADER>() as u32);
                if got != u32::MAX && got > 0 && said.header.dwType == RIM_TYPEMOUSE {
                    let m = said.data.mouse;
                    let by = IVec2::new(m.lLastX, m.lLastY);
                    // Tablets and remote desktops say where, not how far.
                    if m.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && by != IVec2::ZERO {
                        moved(by);
                    }
                }
            }
            DefWindowProcW(window, what, w, l)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_overtaken() {
        let after = |now: [f32; 2], before: [f32; 2]| Hand { pace: [now.into(), before.into()], ..default() }.after(0.010);
        // Steady: right where it will be.
        assert_eq!(after([6000.0, -900.0], [6000.0, -900.0]), IVec2::new(60, -9));
        // Setting off, stopping and turning round: rather too little.
        assert_eq!(after([6000.0, 0.0], [0.0, 0.0]), IVec2::ZERO);
        assert_eq!(after([1000.0, 0.0], [6000.0, 0.0]), IVec2::new(10, 0));
        assert_eq!(after([-4000.0, 300.0], [6000.0, 300.0]), IVec2::new(0, 3));
        assert_eq!(after([0.0, 0.0], [9000.0, 9000.0]), IVec2::ZERO);
    }

    #[test]
    fn movement_adds_up_in_one_number() {
        for v in [IVec2::ZERO, IVec2::new(-3, 7), IVec2::new(i32::MAX, i32::MIN), IVec2::new(120_000, -1)] {
            assert_eq!(unpack(pack(v)), v);
        }
        // Round and round for hours: the difference is what counts.
        let (a, b) = (IVec2::new(i32::MAX - 1, 0), IVec2::new(i32::MIN + 2, 5));
        assert_eq!(b.wrapping_sub(a), IVec2::new(4, 5));
    }
}
