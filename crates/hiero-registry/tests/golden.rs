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
//! git), and the failure lists what moved: each element whose place or size changed (kept in
//! `<name>.layout.txt`), and what was added or removed, so the drawings need opening only when
//! that looks wrong.

use std::path::{Path, PathBuf};

use hiero_core::stored::StoredDiagram;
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

/// Each element's place and size, a line each: its id, then `x y width height`, then its label.
fn layout_text(diagram: &StoredDiagram) -> String {
    let label = |id: &hiero_core::model::ElementId| {
        diagram
            .content
            .elements
            .iter()
            .find(|e| &e.id == id)
            .map_or("", |e| e.label.as_str())
            .replace('\n', " ")
    };
    ops(diagram.meta.diagram_type)
        .layout(diagram)
        .unwrap_or_default()
        .iter()
        .map(|(id, r)| {
            format!(
                "{}\t{} {} {} {}\t{}\n",
                id.0,
                r.x,
                r.y,
                r.width,
                r.height,
                label(id)
            )
        })
        .collect()
}

/// What changed between two `layout_text`s, a line each, such as "Orders DB: x +20, width -40".
fn moves(old: &str, new: &str) -> Vec<String> {
    let parse = |text: &str| -> Vec<(String, [f64; 4], String)> {
        text.lines()
            .filter_map(|l| {
                let mut parts = l.splitn(3, '\t');
                let id = parts.next()?.to_owned();
                let nums: Vec<f64> = parts
                    .next()?
                    .split(' ')
                    .filter_map(|n| n.parse().ok())
                    .collect();
                let label = parts.next().unwrap_or_default().to_owned();
                Some((id, nums.try_into().ok()?, label))
            })
            .collect()
    };
    let (old, new) = (parse(old), parse(new));
    let mut out = Vec::new();
    for (id, b, label) in &new {
        match old.iter().find(|(o, ..)| o == id) {
            None => out.push(format!("{label}: added")),
            Some((_, a, _)) => {
                let changes: Vec<String> = ["x", "y", "width", "height"]
                    .iter()
                    .zip(a.iter().zip(b))
                    .filter(|(_, (a, b))| (*a - *b).abs() > 0.01)
                    .map(|(name, (a, b))| format!("{name} {:+}", b - a))
                    .collect();
                if !changes.is_empty() {
                    out.push(format!("{label}: {}", changes.join(", ")));
                }
            }
        }
    }
    for (id, _, label) in &old {
        if !new.iter().any(|(n, ..)| n == id) {
            out.push(format!("{label}: removed"));
        }
    }
    out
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
        let layout_path = dir.join(format!("{name}.layout.txt"));
        let layout = layout_text(&diagram);
        if update {
            std::fs::write(&path, &svg).unwrap();
            std::fs::write(&layout_path, &layout).unwrap();
            let _ = std::fs::remove_file(&new);
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(svg.as_str()) {
            std::fs::write(&new, &svg).unwrap();
            let old_layout = std::fs::read_to_string(&layout_path).unwrap_or_default();
            let moved = moves(&old_layout, &layout);
            let what = if moved.is_empty() {
                "  no element moved: arrows, text, or style changed".to_owned()
            } else {
                moved
                    .iter()
                    .map(|m| format!("  {m}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            changed.push(format!("{}\n{what}", new.display()));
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
