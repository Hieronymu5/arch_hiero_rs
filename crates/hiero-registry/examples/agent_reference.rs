//! Writes each diagram type's reference for agents into the `arch-hiero-app` skill, and the
//! lists of types in the README, the skill, and the architecture notes: see
//! `hiero_registry::reference`.
//!
//! Usage: `cargo run -p hiero-registry --example agent_reference`

use hiero_registry::reference::{REFERENCE_DIR, agent_references, type_lists};

fn main() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join(REFERENCE_DIR);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in agent_references() {
        std::fs::write(dir.join(&name), text)?;
        println!("{REFERENCE_DIR}/{name}");
    }
    for (path, text) in type_lists(|path| std::fs::read_to_string(root.join(path)))? {
        std::fs::write(root.join(path), text)?;
        println!("{path}");
    }
    Ok(())
}
