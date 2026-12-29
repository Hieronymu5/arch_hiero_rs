//! Types, colour schemes, text styles, and arrow captions for drawing diagrams.

use serde::{Deserialize, Serialize};

use crate::archimate::ArchimateFigure;
use crate::arrow_labels::{LabelPlacement, label_placement, label_placement_along};
use crate::arrow_path::{ArrowGeometry, point_along_polyline};
use crate::arrow_style::RelationEnd;
use crate::c4::C4Shape;
use crate::figures::PhysicalFigure;
use crate::flowchart::FlowShape;
use crate::geometry::{Point, Rect, round2};
use crate::model::{ArrowPayload, ColorScheme, ConnectionId, ElementId};
use crate::scene::{Anchor, Node, Paint, Tone};
use crate::text::{MeasureText, TextStyle, Weight};

use super::arrows::{anchor_of, arrow_label_lines, label_text_lines};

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
/// An icon in a container's top-left corner: how far in from its left and top it is, its size,
/// and where a name beside it starts and how far down it is.
pub const CONTAINER_ICON: Rect = Rect::new(8.0, 6.0, 24.0, 24.0);
pub const CONTAINER_ICON_NAME: Point = Point::new(40.0, 8.0);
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
    /// A database table: a band with its name in its fill, and its attributes in rows under it.
    Table,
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
    BottomRight,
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
    /// An icon, as a Base64 image data URI, such as a C4 element's, a physical diagram's icon,
    /// or the one in a zone's top-left corner.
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
    /// while its diagram shows them, or a table's. Empty means it draws none.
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
