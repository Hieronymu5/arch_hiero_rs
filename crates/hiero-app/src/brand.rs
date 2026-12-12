//! The app's brand colours, as the prototype's: the navy header across the top of every page,
//! with an orange rule under it, and the coloured pills that name a diagram's type.

use egui::{Color32, Ui};
use hiero_core::model::DiagramTypeId;

use hiero_editor::fonts;
use hiero_editor::theme::{amount_at, mix_limits_of, mixed_shade};

/// The orange rule under the header, in the dark theme when `dark`: a shade darker there.
pub const fn header_rule(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(0xb8, 0x5f, 0x22)
    } else {
        Color32::from_rgb(0xe8, 0x83, 0x3a)
    }
}
/// How thick the rule is.
pub const HEADER_RULE_WIDTH: f32 = 3.0;

/// The header's colours: navy in both themes, a shade darker in the dark one, with light text.
/// Its links, the chosen theme, and focus rings take the accent's dark-theme shade, which reads
/// on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeaderColors {
    pub background: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    /// The theme and brightness pickers' borders and faces, the faces a little see-through so
    /// the grid shows softly behind them.
    pub control_border: Color32,
    pub control_face: Color32,
    pub accent: Color32,
    /// Text and icons on `accent`.
    pub on_accent: Color32,
}

impl HeaderColors {
    /// In the dark theme when `dark`, with `accent`, the accent's dark-theme shade.
    pub fn new(dark: bool, accent: Color32) -> Self {
        let on_accent = Color32::from_rgb(0x0f, 0x12, 0x15);
        if dark {
            Self {
                background: Color32::from_rgb(0x15, 0x22, 0x38),
                text: Color32::from_rgb(0xee, 0xf3, 0xfc),
                text_muted: Color32::from_rgb(0xa6, 0xb8, 0xd4),
                control_border: Color32::from_rgb(0x48, 0x61, 0x8a),
                control_face: Color32::from_rgba_unmultiplied_const(35, 47, 68, 199),
                accent,
                on_accent,
            }
        } else {
            Self {
                background: Color32::from_rgb(0x1c, 0x2d, 0x4a),
                text: Color32::from_rgb(0xf4, 0xf7, 0xfc),
                text_muted: Color32::from_rgb(0xb6, 0xc6, 0xdf),
                control_border: Color32::from_rgb(0x4e, 0x69, 0x94),
                control_face: Color32::from_rgba_unmultiplied_const(46, 62, 88, 199),
                accent,
                on_accent,
            }
        }
    }
}

/// The header's grid, a squared grid as the editor's line grid, turned to 110°, in burnt orange,
/// with a brighter dot where its lines cross.
pub mod grid {
    use egui::{Color32, Rect, Shape, Stroke, Vec2};
    use hiero_editor::theme::Foregrounds;

    /// How far apart its lines are.
    const SPACING: f32 = 20.0;
    /// How far it's turned, clockwise, in degrees.
    const TURN: f32 = 110.0;
    /// The radius of the dots where its lines cross.
    const DOT: f32 = 1.15;

    /// Its lines' colour on the header of the theme `dark`, or light, at the foreground's
    /// brightness: burnt orange as designed, toward a brighter orange as it's made lighter,
    /// and toward black as it's made darker.
    pub fn line_color(dark: bool, foreground: &Foregrounds) -> Color32 {
        let rgb = Color32::from_rgb;
        let (line, bright) = if dark {
            (rgb(0x52, 0x2e, 0x12), rgb(0x80, 0x44, 0x19))
        } else {
            (rgb(0x6e, 0x3d, 0x18), rgb(0x99, 0x56, 0x24))
        };
        if foreground.share > 0.0 {
            line.lerp_to_gamma(bright, foreground.share)
        } else {
            foreground.grid(line)
        }
    }

    /// The dots' colour where lines in `line` cross: 24% of the way to the header's rule, in
    /// the theme `dark`, or light.
    pub fn dot_color(dark: bool, line: Color32) -> Color32 {
        line.lerp_to_gamma(super::header_rule(dark), 0.24)
    }

    /// Its lines across `rect`, 1 point wide in `line`, and dots in `dot` where they cross,
    /// laid from `rect`'s top-left corner; the lines run past it, so clip them to it.
    pub fn shapes(rect: Rect, line: Color32, dot: Color32) -> Vec<Shape> {
        let (sin, cos) = TURN.to_radians().sin_cos();
        // The grid's own axes, turned.
        let (u, v) = (Vec2::new(cos, sin), Vec2::new(-sin, cos));
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
        ]
        .map(|c| c - rect.min);
        let range = |axis: Vec2| {
            let along = corners.map(|c| c.dot(axis));
            let low = along.iter().copied().fold(f32::INFINITY, f32::min);
            let high = along.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            // The lines sit halfway across each square, as the prototype's pattern has them.
            let first = ((low - SPACING / 2.0) / SPACING).floor() * SPACING + SPACING / 2.0;
            std::iter::successors(Some(first), |t| Some(t + SPACING))
                .take_while(move |t| *t <= high)
        };
        let reach = rect.size().length();
        let stroke = Stroke::new(1.0, line);
        let mut shapes = Vec::new();
        for (across, along) in [(u, v), (v, u)] {
            let middle = rect.center() - rect.min;
            for t in range(across) {
                let through = rect.min + across * t + along * middle.dot(along);
                shapes.push(Shape::line_segment(
                    [through - along * reach, through + along * reach],
                    stroke,
                ));
            }
        }
        let room = rect.expand(DOT);
        for x in range(u) {
            for y in range(v) {
                let at = rect.min + u * x + v * y;
                if room.contains(at) {
                    shapes.push(Shape::circle_filled(at, DOT, dot));
                }
            }
        }
        shapes
    }
}

/// The colour group a diagram's type is shown in: C4 and conceptual diagrams blue, flowcharts
/// and sequence diagrams yellow, and physical and deployed component diagrams green.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeTone {
    Blue,
    Yellow,
    Green,
}

impl TypeTone {
    pub const fn of(id: DiagramTypeId) -> Self {
        match id {
            DiagramTypeId::C4
            | DiagramTypeId::C4Model
            | DiagramTypeId::Conceptual
            | DiagramTypeId::HighLevelConceptual => Self::Blue,
            DiagramTypeId::Flowchart | DiagramTypeId::Sequence => Self::Yellow,
            DiagramTypeId::Physical | DiagramTypeId::DeployedComponent => Self::Green,
        }
    }

    /// Its pill's colours on the page, in the dark theme when `dark`, with the text, dot, and
    /// border made `steps` lighter or darker, as the accent is, as far as the text still passes
    /// WCAG AA, 4.5:1, on the fill.
    pub fn on_page(self, dark: bool, steps: i8) -> PillColors {
        let designed = self.designed_on_page(dark);
        let amount = amount_at(steps, mix_limits_of(designed.text, &[designed.fill]));
        PillColors {
            border: mixed_shade(designed.border, amount),
            text: mixed_shade(designed.text, amount),
            dot: mixed_shade(designed.dot, amount),
            ..designed
        }
    }

    /// Its pill's fill, border, text, and dot on the page as designed, in the dark theme when
    /// `dark`. The text passes WCAG AA, 4.5:1, on the fill.
    const fn designed_on_page(self, dark: bool) -> PillColors {
        let rgb = Color32::from_rgb;
        match (self, dark) {
            (Self::Blue, false) => PillColors {
                fill: rgb(0xe0, 0xef, 0xfe),
                border: rgb(0xa6, 0xcc, 0xf8),
                text: rgb(0x0b, 0x4f, 0x9c),
                dot: rgb(0x14, 0x66, 0xc4),
            },
            (Self::Yellow, false) => PillColors {
                fill: rgb(0xf9, 0xef, 0xc8),
                border: rgb(0xde, 0xc0, 0x5c),
                text: rgb(0x5c, 0x3f, 0x00),
                dot: rgb(0x9e, 0x70, 0x00),
            },
            (Self::Green, false) => PillColors {
                fill: rgb(0xdd, 0xf1, 0xe5),
                border: rgb(0x96, 0xcf, 0xa9),
                text: rgb(0x12, 0x4a, 0x2c),
                dot: rgb(0x1d, 0x6b, 0x41),
            },
            (Self::Blue, true) => PillColors {
                fill: rgb(0x15, 0x2c, 0x4a),
                border: rgb(0x2e, 0x5a, 0x8f),
                text: rgb(0x8c, 0xc5, 0xff),
                dot: rgb(0x6c, 0xb2, 0xff),
            },
            (Self::Yellow, true) => PillColors {
                fill: rgb(0x2e, 0x24, 0x0e),
                border: rgb(0x5e, 0x4a, 0x1b),
                text: rgb(0xcf, 0xb0, 0x63),
                dot: rgb(0xbf, 0xa0, 0x52),
            },
            (Self::Green, true) => PillColors {
                fill: rgb(0x13, 0x2d, 0x20),
                border: rgb(0x24, 0x57, 0x3d),
                text: rgb(0x6c, 0xb8, 0x8e),
                dot: rgb(0x5a, 0xa6, 0x7d),
            },
        }
    }

    /// Its pill's colours on the header of the theme `dark` or light, with the text and dot made
    /// `steps` lighter or darker, as the accent is, as far as the text still passes WCAG AA on
    /// the fill over the header; the border is the text, see-through.
    pub fn on_header(self, dark: bool, steps: i8) -> PillColors {
        let designed = self.designed_on_header(dark);
        let ground = HeaderColors::new(dark, Color32::WHITE).background;
        let fill = ground.blend(designed.fill);
        let amount = amount_at(steps, mix_limits_of(designed.text, &[fill]));
        let text = mixed_shade(designed.text, amount);
        let [r, g, b, _] = text.to_srgba_unmultiplied();
        PillColors {
            border: Color32::from_rgba_unmultiplied(r, g, b, designed.border.a()),
            text,
            dot: mixed_shade(designed.dot, amount),
            ..designed
        }
    }

    /// Its pill's colours on the header of the theme `dark`, or light, as designed: calm shades,
    /// a little see-through so the grid shows softly behind them, with the text's colour for the
    /// border, see-through too.
    const fn designed_on_header(self, dark: bool) -> PillColors {
        let (fill, border, text, dot) = match (self, dark) {
            (Self::Blue, false) => ([41, 66, 103], 140, [0x9f, 0xd0, 0xff], [0x7c, 0xc0, 0xff]),
            (Self::Blue, true) => ([35, 57, 88], 140, [0x9f, 0xd0, 0xff], [0x7c, 0xc0, 0xff]),
            (Self::Yellow, false) => ([54, 65, 80], 128, [0xd8, 0xbd, 0x76], [0xc9, 0xae, 0x66]),
            (Self::Yellow, true) => ([48, 56, 65], 128, [0xd8, 0xbd, 0x76], [0xc9, 0xae, 0x66]),
            (Self::Green, false) => ([42, 66, 86], 128, [0x7e, 0xc4, 0x9e], [0x6e, 0xb3, 0x8d]),
            (Self::Green, true) => ([36, 57, 70], 128, [0x7e, 0xc4, 0x9e], [0x6e, 0xb3, 0x8d]),
        };
        PillColors {
            fill: Color32::from_rgba_unmultiplied_const(fill[0], fill[1], fill[2], 204),
            border: Color32::from_rgba_unmultiplied_const(text[0], text[1], text[2], border),
            text: Color32::from_rgb(text[0], text[1], text[2]),
            dot: Color32::from_rgb(dot[0], dot[1], dot[2]),
        }
    }
}

/// A type pill's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PillColors {
    pub fill: Color32,
    pub border: Color32,
    pub text: Color32,
    /// The dot before the text.
    pub dot: Color32,
}

/// A rounded pill naming a diagram's type, with a dot before its text, `padding` points round
/// it, its text `size` points in `weight`.
pub fn type_pill(
    ui: &mut Ui,
    label: &str,
    colors: PillColors,
    padding: egui::Vec2,
    weight: hiero_core::text::Weight,
) -> egui::Response {
    /// The dot, as the prototype's 0.4375rem, and the gap after it.
    const DOT: f32 = 7.0;
    const GAP: f32 = 6.0;
    let font = fonts::font_id(13.0, weight);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, colors.text);
    let size = egui::vec2(
        DOT + GAP + galley.size().x + 2.0 * padding.x + 2.0,
        galley.size().y + 2.0 * padding.y + 2.0,
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    let painter = ui.painter();
    painter.rect(
        rect,
        rect.height() / 2.0,
        colors.fill,
        egui::Stroke::new(1.0, colors.border),
        egui::StrokeKind::Inside,
    );
    let dot = egui::pos2(rect.left() + 1.0 + padding.x + DOT / 2.0, rect.center().y);
    painter.circle_filled(dot, DOT / 2.0, colors.dot);
    let at = egui::pos2(
        dot.x + DOT / 2.0 + GAP,
        rect.center().y - galley.size().y / 2.0,
    );
    painter.galley(at, galley, colors.text);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_each_type_by_its_group() {
        use DiagramTypeId as D;
        for (id, tone) in [
            (D::C4, TypeTone::Blue),
            (D::C4Model, TypeTone::Blue),
            (D::Conceptual, TypeTone::Blue),
            (D::HighLevelConceptual, TypeTone::Blue),
            (D::Flowchart, TypeTone::Yellow),
            (D::Sequence, TypeTone::Yellow),
            (D::Physical, TypeTone::Green),
            (D::DeployedComponent, TypeTone::Green),
        ] {
            assert_eq!(TypeTone::of(id), tone, "{id:?}");
        }
    }

    #[test]
    fn pills_text_reads_on_their_fill() {
        let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        for tone in [TypeTone::Blue, TypeTone::Yellow, TypeTone::Green] {
            for dark in [false, true] {
                let pill = tone.on_page(dark, 0);
                let ratio = hiero_core::color::contrast_ratio(&hex(pill.text), &hex(pill.fill));
                assert!(ratio >= 4.5, "{tone:?} dark {dark}: {ratio}");
            }
        }
    }

    #[test]
    fn pills_follow_the_accents_brightness_and_stay_readable() {
        use hiero_editor::theme::{BRIGHTNESS_STEPS, contrast};
        for tone in [TypeTone::Blue, TypeTone::Yellow, TypeTone::Green] {
            for dark in [false, true] {
                let page = tone.designed_on_page(dark);
                assert_eq!(tone.on_page(dark, 0), page);
                let header = tone.on_header(dark, 0);
                assert_eq!(header.text, tone.designed_on_header(dark).text);
                let ground = HeaderColors::new(dark, Color32::WHITE).background;
                let header_fill = ground.blend(header.fill);
                for steps in [BRIGHTNESS_STEPS, -BRIGHTNESS_STEPS] {
                    let shifted = tone.on_page(dark, steps);
                    assert_ne!(shifted.text, page.text, "{tone:?} {dark} {steps}");
                    assert_eq!(shifted.fill, page.fill);
                    assert!(contrast(shifted.text, page.fill) >= 4.5 - 1e-3);
                    let shifted = tone.on_header(dark, steps);
                    assert_ne!(shifted.text, header.text, "{tone:?} {dark} {steps}");
                    assert!(contrast(shifted.text, header_fill) >= 4.5 - 1e-3);
                    assert_eq!(shifted.border.a(), header.border.a());
                }
            }
        }
    }

    #[test]
    fn the_header_grid_is_burnt_orange_and_follows_the_brightness() {
        use hiero_editor::theme::{BRIGHTNESS_STEPS, Grounds, foregrounds_at};
        let line = |dark, steps| {
            grid::line_color(dark, &foregrounds_at(dark, steps, &Grounds::designed(dark)))
        };
        assert_eq!(line(false, 0), Color32::from_rgb(0x6e, 0x3d, 0x18));
        assert_eq!(line(true, 0), Color32::from_rgb(0x52, 0x2e, 0x12));
        assert_eq!(
            line(false, BRIGHTNESS_STEPS),
            Color32::from_rgb(0x99, 0x56, 0x24)
        );
        assert_eq!(
            line(true, BRIGHTNESS_STEPS),
            Color32::from_rgb(0x80, 0x44, 0x19)
        );
        let darker = line(false, -BRIGHTNESS_STEPS);
        assert!(darker.r() < 0x6e && darker.g() < 0x3d, "{darker:?}");
        // The crossings are a little nearer the rule's orange.
        let dot = grid::dot_color(false, line(false, 0));
        assert!(dot.r() > 0x6e && dot.r() < 0xe8, "{dot:?}");
    }

    #[test]
    fn the_header_grid_has_a_dot_where_its_lines_cross() {
        // Lines 20 points apart, and a dot at each crossing, across a 200 by 60 header.
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 60.0));
        let shapes = grid::shapes(rect, Color32::WHITE, Color32::RED);
        let dots = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Circle(_)))
            .count();
        let lines = shapes.len() - dots;
        assert!((15..25).contains(&lines), "{lines}");
        // About one a square: 200 × 60 / 20².
        assert!((25..40).contains(&dots), "{dots}");
    }

    #[test]
    fn darkens_the_header_rule_in_the_dark_theme() {
        assert_eq!(header_rule(false), Color32::from_rgb(0xe8, 0x83, 0x3a));
        assert_eq!(header_rule(true), Color32::from_rgb(0xb8, 0x5f, 0x22));
    }
}
