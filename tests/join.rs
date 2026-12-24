//! Every version joins a real server with the plugin and plays a little.
mod common;
use common::*;
use gourd_bot::TestServer;
use gourd_viaversion::world::{SERVER, VERSIONS};

fn server(change: impl FnOnce(&mut gourd_server::Config)) -> TestServer {
    let dir = plugin();
    TestServer::start(|c| {
        c.plugin_dir = dir.into();
        c.plugins = toml::from_str("ViaVersion = { translate = true }").unwrap();
        change(c);
    })
}
fn others() -> impl Iterator<Item = usize> {
    (0..VERSIONS.len()).filter(|v| *v != SERVER)
}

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
