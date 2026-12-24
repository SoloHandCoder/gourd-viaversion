//! Items, entities, and players who don't play fair.
mod common;
use common::*;
use gourd_viaversion::nbt::Nbt;
use gourd_viaversion::value::{Item, V};
use gourd_viaversion::world::{SERVER, VERSIONS};

fn slot_of(b: &OldBot, v: &V, slot: i64) -> Option<V> {
    let get = |f: &str| b.field("s2c", "container_set_slot", v, f).clone();
    (get("container").int() == 0 && get("slot").int() == slot).then(|| get("item"))
}
/// The item in the first place of the hotbar as soon as the server sends one that isn't empty.
fn received(b: &mut OldBot) -> V {
    let mut item = V::N;
    let done = b.wait_where("play", "container_set_slot", |b, v| match slot_of(b, v, 36) {
        Some(i) if i != V::N => {
            item = i;
            true
        }
        _ => false,
    });
    if done.is_err() {
        let said: Vec<_> = b.log.iter().filter(|g| g.name == "system_chat").map(|g| format!("{:?}", g.value)).collect();
        panic!("{}: no item came. {said:?}", b.version.names.version);
    }
    item
}
fn creative(b: &mut OldBot, slot: i64, item: V) {
    b.send("set_creative_mode_slot", vec![("slot", V::I(slot)), ("item", item)]);
}
/// What the server says is in a place of the hotbar.
fn stored(b: &mut OldBot, slot: i32) -> String {
    b.sync();
    b.forget();
    b.command(&format!("data get entity @s Inventory[{{Slot:{slot}b}}]"));
    let v = b.wait("system_chat");
    let V::B(text) = b.field("s2c", "system_chat", &v, "text") else { panic!("no text") };
    fn words(t: &Nbt, out: &mut String) {
        match t {
            Nbt::Text(t) => *out += t,
            Nbt::List(l) => l.iter().for_each(|t| words(t, out)),
            Nbt::Map(_) => ["text", "translate", "with", "extra"].iter().filter_map(|k| t.get(k)).for_each(|t| words(t, out)),
            _ => {}
        }
    }
    let mut out = String::new();
    words(&Nbt::parse(text).unwrap(), &mut out);
    assert!(out.contains(&format!("Slot: {slot}b")), "{}: {out}", b.version.names.version);
    out.replace(&format!("Slot: {slot}b"), "")
}
/// Runs `say` if the condition holds, and the same with "not" otherwise.
fn check(b: &mut OldBot, condition: &str, what: &str) {
    b.command(&format!("execute if {condition} run say yes: {what}"));
    b.command(&format!("execute unless {condition} run say no: {what}"));
    b.hear(what);
    let good = b.log.iter().any(|g| contains(&g.value, &format!("yes: {what}")));
    assert!(good, "{}: {what}", b.version.names.version);
}

#[test]
fn items_come_back_unchanged() {
    let s = server(|_| ());
    // things that only the newest versions have, parts that older ones don't know, and a usual one
    let items = [
        "frostbite_spawn_egg[custom_data={a:1}]",
        "poplar_planks[custom_name=\"Wood\",lore=[{text:\"red\",color:\"red\"}]]",
        "diamond_sword[enchantments={sharpness:3},tooltip_display={hidden_components:[\"enchantments\"]},custom_model_data={floats:[1.5f],strings:[\"x\"]}]",
        "bundle[bundle_contents=[{id:\"poplar_planks\",count:3},{id:\"diamond\",count:2}]]",
        "potion[potion_contents={potion:\"long_freezing\"}]",
        "iron_sword[weapon={item_damage_per_attack:3},minimum_attack_charge=0.5f]",
        "apple[food={nutrition:3,saturation:2.5f}]",
        "stone",
    ];
    // the server's own version first, to be sure that the test itself is right
    for v in 0..VERSIONS.len() {
        let mut b = OldBot::join(s.addr, v, &format!("Bot{v}")).unwrap();
        for (n, item) in items.iter().enumerate() {
            b.command("clear @s");
            b.sync();
            b.forget();
            b.command(&format!("give @s {item} 1"));
            let got = received(&mut b);
            let before = stored(&mut b, 0);
            creative(&mut b, 37, got.clone());
            creative(&mut b, 36, V::N);
            assert_eq!(before, stored(&mut b, 1), "{}: item {n}", VERSIONS[v].name);
        }
        if world().versions[v].names.number("registry/item", "poplar_planks").is_some() {
            continue;
        }
        // and a mark can't be made up or changed
        b.command("clear @s");
        b.sync();
        b.forget();
        b.command("give @s poplar_planks[custom_data={secret:1}] 1");
        let V::Item(real) = received(&mut b) else { panic!("no item") };
        let Item { added, .. } = &*real;
        assert!(added.iter().any(|c| contains(&c.1, "gourd:origin")), "{}: no mark", VERSIONS[v].name);
        let mut forged = real.clone();
        for c in &mut forged.added {
            if let V::B(d) = &mut c.1 {
                if let Some(at) = d.windows(12).position(|w| w == b"gourd:origin") {
                    d[at + 12] ^= 1;
                }
            }
        }
        creative(&mut b, 37, V::Item(forged));
        b.sync();
        check(&mut b, "items entity @s hotbar.0 *[custom_data~{secret:1}] unless items entity @s hotbar.1 poplar_planks", "a forged mark does nothing");
        // only creative players may make items at all
        b.command("gamemode survival");
        b.sync();
        creative(&mut b, 38, V::Item(real));
        b.sync();
        b.command("gamemode creative");
        check(&mut b, "entity @s unless items entity @s hotbar.2 *", "no items in survival");
    }
}

#[test]
fn every_item_and_entity_can_be_shown() {
    let s = server(|c| c.max_packets_per_second = 100_000);
    let server = &world().versions[SERVER].names;
    let mut all: Vec<OldBot> = others().map(|v| OldBot::join(s.addr, v, &format!("Bot{v}")).unwrap()).collect();
    let mut admin = OldBot::join(s.addr, SERVER, "Admin").unwrap();
    for b in &mut all {
        b.forget();
    }
    let items = server.list("registry/item");
    for (n, item) in items.iter().enumerate().skip(1) {
        admin.command(&format!("item replace entity @a container.{} with {item}", n % 36));
        if n % 40 == 0 {
            admin.sync();
        }
    }
    let skip = ["player", "fishing_bobber", "ender_dragon", "wither", "lightning_bolt", "tnt", "fireball", "end_crystal"];
    for e in server.list("registry/entity_type").iter().filter(|e| !skip.contains(e)) {
        let data = match *e {
            "mannequin" => "{profile:{name:\"Somebody\"}}",
            "item" => "{Item:{id:\"frostbite_spawn_egg\"}}",
            "falling_block" => "{BlockState:{Name:\"poplar_planks\"}}",
            "minecart" => "{DisplayState:{Name:\"poplar_planks\"},CustomDisplayTile:1b}",
            _ => "{NoAI:1b}",
        };
        admin.command(&format!("execute at @s run summon {e} ~3 ~ ~3 {data}"));
        admin.sync();
    }
    for p in server.list("registry/particle_type") {
        admin.command(&format!("execute at @s run particle {p} ~ ~2 ~"));
    }
    for (e, n) in [("freezing", 0), ("breath_of_the_nautilus", 1), ("speed", 2)] {
        admin.command(&format!("effect give @a {e} 100 {n}"));
    }
    admin.command("say that was all");
    let mut seen = Vec::new();
    for b in &mut all {
        b.hear("that was all");
        seen.push(b.entities.len());
        let slots = b.log.iter().filter(|g| g.name == "container_set_slot").count();
        assert!(slots >= items.len() * 9 / 10, "{}: only {slots} items came", b.version.names.version);
    }
    let expected = admin.entities.len();
    assert!(seen.iter().all(|s| s.abs_diff(expected) < 12), "{expected} entities, but the others saw {seen:?}");
}

#[test]
fn broken_packets_end_only_that_connection() {
    let s = server(|_| ());
    let mut witness = OldBot::join(s.addr, 2, "Witness").unwrap();
    let mut random = 12345u64;
    let mut next = move || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random
    };
    for v in others() {
        for round in 0..6 {
            let mut b = OldBot::join(s.addr, v, &format!("Bad{v}")).unwrap();
            for _ in 0..40 {
                let id = next() as i32 % 75;
                let data: Vec<u8> = (0..next() % 60).map(|_| (next() >> if round % 2 == 0 { 0 } else { 5 }) as u8).collect();
                b.send_raw(id, &data);
            }
            b.send_raw(0x7fffffff, &[255; 20]);
            // it's either hung up on, or the packets happened to be fine but for the last one
            let mut closed = false;
            let start = std::time::Instant::now();
            while start.elapsed().as_secs() < 10 && !closed {
                closed = b.next().is_err();
            }
            assert!(closed, "{}: still connected", VERSIONS[v].name);
        }
        witness.chat(&format!("still here {v}"));
        witness.hear(&format!("still here {v}"));
    }
}

#[test]
fn the_server_still_checks_everything() {
    let s = server(|c| c.default_op_level = 0);
    for v in others() {
        let mut b = OldBot::join(s.addr, v, &format!("Bot{v}")).unwrap();
        b.command("op @s");
        b.command("gamemode survival");
        b.sync();
        assert!(!b.log.iter().any(|g| g.name == "game_event" && b.field("s2c", "game_event", &g.value, "event").int() == 3), "{}: it may use commands", VERSIONS[v].name);
        // far away at once
        let from = b.pos;
        b.forget();
        b.send("move_player_pos", vec![("x", V::f64(from[0] + 60.)), ("y", V::f64(from[1] + 40.)), ("z", V::f64(from[2])), ("flags", V::I(0))]);
        b.wait("player_position");
        assert!((b.pos[0] - from[0]).abs() < 1., "{}: it moved to {:?}", VERSIONS[v].name, b.pos);
    }
}

#[test]
fn the_server_list_and_other_versions() {
    let s = server(|_| ());
    for v in others() {
        let p = VERSIONS[v].protocol;
        assert!(OldBot::status(s.addr, p).contains(&format!("\"protocol\":{p}")), "{}", VERSIONS[v].name);
    }
    for p in [47, 765, 900] {
        let status = OldBot::status(s.addr, p);
        assert!(!status.contains(&format!("\"protocol\":{p}")) && status.contains(&format!("{} - 26.4.1", VERSIONS.last().unwrap().releases[0])), "{status}");
        let mut b = OldBot::connect(s.addr, 1, p, 2);
        b.send("hello", vec![("name", V::S("Old".into())), ("id", V::B(vec![0; 16]))]);
        let e = b.wait_where("play", "login", |_, _| true).err().unwrap();
        assert!(e.contains("refused") && e.contains("26.4.1") && e.contains("1.21.11"), "{p}: {e}");
    }
}

/// Before 1.21.2 the client had all recipes itself, with names; and it told differently which keys are pressed.
#[test]
fn recipe_book_and_vehicles_of_1_21_1() {
    let s = server(|_| ());
    let mut b = OldBot::join(s.addr, place("1.21.1"), "Cook").unwrap();
    b.command("gamemode survival");
    b.command("clear @s");
    b.sync();
    b.forget();
    b.command("recipe take @s *");
    b.sync();
    b.forget();
    b.command("recipe give @s crafting_table");
    let is_added = |b: &OldBot, v: &V| b.field("s2c", "recipe", v, "action").int() == 1;
    let known = b.wait_for("recipe", is_added);
    let name = b.field("s2c", "recipe", &known, "recipes").list()[0].clone();
    // it came with the recipe itself, before the client was told that it may show it
    let all = b.log.iter().rev().find(|g| g.name == "update_recipes").expect("the recipes came").value.clone();
    let all = b.field("s2c", "update_recipes", &all, "recipes");
    assert!(all.list().iter().any(|r| r.list()[0] == name), "{name:?} is not there");
    assert!(all.list().len() > 100, "only {} recipes, the stonecutter needs more", all.list().len());

    let click = |b: &mut OldBot| b.send("place_recipe", vec![("container", V::I(0)), ("recipe", name.clone()), ("all", V::I(0))]);
    b.forget();
    click(&mut b);
    let ghost = b.wait("place_ghost_recipe");
    assert_eq!(*b.field("s2c", "place_ghost_recipe", &ghost, "recipe"), name);
    b.command("give @s oak_planks 4");
    b.sync();
    b.forget();
    click(&mut b);
    let table = b.number("item", "crafting_table") as i32;
    b.wait_where("play", "container_set_slot", |b, v| {
        let made = matches!(b.field("s2c", "container_set_slot", v, "item"), V::Item(i) if i.item == table);
        made && b.field("s2c", "container_set_slot", v, "slot").int() == 0
    })
    .expect("a crafting table can be taken");
    // a name that isn't a recipe does nothing
    b.send("place_recipe", vec![("container", V::I(0)), ("recipe", V::S("gourd:x".into())), ("all", V::I(0))]);

    b.command("summon minecart ~ ~ ~");
    b.sync();
    b.forget();
    b.command("ride @s mount @e[type=minecart,limit=1,sort=nearest]");
    let me = b.player as i64;
    let sits = |b: &OldBot, v: &V| b.field("s2c", "set_passengers", v, "passengers").list().iter().any(|p| p.int() == me);
    b.wait_for("set_passengers", sits);
    b.forget();
    b.send("player_input", vec![("left", V::f32(0.)), ("forward", V::f32(0.)), ("flags", V::I(2))]);
    b.wait_for("set_passengers", |b, v| !sits(b, v));
}
