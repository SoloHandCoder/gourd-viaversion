//! A second player for trying out the plugin by hand: it joins, builds a small place high in the air that shows all kinds of things,
//! and walks around there.
//!     cargo run --example walker 127.0.0.1:25565
//! The server has to be in offline mode, and the player `Walker` an operator (`default_op_level = 4`).
use gourd_bot::Bot;
use std::time::Duration;

const PLACE: &str = include_str!("place.txt");

fn main() {
    let addr = std::env::args().nth(1).expect("the address of the server").parse().expect("an address such as 127.0.0.1:25565");
    let mut b = Bot::join(addr, "Walker").expect("could not join");
    b.command("gamemode creative");
    b.command("tp @s 8 201 24");
    b.idle(3000).unwrap();
    for line in PLACE.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        b.command(line);
        b.idle(60).unwrap();
    }
    b.command("tp @s 8 201 24");
    b.idle(1000).unwrap();
    println!("ready");
    let mut angle = 0f64;
    loop {
        angle += 0.1;
        b.move_to([8. + 2. * angle.cos(), 201., 27. + 2. * angle.sin()], true);
        if b.idle(100).is_err() {
            return;
        }
        let _ = Duration::ZERO;
    }
}
