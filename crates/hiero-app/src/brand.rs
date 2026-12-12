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
    /// The theme and brightness pickers' borders and faces.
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
                control_face: Color32::from_white_alpha(15),
                accent,
                on_accent,
            }
        } else {
            Self {
                background: Color32::from_rgb(0x1c, 0x2d, 0x4a),
                text: Color32::from_rgb(0xf4, 0xf7, 0xfc),
                text_muted: Color32::from_rgb(0xb6, 0xc6, 0xdf),
                control_border: Color32::from_rgb(0x4e, 0x69, 0x94),
                control_face: Color32::from_white_alpha(20),
                accent,
                on_accent,
            }
        }
    }
}

/// The header's grid, a squared grid as the editor's line grid, turned to 110°.
pub mod grid {
    use egui::{Color32, Rect, Shape, Stroke, Vec2};

    /// How far apart its lines are.
    const SPACING: f32 = 20.0;
    /// The two ways its lines run across, as CSS gradient angles: clockwise from up.
    const ANGLES: [f32; 2] = [110.0, 20.0];

    /// Its lines' colour on the header of the theme `dark`, or light, whose `muted` text they're
    /// a faint shade of, at `share` of the way to as light, or as dark below 0, as the accent's
    /// brightness goes: from 16% of the text, as designed, to 8% and 26% (12%, 5%, and 22% in
    /// the dark theme).
    pub fn line_color(dark: bool, muted: Color32, share: f32) -> Color32 {
        let (base, least, most) = if dark {
            (0.12, 0.05, 0.22)
        } else {
            (0.16, 0.08, 0.26)
        };
        let opacity = if share >= 0.0 {
            base + share * (most - base)
        } else {
            base + share * (base - least)
        };
        muted.gamma_multiply(opacity)
    }

    /// Its lines across `rect`, 1 point wide in `color`; they run past it, so clip them to it.
    pub fn lines(rect: Rect, color: Color32) -> Vec<Shape> {
        let stroke = Stroke::new(1.0, color);
        let reach = rect.size().length();
        let mut shapes = Vec::new();
        for angle in ANGLES {
            let (sin, cos) = angle.to_radians().sin_cos();
            // The way the gradient runs, which the lines cross, and the way they run.
            let across = Vec2::new(sin, -cos);
            let along = Vec2::new(-across.y, across.x);
            let at = |p: egui::Pos2| p.to_vec2().dot(across);
            let corners = [
                rect.left_top(),
                rect.right_top(),
                rect.left_bottom(),
                rect.right_bottom(),
            ];
            let from = corners.iter().map(|c| at(*c)).fold(f32::INFINITY, f32::min);
            let to = corners
                .iter()
                .map(|c| at(*c))
                .fold(f32::NEG_INFINITY, f32::max);
            let mut t = (from / SPACING).floor() * SPACING;
            while t <= to {
                let through = rect.center() + across * (t - at(rect.center()));
                shapes.push(Shape::line_segment(
                    [through - along * reach, through + along * reach],
                    stroke,
                ));
                t += SPACING;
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
        let designed = self.designed_on_header();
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

    /// Its pill's colours on the header as designed, the same in both themes: calm,
    /// see-through shades.
    const fn designed_on_header(self) -> PillColors {
        let (r, g, b, fill, border, text, dot) = match self {
            Self::Blue => (
                108,
                178,
                255,
                41,
                107,
                [0x9f, 0xd0, 0xff],
                [0x7c, 0xc0, 0xff],
            ),
            Self::Yellow => (
                216,
                189,
                118,
                36,
                97,
                [0xd8, 0xbd, 0x76],
                [0xc9, 0xae, 0x66],
            ),
            Self::Green => (
                126,
                196,
                158,
                36,
                97,
                [0x7e, 0xc4, 0x9e],
                [0x6e, 0xb3, 0x8d],
            ),
        };
        PillColors {
            fill: Color32::from_rgba_unmultiplied_const(r, g, b, fill),
            border: Color32::from_rgba_unmultiplied_const(r, g, b, border),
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
                assert_eq!(header.text, tone.designed_on_header().text);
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
    fn the_header_grid_is_faint_and_follows_the_brightness() {
        let muted = Color32::from_rgb(0xb6, 0xc6, 0xdf);
        let alpha = |dark, share| grid::line_color(dark, muted, share).a();
        assert_eq!(alpha(false, 0.0), 41);
        assert_eq!(alpha(true, 0.0), 31);
        assert_eq!(alpha(false, 1.0), 66);
        assert_eq!(alpha(false, -1.0), 20);
        assert_eq!(alpha(true, -1.0), 13);
        // Two sets of lines, 20 points apart, across a 200 by 60 header.
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 60.0));
        let lines = grid::lines(rect, Color32::WHITE).len();
        assert!((15..25).contains(&lines), "{lines}");
    }

    #[test]
    fn darkens_the_header_rule_in_the_dark_theme() {
        assert_eq!(header_rule(false), Color32::from_rgb(0xe8, 0x83, 0x3a));
        assert_eq!(header_rule(true), Color32::from_rgb(0xb8, 0x5f, 0x22));
    }
}
