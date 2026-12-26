//! The deployed component diagram's properties panel and its place in the shared editor.

use egui::Ui;
use hiero_core::count::InstanceCount;
use hiero_core::engine::{El, Engine, Laid, validate_length};
use hiero_core::legend::{LegendBeside, Stamp};
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::widgets::{self, select, text_field};
use hiero_editor::{DiagramView, PropsCx};

use crate::layout::is_layer;
use crate::model::{
    CHARACTERISTICS_MAX, DESCRIPTION_MAX, Dependency, DeployedComponent, MAX_DESCRIPTION_ROWS,
    MAX_INSTANCE_COUNT, MAX_PROTOCOLS, PROTOCOLS_MAX, list_from,
};
use crate::rules::toggle_tech;
use crate::scene::scene_of;
use crate::tech_stack::{TECH_STACK, TechCategory};

/// A count as typed, such as "3", "50+", or "50-100". Empty means one.
fn parse_count(text: &str) -> Result<Option<InstanceCount>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    InstanceCount::parse(text, MAX_INSTANCE_COUNT).map(Some)
}

impl DiagramView for DeployedComponent {
    /// A layer's border, and a core component's for a component, as it starts.
    fn palette_color(
        _eng: &Engine<Self>,
        entry: &'static hiero_core::model::KindInfo<crate::model::DeployedKind>,
    ) -> Option<String> {
        Some(
            if entry.kind == crate::model::DeployedKind::Layer {
                crate::model::colors::LAYER_BORDER
            } else {
                hiero_core::palette::CORE_COMPONENT.border
            }
            .to_owned(),
        )
    }

    const HELP: &'static str = crate::HELP;

    fn legend(eng: &Engine<Self>, stamp: Stamp) -> Option<LegendBeside> {
        Some(crate::scene::legend_beside(eng, stamp))
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let mut field = None;
        if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        if is_layer(&element.el) {
            field = characteristics_field(ui, cx, element, &mut with).or(field);
            if let Some(field) = field {
                cx.commit(element, with, None, field);
            }
            return;
        }
        let parent = cx.parent_field(ui, element, element.el.parent_id.is_some());
        if parent.is_some() {
            field = Some("parent");
        }
        field = component_fields(ui, cx, element, &mut with).or(field);
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
        tech_stack_field(ui, cx, element);
    }
}

/// A layer's characteristics. Changes `with` and returns the field changed.
fn characteristics_field(
    ui: &mut Ui,
    cx: &PropsCx<'_, DeployedComponent>,
    element: &Laid<DeployedComponent>,
    with: &mut El<DeployedComponent>,
) -> Option<&'static str> {
    let mut field = None;
    let current = element
        .el
        .props
        .characteristics
        .clone()
        .unwrap_or_default()
        .join(", ");
    if let Some(text) = text_field(
        ui,
        cx.field_id(element.id(), "characteristics"),
        "Characteristics, separated by commas",
        &current,
        false,
        |t| validate_length("Characteristics", t, CHARACTERISTICS_MAX),
    ) {
        with.props.characteristics = list_from(&text);
        field = Some("characteristics");
    }
    field
}

/// A component's fields under its name and layer, but its tech stack. Changes `with` and returns
/// the field changed.
fn component_fields(
    ui: &mut Ui,
    cx: &PropsCx<'_, DeployedComponent>,
    element: &Laid<DeployedComponent>,
    with: &mut El<DeployedComponent>,
) -> Option<&'static str> {
    let id = element.id();
    let mut field = None;
    let options: Vec<(Dependency, String)> = Dependency::ALL
        .iter()
        .map(|d| (*d, d.colors().label.to_owned()))
        .collect();
    if let Some(v) = select(
        ui,
        cx.field_id(id, "dependency"),
        "Type",
        &element.el.props.dependency,
        Some(hiero_core::palette::CORE_COMPONENT.label),
        &options,
    ) {
        with.props.dependency = v;
        field = Some("dependency");
    }
    let protocols = element
        .el
        .props
        .protocols
        .clone()
        .unwrap_or_default()
        .join(", ");
    if let Some(text) = text_field(
        ui,
        cx.field_id(id, "protocols"),
        "Protocols and security, separated by commas",
        &protocols,
        false,
        |t| {
            validate_length("Protocols", t, PROTOCOLS_MAX)?;
            if t.split(',').count() > MAX_PROTOCOLS {
                return Err(format!("Enter up to {MAX_PROTOCOLS}, separated by commas."));
            }
            Ok(())
        },
    ) {
        with.props.protocols = list_from(&text);
        field = Some("protocols");
    }
    if let Some(text) = text_field(
        ui,
        cx.field_id(id, "description"),
        "Description, a bullet on each line",
        element.el.description.as_deref().unwrap_or_default(),
        true,
        |t| {
            validate_length("Description", t, DESCRIPTION_MAX)?;
            if t.split('\n').count() > MAX_DESCRIPTION_ROWS {
                return Err(format!("Use {MAX_DESCRIPTION_ROWS} lines or fewer."));
            }
            Ok(())
        },
    ) {
        with.description = Some(text).filter(|d| !d.trim().is_empty());
        field = Some("description");
    }
    let count = element
        .el
        .props
        .instance_count
        .map(|c| c.to_string())
        .unwrap_or_default();
    if let Some(text) = text_field(
        ui,
        cx.field_id(id, "instances"),
        "Instance count",
        &count,
        false,
        |t| parse_count(t).map(|_| ()),
    ) && let Ok(n) = parse_count(&text)
    {
        with.props.instance_count = n;
        field = Some("instances");
    }
    field
}

/// A component's tech stack: each category, with how many are chosen, opening on a checkbox for
/// each item, with its logo.
fn tech_stack_field(
    ui: &mut Ui,
    cx: &mut PropsCx<'_, DeployedComponent>,
    element: &Laid<DeployedComponent>,
) {
    let id = element.id();
    widgets::label(ui, "Tech stack", false);
    let chosen: Vec<String> = element.el.props.tech_stack.clone().unwrap_or_default();
    for category in TechCategory::ALL {
        let items: Vec<_> = TECH_STACK
            .iter()
            .filter(|i| i.category == category)
            .collect();
        let count = items
            .iter()
            .filter(|i| chosen.iter().any(|c| c == i.id))
            .count();
        let title = if count > 0 {
            format!("{} ({count})", category.label())
        } else {
            category.label().to_owned()
        };
        egui::CollapsingHeader::new(title)
            .id_salt(cx.field_id(id, category.label()))
            .default_open(false)
            .show(ui, |ui| {
                for item in items {
                    let mut has = chosen.iter().any(|c| c == item.id);
                    ui.horizontal(|ui| {
                        let image = egui::Image::from_bytes(
                            format!("bytes://tech/{}.png", item.id),
                            item.png,
                        )
                        .fit_to_exact_size(egui::vec2(18.0, 18.0));
                        // On a white chip, so dark logos show in the dark theme.
                        egui::Frame::new()
                            .fill(egui::Color32::WHITE)
                            .inner_margin(1)
                            .corner_radius(3)
                            .show(ui, |ui| ui.add(image));
                        if ui.checkbox(&mut has, item.label).changed() {
                            let (target, tech) = (id.clone(), item.id);
                            cx.apply(None, move |eng| toggle_tech(eng, &target, tech));
                        }
                    });
                }
            });
    }
}
