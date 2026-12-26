//! The physical diagram's rules: what a new diagram starts with, firewalls standing on their own,
//! arrows that start with the right protocol, and how elements are checked. How zones behave in
//! their networks is in `zones`.

use std::collections::HashMap;

use hiero_core::count::InstanceCount;
use hiero_core::engine::{
    Created, DiagramType, Dir, El, Engine, LabelPart, Laid, MovableLabel, Placement, ResizeLimits,
    validate_label, validate_length,
};
use hiero_core::figures::figure_rect;
use hiero_core::file_check::{Field, FieldRule, LABEL_POSITION_FIELD};
use hiero_core::geometry::{GRID, Point, Rect, Size};
use hiero_core::layout::{
    CONTAINER_HEADER, ContainerRect, fit_container, snap_to_grid_by, stacked_placement,
};
use hiero_core::look::figure_name_bottom;
use hiero_core::model::{DiagramTypeId, Element, ElementId, KindInfo};
use hiero_core::text::MeasureText;

use crate::model::{
    DATABASE_PROTOCOL, DEFAULT_NETWORK_ZONES, GENERIC_DATABASE, MAX_INSTANCE_COUNT, PALETTE,
    PORT_MAX, PROTOCOL_MAX, Physical, PhysicalArrow, PhysicalColors, PhysicalKind, PhysicalProps,
    ZONE_SIZE,
};
use crate::zones::{
    self, fill_with_stack, keep_inside, span_across, stack_template, starting_stack,
};

type PEngine = Engine<Physical>;
type PLaid = Laid<Physical>;

/// Where the starting zones and network go: two grid steps in from the top-left corner.
const MARGIN: f64 = GRID * 2.0;

fn info(kind: PhysicalKind) -> &'static KindInfo<PhysicalKind> {
    Physical::info(kind)
}

/// The figure an element is drawn as: its kind's, or for a server, the one for what it is.
pub fn figure_of(element: &El<Physical>) -> Option<hiero_core::figures::PhysicalFigure> {
    if element.kind.has_server_type()
        && let Some(server) = element.props.server_type
    {
        return Some(server.figure());
    }
    element.kind.figure()
}

/// How many of an element run, when its kind counts them and it's more than one.
pub fn instance_count_of(element: &El<Physical>) -> Option<InstanceCount> {
    element.kind.instances()?;
    element.props.instance_count.filter(|c| !c.is_one())
}

/// Which database an element is, when it's a database with a type set.
pub fn database_of(element: &El<Physical>) -> Option<crate::model::DatabaseInfo> {
    element
        .kind
        .has_database_type()
        .then_some(element.props.database_type)
        .flatten()
        .map(crate::model::DatabaseType::info)
}

/// Moves the arrows to a database that use port `old`, its old type's, to `new`. Arrows given
/// another port keep it.
fn follow_database_port(eng: &mut PEngine, id: &ElementId, old: &str, new: &str) {
    let mut moved = 0;
    let connections = eng
        .connections()
        .iter()
        .cloned()
        .map(|mut c| {
            if c.target_id == *id && c.props.port == old {
                c.props.port = new.to_owned();
                moved += 1;
            }
            c
        })
        .collect();
    if moved == 0 {
        return;
    }
    eng.set_connections(connections);
    let said = if moved == 1 {
        format!("Its arrow now uses port {new}.")
    } else {
        format!("Its {moved} arrows now use port {new}.")
    };
    eng.announcement = if eng.announcement.is_empty() {
        said
    } else {
        format!("{} {said}", eng.announcement)
    };
}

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

impl DiagramType for Physical {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Physical;
    type Kind = PhysicalKind;
    type Props = PhysicalProps;
    type Arrow = PhysicalArrow;
    type Colors = PhysicalColors;

    const ARROW_FIELDS: &'static [Field] = &[
        Field::new(
            "protocol",
            FieldRule::RequiredText {
                name: "Protocol",
                max: PROTOCOL_MAX,
                blank: "Enter a protocol.",
            },
        ),
        Field::new(
            "port",
            FieldRule::RequiredText {
                name: "Port",
                max: PORT_MAX,
                blank: "Enter a port.",
            },
        ),
        LABEL_POSITION_FIELD
            .noted("how far along the line its protocol and port are, from its start to its end")
            .unset("the middle, moved off any firewall in the way"),
    ];

    fn file_fields(kind: PhysicalKind) -> &'static [Field] {
        const INSTANCES: Field = Field::new(
            "instanceCount",
            FieldRule::CountOrRange {
                max: MAX_INSTANCE_COUNT,
            },
        )
        .noted("how many there are, or a database's nodes");
        match kind {
            PhysicalKind::Database => {
                const {
                    &[
                        Field::new(
                            "databaseType",
                            FieldRule::OneOf {
                                values: &[
                                    "postgresql",
                                    "mysql",
                                    "oracle",
                                    "mongodb",
                                    "mssql",
                                    "cassandra",
                                ],
                                default: None,
                            },
                        ),
                        INSTANCES,
                    ]
                }
            }
            PhysicalKind::Server => {
                const {
                    &[
                        Field::new(
                            "serverType",
                            FieldRule::OneOf {
                                values: &["virtual-machine", "container"],
                                default: Some("physical"),
                            },
                        ),
                        INSTANCES,
                    ]
                }
            }
            PhysicalKind::Zone => {
                const {
                    &[
                        Field::new(
                            "zoneColor",
                            FieldRule::OneOf {
                                values: &["red", "yellow", "green"],
                                default: Some("blue"),
                            },
                        ),
                        Field::new("firewall", FieldRule::True).noted("each arrow from outside the zone shows a firewall where it crosses the zone's edge").unset("none"),
                    ]
                }
            }
            _ => &[],
        }
    }

    const ELEMENT_CHECKED_KEYS: &'static [&'static str] = &["perspectives"];

    /// Any element can have perspectives, each with a name of its own.
    fn check_file_element(
        _kind: PhysicalKind,
        element: &serde_json::Map<String, serde_json::Value>,
        at: &str,
    ) -> Result<(), String> {
        hiero_core::perspectives::check_perspectives(
            &hiero_core::file_check::Fields::new(at, element),
            true,
        )
    }

    fn palette() -> &'static [KindInfo<PhysicalKind>] {
        &PALETTE
    }

    /// The End User zone across the top, and under it an Intranet network divided into
    /// Perimeter, Business, and Restricted zones.
    fn starting_elements(eng: &mut PEngine) -> Vec<El<Physical>> {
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

    /// Zones fill their network. An element in a container that can't hold its kind, such as
    /// a firewall saved in a network, is shown on its own.
    fn arrange(eng: &PEngine, elements: Vec<El<Physical>>) -> Vec<El<Physical>> {
        let kinds: HashMap<ElementId, PhysicalKind> =
            elements.iter().map(|e| (e.id.clone(), e.kind)).collect();
        let held: Vec<El<Physical>> = elements
            .into_iter()
            .map(|e| {
                let can_hold = e
                    .parent_id
                    .as_ref()
                    .and_then(|p| kinds.get(p))
                    .is_none_or(|parent| info(*parent).can_contain.contains(&e.kind));
                if can_hold { e } else { e.with_parent(None) }
            })
            .collect();
        let holders: Vec<ElementId> = held
            .iter()
            .filter(|e| e.kind.holds_stack())
            .map(|e| e.id.clone())
            .collect();
        holders.iter().fold(held, |elements, holder| {
            fill_with_stack(elements, holder, eng.measure())
        })
    }

    /// Resizing a network resizes its zones too, in proportion. Resizing a zone in a network
    /// resizes the network to match.
    fn resized(
        eng: &PEngine,
        elements: Vec<El<Physical>>,
        id: &ElementId,
        rect: Rect,
    ) -> Vec<El<Physical>> {
        zones::resized(eng, elements, id, rect)
    }

    /// A network can't shrink past what its zones need, nor past anything else it holds. A
    /// zone can shrink down to room for what it holds, all together, which moves along to fit.
    fn resize_limits(eng: &PEngine, element: &PLaid) -> ResizeLimits {
        zones::resize_limits(eng, element)
    }

    /// A figure counts down to the end of its name, on the grid, rather than its whole area,
    /// unless it was given a height of its own.
    fn fit_height(element: &El<Self>, rect: Rect, measure: &dyn MeasureText) -> Option<f64> {
        let figure = figure_of(element)?;
        if element.height.is_some() {
            return None;
        }
        let bottom = figure_name_bottom(rect, &element.label, figure, measure);
        Some(((bottom - rect.y) / 10.0).ceil() * 10.0)
    }

    /// A zone on its own has its name at its top, so no footer.
    fn footer_height(
        element: &El<Self>,
        info: &'static KindInfo<PhysicalKind>,
        _width: f64,
        _measure: &dyn MeasureText,
    ) -> f64 {
        if element.kind.stacks() && element.parent_id.is_none() {
            0.0
        } else {
            info.footer()
        }
    }

    /// A zone in a network stays in it, across its width, moving only up and down. Anything
    /// else moved in a zone stays within the room the zone has.
    fn constrain_move(eng: &PEngine, element: &PLaid, placement: Placement) -> Placement {
        zones::constrain_move(eng, element, placement)
    }

    /// A zone dragged within its network takes the place in its stack where its middle lands.
    fn commit_move(
        eng: &mut PEngine,
        id: &ElementId,
        placement: Placement,
        with: Option<El<Physical>>,
    ) {
        zones::commit_move(eng, id, placement, with);
    }

    /// Up and down swap a zone in a network with its neighbour; left and right leave it. An
    /// element at a zone's edge steps across it. Groups move as usual.
    fn element_key(eng: &mut PEngine, id: &ElementId, dir: Dir, _shift: bool) -> bool {
        zones::element_key(eng, id, dir)
    }

    /// Removing the last zone in a network removes the network too.
    fn remove(eng: &mut PEngine, id: &ElementId) {
        zones::remove(eng, id);
    }

    /// A figure dropped in a zone sits within the room the zone has.
    fn drop_position(
        eng: &PEngine,
        kind: &'static KindInfo<PhysicalKind>,
        position: Point,
        parent: &PLaid,
    ) -> Point {
        let full = Self::new_size_of(eng, kind);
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
            Self::fit_height(&probe, Rect::from_parts(position, full), eng.measure())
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

    /// A zone goes under the others in its container, across its width. A network starts with
    /// copies of the first network's zones, or the usual ones, and widens anything stacked
    /// above it, such as the End User zone, to span it too.
    fn created(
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
        let size = Self::new_size_of(eng, kind);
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

    /// A network takes the size of the network it copies, or is grown to hold its zones.
    fn new_size_of(eng: &PEngine, kind: &'static KindInfo<PhysicalKind>) -> Size {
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

    /// A network goes to the right of the last one, level with the first; the first one goes
    /// under anything stacked across the top, such as the End User zone.
    fn preferred_position(eng: &PEngine, kind: &'static KindInfo<PhysicalKind>) -> Option<Point> {
        zones::preferred_position(eng, kind)
    }

    /// Which database it is, how many run, and its arrows.
    fn extra_details(eng: &PEngine, element: &PLaid) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(database) = database_of(&element.el) {
            parts.push(database.label.to_owned());
        }
        if let (Some(count), Some((_, noun))) =
            (instance_count_of(&element.el), element.el.kind.instances())
        {
            parts.push(count.describe(noun));
        }
        for c in eng.connections() {
            let tag = c.props.tag();
            let over = if tag.is_empty() {
                String::new()
            } else {
                format!(" over {tag}")
            };
            if c.source_id == *element.id() {
                parts.push(format!(
                    "arrow to {}{over}",
                    eng.label_of(&c.target_id).unwrap_or_default()
                ));
            } else if c.target_id == *element.id() {
                parts.push(format!(
                    "arrow from {}{over}",
                    eng.label_of(&c.source_id).unwrap_or_default()
                ));
            }
        }
        parts
    }

    hiero_core::arrow_route_methods!(PhysicalArrow);

    hiero_core::arrow_label_position_methods!(PhysicalArrow);

    const HAS_PERSPECTIVES: bool = true;

    fn element_perspectives(props: &PhysicalProps) -> &[hiero_core::perspectives::Perspective] {
        &props.perspectives
    }

    fn fades_without_perspective(kind: PhysicalKind) -> bool {
        !matches!(kind, PhysicalKind::Network | PhysicalKind::Zone)
    }

    /// Its protocol and port.
    fn movable_labels(_arrow: &PhysicalArrow) -> Vec<MovableLabel> {
        vec![MovableLabel {
            part: LabelPart::Label,
            name: "Tag position",
            noun: "tag",
            default: Some(50),
        }]
    }

    /// TCP on its database's port for a database, the kind's own for storage, or HTTPS 443.
    fn new_arrow(eng: &PEngine, _source: &ElementId, target: &ElementId) -> PhysicalArrow {
        let Some(target) = eng.element(target) else {
            return PhysicalArrow {
                protocol: crate::model::DEFAULT_PROTOCOL.into(),
                port: crate::model::DEFAULT_PORT.into(),
                ..PhysicalArrow::default()
            };
        };
        if target.kind.has_database_type() {
            let database = database_of(target).unwrap_or(GENERIC_DATABASE);
            return PhysicalArrow {
                protocol: DATABASE_PROTOCOL.into(),
                port: database.port.into(),
                ..PhysicalArrow::default()
            };
        }
        let (protocol, port) = target.kind.arrow_defaults();
        PhysicalArrow {
            protocol: protocol.into(),
            port: port.into(),
            ..PhysicalArrow::default()
        }
    }

    fn arrow_added(eng: &PEngine, connection: &hiero_core::engine::Conn<Physical>) -> String {
        format!(
            "{} added, over {}:{}.",
            eng.arrow_name(&connection.source_id, &connection.target_id),
            connection.props.protocol,
            connection.props.port
        )
    }

    /// An arrow meets a figure, not its whole area, so it ends close to the figure.
    fn arrow_rect(_eng: &PEngine, element: &PLaid) -> Rect {
        figure_of(&element.el).map_or(element.rect, |f| figure_rect(element.rect, f))
    }

    /// Clears settings the element's kind doesn't have. A database that changes type moves the
    /// arrows to it that use its old type's port to the new type's.
    fn apply_element(
        eng: &mut PEngine,
        id: &ElementId,
        mut with: El<Physical>,
        parent_id: Option<ElementId>,
    ) {
        let old_port = eng
            .element(id)
            .filter(|e| e.kind.has_database_type())
            .map(|e| database_of(e).unwrap_or(GENERIC_DATABASE).port);
        let kind = with.kind;
        if !kind.has_server_type() {
            with.props.server_type = None;
        }
        if kind.instances().is_none() {
            with.props.instance_count = None;
        }
        if with.props.instance_count.is_some_and(InstanceCount::is_one) {
            with.props.instance_count = None;
        }
        if !kind.has_database_type() {
            with.props.database_type = None;
        }
        if !kind.has_zone_color() {
            with.props.zone_color = None;
        }
        if !kind.has_firewall() {
            with.props.firewall = false;
        }
        with.description = None;
        let new_port = kind
            .has_database_type()
            .then(|| database_of(&with).unwrap_or(GENERIC_DATABASE).port);
        eng.apply_changes(id, with, parent_id);
        if let (Some(old), Some(new)) = (old_port, new_port)
            && old != new
        {
            follow_database_port(eng, id, old, new);
        }
    }

    fn validate_element(element: &El<Physical>) -> Result<(), String> {
        validate_label(&element.label)?;
        match element.props.instance_count {
            Some(count) if !count.is_within(MAX_INSTANCE_COUNT) => {
                Err(InstanceCount::hint(MAX_INSTANCE_COUNT))
            }
            _ => Ok(()),
        }
    }

    fn validate_arrow(arrow: &PhysicalArrow) -> Result<(), String> {
        if arrow.protocol.trim().is_empty() {
            return Err("Enter a protocol.".into());
        }
        if arrow.port.trim().is_empty() {
            return Err("Enter a port.".into());
        }
        validate_length("Protocol", &arrow.protocol, PROTOCOL_MAX)?;
        validate_length("Port", &arrow.port, PORT_MAX)
    }
}

#[cfg(test)]
mod tests;
