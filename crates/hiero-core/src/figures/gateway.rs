//! A gateway: a box wider than it is tall, with small network ports.

use crate::geometry::{Point, Rect};
pub const WIDTH: f64 = 58.0;
pub const BODY: Rect = Rect::new(1.0, 1.0, 56.0, 38.0);
pub const CORNER: f64 = 3.0;
/// Fine, so the small ports stay distinct.
pub const DETAIL_WIDTH: f64 = 0.75;
const PORT: (f64, f64) = (4.0, 3.0);
const TAB: (f64, f64) = (1.5, 1.25);

/// The corners of each port's outline, two rows of six: a box slightly wider than tall,
/// with a tab on top.
pub fn ports() -> impl Iterator<Item = [Point; 8]> {
    let places = [21.0, 29.0]
        .into_iter()
        .flat_map(|y| (0..6).map(move |column| (7.0 + 8.0 * f64::from(column), y)));
    places.map(|(x, y)| {
        let (right, bottom) = (x + PORT.0, y + PORT.1);
        let tab = x + (PORT.0 - TAB.0) / 2.0;
        [
            Point::new(x, y),
            Point::new(tab, y),
            Point::new(tab, y - TAB.1),
            Point::new(tab + TAB.0, y - TAB.1),
            Point::new(tab + TAB.0, y),
            Point::new(right, y),
            Point::new(right, bottom),
            Point::new(x, bottom),
        ]
    })
}

/// A port's outline as an SVG path.
pub fn port_path(corners: [Point; 8]) -> String {
    use crate::geometry::fmt_num;
    let mut path = format!("M{} {}", fmt_num(corners[0].x), fmt_num(corners[0].y));
    for pair in corners.windows(2) {
        path += &if pair[0].y == pair[1].y {
            format!("H{}", fmt_num(pair[1].x))
        } else {
            format!("V{}", fmt_num(pair[1].y))
        };
    }
    path + "Z"
}
