use server::{Config, Server};
use shared::{DEFAULT_PORT, GameMode};
use std::sync::atomic::AtomicBool;

const HELP: &str = "\
Skyline dedicated server

USAGE: server [OPTIONS]

  --bind <ip:port>   Address to listen on        [default: 0.0.0.0:7777]
  --seed <n>         City seed; clients follow   [default: 2026]
  --mode <legacy|reborn>  Game mode & map        [default: legacy]
  --hz <n>           Snapshots per second, 30-60 [default: 60]
  --max <n>          Player limit                [default: 32]
  --board <file>     Leaderboard file            [default: skyline-leaderboard.tsv]
  --quiet            Print nothing after startup
  --help";

fn main() {
    let mut bind = format!("0.0.0.0:{DEFAULT_PORT}");
    let mut cfg = Config { board: Some("skyline-leaderboard.tsv".into()), ..Default::default() };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail(&format!("{a} needs a value")));
        match a.as_str() {
            "--bind" => {
                bind = value();
                if !bind.contains(':') {
                    bind = format!("{bind}:{DEFAULT_PORT}");
                }
            }
            "--seed" => cfg.seed = number(&a, &value()),
            "--mode" => {
                let v = value();
                cfg.mode = GameMode::parse(&v).unwrap_or_else(|| fail("--mode wants legacy or reborn"));
            }
            "--hz" => cfg.hz = number::<u32>(&a, &value()).clamp(10, 128),
            "--max" => cfg.max_players = number::<usize>(&a, &value()).clamp(1, 200),
            "--board" => cfg.board = Some(value().into()),
            "--quiet" => cfg.quiet = true,
            "--help" | "-h" => {
                println!("{HELP}");
                return;
            }
            _ => fail(&format!("unknown option {a}")),
        }
    }
    let (seed, mode, hz, max) = (cfg.seed, cfg.mode, cfg.hz, cfg.max_players);
    let mut server = Server::bind(&bind, cfg).unwrap_or_else(|e| fail(&format!("cannot listen on {bind}: {e}")));
    println!("Skyline server on udp {} (mode {}, seed {seed}, {hz} Hz, up to {max} players). Ctrl+C stops it.", server.local_addr(), mode.label());
    server.run(&AtomicBool::new(false));
}

fn number<T: std::str::FromStr>(name: &str, v: &str) -> T {
    v.parse().unwrap_or_else(|_| fail(&format!("{name}: '{v}' is not a number")))
}

fn fail(msg: &str) -> ! {
    eprintln!("error: {msg}\n\n{HELP}");
    std::process::exit(2);
}
