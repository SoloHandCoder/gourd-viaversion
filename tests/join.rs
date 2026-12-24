//! Every version joins a real server with the plugin and plays a little.
mod common;
use common::*;
use gourd_viaversion::world::{SERVER, VERSIONS};
use std::time::Instant;

#[test]
fn everyone_joins_and_talks() {
    let s = server(|_| ());
    let mut all: Vec<OldBot> = others().map(|v| OldBot::join(s.addr, v, &format!("Bot{v}")).unwrap_or_else(|e| panic!("{}: {e}", VERSIONS[v].name))).collect();
    for i in 0..all.len() {
        let text = format!("hello from {}", VERSIONS[i + 1].name);
        all[i].chat(&text);
        all.iter_mut().for_each(|b| b.hear(&text));
    }
}

#[test]
fn everyone_sees_the_same_world() {
    let s = server(|c| {
        (c.world_type, c.seed, c.view_distance) = ("normal".into(), "12".into(), 4);
    });
    let count = 81;
    let see = |v: usize| {
        let mut b = OldBot::join(s.addr, v, &format!("Bot{v}")).unwrap();
        let start = Instant::now();
        while b.chunks.len() < count {
            b.next().unwrap_or_else(|e| panic!("{}: {e}", VERSIONS[v].name));
            assert!(start.elapsed().as_secs() < 30, "{}: only {} chunks came", VERSIONS[v].name, b.chunks.len());
        }
        b
    };
    let server = see(SERVER);
    for v in others() {
        let old = see(v);
        // water keeps flowing meanwhile
        let flows = |s: u32| matches!(old.block_name(s as i64), "air" | "cave_air" | "water" | "lava");
        let states = &world().states[v];
        let mut changed = Vec::new();
        for (at, sections) in &old.chunks {
            let Some(own) = server.chunks.get(at) else { continue };
            for (n, (a, b)) in own.iter().zip(sections).enumerate() {
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    let wanted = states.get(*a as usize).copied().unwrap_or(*a);
                    if wanted != *b && !(flows(wanted) && flows(*b)) {
                        changed.push(format!("{} is {} in section {n} of chunk {at:?}, block {i}", old.block_name(wanted as i64), old.block_name(*b as i64)));
                    }
                }
            }
        }
        // gravel falls, grass grows and lava turns to stone
        assert!(changed.len() < 300, "{}: {} blocks are wrong: {:?}", VERSIONS[v].name, changed.len(), &changed[..20]);
    }
}
