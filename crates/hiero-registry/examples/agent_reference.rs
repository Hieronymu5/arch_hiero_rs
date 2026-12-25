//! Writes each diagram type's reference for agents into the `arch-hiero-app` skill: see
//! `hiero_registry::reference`.
//!
//! Usage: `cargo run -p hiero-registry --example agent_reference`

use hiero_registry::reference::{REFERENCE_DIR, agent_references};

fn main() -> std::io::Result<()> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(REFERENCE_DIR);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in agent_references() {
        std::fs::write(dir.join(&name), text)?;
        println!("{REFERENCE_DIR}/{name}");
    }
    Ok(())
}
