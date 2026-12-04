//! The C4 properties panel's sections for what came from Structurizr: an element's Look (its
//! own shape, colours, border, opacity, and icon) and the Structurizr details of an element or
//! a relationship (its tags, link, properties, and perspectives), as the prototype has them.

use egui::{Id, RichText, Ui};
use hiero_core::color::contrast_ratio;
use hiero_editor::theme::page_button;
use hiero_editor::widgets::{self, color_swatch, heading, text_field};

use crate::file_rules::is_web_address;
use crate::model::{BorderStyle, C4Props, Color, ExtraShape, ModelDetails, Perspective};

/// The least contrast between text and what's behind it that WCAG AA allows for small text.
const READABLE_CONTRAST: f64 = 4.5;
/// The text an element's text is drawn in when it sets none.
const DARK_TEXT: &str = "#1b1f24";

/// The Look section of an element's properties: its shape, unless it's a boundary, which has
/// none of its own; its own fill, border, and text colours, warning when the text would be hard
/// to read; its border; its opacity; and its icon. `kind_shape` names the shape its kind gives
/// it. Changes `props` and returns whether anything changed.
pub fn look_section(
    ui: &mut Ui,
    id: Id,
    props: &mut C4Props,
    can_change_shape: bool,
    kind_shape: &str,
) -> bool {
    let mut changed = false;
    ui.add_space(5.0);
    heading(ui, "Look");
    if can_change_shape {
        let options: Vec<(ExtraShape, String)> = ExtraShape::ALL
            .iter()
            .map(|(shape, label)| (*shape, (*label).to_owned()))
            .collect();
        if let Some(chosen) = widgets::select(
            ui,
            id.with("shape"),
            "Shape",
            &props.c4_shape,
            Some(&format!("Default ({kind_shape})")),
            &options,
        ) {
            props.c4_shape = chosen;
            changed = true;
        }
    }
    widgets::label(ui, "Color Override", false);
    let named = Color::colors(props.color);
    let fields: [(&str, &str, &mut Option<String>, &str); 3] = [
        ("fill", "Fill", &mut props.fill_color, named.fill),
        ("stroke", "Border", &mut props.stroke_color, named.border),
        ("font", "Text", &mut props.font_color, DARK_TEXT),
    ];
    for (key, label, value, default) in fields {
        let current = value.clone().unwrap_or_else(|| default.to_owned());
        ui.horizontal(|ui| {
            if let Some(color) = color_swatch(ui, &format!("look-{key}"), label, &current) {
                *value = Some(color);
                changed = true;
            }
            ui.label(label);
        });
    }
    let own =
        props.fill_color.is_some() || props.stroke_color.is_some() || props.font_color.is_some();
    if own && ui.link("Use its color’s").clicked() {
        props.fill_color = None;
        props.stroke_color = None;
        props.font_color = None;
        changed = true;
    }
    let fill = props.fill_color.as_deref().unwrap_or(named.fill);
    let text = props.font_color.as_deref().unwrap_or(DARK_TEXT);
    if contrast_ratio(fill, text) < READABLE_CONTRAST {
        ui.label(
            RichText::new("Its text may be hard to read on its fill: choose colors further apart.")
                .weak(),
        );
    }
    widgets::label(ui, "Border", false);
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            (None, "Solid"),
            (Some(BorderStyle::Dashed), "Dashed"),
            (Some(BorderStyle::Dotted), "Dotted"),
        ] {
            if ui
                .radio_value(&mut props.border_style, value, label)
                .changed()
            {
                changed = true;
            }
        }
    });
    widgets::label(ui, "Opacity (%)", false);
    let mut opacity = props.opacity.unwrap_or(100);
    let drag = ui.add(egui::DragValue::new(&mut opacity).range(0..=100).speed(1.0));
    drag.widget_info(|| egui::WidgetInfo::labeled(egui::Role::SpinButton, true, "Opacity (%)"));
    if drag.changed() {
        props.opacity = (opacity < 100).then_some(opacity);
        changed = true;
    }
    ui.label(
        RichText::new("100 is solid, 0 can’t be seen.")
            .weak()
            .small(),
    );
    widgets::label(ui, "Icon", false);
    let problem_id = id.with("icon-problem");
    ui.horizontal(|ui| {
        if page_button(ui, "Choose…", false)
            .on_hover_text("A PNG, JPEG, GIF, WebP, or SVG image")
            .clicked()
        {
            match widgets::choose_icon() {
                Some(Ok(uri)) => {
                    props.icon = Some(uri);
                    changed = true;
                    ui.data_mut(|d| d.remove::<String>(problem_id));
                }
                Some(Err(problem)) => {
                    ui.data_mut(|d| {
                        d.insert_temp(problem_id, problem);
                    });
                }
                None => {}
            }
        }
        if props.icon.is_some() && ui.link("Remove icon").clicked() {
            props.icon = None;
            changed = true;
        }
    });
    ui.label(
        RichText::new("A PNG, JPEG, GIF, WebP, or SVG image.")
            .weak()
            .small(),
    );
    if let Some(problem) = ui.data(|d| d.get_temp::<String>(problem_id)) {
        ui.label(RichText::new(problem).color(widgets::error_color(ui)));
    }
    changed
}

/// The Structurizr section of an element's or a relationship's properties: its Structurizr
/// tags, separated by commas; a link; properties, each a name and a value; and perspectives,
/// each a name, description, value, and link. Returns the details changed, if they are.
pub fn details_section(ui: &mut Ui, id: Id, details: &ModelDetails) -> Option<ModelDetails> {
    ui.add_space(5.0);
    heading(ui, "Structurizr");
    details_fields(ui, id, details, "Structurizr tags")
}

/// The fields of [`details_section`], without its heading, the tags labelled `tags_label`: as
/// a C4 Model's properties show them, under "Tags".
pub fn details_fields(
    ui: &mut Ui,
    id: Id,
    details: &ModelDetails,
    tags_label: &str,
) -> Option<ModelDetails> {
    let mut changed = None;
    if let Some(text) = text_field(
        ui,
        id.with("labels"),
        tags_label,
        &details.labels.join(", "),
        false,
        |_| Ok(()),
    ) {
        let mut labels: Vec<String> = Vec::new();
        for label in text.split(',').map(str::trim).filter(|l| !l.is_empty()) {
            if !labels.iter().any(|l| l == label) && label.chars().count() <= 100 {
                labels.push(label.to_owned());
            }
        }
        changed = Some(ModelDetails {
            labels,
            ..details.clone()
        });
    }
    ui.label(RichText::new("Separated by commas.").weak().small());
    if let Some(url) = text_field(
        ui,
        id.with("url"),
        "Link",
        details.url.as_deref().unwrap_or_default(),
        false,
        validate_url,
    ) {
        changed = Some(ModelDetails {
            url: Some(url.trim().to_owned()).filter(|u| !u.is_empty()),
            ..changed.unwrap_or_else(|| details.clone())
        });
    }
    let base = changed.clone().unwrap_or_else(|| details.clone());
    if let Some(properties) = properties_field(ui, id.with("properties"), &base) {
        changed = Some(ModelDetails {
            properties,
            ..base.clone()
        });
    }
    let base = changed.clone().unwrap_or_else(|| details.clone());
    if let Some(perspectives) = perspectives_field(ui, id.with("perspectives"), &base) {
        changed = Some(ModelDetails {
            perspectives,
            ..base
        });
    }
    changed
}

fn validate_url(url: &str) -> Result<(), String> {
    if url.trim().is_empty() || is_web_address(url.trim()) {
        Ok(())
    } else {
        Err("A URL must start with http:// or https://.".into())
    }
}

/// The properties, each with its name, kept when it loses focus so the list doesn't reorder as
/// it's typed, and its value; with Add Property, which starts a row kept once it has both.
fn properties_field(
    ui: &mut Ui,
    id: Id,
    details: &ModelDetails,
) -> Option<std::collections::BTreeMap<String, String>> {
    let mut result = None;
    widgets::label(ui, "Properties", false);
    let mut properties = details.properties.clone();
    let mut remove = None;
    for (name, value) in &details.properties {
        let row = id.with(name.as_str());
        ui.horizontal(|ui| {
            let mut new_name = ui
                .data_mut(|d| d.get_temp::<String>(row.with("name")))
                .unwrap_or_else(|| name.clone());
            let field = ui.add(
                egui::TextEdit::singleline(&mut new_name)
                    .desired_width(110.0)
                    .hint_text("Name"),
            );
            field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Name"));
            ui.data_mut(|d| d.insert_temp(row.with("name"), new_name.clone()));
            let trimmed = new_name.trim().to_owned();
            if field.lost_focus()
                && trimmed != *name
                && !trimmed.is_empty()
                && !details.properties.contains_key(&trimmed)
            {
                let value = properties.remove(name).unwrap_or_default();
                properties.insert(trimmed, value);
                result = Some(properties.clone());
                ui.data_mut(|d| d.remove::<String>(row.with("name")));
            }
            let mut new_value = value.clone();
            let value_field = ui.add(
                egui::TextEdit::singleline(&mut new_value)
                    .desired_width(110.0)
                    .hint_text("Value"),
            );
            value_field
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Value"));
            if value_field.changed() && !new_value.trim().is_empty() {
                properties.insert(name.clone(), new_value);
                result = Some(properties.clone());
            }
            if ui.link("Remove").clicked() {
                remove = Some(name.clone());
            }
        });
    }
    if let Some(name) = remove {
        properties.remove(&name);
        result = Some(properties.clone());
    }
    // A new row, kept once it has a name no other has and a value.
    let adding = id.with("adding");
    let mut pending: Option<(String, String)> = ui.data(|d| d.get_temp(adding));
    if let Some((name, value)) = &mut pending {
        let mut done = false;
        ui.horizontal(|ui| {
            let n = ui.add(
                egui::TextEdit::singleline(name)
                    .desired_width(110.0)
                    .hint_text("Name"),
            );
            let v = ui.add(
                egui::TextEdit::singleline(value)
                    .desired_width(110.0)
                    .hint_text("Value"),
            );
            let left = (n.lost_focus() || v.lost_focus()) && !n.has_focus() && !v.has_focus();
            if left
                && !name.trim().is_empty()
                && !value.trim().is_empty()
                && !properties.contains_key(name.trim())
            {
                properties.insert(name.trim().to_owned(), value.trim().to_owned());
                result = Some(properties.clone());
                done = true;
            }
            if ui.link("Remove").clicked() {
                done = true;
            }
        });
        if done {
            pending = None;
        }
    }
    if page_button(ui, "Add Property", false).clicked() && pending.is_none() {
        pending = Some((String::new(), String::new()));
    }
    ui.data_mut(|d| match pending {
        Some(p) => {
            d.insert_temp(adding, p);
        }
        None => d.remove::<(String, String)>(adding),
    });
    result
}

/// The perspectives, each with its name, description, value, and link, changed as they're
/// typed, but a name taken or blank; with Add Perspective, which starts one kept once it has a
/// name.
fn perspectives_field(ui: &mut Ui, id: Id, details: &ModelDetails) -> Option<Vec<Perspective>> {
    let mut result = None;
    widgets::label(ui, "Perspectives", false);
    let mut perspectives = details.perspectives.clone();
    let mut remove = None;
    for (i, perspective) in details.perspectives.iter().enumerate() {
        let row = id.with(i);
        ui.group(|ui| {
            let others = |name: &str| {
                details
                    .perspectives
                    .iter()
                    .enumerate()
                    .any(|(j, p)| j != i && p.name.trim().eq_ignore_ascii_case(name.trim()))
            };
            if let Some(name) = text_field(
                ui,
                row.with("name"),
                "Name",
                &perspective.name,
                false,
                |n| {
                    if others(n) {
                        Err(format!("The perspective “{}” is there twice.", n.trim()))
                    } else {
                        Ok(())
                    }
                },
            ) && !name.trim().is_empty()
            {
                perspectives[i].name = name;
                result = Some(perspectives.clone());
            }
            if ui
                .data(|d| d.get_temp::<String>(row.with("name")))
                .is_some_and(|n| n.trim().is_empty())
            {
                ui.label(
                    RichText::new("Without a name, it keeps its last one.")
                        .weak()
                        .small(),
                );
            }
            for (key, label, value) in [
                ("description", "Description", &perspective.description),
                ("value", "Value", &perspective.value),
            ] {
                if let Some(text) = text_field(
                    ui,
                    row.with(key),
                    label,
                    value.as_deref().unwrap_or_default(),
                    false,
                    |_| Ok(()),
                ) {
                    let text = Some(text).filter(|t| !t.trim().is_empty());
                    if key == "description" {
                        perspectives[i].description = text;
                    } else {
                        perspectives[i].value = text;
                    }
                    result = Some(perspectives.clone());
                }
            }
            if let Some(url) = text_field(
                ui,
                row.with("url"),
                "Link",
                perspective.url.as_deref().unwrap_or_default(),
                false,
                validate_url,
            ) {
                perspectives[i].url = Some(url).filter(|u| !u.trim().is_empty());
                result = Some(perspectives.clone());
            }
            if ui.link("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        perspectives.remove(i);
        result = Some(perspectives.clone());
    }
    // A new perspective, with all four fields, kept once it has a name no other has and its
    // fields are left.
    let adding = id.with("adding");
    let mut pending: Option<Perspective> = ui.data(|d| d.get_temp(adding));
    if let Some(draft) = &mut pending {
        let mut done = false;
        ui.group(|ui| {
            let mut focused = false;
            let mut left = false;
            for (label, text) in [
                ("Name", &mut draft.name),
                ("Description", draft.description.get_or_insert_default()),
                ("Value", draft.value.get_or_insert_default()),
                ("Link", draft.url.get_or_insert_default()),
            ] {
                widgets::label(ui, label, false);
                let field = ui.add(
                    egui::TextEdit::singleline(text)
                        .id(id.with(("new", label)))
                        .desired_width(f32::INFINITY),
                );
                field.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::TextInput,
                        true,
                        format!("New perspective’s {}", label.to_lowercase()),
                    )
                });
                focused |= field.has_focus();
                left |= field.lost_focus();
            }
            let name = draft.name.trim().to_owned();
            let taken = perspectives
                .iter()
                .any(|p| p.name.trim().eq_ignore_ascii_case(&name));
            let link = draft.url.clone().unwrap_or_default();
            let problem = if taken {
                Some(format!("The perspective “{name}” is there already."))
            } else {
                validate_url(&link).err()
            };
            match &problem {
                Some(problem) => {
                    ui.label(
                        RichText::new(problem)
                            .color(widgets::error_color(ui))
                            .small(),
                    );
                }
                None if name.is_empty() => {
                    ui.label(RichText::new("Kept once it has a name.").weak().small());
                }
                None => {}
            }
            if left && !focused && !name.is_empty() && problem.is_none() {
                let kept = |t: &Option<String>| {
                    t.as_deref()
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(str::to_owned)
                };
                perspectives.push(Perspective {
                    name,
                    description: kept(&draft.description),
                    value: kept(&draft.value),
                    url: kept(&draft.url),
                });
                result = Some(perspectives.clone());
                done = true;
            }
            if ui.link("Remove").clicked() {
                done = true;
            }
        });
        if done {
            pending = None;
        }
    }
    if page_button(ui, "Add Perspective", false).clicked() && pending.is_none() {
        pending = Some(Perspective::default());
    }
    ui.data_mut(|d| match pending {
        Some(p) => {
            d.insert_temp(adding, p);
        }
        None => d.remove::<Perspective>(adding),
    });
    result
}
