//! Where what's on an arrow goes: its text, connector and transformation boxes, tags, payload
//! icon, and return arrow. `routing` says where the arrow itself runs.

use crate::geometry::{Point, Rect, fmt_num, round2};
use crate::model::ArrowPayload;
use crate::routing::Side;

/// How far an arrow's text sits from where the arrow starts: along the line, and off its side.
pub const LABEL_ALONG: f64 = 3.0;
pub const LABEL_ACROSS: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    /// Centred on the anchor, such as text moved along a level line.
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vertical {
    /// The text hangs below the anchor.
    Top,
    /// The text sits above the anchor.
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelPlacement {
    pub anchor: Point,
    pub align: Align,
    pub vertical: Vertical,
}

/// Where an arrow's text goes: near the start of the arrow, on the left-hand side of its
/// direction of travel.
pub fn label_placement(from: Point, to: Point) -> LabelPlacement {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dy.abs() > dx.abs() {
        return if dy > 0.0 {
            LabelPlacement {
                anchor: Point::new(from.x + LABEL_ACROSS, from.y + LABEL_ALONG),
                align: Align::Start,
                vertical: Vertical::Top,
            }
        } else {
            LabelPlacement {
                anchor: Point::new(from.x - LABEL_ACROSS, from.y - LABEL_ALONG),
                align: Align::End,
                vertical: Vertical::Bottom,
            }
        };
    }
    if dx >= 0.0 {
        LabelPlacement {
            anchor: Point::new(from.x + LABEL_ALONG, from.y - LABEL_ACROSS),
            align: Align::Start,
            vertical: Vertical::Bottom,
        }
    } else {
        LabelPlacement {
            anchor: Point::new(from.x - LABEL_ALONG, from.y + LABEL_ACROSS),
            align: Align::End,
            vertical: Vertical::Top,
        }
    }
}

/// Where an arrow's text goes when it's been moved `position` percent of the way along the line
/// through `points`: centred over the point on a mostly level stretch, above a line going right
/// and below one going left; on a mostly upright stretch, to the right of a line going down and
/// to the left of one going up.
pub fn label_placement_along(points: &[Point], position: f64) -> LabelPlacement {
    let fraction = position.clamp(0.0, 100.0) / 100.0;
    let point = crate::arrow_path::point_along_polyline(points, fraction);
    let dir = crate::arrow_path::tangent_along_polyline(points, fraction);
    if dir.y.abs() > dir.x.abs() {
        return if dir.y > 0.0 {
            LabelPlacement {
                anchor: Point::new(round2(point.x + LABEL_ACROSS), point.y),
                align: Align::Start,
                vertical: Vertical::Top,
            }
        } else {
            LabelPlacement {
                anchor: Point::new(round2(point.x - LABEL_ACROSS), point.y),
                align: Align::End,
                vertical: Vertical::Bottom,
            }
        };
    }
    if dir.x >= 0.0 {
        LabelPlacement {
            anchor: Point::new(point.x, round2(point.y - LABEL_ACROSS)),
            align: Align::Middle,
            vertical: Vertical::Bottom,
        }
    } else {
        LabelPlacement {
            anchor: Point::new(point.x, round2(point.y + LABEL_ACROSS)),
            align: Align::Middle,
            vertical: Vertical::Top,
        }
    }
}

/// The x, baseline y, and alignment that draw text of `font_size` at a placement.
pub fn label_text_position(placement: LabelPlacement, font_size: f64) -> (Point, Align) {
    let y = match placement.vertical {
        Vertical::Top => placement.anchor.y + font_size * 0.8,
        Vertical::Bottom => placement.anchor.y - font_size * 0.2,
    };
    (Point::new(placement.anchor.x, y), placement.align)
}

/// The small return arrow of a bi-directional arrow: where it starts, how long, how far off.
pub const RETURN_ARROW_ALONG: f64 = 3.0;
pub const RETURN_ARROW_LENGTH: f64 = 12.0;
pub const RETURN_ARROW_ACROSS: f64 = 7.0;

/// Where a bi-directional arrow's small return arrow goes: beside the start of the line, on
/// the right-hand side of its direction of travel, pointing back towards the source. There's
/// none when the line is too short to fit it.
pub fn return_arrow_placement(from: Point, to: Point) -> Option<(Point, Point)> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length < RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH + 16.0 {
        return None;
    }
    let unit = Point::new(dx / length, dy / length);
    let right = Point::new(-unit.y, unit.x);
    let at = |along: f64| {
        Point::new(
            round2(from.x + unit.x * along + right.x * RETURN_ARROW_ACROSS),
            round2(from.y + unit.y * along + right.y * RETURN_ARROW_ACROSS),
        )
    };
    Some((
        at(RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH),
        at(RETURN_ARROW_ALONG),
    ))
}

/// A payload icon's size: a wide envelope for an e-mail, a tall page for a file.
pub const fn payload_icon_size(payload: ArrowPayload) -> Option<(f64, f64)> {
    match payload {
        ArrowPayload::None => None,
        ArrowPayload::Email => Some((16.0, 11.0)),
        ArrowPayload::File => Some((12.0, 15.0)),
    }
}

/// How far a payload icon keeps from the line, and from a return arrow before it on the line.
const PAYLOAD_ICON_ACROSS: f64 = 5.0;
const PAYLOAD_ICON_AFTER_RETURN_ARROW: f64 = 4.0;

/// Where an arrow's payload icon goes, such as an e-mail's envelope: beside the start of the
/// line, on the right-hand side of its direction of travel, opposite its text. A
/// bi-directional arrow's return arrow is on that side too, so the icon goes past it, further
/// along the line. The icon stays upright, so on a diagonal line it keeps clear by its corner
/// nearest the line. There's none for no payload, or on a line with no length.
pub fn payload_icon_placement(
    from: Point,
    to: Point,
    payload: ArrowPayload,
    bidirectional: bool,
) -> Option<Rect> {
    let (width, height) = payload_icon_size(payload)?;
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length == 0.0 {
        return None;
    }
    let unit = Point::new(dx / length, dy / length);
    // The right-hand side of the direction of travel, with y pointing down the screen.
    let right = Point::new(-unit.y, unit.x);
    // How far the upright icon reaches along the line, and away from it.
    let along_extent = unit.x.abs() * width + unit.y.abs() * height;
    let across_extent = right.x.abs() * width + right.y.abs() * height;
    let start = if bidirectional && return_arrow_placement(from, to).is_some() {
        RETURN_ARROW_ALONG + RETURN_ARROW_LENGTH + PAYLOAD_ICON_AFTER_RETURN_ARROW
    } else {
        LABEL_ALONG
    };
    let along = start + along_extent / 2.0;
    let across = PAYLOAD_ICON_ACROSS + across_extent / 2.0;
    Some(Rect::new(
        round2(from.x + unit.x * along + right.x * across - width / 2.0),
        round2(from.y + unit.y * along + right.y * across - height / 2.0),
        width,
        height,
    ))
}

/// The SVG path data that draws a payload icon in `rect`: its outline, filled and stroked, and
/// its details, stroked only: an envelope's flap, or a page's folded corner and lines of text.
pub fn payload_icon_paths(payload: ArrowPayload, rect: Rect) -> (String, String) {
    let Rect {
        x,
        y,
        width: w,
        height: h,
    } = rect;
    let n = |v: f64| fmt_num(round2(v));
    if payload == ArrowPayload::Email {
        return (
            format!("M{} {}H{}V{}H{}Z", n(x), n(y), n(x + w), n(y + h), n(x)),
            format!(
                "M{} {}L{} {}L{} {}",
                n(x),
                n(y),
                n(x + w / 2.0),
                n(y + h * 0.6),
                n(x + w),
                n(y)
            ),
        );
    }
    let fold = (w / 3.0).round();
    let lines: String = [0.5, 0.7, 0.85]
        .iter()
        .map(|at| format!("M{} {}H{}", n(x + 2.5), n(y + h * at), n(x + w - 2.5)))
        .collect();
    (
        format!(
            "M{} {}H{}L{} {}V{}H{}Z",
            n(x),
            n(y),
            n(x + w - fold),
            n(x + w),
            n(y + fold),
            n(y + h),
            n(x)
        ),
        format!(
            "M{} {}V{}H{}{lines}",
            n(x + w - fold),
            n(y),
            n(y + fold),
            n(x + w)
        ),
    )
}

/// A connector box's height, text size, padding beside its text, and narrowest width.
pub const CONNECTOR_BOX_HEIGHT: f64 = 20.0;
pub const CONNECTOR_BOX_FONT_SIZE: f64 = 12.0;
pub const CONNECTOR_BOX_PADDING_X: f64 = 6.0;
pub const CONNECTOR_BOX_MIN_WIDTH: f64 = 32.0;

/// Where an arrow's connector box goes, such as "API": against the side of the target the
/// arrow meets, centred on where the arrow met it. The arrow then ends at the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectorPlacement {
    pub rect: Rect,
    pub arrow_end: Point,
    pub text: Point,
}

pub fn connector_placement(to: Point, to_side: Side, text_width: f64) -> ConnectorPlacement {
    let height = CONNECTOR_BOX_HEIGHT;
    let width = CONNECTOR_BOX_MIN_WIDTH.max(text_width.ceil() + CONNECTOR_BOX_PADDING_X * 2.0);
    let rect = match to_side {
        Side::Left => Rect::new(to.x - width, to.y - height / 2.0, width, height),
        Side::Right => Rect::new(to.x, to.y - height / 2.0, width, height),
        Side::Top => Rect::new(to.x - width / 2.0, to.y - height, width, height),
        Side::Bottom => Rect::new(to.x - width / 2.0, to.y, width, height),
    };
    let arrow_end = match to_side {
        Side::Left => Point::new(rect.x, to.y),
        Side::Right => Point::new(rect.x + width, to.y),
        Side::Top => Point::new(to.x, rect.y),
        Side::Bottom => Point::new(to.x, rect.y + height),
    };
    let rounded = Rect {
        x: round2(rect.x),
        y: round2(rect.y),
        ..rect
    };
    ConnectorPlacement {
        rect: rounded,
        arrow_end,
        text: connector_text_position(&rounded),
    }
}

/// Where a connector box's text goes, centred in it: its x and its baseline's y.
pub fn connector_text_position(rect: &Rect) -> Point {
    box_text_position(rect, CONNECTOR_BOX_FONT_SIZE)
}

/// Where text `font_size` tall goes, centred in a box: as [`connector_text_position`].
pub fn box_text_position(rect: &Rect, font_size: f64) -> Point {
    Point::new(
        round2(rect.x + rect.width / 2.0),
        round2(rect.y + rect.height / 2.0 + font_size * 0.35),
    )
}

/// A box of text on an arrow: its height, text size, room beside its text, and narrowest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxMetrics {
    pub height: f64,
    pub font_size: f64,
    pub padding_x: f64,
    pub min_width: f64,
}

/// A physical arrow's tag, its protocol and port: more compact than a connector box.
pub const PHYSICAL_TAG_BOX: BoxMetrics = BoxMetrics {
    height: 14.0,
    font_size: 8.0,
    padding_x: 4.0,
    min_width: 22.0,
};

/// A box sized by `metrics` for text `text_width` wide, centred on `center`, and where its
/// text goes.
pub fn box_placement_at(center: Point, text_width: f64, metrics: BoxMetrics) -> (Rect, Point) {
    let width = metrics
        .min_width
        .max(text_width.ceil() + metrics.padding_x * 2.0);
    let rect = Rect::new(
        round2(center.x - width / 2.0),
        round2(center.y - metrics.height / 2.0),
        width,
        metrics.height,
    );
    (rect, box_text_position(&rect, metrics.font_size))
}

pub fn transformation_placement(from: Point, to: Point, text_width: f64) -> (Rect, Point) {
    transformation_placement_at(
        Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        text_width,
    )
}

/// Where an arrow's transformation box goes centred on `center`, such as half way along an
/// elbowed line, sized as [`transformation_placement`] sizes it.
pub fn transformation_placement_at(center: Point, text_width: f64) -> (Rect, Point) {
    let height = CONNECTOR_BOX_HEIGHT;
    let width = CONNECTOR_BOX_MIN_WIDTH.max(text_width.ceil() + CONNECTOR_BOX_PADDING_X * 2.0);
    let rect = Rect::new(
        round2(center.x - width / 2.0),
        round2(center.y - height / 2.0),
        width,
        height,
    );
    (rect, connector_text_position(&rect))
}

#[cfg(test)]
mod tests;
