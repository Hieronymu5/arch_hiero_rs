//! A drawing as a tree of SVG-like shapes. Each diagram type builds one scene from its laid-out
//! content; the SVG export serialises it and the editor paints it, so they always agree.

use crate::geometry::{Point, Rect};
use crate::text::Weight;

/// What a shape is to the editor's dark canvas, which recolours it by this (see
/// [`crate::dark`]). Exports draw every shape in its own colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// A shape, line, or text, in its dark colour.
    #[default]
    Element,
    /// The paper's own colour, such as the gap a caption makes in its line.
    Paper,
    /// Its light colour on the dark canvas too, such as the white chip behind a logo, so a
    /// dark logo still shows.
    Light,
    /// Inverted in full, such as a state diagram's black start, drawn white.
    Inverse,
}

/// Fill and stroke, inherited from groups as in SVG. `None` inherits; a fill of `"none"`
/// means no fill.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paint {
    pub fill: Option<String>,
    /// How opaque a shape's fill is, from 0 to 1, its stroke staying solid, such as a physical
    /// overlay's. Unset inherits, and means opaque at the top.
    pub fill_opacity: Option<f64>,
    pub stroke: Option<String>,
    pub stroke_width: Option<f64>,
    /// Dash and gap lengths, such as `(8, 4)`.
    pub dash: Option<(f64, f64)>,
    /// How the dark canvas recolours it. Unset inherits, and means an element at the top.
    pub tone: Option<Tone>,
    /// How opaque a group is drawn, from 0 to 1, such as a C4 element that's see-through, its
    /// children together. Unset means opaque. Not inherited: the group applies it once.
    pub opacity: Option<f64>,
}

impl Paint {
    pub fn fill(color: impl Into<String>) -> Self {
        Self {
            fill: Some(color.into()),
            ..Self::default()
        }
    }

    pub fn stroke(color: impl Into<String>, width: f64) -> Self {
        Self {
            stroke: Some(color.into()),
            stroke_width: Some(width),
            ..Self::default()
        }
    }

    pub fn fill_stroke(fill: impl Into<String>, stroke: impl Into<String>, width: f64) -> Self {
        Self {
            fill: Some(fill.into()),
            stroke: Some(stroke.into()),
            stroke_width: Some(width),
            ..Self::default()
        }
    }

    pub fn dashed(mut self, dash: Option<(f64, f64)>) -> Self {
        self.dash = dash;
        self
    }

    /// This paint, its fill `opacity` opaque.
    pub fn fill_opacity(mut self, opacity: Option<f64>) -> Self {
        self.fill_opacity = opacity;
        self
    }

    /// This paint, recoloured on the dark canvas as `tone`.
    pub fn toned(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    /// This paint over `parent`: anything unset is inherited.
    pub fn over(&self, parent: &Paint) -> Paint {
        Paint {
            fill: self.fill.clone().or_else(|| parent.fill.clone()),
            fill_opacity: self.fill_opacity.or(parent.fill_opacity),
            stroke: self.stroke.clone().or_else(|| parent.stroke.clone()),
            stroke_width: self.stroke_width.or(parent.stroke_width),
            dash: self.dash.or(parent.dash),
            tone: self.tone.or(parent.tone),
            opacity: self.opacity,
        }
    }
}

/// How text lines up with its x.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// The head drawn at the end of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// An arrow's head: 12 px.
    Arrowhead,
    /// A lighter arrow's head, such as a physical diagram's: 10 px.
    SmallArrowhead,
    /// The small head of a return arrow: 6 px.
    ReturnArrowhead,
}

impl Marker {
    pub const fn size(self) -> f64 {
        match self {
            Self::Arrowhead => 12.0,
            Self::SmallArrowhead => 10.0,
            Self::ReturnArrowhead => 6.0,
        }
    }
}

/// A shape in a scene.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Rect {
        rect: Rect,
        /// Corner radius.
        rx: f64,
        paint: Paint,
    },
    Circle {
        center: Point,
        r: f64,
        paint: Paint,
    },
    Ellipse {
        center: Point,
        rx: f64,
        ry: f64,
        paint: Paint,
    },
    Line {
        from: Point,
        to: Point,
        paint: Paint,
        marker: Option<Marker>,
    },
    /// An SVG path, as its `d` attribute.
    Path {
        d: String,
        paint: Paint,
    },
    Text {
        /// x, and the baseline's y.
        at: Point,
        anchor: Anchor,
        size: f64,
        weight: Weight,
        text: String,
        /// The text colour. `None` inherits the scene's text colour.
        fill: Option<String>,
        /// An outline around the glyphs, drawn under them so text reads over lines.
        halo: Option<(String, f64)>,
    },
    /// A PNG image.
    Image {
        rect: Rect,
        png: &'static [u8],
    },
    /// An image as a Base64 data URI, such as a C4 element's icon: PNG, JPEG, GIF, WebP, or
    /// SVG.
    Icon {
        rect: Rect,
        uri: String,
    },
    Group {
        /// Moves the group's contents by this much.
        translate: Option<Point>,
        paint: Paint,
        children: Vec<Node>,
    },
}

impl Node {
    pub fn rect(rect: Rect, rx: f64, paint: Paint) -> Self {
        Self::Rect { rect, rx, paint }
    }

    pub fn line(from: Point, to: Point, paint: Paint) -> Self {
        Self::Line {
            from,
            to,
            paint,
            marker: None,
        }
    }

    pub fn path(d: impl Into<String>, paint: Paint) -> Self {
        Self::Path { d: d.into(), paint }
    }

    pub fn group(translate: Option<Point>, paint: Paint, children: Vec<Node>) -> Self {
        Self::Group {
            translate,
            paint,
            children,
        }
    }

    /// Text in the scene's text colour, or in `fill`.
    pub fn text(
        at: Point,
        anchor: Anchor,
        size: f64,
        weight: Weight,
        text: impl Into<String>,
    ) -> Self {
        Self::Text {
            at,
            anchor,
            size,
            weight,
            text: text.into(),
            fill: None,
            halo: None,
        }
    }
}

/// A drawing: its shapes, back to front, and the area its content covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub nodes: Vec<Node>,
    /// What the drawing covers, which exports crop to (plus a margin).
    pub bounds: Rect,
    /// The colour of text that doesn't set its own.
    pub text_color: String,
    /// The colour of arrowheads.
    pub marker_color: String,
    /// The paper behind the drawing.
    pub background: String,
}

impl Scene {
    /// The scene less what `common` draws too, shape for shape, such as what's left of a
    /// scene when what another scene shows as well is taken out: what's drawn only here.
    #[must_use]
    pub fn without(&self, common: &Scene) -> Scene {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for node in &common.nodes {
            *counts.entry(format!("{node:?}")).or_default() += 1;
        }
        let nodes = self
            .nodes
            .iter()
            .filter(|node| match counts.get_mut(&format!("{node:?}")) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    false
                }
                _ => true,
            })
            .cloned()
            .collect();
        Scene {
            nodes,
            ..self.clone_empty()
        }
    }

    /// The scene with nothing drawn, in its colours and bounds.
    pub fn clone_empty(&self) -> Scene {
        Scene {
            nodes: Vec::new(),
            bounds: self.bounds,
            text_color: self.text_color.clone(),
            marker_color: self.marker_color.clone(),
            background: self.background.clone(),
        }
    }
}

/// A piece of text in a scene, where it's drawn on the page, past any groups it's in.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedText {
    /// x, and the baseline's y.
    pub at: Point,
    pub anchor: Anchor,
    pub size: f64,
    pub weight: Weight,
    pub text: String,
}

impl PlacedText {
    /// The box the text takes: from a little above its capitals to a little below its
    /// baseline.
    pub fn rect(&self, measure: &dyn crate::text::MeasureText) -> Rect {
        let width = measure.width(&self.text, self.size, self.weight);
        let left = match self.anchor {
            Anchor::Start => self.at.x,
            Anchor::Middle => self.at.x - width / 2.0,
            Anchor::End => self.at.x - width,
        };
        Rect::new(left, self.at.y - self.size * 0.8, width, self.size)
    }
}

/// Every piece of text in `nodes`, where it's drawn.
pub fn placed_texts(nodes: &[Node]) -> Vec<PlacedText> {
    fn walk(nodes: &[Node], offset: Point, out: &mut Vec<PlacedText>) {
        for node in nodes {
            match node {
                Node::Text {
                    at,
                    anchor,
                    size,
                    weight,
                    text,
                    ..
                } => out.push(PlacedText {
                    at: Point::new(at.x + offset.x, at.y + offset.y),
                    anchor: *anchor,
                    size: *size,
                    weight: *weight,
                    text: text.clone(),
                }),
                Node::Group {
                    translate,
                    children,
                    ..
                } => {
                    let by = translate.unwrap_or_default();
                    walk(children, Point::new(offset.x + by.x, offset.y + by.y), out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, Point::default(), &mut out);
    out
}

/// The lines of `nodes` alone, `extra` wider, with no fills, text, or images: drawn over the
/// shapes, they thicken their outlines, such as a hovered element's.
pub fn outlines(nodes: &[Node], extra: f64) -> Vec<Node> {
    let outline = |paint: &Paint| Paint {
        fill: Some("none".into()),
        stroke_width: paint.stroke_width.map(|w| w + extra),
        ..paint.clone()
    };
    nodes
        .iter()
        .filter_map(|node| {
            Some(match node {
                Node::Rect { rect, rx, paint } => Node::Rect {
                    rect: *rect,
                    rx: *rx,
                    paint: outline(paint),
                },
                Node::Circle { center, r, paint } => Node::Circle {
                    center: *center,
                    r: *r,
                    paint: outline(paint),
                },
                Node::Ellipse {
                    center,
                    rx,
                    ry,
                    paint,
                } => Node::Ellipse {
                    center: *center,
                    rx: *rx,
                    ry: *ry,
                    paint: outline(paint),
                },
                Node::Line {
                    from,
                    to,
                    paint,
                    marker,
                } => Node::Line {
                    from: *from,
                    to: *to,
                    paint: outline(paint),
                    marker: *marker,
                },
                Node::Path { d, paint } => Node::Path {
                    d: d.clone(),
                    paint: outline(paint),
                },
                Node::Group {
                    translate,
                    paint,
                    children,
                } => Node::Group {
                    translate: *translate,
                    paint: outline(paint),
                    children: outlines(children, extra),
                },
                Node::Text { .. } | Node::Image { .. } | Node::Icon { .. } => return None,
            })
        })
        .collect()
}

/// The colour of the first text in `nodes`, such as an element's name, with `inherited` the
/// colour of text that sets none.
pub fn first_text_color(nodes: &[Node], inherited: &str) -> Option<String> {
    nodes.iter().find_map(|node| match node {
        Node::Text { fill, .. } => Some(fill.as_deref().unwrap_or(inherited).to_owned()),
        Node::Group {
            paint, children, ..
        } => first_text_color(children, paint.fill.as_deref().unwrap_or(inherited)),
        _ => None,
    })
}

/// One segment of a parsed path, in absolute coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Arc {
        rx: f64,
        ry: f64,
        rotation: f64,
        large: bool,
        sweep: bool,
        to: Point,
    },
    Close,
}

/// Parses an SVG path's `d` attribute: M, L, H, V, C, Q, A, and Z, absolute or relative.
pub fn parse_path(d: &str) -> Vec<Seg> {
    let mut tokens: Vec<Token> = Vec::new();
    let chars: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            tokens.push(Token::Cmd(c));
            i += 1;
        } else if c == '-' || c == '.' || c.is_ascii_digit() {
            let start = i;
            i += 1;
            let mut seen_dot = c == '.';
            while i < chars.len() {
                let n = chars[i];
                if n.is_ascii_digit() {
                    i += 1;
                } else if n == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if (n == 'e' || n == 'E') && i + 1 < chars.len() {
                    i += 1;
                    if chars[i] == '-' || chars[i] == '+' {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            let text: String = chars[start..i].iter().collect();
            tokens.push(Token::Num(text.parse().unwrap_or(0.0)));
        } else {
            i += 1;
        }
    }

    let mut segs = Vec::new();
    let mut pos = Point::default();
    let mut start = Point::default();
    let mut cmd = 'M';
    let mut t = 0;
    let num = |t: &mut usize| -> Option<f64> {
        match tokens.get(*t) {
            Some(Token::Num(n)) => {
                *t += 1;
                Some(*n)
            }
            _ => None,
        }
    };
    while t < tokens.len() {
        if let Token::Cmd(c) = tokens[t] {
            cmd = c;
            t += 1;
            if c == 'Z' || c == 'z' {
                segs.push(Seg::Close);
                pos = start;
                continue;
            }
        }
        let relative = cmd.is_ascii_lowercase();
        let base = if relative { pos } else { Point::default() };
        let pt = |x: f64, y: f64| Point::new(base.x + x, base.y + y);
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (Some(x), Some(y)) = (num(&mut t), num(&mut t)) else {
                    break;
                };
                pos = pt(x, y);
                start = pos;
                segs.push(Seg::Move(pos));
                // Further pairs are lines.
                cmd = if relative { 'l' } else { 'L' };
            }
            'L' => {
                let (Some(x), Some(y)) = (num(&mut t), num(&mut t)) else {
                    break;
                };
                pos = pt(x, y);
                segs.push(Seg::Line(pos));
            }
            'H' => {
                let Some(x) = num(&mut t) else { break };
                pos = Point::new(if relative { pos.x + x } else { x }, pos.y);
                segs.push(Seg::Line(pos));
            }
            'V' => {
                let Some(y) = num(&mut t) else { break };
                pos = Point::new(pos.x, if relative { pos.y + y } else { y });
                segs.push(Seg::Line(pos));
            }
            'C' => {
                let v: Vec<f64> = (0..6).filter_map(|_| num(&mut t)).collect();
                if v.len() < 6 {
                    break;
                }
                let (a, b, c) = (pt(v[0], v[1]), pt(v[2], v[3]), pt(v[4], v[5]));
                pos = c;
                segs.push(Seg::Cubic(a, b, c));
            }
            'Q' => {
                let v: Vec<f64> = (0..4).filter_map(|_| num(&mut t)).collect();
                if v.len() < 4 {
                    break;
                }
                let (a, b) = (pt(v[0], v[1]), pt(v[2], v[3]));
                pos = b;
                segs.push(Seg::Quad(a, b));
            }
            'A' => {
                let v: Vec<f64> = (0..7).filter_map(|_| num(&mut t)).collect();
                if v.len() < 7 {
                    break;
                }
                let to = pt(v[5], v[6]);
                segs.push(Seg::Arc {
                    rx: v[0],
                    ry: v[1],
                    rotation: v[2],
                    large: v[3] != 0.0,
                    sweep: v[4] != 0.0,
                    to,
                });
                pos = to;
            }
            _ => {
                t += 1;
            }
        }
    }
    segs
}

#[derive(Debug, Clone, Copy)]
enum Token {
    Cmd(char),
    Num(f64),
}

#[cfg(test)]
mod tests;
