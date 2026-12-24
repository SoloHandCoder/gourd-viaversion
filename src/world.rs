//! All versions, and the steps between them.
use crate::data::Names;
use crate::layout::{Registries, Source};
use crate::step::{Version, Way};
use crate::steps;
use crate::value::Res;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// A version and its files, `data/<version>.txt` and `protocols/<version>.txt`.
pub struct File {
    pub protocol: i32,
    pub name: &'static str,
    /// All versions with this protocol. The client knows the content of the registries of its own version by this name.
    pub releases: &'static [&'static str],
    data: &'static str,
    packets: &'static str,
}
impl File {
    pub fn data(&self) -> &'static str {
        self.data
    }
}
macro_rules! versions {
    ($($protocol:literal $name:literal: $($release:literal)+,)*) => {
        &[$(File {
            protocol: $protocol,
            name: $name,
            releases: &[$($release),+],
            data: include_str!(concat!("../data/", $name, ".txt")),
            packets: include_str!(concat!("../protocols/", $name, ".txt")),
        }),*]
    };
}
/// From the newest to the oldest.
pub const VERSIONS: &[File] = versions! {
    779 "26.4.1": "26.4.1",
    778 "26.4": "26.4",
    777 "26.3": "26.3",
    776 "26.2": "26.2",
    775 "26.1.2": "26.1" "26.1.1" "26.1.2",
    774 "1.21.11": "1.21.11",
    773 "1.21.10": "1.21.9" "1.21.10",
    772 "1.21.8": "1.21.7" "1.21.8",
    771 "1.21.6": "1.21.6",
    770 "1.21.5": "1.21.5",
    769 "1.21.4": "1.21.4",
    768 "1.21.3": "1.21.2" "1.21.3",
    767 "1.21.1": "1.21" "1.21.1",
};
/// The place of the version that the server speaks.
pub const SERVER: usize = 0;

pub struct World {
    pub versions: Vec<Version>,
    /// Between version `i` and `i + 1`: to the older one, and back.
    pub steps: Vec<[Way; 2]>,
    pub regs: Registries,
    /// What to do with a packet, by client version, state and number.
    pub routes: RefCell<HashMap<(usize, &'static str, i32), Route>>,
    /// All block states from the server's version to that of a client.
    pub states: Vec<Rc<Vec<u32>>>,
    /// The block states of the server that are beds: before 26.2 those were block entities, and invisible without.
    pub beds: Range<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Route {
    Drop,
    Same(i32),
    Work,
}

impl World {
    pub fn load() -> Res<Self> {
        let mut regs = Registries::default();
        let mut source = Source::default();
        let mut versions: Vec<Version> = Vec::new();
        for f in VERSIONS {
            let names = Names::read(f.name, f.data, versions.last().map(|v| &v.names));
            source.read(f.name, f.packets)?;
            let layout = source.layout(&names, &mut regs)?;
            versions.push(Version::new(names, layout, source.replace.clone()));
        }
        let steps: Vec<_> = versions
            .windows(2)
            .map(|w| {
                let (new, old) = (&w[0], &w[1]);
                let way = |older| {
                    let (a, b) = if older { (new, old) } else { (old, new) };
                    Way::new(a, b, &old.replace, older, &regs, steps::hooks(old.names.version, older))
                };
                [way(true), way(false)]
            })
            .collect();
        let states = (0..versions.len()).map(|i| {
            let mut all: Vec<u32> = Vec::new();
            let mut at = SERVER;
            while at != i {
                let (way, next) = if at < i { (&steps[at][0], at + 1) } else { (&steps[at - 1][1], at - 1) };
                if let Some(s) = &way.states {
                    if all.is_empty() {
                        all = s.to_vec();
                    } else {
                        all.iter_mut().for_each(|x| *x = s.get(*x as usize).copied().unwrap_or(0));
                    }
                }
                at = next;
            }
            Rc::new(all)
        });
        let states = states.collect();
        let beds: Vec<_> = versions[SERVER].names.blocks.iter().filter(|b| b.name.ends_with("_bed")).collect();
        let beds = beds.first().map_or(0, |b| b.first as u32)..beds.last().map_or(0, |b| (b.first + b.count) as u32);
        Ok(Self { beds, versions, steps, regs, routes: RefCell::default(), states })
    }
    pub fn place(&self, protocol: i32) -> Option<usize> {
        self.versions.iter().position(|v| v.names.protocol == protocol)
    }
    /// The way from version `a` to its neighbour `b`.
    pub fn way(&self, a: usize, b: usize) -> &Way {
        if a < b { &self.steps[a][0] } else { &self.steps[b][1] }
    }
}
