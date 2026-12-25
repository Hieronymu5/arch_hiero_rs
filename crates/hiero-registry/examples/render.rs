//! Draws a diagram file, and each sub diagram in it, as SVG, without the app: for checking a
//! layout by eye, or diffing one, with no window, database, or settings.
//!
//! Usage: `cargo run -p hiero-registry --example render -- <file.zip> <output folder> [name]`
//!
//! Writes `<diagram name>.svg` for each diagram whose name contains `name` (all without it).
//! `scripts/render.sh` also makes a PNG of each.

use hiero_core::stored::StoredDiagram;
use hiero_registry::{ops, read_diagram_files};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("a diagram .zip")?;
    let out = std::path::PathBuf::from(args.next().ok_or("an output folder")?);
    let only = args.next().unwrap_or_default().to_lowercase();
    std::fs::create_dir_all(&out)?;

    let read = read_diagram_files(&std::fs::read(&file)?).map_err(|e| e.0)?;
    let all: Vec<&StoredDiagram> = std::iter::once(&read.diagram)
        .chain(read.sub_diagrams.iter().map(|s| &s.diagram))
        .collect();
    let mut written = 0;
    for diagram in all
        .into_iter()
        .filter(|d| d.meta.name.to_lowercase().contains(&only))
    {
        let svg = ops(diagram.meta.diagram_type).to_svg(diagram, None)?;
        let path = out.join(format!("{}.svg", file_name(&diagram.meta.name)));
        std::fs::write(&path, svg)?;
        println!("{}", path.display());
        written += 1;
    }
    if written == 0 {
        return Err(format!("no diagram's name contains “{only}”").into());
    }
    Ok(())
}

/// `name` with the characters a file name can't hold replaced.
fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '\0') {
                '-'
            } else {
                c
            }
        })
        .collect()
}
