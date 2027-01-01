//! The state diagram's properties panels and its place in the shared editor.

use egui::Ui;
use hiero_core::engine::{Conn, El, Engine, Laid, validate_length};
use hiero_core::geometry::Rect;
use hiero_core::look::ArrowText;
use hiero_core::model::{ConnectionId, KindInfo};
use hiero_core::name_align::NameAlign;
use hiero_core::scene::{Node, Paint, Scene, Tone};
use hiero_core::state_shapes::INK;
use hiero_editor::formatting::{
    ColorChoice, ElementFormatting, Format, TextAlign, VerticalAlign, font_sizes,
};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, DiagramView, PropsCx, Slide};

use crate::model::{
    Color, DESCRIPTION_MAX, LABEL_MAX, NamePosition, Orientation, State, StateArrow, StateKind,
};
use crate::rules::arrow_title;
use crate::scene::{drawn_arrows, scene_of};

/// A small rounded box, as a state's and a group's palette icon.
const ICON_BOX: &str =
    "M2 4.5 A2 2 0 0 1 4 2.5 H12 A2 2 0 0 1 14 4.5 V11.5 A2 2 0 0 1 12 13.5 H4 A2 2 0 0 1 2 11.5 Z";

/// The selects for where a group's name sits, changed in `with`. Returns what changed.
fn name_place_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, State>,
    element: &Laid<State>,
    with: &mut El<State>,
) -> Option<&'static str> {
    let props = &element.el.props;
    let mut field = None;
    if let Some(v) = widgets::select(
        ui,
        cx.field_id(element.id(), "name-position"),
        "Vertical position",
        &props.name_position,
        Some("Top"),
        &[(NamePosition::Bottom, "Bottom".to_owned())],
    ) {
        with.props.name_position = v;
        field = Some("name-position");
    }
    let aligned = [NameAlign::Center, NameAlign::Right]
        .map(|align| (align, NameAlign::label(Some(align)).to_owned()));
    if let Some(v) = widgets::select(
        ui,
        cx.field_id(element.id(), "name-align"),
        "Horizontal position",
        &props.name_align,
        Some(NameAlign::label(None)),
        &aligned,
    ) {
        with.props.name_align = v;
        field = Some("name-align");
    }
    field
}

impl DiagramView for State {
    const HELP: &'static str = crate::HELP;

    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let props = &element.el.props;
        let Some(color) = props.color_of(element.el.kind) else {
            return ElementFormatting::default();
        };
        let size = props.font_size();
        let choices = Color::CHOICES
            .into_iter()
            .map(|c| ColorChoice::new(c.label(), c.colors()))
            .collect();
        let group = element.el.kind == StateKind::Group;
        ElementFormatting {
            align: group.then_some(TextAlign::from(props.name_align)),
            vertical_align: group.then_some(match props.name_position {
                None => VerticalAlign::Top,
                Some(NamePosition::Bottom) => VerticalAlign::Bottom,
            }),
            font_size: Some((size, font_sizes(size))),
            color: Some((color.label().to_owned(), choices)),
            ..ElementFormatting::default()
        }
    }

    fn with_format(_eng: &Engine<Self>, element: &Laid<Self>, format: &Format) -> Option<El<Self>> {
        let kind = element.el.kind;
        if !kind.shows_name() {
            return None;
        }
        let mut with = element.el.clone();
        let props = &mut with.props;
        match format {
            Format::FontSize(size) => props.font_size = Some(*size),
            Format::Color(value) => {
                props.color = Some(Color::CHOICES.into_iter().find(|c| c.label() == value)?);
            }
            Format::Align(align) if kind == StateKind::Group => {
                props.name_align = (*align).into();
            }
            Format::VerticalAlign(align) if kind == StateKind::Group => {
                props.name_position = match align {
                    VerticalAlign::Top => None,
                    VerticalAlign::Bottom => Some(NamePosition::Bottom),
                };
            }
            _ => return None,
        }
        Some(with)
    }

    /// Each kind as it's drawn, a fork and a join with the transitions they part and bring
    /// together.
    fn palette_icon(_eng: &Engine<Self>, entry: &'static KindInfo<StateKind>) -> Option<Vec<Node>> {
        let line = |d: &str, width| Node::path(d, Paint::stroke(INK, width).toned(Tone::Inverse));
        let dot = |d: &str| Node::path(d, Paint::fill(INK).toned(Tone::Inverse));
        let boxed = |color: Color, fill: &str| {
            Node::path(
                ICON_BOX,
                Paint::fill_stroke(fill, color.colors().border, 1.25),
            )
        };
        Some(match entry.kind {
            StateKind::State => vec![boxed(Color::Blue, Color::Blue.colors().fill)],
            StateKind::Start => vec![dot("M8 3 A5 5 0 1 0 8 13 A5 5 0 1 0 8 3 Z")],
            StateKind::End => vec![
                line("M8 2 A6 6 0 1 0 8 14 A6 6 0 1 0 8 2 Z", 1.4),
                dot("M8 5 A3 3 0 1 0 8 11 A3 3 0 1 0 8 5 Z"),
            ],
            StateKind::Fork => vec![
                line("M8 2 V6.5", 1.25),
                line("M2 7.5 H14", 2.5),
                line("M5 8.5 V14 M11 8.5 V14", 1.25),
            ],
            StateKind::Join => vec![
                line("M5 2 V7.5 M11 2 V7.5", 1.25),
                line("M2 8.5 H14", 2.5),
                line("M8 9.5 V14", 1.25),
            ],
            StateKind::Group => vec![Node::path(
                ICON_BOX,
                Paint::fill_stroke("none", Color::Grey.colors().border, 1.25)
                    .dashed(Some((2.5, 2.0))),
            )],
        })
    }

    /// Only a state opens another diagram.
    fn can_link(element: &Laid<Self>) -> bool {
        element.el.kind == StateKind::State
    }

    /// A circle's and a bar's name isn't drawn, so there's nothing to type over.
    fn names_in_place(element: &Laid<Self>) -> bool {
        element.el.kind.shows_name()
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    const ARROW_TEXT_WRAPS: bool = true;

    hiero_editor::arrow_text_methods!(StateArrow, label, Label);

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        let arrows = drawn_arrows(eng, layout);
        hiero_editor::texts_of(arrows.iter().map(|a| (&a.id, &a.look)), eng.measure())
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout)
            .into_iter()
            .map(|a| ArrowLine::with_labels(a, eng.measure()))
            .collect()
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let kind = element.el.kind;
        let props = &element.el.props;
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        let size = props.font_size();
        if kind.shows_name()
            && let Some(Some(size)) = widgets::select(
                ui,
                cx.field_id(element.id(), "font-size"),
                "Font size",
                &Some(size),
                None,
                &font_sizes(size),
            )
        {
            with.props.font_size = Some(size);
            field = Some("font-size");
        }
        if element.info.has_description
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
        if kind == StateKind::Group {
            field = name_place_fields(ui, cx, element, &mut with).or(field);
        }
        if let Some(current) = props.color_of(kind)
            && let Some(color) = widgets::color_choices(
                ui,
                cx.field_id(element.id(), "color"),
                "Color",
                current,
                Color::CHOICES.map(|c| (c, c.label(), c.colors())),
            )
        {
            with.props.color = Some(color);
            field = Some("color");
        }
        if kind.is_bar() {
            widgets::label(ui, "Orientation", false);
            ui.horizontal_wrapped(|ui| {
                for value in Orientation::CHOICES {
                    let label = Orientation::label(value);
                    if ui
                        .radio_value(&mut with.props.orientation, value, label)
                        .changed()
                    {
                        field = Some("orientation");
                    }
                }
            });
        }
        if let Some(field) = field {
            cx.commit(element, with, None, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        let label = connection.props.label.as_deref().unwrap_or_default();
        let field = cx.arrow_field_id(&id, "label");
        if let Some(text) = text_field(ui, field, "Action", label, true, |t| {
            validate_length("Action", t, LABEL_MAX)
        }) {
            let arrow = Self::with_arrow_text(&connection.props, ArrowText::Label, &text);
            if arrow != connection.props {
                cx.apply(Some(format!("{id}:label")), move |eng| {
                    eng.set_connection_props(&id, arrow);
                });
            }
        }
        cx.routing_field(ui, connection);
    }

    fn arrow_title(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        arrow_title(&connection.props, outgoing, other)
    }
}
