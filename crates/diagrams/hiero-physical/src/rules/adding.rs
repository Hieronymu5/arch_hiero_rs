//! What a new diagram starts with, and where and how big what's added to it is.

use hiero_core::engine::DiagramType;
use hiero_core::engine::{Created, El, Placement};
use hiero_core::geometry::{GRID, Point, Rect, Size};
use hiero_core::layout::{
    CONTAINER_HEADER, ContainerRect, fit_container, snap_to_grid_by, stacked_placement,
};
use hiero_core::model::{Element, ElementId, KindInfo};

use super::{PEngine, PLaid, info};
use crate::icons::Icon;
use crate::model::{DEFAULT_NETWORK_ZONES, Physical, PhysicalKind, PhysicalProps, ZONE_SIZE};
use crate::zones::{keep_inside, span_across, stack_template, starting_stack};

/// Where the starting zones and network go: two grid steps in from the top-left corner.
const MARGIN: f64 = GRID * 2.0;

/// A position, with the size too when it isn't the kind's default.
fn stored_rect(element: &mut El<Physical>, rect: Rect, default: Size) {
    element.x = rect.x;
    element.y = rect.y;
    element.width = (rect.width != default.width).then_some(rect.width);
    element.height = (rect.height != default.height).then_some(rect.height);
}

fn new_element(
    eng: &mut PEngine,
    kind: PhysicalKind,
    label: &str,
    parent: Option<ElementId>,
) -> El<Physical> {
    Element {
        id: ElementId(eng.new_id()),
        kind,
        label: label.to_owned(),
        description: None,
        parent_id: parent,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: PhysicalProps::default(),
        width: None,
        height: None,
        x: 0.0,
        y: 0.0,
    }
}

/// The End User zone across the top, and under it an Intranet network divided into
/// Perimeter, Business, and Restricted zones.
pub(super) fn starting_elements(eng: &mut PEngine) -> Vec<El<Physical>> {
    let mut end_user = new_element(eng, PhysicalKind::Zone, "End User", None);
    end_user.x = MARGIN;
    end_user.y = MARGIN;
    let mut network = new_element(eng, PhysicalKind::Network, "Intranet", None);
    network.x = MARGIN;
    network.y = end_user.y + ZONE_SIZE.height + MARGIN;
    let mut elements = vec![end_user, network.clone()];
    for (index, label) in DEFAULT_NETWORK_ZONES.iter().enumerate() {
        let mut zone = new_element(eng, PhysicalKind::Zone, label, Some(network.id.clone()));
        zone.x = network.x;
        zone.y = network.y + CONTAINER_HEADER + index as f64 * ZONE_SIZE.height;
        elements.push(zone);
    }
    elements
}

/// A zone goes under the others in its container, across its width. A network starts with
/// copies of the first network's zones, or the usual ones, and widens anything stacked
/// above it, such as the End User zone, to span it too.
pub(super) fn created(
    eng: &mut PEngine,
    kind: &'static KindInfo<PhysicalKind>,
    placement: Placement,
) -> Created<Physical> {
    let default_size = kind.size();
    let parent = placement
        .parent_id
        .as_ref()
        .and_then(|p| eng.laid(p))
        .cloned();
    let template = stack_template(eng, kind.kind);
    let size = Physical::new_size_of(eng, kind);
    let rect = match &parent {
        Some(parent) if kind.kind.stacks() => stacked_placement(
            &parent.container_rect(),
            &eng.layout()
                .iter()
                .filter(|e| e.el.parent_id.as_ref() == Some(parent.id()) && e.el.kind.stacks())
                .map(|e| e.rect)
                .collect::<Vec<_>>(),
            default_size.height,
        ),
        _ => Rect::from_parts(
            snap_to_grid_by(placement.position, hiero_core::geometry::MOVE_STEP),
            size,
        ),
    };
    let mut element = new_element(eng, kind.kind, kind.label, placement.parent_id.clone());
    let stored = if template.is_some() {
        rect
    } else {
        rect.with_size(default_size)
    };
    stored_rect(&mut element, stored, default_size);
    let stacked: Vec<El<Physical>> = starting_stack(eng, kind.kind, rect)
        .into_iter()
        .map(|(child_kind, label, child_rect)| {
            let mut child = new_element(eng, child_kind, &label, Some(element.id.clone()));
            stored_rect(&mut child, child_rect, info(child_kind).size());
            child
        })
        .collect();
    let existing = (!stacked.is_empty()).then(|| span_across(eng, rect));
    let mut added = vec![element];
    added.extend(stacked);
    Created { added, existing }
}

/// Adds `icon` as an element with its name: a zone for an AWS group, an overlay when it's
/// outside a network, or else an icon. It goes
/// where it was dropped, `at`, or else at a free spot.
pub fn add_icon(eng: &mut PEngine, icon: &Icon, at: Option<Point>) {
    let kind = info(PhysicalKind::for_icon(icon));
    match at {
        Some(point) => eng.palette_drop_entry(kind, point),
        None => eng.add_entry_at_free_position(kind),
    }
    let Some(id) = eng.selected_id().cloned() else {
        return;
    };
    let elements = eng
        .elements()
        .iter()
        .cloned()
        .map(|mut e| {
            if e.id == id {
                icon.label.clone_into(&mut e.label);
                e.props.icon_id = Some(icon.id.to_owned());
                // An AWS group, such as a VPC, goes round what's there, unless it's in a network.
                e.props.overlay = e.kind.has_overlay() && e.parent_id.is_none();
            }
            e
        })
        .collect();
    eng.set_elements(elements);
    if let Some(added) = eng.element(&id).cloned() {
        eng.announcement = format!("{} added.", Physical::describe(eng, &added));
    }
}

/// A network takes the size of the network it copies, or is grown to hold its zones.
pub(super) fn new_size_of(eng: &PEngine, kind: &'static KindInfo<PhysicalKind>) -> Size {
    if let Some(template) = stack_template(eng, kind.kind) {
        return template.rect.size();
    }
    let area = Rect::from_parts(Point::default(), kind.size());
    let children: Vec<Rect> = starting_stack(eng, kind.kind, area)
        .into_iter()
        .map(|(_, _, r)| r)
        .collect();
    fit_container(
        &ContainerRect {
            rect: area,
            header: kind.header(),
            padding: kind.padding(),
            footer: kind.footer(),
        },
        &children,
    )
}

/// A figure dropped in a zone sits within the room the zone has.
pub(super) fn drop_position(
    eng: &PEngine,
    kind: &'static KindInfo<PhysicalKind>,
    position: Point,
    parent: &PLaid,
) -> Point {
    let full = Physical::new_size_of(eng, kind);
    // A figure dropped in a zone too short for its whole area fits by what's drawn of it.
    let room = parent.rect.height - parent.header - parent.padding - parent.footer;
    let size = if room < full.height {
        let probe = Element {
            id: ElementId(String::new()),
            kind: kind.kind,
            label: kind.label.to_owned(),
            description: None,
            parent_id: None,
            sub_diagram_id: None,
            tags: Vec::new(),
            props: PhysicalProps::default(),
            width: None,
            height: None,
            x: position.x,
            y: position.y,
        };
        Physical::fit_height(&probe, Rect::from_parts(position, full), eng.measure())
            .map_or(full, |h| Size::new(full.width, full.height.min(h)))
    } else {
        full
    };
    keep_inside(
        snap_to_grid_by(
            keep_inside(position, size, parent),
            hiero_core::geometry::MOVE_STEP,
        ),
        size,
        parent,
    )
}
