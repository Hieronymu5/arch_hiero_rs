//! The sequence diagram's rules: what a new diagram starts with, what a new message starts as,
//! and what can join what. What files hold is in `fields`, how the participants stand in a row and
//! change places in `row`, checking an edit in `edits`, and what screen readers hear in `spoken`.

use hiero_core::engine::{Conn, DiagramType, Dir, El, Engine, Laid, Placement};
use hiero_core::file_check::{DescriptionRule, Field};
use hiero_core::geometry::{Point, Rect, Size};
use hiero_core::model::{DiagramTypeId, Element, ElementId, KindInfo, NoColors};
use serde_json::{Map, Value};

use crate::model::{
    DESCRIPTION_MAX, MessageKind, PALETTE, Sequence, SequenceKind, SequenceMessage, SequenceProps,
};
use crate::timeline::{GAP, LEFT, TOP, timeline};

mod edits;
mod fields;
mod row;
mod spoken;

pub use edits::normalized_arrow;
use edits::{validate_arrow, validate_element};
use fields::{ARROW_FIELDS, check_file_arrow, file_fields};
pub use row::arrange;
pub(crate) use row::left_to_right;
use row::{natural_size, place_in_row, step_in_row, width_of};
use spoken::{arrow_added, kind_description, message_details};
pub use spoken::{arrow_title, entry_name, note_name};

type SEngine = Engine<Sequence>;

/// The participants a new diagram starts with: someone, and the application they use.
const STARTING: [(SequenceKind, &str); 2] = [
    (SequenceKind::Actor, "User"),
    (SequenceKind::Application, "Application"),
];

fn new_participant(eng: &mut SEngine, kind: SequenceKind, label: &str, x: f64) -> El<Sequence> {
    Element {
        id: ElementId(eng.new_id()),
        kind,
        label: label.to_owned(),
        description: None,
        parent_id: None,
        sub_diagram_id: None,
        tags: Vec::new(),
        props: SequenceProps::default(),
        width: None,
        height: None,
        x,
        y: TOP,
    }
}

impl DiagramType for Sequence {
    const PROPS_DOC: &'static str = crate::model::PROPS_DOC;
    const ID: DiagramTypeId = DiagramTypeId::Sequence;
    type Kind = SequenceKind;
    type Props = SequenceProps;
    type Arrow = SequenceMessage;
    type Colors = NoColors;

    const ARROW_FIELDS: &'static [Field] = ARROW_FIELDS;
    fn check_file_arrow(
        arrow: &Map<String, Value>,
        _subtype: Option<&str>,
        at: &str,
    ) -> Result<(), String> {
        check_file_arrow(arrow, at)
    }
    const REPEATED_ARROWS: bool = true;
    const SELF_ARROWS: bool = true;
    const ARROWS_ARRANGE: bool = true;
    const DESCRIPTION: DescriptionRule = DescriptionRule {
        max: DESCRIPTION_MAX,
        max_lines: None,
    };

    fn file_fields(kind: SequenceKind) -> &'static [Field] {
        file_fields(kind)
    }

    fn normalized_arrow(arrow: SequenceMessage) -> SequenceMessage {
        normalized_arrow(arrow)
    }

    fn palette() -> &'static [KindInfo<SequenceKind>] {
        &PALETTE
    }

    fn starting_elements(eng: &mut Engine<Self>) -> Vec<El<Self>> {
        let mut x = LEFT;
        let mut out = Vec::new();
        for (kind, label) in STARTING {
            let element = new_participant(eng, kind, label, x);
            x += width_of(&element) + GAP;
            out.push(element);
        }
        arrange(eng, out)
    }

    fn arrange(eng: &Engine<Self>, elements: Vec<El<Self>>) -> Vec<El<Self>> {
        arrange(eng, elements)
    }

    fn natural_size(
        element: &El<Self>,
        info: &'static KindInfo<SequenceKind>,
        _measure: &dyn hiero_core::text::MeasureText,
    ) -> Size {
        natural_size(element, info)
    }

    /// At the end of the row.
    fn preferred_position(
        eng: &Engine<Self>,
        _kind: &'static KindInfo<SequenceKind>,
    ) -> Option<Point> {
        let right = eng
            .layout()
            .iter()
            .map(|e| e.rect.right() + GAP)
            .fold(LEFT, f64::max);
        Some(Point::new(right, TOP))
    }

    /// Along the row only: where it's let go sets its place in it.
    fn constrain_move(
        _eng: &Engine<Self>,
        _element: &Laid<Self>,
        placement: Placement,
    ) -> Placement {
        Placement {
            position: Point::new(placement.position.x, TOP),
            parent_id: None,
        }
    }

    /// Left and right change places with the participant beside it; up and down do nothing,
    /// as the participants stay in their row.
    fn element_key(eng: &mut Engine<Self>, id: &ElementId, dir: Dir, _shift: bool) -> bool {
        // Several selected move together, as when they're dragged.
        if eng.in_group(id) {
            return false;
        }
        if dir.is_across() {
            step_in_row(eng, id, dir);
        }
        true
    }

    /// Such as "Billing, 2 of 4".
    fn describe(eng: &Engine<Self>, element: &El<Self>) -> String {
        let (place, count) = place_in_row(eng, &element.id);
        format!("{}, {place} of {count}", element.label)
    }

    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        kind_description(element)
    }

    fn extra_details(eng: &Engine<Self>, element: &Laid<Self>) -> Vec<String> {
        message_details(eng, element)
    }

    /// Any participant to any other, or to itself.
    fn can_connect(_eng: &Engine<Self>, source: &Laid<Self>, target: &Laid<Self>) -> bool {
        source.info.connects_to.contains(&target.el.kind)
    }

    /// A call, unless it answers the last message, a call the other way: then a return.
    fn new_arrow(eng: &Engine<Self>, source: &ElementId, target: &ElementId) -> SequenceMessage {
        let answers = eng.connections().last().is_some_and(|c| {
            c.source_id == *target
                && c.target_id == *source
                && source != target
                && c.props.kind.is_none()
        });
        SequenceMessage {
            kind: answers.then_some(MessageKind::Return),
            ..SequenceMessage::default()
        }
    }

    /// Such as "Message from User to Application", or "Note over User" for a note.
    /// A note sits over its participants rather than joining them, so it isn't moved by its
    /// ends.
    fn reconnectable(_eng: &Engine<Self>, connection: &Conn<Self>) -> bool {
        !connection.props.is_note()
    }

    fn connection_name(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        entry_name(eng, connection)
    }

    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        arrow_added(eng, connection)
    }

    /// The participant and its lifeline, so a message can be dropped anywhere along it.
    fn connect_area(eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        let bottom = timeline(eng, eng.layout(), eng.connections()).bottom();
        Rect {
            height: (bottom - element.rect.y).max(element.rect.height),
            ..element.rect
        }
    }

    fn validate_element(element: &El<Self>) -> Result<(), String> {
        validate_element(element)
    }

    fn validate_arrow(arrow: &SequenceMessage) -> Result<(), String> {
        validate_arrow(arrow)
    }
}

#[cfg(test)]
mod tests;
