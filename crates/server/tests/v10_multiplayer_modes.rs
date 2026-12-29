//! V10 2-client UDP multiplayer integration tests: Tag, Hide & Seek, Ranked badges & Breakable Glass.

use server::{Config, Server};
use shared::GameMode;
use shared::glam::Vec3;
use shared::modes::{ModeAsk, SnapKind, SnapPhase, TagVariant};
use shared::movement::DoorAct;
use shared::net::{NetClient, NetEvent, Status};
use shared::protocol::PlayerState;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

fn start_server(mode: GameMode) -> (std::net::SocketAddr, Arc<AtomicBool>, thread::JoinHandle<()>) {
    let srv = Server::bind("127.0.0.1:0", Config { mode, quiet: true, ..Default::default() }).expect("bind server");
    let addr = srv.local_addr();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let handle = thread::spawn(move || {
        let mut srv = srv;
        srv.run(&s2);
    });
    (addr, stop, handle)
}

fn wait_connected(c: &mut NetClient) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline && c.status() != Status::Connected {
        c.send(Some(PlayerState::default()));
        let _ = c.poll();
        thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(c.status(), Status::Connected, "client failed to connect");
}

#[test]
fn udp_two_clients_sync_tag_hide_seek_rank_badges_and_breakable_glass() {
    let (addr, stop, handle) = start_server(GameMode::Reborn);
    let mut a = NetClient::connect(addr, "Alice").expect("connect A");
    let mut b = NetClient::connect(addr, "Bob").expect("connect B");
    wait_connected(&mut a);
    wait_connected(&mut b);

    // 1. Rank badge sync.
    a.mode(ModeAsk::SetRank(5)); // Master
    let mut saw_rank = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_rank {
        a.send(Some(PlayerState { pos: Vec3::new(0.0, 0.5, 0.0), ..Default::default() }));
        b.send(Some(PlayerState { pos: Vec3::new(0.6, 0.5, 0.0), ..Default::default() }));
        let _ = a.poll();
        for ev in b.poll() {
            if matches!(ev, NetEvent::Rank { tier: 5, .. }) {
                saw_rank = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_rank, "client B must receive Alice's Master rank badge");

    // 2. Classic Tag start & automatic tag transfer sync when A & B stand within 1.4 m.
    a.mode(ModeAsk::StartTag(TagVariant::Classic));
    let mut saw_tag = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_tag {
        a.send(Some(PlayerState { pos: Vec3::new(0.0, 0.5, 0.0), ..Default::default() }));
        b.send(Some(PlayerState { pos: Vec3::new(0.5, 0.5, 0.0), ..Default::default() }));
        let _ = a.poll();
        for ev in b.poll() {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::TagClassic
                && m.it_ids.contains(&b.id)
            {
                saw_tag = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_tag, "server must broadcast Classic Tag transfer to client B");

    // 3. Hide & Seek start sync (Hide phase active!).
    a.mode(ModeAsk::StartHideSeek);
    let mut saw_hs = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_hs {
        a.send(Some(PlayerState::default()));
        b.send(Some(PlayerState::default()));
        let _ = a.poll();
        for ev in b.poll() {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::HideSeek
                && m.phase == SnapPhase::Hide
            {
                saw_hs = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_hs, "client B must receive Hide & Seek Hide phase snapshot");

    // 4. Breakable Glass (`DoorKind::Pane`) smash sync between 2 clients.
    let city = shared::city::City::generate_mode(shared::DEFAULT_SEED, GameMode::Reborn);
    if let Some((pane_idx, pane)) = city.features.doors.iter().enumerate().find(|(_, d)| d.kind == shared::world::DoorKind::Pane) {
        let mut saw_smash = false;
        let p_pos = pane.pos + pane.normal * 0.5;
        for _ in 0..10 {
            a.send(Some(PlayerState { pos: p_pos, ..Default::default() }));
            b.send(Some(PlayerState { pos: p_pos, ..Default::default() }));
            let _ = a.poll();
            let _ = b.poll();
            thread::sleep(Duration::from_millis(15));
        }
        a.door(pane_idx, DoorAct::Smash);
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !saw_smash {
            a.send(Some(PlayerState { pos: p_pos, ..Default::default() }));
            b.send(Some(PlayerState { pos: p_pos, ..Default::default() }));
            let _ = a.poll();
            for ev in b.poll() {
                if matches!(ev, NetEvent::Door { index, act: DoorAct::Smash, .. } if index == pane_idx) {
                    saw_smash = true;
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        assert!(saw_smash, "client B must receive breakable glass DoorAct::Smash event for pane #{pane_idx}");
    }

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
}

#[test]
fn udp_two_clients_sync_floor_is_lava_elimination_and_summit_win() {
    let (addr, stop, handle) = start_server(GameMode::Legacy);
    let mut a = NetClient::connect(addr, "LavaAlice").expect("connect A");
    let mut b = NetClient::connect(addr, "LavaBob").expect("connect B");
    wait_connected(&mut a);
    wait_connected(&mut b);

    // Start Floor Is Lava match with both players at street level.
    a.mode(ModeAsk::StartFloorIsLava);
    let mut saw_countdown = false;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && !saw_countdown {
        a.send(Some(PlayerState { pos: Vec3::new(0.0, 0.5, 118.0), ..Default::default() }));
        b.send(Some(PlayerState { pos: Vec3::new(2.0, 0.5, 118.0), ..Default::default() }));
        let _ = a.poll();
        for ev in b.poll() {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::FloorIsLava
                && m.phase == SnapPhase::Hide
                && m.summit_cm[1] >= 28500
            {
                saw_countdown = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_countdown, "client B must receive Floor Is Lava countdown snapshot with summit >= 285m");

    // Wait through the 8 s countdown into Rising phase, keeping Alice high and Bob safe, then
    // advance Alice directly onto the Summit Dot to trigger instant authoritative victory!
    let mut saw_rising = false;
    let rise_deadline = Instant::now() + Duration::from_secs(11);
    while Instant::now() < rise_deadline && !saw_rising {
        a.send(Some(PlayerState { pos: Vec3::new(0.0, 40.0, 0.0), ..Default::default() }));
        b.send(Some(PlayerState { pos: Vec3::new(2.0, 40.0, 0.0), ..Default::default() }));
        let _ = a.poll();
        for ev in b.poll() {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::FloorIsLava
                && m.phase == SnapPhase::Active
                && m.lava_y_cm > -200
            {
                saw_rising = true;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(saw_rising, "server must transition Floor Is Lava into Rising phase with rising lava_y");

    let mut saw_win = false;
    let win_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < win_deadline && !saw_win {
        a.send(Some(PlayerState { pos: Vec3::new(0.0, 286.0, 0.0), ..Default::default() }));
        b.send(Some(PlayerState { pos: Vec3::new(2.0, 40.0, 0.0), ..Default::default() }));
        let _ = a.poll();
        for ev in b.poll() {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::FloorIsLava
                && m.phase == SnapPhase::Finished
                && m.winner == "LavaAlice"
            {
                saw_win = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(saw_win, "client B must receive authoritative Floor Is Lava summit victory for LavaAlice");

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
}

#[test]
fn udp_two_clients_reborn_tag_dropkick_extends_reach() {
    let (addr, stop, handle) = start_server(GameMode::Reborn);
    let mut a = NetClient::connect(addr, "DropAlice").expect("connect A");
    let mut b = NetClient::connect(addr, "DropBob").expect("connect B");
    wait_connected(&mut a);
    wait_connected(&mut b);

    let pos_a = Vec3::new(0.0, 0.5, 0.0);
    let pos_b = Vec3::new(2.2, 0.5, 0.0); // > TAG_RADIUS (1.55 m), < DROPKICK_TAG_RADIUS (2.8 m)
    a.mode(ModeAsk::StartTag(TagVariant::Classic));

    // Discover who starts as `It`.
    let mut initial_it: Option<u16> = None;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && initial_it.is_none() {
        a.send(Some(PlayerState { pos: pos_a, state: shared::movement::MoveState::Run, ..Default::default() }));
        b.send(Some(PlayerState { pos: pos_b, state: shared::movement::MoveState::Run, ..Default::default() }));
        for ev in a.poll().into_iter().chain(b.poll()) {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::TagClassic
                && !m.it_ids.is_empty()
            {
                initial_it = Some(m.it_ids[0]);
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    let it_id = initial_it.expect("server must pick initial It player");
    let other_id = if it_id == a.id { b.id } else { a.id };

    // Wait ~0.4 s in MoveState::Run at 2.2 m apart: normal tag must NOT transfer!
    let hold_until = Instant::now() + Duration::from_millis(400);
    while Instant::now() < hold_until {
        a.send(Some(PlayerState { pos: pos_a, state: shared::movement::MoveState::Run, ..Default::default() }));
        b.send(Some(PlayerState { pos: pos_b, state: shared::movement::MoveState::Run, ..Default::default() }));
        for ev in a.poll().into_iter().chain(b.poll()) {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::TagClassic
                && m.it_ids.contains(&other_id)
            {
                panic!("normal Run at 2.2 m must NOT transfer Tag!");
            }
        }
        thread::sleep(Duration::from_millis(15));
    }

    // Now the `It` player performs a midair Dropkick at 2.2 m separation -> tag MUST transfer!
    let mut transferred = false;
    let dk_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < dk_deadline && !transferred {
        let sa = if it_id == a.id { shared::movement::MoveState::Dropkick } else { shared::movement::MoveState::Run };
        let sb = if it_id == b.id { shared::movement::MoveState::Dropkick } else { shared::movement::MoveState::Run };
        a.send(Some(PlayerState { pos: pos_a, state: sa, ..Default::default() }));
        b.send(Some(PlayerState { pos: pos_b, state: sb, ..Default::default() }));
        for ev in a.poll().into_iter().chain(b.poll()) {
            if let NetEvent::Mode(m) = ev
                && m.kind == SnapKind::TagClassic
                && m.it_ids.contains(&other_id)
            {
                transferred = true;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(transferred, "Dropkick at 2.2 m must extend Tag reach and transfer It over UDP");

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
}
