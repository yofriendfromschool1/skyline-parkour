//! List the stash bags of a city: `cargo run -p shared --example bags [seed]`.

use shared::city::City;

fn main() {
    let seed = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(shared::DEFAULT_SEED);
    for (i, s) in City::generate(seed).stashes.iter().enumerate() {
        println!("{i:3} {:?} {:.1} {:.1} {:.1}", s.rarity, s.pos.x, s.pos.y, s.pos.z);
    }
}
