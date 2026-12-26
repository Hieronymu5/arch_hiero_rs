//! The outline of each C4 shape, and the details in it, such as a browser's bar.

use super::geometry::{folder_tab_width, hexagon_point, pipe_rx, shoulder_corners};
use super::{
    BROWSER_BAR, BUCKET_BOTTOM_RY, BUCKET_TAPER, C4Shape, COMPONENT_TAB_HEIGHT, COMPONENT_TAB_TOPS,
    COMPONENT_TAB_WIDTH, CORNER_RADIUS, CYLINDER_RY, FOLDER_TAB_HEIGHT, MOBILE_CORNER,
    MOBILE_FRAME_END, MOBILE_FRAME_SIDE, Node, PERSON_CIRCLE_RADIUS, PERSON_FIGURE_TOP, Paint,
    Point, Rect, actor, f, round2,
};

/// Where a shape is drawn, and in what.
pub(super) struct Pen {
    pub(super) rect: Rect,
    pub(super) fill: String,
    pub(super) border: String,
    /// How wide its lines are.
    pub(super) line: f64,
}

/// The nodes of `shape`, without its text. With an icon, a person's or a robot's circle is
/// left empty for it.
pub(super) fn outline(shape: C4Shape, pen: &Pen, has_icon: bool) -> Vec<Node> {
    let rect = pen.rect;
    match shape {
        C4Shape::Person | C4Shape::Robot if has_icon => pen.empty_circle(),
        C4Shape::Person => pen.person(),
        // As a person, but with the bot in the circle: a square head with an antenna, above a
        // box body, which the circle crops as it does a person's shoulders.
        C4Shape::Robot => robot_nodes(rect, &pen.fill, &pen.border, pen.line),
        C4Shape::Box | C4Shape::Boundary => vec![Node::rect(rect, CORNER_RADIUS, pen.paint())],
        C4Shape::Square => vec![Node::rect(rect, 0.0, pen.paint())],
        C4Shape::Ellipse => vec![Node::Ellipse {
            center: rect.center(),
            rx: rect.width / 2.0,
            ry: rect.height / 2.0,
            paint: pen.paint(),
        }],
        C4Shape::Circle => vec![Node::Circle {
            center: rect.center(),
            r: rect.width.min(rect.height) / 2.0,
            paint: pen.paint(),
        }],
        C4Shape::Diamond => pen.diamond(),
        C4Shape::Window => pen.window(),
        C4Shape::Shell => {
            let mut nodes = pen.window();
            nodes.push(pen.prompt(rect.y + BROWSER_BAR));
            nodes
        }
        C4Shape::Browser => pen.browser(),
        C4Shape::Terminal => vec![
            Node::rect(rect, CORNER_RADIUS, pen.paint()),
            pen.prompt(rect.y),
        ],
        C4Shape::MobilePortrait => pen.mobile(true),
        C4Shape::MobileLandscape => pen.mobile(false),
        C4Shape::Component => pen.component(),
        C4Shape::Folder => pen.folder(),
        C4Shape::Cylinder => pen.cylinder(),
        C4Shape::Pipe => pen.pipe(),
        C4Shape::Hexagon => pen.hexagon(),
        C4Shape::Bucket => pen.bucket(),
    }
}

impl Pen {
    fn paint(&self) -> Paint {
        Paint::fill_stroke(self.fill.clone(), self.border.clone(), self.line)
    }

    /// A person's box and circle, with nothing in the circle.
    fn empty_circle(&self) -> Vec<Node> {
        let Rect { x, y, width, .. } = self.rect;
        vec![
            Node::rect(self.rect, CORNER_RADIUS, self.paint()),
            Node::Circle {
                center: Point::new(round2(x + width / 2.0), round2(y)),
                r: PERSON_CIRCLE_RADIUS,
                paint: Paint::fill_stroke("#ffffff", self.border.clone(), self.line),
            },
        ]
    }

    /// A box, and a white circle centred on its top edge holding the head and the shoulders,
    /// in the person's colour, which the circle crops: their bottom has no line of its own.
    fn person(&self) -> Vec<Node> {
        let Rect { x, y, width, .. } = self.rect;
        let rect = self.rect;
        let paint = self.paint();
        let line = self.line;
        let r = PERSON_CIRCLE_RADIUS;
        let center = Point::new(round2(x + width / 2.0), round2(y));
        let figure_top = y - r + PERSON_FIGURE_TOP;
        let (left, right) = shoulder_corners(center);
        let shoulders = actor::WIDTH / 2.0 - 4.0;
        let arc = format!(
            "M{} {} A{s} {s} 0 0 1 {} {}",
            f(left.x),
            f(left.y),
            f(right.x),
            f(right.y),
            s = f(shoulders),
        );
        vec![
            Node::rect(rect, CORNER_RADIUS, paint.clone()),
            Node::Circle {
                center,
                r,
                paint: Paint::fill("#ffffff"),
            },
            Node::Circle {
                center: Point::new(center.x, round2(figure_top + actor::HEAD_CENTER.y)),
                r: actor::HEAD_RADIUS,
                paint,
            },
            Node::path(
                format!(
                    "{arc} A{r} {r} 0 0 1 {} {} Z",
                    f(left.x),
                    f(left.y),
                    r = f(r)
                ),
                Paint::fill(self.fill.clone()),
            ),
            Node::path(arc, Paint::fill_stroke("none", self.border.clone(), line)),
            Node::Circle {
                center,
                r,
                paint: Paint::fill_stroke("none", self.border.clone(), line),
            },
        ]
    }

    /// Its points on the middles of its sides.
    fn diamond(&self) -> Vec<Node> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let paint = self.paint();
        let (cx, cy) = (x + width / 2.0, y + height / 2.0);
        vec![Node::path(
            format!(
                "M{} {}L{} {}L{} {}L{} {}Z",
                f(cx),
                f(y),
                f(right),
                f(cy),
                f(cx),
                f(bottom),
                f(x),
                f(cy)
            ),
            paint,
        )]
    }

    /// A window's bar, with three dots.
    fn window(&self) -> Vec<Node> {
        let Rect { x, y, .. } = self.rect;
        let right = self.rect.right();
        let r = CORNER_RADIUS;
        let bar = format!(
            "M{} {}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {} {}V{}H{}Z",
            f(x),
            f(y + r),
            f(x + r),
            f(y),
            f(right - r),
            f(right),
            f(y + r),
            f(y + BROWSER_BAR),
            f(x)
        );
        let mut nodes = vec![
            Node::rect(self.rect, r, self.paint()),
            Node::path(
                bar,
                Paint::fill_stroke(self.border.clone(), self.border.clone(), self.line),
            ),
        ];
        nodes.extend([10.0, 20.0, 30.0].map(|dx| Node::Circle {
            center: Point::new(x + dx, y + BROWSER_BAR / 2.0),
            r: 3.5,
            paint: Paint::fill("#ffffff"),
        }));
        nodes
    }

    /// A window with an address in its bar, where there's room.
    fn browser(&self) -> Vec<Node> {
        let Rect { x, y, width, .. } = self.rect;
        let mut nodes = self.window();
        if width > 60.0 {
            nodes.push(Node::rect(
                Rect::new(x + 40.0, y + BROWSER_BAR / 2.0 - 4.5, width - 48.0, 9.0),
                4.5,
                Paint::fill("#ffffff"),
            ));
        }
        nodes
    }

    /// A prompt, ">_", in the left corner under `top`.
    fn prompt(&self, top: f64) -> Node {
        let x = self.rect.x;
        Node::path(
            format!(
                "M{} {}L{} {}L{} {}M{} {}H{}",
                f(x + 12.0),
                f(top + 10.0),
                f(x + 22.0),
                f(top + 16.0),
                f(x + 12.0),
                f(top + 22.0),
                f(x + 25.0),
                f(top + 23.0),
                f(x + 37.0)
            ),
            Paint {
                fill: Some("none".into()),
                ..Paint::stroke(self.border.clone(), 2.5)
            },
        )
    }

    /// A frame in the border colour round a screen in the fill, and a button at one end.
    fn mobile(&self, upright: bool) -> Vec<Node> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let rect = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let line = self.line;

        let (side_x, side_y) = if upright {
            (MOBILE_FRAME_SIDE, MOBILE_FRAME_END)
        } else {
            (MOBILE_FRAME_END, MOBILE_FRAME_SIDE)
        };
        let screen = Rect::new(
            x + side_x,
            y + side_y,
            (width - side_x * 2.0).max(0.0),
            (height - side_y * 2.0).max(0.0),
        );
        let button = if upright {
            Point::new(x + width / 2.0, bottom - MOBILE_FRAME_END / 2.0)
        } else {
            Point::new(right - MOBILE_FRAME_END / 2.0, y + height / 2.0)
        };
        vec![
            Node::rect(
                rect,
                MOBILE_CORNER,
                Paint::fill_stroke(self.border.clone(), self.border.clone(), line),
            ),
            Node::rect(screen, 3.0, Paint::fill(self.fill.clone())),
            Node::Circle {
                center: button,
                r: 5.0,
                paint: Paint::fill(self.fill.clone()),
            },
        ]
    }

    /// A box with two small tabs on its left edge.
    fn component(&self) -> Vec<Node> {
        let Rect { x, y, .. } = self.rect;
        let rect = self.rect;
        let paint = self.paint();
        let mut nodes = vec![Node::rect(rect, CORNER_RADIUS, paint.clone())];
        nodes.extend(COMPONENT_TAB_TOPS.iter().map(|top| {
            Node::rect(
                Rect::new(
                    x - COMPONENT_TAB_WIDTH / 2.0,
                    y + top,
                    COMPONENT_TAB_WIDTH,
                    COMPONENT_TAB_HEIGHT,
                ),
                2.0,
                paint.clone(),
            )
        }));
        nodes
    }

    /// A box with a tab on its top-left.
    fn folder(&self) -> Vec<Node> {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        let paint = self.paint();
        let tab = folder_tab_width(width);
        vec![
            Node::rect(
                Rect::new(x, y, tab, FOLDER_TAB_HEIGHT + 6.0),
                3.0,
                paint.clone(),
            ),
            Node::rect(
                Rect::new(x, y + FOLDER_TAB_HEIGHT, width, height - FOLDER_TAB_HEIGHT),
                3.0,
                paint,
            ),
        ]
    }

    /// A cylinder standing up.
    fn cylinder(&self) -> Vec<Node> {
        let Rect { x, y, width, .. } = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let paint = self.paint();
        let (rx, ry) = (width / 2.0, CYLINDER_RY);
        let side = format!(
            "M{} {}V{}A{} {} 0 0 0 {} {}V{}",
            f(x),
            f(y + ry),
            f(bottom - ry),
            f(rx),
            f(ry),
            f(right),
            f(bottom - ry),
            f(y + ry)
        );
        vec![
            Node::path(side, paint.clone()),
            Node::Ellipse {
                center: Point::new(x + rx, y + ry),
                rx,
                ry,
                paint,
            },
        ]
    }

    /// A cylinder on its side, its open end on the left.
    fn pipe(&self) -> Vec<Node> {
        let Rect { x, y, height, .. } = self.rect;
        let rect = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let paint = self.paint();
        let (rx, ry) = (pipe_rx(rect), height / 2.0);
        let body = format!(
            "M{} {}H{}A{} {} 0 0 1 {} {}H{}Z",
            f(x + rx),
            f(y),
            f(right - rx),
            f(rx),
            f(ry),
            f(right - rx),
            f(bottom),
            f(x + rx)
        );
        vec![
            Node::path(body, paint.clone()),
            Node::Ellipse {
                center: Point::new(x + rx, y + ry),
                rx,
                ry,
                paint,
            },
        ]
    }

    /// Points on its left and right.
    fn hexagon(&self) -> Vec<Node> {
        let Rect { x, y, height, .. } = self.rect;
        let rect = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let paint = self.paint();
        let inset = hexagon_point(rect);
        let middle = y + height / 2.0;
        let outline = format!(
            "M{} {}L{} {}H{}L{} {}L{} {}H{}Z",
            f(x),
            f(middle),
            f(x + inset),
            f(y),
            f(right - inset),
            f(right),
            f(middle),
            f(right - inset),
            f(bottom),
            f(x + inset)
        );
        vec![Node::path(outline, paint)]
    }

    /// Wider at the top.
    fn bucket(&self) -> Vec<Node> {
        let Rect { x, y, width, .. } = self.rect;
        let (right, bottom) = (self.rect.right(), self.rect.bottom());
        let paint = self.paint();
        let (rx, ry) = (width / 2.0, CYLINDER_RY);
        let taper = width * BUCKET_TAPER;
        let side = format!(
            "M{} {}L{} {}A{} {} 0 0 0 {} {}L{} {}Z",
            f(x),
            f(y + ry),
            f(x + taper),
            f(bottom - BUCKET_BOTTOM_RY),
            f(rx - taper),
            f(BUCKET_BOTTOM_RY),
            f(right - taper),
            f(bottom - BUCKET_BOTTOM_RY),
            f(right),
            f(y + ry)
        );
        vec![
            Node::path(side, paint.clone()),
            Node::Ellipse {
                center: Point::new(x + rx, y + ry),
                rx,
                ry,
                paint,
            },
        ]
    }
}

/// A robot: a person's box and circle, with the bot's head, antenna, and body in the circle
/// in place of the head and shoulders, the body cropped by the circle.
fn robot_nodes(rect: Rect, fill: &str, border: &str, line: f64) -> Vec<Node> {
    let Rect { x, y, width, .. } = rect;
    let r = PERSON_CIRCLE_RADIUS;
    let center = Point::new(round2(x + width / 2.0), round2(y));
    let origin = Point::new(center.x - actor::WIDTH / 2.0, y - r + PERSON_FIGURE_TOP);
    let paint = Paint::fill_stroke(fill.to_owned(), border.to_owned(), line);
    let outline = Paint::fill_stroke("none", border.to_owned(), line);
    let body = actor::BOT_BODY;
    let (left, right) = (origin.x + body.x, origin.x + body.right());
    let top = origin.y + body.y;
    let c = actor::BOT_CORNER;
    // Where the body's sides meet the circle.
    let side = round2(center.y + (r * r - (body.width / 2.0).powi(2)).max(0.0).sqrt());
    let edge = format!(
        "M{} {}V{}A{c} {c} 0 0 1 {} {}H{}A{c} {c} 0 0 1 {} {}V{}",
        f(left),
        f(side),
        f(top + c),
        f(left + c),
        f(top),
        f(right - c),
        f(right),
        f(top + c),
        f(side),
        c = f(c),
    );
    let head = actor::BOT_HEAD;
    vec![
        Node::rect(rect, CORNER_RADIUS, paint.clone()),
        Node::Circle {
            center,
            r,
            paint: Paint::fill("#ffffff"),
        },
        Node::rect(
            Rect::new(
                origin.x + head.x,
                origin.y + head.y,
                head.width,
                head.height,
            ),
            actor::BOT_CORNER,
            paint.clone(),
        ),
        Node::path(
            format!(
                "M{} {}V{}",
                f(origin.x + actor::ANTENNA_X),
                f(origin.y + actor::ANTENNA_Y1),
                f(origin.y + actor::ANTENNA_Y2)
            ),
            outline.clone(),
        ),
        Node::Circle {
            center: Point::new(
                round2(origin.x + actor::ANTENNA_X),
                round2(origin.y + actor::ANTENNA_TIP_Y),
            ),
            r: actor::ANTENNA_TIP_RADIUS,
            paint,
        },
        Node::path(
            format!("{edge}A{r} {r} 0 0 1 {} {}Z", f(left), f(side), r = f(r)),
            Paint::fill(fill.to_owned()),
        ),
        Node::path(edge, outline.clone()),
        Node::Circle {
            center,
            r,
            paint: outline,
        },
    ]
}
