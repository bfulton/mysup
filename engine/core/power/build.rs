//! Finds supdb's checkout, for the file layer of its tests, which is no part
//! of the library.

use std::path::Path;
use std::process::Command;

fn main() {
    let out = Command::new(std::env::var("CARGO").unwrap())
        .args(["metadata", "--format-version", "1", "--offline", "--locked"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    // The one path in it that ends so.
    let end = "/Cargo.toml\"";
    let manifest = text
        .match_indices(end)
        .map(|(at, _)| &text[text[..at].rfind('"').unwrap() + 1..at])
        .find(|dir| Path::new(dir).join("tests/cutfs/mod.rs").exists())
        .expect("supdb's checkout");
    let module = format!("#[path = \"{manifest}/tests/cutfs/mod.rs\"]\nmod cutfs;\n");
    let to = std::env::var("OUT_DIR").unwrap();
    std::fs::write(Path::new(&to).join("cutfs.rs"), module).unwrap();
    println!("cargo::rerun-if-changed=Cargo.lock");
    // The core has small sizes then, as in its own tests.
    println!("cargo::rustc-cfg=power");
}
