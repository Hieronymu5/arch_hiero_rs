//! How Structurizr styles an element or relationship, and the nearest a C4 diagram has to it,
//! following the prototype's `style-resolver.ts`. Styles attach to tags. For each of an
//! element's tags in order, every style for that tag applies, in the order they're written,
//! those for the color scheme after those for both, each overriding what came before. Themes'
//! styles aren't in a workspace, so aren't applied.

use super::workspace::{
    ColorScheme, ElementStyle, RelationshipStyle, Routing as StructurizrRouting, Shape,
    ViewConfiguration,
};
use crate::arrow_path::Routing;

/// An element's or relationship's tags, in order, from Structurizr's comma-separated list.
pub fn tags_of(tags: Option<&str>) -> Vec<String> {
    tags.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Each of `src`'s fields that's set, over `dst`'s.
macro_rules! overlay {
    ($dst:ident, $src:ident, $($field:ident),+) => {
        $(if $src.$field.is_some() {
            $dst.$field.clone_from(&$src.$field);
        })+
    };
}

/// The style an element with `tags` has, in `scheme`. Its `tag`, `color_scheme`, and
/// `properties` are left empty.
pub fn element_style(
    configuration: Option<&ViewConfiguration>,
    tags: &[impl AsRef<str>],
    scheme: ColorScheme,
) -> ElementStyle {
    let styles = configuration
        .and_then(|c| c.styles.as_ref())
        .and_then(|s| s.elements.as_deref())
        .unwrap_or_default();
    let mut result = ElementStyle::default();
    for tag in tags {
        for for_scheme in [None, Some(scheme)] {
            for style in styles
                .iter()
                .filter(|s| s.tag == tag.as_ref() && s.color_scheme == for_scheme)
            {
                overlay!(
                    result,
                    style,
                    shape,
                    background,
                    stroke,
                    stroke_width,
                    color,
                    border,
                    opacity,
                    width,
                    height,
                    font_size,
                    icon,
                    icon_position,
                    metadata,
                    description
                );
            }
        }
    }
    result
}

/// The style a relationship with `tags` has, in `scheme`, as `element_style` works it out.
pub fn relationship_style(
    configuration: Option<&ViewConfiguration>,
    tags: &[impl AsRef<str>],
    scheme: ColorScheme,
) -> RelationshipStyle {
    let styles = configuration
        .and_then(|c| c.styles.as_ref())
        .and_then(|s| s.relationships.as_deref())
        .unwrap_or_default();
    let mut result = RelationshipStyle::default();
    for tag in tags {
        for for_scheme in [None, Some(scheme)] {
            for style in styles
                .iter()
                .filter(|s| s.tag == tag.as_ref() && s.color_scheme == for_scheme)
            {
                overlay!(
                    result,
                    style,
                    thickness,
                    color,
                    dashed,
                    style,
                    routing,
                    jump,
                    font_size,
                    width,
                    position,
                    opacity,
                    metadata,
                    description
                );
            }
        }
    }
    result
}

/// A Structurizr relationship's `position`, where its text sits along the line, as an arrow's
/// label position: a whole percentage, left out on the middle, which is Structurizr's own.
pub fn label_position(position: Option<f64>) -> Option<u8> {
    let position = position
        .filter(|p| p.is_finite())?
        .round()
        .clamp(0.0, 100.0);
    // From 0 to 100, so it fits.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 to 100"
    )]
    let position = position as u8;
    (position != 50).then_some(position)
}

/// A Structurizr routing as an arrow's: Orthogonal elbowed, Curved curved, and Direct, or none,
/// straight.
pub fn arrow_routing(routing: Option<StructurizrRouting>) -> Routing {
    match routing {
        Some(StructurizrRouting::Orthogonal) => Routing::Elbow,
        Some(StructurizrRouting::Curved) => Routing::Curved,
        Some(StructurizrRouting::Direct) | None => Routing::Straight,
    }
}

/// An arrow's routing as Structurizr's: none for a straight one, as that's Structurizr's own.
pub fn structurizr_routing(routing: Routing) -> Option<StructurizrRouting> {
    match routing {
        Routing::Elbow => Some(StructurizrRouting::Orthogonal),
        Routing::Curved => Some(StructurizrRouting::Curved),
        Routing::Straight => None,
    }
}

/// A color, `#rgb` or `#rrggbb`, as red, green, and blue, each from 0 to 1.
fn parse_hex(color: Option<&str>) -> Option<[f64; 3]> {
    let hex = color?.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let pairs: Vec<String> = match hex.len() {
        3 => hex.chars().map(|c| format!("{c}{c}")).collect(),
        6 => (0..3).map(|i| hex[i * 2..i * 2 + 2].to_owned()).collect(),
        _ => return None,
    };
    let mut rgb = [0.0; 3];
    for (part, pair) in rgb.iter_mut().zip(pairs) {
        *part = f64::from(u8::from_str_radix(&pair, 16).ok()?) / 255.0;
    }
    Some(rgb)
}

/// A color as files keep one: `#rrggbb` in lower case, or `None` for what isn't `#rgb` or
/// that.
pub fn hex_color(color: Option<&str>) -> Option<String> {
    let rgb = parse_hex(color)?;
    Some(format!(
        "#{}",
        rgb.iter()
            .map(|part| format!("{:02x}", (part * 255.0).round() as u8))
            .collect::<String>()
    ))
}

/// The C4 color nearest a background, or `None` for blue, the default, and for what isn't a
/// color of any of them: white, black, and near them. Grays are red: by Structurizr's custom,
/// as by C4's, a gray or a red element is outside the organization. Yellows count as orange.
pub fn nearest_c4_color(background: Option<&str>) -> Option<&'static str> {
    let [r, g, b] = parse_hex(background)?;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = f64::midpoint(max, min);
    if !(0.12..=0.9).contains(&lightness) {
        return None;
    }
    let delta = max - min;
    if delta == 0.0 {
        return Some("red");
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    if saturation < 0.15 {
        return Some("red");
    }
    let hue = if max == r {
        60.0 * (((g - b) / delta + 6.0) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    if !(15.0..330.0).contains(&hue) {
        Some("red")
    } else if hue < 70.0 {
        Some("orange")
    } else if hue < 170.0 {
        Some("green")
    } else {
        None
    }
}

/// The C4 container type a Structurizr shape is drawn as, or `None` for a box.
pub fn container_type_by_shape(shape: Shape) -> Option<&'static str> {
    Some(match shape {
        Shape::Cylinder => "database",
        Shape::Pipe => "queue",
        Shape::Bucket => "store",
        Shape::WebBrowser => "web-application",
        Shape::Folder => "static-content",
        Shape::Terminal => "backend",
        Shape::Hexagon => "service",
        _ => return None,
    })
}

/// The C4 element shape each of Structurizr's is drawn in: every one of them.
pub fn c4_shape_by_shape(shape: Shape) -> &'static str {
    match shape {
        Shape::Box => "square",
        Shape::RoundedBox => "box",
        Shape::Circle => "circle",
        Shape::Ellipse => "ellipse",
        Shape::Hexagon => "hexagon",
        Shape::Diamond => "diamond",
        Shape::Cylinder => "cylinder",
        Shape::Bucket => "bucket",
        Shape::Pipe => "pipe",
        Shape::Person => "person",
        Shape::Robot => "robot",
        Shape::Folder => "folder",
        Shape::WebBrowser => "browser",
        Shape::Window => "window",
        Shape::Terminal => "terminal",
        Shape::Shell => "shell",
        Shape::MobileDevicePortrait => "mobile-portrait",
        Shape::MobileDeviceLandscape => "mobile-landscape",
        Shape::Component => "component",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structurizr::workspace::Styles;

    #[test]
    fn styles_apply_in_tag_order_the_schemes_after_those_for_both() {
        let style = |tag: &str, scheme: Option<ColorScheme>, background: &str| ElementStyle {
            tag: tag.into(),
            color_scheme: scheme,
            background: Some(background.into()),
            ..ElementStyle::default()
        };
        let configuration = ViewConfiguration {
            styles: Some(Styles {
                elements: Some(vec![
                    style("Database", Some(ColorScheme::Light), "#333333"),
                    style("Database", None, "#222222"),
                    style("Element", None, "#111111"),
                ]),
                relationships: None,
            }),
            ..ViewConfiguration::default()
        };
        let of = |tags: &[&str]| {
            element_style(Some(&configuration), tags, ColorScheme::Light).background
        };
        assert_eq!(of(&["Element", "Database"]).as_deref(), Some("#333333"));
        assert_eq!(of(&["Database", "Element"]).as_deref(), Some("#111111"));
        let dark = element_style(Some(&configuration), &["Database"], ColorScheme::Dark);
        assert_eq!(dark.background.as_deref(), Some("#222222"));
    }

    #[test]
    fn colors_are_read_and_matched_to_c4s() {
        assert_eq!(hex_color(Some("#ABC")).as_deref(), Some("#aabbcc"));
        assert_eq!(hex_color(Some(" #08427B ")).as_deref(), Some("#08427b"));
        assert_eq!(hex_color(Some("blue")), None);
        assert_eq!(nearest_c4_color(Some("#08427b")), None);
        assert_eq!(nearest_c4_color(Some("#999999")), Some("red"));
        assert_eq!(nearest_c4_color(Some("#dd4444")), Some("red"));
        assert_eq!(nearest_c4_color(Some("#e6a23c")), Some("orange"));
        assert_eq!(nearest_c4_color(Some("#438dd5")), None);
        assert_eq!(nearest_c4_color(Some("#2e8b57")), Some("green"));
        assert_eq!(nearest_c4_color(Some("#ffffff")), None);
    }
}
