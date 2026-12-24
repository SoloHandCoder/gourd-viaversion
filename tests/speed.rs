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
    let round = |v: usize, name: &str| {
        // everything but the work of the bot, which is this thread
        let start = used("self") - used("thread-self");
        let mut b = OldBot::join(s.addr, v, name).unwrap();
        b.send_distance(10);
        while b.chunks.len() < 400 {
            b.next().unwrap();
        }
        (used("self") - used("thread-self") - start) * 1e6 / b.chunks.len() as f64
    };
    // the world is made in the first rounds
    for i in 0..3 {
        round(SERVER, &format!("First{i}"));
    }
    let mut all = vec![Vec::new(); VERSIONS.len()];
    for i in 0..7 {
        for (v, times) in all.iter_mut().enumerate() {
            times.push(round(v, &format!("Bot{v}x{i}")));
        }
    }
    println!("processor time for each chunk, with everything the server does for it; the middle of 7 rounds, and the longest");
    for (v, mut times) in all.into_iter().enumerate() {
        times.sort_by(f64::total_cmp);
        println!("{}: {:.0} µs, {:.0} µs", VERSIONS[v].name, times[3], times[6]);
    }
}

/// The tables are loaded when the first client comes, and again for every 8 more.
#[test]
#[ignore]
fn start() {
    let s = server(|_| ());
    let v = VERSIONS.len() - 1;
    for name in ["First", "Second", "Third"] {
        let (time, before) = (std::time::Instant::now(), used("self") - used("thread-self"));
        OldBot::join(s.addr, v, name).unwrap();
        println!("{name}: joined after {} ms, with {:.2} s of processor time", time.elapsed().as_millis(), used("self") - used("thread-self") - before);
    }
}
