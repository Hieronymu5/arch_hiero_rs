//! How elements and arrows are drawn, shared by the conceptual and physical diagrams: boxes,
//! clouds, regions, sections, and figures with their names, and arrows with their text and
//! boxes. Builds a [`Scene`]. A port of the prototype's `utils/diagram-svg.ts`.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use crate::archimate::{ArchimateFigure, RelationEnd, end_nodes};
use crate::arrow_jumps;
use crate::arrow_path::{ArrowGeometry, LinePieces, point_along_polyline, straight_line};
use crate::c4::{self, C4Shape};
use crate::color::readable_text;
use crate::figures::{
    self, CLOUD_DROP, CLOUD_TEXT_INSET, FIGURE_NAME_GAP, PhysicalFigure, actor, cloud_path,
    component, figure_rect,
};
use crate::flowchart::{self, FlowShape};
use crate::geometry::{Point, Rect, fmt_num, js_round, round2};
use crate::model::{ArrowPayload, ColorScheme, ConnectionId, ElementId, LineWeight};
use crate::name_size::{FittedText, fit_description};
use crate::routing::{
    Align, CONNECTOR_BOX_FONT_SIZE, CONNECTOR_BOX_HEIGHT, LabelPlacement, Vertical,
    box_text_position, connector_text_position, label_placement, label_placement_along,
    label_text_position, payload_icon_paths, payload_icon_placement, return_arrow_placement,
};
use crate::scene::{Anchor, Marker, Node, Paint, Scene, Tone};
use crate::text::{MeasureText, TextStyle, Weight, wrap_text};

/// The colours conceptual diagrams are drawn in, also the base the physical diagram's exports
/// draw over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagramColors {
    /// Fill of domains.
    pub domains: String,
    /// Fill of applications and actors that are people.
    pub applications: String,
    /// Fill of components: by default a quarter of the way from `applications` to `processes`.
    pub components: String,
    /// Fill of connector and transformation boxes on arrows, and of bots.
    pub connectors: String,
    /// Fill of entities and files, and of databases and storage.
    pub data: String,
    /// Fill of processes and jobs.
    pub processes: String,
    /// Borders of elements, figures, and the boxes on arrows.
    pub borders: String,
    /// Arrows: their lines and heads.
    pub lines: String,
    /// Sections' lines and names.
    pub section_names: String,
}

impl Default for DiagramColors {
    fn default() -> Self {
        Self {
            domains: "#f5f5f5".into(),
            applications: "#d0e6fb".into(),
            components: "#a1c6e9".into(),
            connectors: "#cfd4da".into(),
            data: "#ffe599".into(),
            processes: "#1466b3".into(),
            borders: "#1e1e1e".into(),
            lines: ARROWS.into(),
            section_names: "#0b3d91".into(),
        }
    }
}

impl ColorScheme for DiagramColors {
    const FIELDS: &'static [(&'static str, &'static str)] = &[
        ("domains", "Domains"),
        ("applications", "Applications and Actors"),
        ("components", "Components"),
        ("connectors", "Connectors, Transformations, and Bots"),
        ("data", "Entities, Files, Databases, and Storage"),
        ("processes", "Processes and Jobs"),
        ("borders", "Borders"),
        ("lines", "Lines"),
        ("sectionNames", "Section Names"),
    ];
}

/// The colour of arrows, their lines and heads, in every type of diagram.
pub const ARROWS: &str = "#333333";

/// The colours of the page behind a drawing, and of text that sets none.
pub const BACKGROUND: &str = "#ffffff";
pub const TEXT: &str = "#1b1f24";
pub const BOX_FILL: &str = "#ffffff";

/// Horizontal padding inside a box.
pub const PADDING_X: f64 = 10.0;

pub const NAME: TextStyle = TextStyle::new(16.0, Weight::Bold, 24.0, 2);
/// The name under a figure sits on a tighter line.
pub const FIGURE_NAME: TextStyle = NAME.with_line_height(20.0);
/// A physical figure's name, under it: smaller than a box's.
pub const PHYSICAL_FIGURE_NAME: TextStyle = TextStyle::new(13.0, Weight::Bold, 16.0, 2);
pub const CONTAINER_NAME: TextStyle = TextStyle::new(20.0, Weight::Bold, 26.0, 1);
/// A name in a container's bottom-left corner, such as a zone's, is smaller.
pub const CORNER_NAME: TextStyle = TextStyle::new(16.0, Weight::Bold, 21.0, 1);
pub const DESCRIPTION: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 3);
/// The space between a box's name and the description under it.
pub const DESCRIPTION_GAP: f64 = 2.0;
pub const SECTION_NAME: TextStyle = CONTAINER_NAME;
/// The gap between a section's name and its line on either side.
pub const SECTION_GAP: f64 = 8.0;
/// An arrow's text size.
pub const ARROW_LABEL_SIZE: f64 = 13.0;
/// The dots and gaps of an asynchronous C4 relationship's line.
pub const ASYNC_DASH: (f64, f64) = (2.0, 5.0);
/// The dots and gaps of an annotation's line.
pub const ANNOTATION_DASH: (f64, f64) = (2.0, 4.0);

/// What an element is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Box,
    Cloud,
    /// A filled box with its name as a header.
    Container,
    /// A line across, broken by the name on its middle, with a short line at each end.
    Section,
    /// A person or a bot, with the name underneath.
    Actor,
    /// A cylinder, with the name underneath.
    Database,
    /// A stack of drives, with the name underneath.
    Storage,
    /// A page with a folded corner, with the name underneath.
    File,
    /// One of the physical diagram's figures, with the name underneath.
    Physical(PhysicalFigure),
    /// One of the C4 model's shapes, with its text inside.
    C4(C4Shape),
    /// One of the flowchart's shapes, with its name inside.
    Flow(FlowShape),
    /// An ArchiMate 4 element, with its symbol in its corner and its name inside.
    Archimate(ArchimateFigure),
}

/// Where a container's name sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameAt {
    /// Centred along the top, such as a domain's: 8 px under it.
    TopCenter,
    /// In the top-left corner, such as a lane's: 4 px under its top, or in the middle of its
    /// `name_band`.
    TopLeft,
    /// As `TopLeft`, but centred across, such as a lane's whose title is centred.
    TopMiddle,
    /// As `TopLeft`, but in the top-right corner.
    TopRight,
    BottomLeft,
    /// Centred along the bottom, such as a domain's under what it holds.
    BottomCenter,
}

/// How an element looks, apart from its position, size, and text.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub shape: Shape,
    /// Puts a box's or cloud's text at the top, above what it holds.
    pub text_at_top: bool,
    /// Draws an actor as a bot.
    pub agent: bool,
    /// Draws an actor as a group: three people, or bots, one in front of two.
    pub group: bool,
    pub name_at: NameAt,
    /// The size of a container's, box's, or cloud's name, in pixels. Unset means the usual:
    /// 20 along a container's top or bottom, 16 in its corner or in a box or cloud.
    pub name_size: Option<f64>,
    /// The size of the description under its name, in pixels, such as one scaled from its
    /// name's size. Unset means the usual 13.
    pub description_size: Option<f64>,
    /// Square corners on a container.
    pub square: bool,
    /// Its border colour, such as a shade of its fill. Unset means the borders colour.
    pub border_color: Option<String>,
    pub dashed: bool,
    /// Draws its border dotted, such as a C4 element's that says so.
    pub dotted: bool,
    /// How opaque it's drawn, from 0 to 1, such as a C4 element that's see-through. Unset
    /// means opaque.
    pub opacity: Option<f64>,
    /// An icon, as a Base64 image data URI, such as a C4 element's.
    pub icon: Option<String>,
    /// Draws a container's border again over what it holds.
    pub outline_on_top: bool,
    /// How thick a container's border, and its outline drawn on top, are. Unset means the
    /// diagram's line weight.
    /// For a container named top-left, the header its name is centred in, such as a
    /// network's above its zones. Unset puts the name just under its top.
    pub name_band: Option<f64>,
    pub stroke_width: Option<f64>,
    /// Draws it after everything else, such as a firewall across two networks.
    pub on_top: bool,
    /// Its fill. Unset means white, or the domain colour for a container.
    pub fill: Option<String>,
    /// The colour of its text. Unset means the usual dark text.
    pub text_color: Option<String>,
    /// The colour of text inside a physical figure, such as a database's "PSQL", and of its
    /// details when it has no border colour. Unset means black.
    pub detail_color: Option<String>,
    /// Text on a physical figure, such as a database's "PSQL".
    pub figure_text: Option<String>,
    /// A box on the middle of a physical figure, such as a server's instance count.
    pub figure_badge: Option<ArrowTag>,
    /// A C4 element's type under its name, such as "[Container: Java]".
    pub type_line: Option<String>,
    /// A box's attribute rows, under its name and a line, such as a conceptual entity's
    /// while its diagram shows them. Empty means it draws none.
    pub attributes: Vec<crate::entity_attributes::EntityAttribute>,
}

impl Look {
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            text_at_top: false,
            agent: false,
            group: false,
            name_at: NameAt::TopCenter,
            name_size: None,
            description_size: None,
            square: false,
            border_color: None,
            dashed: false,
            dotted: false,
            opacity: None,
            icon: None,
            outline_on_top: false,
            stroke_width: None,
            name_band: None,
            on_top: false,
            fill: None,
            text_color: None,
            detail_color: None,
            figure_text: None,
            figure_badge: None,
            type_line: None,
            attributes: Vec::new(),
        }
    }
}

/// An element to draw, already laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct LookElement {
    pub id: ElementId,
    pub parent_id: Option<ElementId>,
    pub label: String,
    pub description: Option<String>,
    pub look: Look,
    pub rect: Rect,
}

/// A box of text in its own colours, such as an arrow's protocol and port or a figure's
/// instance count.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowTag {
    pub label: String,
    pub rect: Rect,
    pub fill: String,
    pub text_color: String,
    pub border: Option<String>,
    /// Its text's size. Unset means a connector box's, 12 px.
    pub font_size: Option<f64>,
    /// Its text's weight. Unset means semibold.
    pub font_weight: Option<Weight>,
    /// How thick its border is. Unset means the diagram's line weight.
    pub border_width: Option<f64>,
}

/// An arrow to draw, from one point to another.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArrowLook {
    pub from: Point,
    pub to: Point,
    pub dashed: bool,
    pub label: Option<String>,
    /// A small return arrow drawn beside the line, as a conceptual arrow that goes both ways.
    pub bidirectional: bool,
    /// What the arrow carries, drawn as an icon beside its start, opposite its text.
    pub payload: ArrowPayload,
    /// A full head at each end, as two arrows in opposite directions drawn on one line.
    pub two_heads: bool,
    /// A box between the arrow and its target, such as "API". The arrow ends at it.
    pub connector: Option<(String, Rect)>,
    /// With a connector, that it's on the line instead, this far along it from 0 at `from` to 1
    /// at `to`, where the arrow crosses into what holds its target. The arrow runs on through
    /// it to the target.
    pub connector_along: Option<f64>,
    /// A box on the middle of the line, such as "Map fields".
    pub transformation: Option<(String, Rect)>,
    pub tag: Option<ArrowTag>,
    /// Text on the middle of the line, over a gap in it, such as a C4 relationship's.
    pub caption: Option<Caption>,
    /// A dotted line with no head, such as a flowchart note's to what it's about.
    pub annotation: bool,
    /// A dotted line with its head, such as an asynchronous C4 relationship's.
    pub dotted: bool,
    /// The line's shape when it isn't straight from `from` to `to`: elbowed, curved, or bent
    /// through corners.
    pub geometry: Option<ArrowGeometry>,
    /// How thick its line is, and its head 10 px rather than 12, such as a physical diagram's
    /// arrows, as thick as the diagram's lines. Unset means 2 px.
    pub stroke_width: Option<f64>,
    /// How far along the line, from 0 at its start to 100 at its end, its text, caption, or tag
    /// has been moved, as Structurizr's relationship `position`. Unset, it's where the type puts
    /// it: text beside the start, a caption or tag on the middle.
    pub label_position: Option<u8>,
    /// How far along the line its transformation box has been moved; unset, the middle.
    pub transformation_position: Option<u8>,
    /// The shapes at its start and end in place of an arrowhead, such as an ArchiMate
    /// composition's diamond at its start. Unset, it has the usual head.
    pub ends: Option<(Option<RelationEnd>, Option<RelationEnd>)>,
    /// Text beside its start and end, such as an ArchiMate relationship's multiplicities,
    /// `1` and `0..*`.
    pub end_texts: (Option<String>, Option<String>),
    /// What it joins, and its kind, so arrows of one kind from or to the same element branch
    /// without jumping over each other. Unset, it jumps every arrow it crosses.
    pub join: Option<ArrowJoin>,
}

/// What an arrow joins, for leaving out the bridge jumps between arrows that branch: of one kind
/// and from the same source or to the same target, such as an elbowed composition's fan-out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArrowJoin {
    /// The arrow's id, for one that ends on another's line, which doesn't jump it either.
    pub id: String,
    pub source: String,
    pub target: String,
    /// Its kind, as the type tells them apart: arrows that branch must have the same.
    pub kind: String,
}

impl ArrowJoin {
    pub fn new(
        id: &ConnectionId,
        source: &ElementId,
        target: &ElementId,
        kind: impl Into<String>,
    ) -> Self {
        Self {
            id: id.to_string(),
            source: source.to_string(),
            target: target.to_string(),
            kind: kind.into(),
        }
    }

    /// Whether the lines of `self` and `other` hop over each other where they cross: not where
    /// one ends on the other, nor where they branch from the same source or to the same target
    /// with the same kind.
    pub fn bridges(&self, other: &Self) -> bool {
        let touches = self.source == other.id
            || self.target == other.id
            || other.source == self.id
            || other.target == self.id;
        let branches =
            self.kind == other.kind && (self.source == other.source || self.target == other.target);
        !touches && !branches
    }
}

/// An arrow's label that can be moved along its line: its text, caption, or tag, or a
/// conceptual arrow's transformation box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabelPart {
    Label,
    Transformation,
}

/// An arrow's text that can be typed in place on the canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowText {
    /// Its text, such as a conceptual arrow's or a sequence diagram message's.
    Label,
    /// The box between it and its target, such as "API".
    Connector,
    /// The box on its middle, such as "Map fields".
    Transformation,
    /// A C4 relationship's description.
    Description,
}

impl ArrowText {
    /// What it's called when it's said to have changed.
    pub fn name(self) -> &'static str {
        match self {
            Self::Label => "Arrow's text",
            Self::Connector => "Connector",
            Self::Transformation => "Transformation",
            Self::Description => "Relationship's description",
        }
    }

    /// Its key in the stored arrow, which names its field in the properties panel too.
    pub fn key(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::Connector => "connector",
            Self::Transformation => "transformation",
            Self::Description => "description",
        }
    }
}

/// The box `width` wide that text of `size` takes, written from `at` on its baseline, starting
/// there, ending there, or centred on it.
pub fn text_box(at: Point, width: f64, size: f64, anchor: Anchor) -> Rect {
    let left = match anchor {
        Anchor::Start => at.x,
        Anchor::Middle => at.x - width / 2.0,
        Anchor::End => at.x - width,
    };
    Rect::new(left, at.y - size * 0.8, width, size)
}

impl ArrowLook {
    /// A point the line heads towards as it leaves `from`, which the text and icons beside
    /// its start line up with.
    pub fn start_toward(&self) -> Point {
        self.geometry.as_ref().map_or(self.to, |g| g.start_toward)
    }

    /// Half way along the line, where a caption goes.
    pub fn middle(&self) -> Point {
        self.geometry.as_ref().map_or_else(
            || {
                Point::new(
                    f64::midpoint(self.from.x, self.to.x),
                    f64::midpoint(self.from.y, self.to.y),
                )
            },
            |g| g.midpoint,
        )
    }

    /// Points along the line, from `from` to `to`: its corners, or points along its curves.
    pub fn polyline(&self) -> Vec<Point> {
        self.geometry
            .as_ref()
            .map_or_else(|| vec![self.from, self.to], |g| g.polyline.clone())
    }

    /// The point `position` percent of the way along the line.
    pub fn point_at(&self, position: u8) -> Point {
        point_along_polyline(&self.polyline(), f64::from(position) / 100.0)
    }

    /// Where its caption is centred: where it's been moved to, or the middle.
    pub fn caption_at(&self) -> Point {
        self.label_position
            .map_or_else(|| self.middle(), |p| self.point_at(p))
    }

    /// Where its text goes: along the line where it's been moved to, or beside the start.
    pub fn label_place(&self) -> LabelPlacement {
        match self.label_position {
            Some(p) => label_placement_along(&self.polyline(), f64::from(p)),
            None => label_placement(self.from, self.start_toward()),
        }
    }

    /// The boxes of its labels that can be moved along it, by which they are: its text,
    /// caption, or tag, and its transformation box.
    pub fn label_rects(&self, measure: &dyn MeasureText) -> Vec<(LabelPart, Rect)> {
        let mut rects: Vec<(LabelPart, Rect)> = self
            .text_rects(measure)
            .into_iter()
            .filter_map(|(text, rect)| match text {
                ArrowText::Label | ArrowText::Description => Some((LabelPart::Label, rect)),
                ArrowText::Transformation => Some((LabelPart::Transformation, rect)),
                ArrowText::Connector => None,
            })
            .collect();
        rects.extend(self.tag.iter().map(|t| (LabelPart::Label, t.rect)));
        rects
    }

    /// Where the arrow's texts are drawn, each with the text it shows, so double-clicking one
    /// can type it in place.
    pub fn text_rects(&self, measure: &dyn MeasureText) -> Vec<(ArrowText, Rect)> {
        let mut rects = Vec::new();
        if let Some(label) = self.label.as_ref().filter(|l| !l.is_empty()) {
            let (x, align, lines) = label_text_lines(
                self.label_place(),
                ARROW_LABEL_SIZE,
                arrow_label_lines(label, measure),
            );
            let anchor = anchor_of(align);
            let boxes: Vec<Rect> = lines
                .iter()
                .map(|(line, y)| {
                    let width = measure.width(line, ARROW_LABEL_SIZE, Weight::Regular);
                    text_box(Point::new(x, *y), width, ARROW_LABEL_SIZE, anchor)
                })
                .collect();
            if let Some(first) = boxes.first() {
                let union = boxes.iter().fold(*first, |u, b| {
                    let (left, top) = (u.x.min(b.x), u.y.min(b.y));
                    let right = u.right().max(b.right());
                    let bottom = u.bottom().max(b.bottom());
                    Rect::new(left, top, right - left, bottom - top)
                });
                rects.push((ArrowText::Label, union));
            }
        }
        if let Some((_, rect)) = &self.connector {
            rects.push((ArrowText::Connector, *rect));
        }
        if let Some((_, rect)) = &self.transformation {
            rects.push((ArrowText::Transformation, *rect));
        }
        if let Some(caption) = &self.caption {
            rects.push((
                ArrowText::Description,
                caption.rect(self.caption_at(), measure),
            ));
        }
        rects
    }
}

/// Text centred on the middle of an arrow: lines of a description, and a technology in square
/// brackets under them in smaller text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Caption {
    pub lines: Vec<String>,
    pub technology: Option<String>,
    /// How much larger than usual its text is, such as on a compact C4 diagram: 1 normally.
    pub scale: f64,
}

/// A caption's description and its technology.
pub const CAPTION: TextStyle = TextStyle::new(13.0, Weight::Regular, 17.0, 3);
pub const CAPTION_TECHNOLOGY: TextStyle = TextStyle::new(11.0, Weight::Regular, 15.0, 1);
/// The most characters on a line of a caption's description: a longer one is split evenly.
pub const CAPTION_LINE_CHARS: usize = 20;
/// The space left and right, and above and below, a caption's text on the box behind it.
pub const CAPTION_MARGIN: (f64, f64) = (4.0, 2.0);

impl Caption {
    /// `text` split evenly into lines of at most [`CAPTION_LINE_CHARS`], with `technology`
    /// under it.
    pub fn new(text: Option<&str>, technology: Option<&str>) -> Self {
        Self {
            lines: text
                .filter(|t| !t.trim().is_empty())
                .map(|t| {
                    t.trim()
                        .lines()
                        .flat_map(|p| split_evenly(p, CAPTION_LINE_CHARS))
                        .collect()
                })
                .unwrap_or_default(),
            technology: technology
                .filter(|t| !t.trim().is_empty())
                .map(|t| format!("[{}]", t.trim())),
            scale: 1.0,
        }
    }

    /// The caption drawn `scale` times as large, such as on a compact C4 diagram.
    #[must_use]
    pub fn scaled(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }

    /// A style `self.scale` times as large, its size and line height rounded.
    fn sized(&self, style: TextStyle) -> TextStyle {
        if (self.scale - 1.0).abs() < f64::EPSILON {
            return style;
        }
        TextStyle::new(
            (style.size * self.scale).round(),
            style.weight,
            (style.line_height * self.scale).round(),
            style.max_lines,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.technology.is_none()
    }

    /// The caption's height.
    pub fn height(&self) -> f64 {
        self.lines.len() as f64 * self.sized(CAPTION).line_height
            + if self.technology.is_some() {
                self.sized(CAPTION_TECHNOLOGY).line_height
            } else {
                0.0
            }
    }

    /// The caption's lines and technology, each with its style.
    fn styled_lines(&self) -> impl Iterator<Item = (&String, TextStyle)> {
        let (caption, technology) = (self.sized(CAPTION), self.sized(CAPTION_TECHNOLOGY));
        let lines = self.lines.iter().map(move |l| (l, caption));
        let technology = self.technology.iter().map(move |t| (t, technology));
        lines.chain(technology)
    }

    /// The box the caption covers when centred on `middle`, with a margin round its text.
    pub fn rect(&self, middle: Point, measure: &dyn MeasureText) -> Rect {
        let width = self
            .styled_lines()
            .map(|(line, style)| measure.width(line, style.size, style.weight))
            .fold(0.0, f64::max)
            + CAPTION_MARGIN.0 * 2.0;
        let height = self.height() + CAPTION_MARGIN.1 * 2.0;
        Rect::new(
            round2(middle.x - width / 2.0),
            round2(middle.y - height / 2.0),
            round2(width),
            round2(height),
        )
    }

    /// The caption's lines centred on `middle`, on a box of `background` that hides the line
    /// under them.
    pub fn nodes(&self, middle: Point, background: &str, measure: &dyn MeasureText) -> Vec<Node> {
        let mut top = middle.y - self.height() / 2.0;
        let mut nodes = vec![Node::rect(
            self.rect(middle, measure),
            0.0,
            // A gap in the line, the colour of the paper behind it.
            Paint::fill(background).toned(Tone::Paper),
        )];
        for (line, style) in self.styled_lines() {
            let baseline = top + (style.line_height - style.size) / 2.0 + style.size * 0.8;
            nodes.push(Node::Text {
                at: Point::new(round2(middle.x), round2(baseline)),
                anchor: Anchor::Middle,
                size: style.size,
                weight: style.weight,
                text: line.clone(),
                fill: None,
                halo: None,
            });
            top += style.line_height;
        }
        nodes
    }
}

/// `text` split at spaces into the fewest lines of at most `max` characters, as even as they
/// can be: text a little over `max` is split in the middle. A word longer than `max` keeps a
/// line to itself.
fn split_evenly(text: &str, max: usize) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let length = |words: &[&str]| -> usize {
        words.iter().map(|w| w.chars().count()).sum::<usize>() + words.len().saturating_sub(1)
    };
    let mut rest = &words[..];
    let parts = length(rest).div_ceil(max).clamp(1, words.len().max(1));
    let mut lines = Vec::with_capacity(parts);
    for left in (2..=parts).rev() {
        // Break where this line comes closest to an even share of what's left, leaving a
        // word for each line after it.
        let share = length(rest) as f64 / left as f64;
        let take = (1..=rest.len() - (left - 1))
            .min_by(|&a, &b| {
                let off = |k: usize| (length(&rest[..k]) as f64 - share).abs();
                off(a).total_cmp(&off(b))
            })
            .unwrap_or(1);
        lines.push(rest[..take].join(" "));
        rest = &rest[take..];
    }
    lines.push(rest.join(" "));
    lines
}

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
fn component_figure_top(y: f64, shape: Shape) -> f64 {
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

/// Text lines anchored at `x`, the first line's box starting at `top`.
pub fn text_lines(
    lines: &[String],
    x: f64,
    top: f64,
    style: TextStyle,
    anchor: Anchor,
) -> Vec<Node> {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let baseline = top
                + i as f64 * style.line_height
                + (style.line_height - style.size) / 2.0
                + style.size * 0.8;
            Node::text(
                Point::new(x, round2(baseline)),
                anchor,
                style.size,
                style.weight,
                line.clone(),
            )
        })
        .collect()
}

/// Nodes in `color`, or in the scene's text colour when unset.
fn colored(nodes: Vec<Node>, color: Option<&String>) -> Vec<Node> {
    match color {
        Some(color) if !nodes.is_empty() => {
            vec![Node::group(None, Paint::fill(color.clone()), nodes)]
        }
        _ => nodes,
    }
}

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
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

fn component_figure(shape: Shape, agent: bool, group: bool) -> Vec<Node> {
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
fn figure_text(figure: PhysicalFigure, text: Option<&String>, color: &str) -> Vec<Node> {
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

/// A box of text with its label centred, as an arrow's tag, with corners of `radius` and its
/// border as thick as `weight`.
fn tag_nodes(tag: &ArrowTag, radius: f64, weight: LineWeight) -> [Node; 2] {
    let paint = match &tag.border {
        Some(border) => Paint::fill_stroke(
            tag.fill.clone(),
            border.clone(),
            tag.border_width.unwrap_or(weight.width()),
        ),
        None => Paint::fill(tag.fill.clone()),
    };
    [
        Node::rect(tag.rect, radius, paint),
        Node::Text {
            at: box_text_position(&tag.rect, tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE)),
            anchor: Anchor::Middle,
            size: tag.font_size.unwrap_or(CONNECTOR_BOX_FONT_SIZE),
            weight: tag.font_weight.unwrap_or(Weight::SemiBold),
            text: tag.label.clone(),
            fill: Some(tag.text_color.clone()),
            halo: None,
        },
    ]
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

/// The usual description style, or in its own `size`, on lines 1.3 times as tall.
pub fn description_style(size: Option<f64>) -> TextStyle {
    match size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.3).round(),
            ..DESCRIPTION
        },
        None => DESCRIPTION,
    }
}

/// The height of a box's name and the description under it, as `draw_element` draws them in
/// a box `width` wide: the name in bold on up to two lines, in its own `name_size` when it has
/// one, and the description in regular on up to three, in its own `description_size` when it
/// has one.
pub fn box_text_height(
    label: &str,
    description: Option<&str>,
    width: f64,
    measure: &dyn MeasureText,
    name_size: Option<f64>,
    description_size: Option<f64>,
) -> f64 {
    let text_width = width - PADDING_X * 2.0;
    // As `draw_element` sets a name in its own size.
    let style = match name_size {
        Some(size) => TextStyle {
            size,
            line_height: (size * 1.5).round(),
            ..NAME
        },
        None => NAME,
    };
    let name = wrap_text(label, text_width, style, measure).len() as f64 * style.line_height;
    match description {
        Some(d) if !d.is_empty() => {
            let style = description_style(description_size);
            let lines = wrap_text(d, text_width, style, measure).len() as f64;
            name + DESCRIPTION_GAP + lines * style.line_height
        }
        _ => name,
    }
}

/// The nodes that draw one element, with lines as thick as `weight`.
pub fn draw_element(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let Rect {
        x,
        y,
        width,
        height,
    } = element.rect;
    let look = &element.look;
    let center_x = x + width / 2.0;
    let text_width = width - PADDING_X * 2.0;
    let border = look
        .border_color
        .clone()
        .unwrap_or_else(|| colors.borders.clone());

    match look.shape {
        Shape::Container => {
            let usual = if look.name_at == NameAt::BottomLeft {
                CORNER_NAME
            } else {
                CONTAINER_NAME
            };
            // A name in its own size keeps the usual spacing between lines.
            let style = match look.name_size {
                Some(size) => TextStyle {
                    size,
                    line_height: (size * 1.3).round(),
                    ..usual
                },
                None => usual,
            };
            let name = wrap_text(&element.label, text_width, style, measure);
            // Any description under the name, wrapped, in a smaller font if it needs more than
            // three lines.
            let description = container_description(
                element.description.as_deref(),
                width,
                measure,
                look.description_size,
            );
            let name_height = name.len() as f64 * style.line_height;
            let description_height = if description.lines.is_empty() {
                0.0
            } else {
                DESCRIPTION_GAP + description.height()
            };
            let bottom_top = y + height - 8.0 - name_height - description_height;
            let (text_x, top, anchor) = match look.name_at {
                NameAt::TopCenter => (center_x, y + 8.0, Anchor::Middle),
                NameAt::TopLeft | NameAt::TopMiddle | NameAt::TopRight => {
                    let top = look
                        .name_band
                        .map_or(y + 4.0, |band| y + ((band - name_height) / 2.0).max(4.0));
                    match look.name_at {
                        NameAt::TopMiddle => (center_x, top, Anchor::Middle),
                        NameAt::TopRight => (x + width - PADDING_X, top, Anchor::End),
                        _ => (x + PADDING_X, top, Anchor::Start),
                    }
                }
                NameAt::BottomLeft => (x + PADDING_X, bottom_top, Anchor::Start),
                NameAt::BottomCenter => (center_x, bottom_top, Anchor::Middle),
            };
            let mut text = text_lines(&name, text_x, top, style, anchor);
            text.extend(text_lines(
                &description.lines,
                text_x,
                top + name_height + DESCRIPTION_GAP,
                description.style,
                anchor,
            ));
            let mut nodes = vec![Node::rect(
                element.rect,
                if look.square { 0.0 } else { 6.0 },
                Paint::fill_stroke(
                    look.fill.clone().unwrap_or_else(|| colors.domains.clone()),
                    border.clone(),
                    look.stroke_width.unwrap_or(weight.width()),
                )
                .dashed(look.dashed.then_some((8.0, 4.0))),
            )];
            nodes.extend(colored(text, look.text_color.as_ref()));
            nodes
        }
        Shape::Section => draw_section(element, measure, colors, weight),
        Shape::C4(shape) => c4::draw(element, shape, measure, &colors.borders, weight),
        Shape::Flow(shape) => flowchart::draw(element, shape, measure, &colors.borders, weight),
        Shape::Archimate(figure) => {
            crate::archimate::draw(element, figure, measure, &colors.borders, weight)
        }
        Shape::Physical(figure) => {
            let size = figure.size();
            let name = wrap_text(&element.label, text_width, PHYSICAL_FIGURE_NAME, measure);
            let name_top = y + size.height + FIGURE_NAME_GAP;
            let detail = look
                .detail_color
                .clone()
                .unwrap_or_else(|| "#000000".into());
            // The shapes inside it in its border's colour; its text keeps the detail colour.
            let mut children =
                physical_figure(figure, look.border_color.as_ref().unwrap_or(&detail));
            children.extend(figure_text(figure, look.figure_text.as_ref(), &detail));
            let mut nodes = vec![Node::group(
                Some(Point::new(round2(center_x - size.width / 2.0), round2(y))),
                Paint::fill_stroke(
                    look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
                    border.clone(),
                    weight.width(),
                ),
                children,
            )];
            // No background, so whatever is behind the name, such as its zone, shows through.
            nodes.extend(colored(
                text_lines(
                    &name,
                    center_x,
                    name_top,
                    PHYSICAL_FIGURE_NAME,
                    Anchor::Middle,
                ),
                look.text_color.as_ref(),
            ));
            nodes
        }
        Shape::Actor | Shape::Database | Shape::Storage | Shape::File => {
            // The figure stays put and the name grows down, below the area when it takes two lines.
            let name = wrap_text(&element.label, text_width, FIGURE_NAME, measure);
            let top = component_figure_top(y, look.shape);
            let mut nodes = vec![Node::group(
                Some(Point::new(
                    round2(center_x - actor::WIDTH / 2.0),
                    round2(top),
                )),
                Paint::fill_stroke(
                    look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
                    border.clone(),
                    weight.width(),
                ),
                component_figure(look.shape, look.agent, look.group),
            )];
            nodes.extend(text_lines(
                &name,
                center_x,
                top + actor::HEIGHT + FIGURE_NAME_GAP,
                FIGURE_NAME,
                Anchor::Middle,
            ));
            nodes
        }
        Shape::Box if !look.attributes.is_empty() => {
            let paint = Paint::fill_stroke(
                look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
                border.clone(),
                weight.width(),
            );
            let (divider, text) =
                crate::entity_attributes::draw_rows(element, &look.attributes, &border, measure);
            let mut nodes = vec![Node::rect(element.rect, 6.0, paint), divider];
            nodes.extend(colored(text, look.text_color.as_ref()));
            nodes
        }
        Shape::Box | Shape::Cloud => {
            let cloud = look.shape == Shape::Cloud;
            let inner = if cloud {
                width * (1.0 - CLOUD_TEXT_INSET * 2.0)
            } else {
                text_width
            };
            // A name in its own size keeps the usual spacing between lines.
            let name_style = match look.name_size {
                Some(size) => TextStyle {
                    size,
                    line_height: (size * 1.5).round(),
                    ..NAME
                },
                None => NAME,
            };
            let name = wrap_text(&element.label, inner, name_style, measure);
            let description_style = description_style(look.description_size);
            let description = match element.description.as_deref() {
                Some(d) if !d.is_empty() => wrap_text(
                    d,
                    inner,
                    if look.text_at_top {
                        description_style.with_max_lines(1)
                    } else {
                        description_style
                    },
                    measure,
                ),
                _ => Vec::new(),
            };
            let gap = if description.is_empty() {
                0.0
            } else {
                DESCRIPTION_GAP
            };
            let content_height = name.len() as f64 * name_style.line_height
                + gap
                + description.len() as f64 * description_style.line_height;
            let top = if look.text_at_top {
                y + if cloud {
                    12.0 + height * CLOUD_DROP * 2.0
                } else {
                    6.0
                }
            } else {
                y + (height - content_height) / 2.0 + if cloud { height * CLOUD_DROP } else { 0.0 }
            };
            let paint = Paint::fill_stroke(
                look.fill.clone().unwrap_or_else(|| BOX_FILL.into()),
                border.clone(),
                weight.width(),
            );
            let outline = if cloud {
                Node::path(
                    cloud_path(r(x + 1.0, y + 1.0, width - 2.0, height - 2.0)),
                    paint,
                )
            } else {
                Node::rect(element.rect, 6.0, paint)
            };
            let mut text = text_lines(&name, center_x, top, name_style, Anchor::Middle);
            text.extend(text_lines(
                &description,
                center_x,
                top + name.len() as f64 * name_style.line_height + gap,
                description_style,
                Anchor::Middle,
            ));
            let mut nodes = vec![outline];
            nodes.extend(colored(text, look.text_color.as_ref()));
            nodes
        }
    }
}

/// A container's description, such as a domain's, as it's drawn under its name in a container
/// `width` wide: wrapped inside its padding to at most three lines, in a smaller font when it
/// needs more, and never cut short.
pub fn container_description(
    description: Option<&str>,
    width: f64,
    measure: &dyn MeasureText,
    size: Option<f64>,
) -> FittedText {
    fit_description(
        description,
        width - PADDING_X * 2.0,
        description_style(size),
        |size| (size * DESCRIPTION.line_height / DESCRIPTION.size).round(),
        measure,
    )
}

fn draw_section(
    element: &LookElement,
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let Rect {
        x,
        y,
        width,
        height,
    } = element.rect;
    let center_x = x + width / 2.0;
    let middle = y + height / 2.0;
    let line_width = weight.width();
    let left = x + line_width / 2.0;
    let right = x + width - line_width / 2.0;
    let name = wrap_text(
        &element.label,
        (width - SECTION_GAP * 4.0).max(0.0),
        SECTION_NAME,
        measure,
    )
    .into_iter()
    .next()
    .unwrap_or_default();
    let half = if name.is_empty() {
        0.0
    } else {
        measure.width(&name, SECTION_NAME.size, SECTION_NAME.weight) / 2.0 + SECTION_GAP
    };
    let f = |v: f64| fmt_num(round2(v));
    let d = format!(
        "M{} {}V{}M{} {}V{}M{} {}H{}M{} {}H{}",
        f(left),
        f(y + height / 4.0),
        f(y + height * 3.0 / 4.0),
        f(right),
        f(y + height / 4.0),
        f(y + height * 3.0 / 4.0),
        f(left),
        f(middle),
        f(center_x - half),
        f(center_x + half),
        f(middle),
        f(right)
    );
    let mut nodes = vec![Node::path(
        d,
        Paint {
            fill: Some("none".into()),
            // Its own colour when it has one, such as a conceptual section's name colour.
            stroke: Some(
                element
                    .look
                    .border_color
                    .clone()
                    .unwrap_or_else(|| colors.borders.clone()),
            ),
            stroke_width: Some(line_width),
            ..Paint::default()
        },
    )];
    let lines: Vec<String> = if name.is_empty() {
        Vec::new()
    } else {
        vec![name]
    };
    nodes.extend(colored(
        text_lines(
            &lines,
            center_x,
            middle - SECTION_NAME.line_height / 2.0,
            SECTION_NAME,
            Anchor::Middle,
        ),
        element.look.text_color.as_ref(),
    ));
    nodes
}

/// The area elements and arrows cover.
pub fn bounds_of(elements: &[LookElement], arrows: &[ArrowLook]) -> Rect {
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut add = |rect: &Rect| {
        xs.extend([rect.x, rect.right()]);
        ys.extend([rect.y, rect.bottom()]);
    };
    for e in elements {
        // A C4 person's or robot's circle stands half above its box.
        let above = match e.look.shape {
            Shape::C4(shape) if shape.has_figure_circle() => crate::c4::PERSON_CIRCLE_RADIUS,
            _ => 0.0,
        };
        add(&Rect::new(
            e.rect.x,
            e.rect.y - above,
            e.rect.width,
            e.rect.height + above,
        ));
    }
    for a in arrows {
        for rect in [
            a.connector.as_ref().map(|c| c.1),
            a.transformation.as_ref().map(|t| t.1),
            a.tag.as_ref().map(|t| t.rect),
        ]
        .into_iter()
        .flatten()
        {
            add(&rect);
        }
    }
    for a in arrows {
        xs.extend([a.from.x, a.to.x]);
        ys.extend([a.from.y, a.to.y]);
        if let Some(g) = &a.geometry {
            xs.extend([g.bounds.x, g.bounds.right()]);
            ys.extend([g.bounds.y, g.bounds.bottom()]);
        }
    }
    if xs.is_empty() {
        return Rect::default();
    }
    let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

/// Draws a diagram: elements in the order given (containers before their children), with
/// lines as thick as `weight`, then arrows with their text and boxes on top.
pub fn draw_diagram(
    elements: &[LookElement],
    arrows: &[ArrowLook],
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Scene {
    let mut nodes: Vec<Node> = Vec::new();
    for e in elements.iter().filter(|e| !e.look.on_top) {
        nodes.extend(draw_element(e, measure, colors, weight));
    }
    for e in elements.iter().filter(|e| e.look.outline_on_top) {
        nodes.push(Node::rect(
            e.rect,
            if e.look.square { 0.0 } else { 6.0 },
            Paint {
                fill: Some("none".into()),
                stroke: Some(colors.borders.clone()),
                stroke_width: Some(e.look.stroke_width.unwrap_or(weight.width())),
                ..Paint::default()
            },
        ));
    }
    for e in elements.iter().filter(|e| e.look.on_top) {
        nodes.extend(draw_element(e, measure, colors, weight));
    }
    nodes.extend(draw_arrows(elements, arrows, measure, colors, weight));
    Scene {
        nodes,
        bounds: bounds_of(elements, arrows),
        text_color: TEXT.into(),
        marker_color: colors.lines.clone(),
        background: BACKGROUND.into(),
    }
}

/// An elbowed or curved line, or one bent through corners: a path, with straight pieces at
/// its ends carrying its heads, a head at its end when `head`, and at its start too with
/// `both`.
pub fn routed_line(
    geometry: &ArrowGeometry,
    paint: &Paint,
    head: Option<Marker>,
    both: bool,
) -> Vec<Node> {
    let size = head.map_or(0.0, Marker::size);
    line_pieces(geometry.pieces(size, both), paint, head)
}

/// A line split as [`ArrowGeometry::pieces`] splits it, drawn: its path, then its heads.
fn line_pieces(pieces: LinePieces, paint: &Paint, head: Option<Marker>) -> Vec<Node> {
    let mut nodes = Vec::new();
    if !pieces.path.is_empty() {
        nodes.push(Node::path(
            pieces.path,
            Paint {
                fill: Some("none".into()),
                ..paint.clone()
            },
        ));
    }
    for (from, to) in [pieces.end_head, pieces.start_head].into_iter().flatten() {
        nodes.push(Node::Line {
            from: Point::new(round2(from.x), round2(from.y)),
            to: Point::new(round2(to.x), round2(to.y)),
            paint: paint.clone(),
            marker: head,
        });
    }
    nodes
}

/// The arrows' lines, return arrows, figure badges, boxes, tags, and text. The borders of the
/// boxes, tags, and badges are as thick as `weight`; the lines keep their width.
pub fn draw_arrows(
    elements: &[LookElement],
    arrows: &[ArrowLook],
    measure: &dyn MeasureText,
    colors: &DiagramColors,
    weight: LineWeight,
) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    // Where lines cross, one jumps over the other. A plain line is taken as straight.
    let lines: Vec<Cow<ArrowGeometry>> = arrows
        .iter()
        .map(|a| match &a.geometry {
            Some(g) => Cow::Borrowed(g),
            None => Cow::Owned(straight_line(a.from, a.to)),
        })
        .collect();
    let geometries: Vec<&ArrowGeometry> = lines.iter().map(AsRef::as_ref).collect();
    let jumps = arrow_jumps::crossings(&geometries, |i, j| {
        match (&arrows[i].join, &arrows[j].join) {
            (Some(a), Some(b)) => a.bridges(b),
            _ => true,
        }
    });
    for ((a, geometry_line), jumps) in arrows.iter().zip(&geometries).zip(&jumps) {
        let dash = if a.annotation {
            Some(ANNOTATION_DASH)
        } else if a.dotted {
            Some(ASYNC_DASH)
        } else {
            a.dashed.then_some((8.0, 4.0))
        };
        let paint = Paint::stroke(colors.lines.clone(), a.stroke_width.unwrap_or(2.0)).dashed(dash);
        let head = (!a.annotation && a.ends.is_none()).then_some(if a.stroke_width.is_some() {
            Marker::SmallArrowhead
        } else {
            Marker::Arrowhead
        });
        let line = |from: Point, to: Point| Node::Line {
            from: Point::new(round2(from.x), round2(from.y)),
            to: Point::new(round2(to.x), round2(to.y)),
            paint: paint.clone(),
            marker: head,
        };
        let size = head.map_or(0.0, Marker::size);
        if let Some(pieces) = arrow_jumps::jumped_pieces(geometry_line, jumps, size, a.two_heads) {
            nodes.extend(line_pieces(pieces, &paint, head));
        } else if let Some(geometry) = &a.geometry {
            nodes.extend(routed_line(geometry, &paint, head, a.two_heads));
        } else if a.two_heads {
            // Two halves from the middle, each with its head.
            let middle = Point::new(
                f64::midpoint(a.from.x, a.to.x),
                f64::midpoint(a.from.y, a.to.y),
            );
            nodes.push(line(middle, a.to));
            nodes.push(line(middle, a.from));
        } else {
            nodes.push(line(a.from, a.to));
        }
        // Shapes of its own at its ends, pointing out along the line where it ends.
        if let Some((start, end)) = a.ends {
            let points = &geometry_line.polyline;
            if let (Some(end), [.., toward, _]) = (end, points.as_slice()) {
                nodes.extend(end_nodes(end, a.to, *toward, &colors.lines));
            }
            if let (Some(start), [_, toward, ..]) = (start, points.as_slice()) {
                nodes.extend(end_nodes(start, a.from, *toward, &colors.lines));
            }
        }
    }
    for a in arrows.iter().filter(|a| a.bidirectional) {
        if let Some((from, to)) = return_arrow_placement(a.from, a.start_toward()) {
            nodes.push(Node::Line {
                from,
                to,
                paint: Paint::stroke(colors.lines.clone(), 1.5),
                marker: Some(Marker::ReturnArrowhead),
            });
        }
    }
    // Icons of what arrows carry, such as an e-mail's envelope, opposite their text.
    for a in arrows {
        if let Some(rect) =
            payload_icon_placement(a.from, a.start_toward(), a.payload, a.bidirectional)
        {
            let (outline, details) = payload_icon_paths(a.payload, rect);
            nodes.push(Node::Path {
                d: outline,
                paint: Paint::fill_stroke(BACKGROUND, colors.lines.clone(), 1.25),
            });
            // Stroked only: SVG fills a path with no fill in black.
            nodes.push(Node::Path {
                d: details,
                paint: Paint::fill_stroke("none", colors.lines.clone(), 1.25),
            });
        }
    }
    // Over the arrows, so they don't move to make room.
    for e in elements {
        if let (Some(badge), Shape::Physical(_)) = (&e.look.figure_badge, e.look.shape) {
            nodes.extend(tag_nodes(badge, badge.rect.height / 2.0, weight));
        }
    }
    let connector_text = readable_text(&colors.connectors);
    for (label, rect) in arrows
        .iter()
        .flat_map(|a| [a.connector.as_ref(), a.transformation.as_ref()])
        .flatten()
    {
        let text = connector_text_position(rect);
        nodes.push(Node::rect(
            *rect,
            3.0,
            Paint::fill_stroke(
                colors.connectors.clone(),
                colors.borders.clone(),
                weight.width(),
            ),
        ));
        nodes.push(Node::Text {
            at: text,
            anchor: Anchor::Middle,
            size: CONNECTOR_BOX_FONT_SIZE,
            weight: Weight::SemiBold,
            text: label.clone(),
            fill: Some(connector_text.into()),
            halo: None,
        });
    }
    for tag in arrows.iter().filter_map(|a| a.tag.as_ref()) {
        nodes.extend(tag_nodes(tag, 3.0, weight));
    }
    for a in arrows {
        let ends = [(&a.end_texts.0, true), (&a.end_texts.1, false)];
        for (text, start) in ends {
            let Some(text) = text.as_ref().filter(|t| !t.is_empty()) else {
                continue;
            };
            let polyline = a
                .geometry
                .as_ref()
                .map_or_else(|| vec![a.from, a.to], |g| g.polyline.clone());
            if let Some((at, anchor)) = crate::archimate::end_text_at(&polyline, start) {
                nodes.push(Node::Text {
                    at,
                    anchor,
                    size: ARROW_LABEL_SIZE,
                    weight: Weight::Regular,
                    text: text.clone(),
                    fill: None,
                    halo: Some((BACKGROUND.into(), 3.0)),
                });
            }
        }
        if let Some(caption) = &a.caption {
            nodes.extend(caption.nodes(a.caption_at(), BACKGROUND, measure));
        }
        let Some(label) = a.label.as_ref().filter(|l| !l.is_empty()) else {
            continue;
        };
        let (x, align, lines) = label_text_lines(
            a.label_place(),
            ARROW_LABEL_SIZE,
            arrow_label_lines(label, measure),
        );
        for (text, y) in lines {
            nodes.push(Node::Text {
                at: Point::new(round2(x), round2(y)),
                anchor: anchor_of(align),
                size: ARROW_LABEL_SIZE,
                weight: Weight::Regular,
                text,
                fill: None,
                halo: Some((BACKGROUND.into(), 3.0)),
            });
        }
    }
    nodes
}

/// How text aligned `align` to its anchor is written from it.
const fn anchor_of(align: Align) -> Anchor {
    match align {
        Align::Start => Anchor::Start,
        Align::Middle => Anchor::Middle,
        Align::End => Anchor::End,
    }
}

/// How wide an arrow's text runs before it wraps onto another line, and its lines' spacing.
pub const ARROW_LABEL_WRAP_WIDTH: f64 = 160.0;
pub const ARROW_LABEL_LINE_HEIGHT: f64 = 16.0;

/// An arrow's text, wrapped onto lines no wider than [`ARROW_LABEL_WRAP_WIDTH`], and at each
/// line break in it.
pub fn arrow_label_lines(label: &str, measure: &dyn MeasureText) -> Vec<String> {
    let style = TextStyle::new(
        ARROW_LABEL_SIZE,
        Weight::Regular,
        ARROW_LABEL_LINE_HEIGHT,
        usize::MAX,
    );
    wrap_text(label, ARROW_LABEL_WRAP_WIDTH, style, measure)
}

/// Where an arrow's text, wrapped into `lines`, is drawn at `placement`: its x, its alignment,
/// and each line with its baseline. The line nearest the arrow is where text of one line would
/// be, and the rest run away from the arrow: down from text hanging below its anchor, up from
/// text sitting above it.
pub fn label_text_lines(
    placement: LabelPlacement,
    font_size: f64,
    lines: Vec<String>,
) -> (f64, Align, Vec<(String, f64)>) {
    let (at, align) = label_text_position(placement, font_size);
    let count = lines.len().saturating_sub(1) as f64;
    let first = match placement.vertical {
        Vertical::Top => at.y,
        Vertical::Bottom => at.y - count * ARROW_LABEL_LINE_HEIGHT,
    };
    let lines = lines
        .into_iter()
        .enumerate()
        .map(|(i, text)| (text, first + i as f64 * ARROW_LABEL_LINE_HEIGHT))
        .collect();
    (at.x, align, lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::svg::scene_to_svg;
    use crate::text::EstimateText;

    /// Whether any line drawn for `arrows` hops over another.
    fn any_bridge(arrows: &[ArrowLook]) -> bool {
        draw_arrows(
            &[],
            arrows,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Medium,
        )
        .iter()
        .any(|n| matches!(n, Node::Path { d, .. } if d.contains(" A6 6")))
    }

    #[test]
    fn arrows_of_one_kind_branching_from_one_element_dont_jump_each_other() {
        let line = |from: (f64, f64), to: (f64, f64), id: &str, source: &str, kind: &str| {
            let (from, to) = (Point::new(from.0, from.1), Point::new(to.0, to.1));
            ArrowLook {
                from,
                to,
                join: Some(ArrowJoin::new(
                    &id.into(),
                    &source.into(),
                    &format!("{id}-target").as_str().into(),
                    kind,
                )),
                ..ArrowLook::default()
            }
        };
        let across = |source, kind| line((0.0, 100.0), (200.0, 100.0), "a", source, kind);
        let down = line((100.0, 0.0), (100.0, 200.0), "b", "hub", "composition");
        assert!(!any_bridge(&[across("hub", "composition"), down.clone()]));
        assert!(any_bridge(&[across("hub", "serving"), down.clone()]));
        assert!(any_bridge(&[across("other", "composition"), down.clone()]));
        // One that ends on the other's line doesn't jump it either.
        let mut onto = across("other", "serving");
        onto.join.as_mut().unwrap().target = "b".into();
        assert!(!any_bridge(&[onto, down.clone()]));
        // Without a join, an arrow jumps every arrow it crosses.
        let plain = ArrowLook {
            join: None,
            ..across("hub", "composition")
        };
        assert!(any_bridge(&[plain, down]));
    }

    #[test]
    fn long_arrow_text_wraps_onto_lines_running_away_from_the_arrow() {
        let text = "Checklist, itinerary, and clothing advice for the trip";
        let drawn = |to: Point| {
            let look = ArrowLook {
                from: Point::new(0.0, 0.0),
                to,
                label: Some(text.into()),
                ..ArrowLook::default()
            };
            let nodes = draw_arrows(
                &[],
                std::slice::from_ref(&look),
                &EstimateText,
                &DiagramColors::default(),
                LineWeight::Medium,
            );
            let lines: Vec<(String, f64)> = nodes
                .into_iter()
                .filter_map(|n| match n {
                    Node::Text { text, at, .. } => Some((text, at.y)),
                    _ => None,
                })
                .collect();
            (lines, look.text_rects(&EstimateText)[0].1)
        };
        // Down from text hanging below the start of a line going down.
        let (down, _) = drawn(Point::new(0.0, 300.0));
        assert!(down.len() > 1);
        let joined: Vec<&str> = down.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(joined.join(" "), text);
        assert!((down[1].1 - down[0].1 - ARROW_LABEL_LINE_HEIGHT).abs() < 1e-9);
        // Up from text above a line going right: the last line is nearest it, where one line
        // would be, and the box found for it covers every line.
        let (right, rect) = drawn(Point::new(300.0, 0.0));
        let last = right.last().unwrap().1;
        assert!(last < 0.0 && last > -10.0);
        assert!(right.windows(2).all(|w| w[1].1 > w[0].1));
        assert!(rect.y < right[0].1 - 8.0 && rect.bottom() > last);
    }

    #[test]
    fn an_arrows_texts_are_found_where_they_are_drawn() {
        let look = ArrowLook {
            from: Point::new(0.0, 0.0),
            to: Point::new(300.0, 0.0),
            label: Some("Build".into()),
            connector: Some(("API".into(), Rect::new(250.0, -10.0, 40.0, 20.0))),
            caption: Some(Caption::new(Some("Reads"), None)),
            ..ArrowLook::default()
        };
        let rects = look.text_rects(&EstimateText);
        let kinds: Vec<ArrowText> = rects.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            kinds,
            [
                ArrowText::Label,
                ArrowText::Connector,
                ArrowText::Description
            ]
        );
        // The text is drawn above the line, starting near its start.
        let label = rects[0].1;
        let (at, _) = label_text_position(label_placement(look.from, look.to), ARROW_LABEL_SIZE);
        assert!(label.contains_point(Point::new(at.x + 5.0, at.y - 4.0)));
        assert!(label.bottom() <= 0.0);
        // The caption is centred on the middle.
        assert!(rects[2].1.contains_point(Point::new(150.0, 0.0)));
    }

    #[test]
    fn moved_text_and_captions_sit_along_the_line() {
        use crate::arrow_path::{position_along_polyline, tangent_along_polyline};
        use crate::routing::label_placement_along;
        let p = Point::new;
        let look = ArrowLook {
            from: p(0.0, 0.0),
            to: p(300.0, 0.0),
            label: Some("Build".into()),
            caption: Some(Caption::new(Some("Reads"), None)),
            label_position: Some(25),
            ..ArrowLook::default()
        };
        // A quarter of the way along: the caption centred there, the text centred above it.
        assert_eq!(look.caption_at(), p(75.0, 0.0));
        let place = look.label_place();
        assert_eq!(
            (place.anchor, place.align, place.vertical),
            (p(75.0, -6.0), Align::Middle, Vertical::Bottom)
        );
        let rects = look.label_rects(&EstimateText);
        assert!(rects.iter().all(|(part, _)| *part == LabelPart::Label));
        assert!(rects[0].1.contains_point(p(75.0, -10.0)), "{rects:?}");
        assert!(rects[1].1.contains_point(p(75.0, 0.0)), "{rects:?}");
        // Unmoved, the text is beside the start and the caption on the middle.
        let unmoved = ArrowLook {
            label_position: None,
            ..look
        };
        assert_eq!(unmoved.caption_at(), p(150.0, 0.0));
        assert_eq!(unmoved.label_place().align, Align::Start);
        // Below a line going left; right of one going down; left of one going up.
        let left = label_placement_along(&[p(300.0, 0.0), p(0.0, 0.0)], 50.0);
        assert_eq!((left.anchor, left.vertical), (p(150.0, 6.0), Vertical::Top));
        let down = label_placement_along(&[p(0.0, 0.0), p(0.0, 200.0)], 50.0);
        assert_eq!((down.anchor, down.align), (p(6.0, 100.0), Align::Start));
        let up = label_placement_along(&[p(0.0, 200.0), p(0.0, 0.0)], 50.0);
        assert_eq!((up.anchor, up.align), (p(-6.0, 100.0), Align::End));
        // Along a bent line, it turns with it.
        let bent = [p(0.0, 0.0), p(100.0, 0.0), p(100.0, 100.0)];
        assert_eq!(tangent_along_polyline(&bent, 0.25), p(1.0, 0.0));
        assert_eq!(tangent_along_polyline(&bent, 0.75), p(0.0, 1.0));
        // Dragged, a label goes to the nearest point on the line, kept off its ends.
        assert_eq!(position_along_polyline(&bent, p(100.0, 40.0)), 70);
        assert_eq!(position_along_polyline(&bent, p(-50.0, 0.0)), 5);
        assert_eq!(position_along_polyline(&bent, p(100.0, 400.0)), 95);
    }

    #[test]
    fn a_caption_over_twenty_characters_is_split_evenly() {
        let lines = |t: &str| Caption::new(Some(t), None).lines;
        assert_eq!(lines("Views balances using"), ["Views balances using"]);
        assert_eq!(
            lines("Sends e-mails to customers"),
            ["Sends e-mails", "to customers"]
        );
        assert_eq!(
            lines("Reads from and writes to the main customer database"),
            ["Reads from and", "writes to the main", "customer database"]
        );
        assert_eq!(
            lines("Uses\nhttps://example.com/a-very-long-path"),
            ["Uses", "https://example.com/a-very-long-path"]
        );
        assert!(Caption::new(Some("  "), Some("SQL")).lines.is_empty());
    }

    fn element(shape: Shape, rect: Rect) -> LookElement {
        LookElement {
            id: "e".into(),
            parent_id: None,
            label: "Customer Portal".into(),
            description: Some("Self-service website".into()),
            look: Look::new(shape),
            rect,
        }
    }

    #[test]
    fn boxes_centre_their_text() {
        let nodes = draw_element(
            &element(Shape::Box, Rect::new(40.0, 40.0, 200.0, 100.0)),
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        let svg_scene = Scene {
            nodes,
            bounds: Rect::new(40.0, 40.0, 200.0, 100.0),
            text_color: TEXT.into(),
            marker_color: "#0066cc".into(),
            background: BACKGROUND.into(),
        };
        let svg = scene_to_svg("t", &svg_scene);
        assert!(svg.contains(r##"<rect x="40" y="40" width="200" height="100" rx="6" fill="#ffffff" stroke="#1e1e1e" stroke-width="2"/>"##));
        // Name on one line (15 chars × 8.8 = 132 ≤ 180), description under it.
        assert!(svg.contains(r#"<text x="140" y="85.3" text-anchor="middle" font-size="16" font-weight="700">Customer Portal</text>"#));
        assert!(svg.contains(r#"font-size="13" font-weight="400">Self-service website</text>"#));
    }

    /// The y of the first `<text>` at `x` in `svg`, and its font size.
    fn text_at(svg: &str, x: &str) -> (f64, String) {
        let prefix = format!(r#"<text x="{x}" y=""#);
        let start = svg.find(&prefix).expect("text at x") + prefix.len();
        let rest = &svg[start..];
        let y = rest[..rest.find('"').unwrap()].parse().unwrap();
        let size = &rest[rest.find(r#"font-size=""#).unwrap() + 11..];
        (y, size[..size.find('"').unwrap()].to_owned())
    }

    #[test]
    fn a_name_can_have_its_own_size_and_sit_along_a_containers_bottom() {
        let draw = |e: &LookElement| {
            let nodes = draw_element(
                e,
                &EstimateText,
                &DiagramColors::default(),
                LineWeight::Thick,
            );
            scene_to_svg(
                "t",
                &Scene {
                    nodes,
                    bounds: e.rect,
                    text_color: TEXT.into(),
                    marker_color: "#0066cc".into(),
                    background: BACKGROUND.into(),
                },
            )
        };
        let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
        domain.description = None;
        let (top, size) = text_at(&draw(&domain), "200");
        assert!(top < 40.0);
        assert_eq!(size, "20");
        domain.look.name_at = NameAt::BottomCenter;
        domain.look.name_size = Some(24.0);
        let (bottom, size) = text_at(&draw(&domain), "200");
        // Centred, a 31 px line above the 8 px under it.
        assert!((265.0..292.0).contains(&bottom), "{bottom}");
        assert_eq!(size, "24");
        let mut process = element(Shape::Box, Rect::new(0.0, 0.0, 200.0, 60.0));
        process.description = None;
        process.look.name_size = Some(12.0);
        assert_eq!(text_at(&draw(&process), "100").1, "12");
    }

    #[test]
    fn a_containers_description_sits_under_its_name() {
        let svg = |e: &LookElement| {
            let nodes = draw_element(
                e,
                &EstimateText,
                &DiagramColors::default(),
                LineWeight::Thick,
            );
            scene_to_svg(
                "t",
                &Scene {
                    nodes,
                    bounds: e.rect,
                    text_color: TEXT.into(),
                    marker_color: "#0066cc".into(),
                    background: BACKGROUND.into(),
                },
            )
        };
        let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
        domain.label = "Sales".into();
        // Wrapped to three lines at most, in a smaller font when it needs more, never cut.
        domain.description = Some("Orders\n\nB".into());
        let top = svg(&domain);
        assert!(top.contains(r#"<text x="200" y="27" text-anchor="middle" font-size="20" font-weight="700">Sales</text>"#), "{top}");
        assert!(top.contains(r#"<text x="200" y="48.4" text-anchor="middle" font-size="13" font-weight="400">Orders</text>"#));
        assert!(top.contains(r#"<text x="200" y="65.4" text-anchor="middle" font-size="13" font-weight="400">B</text>"#));
        // 40 words take four lines down to 11 px across the 380 px inside, and three at 10 px.
        domain.description = Some("word ".repeat(40));
        let small = svg(&domain);
        assert_eq!(
            small
                .matches(r#"font-size="10" font-weight="400">word"#)
                .count(),
            3,
            "{small}"
        );
        assert!(!small.contains('…'));
        assert_eq!(small.matches("word").count(), 40);
        // Along the bottom, the description is under the name, above the bottom edge.
        domain.look.name_at = NameAt::BottomCenter;
        domain.description = Some("Orders".into());
        let bottom = svg(&domain);
        let name = bottom.find(">Sales<").unwrap();
        let description = bottom.find(">Orders<").unwrap();
        assert!(name < description);
        let (name_y, _) = text_at(&bottom, "200");
        assert!((240.0..275.0).contains(&name_y), "{name_y}");
    }

    #[test]
    fn every_element_line_is_as_wide_as_the_weight_but_arrows_are_not() {
        let mut domain = element(Shape::Container, Rect::new(0.0, 0.0, 400.0, 300.0));
        domain.description = None;
        let app = element(Shape::Box, Rect::new(40.0, 60.0, 200.0, 100.0));
        let arrows = [ArrowLook {
            from: Point::new(100.0, 200.0),
            to: Point::new(300.0, 200.0),
            connector: Some(("API".into(), Rect::new(268.0, 190.0, 32.0, 20.0))),
            tag: Some(ArrowTag {
                label: "HTTPS:443".into(),
                rect: Rect::new(150.0, 190.0, 60.0, 20.0),
                fill: "#eeeeee".into(),
                text_color: "#000000".into(),
                border: Some("#333333".into()),
                font_size: None,
                font_weight: None,
                border_width: None,
            }),
            ..ArrowLook::default()
        }];
        for (weight, width) in [
            (LineWeight::Thin, "1"),
            (LineWeight::Medium, "1.5"),
            (LineWeight::Thick, "2"),
        ] {
            let svg = scene_to_svg(
                "t",
                &draw_diagram(
                    &[domain.clone(), app.clone()],
                    &arrows,
                    &EstimateText,
                    &DiagramColors::default(),
                    weight,
                ),
            );
            // The container, the box, and the box and tag on the arrow.
            for paint in [
                r##"fill="#f5f5f5" stroke="#1e1e1e""##,
                r##"fill="#ffffff" stroke="#1e1e1e""##,
                r##"fill="#cfd4da" stroke="#1e1e1e""##,
                r##"fill="#eeeeee" stroke="#333333""##,
            ] {
                let drawn = format!(r#"{paint} stroke-width="{width}""#);
                assert!(svg.contains(&drawn), "{drawn}");
            }
            assert!(svg.contains(r##"stroke="#333333" stroke-width="2""##));
        }
    }

    #[test]
    fn descriptions_keep_their_line_breaks() {
        let mut e = element(Shape::Box, Rect::new(40.0, 40.0, 200.0, 140.0));
        e.description = Some("Leads\nAccounts".into());
        let scene = draw_diagram(
            &[e],
            &[],
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        let svg = scene_to_svg("t", &scene);
        // Each line of the description on a line of its own, though both would fit on one.
        assert!(svg.contains(r#"font-size="13" font-weight="400">Leads</text>"#));
        assert!(svg.contains(r#"font-size="13" font-weight="400">Accounts</text>"#));
    }

    #[test]
    fn a_payload_icon_goes_beside_an_arrows_start_opposite_its_text() {
        let arrows = [ArrowLook {
            from: Point::new(0.0, 0.0),
            to: Point::new(200.0, 0.0),
            label: Some("Invoice".into()),
            payload: ArrowPayload::Email,
            ..ArrowLook::default()
        }];
        let scene = draw_diagram(
            &[],
            &arrows,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thin,
        );
        let svg = scene_to_svg("t", &scene);
        // Below a line going right, as the text is above it, filled white.
        let at = svg.find(r#"d="M3 5H19V16H3Z""#).expect("an envelope");
        let tag = &svg[svg[..at].rfind('<').unwrap()..at + svg[at..].find('>').unwrap()];
        assert!(tag.contains(r##"fill="#ffffff""##), "{tag}");
        let at = svg.find(r#"d="M3 5L11 11.6L19 5""#).expect("a flap");
        let tag = &svg[svg[..at].rfind('<').unwrap()..at + svg[at..].find('>').unwrap()];
        assert!(tag.contains(r#"fill="none""#), "{tag}");
    }

    #[test]
    fn arrows_get_heads_labels_and_boxes() {
        let arrows = [ArrowLook {
            from: Point::new(100.0, 50.0),
            to: Point::new(300.0, 50.0),
            label: Some("Orders".into()),
            bidirectional: true,
            transformation: Some(("Map".into(), Rect::new(184.0, 40.0, 32.0, 20.0))),
            ..ArrowLook::default()
        }];
        let scene = draw_diagram(
            &[],
            &arrows,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        let svg = scene_to_svg("t", &scene);
        assert!(svg.contains(r##"<line x1="100" y1="50" x2="300" y2="50" stroke="#333333" stroke-width="2" marker-end="url(#arrowhead)"/>"##));
        assert!(svg.contains(r#"marker-end="url(#return-arrowhead)""#));
        assert!(svg.contains(r##"stroke="#ffffff" stroke-width="3" stroke-linejoin="round" paint-order="stroke">Orders</text>"##));
        assert!(svg.contains(">Map</text>"));
    }

    #[test]
    fn two_headed_arrows_have_a_full_head_at_each_end() {
        let arrows = [ArrowLook {
            from: Point::new(100.0, 50.0),
            to: Point::new(300.0, 50.0),
            two_heads: true,
            ..ArrowLook::default()
        }];
        let scene = draw_diagram(
            &[],
            &arrows,
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        let svg = scene_to_svg("t", &scene);
        assert!(svg.contains(r#"<line x1="200" y1="50" x2="300" y2="50""#));
        assert!(svg.contains(r#"<line x1="200" y1="50" x2="100" y2="50""#));
        assert_eq!(svg.matches(r#"marker-end="url(#arrowhead)""#).count(), 2);
        assert!(!svg.contains("url(#return-arrowhead)"));
    }

    #[test]
    fn actors_stay_put_when_their_name_takes_two_lines() {
        let area = Rect::new(40.0, 40.0, 120.0, 80.0);
        let svg_of = |label: &str| {
            let mut e = element(Shape::Actor, area);
            e.label = label.into();
            let scene = draw_diagram(
                &[e],
                &[],
                &EstimateText,
                &DiagramColors::default(),
                LineWeight::Thick,
            );
            scene_to_svg("t", &scene)
        };
        // The figure starts 5px down the area, whatever the name's length.
        for label in ["Rep", "Customer Service Representative"] {
            assert!(
                svg_of(label).contains(r#"<g transform="translate(76 45)""#),
                "{label}"
            );
        }
        // A name on one line ends inside the area, one on two lines below it.
        let bottom = |label| component_name_bottom(area, label, Shape::Actor, &EstimateText);
        assert_eq!(bottom("Rep"), 115.0);
        assert_eq!(bottom("Customer Service Representative"), 135.0);
        // A database sits at the very top.
        assert_eq!(
            component_name_bottom(area, "Orders", Shape::Database, &EstimateText),
            110.0
        );
    }

    #[test]
    fn a_group_of_actors_stands_where_one_does_as_tall_as_one() {
        let area = Rect::new(40.0, 40.0, 120.0, 80.0);
        let svg_of = |agent: bool, group: bool| {
            let mut e = element(Shape::Actor, area);
            e.label = "Sales".into();
            e.look.agent = agent;
            e.look.group = group;
            let scene = draw_diagram(
                &[e],
                &[],
                &EstimateText,
                &DiagramColors::default(),
                LineWeight::Thick,
            );
            scene_to_svg("t", &scene)
        };
        let one = svg_of(false, false);
        let people = svg_of(false, true);
        // In the same place as one, with its name in the same place too.
        assert!(people.contains(r#"<g transform="translate(76 45)""#));
        let name = |svg: &str| svg[svg.find(">Sales<").unwrap() - 60..].to_owned();
        assert_eq!(name(&one), name(&people));
        // Three heads, the back left one scaled by 46/56 and centred on one actor.
        assert_eq!(one.matches("<circle").count(), 1);
        assert_eq!(people.matches("<circle").count(), 3);
        assert!(people.contains(r#"<circle cx="10.86" cy="9.86" r="8.21""#));
        // The front one's shoulders reach as low as one actor's.
        assert!(people.contains("M7.57 45.18 A16.43 16.43 0 0 1 40.43 45.18 Z"));
        // Three bots: a head and a body each, and an antenna.
        let bots = svg_of(true, true);
        let bot = svg_of(true, false);
        assert_eq!(
            bots.matches("<rect").count(),
            bot.matches("<rect").count() + 4
        );
        assert_eq!(bots.matches("<line").count(), 3);
        assert_eq!(bots.matches("<circle").count(), 3);
    }

    #[test]
    fn physical_figures_have_names_with_no_background() {
        let mut e = element(
            Shape::Physical(PhysicalFigure::DatabaseCylinder),
            Rect::new(40.0, 40.0, 120.0, 100.0),
        );
        e.label = "Orders".into();
        e.look.figure_text = Some("PSQL".into());
        let scene = draw_diagram(
            std::slice::from_ref(&e),
            &[],
            &EstimateText,
            &DiagramColors::default(),
            LineWeight::Thick,
        );
        let svg = scene_to_svg("t", &scene);
        assert!(svg.contains(r#"<g transform="translate(76 40)""#));
        assert!(svg.contains(">PSQL</text>"));
        // The figure is drawn in its group; there's no box behind the name.
        assert!(!scene.nodes.iter().any(|n| matches!(n, Node::Rect { .. })));
    }

    #[test]
    fn the_link_mark_sits_in_the_top_right_corner() {
        let Node::Group {
            translate, paint, ..
        } = link_mark(
            link_mark_corner(Rect::new(100.0, 50.0, 200.0, 80.0)),
            "#fff",
            false,
        )
        else {
            panic!("a group")
        };
        assert_eq!(translate, Some(Point::new(282.0, 56.0)));
        assert_eq!(paint.stroke.as_deref(), Some("#fff"));
        assert_eq!(paint.fill.as_deref(), Some("none"));
        assert_eq!(paint.stroke_width, Some(LINK_MARK_WIDTH));
    }

    #[test]
    fn a_bold_link_mark_has_thicker_lines() {
        let Node::Group { paint, .. } = link_mark(Point::new(0.0, 0.0), "#fff", true) else {
            panic!("a group")
        };
        assert_eq!(paint.stroke_width, Some(LINK_MARK_BOLD_WIDTH));
    }
}
