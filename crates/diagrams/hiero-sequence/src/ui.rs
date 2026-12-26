//! The sequence diagram's properties panels and its place in the shared editor: messages and
//! notes are dragged up and down, or moved with the arrow keys, to change their order, and
//! notes left and right too, beside or over other participants.

mod messages;

use egui::Ui;
use hiero_core::engine::{Conn, Dir, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::{ConnectionId, KindInfo};
use hiero_core::scene::Scene;
use hiero_editor::formatting::{ColorChoice, ElementFormatting, Format};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, DiagramView, PaletteExtra, PropsCx, Slide};

use self::messages::{
    add_note, add_note_over, add_return, message_properties, note_properties, step_message,
    step_note,
};
use crate::model::{
    ComponentType, DESCRIPTION_MAX, ParticipantColor, Sequence, SequenceKind, SequenceMessage,
};
use crate::rules::arrow_title;
use crate::scene::{drawn_rect, scene_of, timeline_of};
use crate::timeline::{
    Moving, SELF_HEIGHT, SELF_WIDTH, head_bottom, head_shape, index_at, is_figure, note_dragged,
    note_place_at,
};

fn moving(slide: Slide<'_>) -> Moving<'_> {
    Moving {
        id: slide.id,
        start: slide.start,
        at: slide.pointer,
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

    hiero_editor::arrow_text_methods!(SequenceMessage, label, Label);

    /// A note's text and a message's take several lines.
    const ARROW_TEXT_WRAPS: bool = true;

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
mod tests;
