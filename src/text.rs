//! Chat text: texts the other version doesn't know get a readable replacement, and what clicking and hovering do is written in
//! another way since 1.21.5.
use crate::layout::{Kind, TextForm};
use crate::nbt::Nbt;
use crate::step::Ctx;

/// `polished_calcite_stairs` to `Polished Calcite Stairs`.
pub fn pretty(name: &str) -> String {
    let words = name.split('_').filter(|w| !w.is_empty()).enumerate().map(|(i, w)| match w {
        "of" | "the" | "and" | "on" | "a" | "in" if i > 0 => w.to_string(),
        _ => w[..1].to_uppercase() + &w[1..],
    });
    words.collect::<Vec<_>>().join(" ")
}
/// What to show for a text that a version doesn't have. The game puts arguments in for `%s`.
fn fallback(key: &str) -> String {
    let own = include_str!("../protocols/texts.txt").lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(" = "));
    own.map(Into::into).unwrap_or_else(|| pretty(key.rsplit('.').next().unwrap_or(key)))
}

/// The protocol where clicking and hovering got its new form, dialogs came, and pictures in text came.
const DIALOGS: i32 = 771;
const OBJECTS: i32 = 773;

pub fn convert(c: &mut Ctx, a: TextForm, b: TextForm, t: &mut Nbt) {
    match t {
        Nbt::List(l) => l.iter_mut().for_each(|t| convert(c, a, b, t)),
        Nbt::Map(_) => {
            if let Some(key) = t.get("translate").and_then(Nbt::text) {
                if c.way.missing_texts.contains(key) && t.get("fallback").is_none() {
                    let f = fallback(key);
                    t.put("fallback", f);
                }
            }
            for part in ["with", "extra", "separator"] {
                if let Some(p) = t.get_mut(part) {
                    convert(c, a, b, p);
                }
            }
            let protocol = c.to.names.protocol;
            if protocol < OBJECTS && c.from.names.protocol >= OBJECTS && (t.get("sprite").is_some() || t.get("player").is_some()) {
                for k in ["type", "object", "atlas", "sprite", "player", "hat"] {
                    t.take(k);
                }
                t.put("text", "");
            }
            if let Some(h) = t.take(if a == TextForm::New { "hover_event" } else { "hoverEvent" }) {
                if let Some(h) = hover(c, a, b, h) {
                    t.put(if b == TextForm::New { "hover_event" } else { "hoverEvent" }, h);
                }
            }
            if let Some(e) = t.take(if a == TextForm::New { "click_event" } else { "clickEvent" }) {
                let action = e.get("action").and_then(Nbt::text).unwrap_or("").to_string();
                let new = matches!(action.as_str(), "show_dialog" | "custom");
                if let Some(e) = if new && protocol < DIALOGS { None } else { click(a, b, &action, e) } {
                    t.put(if b == TextForm::New { "click_event" } else { "clickEvent" }, e);
                }
            }
        }
        _ => {}
    }
}
fn click(a: TextForm, b: TextForm, action: &str, mut e: Nbt) -> Option<Nbt> {
    if a == b {
        return Some(e);
    }
    let field = match action {
        "open_url" => "url",
        "run_command" | "suggest_command" => "command",
        "change_page" => "page",
        "copy_to_clipboard" => "value",
        _ => return None,
    };
    let (from, to) = if b == TextForm::Old { (field, "value") } else { ("value", field) };
    let v = e.take(from)?;
    let v = match (field, b) {
        ("page", TextForm::Old) => Nbt::Text(v.int()?.to_string()),
        ("page", TextForm::New) => Nbt::Int(v.text()?.parse().ok()?),
        _ => v,
    };
    let mut out = Nbt::Map(vec![("action".into(), action.into())]);
    out.put(to, v);
    Some(out)
}
fn hover(c: &mut Ctx, a: TextForm, b: TextForm, mut h: Nbt) -> Option<Nbt> {
    let action = h.take("action")?;
    let content = if a == TextForm::Old { h.take("contents").or_else(|| h.take("value"))? } else { h };
    let kind = action.text()?.to_string();
    // the content as a map, `value` for text
    let mut m = match (&*kind, a, content) {
        ("show_text", TextForm::Old, text) => Nbt::Map(vec![("value".into(), text)]),
        ("show_entity", TextForm::Old, mut m) => {
            m.rename("id", "uuid");
            m.rename("type", "id");
            m
        }
        ("show_item", TextForm::Old, Nbt::Text(id)) => Nbt::Map(vec![("id".into(), Nbt::Text(id))]),
        (_, _, m) => m,
    };
    match &*kind {
        "show_text" => convert(c, a, b, m.get_mut("value")?),
        "show_entity" => {
            if let Some(n) = m.get_mut("name") {
                convert(c, a, b, n);
            }
            let id = other_name(c, "entity_type", m.get("id")?.text()?)?;
            m.put("id", id);
        }
        "show_item" => {
            let id = other_name(c, "item", m.get("id")?.text()?)?;
            m.put("id", id);
            if let Some(Nbt::Map(l)) = m.get_mut("components") {
                l.retain_mut(|(k, v)| component(c, a, b, k, v).is_some());
            }
        }
        _ => return None,
    }
    let mut out = Nbt::Map(vec![("action".into(), action)]);
    if b == TextForm::Old {
        let content = match &*kind {
            "show_text" => m.take("value")?,
            "show_entity" => {
                m.rename("id", "type");
                m.rename("uuid", "id");
                m
            }
            _ => m,
        };
        out.put("contents", content);
    } else if let Nbt::Map(m) = m {
        m.into_iter().for_each(|(k, v)| out.put(&k, v));
    }
    Some(out)
}
fn other_name(c: &mut Ctx, registry: &str, name: &str) -> Option<String> {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let id = c.from.names.number(&format!("registry/{registry}"), short)?;
    let id = c.by_name(registry, id as i64)?;
    Some(format!("minecraft:{}", c.to.names.list(&format!("registry/{registry}")).get(id as usize)?))
}
/// Keeps those components of a shown item that mean the same in both versions; the client refuses all of the text otherwise.
fn component(c: &mut Ctx, a: TextForm, b: TextForm, key: &mut String, v: &mut Nbt) -> Option<()> {
    let (not, name) = key.strip_prefix('!').map_or(("", key.as_str()), |k| ("!", k));
    let id = c.from.names.number("registry/data_component_type", name.strip_prefix("minecraft:").unwrap_or(name))?;
    let new = c.by_name("data_component_type", id as i64)?;
    let case = |v: &crate::step::Version, i: i64| match v.layout.kind(v.layout.named["component"]) {
        Kind::Switch(_, l) => l.get(i as usize).copied().flatten(),
        _ => None,
    };
    let (ta, tb) = (case(c.from, id as i64)?, case(c.to, new)?);
    let name = c.to.names.list("registry/data_component_type")[new as usize];
    match name {
        "custom_name" | "item_name" | "lore" if a == b => convert(c, a, b, v),
        _ if !c.way.same(c.from, c.to, ta, tb) => return None,
        _ => {}
    }
    *key = format!("{not}minecraft:{name}");
    Some(())
}
