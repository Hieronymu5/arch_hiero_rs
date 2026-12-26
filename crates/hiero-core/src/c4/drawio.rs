//! Exporting C4 shapes to draw.io cells.

use super::{
    BOUNDARY_TEXT_BOTTOM, BROWSER_BAR, BUCKET_STENCIL, C4Shape, COMPONENT_TAB_HEIGHT,
    COMPONENT_TAB_TOPS, COMPONENT_TAB_WIDTH, CORNER_RADIUS, CYLINDER_RY, FOLDER_TAB_HEIGHT,
    MOBILE_CORNER, MOBILE_FRAME_END, MOBILE_FRAME_SIDE, PERSON_CIRCLE_RADIUS, PERSON_STENCIL,
    ROBOT_STENCIL, folder_tab_width, hexagon_point, pipe_rx,
};
use crate::export::drawio::{Style, cell, rect_attributes};
use crate::export::svg::escape_xml;
use crate::geometry::{Rect, round2};
use crate::look::{LookElement, NAME, PADDING_X};
use crate::model::LineWeight;

/// An element's text as draw.io HTML: the name in bold, then the type and description in
/// smaller text, each line break kept.
pub fn drawio_label(element: &LookElement) -> String {
    let mut out = format!("<b>{}</b>", escape_xml(&element.label));
    if let Some(t) = &element.look.type_line {
        out.push_str(&format!(
            r#"<br><span style="font-size: 11px">{}</span>"#,
            escape_xml(t)
        ));
    }
    if let Some(d) = element
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        let lines: Vec<String> = d.lines().map(escape_xml).collect();
        out.push_str(&format!(
            r#"<br><span style="font-size: 13px">{}</span>"#,
            lines.join("<br>")
        ));
    }
    out
}

/// The draw.io cells for a C4 element at `left`, `top` in `parent`: its own cell, which
/// arrows attach to, then any details drawn over it as its children, such as a browser's bar.
pub fn drawio_cells(
    element: &LookElement,
    shape: C4Shape,
    (left, top): (f64, f64),
    parent: &str,
    border: &str,
    weight: LineWeight,
) -> Vec<String> {
    let look = &element.look;
    let rect = element.rect;
    let fill = if shape == C4Shape::Boundary {
        "none"
    } else {
        "#ffffff"
    };
    let c4 = Cells {
        element,
        shape,
        fill: look.fill.as_deref().unwrap_or(fill),
        border: look.border_color.as_deref().unwrap_or(border),
        weight,
    };
    let base = c4.base_style();
    // A person's text is in their box, a child drawn over their own cell.
    let person_box = shape.has_figure_circle().then(|| base.clone());
    let label = escape_xml(&drawio_label(element));
    let mut cells = vec![cell(
        element.id.as_str(),
        if person_box.is_some() { "" } else { &label },
        &c4.with_look(c4.shaped(base)).build(),
        parent,
        &rect_attributes(Rect::new(left, top, rect.width, rect.height)),
    )];
    match shape {
        C4Shape::Person | C4Shape::Robot => {
            cells.extend(person_box.map(|style| c4.person_box(style, &label)));
            cells.push(c4.person_figure());
        }
        C4Shape::Circle => cells.push(c4.circle()),
        C4Shape::MobilePortrait => cells.extend(c4.screen_and_button(true)),
        C4Shape::MobileLandscape => cells.extend(c4.screen_and_button(false)),
        C4Shape::Browser | C4Shape::Window => cells.extend(c4.bar()),
        C4Shape::Shell => {
            cells.extend(c4.bar());
            cells.push(c4.prompt(BROWSER_BAR));
        }
        C4Shape::Terminal => cells.push(c4.prompt(0.0)),
        C4Shape::Component => cells.extend(c4.tabs()),
        _ => {}
    }
    // Over the shape's details, such as a person's box.
    if let Some(icon) = &look.icon {
        cells.push(c4.icon(icon));
    }
    cells
}

/// An element whose cells are being made, and what it's drawn in.
struct Cells<'a> {
    element: &'a LookElement,
    shape: C4Shape,
    fill: &'a str,
    border: &'a str,
    weight: LineWeight,
}

fn rounded(style: Style) -> Style {
    style
        .set("rounded", 1)
        .set("absoluteArcSize", 1)
        .num("arcSize", CORNER_RADIUS * 2.0)
}

/// A detail filled with `color`, without a line.
fn solid(color: &str) -> Style {
    Style::new()
        .set("html", 1)
        .set("fillColor", color)
        .set("strokeColor", "none")
}

/// A detail's style: it's part of its element, so it doesn't take arrows or the pointer.
fn fixed(style: Style) -> Style {
    style
        .set("connectable", 0)
        .set("pointerEvents", 0)
        .set("resizable", 0)
}

impl Cells<'_> {
    /// Its area, from its own corner.
    fn own_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.element.rect.width, self.element.rect.height)
    }

    /// Where its text goes, from its own corner.
    fn text_area(&self) -> Rect {
        let has_icon = self.element.look.icon.is_some();
        self.shape.text_area_with_icon(self.own_rect(), has_icon)
    }

    /// The style every shape starts from: its colours, and its text in the shape's text area.
    fn base_style(&self) -> Style {
        let look = &self.element.look;
        let (rect, area) = (self.element.rect, self.text_area());
        Style::new()
            .set("html", 1)
            .set("whiteSpace", "wrap")
            .set("strokeColor", self.border)
            .num("strokeWidth", self.weight.width())
            .set("fillColor", self.fill)
            .set(
                "fontColor",
                look.text_color.as_deref().unwrap_or(crate::look::TEXT),
            )
            .num("fontSize", look.name_size.unwrap_or(NAME.size))
            .num("spacingLeft", area.x)
            .num("spacingRight", rect.width - area.right())
            .num("spacingTop", area.y)
            .num("spacingBottom", rect.height - area.bottom())
    }

    /// `style` as its own cell has it, drawn as draw.io's shape for it.
    fn shaped(&self, style: Style) -> Style {
        let rect = self.element.rect;
        let border = self.border;
        match self.shape {
            C4Shape::Box
            | C4Shape::Component
            | C4Shape::Browser
            | C4Shape::Terminal
            | C4Shape::Window
            | C4Shape::Shell => rounded(style),
            C4Shape::Square => style,
            C4Shape::Ellipse => style
                .set("shape", "ellipse")
                .set("perimeter", "ellipsePerimeter"),
            // Drawn by its circle, a detail on a cell of its own that holds its text and arrows.
            C4Shape::Circle => style.set("fillColor", "none").set("strokeColor", "none"),
            C4Shape::Diamond => style
                .set("shape", "rhombus")
                .set("perimeter", "rhombusPerimeter"),
            // The frame is the cell, in the border colour; the screen is a detail over it.
            C4Shape::MobilePortrait | C4Shape::MobileLandscape => style
                .set("rounded", 1)
                .set("absoluteArcSize", 1)
                .num("arcSize", MOBILE_CORNER * 2.0)
                .set("fillColor", border),
            C4Shape::Folder => style
                .set("shape", "folder")
                .set("tabPosition", "left")
                .num("tabWidth", folder_tab_width(rect.width))
                .num("tabHeight", FOLDER_TAB_HEIGHT),
            C4Shape::Cylinder => style
                .set("shape", "cylinder3")
                .set("boundedLbl", 1)
                .set("backgroundOutline", 1)
                .num("size", CYLINDER_RY),
            C4Shape::Bucket => style.set("shape", format!("stencil({BUCKET_STENCIL})")),
            // draw.io's cylinder turned so its top faces left; its text stays level. The turn leaves
            // the anchor points alone, or draw.io would turn the arrows' ends with it.
            C4Shape::Pipe => style
                .set("shape", "cylinder3")
                .set("direction", "north")
                .set("anchorPointDirection", 0)
                .set("boundedLbl", 1)
                .set("backgroundOutline", 1)
                .num("size", pipe_rx(rect)),
            C4Shape::Hexagon => style
                .set("shape", "hexagon")
                .set("perimeter", "hexagonPerimeter2")
                .set("fixedSize", 1)
                .num("size", round2(hexagon_point(rect))),
            // Nothing of its own: its box and circle are details on top of it.
            C4Shape::Person | C4Shape::Robot => {
                style.set("fillColor", "none").set("strokeColor", "none")
            }
            C4Shape::Boundary => rounded(style)
                .set("container", 1)
                .set("collapsible", 0)
                .set("align", "left")
                .set("verticalAlign", "bottom")
                .num("spacingLeft", PADDING_X)
                .num("spacingBottom", BOUNDARY_TEXT_BOTTOM),
        }
    }

    /// `style` with a dashed or dotted border, and how see-through it is: on its outline and
    /// its details.
    fn with_look(&self, mut style: Style) -> Style {
        let look = &self.element.look;
        if look.dashed || look.dotted {
            style = style.set("dashed", 1);
        }
        if look.dotted {
            style = style.set("dashPattern", "1 2");
        }
        match look.opacity.filter(|o| *o < 1.0) {
            Some(o) => style.num("opacity", round2(o * 100.0)),
            None => style,
        }
    }

    /// A part of it called `name`, at `rect` in it.
    fn detail(&self, name: &str, style: Style, rect: Rect) -> String {
        self.detail_saying(name, "", self.with_look(style), rect)
    }

    fn detail_saying(&self, name: &str, value: &str, style: Style, rect: Rect) -> String {
        let id = self.element.id.as_str();
        cell(
            &format!("{id}-{name}"),
            value,
            &fixed(style).build(),
            &escape_xml(id),
            &rect_attributes(rect),
        )
    }

    /// A line round a detail, as the element's own.
    fn outlined(&self, style: Style) -> Style {
        style
            .set("strokeColor", self.border)
            .num("strokeWidth", self.weight.width())
    }

    /// A person's box, which has their text.
    fn person_box(&self, style: Style, label: &str) -> String {
        let style = rounded(style)
            .set("verticalAlign", "top")
            .num("spacingTop", self.text_area().y);
        self.detail_saying("box", label, style, self.own_rect())
    }

    /// The circle with a person or a robot in it, or with nothing in it where an icon goes.
    fn person_figure(&self) -> String {
        let r = PERSON_CIRCLE_RADIUS;
        let figure = if self.element.look.icon.is_some() {
            Style::new()
                .set("html", 1)
                .set("shape", "ellipse")
                .set("fillColor", "#ffffff")
        } else {
            let stencil = if self.shape == C4Shape::Robot {
                ROBOT_STENCIL
            } else {
                PERSON_STENCIL
            };
            Style::new()
                .set("shape", format!("stencil({stencil})"))
                .set("html", 1)
                .set("fillColor", self.fill)
        };
        // Centred on the box's top edge, half of it above.
        let at = Rect::new(self.element.rect.width / 2.0 - r, -r, r * 2.0, r * 2.0);
        self.detail("figure", self.outlined(figure), at)
    }

    /// The circle, as large as fits.
    fn circle(&self) -> String {
        let Rect { width, height, .. } = self.element.rect;
        let r = width.min(height) / 2.0;
        let style = Style::new()
            .set("html", 1)
            .set("shape", "ellipse")
            .set("fillColor", self.fill);
        let at = Rect::new(width / 2.0 - r, height / 2.0 - r, r * 2.0, r * 2.0);
        self.detail("circle", self.outlined(style), at)
    }

    /// A phone's screen, and its button at the bottom, or on the right of one on its side.
    fn screen_and_button(&self, upright: bool) -> [String; 2] {
        let Rect { width, height, .. } = self.element.rect;
        let (side_x, side_y, button) = if upright {
            let y = height - MOBILE_FRAME_END / 2.0;
            (MOBILE_FRAME_SIDE, MOBILE_FRAME_END, (width / 2.0, y))
        } else {
            let x = width - MOBILE_FRAME_END / 2.0;
            (MOBILE_FRAME_END, MOBILE_FRAME_SIDE, (x, height / 2.0))
        };
        let screen = Style::new()
            .set("html", 1)
            .set("rounded", 1)
            .set("absoluteArcSize", 1)
            .set("arcSize", 6)
            .set("fillColor", self.fill)
            .set("strokeColor", "none");
        let screen_at = Rect::new(
            side_x,
            side_y,
            (width - side_x * 2.0).max(0.0),
            (height - side_y * 2.0).max(0.0),
        );
        [
            self.detail("screen", screen, screen_at),
            self.detail(
                "button",
                solid(self.fill).set("shape", "ellipse"),
                Rect::new(button.0 - 5.0, button.1 - 5.0, 10.0, 10.0),
            ),
        ]
    }

    /// A window's bar and its three dots, and a browser's address where there's room.
    fn bar(&self) -> Vec<String> {
        let width = self.element.rect.width;
        let bar = self.outlined(rounded(solid(self.border)));
        let mut cells = vec![self.detail("bar", bar, Rect::new(0.0, 0.0, width, BROWSER_BAR))];
        for (i, dx) in [10.0, 20.0, 30.0].into_iter().enumerate() {
            cells.push(self.detail(
                &format!("dot-{i}"),
                solid("#ffffff").set("shape", "ellipse"),
                Rect::new(dx - 3.5, BROWSER_BAR / 2.0 - 3.5, 7.0, 7.0),
            ));
        }
        if self.shape == C4Shape::Browser && width > 60.0 {
            cells.push(self.detail(
                "address",
                solid("#ffffff").set("rounded", 1).set("arcSize", 50),
                Rect::new(40.0, BROWSER_BAR / 2.0 - 4.5, width - 48.0, 9.0),
            ));
        }
        cells
    }

    /// A component's two tabs.
    fn tabs(&self) -> [String; 2] {
        let style = Style::new()
            .set("html", 1)
            .set("rounded", 1)
            .set("absoluteArcSize", 1)
            .set("arcSize", 4)
            .set("fillColor", self.fill);
        let style = self.outlined(style);
        let tab = |i: usize| {
            let left = -COMPONENT_TAB_WIDTH / 2.0;
            let top = COMPONENT_TAB_TOPS[i];
            let at = Rect::new(left, top, COMPONENT_TAB_WIDTH, COMPONENT_TAB_HEIGHT);
            self.detail(&format!("tab-{i}"), style.clone(), at)
        };
        [tab(0), tab(1)]
    }

    /// A terminal's or shell's prompt, under `top`.
    fn prompt(&self, top: f64) -> String {
        let style = Style::new()
            .set("text", 1)
            .set("html", 1)
            .set("fillColor", "none")
            .set("strokeColor", "none")
            .set("fontColor", self.border)
            .set("fontStyle", 1)
            .set("fontSize", 18)
            .set("align", "left")
            .set("verticalAlign", "top")
            .set("spacing", 0)
            .set("whiteSpace", "nowrap");
        let at = Rect::new(10.0, top + 4.0, 30.0, 24.0);
        self.detail_saying("prompt", "&amp;gt;_", self.with_look(style), at)
    }

    /// Its icon. draw.io takes a data URI without ";base64", as ";" ends a style's entry.
    fn icon(&self, uri: &str) -> String {
        let style = Style::new()
            .set("shape", "image")
            .set("image", uri.replace(";base64", ""))
            .set("imageAspect", 1)
            .set("html", 1);
        self.detail("icon", style, self.shape.icon_rect(self.own_rect()))
    }
}
