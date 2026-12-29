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
