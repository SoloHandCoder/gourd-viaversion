//! Between 1.21.9 and 1.21.7.
use crate::layout::T;
use crate::nbt::Nbt;
use crate::step::{Ctx, Hooks, Out};
use crate::value::{Res, V, small_vec};

pub const DOWN: Hooks = Hooks {
    types: &[("resolvable_profile", profile), ("entity_data", typed_data), ("component.block_entity_data", typed_data)],
    packets: &[
        ("play_s2c.add_entity", add_entity),
        ("play_s2c.set_entity_motion", motion),
        ("play_s2c.set_default_spawn_position", spawn),
        ("play_s2c.player_rotation", rotation),
    ],
    ..Hooks::NONE
};
pub const UP: Hooks =
    Hooks { types: &[("resolvable_profile", profile_up), ("entity_data", typed_data_up), ("component.block_entity_data", typed_data_up)], packets: &[], ..Hooks::NONE };

/// Speeds were numbers of 1/8000 blocks per tick.
fn speed(v: &V) -> Res<[V; 3]> {
    let V::B(b) = v else { return Err("no speed".into()) };
    Ok(small_vec(b)?.map(|x| V::I((x.clamp(-3.9, 3.9) * 8000.) as i64)))
}
fn add_entity(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let [x, y, z] = speed(c.field(t, &v, "motion"))?;
    let Some(mut out) = c.turn("play_s2c.add_entity", t, v)? else { return Ok(Out::These(vec![])) };
    let to = c.packet_type("play_s2c.add_entity")?;
    [("mx", x), ("my", y), ("mz", z)].into_iter().for_each(|(n, v)| c.set(to, &mut out, n, v));
    Ok(Out::These(vec![("add_entity", out)]))
}
fn motion(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let [x, y, z] = speed(c.field(t, &v, "motion"))?;
    let p = c.packet("play_s2c.set_entity_motion", vec![("id", c.field(t, &v, "id").clone()), ("x", x), ("y", y), ("z", z)])?;
    Ok(Out::These(vec![("set_entity_motion", p)]))
}
fn spawn(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let pos = c.field(t, &v, "spawn").list()[1].clone();
    let p = c.packet("play_s2c.set_default_spawn_position", vec![("pos", pos), ("angle", c.field(t, &v, "yaw").clone())])?;
    Ok(Out::These(vec![("set_default_spawn_position", p)]))
}
/// There was no way to turn the head by an angle, so only turning it to one arrives.
fn rotation(c: &mut Ctx, v: V, t: T) -> Res<Out> {
    let relative = ["relative_yaw", "relative_pitch"].iter().any(|n| c.field(t, &v, n).int() != 0);
    Ok(if relative { Out::These(vec![]) } else { Out::Go(v) })
}
/// A whole profile, or only what is known of it; only the second was there.
fn profile(c: &mut Ctx, v: V, _: T, tb: T) -> Res<Option<V>> {
    let Some(V::C(side, p)) = v.list().first() else { return Err("no profile".into()) };
    let p = p.list();
    let (name, id) = if *side == 0 { (V::some(p[1].clone()), V::some(p[0].clone())) } else { (p[0].clone(), p[1].clone()) };
    c.make(tb, vec![("name", name), ("id", id), ("properties", p[2].clone())]).map(Some)
}
fn profile_up(c: &mut Ctx, v: V, _: T, tb: T) -> Res<Option<V>> {
    let known = v.list().to_vec();
    let mut out = c.to.format().default(tb, None)?;
    if let V::L(l) = &mut out {
        l[0] = V::C(1, V::L(known).into());
    }
    Ok(Some(out))
}
/// The type was inside the data, as its name.
fn typed_data(c: &mut Ctx, v: V, ta: T, _: T) -> Res<Option<V>> {
    let registry = if c.from.layout.types[ta].name == "entity_data" { "entity_type" } else { "block_entity_type" };
    let [kind, V::B(data)] = v.list() else { return Err("data without a type".into()) };
    let mut data = Nbt::parse(data)?;
    let name = c.name(registry, kind.int() as i32);
    if !matches!(data, Nbt::Map(_)) {
        data = Nbt::Map(Vec::new());
    }
    data.put("id", Nbt::Text(format!("minecraft:{name}")));
    Ok(Some(V::B(data.bytes())))
}
fn typed_data_up(c: &mut Ctx, v: V, ta: T, _: T) -> Res<Option<V>> {
    let registry = if c.from.layout.types[ta].name == "entity_data" { "entity_type" } else { "block_entity_type" };
    let V::B(data) = &v else { return Err("no data".into()) };
    let mut data = Nbt::parse(data)?;
    let id = data.take("id");
    let Some(kind) = id.as_ref().and_then(|i| c.number(registry, i.text()?.trim_start_matches("minecraft:"))) else { return Ok(None) };
    Ok(Some(V::L(vec![V::I(kind as i64), V::B(data.bytes())])))
}
