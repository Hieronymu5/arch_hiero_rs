//! The sequence diagram's rules: what a new diagram starts with, how the participants stand in
//! a row and change places, what a new message starts as, and how elements and messages are
//! checked and read to screen readers.

use hiero_core::engine::{
    Conn, DiagramType, Dir, El, Engine, Laid, Placement, validate_label, validate_length,
};
use hiero_core::file_check::{DescriptionRule, Field, FieldRule};
use hiero_core::geometry::{Point, Rect, Size};
use hiero_core::model::{DiagramTypeId, Element, ElementId, KindInfo, NoColors};
use serde_json::{Map, Value};

use crate::model::{
    ComponentType, DESCRIPTION_MAX, FIGURE, LABEL_MAX, MessageKind, NOTE_LABEL_MAX, NotePlacement,
    PALETTE, ParticipantColor, Sequence, SequenceKind, SequenceMessage, SequenceProps,
};
use crate::timeline::{GAP, LEFT, TOP, box_height, left_overhang, room_for_text, timeline};

type SEngine = Engine<Sequence>;

const COLOR: Field = Field {
    key: "color",
    rule: FieldRule::OneOf {
        values: &["green", "red", "yellow"],
        default: Some("blue"),
    },
};
const ACTOR_FIELDS: &[Field] = &[
    COLOR,
    Field {
        key: "agent",
        rule: FieldRule::True,
    },
];
const APPLICATION_FIELDS: &[Field] = &[COLOR];
const COMPONENT_FIELDS: &[Field] = &[
    COLOR,
    Field {
        key: "componentType",
        rule: FieldRule::OneOf {
            values: &["database", "storage"],
            default: None,
        },
    },
];

const ARROW_FIELDS: &[Field] = &[
    Field {
        key: "kind",
        rule: FieldRule::OneOf {
            values: &["async", "return", "note"],
            default: Some("call"),
        },
    },
    Field {
        key: "notePlacement",
        rule: FieldRule::OneOf {
            values: &["left", "right"],
            default: Some("over"),
        },
    },
    Field {
        key: "label",
        rule: FieldRule::Text {
            name: "Text",
            max: NOTE_LABEL_MAX,
        },
    },
];

/// Checks what `ARROW_FIELDS` can't: a message's text is shorter than a note's, only notes have
/// a placement, and a note beside a participant is on one alone.
fn check_file_arrow(arrow: &Map<String, Value>, at: &str) -> Result<(), String> {
    let note = arrow.get("kind").and_then(Value::as_str) == Some("note");
    let label = arrow
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (name, max) = if note {
        ("Note", NOTE_LABEL_MAX)
    } else {
        ("Text", LABEL_MAX)
    };
    if label.chars().count() > max {
        return Err(format!("{at}: {name} must be {max} characters or fewer."));
    }
    let beside = arrow.get("notePlacement").and_then(Value::as_str);
    if beside.is_some() && !note {
        return Err(format!("{at}: “notePlacement” is only for notes."));
    }
    let end = |key: &str| arrow.get(key).and_then(Value::as_str);
    if beside.is_some_and(|p| p != "over") && end("sourceId") != end("targetId") {
        return Err(format!(
            "{at}: A note to the left or right must be on a single participant."
        ));
    }
    Ok(())
}

/// The participants a new diagram starts with: someone, and the application they use.
const STARTING: [(SequenceKind, &str); 2] = [
    (SequenceKind::Actor, "User"),
    (SequenceKind::Application, "Application"),
];

/// A message as stored: its text trimmed, and left out when blank, and a placement only on a
/// note.
pub fn normalized_arrow(arrow: SequenceMessage) -> SequenceMessage {
    SequenceMessage {
        note_placement: arrow.note_placement.filter(|_| arrow.is_note()),
        label: arrow
            .label
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty()),
        ..arrow
    }
}

/// Such as "Note left of User" or "Note over User and Application", for a note.
pub fn note_name(eng: &SEngine, note: &Conn<Sequence>) -> String {
    let name = |id: &ElementId| eng.label_of(id).unwrap_or("participant").to_owned();
    match note.props.note_placement {
        Some(NotePlacement::Left) => format!("Note left of {}", name(&note.source_id)),
        Some(NotePlacement::Right) => format!("Note right of {}", name(&note.source_id)),
        None if note.source_id == note.target_id => {
            format!("Note over {}", name(&note.source_id))
        }
        None => format!(
            "Note over {} and {}",
            name(&note.source_id),
            name(&note.target_id)
        ),
    }
}

/// Such as "Message from User to Application", or a note's name.
pub fn entry_name(eng: &SEngine, entry: &Conn<Sequence>) -> String {
    if entry.props.is_note() {
        note_name(eng, entry)
    } else {
        eng.arrow_name(&entry.source_id, &entry.target_id)
    }
}

/// Such as "2. Return to User: Order", for the list of a participant's messages, or "3. Note
/// over User: Signs in" for a note.
pub fn arrow_title(eng: &SEngine, message: &Conn<Sequence>, outgoing: bool, other: &str) -> String {
    let number = eng
        .connections()
        .iter()
        .position(|c| c.id == message.id)
        .map_or(0, |i| i + 1);
    let kind = MessageKind::label(message.props.kind);
    let mut out = if message.props.is_note() {
        format!("{number}. {}", note_name(eng, message))
    } else if message.source_id == message.target_id {
        format!("{number}. {kind} to itself")
    } else {
        format!(
            "{number}. {kind} {} {other}",
            if outgoing { "to" } else { "from" }
        )
    };
    if let Some(label) = &message.props.label {
        out.push_str(&format!(": {label}"));
    }
    out
}

/// A component drawn as a database or storage is a figure, as an actor is.
fn natural_size(element: &El<Sequence>, info: &'static KindInfo<SequenceKind>) -> Size {
    if element.kind == SequenceKind::Component && element.props.component_type.is_some() {
        FIGURE
    } else {
        info.size()
    }
}

/// The width an element takes: as resized, or its kind's.
fn width_of(element: &El<Sequence>) -> f64 {
    element
        .width
        .unwrap_or_else(|| natural_size(element, Sequence::info(element.kind)).width)
}

fn center_of(element: &El<Sequence>) -> f64 {
    element.x + width_of(element) / 2.0
}

/// The participants from left to right, as indexes into `elements`.
pub(crate) fn left_to_right(elements: &[El<Sequence>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..elements.len()).collect();
    order.sort_by(|&a, &b| {
        center_of(&elements[a])
            .total_cmp(&center_of(&elements[b]))
            .then(a.cmp(&b))
    });
    order
}

/// Where a participant stands in the row, from 1, and how many there are.
fn place_in_row(eng: &SEngine, id: &ElementId) -> (usize, usize) {
    let elements = eng.elements();
    let order = left_to_right(elements);
    let place = order
        .iter()
        .position(|&i| elements[i].id == *id)
        .map_or(0, |p| p + 1);
    (place, elements.len())
}

/// The participants in a row along the top, in the order of their centres, each far enough
/// from the one before for the messages between them to fit their text, and each box as tall
/// as its name and description need.
pub fn arrange(eng: &SEngine, elements: Vec<El<Sequence>>) -> Vec<El<Sequence>> {
    let order = left_to_right(&elements);
    let mut out = elements.clone();
    let mut previous: Option<(&ElementId, f64, f64)> = None;
    for i in order {
        let element = &elements[i];
        let width = width_of(element);
        let center = match previous {
            // Far enough in for the notes left of it to fit.
            None => LEFT + (width / 2.0).max(left_overhang(eng, &element.id)),
            Some((left, left_center, left_width)) => {
                left_center
                    + (left_width / 2.0 + GAP + width / 2.0)
                        .max(room_for_text(eng, left, &element.id))
                        .ceil()
            }
        };
        out[i].x = center - width / 2.0;
        out[i].y = TOP;
        out[i].height = box_height(element, width, eng.measure());
        out[i].parent_id = None;
        previous = Some((&element.id, center, width));
    }
    out
}

/// Such as "an arrow to Billing: getOrder(id), 2 of 5", for each of a participant's messages.
fn message_details(eng: &SEngine, element: &Laid<Sequence>) -> Vec<String> {
    let label = |id: &ElementId| eng.label_of(id).unwrap_or_default().to_owned();
    let count = eng.connections().len();
    eng.connections()
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let kind = MessageKind::label(c.props.kind).to_lowercase();
            let text = c
                .props
                .label
                .as_ref()
                .map(|l| format!(": {l}"))
                .unwrap_or_default();
            let at = format!(", {} of {count}", i + 1);
            let on = c.source_id == *element.id() || c.target_id == *element.id();
            if c.props.is_note() {
                on.then(|| format!("{}{text}{at}", note_name(eng, c).to_lowercase()))
            } else if c.source_id == *element.id() && c.target_id == *element.id() {
                Some(format!("{kind} to itself{text}{at}"))
            } else if c.source_id == *element.id() {
                Some(format!("{kind} to {}{text}{at}", label(&c.target_id)))
            } else if c.target_id == *element.id() {
                Some(format!("{kind} from {}{text}{at}", label(&c.source_id)))
            } else {
                None
            }
        })
        .collect()
}

/// Moves a participant one place left or right in the row.
fn step_in_row(eng: &mut SEngine, id: &ElementId, dir: Dir) {
    let elements = eng.elements().to_vec();
    let order = left_to_right(&elements);
    let Some(at) = order.iter().position(|&i| elements[i].id == *id) else {
        return;
    };
    let neighbour = match dir {
        Dir::Left if at > 0 => order[at - 1],
        Dir::Right if at + 1 < order.len() => order[at + 1],
        _ => {
            let name = &elements[order[at]].label;
            eng.announcement = format!(
                "{name} is already {}.",
                if dir == Dir::Left { "first" } else { "last" }
            );
            return;
        }
    };
    // Just past the neighbour's centre, so the row puts it on the other side.
    let past = center_of(&elements[neighbour]) + if dir == Dir::Left { -1.0 } else { 1.0 };
    eng.replace(id, |mut e| {
        e.x = past - width_of(&e) / 2.0;
        e
    });
    let (place, count) = place_in_row(eng, id);
    let name = eng.label_of(id).unwrap_or_default().to_owned();
    eng.announcement = format!("{name} moved to {place} of {count}.");
}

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
        match kind {
            SequenceKind::Actor => ACTOR_FIELDS,
            SequenceKind::Application => APPLICATION_FIELDS,
            SequenceKind::Component => COMPONENT_FIELDS,
        }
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

    /// Such as "Actor (bot)" or "Component (database), green".
    fn kind_description(_eng: &Engine<Self>, element: &Laid<Self>) -> String {
        let props = &element.el.props;
        let mut out = element.info.label.to_owned();
        if element.el.kind == SequenceKind::Actor && props.agent {
            out.push_str(" (bot)");
        }
        if let Some(t) = props
            .component_type
            .filter(|_| element.el.kind == SequenceKind::Component)
        {
            out.push_str(&format!(
                " ({})",
                ComponentType::label(Some(t)).to_lowercase()
            ));
        }
        out.push_str(&format!(
            ", {}",
            ParticipantColor::label(props.color).to_lowercase()
        ));
        out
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

    /// Such as "Call from User to Application added, 3 of 3."
    fn arrow_added(eng: &Engine<Self>, connection: &Conn<Self>) -> String {
        let name = |id: &ElementId| eng.label_of(id).unwrap_or("?").to_owned();
        let count = eng.connections().len() + 1;
        if connection.props.is_note() {
            return format!("{} added, {count} of {count}.", note_name(eng, connection));
        }
        format!(
            "{} from {} to {} added, {count} of {count}.",
            MessageKind::label(connection.props.kind),
            name(&connection.source_id),
            name(&connection.target_id)
        )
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
        validate_label(&element.label)?;
        validate_length(
            "Description",
            element.description.as_deref().unwrap_or_default(),
            DESCRIPTION_MAX,
        )
    }

    fn validate_arrow(arrow: &SequenceMessage) -> Result<(), String> {
        if arrow.note_placement.is_some() && !arrow.is_note() {
            return Err("Only a note has a placement.".into());
        }
        validate_length(
            if arrow.is_note() { "Note" } else { "Text" },
            arrow.label.as_deref().unwrap_or_default(),
            arrow.label_max(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_engine as engine;

    fn row(eng: &SEngine) -> Vec<String> {
        let elements = eng.elements();
        left_to_right(elements)
            .into_iter()
            .map(|i| elements[i].label.clone())
            .collect()
    }

    #[test]
    fn a_new_diagram_has_a_user_and_an_application_in_a_row() {
        let eng = engine();
        assert_eq!(row(&eng), ["User", "Application"]);
        let laid = eng.layout();
        assert!(laid.iter().all(|e| e.rect.y == TOP));
        assert_eq!(laid[0].rect.x, LEFT);
        assert_eq!(laid[1].rect.x, LEFT + laid[0].rect.width + GAP);
    }

    #[test]
    fn a_message_moves_onto_another_participant_in_its_place_but_a_note_doesnt() {
        use hiero_core::engine::ArrowEnd;
        let mut eng = engine();
        eng.add_at_free_position(SequenceKind::Component);
        let ids: Vec<ElementId> = eng.elements().iter().map(|e| e.id.clone()).collect();
        let first = eng.add_connection(&ids[0], &ids[1]).unwrap();
        let second = eng.add_connection(&ids[1], &ids[0]).unwrap();
        assert!(eng.reconnect(&first, ArrowEnd::Target, &ids[2]));
        let order: Vec<&hiero_core::model::ConnectionId> =
            eng.connections().iter().map(|c| &c.id).collect();
        assert_eq!(order, [&first, &second]);
        assert_eq!(eng.connection(&first).unwrap().target_id, ids[2]);
        // To itself, as a message can be.
        assert!(eng.reconnect(&first, ArrowEnd::Target, &ids[0]));
        let mut note = eng.connection(&second).unwrap().props.clone();
        note.kind = Some(MessageKind::Note);
        eng.set_connection_props(&second, note);
        assert!(!eng.can_reconnect(&second, ArrowEnd::Target, &ids[2]));
        assert_eq!(
            eng.next_reconnect_target(&second, ArrowEnd::Source, 1),
            None
        );
    }

    #[test]
    fn added_participants_go_at_the_end_of_the_row() {
        let mut eng = engine();
        eng.add_at_free_position(SequenceKind::Component);
        assert_eq!(row(&eng), ["User", "Application", "Component"]);
        assert_eq!(eng.announcement, "Component, 3 of 3 added.");
    }

    #[test]
    fn participants_change_places_by_dragging_or_with_the_arrow_keys() {
        let mut eng = engine();
        eng.add_at_free_position(SequenceKind::Component);
        // Dragged to the left of the user, and down: it stays in the row, first.
        let component = eng.laid(&"id3".into()).unwrap().clone();
        let placement = eng.move_placement(&component, Point::new(0.0, 300.0));
        eng.commit_move(&"id3".into(), placement);
        assert_eq!(row(&eng), ["Component", "User", "Application"]);
        assert!(eng.layout().iter().all(|e| e.rect.y == TOP));
        // The arrow keys move it one place at a time.
        eng.arrow_key(&"id3".into(), Dir::Right, false);
        assert_eq!(row(&eng), ["User", "Component", "Application"]);
        assert_eq!(eng.announcement, "Component moved to 2 of 3.");
        eng.arrow_key(&"id1".into(), Dir::Left, false);
        assert_eq!(eng.announcement, "User is already first.");
        eng.arrow_key(&"id1".into(), Dir::Down, false);
        assert_eq!(row(&eng), ["User", "Component", "Application"]);
    }

    #[test]
    fn messages_repeat_go_to_the_sender_and_answer_calls() {
        let mut eng = engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        let call = eng.add_connection(&user, &app).unwrap();
        assert_eq!(
            eng.announcement,
            "Call from User to Application added, 1 of 1."
        );
        // The answer to a call starts as a return.
        let back = eng.add_connection(&app, &user).unwrap();
        assert_eq!(
            eng.connection(&back).unwrap().props.kind,
            Some(MessageKind::Return)
        );
        // Another call the same way, and one to itself.
        assert!(eng.add_connection(&user, &app).is_some());
        let own = eng.add_connection(&app, &app).unwrap();
        assert_eq!(eng.connection(&own).unwrap().props.kind, None);
        assert_eq!(eng.connections().len(), 4);
        eng.move_connection(&own, 0);
        assert_eq!(eng.connections()[0].id, own);
        assert_eq!(eng.connections()[1].id, call);
    }

    #[test]
    fn files_keep_placements_to_notes_and_long_text_to_notes() {
        let check = |arrow: Value| check_file_arrow(arrow.as_object().unwrap(), "The note");
        let long = "x".repeat(LABEL_MAX + 1);
        assert!(check(serde_json::json!({"kind": "note", "label": long})).is_ok());
        assert_eq!(
            check(serde_json::json!({"label": long})).unwrap_err(),
            "The note: Text must be 100 characters or fewer."
        );
        assert_eq!(
            check(serde_json::json!({"kind": "async", "notePlacement": "left"})).unwrap_err(),
            "The note: “notePlacement” is only for notes."
        );
        assert_eq!(
            check(serde_json::json!({
                "kind": "note", "notePlacement": "left", "sourceId": "a", "targetId": "b"
            }))
            .unwrap_err(),
            "The note: A note to the left or right must be on a single participant."
        );
        assert!(
            check(serde_json::json!({"kind": "note", "sourceId": "a", "targetId": "b"})).is_ok()
        );
        // A placement on a message is dropped.
        let message = normalized_arrow(SequenceMessage {
            note_placement: Some(NotePlacement::Right),
            ..SequenceMessage::default()
        });
        assert_eq!(message.note_placement, None);
    }

    #[test]
    fn participants_move_apart_to_fit_the_text_between_them() {
        let mut eng = engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        let before = eng.laid(&app).unwrap().rect.x;
        let id = eng.add_connection(&user, &app).unwrap();
        eng.set_connection_props(
            &id,
            SequenceMessage {
                label: Some("x".repeat(60)),
                ..SequenceMessage::default()
            },
        );
        let after = eng.laid(&app).unwrap().rect.x;
        assert!(after > before);
        let centers: Vec<f64> = eng.layout().iter().map(|e| e.rect.center().x).collect();
        let text = 60.0 * crate::timeline::LABEL_SIZE * 0.55;
        assert!(centers[1] - centers[0] >= text);
    }
}
