//! SVG files dropped on the canvas: each an icon of an element, a network, or a zone.

use hiero_core::engine::{DiagramType, Engine, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::icon::{is_svg_name, label_of, svg_icon};
use hiero_core::model::ElementId;

use crate::model::{Physical, PhysicalKind};
use crate::rules::info;
use crate::scene::selection_box;

/// The area in a network's or zone's top-left corner where a dropped icon becomes its own: what
/// its icon takes up there, and a little round it.
const CORNER_WIDTH: f64 = 48.0;
const CORNER_HEIGHT: f64 = 44.0;
/// How far apart the icons are when several files are dropped together.
const SPACING: f64 = 140.0;

/// What an icon dropped at `at` is for: the topmost icon element there, or else the topmost
/// network or zone with its corner there. None means an element of its own.
fn target(eng: &Engine<Physical>, at: Point) -> Option<ElementId> {
    let topmost = |takes: &dyn Fn(&Laid<Physical>) -> bool| {
        let element = eng.layout().iter().rev().find(|e| takes(e))?;
        Some(element.id().clone())
    };
    topmost(&|e| e.el.kind == PhysicalKind::Icon && selection_box(eng, e).contains_point(at))
        .or_else(|| {
            topmost(&|e| {
                let corner = Rect::new(
                    e.rect.x,
                    e.rect.y,
                    e.rect.width.min(CORNER_WIDTH),
                    e.rect.height.min(CORNER_HEIGHT),
                );
                e.is_region && e.el.kind.has_icon() && corner.contains_point(at)
            })
        })
}

/// Gives the icon in the SVG file dropped at `at` to what's there (see `target`), or adds it as
/// an element named after its file, as each of several files is. Returns why a file couldn't be
/// an icon, if one couldn't.
pub fn drop_svgs(
    eng: &mut Engine<Physical>,
    files: &[(String, Vec<u8>)],
    at: Point,
) -> Option<String> {
    let svgs: Vec<_> = files.iter().filter(|(name, _)| is_svg_name(name)).collect();
    if svgs.is_empty() {
        return Some("Only SVG files can be dropped as icons.".into());
    }
    let given_to = target(eng, at).filter(|_| svgs.len() == 1);
    let mut problem = None;
    for (i, (name, bytes)) in svgs.into_iter().enumerate() {
        let icon = match svg_icon(&String::from_utf8_lossy(bytes)) {
            Ok(icon) => icon,
            Err(message) => {
                problem = Some(message);
                continue;
            }
        };
        if let Some(id) = &given_to {
            set_icon(eng, id, icon);
            let label = eng.label_of(id).unwrap_or_default();
            eng.announcement = format!("{label} has a new icon.");
        } else {
            let point = Point::new(at.x + i as f64 * SPACING, at.y);
            add_icon(eng, &label_of(name), icon, point);
        }
    }
    problem
}

fn set_icon(eng: &mut Engine<Physical>, id: &ElementId, icon: String) {
    eng.replace(id, |mut element| {
        element.props.icon = Some(icon);
        element
    });
}

/// Adds an `icon` element called `label`, centred on `at`, and selects it.
fn add_icon(eng: &mut Engine<Physical>, label: &str, icon: String, at: Point) {
    eng.palette_drop_entry(info(PhysicalKind::Icon), at);
    let Some(id) = eng.selected_id().cloned() else {
        return;
    };
    eng.replace(&id, |mut element| {
        label.clone_into(&mut element.label);
        element.props.icon = Some(icon);
        element
    });
    if let Some(added) = eng.element(&id).cloned() {
        eng.announcement = format!("{} added.", Physical::describe(eng, &added));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PhysicalColors;

    fn svg(name: &str, fill: &str) -> (String, Vec<u8>) {
        let text = format!(r#"<svg viewBox="0 0 24 24"><rect fill="{fill}"/></svg>"#);
        (name.to_owned(), text.into_bytes())
    }

    /// A zone on its own, from 100, 100.
    fn engine() -> Engine<Physical> {
        let zone = serde_json::json!([
            { "id": "z1", "kind": "zone", "label": "Cluster",
              "x": 100, "y": 100, "width": 320, "height": 220 },
        ]);
        let elements = serde_json::from_value(zone).unwrap();
        Engine::new(elements, Vec::new(), PhysicalColors::default())
    }

    fn icon_of(eng: &Engine<Physical>, id: &str) -> Option<String> {
        eng.element(&id.into()).unwrap().props.icon.clone()
    }

    #[test]
    fn an_svg_is_a_new_icon_or_goes_to_the_icon_or_corner_its_dropped_on() {
        let mut eng = engine();
        let drop = |eng: &mut _, file, x, y| drop_svgs(eng, &[file], Point::new(x, y));
        // On the empty canvas: an element called what the file is, centred there.
        assert_eq!(
            drop(&mut eng, svg("redis-cache.svg", "red"), 560.0, 200.0),
            None
        );
        let added = eng.selected().unwrap().clone();
        assert_eq!(
            (added.el.kind, &*added.el.label),
            (PhysicalKind::Icon, "Redis cache")
        );
        assert_eq!(added.rect.center(), Point::new(560.0, 200.0));
        let first = added.el.props.icon.clone().unwrap();
        // On that icon: in its place.
        assert_eq!(drop(&mut eng, svg("kafka.svg", "lime"), 560.0, 170.0), None);
        assert_eq!(eng.elements().len(), 2);
        assert_ne!(icon_of(&eng, added.id().as_str()), Some(first));
        // In the zone's corner, its own; further in, an element in it.
        assert_eq!(drop(&mut eng, svg("k8s.svg", "blue"), 118.0, 118.0), None);
        assert!(icon_of(&eng, "z1").is_some());
        assert_eq!(eng.elements().len(), 2);
        assert_eq!(drop(&mut eng, svg("pod.svg", "blue"), 260.0, 200.0), None);
        let inside = eng.selected().unwrap();
        assert_eq!(inside.el.parent_id, Some("z1".into()));
    }

    #[test]
    fn several_files_are_each_an_element_and_only_svgs_are_taken() {
        let mut eng = engine();
        // Over the zone's corner, yet none is its icon.
        let files = [
            svg("a.svg", "red"),
            ("b.svg".into(), b"not one".to_vec()),
            ("c.png".into(), vec![1]),
            svg("d.svg", "blue"),
        ];
        let problem = drop_svgs(&mut eng, &files, Point::new(118.0, 118.0));
        assert_eq!(problem.as_deref(), Some("Drop a valid SVG file."));
        let labels: Vec<&str> = eng.elements().iter().map(|e| &*e.label).collect();
        assert_eq!(labels, ["Cluster", "A", "D"]);
        assert_eq!(icon_of(&eng, "z1"), None);
        let changes = eng.changes();
        let problem = drop_svgs(&mut eng, &files[2..3], Point::new(600.0, 600.0));
        assert!(problem.unwrap().contains("Only SVG"));
        assert_eq!(eng.changes(), changes);
    }
}
