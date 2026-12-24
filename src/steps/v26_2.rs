//! Between 26.3 and 26.2.
use super::v26_3::argument;
use crate::layout::T;
use crate::nbt::Nbt;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V};

pub const DOWN: Hooks = Hooks {
    types: &[
        ("argument", argument),
        ("spawn_info", spawn_info),
        ("particle", particle),
        ("trim_material", trim_material),
        ("component.pot_decorations", pot_decorations),
        ("slot_display", slot_display),
        ("block_entity", chunk_pot),
        ("advancement", advancement),
    ],
    packets: &[
        ("play_s2c.block_entity_data", pot),
        ("play_s2c.entity_position_sync", position),
        ("play_s2c.level_particles", particles),
        ("play_s2c.explode", explode),
        ("play_s2c.move_entity_pos", moved),
        ("play_s2c.move_entity_pos_rot", moved),
        ("play_s2c.swing_animation", swing_animation),
        ("play_s2c.animate", animate),
        ("play_s2c.open_sign_editor", sign_editor),
        ("play_s2c.open_screen", open_screen),
        ("play_s2c.container_set_data", container_data),
        ("play_s2c.add_entity", add_entity),
        ("play_s2c.set_entity_motion", entity_motion),
    ],
    ..Hooks::NONE
};
pub const UP: Hooks = Hooks {
    types: &[("trim_material", trim_material_up), ("component.pot_decorations", pot_decorations_up)],
    packets: &[
        ("play_c2s.accept_teleportation", accept_teleportation),
        ("play_c2s.move_player_pos_rot", moved_by_player),
        ("play_c2s.swing", swing),
        ("play_c2s.use_item", used),
        ("play_c2s.use_item_on", used),
        ("play_c2s.interact", used),
        ("play_c2s.client_tick_end", tick_end),
        ("play_c2s.sign_update", sign_update),
    ],
    ..Hooks::NONE
};
const NOTHING: Res<Out> = Ok(Out::These(Vec::new()));
fn one(name: &'static str, v: V) -> Res<Out> {
    Ok(Out::These(vec![(name, v)]))
}

fn spawn_info(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    // 0 is none and 1 survival; now -1 is none
    if let Some(p) = c.field_mut(ta, &mut v, "previous") {
        *p = V::I(p.int() - 1);
    }
    c.plain(ta, tb, v)
}
/// Its place on the screen was a part of how it is displayed.
fn advancement(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let place = [c.field(ta, &v, "x").clone(), c.field(ta, &v, "y").clone()];
    let Some(mut out) = c.plain(ta, tb, v)? else { return Ok(None) };
    if let V::L(fields) = &mut out {
        if let Some(V::O(display)) = fields.get_mut(2) {
            if let V::L(d) = &mut **display {
                let n = d.len().saturating_sub(2);
                d.splice(n.., place);
            }
        }
    }
    Ok(Some(out))
}
fn particle(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let color = match c.case_name(ta, &v) {
        "red_poplar_leaves" => 0xffb8322a_u32,
        "orange_poplar_leaves" => 0xffd87b2c,
        "yellow_poplar_leaves" => 0xffe2c040,
        _ => return c.plain(ta, tb, v),
    };
    Ok(c.case(tb, "tinted_leaves").map(|i| V::C(i, V::L(vec![V::I(color as i32 as i64)]).into())))
}
fn trim_material(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    if let V::O(m) = &mut v {
        if let V::L(l) = &mut **m {
            let name = l[0].str().rsplit(['/', ':']).next().unwrap_or("").to_string();
            let text = l.pop().unwrap_or(V::N);
            *l = vec![V::S(name), V::L(vec![]), text];
            return Ok(Some(v));
        }
    }
    c.plain(ta, tb, v)
}
fn trim_material_up(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    if let V::O(m) = &mut v {
        if let V::L(l) = &mut **m {
            *l = vec![V::S(format!("minecraft:{}", l[0].str())), l.pop().unwrap_or(V::N)];
            return Ok(Some(v));
        }
    }
    c.plain(ta, tb, v)
}
/// Four items became four options with stacks.
fn pot_decorations(c: &mut Ctx, v: V, _: T, _: T) -> Res<Option<V>> {
    let brick = c.number("item", "brick").unwrap_or(0) as i64;
    let mut out = Vec::new();
    for side in v.list() {
        out.push(match side {
            V::O(i) => match &**i {
                V::Item(i) => {
                    c.changed |= !i.added.is_empty() || !i.removed.is_empty();
                    c.by_name("item", i.item as i64).unwrap_or(brick)
                }
                _ => brick,
            },
            _ => brick,
        });
    }
    Ok(Some(V::L(out.into_iter().map(V::I).collect())))
}
fn pot_decorations_up(c: &mut Ctx, v: V, _: T, _: T) -> Res<Option<V>> {
    let brick = c.number("item", "brick");
    let mut out = vec![V::N; 4];
    for (side, i) in out.iter_mut().zip(v.list()) {
        if let Some(item) = c.by_name("item", i.int()).map(|i| i as i32).filter(|i| Some(*i) != brick) {
            let i = crate::value::Item { item, count: 1, added: vec![], removed: vec![], origin: None, changed: false };
            *side = V::some(V::Item(i.into()));
        }
    }
    Ok(Some(V::L(out)))
}
/// The same in the data of the block.
fn sherds(_: &mut Ctx, data: &mut Nbt) {
    if let Some(sides) = data.take("sherds") {
        let side = |n: &str| sides.get(n).and_then(|s| s.get("id")).and_then(Nbt::text).unwrap_or("minecraft:brick").to_string();
        data.put("sherds", Nbt::List(["back", "left", "right", "front"].map(|n| Nbt::Text(side(n))).to_vec()));
    }
}
fn chunk_pot(c: &mut Ctx, mut v: V, ta: T, tb: T) -> Res<Option<V>> {
    super::block_data(c, &mut v, ta, sherds)?;
    c.plain(ta, tb, v)
}
fn pot(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    super::block_data(c, &mut v, t, sherds)?;
    Ok(Out::Go(v))
}
/// Lists of items could only be tags.
fn slot_display(c: &mut Ctx, v: V, ta: T, tb: T) -> Res<Option<V>> {
    let tag = c.case_name(ta, &v) == "tag";
    match v {
        V::C(i, set) if tag => match *set {
            V::S(tag) => Ok(c.case(tb, "tag").map(|t| V::C(t, V::S(tag).into()))),
            V::L(l) => {
                let (all, item) = (c.case(tb, "composite").unwrap_or(0), c.case(tb, "item").unwrap_or(0));
                let items = l.iter().filter_map(|i| c.by_name("item", i.int())).map(|i| V::C(item, V::I(i).into())).collect();
                Ok(Some(V::C(all, V::L(items).into())))
            }
            other => Err(format!("a tag display {i} with {other:?}")),
        },
        v => c.plain(ta, tb, v),
    }
}

fn position(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let V::C(kind, path) = c.field(t, &v, "path") else { return NOTHING };
    let zero = || V::L(vec![V::f64(0.); 3]);
    // of several steps only the last counts; it glides there at the speed of that step
    let (pos, motion) = if *kind == 0 {
        ((**path).clone(), zero())
    } else {
        let steps = path.list().first().map_or(&[][..], V::list);
        let at = |i: usize| steps[i].list()[0].list().iter().map(V::as_f64).collect::<Vec<_>>();
        match steps.len() {
            0 => return NOTHING,
            1 => (steps[0].list()[0].clone(), zero()),
            n => {
                let ticks = steps[n - 1].list()[1].int().max(1) as f64;
                let motion = at(n - 1).iter().zip(at(n - 2)).map(|(a, b)| V::f64((a - b) / ticks)).collect();
                (steps[n - 1].list()[0].clone(), V::L(motion))
            }
        }
    };
    let get = |n: &str| c.field(t, &v, n).clone();
    let change = V::L(vec![pos, motion, get("yaw"), get("pitch")]);
    one("entity_position_sync", c.packet("play_s2c.entity_position_sync", vec![("id", get("id")), ("change", change), ("ground", get("ground"))])?)
}
fn moved(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &str| c.field(t, &v, n).clone();
    let V::L(delta) = get("delta") else { return NOTHING };
    let properties = delta[0].int();
    let sum = |i: usize| match properties > 1 {
        true => delta.last().map_or(&[][..], V::list).iter().map(|s| s.list()[i + 1].int()).sum(),
        false => delta[i + 1].int(),
    };
    let mut fields = vec![("id", get("id")), ("x", V::I(sum(0))), ("y", V::I(sum(1))), ("z", V::I(sum(2))), ("ground", V::I(properties & 1))];
    let yaw = get("yaw");
    if yaw == V::N {
        return one("move_entity_pos", c.packet("play_s2c.move_entity_pos", fields)?);
    }
    fields.extend([("yaw", yaw), ("pitch", get("pitch"))]);
    one("move_entity_pos_rot", c.packet("play_s2c.move_entity_pos_rot", fields)?)
}
fn explode(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let quiet = c.field(t, &v, "play").int() == 0;
    let Some(mut out) = c.turn("play_s2c.explode", t, v)? else { return NOTHING };
    if quiet {
        let sound = V::some(V::L(vec![V::S("minecraft:intentionally_empty".into()), V::N]));
        c.set(c.packet_type("play_s2c.explode")?, &mut out, "sound", sound);
    }
    one("explode", out)
}
/// Particles had one speed for all directions, and were always spread evenly around the middle.
fn particles(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &str| c.field(t, &v, n).clone();
    let speed = ["speed_x", "speed_y", "speed_z"].map(|n| get(n).as_f32());
    let mut spread = ["dx", "dy", "dz"].map(|n| get(n).as_f32());
    let mut at = ["x", "y", "z"].map(|n| get(n).as_f64());
    let (count, random) = (get("count").int(), get("randomization").int());
    let mut one_speed = speed.iter().fold(0f32, |a, s| if s.abs() > a.abs() { *s } else { a });
    if count == 0 && speed.iter().any(|s| *s != one_speed) {
        // the spread is the direction then
        (0..3).for_each(|i| spread[i] *= speed[i]);
        one_speed = 1.;
    } else if count > 0 && random != 0 {
        // it was between the position and the far corner
        for i in 0..3 {
            spread[i] /= 2.;
            at[i] += spread[i] as f64;
        }
    }
    let (limiter, always, particle) = (get("limiter"), get("always"), get("particle"));
    let ty = |v: &crate::step::Version| v.layout.named["particle"];
    let Some(particle) = c.convert(ty(c.from), ty(c.to), particle)? else { return NOTHING };
    let fields = vec![
        ("limiter", limiter),
        ("always", always),
        ("x", V::f64(at[0])),
        ("y", V::f64(at[1])),
        ("z", V::f64(at[2])),
        ("dx", V::f32(spread[0])),
        ("dy", V::f32(spread[1])),
        ("dz", V::f32(spread[2])),
        ("speed", V::f32(one_speed)),
        ("count", V::I(count)),
        ("particle", particle),
    ];
    one("level_particles", c.packet("play_s2c.level_particles", fields)?)
}
fn swing_animation(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.field(t, &v, "animation").list().first().is_none_or(|k| k.int() == 0) {
        return NOTHING;
    }
    let action = if c.field(t, &v, "hand").int() == 0 { 0 } else { 3 };
    one("animate", c.packet("play_s2c.animate", vec![("id", c.field(t, &v, "id").clone()), ("action", V::I(action))])?)
}
/// Waking up and two kinds of hits; swinging the arms was between them.
fn animate(c: &mut Ctx, mut v: V, t: T) -> Res<Out> {
    if let Some(a) = c.field_mut(t, &mut v, "action") {
        *a = V::I(match a.int() {
            0 => 2,
            n => n + 3,
        });
    }
    Ok(Out::Go(v))
}
fn sign_editor(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let front = V::I((c.field(t, &v, "side").int() == FRONT) as i64);
    one("open_sign_editor", c.packet("play_s2c.open_sign_editor", vec![("pos", c.field(t, &v, "pos").clone()), ("front", front)])?)
}
fn sign_update(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let get = |n: &str| c.field(t, &v, n).clone();
    let side = V::I(if get("front").int() != 0 { FRONT } else { 1 - FRONT });
    one("sign_update", c.packet("play_c2s.sign_update", vec![("pos", get("pos")), ("lines", get("lines")), ("side", side)])?)
}
const FRONT: i64 = 1;

/// The screen of a brewing stand knew two numbers, now it gets more.
fn open_screen(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let brewing = c.name("menu", c.field(t, &v, "type").int() as i32) == "brewing_stand";
    c.state.brewing = brewing.then(|| c.field(t, &v, "container").int());
    Ok(Out::Go(v))
}
fn container_data(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if c.state.brewing == Some(c.field(t, &v, "container").int()) && c.field(t, &v, "id").int() > 1 {
        return NOTHING;
    }
    Ok(Out::Go(v))
}
fn is_cushion(c: &Ctx, id: i64) -> bool {
    c.state.cushions.contains(&id)
}
/// Cushions become carpets that float.
fn add_entity(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let id = c.field(t, &v, "id").int();
    c.state.cushions.remove(&id);
    if c.entity.is_none_or(|e| c.name("entity_type", e) != "cushion") {
        return Ok(Out::Go(v));
    }
    c.state.cushions.insert(id);
    let Some(mut out) = c.turn("play_s2c.add_entity", t, v)? else { return NOTHING };
    let to = c.packet_type("play_s2c.add_entity")?;
    let carpet = c.to.names.block("white_carpet").map_or(0, |b| b.first);
    c.set(to, &mut out, "data", V::I(carpet as i64));
    c.set(to, &mut out, "motion", V::B(vec![0]));
    let boolean = c.number("serializer", "boolean").unwrap_or(0);
    let no_gravity = V::L(vec![V::L(vec![V::I(5), V::C(boolean, V::I(1).into())])]);
    let data = c.packet("play_s2c.set_entity_data", vec![("id", V::I(id)), ("data", no_gravity)])?;
    Ok(Out::These(vec![("add_entity", out), ("set_entity_data", data)]))
}
fn entity_motion(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if is_cushion(c, c.field(t, &v, "id").int()) { NOTHING } else { Ok(Out::Go(v)) }
}

/// The answer to a teleport also says where the player is now. The older client says so right afterwards, so it has to wait.
fn accept_teleportation(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    c.state.teleport = Some(c.field(t, &v, "id").clone());
    NOTHING
}
fn moved_by_player(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let Some(id) = c.state.teleport.take() else { return Ok(Out::Go(v)) };
    let get = |n: &'static str| (n, c.field(t, &v, n).clone());
    let accept = c.packet("play_c2s.accept_teleportation", vec![("id", id), get("x"), get("y"), get("z"), get("yaw"), get("pitch")])?;
    Ok(Out::These(vec![("accept_teleportation", accept), ("move_player_pos_rot", v)]))
}
/// Using something swung the arm, too. Now only hitting is told; the server knows the rest.
fn used(c: &mut Ctx, v: V, _: T) -> Res<Out> {
    c.state.used = true;
    Ok(Out::Go(v))
}
fn tick_end(c: &mut Ctx, v: V, _: T) -> Res<Out> {
    c.state.used = false;
    Ok(Out::Go(v))
}
fn swing(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    if std::mem::take(&mut c.state.used) || c.field(t, &v, "hand").int() != 0 {
        return NOTHING;
    }
    one("punch", V::L(vec![]))
}
