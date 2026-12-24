//! The screen's bundle is built by `make ui` before the executable, because the
//! executable carries it. Say so when it is missing instead of failing on a path.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=ui/dist/room.js");
    if !std::path::Path::new("ui/dist/room.js").exists() {
        panic!("extensions/room/ui/dist/room.js is missing: run `make ui` (or `make build`) first");
    }
}
