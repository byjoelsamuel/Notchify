// Modules land one at a time as the app is built; until the UI consumes them the
// re-exports read as unused.
#![allow(dead_code, unused_imports)]

mod anim;
mod lyrics;

fn main() {
    println!("notchify {}", env!("CARGO_PKG_VERSION"));
}
