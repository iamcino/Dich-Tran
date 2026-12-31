//! Deterministic original ceramic textures; no runtime CPU bake and no
//! external files, providers or additional dependencies.
#[allow(dead_code)]
#[path = "src/heritage_porcelain.rs"]
mod heritage_porcelain;
#[allow(dead_code)]
#[path = "src/materials.rs"]
mod materials;
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=src/heritage_porcelain.rs");
    println!("cargo:rerun-if-changed=src/materials.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    for (red, name) in [(true, "red"), (false, "blue")] {
        for (kind, source) in [
            ("face", heritage_porcelain::face(red)),
            ("wall", heritage_porcelain::wall(red)),
        ] {
            fs::write(
                out.join(format!("porcelain-{kind}-{name}.rgba")),
                heritage_porcelain::encoded_mips(source),
            )
            .expect("write deterministic display-space mip palette");
        }
    }
}
