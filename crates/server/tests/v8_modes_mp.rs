//! V8 Milestone 4 & 5: Two-client UDP multiplayer verification in BOTH
//! `GameMode::Legacy` and `GameMode::Reborn`, confirming mode sync in `Welcome`,
//! live position replication, and chat exchange cleanly in each mode.

use server::{Config, Hosted};
use shared::GameMode;
use shared::glam::Vec3;
use shared::movement::MoveState;
use shared::net::{NetClient, NetEvent};
use shared::protocol::PlayerState;
use std::time::{Duration, Instant};

fn run_two_client_session(mode: GameMode) {
    let host = Hosted::start(
        "127.0.0.1:0",
        Config {
            mode,
            quiet: true,
            timeout: Duration::from_secs(2),
            ..Default::default()
        },
    )
    .expect("start hosted UDP server");

    let mut a = NetClient::connect(host.addr, "Faith").expect("connect client A");
    let mut b = NetClient::connect(host.addr, "RunnerB").expect("connect client B");

    let mut a_mode = None;
    let mut b_mode = None;
    let mut b_saw_a_pos = false;
    let mut b_saw_chat = false;
    let mut sent_chat = false;

    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        for ev in a.poll() {
            if let NetEvent::Connected { mode: m, .. } = ev {
                a_mode = Some(m);
            }
        }
        for ev in b.poll() {
            match ev {
                NetEvent::Connected { mode: m, .. } => b_mode = Some(m),
                NetEvent::State { state, .. } if state.pos.y > 19.0 => b_saw_a_pos = true,
                NetEvent::Chat { text, .. } if text == "glass flow" => b_saw_chat = true,
                _ => {}
            }
        }
        if a_mode.is_none() {
            a.send(None);
        }
        if b_mode.is_none() {
            b.send(None);
        }
        if a_mode.is_some() && b_mode.is_some() {
            if !sent_chat {
                a.chat("glass flow");
                sent_chat = true;
            }
            a.send(Some(PlayerState {
                pos: Vec3::new(12.0, 22.0, 34.0),
                vel: Vec3::new(0.0, 0.0, -10.0),
                yaw: 0.0,
                pitch: 0.0,
                state: MoveState::Run,
                tier: 1,
                warp: 0,
                hook: None,
                outfit: 0,
            }));
            b.send(Some(PlayerState {
                pos: Vec3::new(-4.0, 22.0, 30.0),
                vel: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                state: MoveState::Idle,
                tier: 0,
                warp: 0,
                hook: None,
                outfit: 0,
            }));
        }
        if a_mode == Some(mode) && b_mode == Some(mode) && b_saw_a_pos && b_saw_chat {
            break;
        }
        std::thread::sleep(Duration::from_millis(16));
    }

    assert_eq!(a_mode, Some(mode), "client A must receive {mode:?} in Welcome");
    assert_eq!(b_mode, Some(mode), "client B must receive {mode:?} in Welcome");
    assert!(b_saw_a_pos, "client B must receive client A live state in {mode:?}");
    assert!(b_saw_chat, "client B must receive client A chat in {mode:?}");
}

#[test]
fn two_client_udp_multiplayer_syncs_legacy_and_reborn_modes() {
    run_two_client_session(GameMode::Legacy);
    run_two_client_session(GameMode::Reborn);
}
