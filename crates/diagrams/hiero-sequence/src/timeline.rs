//! Where a sequence diagram's lifelines, activations, messages, and notes go. The participants stand
//! in a row along the top (see `rules::arrange`); everything below them follows from their
//! places and the order of the messages, so it's worked out here, for the scene, the editor,
//! and the draw.io export alike.

use std::collections::HashMap;

use hiero_core::engine::{Conn, El, Engine, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::{ARROW_LABEL_SIZE, Shape, box_text_height, component_name_bottom};
use hiero_core::model::{ConnectionId, ElementId};
use hiero_core::palette::FillColors;
use hiero_core::palette::YELLOW;
use hiero_core::text::{MeasureText, TextStyle, Weight, wrap_text};

use crate::model::{
    BOX_SIZE, ComponentType, MessageKind, NotePlacement, ParticipantColor, Sequence, SequenceKind,
    SequenceMessage,
};

/// Where the row of participants starts: their tops, and the first one's left side.
pub const TOP: f64 = 40.0;
pub const LEFT: f64 = 40.0;
/// The least space between two participants side by side.
pub const GAP: f64 = 60.0;
/// From the bottom of the tallest participant to the first message.
pub const FIRST_MESSAGE: f64 = 60.0;
/// From one message to the next.
pub const STEP: f64 = 50.0;
/// How far a message to its own sender goes out to the side, and down before it comes back.
pub const SELF_WIDTH: f64 = 40.0;
pub const SELF_HEIGHT: f64 = 30.0;
/// How far the lifelines run on below the last message.
pub const TAIL: f64 = 40.0;
/// How long a lifeline is with no messages, below its participant.
pub const EMPTY_LIFELINE: f64 = 160.0;
/// How wide an activation, the bar on a lifeline while a call is being answered, is.
pub const BAR_WIDTH: f64 = 12.0;
/// How long an activation is at least.
pub const BAR_MIN: f64 = 20.0;
/// How far a message's text is above its line, to the text's baseline.
pub const LABEL_LIFT: f64 = 6.0;
/// The room kept on either side of a message's text between two lifelines.
pub const LABEL_MARGIN: f64 = 16.0;
/// The size and weight of a message's text.
pub const LABEL_SIZE: f64 = ARROW_LABEL_SIZE;
pub const LABEL_WEIGHT: Weight = Weight::Regular;
/// How far apart the baselines of a message's lines are.
pub const LABEL_LINE_HEIGHT: f64 = 16.0;

/// A message's text's lines, as typed: none when it has no text.
pub fn message_lines(label: Option<&str>) -> Vec<&str> {
    label
        .filter(|l| !l.is_empty())
        .map(|l| {
            l.split('\n')
                .map(|line| line.trim_end_matches('\r'))
                .collect()
        })
        .unwrap_or_default()
}

/// The width of a message's widest line.
pub fn widest_line(measure: &dyn MeasureText, label: Option<&str>) -> f64 {
    message_lines(label)
        .iter()
        .map(|line| measure.width(line, LABEL_SIZE, LABEL_WEIGHT))
        .fold(0.0, f64::max)
}
/// A note's width: at least, and at most before its text wraps, unless it spans participants
/// further apart.
pub const NOTE_MIN_WIDTH: f64 = 100.0;
pub const NOTE_MAX_WIDTH: f64 = 180.0;
/// The room round a note's text, and the height of each of its lines.
pub const NOTE_PADDING_X: f64 = 10.0;
pub const NOTE_PADDING_Y: f64 = 8.0;
pub const NOTE_LINE_HEIGHT: f64 = 16.0;
/// The size of a note's folded corner.
pub const NOTE_FOLD: f64 = 10.0;
/// From a lifeline to a note beside it.
pub const NOTE_SIDE_GAP: f64 = 14.0;
/// How far a note's top is above where a message would be, and from its bottom to the next.
const NOTE_RISE: f64 = 16.0;
const NOTE_GAP: f64 = 34.0;
/// How far past the participants' centres a note spanning them reaches, together.
const NOTE_SPAN_EXTRA: f64 = 60.0;
/// How far from a lifeline a note dragged there is still over it, rather than beside it.
const NOTE_OVER_HALF_WIDTH: f64 = 35.0;
/// The colours notes are drawn in.
pub const NOTE_COLORS: FillColors = YELLOW;

/// What a participant is drawn as.
pub fn head_shape(kind: SequenceKind, component_type: Option<ComponentType>) -> Shape {
    match (kind, component_type) {
        (SequenceKind::Actor, _) => Shape::Actor,
        (SequenceKind::Component, Some(ComponentType::Database)) => Shape::Database,
        (SequenceKind::Component, Some(ComponentType::Storage)) => Shape::Storage,
        _ => Shape::Box,
    }
}

/// The description a participant shows: a box's, when it has some text. A figure shows only
/// its name, so a component drawn as a database or storage keeps its description unseen.
pub fn shown_description(element: &El<Sequence>) -> Option<&str> {
    let shape = head_shape(element.kind, element.props.component_type);
    if is_figure(shape) {
        return None;
    }
    element
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
}

/// The space above and below a box's text.
pub const BOX_PADDING_Y: f64 = 10.0;
/// A box's height is a multiple of this, so a taller one stays on the grid.
const BOX_STEP: f64 = 20.0;

/// The height a participant `width` wide is drawn at, when its name and description need more
/// than its kind's: unset otherwise, and for a figure.
pub fn box_height(element: &El<Sequence>, width: f64, measure: &dyn MeasureText) -> Option<f64> {
    if is_figure(head_shape(element.kind, element.props.component_type)) {
        return None;
    }
    let text = box_text_height(
        &element.label,
        shown_description(element),
        width,
        measure,
        None,
        None,
    );
    let height = ((text + BOX_PADDING_Y * 2.0) / BOX_STEP).ceil() * BOX_STEP;
    (height > BOX_SIZE.height).then_some(height)
}

/// Whether a participant is drawn as a figure with its name under it.
pub fn is_figure(shape: Shape) -> bool {
    matches!(shape, Shape::Actor | Shape::Database | Shape::Storage)
}

/// The bottom of a participant as drawn: a figure's name can go on to a second line, below
/// its area.
pub fn head_bottom(eng: &Engine<Sequence>, element: &Laid<Sequence>) -> f64 {
    let shape = head_shape(element.el.kind, element.el.props.component_type);
    if is_figure(shape) {
        element.rect.bottom().max(component_name_bottom(
            element.rect,
            &element.el.label,
            shape,
            eng.measure(),
        ))
    } else {
        element.rect.bottom()
    }
}

/// A participant's line down the diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Lifeline {
    pub id: ElementId,
    pub x: f64,
    /// Where it starts, under its participant, and where it ends.
    pub top: f64,
    pub bottom: f64,
    pub colors: FillColors,
}

/// An activation: a bar on a lifeline from a call it receives to the answer it returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub participant: ElementId,
    pub rect: Rect,
    pub colors: FillColors,
}

/// A message as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub kind: Option<MessageKind>,
    pub label: Option<String>,
    /// Its line's ends. A message to its sender goes out to the side and back, from `from`
    /// down to `to`.
    pub from: Point,
    pub to: Point,
    pub to_self: bool,
}

impl Placed {
    /// The height it's drawn at: its line's, or where a message to itself leaves.
    pub fn y(&self) -> f64 {
        self.from.y
    }

    /// The loop of a message to its sender.
    pub fn self_loop(&self) -> Rect {
        Rect::new(self.from.x, self.from.y, SELF_WIDTH, SELF_HEIGHT)
    }

    /// Where its text goes: centred above a line, or beside a loop, as (x, baseline, whether
    /// it's centred).
    pub fn label_at(&self) -> (Point, bool) {
        if self.to_self {
            (
                Point::new(
                    self.from.x + SELF_WIDTH + LABEL_LIFT,
                    self.from.y + SELF_HEIGHT / 2.0 + LABEL_SIZE / 3.0,
                ),
                false,
            )
        } else {
            (
                Point::new(
                    f64::midpoint(self.from.x, self.to.x),
                    self.from.y - LABEL_LIFT,
                ),
                true,
            )
        }
    }

    /// Each line of its text and its baseline's start, or middle when centred, and whether
    /// they're centred: above a line, the last line where one line would be and the others
    /// above it; beside a loop, the lines centred on it.
    pub fn label_lines(&self) -> (Vec<(&str, Point)>, bool) {
        let (at, centred) = self.label_at();
        let lines = message_lines(self.label.as_deref());
        #[allow(clippy::cast_precision_loss, reason = "a few lines")]
        let rise = lines.len().saturating_sub(1) as f64 * LABEL_LINE_HEIGHT;
        let first = if self.to_self {
            at.y - rise / 2.0
        } else {
            at.y - rise
        };
        let placed = lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                #[allow(clippy::cast_precision_loss, reason = "a few lines")]
                let y = first + i as f64 * LABEL_LINE_HEIGHT;
                (line, Point::new(at.x, y))
            })
            .collect();
        (placed, centred)
    }

    /// The paper behind its text, as wide as its widest line, when it has text.
    pub fn label_box(&self, measure: &dyn MeasureText) -> Option<Rect> {
        let (lines, centred) = self.label_lines();
        let (first, last) = (lines.first()?.1, lines.last()?.1);
        let width = widest_line(measure, self.label.as_deref());
        let left = if centred {
            first.x - width / 2.0
        } else {
            first.x
        };
        Some(Rect::new(
            left - 2.0,
            first.y - LABEL_SIZE,
            width + 4.0,
            last.y - first.y + LABEL_SIZE + 4.0,
        ))
    }
}

/// A note as drawn: beside or over its participants.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedNote {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    pub placement: Option<NotePlacement>,
    pub label: Option<String>,
    /// Its text as wrapped to fit, each line.
    pub lines: Vec<String>,
    pub rect: Rect,
}

impl PlacedNote {
    /// Where each line's baseline is, its centre.
    pub fn line_at(&self, index: usize) -> Point {
        Point::new(
            self.rect.center().x,
            self.rect.y
                + NOTE_PADDING_Y
                + index as f64 * NOTE_LINE_HEIGHT
                + (NOTE_LINE_HEIGHT - LABEL_SIZE) / 2.0
                + LABEL_SIZE * 0.8,
        )
    }
}

/// Everything below the participants.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Timeline {
    pub lifelines: Vec<Lifeline>,
    pub bars: Vec<Bar>,
    pub messages: Vec<Placed>,
    pub notes: Vec<PlacedNote>,
}

impl Timeline {
    /// The lowest point drawn: the lifelines' ends.
    pub fn bottom(&self) -> f64 {
        self.lifelines.iter().map(|l| l.bottom).fold(0.0, f64::max)
    }

    pub fn message(&self, id: &ConnectionId) -> Option<&Placed> {
        self.messages.iter().find(|m| m.id == *id)
    }

    pub fn note(&self, id: &ConnectionId) -> Option<&PlacedNote> {
        self.notes.iter().find(|n| n.id == *id)
    }
}

/// A note's text as wrapped, and its box's width and height: at most `NOTE_MAX_WIDTH` wide
/// before its text wraps, or as wide as the participants it spans, `span` apart.
pub fn note_box(
    label: Option<&str>,
    span: Option<f64>,
    measure: &dyn MeasureText,
) -> (Vec<String>, f64, f64) {
    let widest_box = span.map_or(NOTE_MAX_WIDTH, |s| s.max(NOTE_MAX_WIDTH));
    let style = TextStyle::new(LABEL_SIZE, LABEL_WEIGHT, NOTE_LINE_HEIGHT, usize::MAX);
    let mut lines = wrap_text(
        label.unwrap_or_default(),
        widest_box - NOTE_PADDING_X * 2.0,
        style,
        measure,
    );
    if lines.is_empty() {
        lines.push(String::new());
    }
    let widest = lines
        .iter()
        .map(|l| measure.width(l, LABEL_SIZE, LABEL_WEIGHT))
        .fold(0.0, f64::max);
    let least = span.map_or(NOTE_MIN_WIDTH, |s| s.max(NOTE_MIN_WIDTH));
    let width = least.max((widest + NOTE_PADDING_X * 2.0 + NOTE_FOLD).ceil());
    let height = NOTE_PADDING_Y * 2.0 + lines.len() as f64 * NOTE_LINE_HEIGHT;
    (lines, width, height)
}

/// A note's box on its own, not spanning participants.
fn single_note_width(c: &Conn<Sequence>, measure: &dyn MeasureText) -> f64 {
    note_box(c.props.label.as_deref(), None, measure).1
}

/// The participant's colours.
pub fn colors_of(element: &Laid<Sequence>) -> FillColors {
    ParticipantColor::colors(element.el.props.color)
}

/// One participant's activations still open, innermost last, each its start and its place
/// in the stack.
#[derive(Default)]
struct Column {
    x: f64,
    open: Vec<f64>,
    /// The last height a message touched it at.
    last: f64,
}

impl Column {
    /// Where a message leaves or meets it: its line, or the side of its innermost activation
    /// facing `toward`.
    fn edge(&self, toward_right: bool) -> f64 {
        match self.open.len() {
            0 => self.x,
            depth => {
                let center = self.x + (depth - 1) as f64 * BAR_WIDTH / 2.0;
                if toward_right {
                    center + BAR_WIDTH / 2.0
                } else {
                    center - BAR_WIDTH / 2.0
                }
            }
        }
    }

    /// The bar a call starting at `start` makes, `depth` deep, ending at `end`.
    fn bar(&self, start: f64, depth: usize, end: f64) -> Rect {
        let center = self.x + depth as f64 * BAR_WIDTH / 2.0;
        Rect::new(
            center - BAR_WIDTH / 2.0,
            start,
            BAR_WIDTH,
            (end - start).max(BAR_MIN),
        )
    }
}

/// The diagram's lifelines, activations, messages, and notes, with the participants at
/// `layout`'s places and the messages and notes in the order of `messages`.
///
/// A call opens an activation on the participant it's sent to, which a return from that
/// participant closes; one never answered lasts until the last message or note on it.
/// Asynchronous messages, messages to the sender itself, and notes open none.
pub fn timeline(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    messages: &[Conn<Sequence>],
) -> Timeline {
    let participants: Vec<&Laid<Sequence>> = layout.iter().collect();
    let heads_bottom = participants
        .iter()
        .map(|p| head_bottom(eng, p))
        .fold(TOP, f64::max);
    let first = heads_bottom + FIRST_MESSAGE;
    let mut columns: HashMap<&ElementId, Column> = participants
        .iter()
        .map(|p| {
            (
                p.id(),
                Column {
                    x: p.rect.center().x,
                    open: Vec::new(),
                    last: first,
                },
            )
        })
        .collect();
    let mut bars: Vec<(ElementId, Rect)> = Vec::new();
    let mut placed = Vec::new();
    let mut notes = Vec::new();
    let mut y = first;
    let mut last = None;
    for c in messages {
        if !columns.contains_key(&c.source_id) || !columns.contains_key(&c.target_id) {
            continue;
        }
        let kind = c.props.kind;
        if kind == Some(MessageKind::Note) {
            let note = place_note(c, &columns, y, eng.measure());
            let bottom = note.rect.bottom();
            for end in [&c.source_id, &c.target_id] {
                let column = columns.get_mut(end).expect("checked");
                column.last = column.last.max(bottom);
            }
            notes.push(note);
            last = Some(bottom);
            y = bottom + NOTE_GAP;
            continue;
        }
        // A message of several lines is lower by its lines above the first, or, the first
        // message, by what of them doesn't fit in the room above it already.
        #[allow(clippy::cast_precision_loss, reason = "a few lines")]
        let more = message_lines(c.props.label.as_deref())
            .len()
            .saturating_sub(1) as f64
            * LABEL_LINE_HEIGHT;
        let lower = |extra: f64, y: &mut f64| {
            if last.is_some() {
                *y += extra;
            } else if extra > FIRST_MESSAGE - 24.0 {
                *y += extra - (FIRST_MESSAGE - 24.0);
            }
        };
        if c.source_id == c.target_id {
            // Beside a loop, the lines are centred on it: half of them are above.
            let extra = if more > 0.0 {
                ((more - LABEL_SIZE) / 2.0).max(0.0)
            } else {
                0.0
            };
            lower(extra, &mut y);
            let column = columns.get_mut(&c.source_id).expect("checked");
            let x = column.edge(true);
            column.last = y + SELF_HEIGHT;
            placed.push(place(
                c,
                Point::new(x, y),
                Point::new(x, y + SELF_HEIGHT),
                true,
            ));
            last = Some(y + SELF_HEIGHT);
            y += STEP + SELF_HEIGHT + extra;
            continue;
        }
        lower(more, &mut y);
        let (source_x, target_x) = (columns[&c.source_id].x, columns[&c.target_id].x);
        let rightward = target_x > source_x;
        let from = columns[&c.source_id].edge(rightward);
        if kind == Some(MessageKind::Return) {
            let column = columns.get_mut(&c.source_id).expect("checked");
            if let Some(start) = column.open.pop() {
                let depth = column.open.len();
                bars.push((c.source_id.clone(), column.bar(start, depth, y)));
            }
        }
        if kind.is_none() {
            columns.get_mut(&c.target_id).expect("checked").open.push(y);
        }
        let to = columns[&c.target_id].edge(!rightward);
        for end in [&c.source_id, &c.target_id] {
            columns.get_mut(end).expect("checked").last = y;
        }
        placed.push(place(c, Point::new(from, y), Point::new(to, y), false));
        last = Some(y);
        y += STEP;
    }
    // Calls never answered last until the last message to or from their participant.
    for p in &participants {
        let column = columns.get_mut(p.id()).expect("every participant");
        while let Some(start) = column.open.pop() {
            let depth = column.open.len();
            bars.push((p.id().clone(), column.bar(start, depth, column.last)));
        }
    }
    let bars_bottom = bars.iter().map(|(_, r)| r.bottom()).fold(0.0, f64::max);
    let bottom = match last {
        Some(last) => (last + TAIL).max(bars_bottom + TAIL / 2.0),
        None => heads_bottom + EMPTY_LIFELINE,
    };
    let colors: HashMap<&ElementId, FillColors> = participants
        .iter()
        .map(|p| (p.id(), colors_of(p)))
        .collect();
    // Outer activations first, so inner ones are drawn over them.
    bars.sort_by(|a, b| a.1.x.total_cmp(&b.1.x).then(a.1.y.total_cmp(&b.1.y)));
    Timeline {
        lifelines: participants
            .iter()
            .map(|p| Lifeline {
                id: p.id().clone(),
                x: p.rect.center().x,
                top: head_bottom(eng, p),
                bottom,
                colors: colors_of(p),
            })
            .collect(),
        bars: bars
            .into_iter()
            .map(|(id, rect)| Bar {
                colors: colors[&id],
                participant: id,
                rect,
            })
            .collect(),
        messages: placed,
        notes,
    }
}

/// A note `y` down: beside its source, over it, or over every participant from its source to
/// its target.
fn place_note(
    c: &Conn<Sequence>,
    columns: &HashMap<&ElementId, Column>,
    y: f64,
    measure: &dyn MeasureText,
) -> PlacedNote {
    let placement = c.props.note_placement;
    let (source, target) = (&columns[&c.source_id], &columns[&c.target_id]);
    let spanning = placement.is_none() && c.source_id != c.target_id;
    let (left, right) = (source.x.min(target.x), source.x.max(target.x));
    let span = spanning.then_some(right - left + NOTE_SPAN_EXTRA);
    let (lines, width, height) = note_box(c.props.label.as_deref(), span, measure);
    let x = match placement {
        Some(NotePlacement::Left) => source.edge(false) - NOTE_SIDE_GAP - width,
        Some(NotePlacement::Right) => source.edge(true) + NOTE_SIDE_GAP,
        None if spanning => f64::midpoint(left, right) - width / 2.0,
        None => source.x - width / 2.0,
    };
    PlacedNote {
        id: c.id.clone(),
        source_id: c.source_id.clone(),
        target_id: c.target_id.clone(),
        placement,
        label: c.props.label.clone(),
        lines,
        rect: Rect::new(x, y - NOTE_RISE, width, height),
    }
}

fn place(c: &Conn<Sequence>, from: Point, to: Point, to_self: bool) -> Placed {
    let SequenceMessage { kind, label, .. } = c.props.clone();
    Placed {
        id: c.id.clone(),
        source_id: c.source_id.clone(),
        target_id: c.target_id.clone(),
        kind,
        label,
        from,
        to,
        to_self,
    }
}

/// A message or note being dragged: where the pointer pressed it, and where it is now.
#[derive(Debug, Clone, Copy)]
pub struct Moving<'a> {
    pub id: &'a ConnectionId,
    pub start: Point,
    pub at: Point,
}

/// The messages and notes in time order, with `moving`'s moved to where it's being dragged:
/// before the first other one below that height, and a note beside or over the participants
/// it's dragged to.
pub fn ordered(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    moving: Option<Moving<'_>>,
) -> Vec<Conn<Sequence>> {
    let mut order: Vec<Conn<Sequence>> = eng.connections().to_vec();
    if let Some(moving) = moving
        && let Some(from) = order.iter().position(|c| c.id == *moving.id)
    {
        if let Some(moved) = note_dragged(eng, layout, moving) {
            order[from] = moved;
        }
        let index = index_at(eng, layout, &order, moving.id, moving.at.y);
        let moved = order.remove(from);
        order.insert(index.min(order.len()), moved);
    }
    order
}

/// The note `moving` with the participants and placement it's dragged to, or `None` for a
/// message.
pub fn note_dragged(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    moving: Moving<'_>,
) -> Option<Conn<Sequence>> {
    let note = eng.connection(moving.id).filter(|c| c.props.is_note())?;
    let drawn = timeline(eng, layout, eng.connections());
    let centre = drawn.note(moving.id)?.rect.center().x;
    let (source, target, placement) = note_place_at(
        centre + moving.at.x - moving.start.x,
        layout,
        span_count(layout, note),
    )?;
    let mut moved = note.clone();
    moved.source_id = source;
    moved.target_id = target;
    moved.props.note_placement = placement;
    Some(moved)
}

/// Where in the order of `messages` the message or note `id` goes when dragged to height `y`:
/// after every other one above it, a message by its line and a note by its middle.
pub fn index_at(
    eng: &Engine<Sequence>,
    layout: &[Laid<Sequence>],
    messages: &[Conn<Sequence>],
    id: &ConnectionId,
    y: f64,
) -> usize {
    let drawn = timeline(eng, layout, messages);
    let messages = drawn.messages.iter().map(|m| (&m.id, m.y()));
    let notes = drawn.notes.iter().map(|n| (&n.id, n.rect.center().y));
    messages
        .chain(notes)
        .filter(|(other, at)| *other != id && *at < y)
        .count()
}

/// The participants from left to right, by their centres.
fn row(layout: &[Laid<Sequence>]) -> Vec<&Laid<Sequence>> {
    let mut row: Vec<&Laid<Sequence>> = layout.iter().collect();
    row.sort_by(|a, b| a.rect.center().x.total_cmp(&b.rect.center().x));
    row
}

/// How many places along the row a note over several participants reaches past its first: 0
/// for a note on one.
pub fn span_count(layout: &[Laid<Sequence>], note: &Conn<Sequence>) -> usize {
    if note.props.note_placement.is_some() {
        return 0;
    }
    let row = row(layout);
    let place = |id: &ElementId| row.iter().position(|p| p.id() == id);
    match (place(&note.source_id), place(&note.target_id)) {
        (Some(a), Some(b)) => a.abs_diff(b),
        _ => 0,
    }
}

/// The participants and placement a note goes to when its middle is at `x`: beside or over the
/// nearest participant, or, for a note spanning `span` places, over the run of them whose
/// middle is nearest.
pub fn note_place_at(
    x: f64,
    layout: &[Laid<Sequence>],
    span: usize,
) -> Option<(ElementId, ElementId, Option<NotePlacement>)> {
    let row = row(layout);
    let centre = |p: &Laid<Sequence>| p.rect.center().x;
    if span > 0 && span < row.len() {
        let start = (0..row.len() - span).min_by(|&a, &b| {
            let off = |i: usize| (f64::midpoint(centre(row[i]), centre(row[i + span])) - x).abs();
            off(a).total_cmp(&off(b))
        })?;
        return Some((
            row[start].id().clone(),
            row[start + span].id().clone(),
            None,
        ));
    }
    let nearest = row
        .iter()
        .min_by(|a, b| (centre(a) - x).abs().total_cmp(&(centre(b) - x).abs()))?;
    let dx = x - centre(nearest);
    let placement = if dx < -NOTE_OVER_HALF_WIDTH {
        Some(NotePlacement::Left)
    } else if dx > NOTE_OVER_HALF_WIDTH {
        Some(NotePlacement::Right)
    } else {
        None
    };
    Some((nearest.id().clone(), nearest.id().clone(), placement))
}

/// The note one place to the left or right: left of, over, then right of each participant in
/// turn; a note over several moves along the row keeping its span. `None` at the row's end.
pub fn note_step(
    layout: &[Laid<Sequence>],
    note: &Conn<Sequence>,
    rightward: bool,
) -> Option<(ElementId, ElementId, Option<NotePlacement>)> {
    let row = row(layout);
    let place = |id: &ElementId| row.iter().position(|p| p.id() == id);
    let (source, target) = (place(&note.source_id)?, place(&note.target_id)?);
    let placement = note.props.note_placement;
    if placement.is_none() && source != target {
        let (low, high) = (source.min(target), source.max(target));
        let (low, high) = if rightward {
            (low + 1, high + 1)
        } else {
            (low.checked_sub(1)?, high - 1)
        };
        let high = row.get(high)?;
        return Some((row[low].id().clone(), high.id().clone(), None));
    }
    const SLOTS: [Option<NotePlacement>; 3] =
        [Some(NotePlacement::Left), None, Some(NotePlacement::Right)];
    let slot = source * 3 + SLOTS.iter().position(|p| *p == placement)?;
    let next = if rightward {
        slot + 1
    } else {
        slot.checked_sub(1)?
    };
    let participant = row.get(next / 3)?;
    Some((
        participant.id().clone(),
        participant.id().clone(),
        SLOTS[next % 3],
    ))
}

/// The note over its first participant and every one to the `end`th place along the row from
/// it, or `None` past the row's end or before its first.
pub fn note_spanning(
    layout: &[Laid<Sequence>],
    note: &Conn<Sequence>,
    wider: bool,
) -> Option<(ElementId, ElementId)> {
    let row = row(layout);
    let place = |id: &ElementId| row.iter().position(|p| p.id() == id);
    let (source, target) = (place(&note.source_id)?, place(&note.target_id)?);
    let (low, high) = (source.min(target), source.max(target));
    let high = if note.props.note_placement.is_some() {
        // A note beside one participant first goes over it, then spans.
        high + usize::from(wider)
    } else if wider {
        high + 1
    } else {
        high.checked_sub(1).filter(|h| *h >= low)?
    };
    Some((row[low].id().clone(), row.get(high)?.id().clone()))
}

/// How far apart the centres of two participants side by side must be for the text of the
/// messages between them, of the messages the left one sends itself, and of the notes beside
/// and over them, to fit.
pub fn room_for_text(eng: &Engine<Sequence>, left: &ElementId, right: &ElementId) -> f64 {
    let width = |c: &Conn<Sequence>| widest_line(eng.measure(), c.props.label.as_deref());
    eng.connections()
        .iter()
        .map(|c| {
            if c.props.is_note() {
                return note_room(eng, c, left, right);
            }
            let between = (c.source_id == *left && c.target_id == *right)
                || (c.source_id == *right && c.target_id == *left);
            if between {
                width(c) + LABEL_MARGIN * 2.0 + BAR_WIDTH
            } else if c.source_id == *left && c.target_id == *left {
                SELF_WIDTH + LABEL_LIFT + width(c) + LABEL_MARGIN + BAR_WIDTH
            } else {
                0.0
            }
        })
        .fold(0.0, f64::max)
}

/// The room a note needs between the participants `left` and `right`, side by side.
fn note_room(
    eng: &Engine<Sequence>,
    c: &Conn<Sequence>,
    left: &ElementId,
    right: &ElementId,
) -> f64 {
    let beside = || NOTE_SIDE_GAP + single_note_width(c, eng.measure()) + LABEL_MARGIN + BAR_WIDTH;
    match c.props.note_placement {
        Some(NotePlacement::Right) if c.source_id == *left => beside(),
        Some(NotePlacement::Left) if c.source_id == *right => beside(),
        None if c.source_id == c.target_id && (c.source_id == *left || c.source_id == *right) => {
            single_note_width(c, eng.measure()) / 2.0 + LABEL_MARGIN + BAR_WIDTH
        }
        _ => 0.0,
    }
}

/// How far right of the row's start the first participant's centre must be for the notes left
/// of it, or over it alone, to fit.
pub fn left_overhang(eng: &Engine<Sequence>, id: &ElementId) -> f64 {
    eng.connections()
        .iter()
        .filter(|c| c.props.is_note() && c.source_id == *id)
        .map(|c| match c.props.note_placement {
            Some(NotePlacement::Left) => {
                NOTE_SIDE_GAP + single_note_width(c, eng.measure()) + BAR_WIDTH / 2.0
            }
            None if c.target_id == *id => single_note_width(c, eng.measure()) / 2.0,
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}
