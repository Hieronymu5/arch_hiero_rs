//! The physical diagram's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::count::InstanceCount;
use hiero_core::engine::{Conn, DiagramType, Engine, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::link_mark_corner;
use hiero_core::perspectives;
use hiero_core::perspectives::Perspective;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{ColorChoice, ElementFormatting, Format};
use hiero_editor::widgets::{self, checkbox, select, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::model::{
    DatabaseType, GENERIC_DATABASE, MAX_INSTANCE_COUNT, Physical, PhysicalArrow, PhysicalKind,
    ServerType, ZoneColor,
};
use crate::rules::{is_stacked, stack_holder_of};
use crate::scene::{drawn_arrows, scene_of, selection_box};

/// Reads an instance count: empty is one; otherwise a whole number from 1 to 9999.
/// A count as typed, such as "3", "50+", or "50-100". Empty means one.
fn parse_count(text: &str) -> Result<Option<InstanceCount>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    InstanceCount::parse(text, MAX_INSTANCE_COUNT).map(Some)
}

impl DiagramView for Physical {
    fn element_formatting(eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        // A zone's colour, unless it's stacked and takes its colour from below, as in its
        // properties.
        if !element.el.kind.has_zone_color() || is_stacked(eng, &element.el) {
            return ElementFormatting::default();
        }
        let blue = crate::model::BLUE_ZONE;
        let choices = std::iter::once(blue)
            .chain(ZoneColor::ALL.iter().map(|c| c.info()))
            .map(|c| ColorChoice {
                value: c.label.to_owned(),
                label: c.label.to_owned(),
                fill: c.fill.to_owned(),
                border: c.border.to_owned(),
            })
            .collect();
        let current = element.el.props.zone_color.map_or(blue, ZoneColor::info);
        ElementFormatting {
            color: Some((current.label.to_owned(), choices)),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let Format::Color(value) = format else {
            return None;
        };
        if !element.el.kind.has_zone_color() || is_stacked(eng, &element.el) {
            return None;
        }
        let mut with = element.el.clone();
        with.props.zone_color = if *value == crate::model::BLUE_ZONE.label {
            None
        } else {
            Some(*ZoneColor::ALL.iter().find(|c| c.info().label == value)?)
        };
        Some(with)
    }

    /// Its border, or a yellow fill itself, which would otherwise read as brown.
    fn palette_color(
        eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<crate::model::PhysicalKind>,
    ) -> Option<String> {
        let fill = entry.kind.fill().of(eng.colors());
        Some(if hiero_core::color::is_yellow_fill(fill) {
            fill.to_owned()
        } else {
            hiero_core::color::border_for(fill)
        })
    }

    const HELP: &'static str = crate::HELP;

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        // An arrow drawn on the line of the one back the other way selects with that line.
        drawn_arrows(eng, layout)
            .into_iter()
            .flat_map(|a| {
                // Either one bends the line through the corners of the first.
                // Its protocol and port, dragged along it, belong to the arrow drawn, not the
                // one back on its line.
                let labels = a.look.label_rects(eng.measure());
                let line = |id: hiero_core::model::ConnectionId| ArrowLine {
                    labels: if id == a.id {
                        labels.clone()
                    } else {
                        Vec::new()
                    },
                    id,
                    from: a.look.from,
                    to: a.look.to,
                    boxes: a.look.tag.iter().map(|t| t.rect).collect(),
                    bend: Some(Bend {
                        id: a.id.clone(),
                        line: a.bend.clone(),
                    }),
                };
                std::iter::once(line(a.id.clone())).chain(a.reverse.clone().map(line))
            })
            .collect()
    }

    fn perspectives(eng: &Engine<Self>) -> Vec<String> {
        perspectives::names(
            eng.elements()
                .iter()
                .map(|e| e.props.perspectives.as_slice()),
        )
    }

    /// A network or zone, round what it holds, shows its value from the perspective when it has one, but isn't faded
    /// when it hasn't.
    fn drawn_rect(eng: &Engine<Self>, element: &Laid<Self>) -> Rect {
        selection_box(eng, element)
    }

    fn link_mark_at(eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        link_mark_corner(selection_box(eng, element))
    }

    fn connect_handle_at(eng: &Engine<Self>, element: &Laid<Self>) -> Option<Point> {
        let r = selection_box(eng, element);
        Some(Point::new(r.right(), r.y + r.height / 2.0))
    }

    fn badge_corner(eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        let r = selection_box(eng, element);
        Point::new(r.right(), r.y)
    }

    fn perspective_of(element: &Laid<Self>, name: &str) -> Option<Option<Perspective>> {
        let shown = perspectives::shown(&element.el.props.perspectives, name);
        if shown.is_none() && matches!(element.el.kind, PhysicalKind::Network | PhysicalKind::Zone)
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
        if kind.has_server_type() {
            let options: Vec<(ServerType, String)> = ServerType::ALL
                .iter()
                .map(|t| (*t, t.label().to_owned()))
                .collect();
            if let Some(v) = select(
                ui,
                cx.field_id(element.id(), "server-type"),
                "Server type",
                &element.el.props.server_type,
                Some("Physical"),
                &options,
            ) {
                with.props.server_type = v;
                field = Some("server-type");
            }
        }
        if kind.has_database_type() {
            let options: Vec<(DatabaseType, String)> = DatabaseType::ALL
                .iter()
                .map(|t| {
                    (
                        *t,
                        format!("{} ({})", t.info().label, t.info().abbreviation),
                    )
                })
                .collect();
            let generic = format!(
                "{} ({})",
                GENERIC_DATABASE.label, GENERIC_DATABASE.abbreviation
            );
            if let Some(v) = select(
                ui,
                cx.field_id(element.id(), "database-type"),
                "Database type",
                &element.el.props.database_type,
                Some(&generic),
                &options,
            ) {
                with.props.database_type = v;
                field = Some("database-type");
            }
        }
        if let Some((label, _)) = kind.instances() {
            let current = element
                .el
                .props
                .instance_count
                .map(|c| c.to_string())
                .unwrap_or_default();
            if let Some(text) = text_field(
                ui,
                cx.field_id(element.id(), "instances"),
                label,
                &current,
                false,
                |t| parse_count(t).map(|_| ()),
            ) && let Ok(count) = parse_count(&text)
            {
                with.props.instance_count = count;
                field = Some("instances");
            }
        }
        if kind.has_zone_color() && !is_stacked(cx.eng, &element.el) {
            let options: Vec<(ZoneColor, String)> = ZoneColor::ALL
                .iter()
                .map(|c| (*c, c.info().label.to_owned()))
                .collect();
            if let Some(v) = select(
                ui,
                cx.field_id(element.id(), "zone-color"),
                "Color",
                &element.el.props.zone_color,
                Some("Blue"),
                &options,
            ) {
                with.props.zone_color = v;
                field = Some("zone-color");
            }
        }
        if kind.has_firewall() && checkbox(ui, &mut with.props.firewall, "Firewall").changed() {
            field = Some("firewall");
        }
        // A zone in a network stays in one.
        let required = stack_holder_of(cx.eng, element).is_some();
        let parent = cx.parent_field(ui, element, required);
        if parent.is_some() {
            field = Some("parent");
        }
        if let Some(perspectives) = widgets::perspectives_field(
            ui,
            cx.field_id(element.id(), "perspectives"),
            &element.el.props.perspectives,
            false,
        ) {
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
        let mut field = None;
        let required = |name: &'static str, max: usize| {
            move |t: &str| {
                if t.trim().is_empty() {
                    Err(format!("Enter a {}.", name.to_lowercase()))
                } else {
                    hiero_core::engine::validate_length(name, t, max)
                }
            }
        };
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "protocol"),
            "Protocol",
            &current.protocol,
            false,
            required("Protocol", crate::model::PROTOCOL_MAX),
        ) {
            arrow.protocol = v.trim().to_owned();
            field = Some("protocol");
        }
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "port"),
            "Port",
            &current.port,
            false,
            required("Port", crate::model::PORT_MAX),
        ) {
            arrow.port = v.trim().to_owned();
            field = Some("port");
        }
        if let Some(field) = field
            && Physical::validate_arrow(&arrow).is_ok()
            && arrow != current
        {
            cx.apply(Some(format!("{id}:{field}")), move |eng| {
                eng.set_connection_props(&id, arrow);
            });
        }
        cx.routing_field(ui, connection);
    }

    fn arrow_title(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        outgoing: bool,
        other: &str,
    ) -> String {
        let tag = connection.props.tag();
        let over = if tag.is_empty() {
            String::new()
        } else {
            format!(" over {tag}")
        };
        format!("{} {other}{over}", if outgoing { "To" } else { "From" })
    }
}

/// The arrow type, for callers that build arrows by hand.
pub type Arrow = PhysicalArrow;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PhysicalColors;

    #[test]
    fn the_toolbar_colours_a_zone_blue_by_leaving_its_colour_out() {
        let eng = Engine::<Physical>::new_diagram(PhysicalColors::default());
        let zone = eng
            .layout()
            .iter()
            .find(|l| l.el.kind.has_zone_color() && !is_stacked(&eng, &l.el))
            .unwrap()
            .clone();
        let (current, choices) = Physical::element_formatting(&eng, &zone).color.unwrap();
        let labels: Vec<&str> = choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Blue", "Red", "Yellow", "Green"]);
        let red = Physical::with_format(&eng, &zone, &Format::Color("Red".into())).unwrap();
        assert_eq!(red.props.zone_color, Some(ZoneColor::Red));
        let blue = Physical::with_format(&eng, &zone, &Format::Color("Blue".into())).unwrap();
        assert_eq!(blue.props.zone_color, None);
        assert_eq!(
            current,
            zone.el.props.zone_color.map_or("Blue", |c| c.info().label)
        );
    }

    /// An editor on a physical diagram, driven by events.
    type Window = hiero_editor::testing::Window<Physical>;

    /// Where element `id` is drawn, on the canvas.
    fn rect(w: &Window, id: &str) -> hiero_core::geometry::Rect {
        let laid = w.editor.eng.layout();
        laid.iter().find(|l| l.el.id.as_str() == id).unwrap().rect
    }

    #[test]
    fn a_server_is_selected_with_a_box_and_renamed_by_double_clicking() {
        let mut w = Window::with(serde_json::json!([
            { "id": "n1", "kind": "network", "label": "Internet", "x": 40, "y": 40 },
            { "id": "s1", "kind": "server", "label": "Web", "parentId": "n1", "x": 80, "y": 100 },
        ]));
        let (network, server) = (rect(&w, "n1"), rect(&w, "s1"));
        // A box from outside the network to just past the server holds all of the server and
        // only part of the network, so it selects only the server.
        let from = w.at(network.x - 20.0, network.y - 20.0);
        let to = w.at(
            server.x + server.width + 10.0,
            server.y + server.height + 10.0,
        );
        w.drag(
            from,
            to,
            egui::PointerButton::Primary,
            egui::Modifiers::NONE,
        );
        assert_eq!(w.selection(), ["s1"]);
        // Double-clicking it edits its name, and Enter keeps the new one.
        let centre = server.center();
        w.double_click(w.at(centre.x, centre.y));
        w.type_text("Web tier");
        w.key(egui::Key::Enter);
        assert_eq!(w.label("s1"), "Web tier");
    }
}
