//! The conceptual diagram's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::archimate::LinePreview;
use hiero_core::engine::{Conn, DiagramType, Dir, Engine, Laid, validate_length};
use hiero_core::entity_attributes::EntityAttribute;
use hiero_core::geometry::{Point, Rect};
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::look::ArrowText;
use hiero_core::model::{ArrowPayload, ConnectionId};
use hiero_core::name_size::font_size_choices;
use hiero_core::perspectives;
use hiero_core::perspectives::Perspective;
use hiero_core::routing::payload_icon_placement;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{
    ArrowChoice, ArrowFormatting, ArrowMenu, ElementFormatting, Format,
};
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::arrows::{self, offset_at, place_automatically, set_manual_offset, straighten};
use crate::model::{
    ARROW_LABEL_MAX, ArrowMode, CONNECTOR_MAX, Conceptual, ConceptualArrow, ConceptualKind,
    DESCRIPTION_MAX, EntityRelation, NamePosition, TRANSFORMATION_MAX,
};
use crate::rules::{arrow_title, figure_of, joins_entities, normalized_arrow};
use crate::scene::{drawn_arrows, drawn_rect, scene_of};

/// An arrow's type: unset means automated.
fn mode_of(arrow: &ConceptualArrow) -> ArrowMode {
    if arrow.is_manual() {
        ArrowMode::Manual
    } else {
        ArrowMode::Automated
    }
}

fn mode_label(mode: ArrowMode) -> &'static str {
    match mode {
        ArrowMode::Automated => "Automated",
        ArrowMode::Manual => "Manual",
    }
}

/// An arrow of type `mode` drawn small, as the prototype's: a filled head, on a solid line
/// when automated or a dashed one when manual.
fn mode_preview(mode: ArrowMode) -> LinePreview {
    LinePreview {
        span: (2.0, 33.5),
        dash: (mode == ArrowMode::Manual).then_some((4.0, 2.5)),
        marks: vec![("M33.5 3.2 L42.5 7 L33.5 10.8 Z", true)],
        start_marks: 0,
    }
}

/// A relationship between two entities drawn small, as the prototype's: a plain line, with a
/// dot centred on its target end for one to many, and on each end for many to many.
fn relation_preview(relation: EntityRelation) -> LinePreview {
    const START_DOT: &str = "M5.5 3.5 A3.5 3.5 0 1 0 5.5 10.5 A3.5 3.5 0 1 0 5.5 3.5 Z";
    const END_DOT: &str = "M38.5 3.5 A3.5 3.5 0 1 0 38.5 10.5 A3.5 3.5 0 1 0 38.5 3.5 Z";
    let (span, marks, start_marks) = match relation {
        EntityRelation::OneToOne => ((2.0, 42.0), vec![], 0),
        EntityRelation::OneToMany => ((2.0, 38.5), vec![(END_DOT, true)], 0),
        EntityRelation::ManyToMany => ((5.5, 38.5), vec![(START_DOT, true), (END_DOT, true)], 1),
    };
    LinePreview {
        span,
        dash: None,
        marks,
        start_marks,
    }
}

/// Whether `connection` joins two entities, a relationship with a cardinality.
fn is_relation(eng: &Engine<Conceptual>, connection: &Conn<Conceptual>) -> bool {
    joins_entities(eng, &connection.source_id, &connection.target_id)
}

impl DiagramView for Conceptual {
    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let kind = element.el.kind;
        // A figure's name keeps its usual size, as in its properties.
        if !kind.has_font_size() || figure_of(&element.el).is_some() {
            return ElementFormatting::default();
        }
        let current = element.el.props.font_size_of(kind);
        ElementFormatting {
            font_size: Some((current, font_sizes(current))),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        _eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let Format::FontSize(size) = *format else {
            return None;
        };
        if !element.el.kind.has_font_size() || figure_of(&element.el).is_some() {
            return None;
        }
        let mut with = element.el.clone();
        with.props.font_size = Some(size);
        Some(with)
    }

    /// Its type, automated or manual, whether it goes both ways, and what it carries, as in
    /// its properties; or, for a relationship between two entities, its cardinality.
    fn arrow_formatting(eng: &Engine<Self>, connection: &Conn<Self>) -> ArrowFormatting {
        let arrow = &connection.props;
        if is_relation(eng, connection) {
            let relation = arrow.entity_relation;
            return ArrowFormatting {
                menus: vec![ArrowMenu {
                    id: "entity-relation",
                    title: "Relationship",
                    value: relation.label().to_owned(),
                    preview: relation_preview(relation),
                    options: EntityRelation::ALL
                        .into_iter()
                        .map(|r| ArrowChoice {
                            value: r.label().to_owned(),
                            label: r.label().to_owned(),
                            group: None,
                            preview: relation_preview(r),
                        })
                        .collect(),
                }],
                bidirectional: None,
                payload: None,
            };
        }
        let mode = mode_of(arrow);
        ArrowFormatting {
            menus: vec![ArrowMenu {
                id: "mode",
                title: "Type",
                value: mode_label(mode).to_owned(),
                preview: mode_preview(mode),
                options: [ArrowMode::Automated, ArrowMode::Manual]
                    .into_iter()
                    .map(|m| ArrowChoice {
                        value: mode_label(m).to_owned(),
                        label: mode_label(m).to_owned(),
                        group: None,
                        preview: mode_preview(m),
                    })
                    .collect(),
            }],
            bidirectional: Some(arrow.bidirectional),
            payload: Some(arrow.payload),
        }
    }

    fn with_arrow_format(
        eng: &Engine<Self>,
        connection: &Conn<Self>,
        format: &Format,
    ) -> Option<ConceptualArrow> {
        let mut arrow = connection.props.clone();
        if is_relation(eng, connection) {
            let Format::ArrowMenu("entity-relation", value) = format else {
                return None;
            };
            arrow.entity_relation = EntityRelation::ALL
                .into_iter()
                .find(|r| r.label() == value)?;
            return Some(normalized_arrow(arrow));
        }
        match format {
            Format::ArrowMenu("mode", value) => {
                let mode = [ArrowMode::Automated, ArrowMode::Manual]
                    .into_iter()
                    .find(|m| mode_label(*m) == value)?;
                arrow.mode = (mode == ArrowMode::Manual).then_some(ArrowMode::Manual);
            }
            Format::Bidirectional(on) => arrow.bidirectional = *on,
            Format::Payload(payload) => arrow.payload = *payload,
            _ => return None,
        }
        Some(normalized_arrow(arrow))
    }

    fn palette_color(
        eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<ConceptualKind>,
    ) -> Option<String> {
        Some(crate::scene::palette_color(eng, entry))
    }

    const HELP: &'static str = crate::HELP;

    fn legend(eng: &Engine<Self>, stamp: Stamp) -> Option<LegendBeside> {
        Some(crate::scene::legend_beside(eng, stamp))
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout, slide.map(|s| (s.id, s.offset)))
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        drawn_arrows(eng, layout, None)
            .into_iter()
            .flat_map(|a| {
                a.look
                    .text_rects(eng.measure())
                    .into_iter()
                    .map(move |(field, rect)| (a.id.clone(), field, rect))
            })
            .collect()
    }

    const ARROW_TEXT_WRAPS: bool = true;

    const LINE_TEXT: Option<ArrowText> = Some(ArrowText::Label);

    fn arrow_text(arrow: &Self::Arrow, field: ArrowText) -> String {
        match field {
            ArrowText::Label => arrow.label.as_ref(),
            ArrowText::Connector => arrow.connector.as_ref(),
            ArrowText::Transformation => arrow.transformation.as_ref(),
            ArrowText::Description => None,
        }
        .cloned()
        .unwrap_or_default()
    }

    fn with_arrow_text(arrow: &Self::Arrow, field: ArrowText, text: &str) -> Self::Arrow {
        let text = (!text.trim().is_empty()).then(|| text.trim().to_owned());
        let mut arrow = arrow.clone();
        match field {
            ArrowText::Label => arrow.label = text,
            ArrowText::Connector => arrow.connector = text,
            ArrowText::Transformation => arrow.transformation = text,
            ArrowText::Description => {}
        }
        arrow
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout, slide.map(|s| (s.id, s.offset)))
            .into_iter()
            .map(|a| ArrowLine {
                bend: Some(Bend {
                    id: a.id.clone(),
                    line: a.bend,
                }),
                id: a.id,
                from: a.look.from,
                to: a.look.to,
                // The payload icon too, so a click on it selects the arrow.
                boxes: a
                    .look
                    .connector
                    .iter()
                    .chain(a.look.transformation.iter())
                    .map(|(_, r)| *r)
                    .chain(payload_icon_placement(
                        a.look.from,
                        a.look.start_toward(),
                        a.look.payload,
                        a.look.bidirectional,
                    ))
                    .collect(),
                // Its text and transformation, to drag along it.
                labels: a.look.label_rects(eng.measure()),
            })
            .collect()
    }

    fn drawn_rect(eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        drawn_rect(eng, element)
    }

    fn is_section(element: &Laid<Self>) -> bool {
        element.el.kind == ConceptualKind::Section
    }

    fn perspectives(eng: &Engine<Self>) -> Vec<String> {
        perspectives::names(
            eng.elements()
                .iter()
                .map(|e| e.props.perspectives.as_slice()),
        )
    }

    /// A domain, round the applications it holds, or a section, shows its value from the perspective when it has one, but isn't faded
    /// when it hasn't.
    fn perspective_of(element: &Laid<Self>, name: &str) -> Option<Option<Perspective>> {
        let shown = perspectives::shown(&element.el.props.perspectives, name);
        if shown.is_none()
            && matches!(
                element.el.kind,
                ConceptualKind::Domain | ConceptualKind::Section
            )
        {
            return None;
        }
        Some(shown)
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let kind = element.el.kind;
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        // The name's size, right after the name it applies to. A figure's name keeps its usual
        // size, so it's offered only for a box.
        if kind.has_font_size() && figure_of(&element.el).is_none() {
            let current = element.el.props.font_size_of(kind);
            let options: Vec<(u32, String)> = font_size_choices(current)
                .into_iter()
                .map(|s| (s, format!("{s} px")))
                .collect();
            if let Some(Some(size)) = widgets::select(
                ui,
                cx.field_id(element.id(), "font-size"),
                "Font size",
                &Some(current),
                None,
                &options,
            ) {
                with.props.font_size = Some(size);
                field = Some("font-size");
            }
        }
        // A figure keeps any description, unseen.
        if element.info.has_description
            && figure_of(&element.el).is_none()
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
        // Bot and Group, side by side.
        if kind.can_be_agent() || kind.can_be_group() {
            ui.add_space(widgets::FIELD_GAP);
            ui.horizontal_wrapped(|ui| {
                if kind.can_be_agent() && ui.checkbox(&mut with.props.agent, "Bot").changed() {
                    field = Some("agent");
                }
                if kind.can_be_group() {
                    ui.add_space(widgets::FIELD_GAP);
                    if ui.checkbox(&mut with.props.group, "Group").changed() {
                        field = Some("group");
                    }
                }
            });
        }
        if kind.can_be_cloud_hosted()
            && widgets::checkbox(ui, &mut with.props.cloud_hosted, "Cloud hosted").changed()
        {
            field = Some("cloud");
        }
        // A component's type, such as a database, is chosen in the palette, so isn't offered
        // here.
        if kind.has_name_position() {
            widgets::label(ui, "Name position", false);
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [(None, "Top"), (Some(NamePosition::Bottom), "Bottom")] {
                    if ui
                        .radio_value(&mut with.props.name_position, value, label)
                        .changed()
                    {
                        field = Some("name-position");
                    }
                }
            });
        }
        if kind == ConceptualKind::Entity
            && let Some(attributes) = attributes_field(
                ui,
                cx.field_id(element.id(), "attributes"),
                &element.el.props.attributes,
            )
        {
            with.props.attributes = attributes;
            field = Some("attributes");
        }
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        // A section, a stage's header, has none to give.
        if element.el.kind != ConceptualKind::Section
            && let Some(perspectives) = widgets::perspectives_field(
                ui,
                cx.field_id(element.id(), "perspectives"),
                &element.el.props.perspectives,
                false,
            )
        {
            with.props.perspectives = perspectives;
            field = Some("perspectives");
        }
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        let current = connection.props.clone();
        let mut arrow = current.clone();
        let mut field: Option<&'static str> = None;
        let text =
            |ui: &mut Ui, name: &'static str, label: &str, value: &Option<String>, max: usize| {
                text_field(
                    ui,
                    cx.arrow_field_id(&id, name),
                    label,
                    value.as_deref().unwrap_or_default(),
                    // The text over several lines, as it's drawn.
                    name == "label",
                    |t| validate_length(label, t, max),
                )
            };
        if let Some(v) = text(ui, "label", "Text", &current.label, ARROW_LABEL_MAX) {
            arrow.label = Some(v);
            field = Some("label");
        }
        // A relationship between two entities has its cardinality in place of the rest.
        if is_relation(cx.eng, connection) {
            widgets::label(ui, "Relationship", false);
            ui.horizontal_wrapped(|ui| {
                for relation in EntityRelation::ALL {
                    if ui
                        .radio_value(&mut arrow.entity_relation, relation, relation.label())
                        .changed()
                    {
                        field = Some("entityRelation");
                    }
                }
            });
            if let Some(field) = field {
                let arrow = normalized_arrow(arrow);
                if Conceptual::validate_arrow(&arrow).is_ok() && arrow != current {
                    let relation_changed = arrow.entity_relation != current.entity_relation;
                    let (source, target) =
                        (connection.source_id.clone(), connection.target_id.clone());
                    let target_id = id.clone();
                    cx.apply(Some(format!("{id}:{field}")), move |eng| {
                        eng.set_connection_props(&target_id, arrow.clone());
                        if relation_changed {
                            let name = eng.arrow_name(&source, &target);
                            eng.announcement = format!(
                                "{name} set to {}.",
                                arrow.entity_relation.label().to_lowercase()
                            );
                        }
                    });
                }
            }
            cx.routing_field(ui, connection);
            return;
        }
        widgets::label(ui, "Type", false);
        let mut manual = current.is_manual();
        ui.horizontal(|ui| {
            if ui.radio_value(&mut manual, false, "Automated").changed()
                || ui.radio_value(&mut manual, true, "Manual").changed()
            {
                field = Some("mode");
            }
        });
        arrow.mode = manual.then_some(ArrowMode::Manual);
        if widgets::checkbox(ui, &mut arrow.bidirectional, "Bi-directional").changed() {
            field = Some("bidirectional");
        }
        widgets::label(ui, "Payload", false);
        ui.horizontal(|ui| {
            for payload in ArrowPayload::ALL {
                if ui
                    .radio_value(&mut arrow.payload, payload, payload.label())
                    .changed()
                {
                    field = Some("payload");
                }
            }
        });
        if let Some(v) = text(
            ui,
            "connector",
            "Connector",
            &current.connector,
            CONNECTOR_MAX,
        ) {
            arrow.connector = Some(v);
            field = Some("connector");
        }
        if let Some(v) = text(
            ui,
            "transformation",
            "Transformation",
            &current.transformation,
            TRANSFORMATION_MAX,
        ) {
            arrow.transformation = Some(v);
            field = Some("transformation");
        }
        if let Some(field) = field {
            let arrow = normalized_arrow(arrow);
            if Conceptual::validate_arrow(&arrow).is_ok() && arrow != current {
                let mode_changed = arrow.is_manual() != current.is_manual();
                let direction_changed = arrow.bidirectional != current.bidirectional;
                let payload_changed = arrow.payload != current.payload;
                let (source, target) = (connection.source_id.clone(), connection.target_id.clone());
                let target_id = id.clone();
                cx.apply(Some(format!("{id}:{field}")), move |eng| {
                    eng.set_connection_props(&target_id, arrow.clone());
                    let name = eng.arrow_name(&source, &target);
                    if mode_changed {
                        let mode = if arrow.is_manual() {
                            "manual"
                        } else {
                            "automated"
                        };
                        eng.announcement = format!("{name} set to {mode}.");
                    } else if direction_changed {
                        let way = if arrow.bidirectional {
                            "bi-directional"
                        } else {
                            "one way"
                        };
                        eng.announcement = format!("{name} set to {way}.");
                    } else if payload_changed {
                        eng.announcement = if arrow.payload.is_none() {
                            format!("{name} carries nothing shown.")
                        } else {
                            format!("{name} set to carry {}.", arrow.payload.spoken())
                        };
                    }
                });
            }
        }
        cx.routing_field(ui, connection);
        ui.add_space(6.0);
        let straightenable = arrows::range_for(cx.eng, &id).is_some();
        ui.horizontal(|ui| {
            if straightenable && page_button(ui, "Straighten", false).clicked() {
                let id = id.clone();
                cx.apply(None, move |eng| straighten(eng, &id));
            }
            if current.manual_offset.is_some()
                && page_button(ui, "Place automatically", false).clicked()
            {
                let id = id.clone();
                cx.apply(None, move |eng| place_automatically(eng, &id));
            }
        });
    }

    fn arrow_title(
        eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        arrow_title(
            &connection.props,
            is_relation(eng, connection),
            outgoing,
            other,
        )
    }

    fn slide_offset(eng: &Engine<Self>, id: &ConnectionId, pointer: Point) -> Option<f64> {
        offset_at(eng, id, pointer)
    }

    fn commit_slide(eng: &mut Engine<Self>, slide: Slide<'_>) {
        set_manual_offset(eng, slide.id, Some(slide.offset), "moved");
    }

    fn connection_key(eng: &mut Engine<Self>, dir: Dir, shift: bool) -> bool {
        arrows::arrow_key(eng, dir, shift)
    }
}

/// Keeps the arrow type in scope for callers that build arrows by hand.
pub type Arrow = ConceptualArrow;

/// The font sizes offered for an element whose size is `current`, each named as "16 px".
fn font_sizes(current: u32) -> Vec<(u32, String)> {
    font_size_choices(current)
        .into_iter()
        .map(|s| (s, format!("{s} px")))
        .collect()
}

/// An entity's attributes, in order: for each, its name and type side by side, Required,
/// buttons that move it up and down, and Remove; then Add Attribute. What's typed is kept as a
/// draft, and the attributes change whenever it can be kept: a row with no name, no type, and
/// not required is left out, and one with a type or required needs a name. Returns the new
/// attributes when they change.
fn attributes_field(
    ui: &mut Ui,
    id: egui::Id,
    current: &[EntityAttribute],
) -> Option<Vec<EntityAttribute>> {
    use hiero_core::entity_attributes::{problem, tidy};
    ui.add_space(5.0);
    widgets::properties_heading(ui, "Attributes");
    let mut rows: Vec<EntityAttribute> = ui
        .data(|d| d.get_temp(id))
        .filter(|draft: &Vec<EntityAttribute>| {
            // A draft that could be kept but isn't what the entity has, such as after Undo, is
            // forgotten.
            problem(draft).is_some() || tidy(draft.clone()) == current
        })
        .unwrap_or_else(|| current.to_vec());
    let mut changed = false;
    let mut moved: Option<(usize, usize)> = None;
    let mut removed = None;
    let count = rows.len();
    for (i, row) in rows.iter_mut().enumerate() {
        let number = i + 1;
        let shown = if row.name.trim().is_empty() {
            number.to_string()
        } else {
            row.name.trim().to_owned()
        };
        ui.group(|ui| {
            ui.columns(2, |columns| {
                let mut data_type = row.data_type.clone().unwrap_or_default();
                for (column, label, text, hint) in [
                    (0, "Name", &mut row.name, "e.g. id"),
                    (1, "Type", &mut data_type, "e.g. string"),
                ] {
                    let ui = &mut columns[column];
                    widgets::label(ui, label, false);
                    let field = ui.add(
                        egui::TextEdit::singleline(text)
                            .id(id.with((i, label)))
                            .hint_text(hint)
                            .desired_width(f32::INFINITY),
                    );
                    field.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::TextInput,
                            true,
                            format!("Attribute {number} {}", label.to_lowercase()),
                        )
                    });
                    changed |= field.changed();
                }
                row.data_type = Some(data_type).filter(|t| !t.is_empty());
            });
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut row.required, "Required").changed();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Remove")
                        .on_hover_text(format!("Remove attribute {shown}"))
                        .clicked()
                    {
                        removed = Some(i);
                    }
                    for (label, to, enabled) in
                        [("↓", i + 1, i + 1 < count), ("↑", i.wrapping_sub(1), i > 0)]
                    {
                        let hint = if label == "↑" { "up" } else { "down" };
                        let button = ui
                            .add_enabled(enabled, egui::Button::new(label))
                            .on_hover_text(format!("Move attribute {shown} {hint}"));
                        if button.clicked() {
                            moved = Some((i, to));
                        }
                    }
                });
            });
        });
    }
    if let Some((from, to)) = moved {
        rows.swap(from, to);
        changed = true;
    }
    if let Some(i) = removed {
        rows.remove(i);
        changed = true;
    }
    ui.add_space(widgets::FIELD_GAP);
    if ui.button("Add Attribute").clicked() {
        rows.push(EntityAttribute {
            name: String::new(),
            data_type: None,
            required: false,
        });
    }
    let said = problem(&rows);
    if let Some(said) = &said {
        ui.label(
            egui::RichText::new(said)
                .color(widgets::error_color(ui))
                .small(),
        );
    }
    let kept = tidy(rows.clone());
    ui.data_mut(|d| d.insert_temp(id, rows));
    (changed && said.is_none() && kept != current).then_some(kept)
}

#[cfg(test)]
mod tests {
    use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput, Vec2};
    use hiero_core::engine::Engine;
    use hiero_core::geometry::Point;
    use hiero_core::look::DiagramColors;
    use hiero_core::model::ElementId;
    use hiero_core::text::EstimateText;
    use hiero_editor::Editor;
    use hiero_editor::view::View;

    use crate::Conceptual;
    use hiero_core::look::ArrowText;
    use hiero_editor::DiagramView;

    static ESTIMATE: EstimateText = EstimateText;

    /// An editor in a window, driven by pointer events a frame at a time.
    struct Window {
        ctx: egui::Context,
        editor: Editor<Conceptual>,
        salt: Id,
        /// The text last put on the system clipboard.
        copied: Option<String>,
        /// The pointer's look after the last frame.
        cursor: egui::CursorIcon,
        /// The time the next frame is drawn at, in seconds, when it's set.
        time: Option<f64>,
    }

    impl Window {
        fn new() -> Self {
            Self::with(serde_json::json!([
                { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
                { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40 },
                { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
            ]))
        }

        /// Three elements, and one far off, so the drawing is larger than the window even
        /// while viewing, which shows only the drawing.
        fn wide() -> Self {
            Self::with(serde_json::json!([
                { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
                { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40 },
                { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
                { "id": "a2", "kind": "application", "label": "ERP", "x": 2000, "y": 1300 },
            ]))
        }

        fn with(elements: serde_json::Value) -> Self {
            let elements = serde_json::from_value(elements).unwrap();
            let eng = Engine::<Conceptual>::new(elements, vec![], DiagramColors::default())
                .with_measure(&ESTIMATE);
            let salt = Id::unique("test");
            let mut window = Self {
                ctx: egui::Context::default(),
                editor: Editor::new(eng, salt),
                salt,
                copied: None,
                cursor: egui::CursorIcon::Default,
                time: None,
            };
            window.frame(vec![], Modifiers::NONE);
            window
        }

        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(1600.0, 1000.0),
                )),
                events: [Event::ModifiersChanged(modifiers)]
                    .into_iter()
                    .chain(events)
                    .collect(),
                time: self.time,
                ..RawInput::default()
            };
            let editor = &mut self.editor;
            // Nothing draws the output, so its new textures are let go.
            let mut output = self.ctx.run_ui(input, |ui| editor.ui(ui));
            output.textures_delta.clear();
            self.cursor = output.platform_output.cursor_icon;
            for command in output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    self.copied = Some(text);
                }
            }
        }

        /// Where a canvas point is on screen, with the canvas scrolled by `scroll`.
        fn screen(&self, p: Point, scroll: Vec2) -> Pos2 {
            let canvas = self
                .ctx
                .read_response(self.salt.with("canvas"))
                .unwrap()
                .rect;
            // Where the paper starts: the canvas's corner, or while viewing, the drawing's.
            View {
                scroll,
                corner: self.editor.view().corner,
                ..View::default()
            }
            .transform(canvas)
            .pos(p)
        }

        fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton, modifiers: Modifiers) {
            let press = |pos, pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            };
            // Long enough after any click before that the two don't make a double-click.
            for _ in 0..20 {
                self.frame(vec![], Modifiers::NONE);
            }
            self.frame(vec![Event::PointerMoved(from)], modifiers);
            self.frame(vec![press(from, true)], modifiers);
            for t in [0.25, 0.5, 0.75, 1.0] {
                self.frame(vec![Event::PointerMoved(from + (to - from) * t)], modifiers);
            }
            self.frame(vec![press(to, false)], modifiers);
            self.frame(vec![], Modifiers::NONE);
        }

        /// Double-clicks at `at`.
        fn double_click(&mut self, at: Pos2) {
            let press = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            // Long enough after any click before that it doesn't count with it.
            for _ in 0..20 {
                self.frame(vec![], Modifiers::NONE);
            }
            self.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
            self.frame(vec![press(true), press(false)], Modifiers::NONE);
            self.frame(vec![press(true), press(false)], Modifiers::NONE);
            // The field opens, focused, with its text selected.
            self.frame(vec![], Modifiers::NONE);
        }

        fn key(&mut self, key: egui::Key) {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![event], Modifiers::NONE);
            self.frame(vec![], Modifiers::NONE);
        }

        /// Types `text` over what's selected in the focused field.
        fn type_text(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())], Modifiers::NONE);
        }

        fn label(&self, id: &str) -> String {
            self.editor.eng.element(&id.into()).unwrap().label.clone()
        }

        fn selection(&self) -> Vec<&str> {
            let mut ids: Vec<&str> = self
                .editor
                .eng
                .selection
                .iter()
                .map(ElementId::as_str)
                .collect();
            ids.sort_unstable();
            ids
        }
    }

    #[test]
    fn dragging_empty_canvas_selects_what_the_box_holds() {
        let mut w = Window::new();
        let at = |w: &Window, x, y| w.screen(Point::new(x, y), Vec2::ZERO);
        // Both actors, but not the application below them.
        let (from, to) = (at(&w, 20.0, 20.0), at(&w, 400.0, 160.0));
        w.drag(from, to, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["u1", "u2"]);
        // With Shift, the application is added to them.
        let (from, to) = (at(&w, 20.0, 280.0), at(&w, 400.0, 500.0));
        w.drag(from, to, PointerButton::Primary, Modifiers::SHIFT);
        assert_eq!(w.selection(), ["a1", "u1", "u2"]);
        // Without, a box around only part of an element selects nothing.
        let (from, to) = (at(&w, 20.0, 20.0), at(&w, 100.0, 100.0));
        w.drag(from, to, PointerButton::Primary, Modifiers::NONE);
        assert!(w.selection().is_empty());
    }

    #[test]
    fn drawing_an_arrow_selects_it_or_the_one_already_there() {
        use hiero_core::engine::DiagramType;
        let mut w = Window::new();
        let rep = w.editor.eng.laid(&"u1".into()).unwrap().clone();
        let click = w.screen(rep.rect.center(), Vec2::ZERO);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["u1"]);
        // The round handle is centred on the right edge of the arrow's area, as the editor
        // puts it.
        let r = Conceptual::arrow_rect(&w.editor.eng, &rep);
        let handle = w.screen(Point::new(r.right(), r.y + r.height / 2.0), Vec2::ZERO);
        let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
        let target = w.screen(crm.center(), Vec2::ZERO);
        w.drag(handle, target, PointerButton::Primary, Modifiers::NONE);
        let arrows = w.editor.eng.connections().to_vec();
        assert_eq!(arrows.len(), 1);
        assert_eq!(w.editor.eng.selected_connection, Some(arrows[0].id.clone()));
        assert!(w.selection().is_empty());
        // A person's arrow starts out manual.
        assert!(arrows[0].props.is_manual());
        // Drawn again, it selects the arrow already there rather than adding another.
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.editor.eng.selected_connection, None);
        w.drag(handle, target, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.editor.eng.connections().len(), 1);
        assert_eq!(w.editor.eng.selected_connection, Some(arrows[0].id.clone()));
    }

    #[test]
    fn closing_the_properties_panel_at_the_right_edge_scrolls_back_once() {
        let mut w = Window::with(serde_json::json!([
            { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 40 },
            { "id": "a2", "kind": "application", "label": "Billing", "x": 2180, "y": 40 },
        ]));
        let canvas = |w: &Window| w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
        let wide = canvas(&w);
        let paper = w.editor.view().paper_size().x;
        // Scrolled all the way right, Billing is at the paper's right edge.
        let from = wide.center();
        w.drag(
            from,
            from - Vec2::new(5000.0, 0.0),
            PointerButton::Secondary,
            Modifiers::NONE,
        );
        let edge = w.editor.view().scroll;
        assert_eq!(edge.x, wide.width() - paper);
        let billing = w.editor.eng.laid(&"a2".into()).unwrap().rect;
        let click = w.screen(billing.center(), edge);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["a2"]);
        let narrow = canvas(&w);
        assert_eq!(w.editor.view().scroll.x, narrow.width() - paper);
        // Selecting nothing puts the canvas back where it was, not further right.
        let empty = w.screen(Point::new(1600.0, 600.0), w.editor.view().scroll);
        w.drag(empty, empty, PointerButton::Primary, Modifiers::NONE);
        assert!(w.selection().is_empty());
        assert_eq!(w.editor.view().scroll, edge);
    }

    #[test]
    fn dragging_with_the_right_button_scrolls_over_elements() {
        let mut w = Window::wide();
        let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
        let u2 = w.editor.eng.laid(&"u2".into()).unwrap().rect;
        let from = w.screen(u1.center(), Vec2::ZERO);
        let pan = Vec2::new(-100.0, -50.0);
        w.drag(from, from + pan, PointerButton::Secondary, Modifiers::NONE);
        // Starting on the actor neither selected nor moved it.
        assert!(w.selection().is_empty());
        assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
        // The canvas moved with the pointer: the other actor is where it's now drawn.
        let click = w.screen(u2.center(), pan);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["u2"]);
    }

    #[test]
    fn the_scroll_wheel_scrolls_and_zooms_with_cmd_or_ctrl() {
        use egui::{MouseWheelSource as Source, MouseWheelUnit as Unit};

        let scroll = |w: &mut Window, unit, source, y: f32, modifiers: Modifiers| {
            let wheel = Event::MouseWheel {
                unit,
                delta: Vec2::new(0.0, y),
                phase: egui::TouchPhase::Move,
                source,
                modifiers,
            };
            let at = w.screen(Point::new(400.0, 400.0), w.editor.view().scroll);
            w.frame(vec![Event::PointerMoved(at), wheel], modifiers);
            // Zooming with the wheel is spread over a few frames.
            for _ in 0..30 {
                w.frame(vec![], modifiers);
            }
            w.editor.view()
        };
        let mut w = Window::wide();
        let start = w.editor.view();
        // A mouse wheel turned towards the user scrolls down, as does a trackpad, and neither
        // zooms.
        let down = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::NONE);
        assert_eq!(down.zoom, start.zoom);
        assert!(down.scroll.y < start.scroll.y, "{down:?}");
        let pad = scroll(
            &mut w,
            Unit::Point,
            Source::Trackpad,
            -30.0,
            Modifiers::NONE,
        );
        assert_eq!(pad.zoom, start.zoom);
        assert!(pad.scroll.y < down.scroll.y, "{pad:?}");
        // With Shift it scrolls sideways.
        let sideways = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::SHIFT);
        assert_eq!(sideways.zoom, start.zoom);
        assert!(sideways.scroll.x < pad.scroll.x, "{sideways:?}");
        // With Cmd, or Ctrl, it zooms out towards the user and in the other way.
        let out = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::COMMAND);
        assert!(out.zoom < start.zoom, "{out:?}");
        let back = scroll(&mut w, Unit::Line, Source::Wheel, 1.0, Modifiers::CTRL);
        assert!(back.zoom > out.zoom, "{back:?}");
        let ctrl = scroll(&mut w, Unit::Line, Source::Wheel, -1.0, Modifiers::CTRL);
        assert!(ctrl.zoom < back.zoom, "{ctrl:?}");
    }

    #[test]
    fn cmd_or_ctrl_and_plus_or_minus_zoom() {
        let key = |w: &mut Window, key, modifiers| {
            let press = Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            w.frame(vec![press], modifiers);
            w.frame(vec![], Modifiers::NONE);
            w.editor.view().zoom
        };
        let mut w = Window::new();
        w.frame(vec![], Modifiers::NONE);
        let start = w.editor.view().zoom;
        let out = key(&mut w, egui::Key::Minus, Modifiers::COMMAND);
        assert!(out < start, "{out}");
        let further = key(&mut w, egui::Key::Minus, Modifiers::CTRL);
        assert!(further < out, "{further}");
        let back = key(&mut w, egui::Key::Plus, Modifiers::COMMAND);
        assert!((back - out).abs() < 1e-4, "{back}");
        let equals = key(&mut w, egui::Key::Equals, Modifiers::CTRL);
        assert!((equals - start).abs() < 1e-4, "{equals}");
        // The window itself isn't scaled.
        assert_eq!(w.ctx.zoom_factor(), 1.0);
        // Without Cmd or Ctrl, the keys don't zoom.
        assert_eq!(key(&mut w, egui::Key::Minus, Modifiers::NONE), equals);
    }

    #[test]
    fn dragging_with_the_middle_button_moves_the_canvas() {
        for viewing in [false, true] {
            let mut w = Window::wide();
            w.editor.set_viewing(viewing);
            w.frame(vec![], Modifiers::NONE);
            let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
            let start = w.editor.view().scroll;
            // From over an element, which stays where it is.
            let from = w.screen(u1.center(), start);
            let pan = Vec2::new(-100.0, -50.0);
            w.drag(from, from + pan, PointerButton::Middle, Modifiers::NONE);
            assert_eq!(w.editor.view().scroll, start + pan, "viewing: {viewing}");
            assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
            assert!(w.selection().is_empty());
        }
    }

    #[test]
    fn viewing_shows_a_hand_only_when_the_canvas_can_move() {
        for (mut w, movable) in [(Window::new(), false), (Window::wide(), true)] {
            w.editor.set_viewing(true);
            w.frame(vec![], Modifiers::NONE);
            // Over empty paper, between the actors and the application.
            let at = w.screen(Point::new(400.0, 200.0), w.editor.view().scroll);
            w.frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
            let hand = if movable {
                egui::CursorIcon::Grab
            } else {
                egui::CursorIcon::Default
            };
            assert_eq!(w.cursor, hand, "movable: {movable}");
        }
    }

    #[test]
    fn viewing_only_moves_the_canvas() {
        use hiero_editor::DiagramEditor;

        let mut w = Window::wide();
        let u1 = w.editor.eng.laid(&"u1".into()).unwrap().rect;
        let u2 = w.editor.eng.laid(&"u2".into()).unwrap().rect;
        w.editor.eng.select(&"u1".into());
        w.editor.set_viewing(true);
        assert!(w.selection().is_empty(), "viewing drops the selection");
        // The canvas takes the palette's room.
        w.frame(vec![], Modifiers::NONE);
        // Dragging an element with the left button moves the canvas, not the element.
        let from = w.screen(u1.center(), Vec2::ZERO);
        let pan = Vec2::new(-100.0, -50.0);
        w.drag(from, from + pan, PointerButton::Primary, Modifiers::NONE);
        assert!(w.selection().is_empty());
        assert_eq!(w.editor.eng.laid(&"u1".into()).unwrap().rect, u1);
        // Clicking selects nothing, and deleting, cutting, and pasting change nothing.
        let click = w.screen(u2.center(), pan);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert!(w.selection().is_empty());
        let delete = Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        w.frame(vec![delete, Event::Cut], Modifiers::NONE);
        w.frame(vec![Event::Paste("Hello".into())], Modifiers::NONE);
        assert_eq!(w.editor.eng.elements().len(), 4);
        assert!(w.editor.take_changes().is_empty());
        assert!(w.editor.take_notice().is_none());
        // Editing again, a click selects.
        w.editor.set_viewing(false);
        // The palette comes back, and the canvas settles beside it.
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let click = w.screen(u2.center(), pan);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["u2"]);
    }

    #[test]
    fn cut_and_paste_go_through_the_system_clipboard() {
        use hiero_editor::DiagramEditor;

        let mut w = Window::new();
        let rep = ElementId::from("u1");
        w.editor.eng.select(&rep);
        w.frame(vec![Event::Cut], Modifiers::NONE);
        let text = w.copied.clone().expect("cutting copies");
        assert!(w.editor.eng.element(&rep).is_none());
        assert_eq!(w.editor.take_changes().len(), 1);

        w.frame(vec![Event::Paste(text)], Modifiers::NONE);
        assert_eq!(w.editor.take_changes().len(), 1);
        let pasted = w
            .editor
            .eng
            .selected()
            .expect("the pasted actor is selected");
        assert_eq!((pasted.el.label.as_str(), pasted.rect.x), ("Rep", 40.0));

        // Other text isn't pasted, and the app is told why.
        w.frame(vec![Event::Paste("Hello".into())], Modifiers::NONE);
        assert!(w.editor.take_changes().is_empty());
        assert_eq!(
            w.editor.take_notice().as_deref(),
            Some("The clipboard doesn’t hold diagram elements.")
        );
    }

    #[test]
    fn tags_hide_their_elements_and_are_applied_by_clicking() {
        use hiero_core::tags::{DiagramScene, DiagramTag};
        let mut w = Window::new();
        let tag = |id: &str| DiagramTag {
            id: id.into(),
            name: id.to_uppercase(),
        };
        let scene = DiagramScene {
            id: "s".into(),
            name: "First".into(),
            tags: vec!["one".into()],
        };
        w.editor.set_tags(&[tag("one"), tag("two")], &[scene]);
        // Applying a tag: clicking an element puts it in the tag, and selects nothing.
        w.editor.apply_tag(Some("two"));
        let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
        let click = w.screen(crm.center(), Vec2::ZERO);
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.editor.eng.element(&"a1".into()).unwrap().tags, ["two"]);
        assert!(w.selection().is_empty());
        assert_eq!(w.editor.take_changes().len(), 1);
        // Again takes it out, and Escape stops applying.
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert!(w.editor.eng.element(&"a1".into()).unwrap().tags.is_empty());
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        w.frame(
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        w.drag(click, click, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.selection(), ["a1"]);
        // Applying a tag again keeps applying it; pressing empty canvas stops.
        w.editor.apply_tag(Some("two"));
        w.editor.apply_tag(Some("two"));
        assert_eq!(w.editor.applying_tag(), Some("two"));
        let empty = w.screen(Point::new(700.0, 600.0), Vec2::ZERO);
        w.drag(empty, empty, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.editor.applying_tag(), None);
        assert!(w.selection().is_empty());
        // Hiding the tag hides its element; while editing it's still drawn, faint.
        w.editor.toggle_tag("two");
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(
            w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
            [ElementId::from("a1")]
        );
        w.editor.set_all_tags(true);
        assert!(w.editor.tag_hidden().is_empty());
        // While viewing, the first scene shows only its tag, whatever was hidden by hand.
        w.editor.set_viewing(true);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(
            w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
            [ElementId::from("a1")]
        );
    }

    #[test]
    fn a_perspective_badge_is_drawn_as_its_element_is_in_a_scene_and_fades_nothing_then() {
        use hiero_core::tags::{DiagramScene, DiagramTag};
        let elements = serde_json::json!([
            { "id": "d1", "kind": "domain", "label": "Sales", "x": 600, "y": 40,
              "width": 400, "height": 300, "tags": ["one"] },
            { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40, "tags": ["one"],
              "perspectives": [{ "name": "Security", "value": "High" }] },
            { "id": "u2", "kind": "actor", "label": "Agent", "x": 240, "y": 40,
              "tags": ["one"] },
            { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300,
              "tags": ["two"], "perspectives": [{ "name": "Security" }] },
        ]);
        let id = |id: &str| ElementId::from(id);
        // Without scenes, what hasn't the perspective is faded, but a domain, round what it
        // holds, isn't; what has it is badged with its value, or else the perspective's name.
        let mut w = Window::with(elements.clone());
        w.editor.set_viewing(true);
        w.frame(vec![], Modifiers::NONE);
        w.editor.set_perspective(Some("Security"));
        let (faded, badged) = w.editor.perspective_marks(1000.0);
        assert_eq!(faded, [id("u2")]);
        assert_eq!(
            badged,
            [
                (id("a1"), "Security".into(), 1.0),
                (id("u1"), "High".into(), 1.0)
            ]
        );
        // With a scene showing only the tag "one", it decides what's seen: CRM, which it
        // hides, is drawn faint, and so is its badge; and nothing is faded for want of the
        // perspective.
        let mut w = Window::with(elements);
        let tag = |id: &str| DiagramTag {
            id: id.into(),
            name: id.to_uppercase(),
        };
        let scene = DiagramScene {
            id: "s".into(),
            name: "First".into(),
            tags: vec!["one".into()],
        };
        w.editor.set_tags(&[tag("one"), tag("two")], &[scene]);
        w.editor.set_viewing(true);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(
            w.editor.tag_hidden().into_iter().collect::<Vec<_>>(),
            [id("a1")]
        );
        w.editor.set_perspective(Some("Security"));
        let (faded, badged) = w.editor.perspective_marks(1000.0);
        assert!(faded.is_empty(), "{faded:?}");
        assert_eq!(
            badged,
            [
                (id("a1"), "Security".into(), 0.08),
                (id("u1"), "High".into(), 1.0)
            ]
        );
    }

    #[test]
    fn a_diagram_too_big_for_the_view_is_fitted_when_first_viewed_no_smaller_than_half() {
        use hiero_editor::DiagramEditor;
        // ERP sits far off, so the drawing is wider and taller than the window.
        let mut w = Window::wide();
        w.editor.set_viewing(true);
        w.editor.fit_when_first_viewed();
        w.frame(vec![], Modifiers::NONE);
        let zoom = w.editor.view().zoom;
        assert!((0.5..1.0).contains(&zoom), "{zoom}");
        // Only the first time: zoomed in again, it stays.
        w.editor.set_zoom_percent(100);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.editor.view().zoom, 1.0);
        // Opened for editing, it's left as it is.
        let mut w = Window::wide();
        w.editor.fit_when_first_viewed();
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.editor.view().zoom, 1.0);
    }

    #[test]
    fn showing_a_scene_scrolls_its_stages_header_into_view() {
        use hiero_core::tags::{DiagramScene, DiagramTag};
        let mut w = Window::with(serde_json::json!([
            { "id": "s1", "kind": "section", "label": "Explore", "x": 40, "y": 40,
              "width": 400, "tags": ["e"] },
            { "id": "s2", "kind": "section", "label": "Travel", "x": 2600, "y": 40,
              "width": 400 },
            { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
            { "id": "p1", "kind": "process", "label": "Pay", "x": 2700, "y": 300,
              "tags": ["t"] },
        ]));
        let tag = |id: &str| DiagramTag {
            id: id.into(),
            name: id.to_uppercase(),
        };
        let scene = |id: &str, tag: &str| DiagramScene {
            id: id.into(),
            name: id.into(),
            tags: vec![tag.into()],
        };
        w.editor.set_tags(
            &[tag("e"), tag("t")],
            &[scene("explore", "e"), scene("travel", "t")],
        );
        w.editor.set_viewing(true);
        w.time = Some(0.0);
        // Twice: the sidebar is narrower while viewing, and the canvas read is the last frame's.
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
        let shown = |w: &Window, x: f64| {
            let at = w.editor.view().transform(canvas).pos(Point::new(x, 60.0));
            canvas.x_range().contains(at.x)
        };
        // Viewing opens on the last scene, whose header, the section over what it shows of
        // its tag, comes into view.
        assert!(shown(&w, 2600.0) && shown(&w, 3000.0));
        assert!(!shown(&w, 40.0));
        // The first's comes into view once the camera has framed what the scene adds.
        w.editor.go_to_scene(0, 0.0);
        w.frame(vec![], Modifiers::NONE);
        w.time = Some(1.0);
        w.frame(vec![], Modifiers::NONE);
        assert!(shown(&w, 40.0));
    }

    #[test]
    fn playing_from_the_last_scene_fades_everything_then_starts_from_the_first() {
        let mut w = scene_window();
        let hidden = |w: &Window| {
            w.editor
                .tag_hidden()
                .into_iter()
                .map(|id| id.0)
                .collect::<Vec<_>>()
        };
        // Viewing opens on the last scene, which shows both tags.
        assert!(hidden(&w).is_empty());
        w.editor.toggle_play(0.0);
        w.frame(vec![], Modifiers::NONE);
        // Everything is faint, the elements in no tag too, as in no scene.
        assert_eq!(hidden(&w), ["b", "p", "s", "x"]);
        // Then the first scene comes in, and the others after it.
        w.time = Some(1.3);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(hidden(&w), ["p"]);
        w.time = Some(4.4);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(hidden(&w), ["b"]);
    }

    #[test]
    fn the_camera_eases_back_to_the_users_zoom_once_the_last_scene_played_is_in() {
        let mut w = scene_window();
        let run = |w: &mut Window, from: f64, to: f64| {
            let mut t = from;
            while t < to {
                t += 0.1;
                w.time = Some(t);
                w.frame(vec![], Modifiers::NONE);
            }
        };
        let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
        let before = w.editor.view().shown(canvas);
        // Paying, framed at 150%, then played on to the last, which shows all.
        w.editor.go_to_scene(1, 0.0);
        run(&mut w, 0.0, 4.0);
        assert!((w.editor.view().zoom - 1.5).abs() < 1e-6);
        w.editor.toggle_play(4.0);
        run(&mut w, 4.0, 12.0);
        // The camera framed all of it, then eased back to where the view was before it first
        // moved, at 100%, the zoom the user had, however it moved between the scenes.
        let view = w.editor.view();
        assert!((view.zoom - 1.0).abs() < 1e-3, "{view:?}");
        let after = view.shown(canvas);
        assert!(
            (after.x - before.x).abs() < 1.0 && (after.y - before.y).abs() < 1.0,
            "{before:?} {after:?}"
        );
    }

    /// Billing in the first scene and Paying in the second, with a server and an archive in no
    /// tag, so in every scene, while viewing at time 0.
    fn scene_window() -> Window {
        use hiero_core::tags::{DiagramScene, DiagramTag};
        let mut w = Window::with(serde_json::json!([
            { "id": "b", "kind": "application", "label": "Billing", "x": 400, "y": 0,
              "tags": ["bill"] },
            { "id": "s", "kind": "application", "label": "Server", "x": 400, "y": 300 },
            { "id": "p", "kind": "application", "label": "Paying", "x": 1400, "y": 900,
              "tags": ["pay"] },
            { "id": "x", "kind": "application", "label": "Archive", "x": 2600, "y": 1800 },
        ]));
        let tag = |id: &str| DiagramTag {
            id: id.into(),
            name: id.into(),
        };
        let scene = |id: &str, tags: &[&str]| DiagramScene {
            id: id.into(),
            name: id.into(),
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        };
        w.editor.set_tags(
            &[tag("bill"), tag("pay")],
            &[
                scene("billing", &["bill"]),
                scene("paying", &["pay"]),
                scene("all", &["bill", "pay"]),
            ],
        );
        w.editor.set_viewing(true);
        w.editor.set_zoom_percent(100);
        w.time = Some(0.0);
        // Twice: the sidebar is narrower while viewing, and the canvas read is the last frame's.
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        w
    }

    #[test]
    fn stepping_on_frames_what_a_scene_adds_easing_there() {
        let mut w = scene_window();
        let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
        let view_of = |w: &Window| w.editor.view();
        // The first scene is shown as it is.
        let first = view_of(&w);
        assert_eq!(first.zoom, 1.0);
        assert_eq!(w.editor.zoom_to_remember(), Some(100));
        // Paying shows the server too, which every scene shows: only Paying is framed, at
        // the most, 150%, in the middle of the view.
        w.editor.go_to_scene(1, 0.0);
        w.frame(vec![], Modifiers::NONE);
        w.time = Some(0.45);
        w.frame(vec![], Modifiers::NONE);
        let midway = view_of(&w).zoom;
        assert!(midway > 1.0 && midway < 1.5, "{midway}");
        w.time = Some(1.0);
        w.frame(vec![], Modifiers::NONE);
        let framed = view_of(&w);
        assert!((framed.zoom - 1.5).abs() < 1e-6, "{framed:?}");
        let paying = w.editor.eng.laid(&"p".into()).unwrap().rect.center();
        let at = framed.transform(canvas).pos(paying);
        assert!((at - canvas.center()).length() < 1.0, "{at:?} {canvas:?}");
        // The camera's zoom isn't kept as the user's own.
        assert_eq!(w.editor.zoom_to_remember(), None);
    }

    #[test]
    fn scrolling_or_zooming_stops_the_camera() {
        let mut w = scene_window();
        w.editor.go_to_scene(2, 0.0);
        w.frame(vec![], Modifiers::NONE);
        w.time = Some(0.3);
        w.frame(vec![], Modifiers::NONE);
        // The toolbar zooms in a step, and the camera leaves it there.
        w.editor.zoom_by(1);
        let zoomed = w.editor.view().zoom;
        w.time = Some(0.6);
        w.frame(vec![], Modifiers::NONE);
        w.time = Some(1.0);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.editor.view().zoom, zoomed);
        assert!(w.editor.zoom_to_remember().is_some());
    }

    #[test]
    fn dropping_a_palette_entry_adds_it_and_its_keys_still_work() {
        use crate::model::ConceptualKind;
        let mut w = Window::new();
        let count = |w: &Window| w.editor.eng.elements().len();
        let before = count(&w);
        // Application, the second entry, dragged onto the canvas.
        let button = w
            .ctx
            .read_response(w.salt.with(("palette", 1_usize)))
            .unwrap()
            .rect
            .center();
        let at = Point::new(900.0, 700.0);
        let to = w.screen(at, Vec2::ZERO);
        w.drag(button, to, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(count(&w), before + 1);
        let added = w.editor.eng.selected().unwrap().clone();
        assert_eq!(added.el.kind, ConceptualKind::Application);
        assert!(
            (added.rect.center().x - at.x).abs() <= 10.0,
            "{:?}",
            added.rect
        );
        // Then a key adds one under the pointer, the canvas focused as it is after the drop.
        let at = Point::new(500.0, 700.0);
        w.frame(
            vec![Event::PointerMoved(w.screen(at, Vec2::ZERO))],
            Modifiers::NONE,
        );
        w.key(egui::Key::Num1);
        assert_eq!(count(&w), before + 2);
        assert_eq!(
            w.editor.eng.selected().unwrap().el.kind,
            ConceptualKind::Actor
        );
    }

    #[test]
    fn a_palette_entrys_key_adds_it_where_the_pointer_is() {
        use crate::model::ConceptualKind;
        let mut w = Window::new();
        let press = |w: &mut Window, key: egui::Key, modifiers: Modifiers| {
            let event = |pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            w.frame(vec![event(true)], modifiers);
            w.frame(vec![event(false)], Modifiers::NONE);
        };
        let count = |w: &Window| w.editor.eng.elements().len();
        // 1 adds an actor centred under the pointer.
        let at = Point::new(700.0, 600.0);
        w.frame(
            vec![Event::PointerMoved(w.screen(at, Vec2::ZERO))],
            Modifiers::NONE,
        );
        press(&mut w, egui::Key::Num1, Modifiers::NONE);
        let added = w.editor.eng.selected().unwrap().clone();
        assert_eq!(added.el.kind, ConceptualKind::Actor);
        assert!((added.rect.center().x - at.x).abs() <= 10.0);
        assert!((added.rect.center().y - at.y).abs() <= 10.0);
        // A, the eleventh, adds storage; with Cmd held, nothing.
        press(&mut w, egui::Key::A, Modifiers::NONE);
        assert_eq!(
            w.editor.eng.selected().unwrap().el.props.component_type,
            Some(crate::model::ComponentType::Storage)
        );
        let before = count(&w);
        press(&mut w, egui::Key::Num2, Modifiers::COMMAND);
        assert_eq!(count(&w), before);
        // Off the canvas, at a free spot.
        w.frame(
            vec![Event::PointerMoved(Pos2::new(20.0, 400.0))],
            Modifiers::NONE,
        );
        press(&mut w, egui::Key::Num7, Modifiers::NONE);
        assert_eq!(count(&w), before + 1);
        assert_eq!(
            w.editor.eng.selected().unwrap().el.kind,
            ConceptualKind::Domain
        );
        // Not while typing.
        let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
        w.double_click(w.screen(crm.center(), Vec2::ZERO));
        press(&mut w, egui::Key::Num3, Modifiers::NONE);
        assert_eq!(count(&w), before + 1);
    }

    #[test]
    fn double_clicking_an_element_types_its_name_in_place() {
        let mut w = Window::new();
        let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
        let at = w.screen(crm.center(), Vec2::ZERO);
        w.double_click(at);
        w.type_text("Sales CRM");
        w.key(egui::Key::Enter);
        assert_eq!(w.label("a1"), "Sales CRM");
        assert_eq!(w.editor.eng.announcement, "Renamed CRM to Sales CRM.");
        // Escape leaves it as it was.
        w.double_click(at);
        w.type_text("Other");
        w.key(egui::Key::Escape);
        assert_eq!(w.label("a1"), "Sales CRM");
        // An empty name is refused, and the field stays open to say so, until Escape.
        w.double_click(at);
        w.key(egui::Key::Backspace);
        w.key(egui::Key::Enter);
        assert_eq!(w.label("a1"), "Sales CRM");
        w.type_text("CRM");
        w.key(egui::Key::Enter);
        assert_eq!(w.label("a1"), "CRM");
    }

    #[test]
    fn f2_types_the_focused_elements_name_in_place() {
        let mut w = Window::new();
        let crm = w.editor.eng.laid(&"a1".into()).unwrap().rect;
        let at = w.screen(crm.center(), Vec2::ZERO);
        w.drag(at, at, PointerButton::Primary, Modifiers::NONE);
        w.key(egui::Key::F2);
        w.type_text("ERP");
        w.key(egui::Key::Enter);
        assert_eq!(w.label("a1"), "ERP");
        // Clicking away saves too.
        w.key(egui::Key::F2);
        w.type_text("Billing");
        let away = w.screen(Point::new(900.0, 700.0), Vec2::ZERO);
        w.drag(away, away, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.label("a1"), "Billing");
    }

    #[test]
    fn double_clicking_an_arrows_text_or_line_types_its_text_in_place() {
        let mut w = Window::new();
        w.editor.eng.add_connection(&"u1".into(), &"a1".into());
        let id = w.editor.eng.connections()[0].id.clone();
        w.frame(vec![], Modifiers::NONE);
        let line = Conceptual::arrow_lines(&w.editor.eng, w.editor.eng.layout(), None)
            .into_iter()
            .find(|l| l.id == id)
            .unwrap();
        let middle = Point::new(
            f64::midpoint(line.from.x, line.to.x),
            f64::midpoint(line.from.y, line.to.y),
        );
        // The line gives an arrow with no text some.
        w.double_click(w.screen(middle, Vec2::ZERO));
        w.type_text("Logs");
        // Its text wraps, so Shift+Enter starts a new line, and Enter saves.
        let shift_enter = Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        };
        w.frame(vec![shift_enter], Modifiers::SHIFT);
        w.type_text("calls");
        w.key(egui::Key::Enter);
        let label = |w: &Window| w.editor.eng.connection(&id).unwrap().props.label.clone();
        assert_eq!(label(&w).as_deref(), Some("Logs\ncalls"));
        // The text itself, where it's drawn, opens it too; cleared, it's taken away.
        let (_, _, rect) = Conceptual::arrow_texts(&w.editor.eng, w.editor.eng.layout())
            .into_iter()
            .find(|(a, field, _)| *a == id && *field == ArrowText::Label)
            .unwrap();
        w.double_click(w.screen(rect.center(), Vec2::ZERO));
        w.key(egui::Key::Backspace);
        w.key(egui::Key::Enter);
        assert_eq!(label(&w), None);
        assert_eq!(w.editor.eng.announcement, "Arrow's text removed.");
    }

    #[test]
    fn double_clicking_a_description_types_it_in_place_over_several_lines() {
        use hiero_core::scene::placed_texts;
        let mut w = Window::with(serde_json::json!([
            { "id": "a1", "kind": "application", "label": "CRM",
              "description": "Logs calls", "x": 40, "y": 300 },
        ]));
        let scene = Conceptual::scene(&w.editor.eng, w.editor.eng.layout(), None);
        let at = |text: &str| {
            let placed = placed_texts(&scene.nodes)
                .into_iter()
                .find(|t| t.text == text)
                .unwrap();
            placed.rect(&ESTIMATE).center()
        };
        let (description, name) = (at("Logs calls"), at("CRM"));
        w.double_click(w.screen(description, Vec2::ZERO));
        w.type_text("Logs calls");
        // Shift+Enter starts a new line, and Enter saves.
        let shift_enter = Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        };
        w.frame(vec![shift_enter], Modifiers::SHIFT);
        w.type_text("and e-mails");
        w.key(egui::Key::Enter);
        let element = w.editor.eng.element(&"a1".into()).unwrap();
        assert_eq!(
            element.description.as_deref(),
            Some("Logs calls\nand e-mails")
        );
        assert_eq!(element.label, "CRM");
        assert_eq!(w.editor.eng.announcement, "CRM's description changed.");
        // Its name still opens its name.
        w.double_click(w.screen(name, Vec2::ZERO));
        w.type_text("Sales CRM");
        w.key(egui::Key::Enter);
        assert_eq!(w.label("a1"), "Sales CRM");
    }

    #[test]
    fn the_toolbar_sets_a_relationships_cardinality() {
        use crate::model::EntityRelation;
        use hiero_editor::formatting::Format;
        let elements = serde_json::from_value(serde_json::json!([
            { "id": "e1", "kind": "entity", "label": "Customer", "x": 40, "y": 40 },
            { "id": "e2", "kind": "entity", "label": "Order", "x": 400, "y": 40 },
        ]))
        .unwrap();
        let arrows = serde_json::from_value(serde_json::json!([
            { "id": "r1", "sourceId": "e1", "targetId": "e2" },
        ]))
        .unwrap();
        let eng = Engine::<Conceptual>::new(elements, arrows, DiagramColors::default())
            .with_measure(&ESTIMATE);
        let mut editor = Editor::new(eng, Id::unique("test"));
        editor.eng.selected_connection = Some("r1".into());
        let arrow = editor.formatting().arrow;
        assert_eq!(arrow.menus.len(), 1);
        assert_eq!(arrow.menus[0].title, "Relationship");
        assert_eq!(arrow.menus[0].value, "One to one");
        assert_eq!(arrow.menus[0].options[2].preview.marks.len(), 2);
        assert_eq!((arrow.bidirectional, arrow.payload), (None, None));

        editor.apply_format(&Format::ArrowMenu(
            "entity-relation",
            "Many to many".to_owned(),
        ));
        // Not a type or direction, which a relationship hasn't.
        editor.apply_format(&Format::ArrowMenu("mode", "Manual".to_owned()));
        editor.apply_format(&Format::Bidirectional(true));
        let props = &editor.eng.connection(&"r1".into()).unwrap().props;
        assert_eq!(props.entity_relation, EntityRelation::ManyToMany);
        assert!(!props.is_manual() && !props.bidirectional);
    }

    #[test]
    fn the_toolbar_sets_a_selected_arrows_type_direction_and_payload() {
        use hiero_core::model::ArrowPayload;
        use hiero_editor::formatting::Format;
        let elements = serde_json::from_value(serde_json::json!([
            { "id": "u1", "kind": "actor", "label": "Rep", "x": 40, "y": 40 },
            { "id": "a1", "kind": "application", "label": "CRM", "x": 40, "y": 300 },
        ]))
        .unwrap();
        let arrows = serde_json::from_value(serde_json::json!([
            { "id": "c1", "sourceId": "u1", "targetId": "a1" },
        ]))
        .unwrap();
        let eng = Engine::<Conceptual>::new(elements, arrows, DiagramColors::default())
            .with_measure(&ESTIMATE);
        let mut editor = Editor::new(eng, Id::unique("test"));
        editor.eng.selected_connection = Some("c1".into());
        let arrow = editor.formatting().arrow;
        assert_eq!(arrow.menus.len(), 1);
        assert_eq!(arrow.menus[0].value, "Automated");
        assert_eq!(arrow.menus[0].preview.dash, None);
        assert_eq!(arrow.menus[0].options[1].preview.dash, Some((4.0, 2.5)));
        assert_eq!(arrow.bidirectional, Some(false));
        assert_eq!(arrow.payload, Some(ArrowPayload::None));

        editor.apply_format(&Format::ArrowMenu("mode", "Manual".to_owned()));
        editor.apply_format(&Format::Bidirectional(true));
        editor.apply_format(&Format::Payload(ArrowPayload::File));
        let props = &editor.eng.connection(&"c1".into()).unwrap().props;
        assert!(props.is_manual());
        assert!(props.bidirectional);
        assert_eq!(props.payload, ArrowPayload::File);

        editor.apply_format(&Format::ArrowMenu("mode", "Automated".to_owned()));
        let props = &editor.eng.connection(&"c1".into()).unwrap().props;
        assert_eq!(props.mode, None, "automated is left unset");
    }
}
