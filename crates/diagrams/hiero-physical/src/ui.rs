//! The physical diagram's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::count::InstanceCount;
use hiero_core::engine::{Conn, DiagramType, Engine, Laid};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::link_mark_corner;
use hiero_core::model::ElementId;
use hiero_core::name_size::font_size_choices;
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{
    ColorChoice, ElementFormatting, Format, LayerOrder, OrderChoices, TextAlign, VerticalAlign,
};
use hiero_editor::theme::row_button;
use hiero_editor::widgets::{self, checkbox, select, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::icon_drop::drop_svgs;
use crate::model::{
    DatabaseType, GENERIC_DATABASE, MAX_INSTANCE_COUNT, NameAlign, NamePosition, Physical,
    PhysicalArrow, ServerType, ZoneColor,
};
use crate::scene::{drawn_arrows, scene_of, selection_box, zone_name_position};
use crate::zones::{is_stacked, reorder_zone, stack_holder_of, zone_order};

/// Reads an instance count: empty is one; otherwise a whole number from 1 to 9999.
/// A count as typed, such as "3", "50+", or "50-100". Empty means one.
fn parse_count(text: &str) -> Result<Option<InstanceCount>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    InstanceCount::parse(text, MAX_INSTANCE_COUNT).map(Some)
}

/// The sizes to choose from for a zone's name, each with its name.
fn size_choices(current: u32) -> Vec<(u32, String)> {
    font_size_choices(current)
        .into_iter()
        .map(|size| (size, format!("{size} px")))
        .collect()
}

/// A zone's name's size and where it sits, changed in `with`. Returns the field changed.
fn name_format_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, Physical>,
    element: &Laid<Physical>,
    with: &mut hiero_core::engine::El<Physical>,
) -> Option<&'static str> {
    let props = &element.el.props;
    let mut field = None;
    let size = props.font_size();
    if let Some(Some(v)) = select(
        ui,
        cx.field_id(element.id(), "font-size"),
        "Font size",
        &Some(size),
        None,
        &size_choices(size),
    ) {
        with.props.font_size = Some(v);
        field = Some("font-size");
    }
    if let Some(v) = select(
        ui,
        cx.field_id(element.id(), "name-position"),
        "Vertical position",
        &props.name_position,
        Some("Default"),
        &[
            (NamePosition::Top, "Top".to_owned()),
            (NamePosition::Bottom, "Bottom".to_owned()),
        ],
    ) {
        with.props.name_position = v;
        field = Some("name-position");
    }
    let aligned = [NameAlign::Center, NameAlign::Right]
        .map(|align| (align, NameAlign::label(Some(align)).to_owned()));
    if let Some(v) = select(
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

/// Whether a zone outside a network is an overlay, changed in `with`, and buttons to change
/// places with the zones over and under it. Returns whether the first changed.
fn standalone_zone_fields(
    ui: &mut Ui,
    cx: &mut PropsCx<'_, Physical>,
    element: &Laid<Physical>,
    with: &mut hiero_core::engine::El<Physical>,
) -> bool {
    let changed = checkbox(ui, &mut with.props.overlay, "Overlay").changed();
    let Some(order) = zone_order(cx.eng, element.id()) else {
        return changed;
    };
    widgets::label(ui, "Layer order", false);
    ui.horizontal(|ui| {
        for (order, enabled) in [
            (LayerOrder::Backward, order.backward),
            (LayerOrder::Forward, order.forward),
        ] {
            let button = ui.add_enabled_ui(enabled, |ui| row_button(ui, order.label()));
            if button.inner.clicked() {
                let id = element.id().clone();
                cx.apply(None, move |eng| {
                    reorder_zone(eng, &id, order == LayerOrder::Forward);
                });
            }
        }
    });
    changed
}

impl DiagramView for Physical {
    fn element_formatting(eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let (kind, props) = (element.el.kind, &element.el.props);
        let mut formatting = ElementFormatting::default();
        if kind.has_name_format() {
            formatting.align = Some(match props.name_align {
                None => TextAlign::Left,
                Some(NameAlign::Center) => TextAlign::Center,
                Some(NameAlign::Right) => TextAlign::Right,
            });
            formatting.vertical_align = Some(match zone_name_position(eng, &element.el) {
                NamePosition::Top => VerticalAlign::Top,
                NamePosition::Bottom => VerticalAlign::Bottom,
            });
            let size = props.font_size();
            formatting.font_size = Some((size, size_choices(size)));
        }
        // A zone's colour, unless it's stacked and takes its colour from below, as in its
        // properties.
        if kind.has_zone_color() && !is_stacked(eng, &element.el) {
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
            let current = props.zone_color.map_or(blue, ZoneColor::info);
            formatting.color = Some((current.label.to_owned(), choices));
            formatting.overlay = kind.has_overlay().then_some(props.overlay);
            formatting.order = zone_order(eng, element.id()).map(|order| OrderChoices {
                backward: order.backward,
                forward: order.forward,
            });
        }
        formatting
    }

    fn with_format(
        eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        let kind = element.el.kind;
        let mut with = element.el.clone();
        let props = &mut with.props;
        match format {
            Format::Color(value) if kind.has_zone_color() && !is_stacked(eng, &element.el) => {
                props.zone_color = if *value == crate::model::BLUE_ZONE.label {
                    None
                } else {
                    Some(*ZoneColor::ALL.iter().find(|c| c.info().label == value)?)
                };
            }
            Format::Overlay(on) if kind.has_overlay() && !is_stacked(eng, &element.el) => {
                props.overlay = *on;
            }
            Format::Align(align) if kind.has_name_format() => {
                props.name_align = match align {
                    TextAlign::Left => None,
                    TextAlign::Center => Some(NameAlign::Center),
                    TextAlign::Right => Some(NameAlign::Right),
                };
            }
            Format::VerticalAlign(align) if kind.has_name_format() => {
                props.name_position = Some(match align {
                    VerticalAlign::Top => NamePosition::Top,
                    VerticalAlign::Bottom => NamePosition::Bottom,
                });
            }
            Format::FontSize(size) if kind.has_name_format() => props.font_size = Some(*size),
            _ => return None,
        }
        Some(with)
    }

    fn reorder(eng: &mut Engine<Self>, id: &ElementId, order: LayerOrder) {
        reorder_zone(eng, id, order == LayerOrder::Forward);
    }

    const TAKES_FILES: bool = true;

    /// SVG files, as icons.
    fn drop_files(
        eng: &mut Engine<Self>,
        files: &[(String, Vec<u8>)],
        at: Point,
    ) -> Option<String> {
        drop_svgs(eng, files, at)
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
            if standalone_zone_fields(ui, cx, element, &mut with) {
                field = Some("overlay");
            }
        }
        if kind.has_name_format()
            && let Some(changed) = name_format_fields(ui, cx, element, &mut with)
        {
            field = Some(changed);
        }
        if kind.has_icon()
            && let Some(icon) = widgets::svg_drop_field(
                ui,
                cx.field_id(element.id(), "icon"),
                "Icon",
                element.el.props.icon.as_deref(),
            )
        {
            with.props.icon = icon;
            field = Some("icon");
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
mod tests;
