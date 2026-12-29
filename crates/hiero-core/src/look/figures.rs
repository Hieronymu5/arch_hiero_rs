//! Figure shapes, bounds, badges, and sub-diagram link marks.

use crate::arrow_labels::CONNECTOR_BOX_HEIGHT;
use crate::figures::{self, FIGURE_NAME_GAP, PhysicalFigure, actor, component, figure_rect};
use crate::geometry::{Point, Rect, fmt_num, js_round, round2};
use crate::scene::{Anchor, Marker, Node, Paint};
use crate::text::{MeasureText, Weight, wrap_text};

use super::types::{FIGURE_NAME, PADDING_X, PHYSICAL_FIGURE_NAME, Shape};

/// Where the name under a physical figure ends: the figure, the gap, then the name's lines.
pub fn figure_name_bottom(
    area: Rect,
    label: &str,
    figure: PhysicalFigure,
    measure: &dyn MeasureText,
) -> f64 {
    let lines = wrap_text(
        label,
        area.width - PADDING_X * 2.0,
        PHYSICAL_FIGURE_NAME,
        measure,
    )
    .len();
    area.y
        + figure.size().height
        + FIGURE_NAME_GAP
        + lines as f64 * PHYSICAL_FIGURE_NAME.line_height
}

/// The box round a physical figure and its name as drawn, centred in its area, for its
/// selection outline: as wide as the figure or its name with some room, and down to its name's
/// end, though never wider than the area.
pub fn physical_figure_bounds(
    area: Rect,
    label: &str,
    figure: PhysicalFigure,
    measure: &dyn MeasureText,
) -> Rect {
    let lines = wrap_text(
        label,
        area.width - PADDING_X * 2.0,
        PHYSICAL_FIGURE_NAME,
        measure,
    );
    let label_width = lines
        .iter()
        .map(|l| measure.width(l, PHYSICAL_FIGURE_NAME.size, PHYSICAL_FIGURE_NAME.weight))
        .fold(0.0, f64::max);
    let size = figure.size();
    let width = area.width.min(
        56_f64
            .max(size.width + 16.0)
            .max(label_width.ceil() + PADDING_X * 2.0 + 4.0),
    );
    let height =
        size.height + FIGURE_NAME_GAP + lines.len() as f64 * PHYSICAL_FIGURE_NAME.line_height + 6.0;
    Rect::new(
        js_round(area.x + (area.width - width) / 2.0),
        area.y,
        width,
        height,
    )
}

/// How far below the top of its area an actor's figure sits: where it's centred with a name on
/// one line. It stays there when the name takes two, which go below the area.
const ACTOR_FIGURE_TOP: f64 = 5.0;

/// Where a conceptual figure, such as an actor's person, starts. A database, storage, or file
/// sits at the top of its area, so an arrow from above touches it.
pub(super) fn component_figure_top(y: f64, shape: Shape) -> f64 {
    if shape == Shape::Actor {
        y + ACTOR_FIGURE_TOP
    } else {
        y
    }
}

/// Where the name under a conceptual figure, such as an actor's, ends: the figure, the gap,
/// then the name's lines. A long name ends below the area.
pub fn component_name_bottom(
    area: Rect,
    label: &str,
    shape: Shape,
    measure: &dyn MeasureText,
) -> f64 {
    let lines = wrap_text(label, area.width - PADDING_X * 2.0, FIGURE_NAME, measure).len();
    component_figure_top(area.y, shape)
        + actor::HEIGHT
        + FIGURE_NAME_GAP
        + lines as f64 * FIGURE_NAME.line_height
}

/// An actor's head and body in its own coordinates.
pub(crate) fn actor_figure(agent: bool) -> Vec<Node> {
    if agent {
        vec![
            Node::rect(actor::BOT_HEAD, actor::BOT_CORNER, Paint::default()),
            Node::line(
                Point::new(actor::ANTENNA_X, actor::ANTENNA_Y1),
                Point::new(actor::ANTENNA_X, actor::ANTENNA_Y2),
                Paint::default(),
            ),
            Node::Circle {
                center: Point::new(actor::ANTENNA_X, actor::ANTENNA_TIP_Y),
                r: actor::ANTENNA_TIP_RADIUS,
                paint: Paint::default(),
            },
            Node::rect(actor::BOT_BODY, actor::BOT_CORNER, Paint::default()),
        ]
    } else {
        vec![
            Node::Circle {
                center: actor::HEAD_CENTER,
                r: actor::HEAD_RADIUS,
                paint: Paint::default(),
            },
            Node::path(actor::SHOULDERS, Paint::default()),
        ]
    }
}

/// A group of people, as `figures::actors` places them, with its top-left corner at `at`:
/// three actors filled and outlined in `paint`, the one in front covering the two behind.
pub fn actors_figure(at: Point, paint: Paint) -> Node {
    Node::group(
        Some(at),
        paint,
        crate::figures::actors::PLACES
            .iter()
            .map(|p| Node::group(Some(*p), Paint::default(), actor_figure(false)))
            .collect(),
    )
}

/// Three actors, people or bots, one in front of two as `figures::actors` places them, scaled
/// to stand as tall as one actor and centred on it, in one actor's own coordinates. They're
/// drawn at that size rather than scaled, so their lines are as thick as one actor's.
pub(crate) fn actor_group_figure(agent: bool) -> Vec<Node> {
    use crate::figures::actors::{GROUP_SCALE as K, GROUP_WIDTH, PLACES};
    let left = (actor::WIDTH - GROUP_WIDTH) / 2.0;
    let mut nodes = Vec::new();
    for p in PLACES {
        let at = |x: f64, y: f64| Point::new(round2(left + (p.x + x) * K), round2((p.y + y) * K));
        let size = |v: f64| round2(v * K);
        let rect = |b: Rect| {
            let o = at(b.x, b.y);
            Rect::new(o.x, o.y, size(b.width), size(b.height))
        };
        if agent {
            nodes.extend([
                Node::rect(
                    rect(actor::BOT_HEAD),
                    size(actor::BOT_CORNER),
                    Paint::default(),
                ),
                Node::line(
                    at(actor::ANTENNA_X, actor::ANTENNA_Y1),
                    at(actor::ANTENNA_X, actor::ANTENNA_Y2),
                    Paint::default(),
                ),
                Node::Circle {
                    center: at(actor::ANTENNA_X, actor::ANTENNA_TIP_Y),
                    r: size(actor::ANTENNA_TIP_RADIUS),
                    paint: Paint::default(),
                },
                Node::rect(
                    rect(actor::BOT_BODY),
                    size(actor::BOT_CORNER),
                    Paint::default(),
                ),
            ]);
        } else {
            // The shoulders: a half circle of radius 20 from (4, 45) to (44, 45).
            let (from, to) = (at(4.0, 45.0), at(44.0, 45.0));
            let r = size(20.0);
            nodes.extend([
                Node::Circle {
                    center: at(actor::HEAD_CENTER.x, actor::HEAD_CENTER.y),
                    r: size(actor::HEAD_RADIUS),
                    paint: Paint::default(),
                },
                Node::path(
                    format!(
                        "M{} {} A{} {} 0 0 1 {} {} Z",
                        fmt_num(from.x),
                        fmt_num(from.y),
                        fmt_num(r),
                        fmt_num(r),
                        fmt_num(to.x),
                        fmt_num(to.y)
                    ),
                    Paint::default(),
                ),
            ]);
        }
    }
    nodes
}

pub(super) fn component_figure(shape: Shape, agent: bool, group: bool) -> Vec<Node> {
    match shape {
        Shape::Database => vec![
            Node::path(component::CYLINDER_SIDE, Paint::default()),
            Node::Ellipse {
                center: component::CYLINDER_TOP_CENTER,
                rx: component::CYLINDER_TOP_RX,
                ry: component::CYLINDER_TOP_RY,
                paint: Paint::default(),
            },
        ],
        Shape::Storage => component::DRIVES
            .iter()
            .map(|d| Node::rect(*d, component::DRIVE_CORNER, Paint::default()))
            .collect(),
        Shape::File => {
            [
                Node::path(component::FILE_PAGE, Paint::default()),
                Node::path(component::FILE_FOLD, Paint::default()),
            ]
            .into_iter()
            .chain(component::FILE_LINES.iter().map(|&(x1, x2, y)| {
                Node::line(Point::new(x1, y), Point::new(x2, y), Paint::default())
            }))
            .collect()
        }
        _ if group => actor_group_figure(agent),
        _ => actor_figure(agent),
    }
}

/// A physical diagram's figure in its own coordinates, with its details in `detail`.
pub fn physical_figure(figure: PhysicalFigure, detail: &str) -> Vec<Node> {
    use figures::{
        container_stack, database, firewall, gateway, load_balancer, server, storage_array, user,
        virtual_machine,
    };
    let line = |s: &figures::Seg| {
        Node::line(
            Point::new(round2(s.from.x), round2(s.from.y)),
            Point::new(round2(s.to.x), round2(s.to.y)),
            Paint::default(),
        )
    };
    let circle = |c: Point, radius: f64| Node::Circle {
        center: c,
        r: radius,
        paint: Paint::default(),
    };
    match figure {
        PhysicalFigure::User => vec![
            circle(user::HEAD_CENTER, user::HEAD_RADIUS),
            Node::path(user::SHOULDERS, Paint::default()),
        ],
        PhysicalFigure::Server => vec![
            Node::rect(server::BODY, server::CORNER, Paint::default()),
            Node::group(
                None,
                Paint {
                    stroke: Some(detail.into()),
                    ..Paint::default()
                },
                server::LINES.iter().map(line).collect(),
            ),
        ],
        PhysicalFigure::Firewall | PhysicalFigure::LowFirewall => {
            let rows = if figure == PhysicalFigure::Firewall {
                firewall::ROWS
            } else {
                firewall::LOW_ROWS
            };
            vec![
                Node::rect(firewall::body(rows), 0.0, Paint::default()),
                Node::group(
                    None,
                    Paint::stroke(detail, firewall::MORTAR_WIDTH),
                    firewall::mortar(rows).iter().map(line).collect(),
                ),
            ]
        }
        PhysicalFigure::LoadBalancer => {
            let mut dots = vec![circle(load_balancer::INPUT, load_balancer::DOT_RADIUS)];
            dots.extend(
                load_balancer::OUTPUTS
                    .iter()
                    .map(|o| circle(*o, load_balancer::DOT_RADIUS)),
            );
            let mut links: Vec<Node> = load_balancer::LINKS.iter().map(line).collect();
            links.push(Node::group(None, Paint::fill(detail), dots));
            vec![
                circle(load_balancer::BODY_CENTER, load_balancer::BODY_RADIUS),
                Node::group(
                    None,
                    Paint::stroke(detail, load_balancer::DETAIL_WIDTH),
                    links,
                ),
            ]
        }
        PhysicalFigure::Gateway => vec![
            Node::rect(gateway::BODY, gateway::CORNER, Paint::default()),
            Node::group(
                None,
                Paint::fill_stroke(detail, detail, gateway::DETAIL_WIDTH),
                gateway::ports()
                    .into_iter()
                    .map(|d| Node::path(d, Paint::default()))
                    .collect(),
            ),
        ],
        PhysicalFigure::DatabaseCylinder => vec![
            Node::path(database::CYLINDER_SIDE, Paint::default()),
            Node::Ellipse {
                center: database::CYLINDER_TOP_CENTER,
                rx: database::CYLINDER_TOP_RX,
                ry: database::CYLINDER_TOP_RY,
                paint: Paint::default(),
            },
        ],
        PhysicalFigure::StorageArray => {
            let mut nodes: Vec<Node> = storage_array::DISKS
                .iter()
                .map(|d| Node::rect(*d, storage_array::CORNER, Paint::default()))
                .collect();
            nodes.extend(storage_array::CONNECTION.iter().map(line));
            nodes
        }
        PhysicalFigure::VirtualMachine => virtual_machine::FACES
            .iter()
            .map(|d| Node::path(*d, Paint::default()))
            .collect(),
        PhysicalFigure::Icon => vec![Node::rect(
            Rect::new(1.0, 1.0, 38.0, 38.0),
            3.0,
            Paint::default(),
        )],
        PhysicalFigure::ContainerStack => {
            let mut nodes = vec![Node::path(container_stack::HULL, Paint::default())];
            nodes.extend(
                container_stack::SQUARES
                    .iter()
                    .map(|s| Node::rect(*s, 0.0, Paint::default())),
            );
            nodes
        }
    }
}

/// Text on a physical figure, such as a database's abbreviation on its cylinder.
pub(super) fn figure_text(figure: PhysicalFigure, text: Option<&String>, color: &str) -> Vec<Node> {
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return Vec::new();
    };
    if figure != PhysicalFigure::DatabaseCylinder {
        return Vec::new();
    }
    vec![Node::Text {
        at: figures::database::TEXT_AT,
        anchor: Anchor::Middle,
        size: figures::database::TEXT_SIZE,
        weight: Weight::Bold,
        text: text.clone(),
        fill: Some(color.into()),
        halo: None,
    }]
}

/// A figure's badge: the room left and right of its text, its narrowest, and the gap between
/// the figure's right edge, or the head of an arrow there, and it. Its ends are round, so one
/// digit makes a circle.
pub const FIGURE_BADGE_PADDING_X: f64 = 6.0;
pub const FIGURE_BADGE_MIN_WIDTH: f64 = 20.0;
pub const FIGURE_BADGE_GAP: f64 = 4.0;
/// The least room between the badge and an arrow's head above it.
pub const FIGURE_BADGE_CLEARANCE: f64 = 2.0;

/// Where a box of text `text_width` wide goes on a physical figure in `area`: just right of its
/// bottom-right corner, level with its bottom edge so it stays clear of the name, as tall as an
/// arrow's tag. When the head of an arrow coming in level at the figure's right would reach
/// down to it, it moves right, clear of the head.
pub fn figure_badge_rect(area: Rect, figure: PhysicalFigure, text_width: f64) -> Rect {
    let width = FIGURE_BADGE_MIN_WIDTH.max(text_width.ceil() + FIGURE_BADGE_PADDING_X * 2.0);
    let (top, bottom) = figure.side_span();
    let level = f64::midpoint(top, bottom);
    let head = Marker::Arrowhead.size();
    let rect = figure_rect(area, figure);
    let mut x = rect.right() + FIGURE_BADGE_GAP;
    if level + head / 2.0 + FIGURE_BADGE_CLEARANCE > rect.height - CONNECTOR_BOX_HEIGHT {
        let tip = rect.right() - figure.side_inset();
        x = x.max(tip + head + FIGURE_BADGE_GAP);
    }
    Rect::new(
        round2(x),
        round2(rect.bottom() - CONNECTOR_BOX_HEIGHT),
        width,
        CONNECTOR_BOX_HEIGHT,
    )
}

/// How big the mark is that shows an element opens another diagram, how far in from its
/// area's top-right corner it usually is, and how far it stands off a shape it sits outside.
pub const LINK_MARK_SIZE: f64 = 12.0;
pub const LINK_MARK_INSET: f64 = 6.0;
pub const LINK_MARK_GAP: f64 = 4.0;

/// How thick the link mark's lines are, and how thick while its element is hovered.
pub const LINK_MARK_WIDTH: f64 = 1.25;
pub const LINK_MARK_BOLD_WIDTH: f64 = 2.25;

/// How much thicker a hovered element's lines are than its own.
pub const HOVER_EXTRA_WIDTH: f64 = 2.0;

/// Where the link mark usually goes on an element drawn in `area`: its top-left corner, just
/// inside the area's top-right corner.
pub fn link_mark_corner(area: Rect) -> Point {
    Point::new(
        area.right() - LINK_MARK_INSET - LINK_MARK_SIZE,
        area.y + LINK_MARK_INSET,
    )
}

/// The mark that shows an element opens another diagram: a box with an arrow leaving it, with
/// its top-left corner `at`, drawn in `color`, with thicker lines when `bold`.
pub fn link_mark(at: Point, color: &str, bold: bool) -> Node {
    Node::group(
        Some(Point::new(round2(at.x), round2(at.y))),
        Paint {
            fill: Some("none".into()),
            ..Paint::stroke(
                color,
                if bold {
                    LINK_MARK_BOLD_WIDTH
                } else {
                    LINK_MARK_WIDTH
                },
            )
        },
        vec![
            Node::path("M7.5 1.5H10.5V4.5", Paint::default()),
            Node::path("M5 7L10.5 1.5", Paint::default()),
            Node::path(
                "M9 6.5V9.5A1 1 0 0 1 8 10.5H2.5A1 1 0 0 1 1.5 9.5V4A1 1 0 0 1 2.5 3H5.5",
                Paint::default(),
            ),
        ],
    )
}
