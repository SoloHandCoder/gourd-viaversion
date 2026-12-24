//! Items that an older client can't show completely carry a mark in their custom data. When the client gives such an item back, the
//! mark tells which one it was, and it becomes the original again. A mark is only good for the connection that got it, and nobody
//! can guess one.
use crate::nbt::Nbt;
use crate::value::{Item, Origin, V};
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::rc::Rc;

const KEY: &str = "gourd:origin";
const MOST: usize = 4096;

pub struct Known {
    pub origin: Rc<Origin>,
    /// As the client got it, without the mark.
    pub sent: Item,
}
#[derive(Default)]
pub struct Marks {
    known: HashMap<i64, Rc<Known>>,
    order: VecDeque<i64>,
    secret: RandomState,
}

/// Runs `f` on every item in a value, the innermost first.
pub fn each(v: &mut V, f: &mut dyn FnMut(&mut Item)) {
    match v {
        V::L(l) => l.iter_mut().for_each(|v| each(v, f)),
        V::O(v) | V::C(_, v) => each(v, f),
        V::Item(i) => {
            i.added.iter_mut().for_each(|c| each(&mut c.1, f));
            f(i);
        }
        _ => {}
    }
}

impl Marks {
    /// Marks an item for the client. `custom_data`: the number of that component.
    pub fn mark(&mut self, i: &mut Item, custom_data: i32) {
        let (true, Some(origin)) = (i.changed, i.origin.take()) else { return };
        // the same item gets the same mark, so that the client still stacks them; the count doesn't matter
        let mut one = origin.0.clone();
        if let V::Item(i) = &mut one {
            i.count = 1;
            i.origin = None;
        }
        let mark = self.secret.hash_one(format!("{one:?}")) as i64;
        if !self.known.contains_key(&mark) {
            self.order.push_back(mark);
            if self.order.len() > MOST {
                self.order.pop_front().and_then(|old| self.known.remove(&old));
            }
        }
        self.known.insert(mark, Rc::new(Known { origin, sent: i.clone() }));
        let old = i.added.iter_mut().find(|c| c.0 == custom_data);
        let data = old.as_ref().and_then(|c| if let V::B(b) = &c.1 { Nbt::parse(b).ok() } else { None });
        let mut data = data.filter(|d| matches!(d, Nbt::Map(_))).unwrap_or(Nbt::Map(Vec::new()));
        data.put(KEY, Nbt::Long(mark));
        match old {
            Some(c) => c.1 = V::B(data.bytes()),
            None => i.added.push((custom_data, V::B(data.bytes()))),
        }
    }
    /// Takes the mark off an item from the client.
    pub fn unmark(&self, i: &mut Item, custom_data: i32) -> Option<Rc<Known>> {
        let at = i.added.iter().position(|c| c.0 == custom_data)?;
        let V::B(b) = &i.added[at].1 else { return None };
        let mut data = Nbt::parse(b).ok()?;
        let mark = data.take(KEY)?;
        let known = mark.int().and_then(|m| self.known.get(&m)).filter(|k| k.sent.item == i.item).cloned();
        let had = known.as_ref().is_some_and(|k| k.sent.component(custom_data).is_some());
        if !had && data == Nbt::Map(Vec::new()) {
            i.added.remove(at);
        } else {
            i.added[at].1 = V::B(data.bytes());
        }
        known
    }
}

/// The original, with what the client changed since it got it. All three are in the version of the server.
pub fn merge(origin: &Item, sent: &Item, now: &Item) -> Item {
    let mut out = Item { count: now.count, origin: None, changed: false, ..origin.clone() };
    for (id, v) in &now.added {
        if !sent.component(*id).is_some_and(|s| crate::value::same_value(s, v)) {
            out.added.retain(|c| c.0 != *id);
            out.removed.retain(|c| c != id);
            out.added.push((*id, v.clone()));
        }
    }
    for (id, _) in &sent.added {
        if now.component(*id).is_none() {
            out.added.retain(|c| c.0 != *id);
        }
    }
    for id in &now.removed {
        if !sent.removed.contains(id) {
            out.added.retain(|c| c.0 != *id);
            out.removed.push(*id);
        }
    }
    out
}
