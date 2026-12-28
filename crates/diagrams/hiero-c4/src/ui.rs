//! The C4 type's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::engine::{Conn, DiagramType, El, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::ConnectionId;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{ColorChoice, ElementFormatting, Format};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, DiagramView, PropsCx};

use hiero_core::count::InstanceCount;

use crate::model::{
    ARROW_DESCRIPTION_MAX, ARROW_TECHNOLOGY_MAX, BoundaryType, C4, C4Kind, Color, ContainerType,
    DESCRIPTION_MAX, MAX_INSTANCE_COUNT, RelationshipKind, TECHNOLOGY_MAX, TYPE_NAME_MAX,
};
use crate::rules::{
    arrow_title, is_deployment_node, normalized_arrow, normalized_details, shape_of,
};
use crate::scene::{drawn_arrows, scene_of};
use crate::structurizr_ui::{details_section, look_section};

/// The shape an element's kind gives it, named, such as "Database", for the Look's Default.
fn kind_shape(element: &El<C4>) -> &'static str {
    match element.kind {
        C4Kind::Person => "Person",
        C4Kind::Component => "Component",
        C4Kind::Container if element.props.container_type.is_some() => {
            ContainerType::label(element.props.container_type)
        }
        _ => "Box",
    }
}

/// The most an order can be, in characters.
const ORDER_MAX: usize = 20;

/// The fields that say what an element is: a container's type, a boundary's, or for a person or
/// a software system, a type of its own. Changes `with` and returns the field changed.
fn type_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, C4>,
    element: &Laid<C4>,
    with: &mut El<C4>,
) -> Option<&'static str> {
    let props = &element.el.props;
    let mut field = None;
    if element.el.kind == C4Kind::Container {
        let options: Vec<(ContainerType, String)> = ContainerType::CHOICES
            .into_iter()
            .flatten()
            .map(|t| (t, ContainerType::label(Some(t)).to_owned()))
            .collect();
        if let Some(chosen) = widgets::select(
            ui,
            cx.field_id(element.id(), "container-type"),
            "Container type",
            &props.container_type,
            Some(ContainerType::label(None)),
            &options,
        ) {
            with.props.container_type = chosen;
            field = Some("container-type");
        }
    }
    if element.el.kind == C4Kind::Boundary {
        widgets::label(ui, "Boundary type", false);
        // An enterprise, which only comes from Structurizr, is offered only to one already.
        let own = props
            .boundary_type
            .filter(|t| *t == BoundaryType::Enterprise);
        ui.horizontal_wrapped(|ui| {
            for value in BoundaryType::CHOICES.into_iter().chain(own.map(Some)) {
                if ui
                    .radio_value(
                        &mut with.props.boundary_type,
                        value,
                        BoundaryType::label(value),
                    )
                    .changed()
                {
                    field = Some("boundary-type");
                }
            }
        });
    }
    // Blank shows the usual type, which the label names.
    if element.el.kind.has_custom_type()
        && let Some(type_name) = text_field(
            ui,
            cx.field_id(element.id(), "type"),
            if element.el.kind == C4Kind::Person {
                "Type (blank for Person)"
            } else {
                "Type (blank for Software System)"
            },
            props.type_name.as_deref().unwrap_or_default(),
            false,
            |t| validate_length("Type", t, TYPE_NAME_MAX),
        )
    {
        with.props.type_name = Some(type_name).filter(|t| !t.trim().is_empty());
        field = Some("type");
    }
    field
}

/// An element's technology and description, and how many of a deployment node there are.
/// Changes `with` and returns the field changed.
fn text_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, C4>,
    element: &Laid<C4>,
    with: &mut El<C4>,
) -> Option<&'static str> {
    let props = &element.el.props;
    let mut field = None;
    let deployment_node = is_deployment_node(&element.el);
    if (element.el.kind.has_technology() || deployment_node)
        && let Some(technology) = text_field(
            ui,
            cx.field_id(element.id(), "technology"),
            "Technology",
            props.technology.as_deref().unwrap_or_default(),
            false,
            |t| validate_length("Technology", t, TECHNOLOGY_MAX),
        )
    {
        with.props.technology = Some(technology).filter(|t| !t.trim().is_empty());
        field = Some("technology");
    }
    // How many of a deployment node there are, such as 3 or "2-6".
    if deployment_node
        && let Some(count) = text_field(
            ui,
            cx.field_id(element.id(), "instances"),
            "Instances",
            &props
                .instance_count
                .map(|c| c.to_string())
                .unwrap_or_default(),
            false,
            |t| {
                if t.trim().is_empty() {
                    Ok(())
                } else {
                    InstanceCount::parse(t, MAX_INSTANCE_COUNT).map(|_| ())
                }
            },
        )
    {
        with.props.instance_count = InstanceCount::parse(&count, MAX_INSTANCE_COUNT)
            .ok()
            .filter(|c| !c.is_one());
        field = Some("instances");
    }
    if let Some(description) = text_field(
        ui,
        cx.field_id(element.id(), "description"),
        "Description",
        element.el.description.as_deref().unwrap_or_default(),
        true,
        |t| validate_length("Description", t, DESCRIPTION_MAX),
    ) {
        with.description = Some(description).filter(|d| !d.trim().is_empty());
        field = Some("description");
    }
    field
}

/// Whether `text` can be a dynamic diagram's step's order, such as "1.2".
fn valid_order(text: &str) -> Result<(), String> {
    let t = text.trim();
    if t.chars().count() > ORDER_MAX {
        Err(format!("An order must be {ORDER_MAX} characters or fewer."))
    } else if !t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        Err("An order can only have letters, digits, dots, hyphens and underscores.".into())
    } else {
        Ok(())
    }
}

impl DiagramView for C4 {
    fn element_formatting(_eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let choices = Color::CHOICES
            .into_iter()
            .map(|c| {
                let colors = Color::colors(c);
                ColorChoice {
                    value: Color::label(c).to_owned(),
                    label: Color::label(c).to_owned(),
                    fill: colors.fill.to_owned(),
                    border: colors.border.to_owned(),
                }
            })
            .collect();
        ElementFormatting {
            color: Some((Color::label(element.el.props.color).to_owned(), choices)),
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
        let color = Color::CHOICES
            .into_iter()
            .find(|c| Color::label(*c) == value)?;
        let mut with = element.el.clone();
        with.props.color = color;
        Some(with)
    }

    /// The blue border every element starts with. A C4 model's views set their own, from its
    /// styles (see `Editor::set_palette_colors`).
    fn palette_color(
        _eng: &Engine<Self>,
        _entry: &'static hiero_core::model::KindInfo<crate::model::C4Kind>,
    ) -> Option<String> {
        Some(hiero_core::palette::BLUE.border.to_owned())
    }

    const HELP: &'static str = crate::HELP;

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        let arrows = drawn_arrows(eng, layout);
        hiero_editor::texts_of(arrows.iter().map(|a| (&a.id, &a.look)), eng.measure())
    }

    hiero_editor::arrow_text_methods!(crate::model::C4Arrow, description, Description);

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

    /// A person's or robot's reaches up over the half of its circle above its box, so the
    /// circle picks it too.
    fn drawn_rect(_eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        let rect = element.rect;
        if shape_of(&element.el).has_figure_circle() {
            let r = hiero_core::c4::PERSON_CIRCLE_RADIUS;
            Rect::new(rect.x, rect.y - r, rect.width, rect.height + r)
        } else {
            rect
        }
    }

    fn link_mark_at(_eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        shape_of(&element.el).link_mark_at(element.rect)
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let props = &element.el.props;
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        field = type_fields(ui, cx, element, &mut with).or(field);
        field = text_fields(ui, cx, element, &mut with).or(field);
        widgets::label(ui, "Color", false);
        ui.horizontal_wrapped(|ui| {
            for value in Color::CHOICES {
                if ui
                    .radio_value(&mut with.props.color, value, Color::label(value))
                    .changed()
                {
                    field = Some("color");
                }
            }
        });
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        if look_section(
            ui,
            cx.field_id(element.id(), "look"),
            &mut with.props,
            element.el.kind != C4Kind::Boundary,
            kind_shape(&element.el),
        ) {
            field = Some("look");
        }
        // Last, as it's only for Structurizr. A group is only a name there, with nothing more.
        if props.boundary_type != Some(BoundaryType::Group)
            && let Some(details) = details_section(
                ui,
                cx.field_id(element.id(), "details"),
                &with.props.details,
            )
        {
            with.props.details = normalized_details(details);
            field = Some("details");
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
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "description"),
            "Description",
            current.description.as_deref().unwrap_or_default(),
            false,
            |t| validate_length("Description", t, ARROW_DESCRIPTION_MAX),
        ) {
            arrow.description = Some(v);
            field = Some("description");
        }
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "technology"),
            "Technology",
            current.technology.as_deref().unwrap_or_default(),
            false,
            |t| validate_length("Technology", t, ARROW_TECHNOLOGY_MAX),
        ) {
            arrow.technology = Some(v);
            field = Some("technology");
        }
        // A dynamic diagram's step has an order, and can be an answer to an earlier one.
        let dynamic = cx.eng.settings().is_subtype("dynamic");
        if dynamic
            && let Some(v) = text_field(
                ui,
                cx.arrow_field_id(&id, "order"),
                "Order",
                current.order.as_deref().unwrap_or_default(),
                false,
                valid_order,
            )
        {
            arrow.order = Some(v);
            field = Some("order");
        }
        widgets::label(ui, "Interaction", false);
        let mut kinds = vec![
            (None, "Synchronous"),
            (Some(RelationshipKind::Async), "Asynchronous, drawn dotted"),
        ];
        if dynamic {
            kinds.push((
                Some(RelationshipKind::Return),
                "An answer to an earlier step",
            ));
        }
        for (value, label) in kinds {
            if ui.radio_value(&mut arrow.kind, value, label).changed() {
                field = Some("kind");
            }
        }
        if let Some(details) =
            details_section(ui, cx.arrow_field_id(&id, "details"), &current.details)
        {
            arrow.details = details;
            field = Some("details");
        }
        if let Some(field) = field {
            let arrow = normalized_arrow(arrow);
            if C4::validate_arrow(&arrow).is_ok() && arrow != current {
                let target = id.clone();
                cx.apply(Some(format!("{id}:{field}")), move |eng| {
                    eng.set_connection_props(&target, arrow);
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

#[cfg(test)]
mod tests {
    use super::*;
    use hiero_editor::DiagramEditor;
    use hiero_editor::testing::Window;

    #[test]
    fn the_help_says_how_to_choose_types() {
        assert_eq!(C4::HELP.lines().count(), 8);
        assert!(C4::HELP.contains("Container type"));
        assert!(C4::HELP.contains("in Settings"));
    }
    /// How far below the canvas's top edge a person at `y` has their head drawn, on opening.
    fn head_below_the_edge(y: f64, viewing: bool) -> f32 {
        let mut w = Window::<C4>::with(serde_json::json!([
            { "id": "u", "kind": "person", "label": "Customer", "x": 40, "y": y },
        ]));
        if viewing {
            w.editor.set_viewing(true);
        }
        w.frame(vec![], egui::Modifiers::NONE);
        let canvas = w.ctx.read_response(w.salt.with("canvas")).unwrap().rect;
        let head = w
            .editor
            .view()
            .transform(canvas)
            .pos(Point::new(40.0, y - 30.0));
        head.y - canvas.top()
    }

    #[test]
    fn a_persons_whole_head_shows_on_opening_however_near_the_top_they_are() {
        for y in [40.0, 20.0, 0.0, -200.0, 200.0] {
            for viewing in [false, true] {
                let below = head_below_the_edge(y, viewing);
                assert!(below >= 0.0, "at {y}, viewing {viewing}: {below}");
            }
        }
    }
}
