//! The tables in `data/` and `protocols/`: every version loads, and nothing of a newer version is forgotten.
use gourd_viaversion::layout::Kind;
use gourd_viaversion::world::{VERSIONS, World};

fn world() -> World {
    World::load().unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn every_new_thing_has_a_replacement() {
    let w = world();
    let mut missing = Vec::new();
    for (n, [down, up]) in w.steps.iter().enumerate() {
        let (new, old) = (&w.versions[n].names, &w.versions[n + 1].names);
        for registry in ["block", "item", "entity_type", "particle_type", "menu", "mob_effect", "potion", "command_argument_type"] {
            let r = w.regs.get(registry).unwrap_or_else(|| panic!("no registry {registry}"));
            let list = |v: &gourd_viaversion::data::Names| v.list(&format!("registry/{registry}")).to_vec();
            let (new_list, old_list) = (list(new), list(old));
            for (i, name) in new_list.iter().enumerate() {
                if down.map(r).unwrap().get(i as i64).is_none() && *name != "jukebox" {
                    missing.push(format!("{}: {registry} {name}", old.version));
                }
            }
            for (i, name) in old_list.iter().enumerate() {
                if up.map(r).unwrap().get(i as i64).is_none() && registry != "command_argument_type" && registry != "particle_type" && *name != "creaking_transient" {
                    missing.push(format!("{} upwards: {registry} {name}", old.version));
                }
            }
        }
        // a replacement that is never used has a typo
        for r in &w.versions[n + 1].replace {
            let list = |v: &gourd_viaversion::data::Names| -> Vec<String> {
                if r.registry == "metadata" { return vec![r.from.clone(), r.to.clone()]; }
                let kind = if v.lists.contains_key(format!("registry/{}", r.registry).as_str()) { "registry/" } else if r.registry.starts_with("packets/") { "" } else { "synced/" };
                v.list(&format!("{kind}{}", r.registry)).iter().map(|s| s.to_string()).collect()
            };
            let (a, b) = r.from.split_once('*').unwrap_or((&r.from, "\0"));
            let hits: Vec<_> = list(new)
                .into_iter()
                .filter_map(|x| if b == "\0" { (x == a).then(String::new) } else { x.strip_prefix(a)?.strip_suffix(b).map(String::from) })
                .collect();
            if hits.is_empty() {
                missing.push(format!("{}: nothing is called {} {}", old.version, r.registry, r.from));
            }
            let to = r.to.split('[').next().unwrap();
            if !r.from.contains('*') && !list(old).iter().any(|x| x == to) {
                missing.push(format!("{}: there is no {} {to}", old.version, r.registry));
            }
        }
    }
    assert!(missing.is_empty(), "{} missing:\n{}", missing.len(), missing.join("\n"));
}

#[test]
fn every_packet_is_described_or_known_to_be_dropped() {
    let w = world();
    let mut missing = Vec::new();
    for v in &w.versions {
        for (state, list) in &v.layout.packets {
            for (i, t) in list.iter().enumerate() {
                let name = v.names.list(&format!("packets/{state}"))[i];
                if t.is_none() && !name.starts_with("debug") && !name.contains("test_") {
                    missing.push(format!("{} {state} {name}", v.names.version));
                }
            }
        }
        let Kind::Switch(_, cases) = v.layout.kind(v.layout.named["component"]) else { panic!("component isn't a switch") };
        for (i, c) in cases.iter().enumerate() {
            if c.is_none() {
                missing.push(format!("{} component {}", v.names.version, v.names.list("registry/data_component_type")[i]));
            }
        }
    }
    assert!(missing.is_empty(), "{} missing:\n{}", missing.len(), missing.join("\n"));
}

#[test]
fn protocol_numbers_are_in_order() {
    let w = world();
    assert!(VERSIONS.windows(2).all(|v| v[0].protocol > v[1].protocol));
    for (f, v) in VERSIONS.iter().zip(&w.versions) {
        assert_eq!(f.protocol, v.names.protocol, "{}", f.name);
        assert!(f.releases.contains(&f.name));
    }
}
