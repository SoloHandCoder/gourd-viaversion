//! What translating chunks costs. Not a test that can fail: `cargo test --test speed -- --ignored --nocapture`
mod common;
use common::*;
use gourd_viaversion::world::{SERVER, VERSIONS};

/// Seconds of processor time that something in /proc used.
fn used(of: &str) -> f64 {
    let stat = std::fs::read_to_string(format!("/proc/{of}/stat")).unwrap();
    let fields: Vec<&str> = stat.rsplit(')').next().unwrap().split_whitespace().collect();
    fields[11..13].iter().map(|f| f.parse::<f64>().unwrap()).sum::<f64>() / 100.
}

#[test]
#[ignore]
fn chunks() {
    let s = server(|c| {
        (c.world_type, c.seed, c.view_distance) = ("normal".into(), "12".into(), 10);
    });
    let rounds = 6;
    let run = |v: usize| {
        let mut count = 0;
        // everything but the work of the bot, which is this thread
        let start = used("self") - used("thread-self");
        for i in 0..rounds {
            let mut b = OldBot::join(s.addr, v, &format!("Bot{v}x{i}")).unwrap();
            b.send_distance(10);
            while b.chunks.len() < 400 {
                b.next().unwrap();
            }
            count += b.chunks.len();
        }
        (used("self") - used("thread-self") - start) * 1e6 / count as f64
    };
    // the world is made in the first run
    run(SERVER);
    let own = run(SERVER);
    println!("{}: {own:.0} µs of processor time for each chunk, with everything the server does for it", VERSIONS[SERVER].name);
    for v in others() {
        let all = run(v);
        println!("{}: {all:.0} µs, so {:.0} more", VERSIONS[v].name, all - own);
    }
}
