//! Each sample diagram, but Arch Hiero's module and entity views, drawn as SVG and exported to draw.io matches the copy kept in
//! `tests/golden/`, so a change to
//! layout, routing, or drawing shows up as a failing test and a diff, not only on screen.
//!
//! After a change that's meant to move things, look at the new drawings
//! (`scripts/render.sh` draws any diagram file), then update the copies:
//!
//! ```sh
//! UPDATE_GOLDEN=1 cargo test -p hiero-registry --test golden
//! ```
//!
//! Each sample's draw.io file is kept too, as `<name>.drawio`. On a mismatch, the new file is
//! written beside the old as `<name>.new.svg` or `<name>.new.drawio` (ignored by git), and the
//! failure lists what moved: each element whose place or size changed (kept in
//! `<name>.layout.txt`), and what was added or removed, so the files need opening only when
//! that looks wrong.

use std::path::{Path, PathBuf};

use hiero_core::stored::StoredDiagram;
use hiero_registry::ops;

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// `text` with each embedded image (a data URI, such as a tech stack icon) replaced by its
/// length, keeping the copies small and their diffs readable. A URI ends at a quote, and in a
/// draw.io style, where it follows `image=`, at the `;` after it.
fn without_images(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("data:image/") {
        let in_style = rest[..at].ends_with("image=");
        out.push_str(&rest[..at]);
        let uri = &rest[at..];
        let end = uri
            .find(|c| c == '"' || (in_style && c == ';'))
            .unwrap_or(uri.len());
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

/// Compares `text` with the saved copy at `path`, or rewrites it when `update`. On a mismatch
/// writes the new text beside it as `<name>.new.<ext>` and returns that path.
fn compare(path: &Path, text: &str, update: bool) -> Option<PathBuf> {
    let ext = path.extension().unwrap().to_str().unwrap();
    let new = path.with_extension(format!("new.{ext}"));
    if update || std::fs::read_to_string(path).ok().as_deref() == Some(text) {
        if update {
            std::fs::write(path, text).unwrap();
        }
        let _ = std::fs::remove_file(&new);
        None
    } else {
        std::fs::write(&new, text).unwrap();
        Some(new)
    }
}

#[test]
fn the_samples_draw_as_they_did() {
    let dir = golden_dir();
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    std::fs::create_dir_all(&dir).unwrap();
    let mut changed = Vec::new();
    let mut seen = Vec::new();
    // But the module and entity views under Arch Hiero's application views: conceptual
    // diagrams drawn as the others are, which would only make each change's diff longer.
    let is_kept = |d: &StoredDiagram| {
        !d.meta.name.ends_with("— Module View") && !d.meta.name.ends_with("— Entity View")
    };
    for diagram in hiero_store::seed_diagrams().into_iter().filter(is_kept) {
        let ops = ops(diagram.meta.diagram_type);
        let failed = |e| panic!("{}: {e:?}", diagram.meta.name);
        let svg = without_images(&ops.to_svg(&diagram, None).unwrap_or_else(failed));
        let drawio = without_images(&ops.to_drawio(&diagram, None).unwrap_or_else(failed));
        let name = file_name(&diagram.meta.name);
        assert!(!seen.contains(&name), "two samples are named {name}");
        seen.push(name.clone());
        let layout_path = dir.join(format!("{name}.layout.txt"));
        let layout = layout_text(&diagram);
        let old_layout = std::fs::read_to_string(&layout_path).unwrap_or_default();
        if update {
            std::fs::write(&layout_path, &layout).unwrap();
        }
        let news: Vec<PathBuf> = [("svg", &svg), ("drawio", &drawio)]
            .into_iter()
            .filter_map(|(ext, text)| compare(&dir.join(format!("{name}.{ext}")), text, update))
            .collect();
        if news.is_empty() {
            continue;
        }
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
        let files: Vec<String> = news.iter().map(|p| p.display().to_string()).collect();
        changed.push(format!("{}\n{what}", files.join("\n")));
    }
    assert!(
        changed.is_empty(),
        "these samples draw or export differently: compare each with the file beside it, and \
         if the change is meant, run UPDATE_GOLDEN=1 cargo test -p hiero-registry --test golden:\n{}",
        changed.join("\n")
    );
}
