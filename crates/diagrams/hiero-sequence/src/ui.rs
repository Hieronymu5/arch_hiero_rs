//! The sequence diagram's properties panels and its place in the shared editor: messages and
//! notes are dragged up and down, or moved with the arrow keys, to change their order, and
//! notes left and right too, beside or over other participants.

use egui::Ui;
use hiero_core::engine::{Conn, DiagramType, Dir, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::{ConnectionId, ElementId, KindInfo};
use hiero_core::scene::Scene;
use hiero_editor::formatting::{ColorChoice, ElementFormatting, Format};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, select, text_field};
use hiero_editor::{ArrowLine, DiagramView, PaletteExtra, PropsCx, Slide};

use crate::model::{
    ComponentType, DESCRIPTION_MAX, LABEL_MAX, MessageKind, NOTE_LABEL_MAX, NotePlacement,
    ParticipantColor, Sequence, SequenceKind, SequenceMessage,
};
use crate::rules::{arrow_title, left_to_right, normalized_arrow};
use crate::scene::{drawn_rect, scene_of, timeline_of};
use crate::timeline::{
    Moving, SELF_HEIGHT, SELF_WIDTH, head_bottom, head_shape, index_at, is_figure, note_dragged,
    note_place_at, note_spanning, note_step,
};

/// Where a note goes: its participants, the first and the last it's over, and where it is
/// beside them.
type NotePlace = (ElementId, ElementId, Option<NotePlacement>);

fn moving(slide: Slide<'_>) -> Moving<'_> {
    Moving {
        id: slide.id,
        start: slide.start,
        at: slide.pointer,
    }
}

/// Moves the message `id` one place earlier or later. Returns whether it could.
fn step_message(eng: &mut Engine<Sequence>, id: &ConnectionId, later: bool) -> bool {
    let Some(at) = eng.connections().iter().position(|c| c.id == *id) else {
        return false;
    };
    let count = eng.connections().len();
    let name = eng
        .connection(id)
        .map(|c| eng.connection_name(c))
        .unwrap_or_default();
    match (later, at) {
        (false, 0) => eng.announcement = format!("{name} is already first."),
        (true, _) if at + 1 == count => eng.announcement = format!("{name} is already last."),
        _ => {
            eng.move_connection(id, if later { at + 1 } else { at - 1 });
            return true;
        }
    }
    false
}

/// Adds the answer to the call `id` right after it: a return from where it went back to where
/// it came from, and selects it.
fn add_return(eng: &mut Engine<Sequence>, id: &ConnectionId) {
    let Some(call) = eng.connection(id).cloned() else {
        return;
    };
    let Some(at) = eng.connections().iter().position(|c| c.id == *id) else {
        return;
    };
    let Some(back) = eng.add_connection(&call.target_id, &call.source_id) else {
        return;
    };
    let announcement = eng.announcement.clone();
    eng.set_connection_props(
        &back,
        SequenceMessage {
            kind: Some(MessageKind::Return),
            ..SequenceMessage::default()
        },
    );
    eng.move_connection(&back, at + 1);
    eng.select_connection(&back);
    eng.announcement = announcement.replace("Call", "Return");
}

/// Adds a note at `place`, `index` in the order of messages and notes, and selects it.
fn add_note(eng: &mut Engine<Sequence>, place: NotePlace, index: usize) {
    let (source, target, placement) = place;
    let Some(id) = eng.add_connection(&source, &target) else {
        return;
    };
    eng.set_connection_props(&id, SequenceMessage::note(placement, None));
    eng.move_connection(&id, index);
    eng.select_connection(&id);
    let count = eng.connections().len();
    let at = eng
        .connections()
        .iter()
        .position(|c| c.id == id)
        .map_or(count, |i| i + 1);
    let name = eng.connection(&id).map(|c| eng.connection_name(c));
    eng.announcement = format!("{} added, {at} of {count}.", name.unwrap_or_default());
}

/// Adds a note at the end, over `on`, or the selected participant, or else the first.
fn add_note_over(eng: &mut Engine<Sequence>, on: Option<ElementId>) {
    let first = || {
        let elements = eng.elements();
        left_to_right(elements)
            .first()
            .map(|&i| elements[i].id.clone())
    };
    let Some(on) = on.or_else(|| eng.selected_id().cloned()).or_else(first) else {
        return;
    };
    let index = eng.connections().len();
    add_note(eng, (on.clone(), on, None), index);
}

/// Puts the note `id` at `place`. Returns whether it moved.
fn place_note(eng: &mut Engine<Sequence>, id: &ConnectionId, place: NotePlace) -> bool {
    let (source, target, placement) = place;
    let Some(note) = eng.connection(id) else {
        return false;
    };
    if note.source_id == source
        && note.target_id == target
        && note.props.note_placement == placement
    {
        return false;
    }
    let connections = eng
        .connections()
        .iter()
        .cloned()
        .map(|mut c| {
            if c.id == *id {
                c.source_id = source.clone();
                c.target_id = target.clone();
                c.props.note_placement = placement;
            }
            c
        })
        .collect();
    eng.set_connections(connections);
    if let Some(note) = eng.connection(id) {
        eng.announcement = format!("{}.", eng.connection_name(note));
    }
    true
}

/// Moves the selected note one place left or right, or with `span`, makes it reach one
/// participant further or less far along the row.
fn step_note(eng: &mut Engine<Sequence>, id: &ConnectionId, rightward: bool, span: bool) {
    let Some(note) = eng.connection(id).cloned() else {
        return;
    };
    let next = if span {
        note_spanning(eng.layout(), &note, rightward).map(|(s, t)| (s, t, None))
    } else {
        note_step(eng.layout(), &note, rightward)
    };
    match next {
        Some(place) => {
            place_note(eng, id, place);
        }
        None => {
            let name = eng.connection_name(&note);
            eng.announcement = match (span, rightward) {
                (true, true) => format!("{name} already reaches the last participant."),
                (true, false) => format!("{name} is already over one participant."),
                (false, true) => format!("{name} is already rightmost."),
                (false, false) => format!("{name} is already leftmost."),
            };
        }
    }
}

/// A note's properties: its text, its participant, where it is beside it, and the participant
/// it reaches to.
fn note_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Sequence>, note: &Conn<Sequence>) {
    let id = note.id.clone();
    let mut field: Option<&'static str> = None;
    let mut props = note.props.clone();
    let (mut source, mut target) = (note.source_id.clone(), note.target_id.clone());
    if let Some(v) = text_field(
        ui,
        cx.arrow_field_id(&id, "label"),
        "Text",
        note.props.label.as_deref().unwrap_or_default(),
        true,
        |t| validate_length("Note", t, NOTE_LABEL_MAX),
    ) {
        props.label = Some(v);
        field = Some("label");
    }
    let row: Vec<(ElementId, String)> = {
        let elements = cx.eng.elements();
        left_to_right(elements)
            .into_iter()
            .map(|i| (elements[i].id.clone(), elements[i].label.clone()))
            .collect()
    };
    if let Some(Some(chosen)) = select(
        ui,
        cx.arrow_field_id(&id, "participant"),
        "Participant",
        &Some(source.clone()),
        None,
        &row,
    ) {
        // A note on one participant moves with it; one over several keeps reaching to the
        // same, unless that's the one chosen.
        if source == target || chosen == target {
            target = chosen.clone();
        }
        source = chosen;
        field = Some("participant");
    }
    widgets::label(ui, "Placement", false);
    ui.horizontal_wrapped(|ui| {
        for value in NotePlacement::CHOICES {
            if ui
                .radio_value(
                    &mut props.note_placement,
                    value,
                    NotePlacement::label(value),
                )
                .changed()
            {
                field = Some("placement");
            }
        }
    });
    if props.note_placement.is_some() {
        target = source.clone();
    } else if row.len() > 1 {
        let name = cx.eng.label_of(&source).unwrap_or_default().to_owned();
        let options: Vec<(ElementId, String)> =
            std::iter::once((source.clone(), format!("Only {name}")))
                .chain(row.iter().filter(|(e, _)| *e != source).cloned())
                .collect();
        if let Some(Some(chosen)) = select(
            ui,
            cx.arrow_field_id(&id, "span"),
            "Span across",
            &Some(target.clone()),
            None,
            &options,
        ) {
            target = chosen;
            field = Some("span");
        }
    }
    if let Some(field) = field {
        let props = normalized_arrow(props);
        let changed = props != note.props || source != note.source_id || target != note.target_id;
        if Sequence::validate_arrow(&props).is_ok() && changed {
            let placement = props.note_placement;
            cx.apply(Some(format!("{id}:{field}")), move |eng| {
                eng.set_connection_props(&id, props);
                place_note(eng, &id, (source, target, placement));
            });
        }
    }
}

/// A message's properties: its text and its kind.
fn message_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Sequence>, connection: &Conn<Sequence>) {
    let id = connection.id.clone();
    let current = connection.props.clone();
    let mut message = current.clone();
    let mut field: Option<&'static str> = None;
    if let Some(v) = text_field(
        ui,
        cx.arrow_field_id(&id, "label"),
        if current.is_return() {
            "Text (what it returns)"
        } else {
            "Text"
        },
        current.label.as_deref().unwrap_or_default(),
        true,
        |t| validate_length("Text", t, LABEL_MAX),
    ) {
        message.label = Some(v);
        field = Some("label");
    }
    widgets::label(ui, "Type", false);
    ui.horizontal_wrapped(|ui| {
        for value in MessageKind::CHOICES {
            if ui
                .radio_value(&mut message.kind, value, MessageKind::label(value))
                .changed()
            {
                field = Some("kind");
            }
        }
    });
    if let Some(field) = field {
        let message = normalized_arrow(message);
        if Sequence::validate_arrow(&message).is_ok() && message != current {
            let target = id.clone();
            cx.apply(Some(format!("{id}:{field}")), move |eng| {
                eng.set_connection_props(&target, message);
            });
        }
    }
}

impl DiagramView for Sequence {
    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let choices = ParticipantColor::CHOICES
            .into_iter()
            .map(|c| ColorChoice {
                value: ParticipantColor::label(c).to_owned(),
                label: ParticipantColor::label(c).to_owned(),
                fill: ParticipantColor::colors(c).fill.to_owned(),
                border: ParticipantColor::colors(c).border.to_owned(),
            })
            .collect();
        ElementFormatting {
            color: Some((
                ParticipantColor::label(element.el.props.color).to_owned(),
                choices,
            )),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        _eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let Format::Color(value) = format else {
            return None;
        };
        let mut with = element.el.clone();
        with.props.color = ParticipantColor::CHOICES
            .into_iter()
            .find(|c| ParticipantColor::label(*c) == value)?;
        Some(with)
    }

    const HELP: &'static str = crate::HELP;

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout, slide.map(moving))
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        let timeline = timeline_of(eng, layout, None);
        let notes: Vec<_> = timeline
            .notes
            .iter()
            .map(|n| (n.id.clone(), ArrowText::Label, n.rect))
            .collect();
        timeline
            .messages
            .into_iter()
            .filter_map(|m| {
                let rect = m.label_box(eng.measure())?;
                Some((m.id.clone(), ArrowText::Label, rect))
            })
            .chain(notes)
            .collect()
    }

    const LINE_TEXT: Option<ArrowText> = Some(ArrowText::Label);

    /// A note's text and a message's take several lines.
    const ARROW_TEXT_WRAPS: bool = true;

    fn arrow_text(arrow: &Self::Arrow, field: ArrowText) -> String {
        if field == ArrowText::Label {
            arrow.label.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }

    fn with_arrow_text(arrow: &Self::Arrow, field: ArrowText, text: &str) -> Self::Arrow {
        let text = (!text.trim().is_empty()).then(|| text.trim().to_owned());
        let mut arrow = arrow.clone();
        if field == ArrowText::Label {
            arrow.label = text;
        }
        arrow
    }

    /// A message runs across, so its moving end follows the pointer along its line.
    fn reconnect_point(_eng: &Engine<Self>, anchor: Point, pointer: Point) -> Point {
        Point::new(pointer.x, anchor.y)
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        let timeline = timeline_of(eng, layout, slide.map(moving));
        // A note is picked anywhere on its box; after the messages, so it's picked over them.
        let notes: Vec<ArrowLine> = timeline
            .notes
            .iter()
            .map(|n| ArrowLine {
                id: n.id.clone(),
                from: n.rect.center(),
                to: n.rect.center(),
                boxes: vec![n.rect],
                labels: Vec::new(),
                bend: None,
            })
            .collect();
        timeline
            .messages
            .into_iter()
            .map(|m| {
                if m.to_self {
                    ArrowLine {
                        id: m.id,
                        from: m.from,
                        to: Point::new(m.from.x + SELF_WIDTH, m.from.y),
                        boxes: vec![Rect::new(m.from.x, m.from.y, SELF_WIDTH, SELF_HEIGHT)],
                        labels: Vec::new(),
                        bend: None,
                    }
                } else {
                    ArrowLine {
                        id: m.id,
                        from: m.from,
                        to: m.to,
                        boxes: Vec::new(),
                        labels: Vec::new(),
                        bend: None,
                    }
                }
            })
            .chain(notes)
            .collect()
    }

    fn drawn_rect(eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        drawn_rect(eng, element)
    }

    /// Where the lifeline meets the participant, clear of the resize handles on its corners.
    fn connect_handle_at(eng: &Engine<Self>, element: &Laid<Self>) -> Option<Point> {
        Some(Point::new(
            element.rect.center().x,
            head_bottom(eng, element),
        ))
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        let kind = element.el.kind;
        // A box shows its description; a figure only its name.
        if element.info.has_description
            && !is_figure(head_shape(kind, element.el.props.component_type))
            && let Some(description) = text_field(
                ui,
                cx.field_id(element.id(), "description"),
                "Description",
                element.el.description.as_deref().unwrap_or_default(),
                true,
                |t| validate_length("Description", t, DESCRIPTION_MAX),
            )
        {
            with.description = Some(description).filter(|d| !d.trim().is_empty());
            field = Some("description");
        }
        if kind == SequenceKind::Actor
            && widgets::checkbox(ui, &mut with.props.agent, "Bot").changed()
        {
            field = Some("agent");
        }
        if kind == SequenceKind::Component {
            widgets::label(ui, "Drawn as", false);
            ui.horizontal_wrapped(|ui| {
                for value in ComponentType::CHOICES {
                    if ui
                        .radio_value(
                            &mut with.props.component_type,
                            value,
                            ComponentType::label(value),
                        )
                        .changed()
                    {
                        field = Some("component-type");
                    }
                }
            });
        }
        widgets::label(ui, "Color (and its lifeline's)", false);
        ui.horizontal_wrapped(|ui| {
            for value in ParticipantColor::CHOICES {
                if ui
                    .radio_value(&mut with.props.color, value, ParticipantColor::label(value))
                    .changed()
                {
                    field = Some("color");
                }
            }
        });
        if let Some(field) = field {
            cx.commit(element, with, None, field);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (dir, text) in [(Dir::Left, "Move left"), (Dir::Right, "Move right")] {
                if page_button(ui, text, false).clicked() {
                    let id = element.id().clone();
                    cx.apply(None, move |eng| eng.arrow_key(&id, dir, false));
                }
            }
        });
        if page_button(ui, "Add note", false)
            .on_hover_text("Add a note over this participant, after the last message")
            .clicked()
        {
            let id = element.id().clone();
            cx.apply(None, move |eng| add_note_over(eng, Some(id)));
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        if connection.props.is_note() {
            note_properties(ui, cx, connection);
        } else {
            message_properties(ui, cx, connection);
        }
        ui.add_space(6.0);
        let at = cx
            .eng
            .connections()
            .iter()
            .position(|c| c.id == id)
            .unwrap_or(0);
        widgets::label(
            ui,
            &format!(
                "{} {} of {}",
                if connection.props.is_note() {
                    "Note"
                } else {
                    "Message"
                },
                at + 1,
                cx.eng.connections().len()
            ),
            false,
        );
        ui.horizontal(|ui| {
            for (later, text) in [(false, "Move up"), (true, "Move down")] {
                if page_button(ui, text, false).clicked() {
                    let id = id.clone();
                    cx.apply(None, move |eng| {
                        step_message(eng, &id, later);
                    });
                }
            }
        });
        if connection.props.is_call()
            && connection.source_id != connection.target_id
            && page_button(ui, "Add return", false).clicked()
        {
            let id = id.clone();
            cx.apply(None, move |eng| add_return(eng, &id));
        }
    }

    fn arrow_title(
        eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        arrow_title(eng, connection, outgoing, other)
    }

    /// Dragging a message up or down, or a note any way: it goes where it's let go.
    fn slide_offset(_eng: &Engine<Self>, _id: &ConnectionId, pointer: Point) -> Option<f64> {
        Some(pointer.y)
    }

    fn slides_freely(eng: &Engine<Self>, id: &ConnectionId) -> bool {
        eng.connection(id).is_some_and(|c| c.props.is_note())
    }

    fn commit_slide(eng: &mut Engine<Self>, slide: Slide<'_>) {
        let Some(from) = eng.connections().iter().position(|c| c.id == *slide.id) else {
            return;
        };
        let Some(moved) = note_dragged(eng, eng.layout(), moving(slide)) else {
            let index = index_at(eng, eng.layout(), eng.connections(), slide.id, slide.offset);
            eng.move_connection(slide.id, index);
            return;
        };
        // A note goes beside or over where it's dragged across, then in its place in time.
        let mut order = eng.connections().to_vec();
        order[from] = moved;
        let index = index_at(eng, eng.layout(), &order, slide.id, slide.pointer.y);
        let moved = order.remove(from);
        order.insert(index.min(order.len()), moved);
        if order.as_slice() != eng.connections() {
            let count = order.len();
            eng.set_connections(order);
            if let Some(note) = eng.connection(slide.id) {
                eng.announcement = format!(
                    "{} moved to {} of {count}.",
                    eng.connection_name(note),
                    index.min(count - 1) + 1
                );
            }
        }
    }

    /// Up and down move the selected message or note earlier or later; left and right move a
    /// note beside or over the participants either side, and with Shift make it reach further
    /// along the row or less far.
    fn connection_key(eng: &mut Engine<Self>, dir: Dir, shift: bool) -> bool {
        let Some(id) = eng.selected_connection.clone() else {
            return false;
        };
        let note = eng.connection(&id).is_some_and(|c| c.props.is_note());
        match dir {
            Dir::Up | Dir::Down => {
                step_message(eng, &id, dir == Dir::Down);
                true
            }
            Dir::Left | Dir::Right if note => {
                step_note(eng, &id, dir == Dir::Right, shift);
                true
            }
            _ => false,
        }
    }

    fn palette_extras(eng: &Engine<Self>) -> Vec<PaletteExtra> {
        vec![PaletteExtra {
            label: "Note",
            hover: "Drag onto a participant or its lifeline, or click to add a note",
            enabled: !eng.elements().is_empty(),
            color: Some(crate::timeline::NOTE_COLORS.fill),
        }]
    }

    /// A participant's border, as it's drawn before a colour is chosen.
    fn palette_color(
        _eng: &Engine<Self>,
        _entry: &'static KindInfo<crate::SequenceKind>,
    ) -> Option<String> {
        Some(
            crate::model::ParticipantColor::colors(None)
                .border
                .to_owned(),
        )
    }

    /// A note dropped beside or over the participant nearest, at its place in time, or else
    /// over the selected or first participant, last.
    fn add_palette_extra(eng: &mut Engine<Self>, _index: usize, at: Option<Point>) {
        match at {
            Some(at) => {
                let Some(place) = note_place_at(at.x, eng.layout(), 0) else {
                    return;
                };
                let none = ConnectionId(String::new());
                let index = index_at(eng, eng.layout(), eng.connections(), &none, at.y);
                add_note(eng, place, index);
            }
            None => add_note_over(eng, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hiero_core::model::ElementId;
    use hiero_editor::DiagramEditor;

    #[test]
    fn the_help_says_how_to_order_messages() {
        assert!(Sequence::HELP.contains("Add return"));
        assert!(Sequence::HELP.contains("up or down"));
    }

    #[test]
    fn calls_get_their_returns_and_messages_step_through_the_order() {
        let mut eng = crate::test_engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        let first = eng.add_connection(&user, &app).unwrap();
        let second = eng.add_connection(&user, &app).unwrap();
        add_return(&mut eng, &first);
        let back = eng.connections()[1].clone();
        assert_eq!(back.props.kind, Some(MessageKind::Return));
        assert_eq!((back.source_id, back.target_id), (app, user));
        assert_eq!(eng.selected_connection, Some(back.id.clone()));
        assert_eq!(eng.connections()[2].id, second);
        // Up and down move the selected message.
        eng.select_connection(&second);
        assert!(Sequence::connection_key(&mut eng, Dir::Up, false));
        assert_eq!(eng.connections()[1].id, second);
        assert!(!step_message(&mut eng, &first, false));
        assert_eq!(
            eng.announcement,
            "Message from User to Application is already first."
        );
        // Dragging it to the bottom puts it last.
        let far = Point::new(0.0, 10_000.0);
        Sequence::commit_slide(
            &mut eng,
            Slide {
                id: &second,
                start: far,
                pointer: far,
                offset: far.y,
            },
        );
        assert_eq!(eng.connections()[2].id, second);
    }

    #[test]
    fn notes_are_added_and_step_beside_and_over_participants() {
        let mut eng = crate::test_engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        eng.add_connection(&user, &app).unwrap();
        // Clicked in the palette: over the first participant, last.
        Sequence::add_palette_extra(&mut eng, 0, None);
        let id = eng.selected_connection.clone().unwrap();
        let note = eng.connection(&id).unwrap().clone();
        assert!(note.props.is_note());
        assert_eq!((&note.source_id, &note.target_id), (&user, &user));
        assert_eq!(eng.connections()[1].id, id);
        assert_eq!(eng.announcement, "Note over User added, 2 of 2.");
        // Right steps through right of the user, left of the application, and over it.
        let names = |eng: &mut Engine<Sequence>, dir, shift, times| {
            (0..times)
                .map(|_| {
                    Sequence::connection_key(eng, dir, shift);
                    eng.announcement.clone()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&mut eng, Dir::Right, false, 5),
            [
                "Note right of User.",
                "Note left of Application.",
                "Note over Application.",
                "Note right of Application.",
                "Note right of Application is already rightmost.",
            ]
        );
        assert_eq!(
            names(&mut eng, Dir::Left, false, 3),
            [
                "Note over Application.",
                "Note left of Application.",
                "Note right of User.",
            ]
        );
        // Shift makes it reach further along the row: over both.
        assert_eq!(
            names(&mut eng, Dir::Right, true, 2),
            [
                "Note over User and Application.",
                "Note over User and Application already reaches the last participant.",
            ]
        );
        let note = eng.connection(&id).unwrap();
        assert_eq!((&note.source_id, &note.target_id), (&user, &app));
        assert_eq!(note.props.note_placement, None);
        // A spanning note steps along the row keeping its span: here it can't.
        assert_eq!(
            names(&mut eng, Dir::Left, false, 1),
            ["Note over User and Application is already leftmost."]
        );
        assert_eq!(
            names(&mut eng, Dir::Left, true, 2),
            [
                "Note over User.",
                "Note over User is already over one participant.",
            ]
        );
        // Up moves it earlier, as a message.
        assert!(Sequence::connection_key(&mut eng, Dir::Up, false));
        assert_eq!(eng.connections()[0].id, id);
        assert_eq!(eng.announcement, "Note over User moved to 1 of 2.");
        eng.remove_connection(&id);
        assert_eq!(eng.announcement, "Note over User removed.");
    }

    #[test]
    fn notes_dropped_or_dragged_go_beside_or_over_the_nearest_participant() {
        let mut eng = crate::test_engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        let call = eng.add_connection(&user, &app).unwrap();
        let center = |eng: &Engine<Sequence>, id: &ElementId| eng.laid(id).unwrap().rect.center();
        let first = timeline_of(&eng, eng.layout(), None).messages[0].y();
        // Dropped well right of the application's lifeline, above the call: right of it, first.
        let at = Point::new(center(&eng, &app).x + 80.0, first - 30.0);
        Sequence::add_palette_extra(&mut eng, 0, Some(at));
        let id = eng.connections()[0].id.clone();
        let note = eng.connection(&id).unwrap();
        assert_eq!(note.source_id, app);
        assert_eq!(note.props.note_placement, Some(NotePlacement::Right));
        assert_eq!(eng.connections()[1].id, call);
        // Dragged onto the user's lifeline, below the call: over the user, last.
        let drawn = timeline_of(&eng, eng.layout(), None);
        let start = drawn.note(&id).unwrap().rect.center();
        let pointer = Point::new(
            start.x + center(&eng, &user).x - center(&eng, &app).x - 80.0 - 14.0,
            10_000.0,
        );
        let slide = Slide {
            id: &id,
            start,
            pointer,
            offset: pointer.y,
        };
        assert!(Sequence::slides_freely(&eng, &id));
        Sequence::commit_slide(&mut eng, slide);
        let note = eng.connection(&id).unwrap();
        assert_eq!((&note.source_id, &note.target_id), (&user, &user));
        assert_eq!(note.props.note_placement, None);
        assert_eq!(eng.connections()[1].id, id);
        assert_eq!(eng.announcement, "Note over User moved to 2 of 2.");
        // Its text, and a message's, take several lines, so they're typed in place over them.
        assert!(Sequence::arrow_text_wraps(&note.props));
        assert!(Sequence::arrow_text_wraps(&eng.connections()[0].props));
    }

    #[test]
    fn tags_hide_messages_and_leave_the_participants_showing() {
        use hiero_core::tags::{DiagramScene, DiagramTag};
        use hiero_editor::Editor;
        let mut eng = crate::test_engine();
        let (user, app) = (ElementId::from("id1"), ElementId::from("id2"));
        let first = eng.add_connection(&user, &app).unwrap();
        let second = eng.add_connection(&app, &user).unwrap();
        eng.set_connection_tags(&first, vec!["one".into()]);
        let mut editor = Editor::new(eng, egui::Id::unique("sequence"));
        let tag = |id: &str| DiagramTag {
            id: id.into(),
            name: id.to_uppercase(),
        };
        let scene = |id: &str, tags: &[&str]| DiagramScene {
            id: id.into(),
            name: id.into(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        };
        editor.set_tags(
            &[tag("one"), tag("two")],
            &[scene("a", &["two"]), scene("b", &["one"])],
        );
        // Hiding a tag hides its messages; one in no tag, and the participants, always show.
        editor.toggle_tag("one");
        assert!(editor.arrows_tag_hidden().iter().eq([&first]));
        assert!(editor.tag_hidden().is_empty());
        editor.toggle_tag("one");
        assert!(editor.arrows_tag_hidden().is_empty());
        // Viewing opens on the last scene, which shows the first message's tag.
        editor.set_viewing(true);
        assert!(editor.arrows_tag_hidden().is_empty());
        editor.go_to_scene(0, 0.0);
        assert_eq!(
            editor.arrows_tag_hidden().into_iter().collect::<Vec<_>>(),
            [first]
        );
        assert!(!editor.arrows_tag_hidden().contains(&second));
    }
}
