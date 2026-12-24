//! The tables in `data/`: which names exist in which version, and their numbers. `tools/extract.py` writes them and explains the
//! format.
use std::collections::HashMap;
use std::rc::Rc;

pub type List = Rc<Vec<&'static str>>;

/// One version of Minecraft, by the numbers it uses.
pub struct Names {
    pub version: &'static str,
    pub protocol: i32,
    pub lists: HashMap<&'static str, List>,
    index: HashMap<&'static str, HashMap<&'static str, i32>>,
    pub blocks: Vec<Block>,
    pub states: usize,
}
/// A block and the numbers of its states.
#[derive(Clone)]
pub struct Block {
    pub name: &'static str,
    pub first: usize,
    pub default: usize,
    pub count: usize,
    pub shape: Rc<Shape>,
}
#[derive(PartialEq)]
pub struct Shape(pub Vec<(&'static str, Vec<&'static str>)>);
impl Shape {
    /// The properties of a state, by its place among the states of the block. The last property changes fastest.
    pub fn values(&self, mut at: usize) -> Vec<(&'static str, &'static str)> {
        let mut all: Vec<_> = self
            .0
            .iter()
            .rev()
            .map(|(name, values)| {
                let v = values[at % values.len()];
                at /= values.len();
                (*name, v)
            })
            .collect();
        all.reverse();
        all
    }
    /// The state that has these properties. For what isn't mentioned or unknown it takes `default`.
    pub fn find(&self, wanted: &[(&str, &str)], default: usize) -> usize {
        let defaults = self.values(default);
        self.0.iter().zip(defaults).fold(0, |at, ((name, values), (_, d))| {
            let place = |v: &str| values.iter().position(|x| *x == v);
            let v = wanted.iter().find(|w| w.0 == *name).and_then(|w| place(w.1)).or_else(|| place(d));
            at * values.len() + v.unwrap_or(0)
        })
    }
}

impl Names {
    pub fn read(version: &'static str, text: &'static str, newer: Option<&Names>) -> Self {
        let mut lists = newer.map(|n| n.lists.clone()).unwrap_or_default();
        lists.retain(|k, _| !k.starts_with("tag/"));
        for line in text.lines() {
            if let Some(gone) = line.strip_prefix('-') {
                lists.remove(gone);
                continue;
            }
            let mut words = line.split(' ');
            let key = words.next().unwrap_or("");
            let old = newer.and_then(|n| n.lists.get(key));
            let mut list = Vec::new();
            for w in words.filter(|w| !w.is_empty()) {
                if let Some(name) = w.strip_prefix('\'') {
                    list.push(name);
                } else if w.as_bytes()[0].is_ascii_digit() && w.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                    let (a, b) = w.split_once('-').unwrap_or((w, w));
                    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
                    list.extend_from_slice(&old.expect("a range needs a newer list")[a..=b]);
                } else {
                    list.push(w);
                }
            }
            lists.insert(key, Rc::new(list));
        }
        let index = lists
            .iter()
            .filter(|(k, _)| k.starts_with("registry/") || k.starts_with("packets/"))
            .map(|(k, l)| (*k, l.iter().enumerate().map(|(i, n)| (*n, i as i32)).collect()))
            .collect();
        let mut shapes = HashMap::new();
        for (k, l) in &lists {
            if let Some((shape, default)) = k.strip_prefix("state/").and_then(|k| k.rsplit_once('/')) {
                let props = shape.split(',').filter_map(|p| p.split_once('=')).map(|(n, v)| (n, v.split('|').collect())).collect();
                let shape = Rc::new(Shape(props));
                l.iter().for_each(|b| drop(shapes.insert(*b, (shape.clone(), default.parse::<usize>().unwrap()))));
            }
        }
        let plain = Rc::new(Shape(Vec::new()));
        let mut states = 0;
        let blocks = lists["registry/block"]
            .iter()
            .map(|name| {
                let (shape, default) = shapes.get(name).cloned().unwrap_or((plain.clone(), 0));
                let count = shape.0.iter().map(|p| p.1.len()).product();
                states += count;
                Block { name, first: states - count, default, count, shape }
            })
            .collect();
        let protocol = lists["protocol"][0].parse().unwrap();
        Self { version, protocol, lists, index, blocks, states }
    }
    pub fn list(&self, key: &str) -> &[&'static str] {
        self.lists.get(key).map_or(&[], |l| l)
    }
    /// The number of a name in `registry/...` or `packets/...`.
    pub fn number(&self, key: &str, name: &str) -> Option<i32> {
        self.index.get(key)?.get(name).copied()
    }
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks.get(self.number("registry/block", name)? as usize)
    }
}
