//! Each sample diagram drawn as SVG matches the copy kept in `tests/golden/`, so a change to
//! layout, routing, or drawing shows up as a failing test and a diff, not only on screen.
//!
//! After a change that's meant to move things, look at the new drawings
//! (`scripts/render.sh` draws any diagram file), then update the copies:
//!
//! ```sh
//! UPDATE_GOLDEN=1 cargo test -p hiero-registry --test golden
//! ```
//!
//! On a mismatch, the new drawing is written beside the old as `<name>.new.svg` (ignored by
//! git), so `diff` or a browser shows what moved.

use std::path::{Path, PathBuf};

use hiero_registry::ops;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// `svg` with each embedded image (a data URI, such as a tech stack icon) replaced by its
/// length, keeping the copies small and their diffs readable.
fn without_images(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find("\"data:") {
        out.push_str(&rest[..=at]);
        let uri = &rest[at + 1..];
        let end = uri.find('"').unwrap_or(uri.len());
        out.push_str(&format!("data:… {end} bytes"));
        rest = &uri[end..];
    }
    out.push_str(rest);
    // One element a line, so a diff names what changed.
    out.replace("><", ">\n<")
}

fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

#[test]
fn the_samples_draw_as_they_did() {
    let dir = golden_dir();
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    std::fs::create_dir_all(&dir).unwrap();
    let mut changed = Vec::new();
    let mut seen = Vec::new();
    for diagram in hiero_store::seed_diagrams() {
        let svg = ops(diagram.meta.diagram_type)
            .to_svg(&diagram, None)
            .unwrap_or_else(|e| panic!("{}: {e:?}", diagram.meta.name));
        let svg = without_images(&svg);
        let name = file_name(&diagram.meta.name);
        assert!(!seen.contains(&name), "two samples are named {name}");
        seen.push(name.clone());
        let path = dir.join(format!("{name}.svg"));
        let new = dir.join(format!("{name}.new.svg"));
        if update {
            std::fs::write(&path, &svg).unwrap();
            let _ = std::fs::remove_file(&new);
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(svg.as_str()) {
            std::fs::write(&new, &svg).unwrap();
            changed.push(new.display().to_string());
        } else {
            let _ = std::fs::remove_file(&new);
        }
    }
    assert!(
        changed.is_empty(),
        "these samples draw differently: compare each with the .svg beside it, and if the \
         change is meant, run UPDATE_GOLDEN=1 cargo test -p hiero-registry --test golden:\n{}",
        changed.join("\n")
    );
}
