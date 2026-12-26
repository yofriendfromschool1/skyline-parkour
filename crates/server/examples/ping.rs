//! Is a server reachable? `cargo run --release -p server --example ping -- <ip[:port]>`

use shared::net::{NetClient, NetEvent, Status};
use std::time::{Duration, Instant};

fn main() {
    let mut addr = std::env::args().nth(1).unwrap_or_else(|| "127.0.0.1".into());
    if !addr.contains(':') {
        addr = format!("{addr}:{}", shared::DEFAULT_PORT);
    }
    let mut net = NetClient::connect(addr.as_str(), "ping").unwrap_or_else(|e| {
        eprintln!("cannot reach {addr}: {e}");
        std::process::exit(1)
    });
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(3500) {
        // A state makes the server echo our clock, which gives the round trip.
        net.send(Some(Default::default()));
        for ev in net.poll() {
            match ev {
                NetEvent::Connected { seed, .. } => println!("{addr} answered in {} ms, seed {seed}", start.elapsed().as_millis()),
                NetEvent::Rejected(why) => {
                    println!("{addr} said no: {why}");
                    std::process::exit(1)
                }
                _ => {}
            }
        }
        if net.status() == Status::Connected && start.elapsed() > Duration::from_millis(1500) {
            println!("round trip {:.1} ms, {} players online besides you", net.stats.rtt_ms, net.players.len().saturating_sub(1));
            return;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
    println!("no answer from {addr}: is the server running, and is UDP {} open in its firewall?", shared::DEFAULT_PORT);
    std::process::exit(1)
}
