//! An element's perspectives, each with its value, description, and badge.

use egui::{Id, RichText, Ui};
use hiero_core::perspectives::{Perspective, PerspectiveColor};

use super::{error_color, label, properties_heading, text_field, validate_url};
use crate::theme::page_button;

/// The Perspectives field of an element's properties: the perspectives, each with its name and
/// value, and with `structurizr`, as a C4 element's, which keep to Structurizr's, its
/// description and link; otherwise its badge's colour and border. Each is changed as it's
/// typed, but a name taken or blank; with Add Perspective, which starts one kept once it has a
/// name.
pub fn perspectives_field(
    ui: &mut Ui,
    id: Id,
    current: &[Perspective],
    structurizr: bool,
) -> Option<Vec<Perspective>> {
    let mut result = None;
    // A section of its own, except in a C4 element's Structurizr section.
    if structurizr {
        label(ui, "Perspectives", false);
    } else {
        ui.add_space(5.0);
        properties_heading(ui, "Perspectives");
    }
    let mut perspectives = current.to_vec();
    let mut remove = None;
    for (i, perspective) in current.iter().enumerate() {
        let row = id.with(i);
        ui.group(|ui| {
            let others = |name: &str| {
                current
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
            ]
            .into_iter()
            .filter(|(key, ..)| structurizr || *key == "value")
            {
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
            if structurizr
                && let Some(url) = text_field(
                    ui,
                    row.with("url"),
                    "Link",
                    perspective.url.as_deref().unwrap_or_default(),
                    false,
                    validate_url,
                )
            {
                perspectives[i].url = Some(url).filter(|u| !u.trim().is_empty());
                result = Some(perspectives.clone());
            }
            if !structurizr && badge_style(ui, row, &mut perspectives[i]) {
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
            ]
            .into_iter()
            .filter(|(label, _)| structurizr || matches!(*label, "Name" | "Value"))
            {
                self::label(ui, label, false);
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
            if !structurizr {
                badge_style(ui, id.with("new"), draft);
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
                    ui.label(RichText::new(problem).color(error_color(ui)).small());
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
                    color: draft.color,
                    dashed: draft.dashed,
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

/// A perspective's badge's Color, none for the accent, and Border, solid or dashed, side by
/// side. Changes `perspective` and returns whether it changed.
fn badge_style(ui: &mut Ui, id: Id, perspective: &mut Perspective) -> bool {
    let mut changed = false;
    ui.columns(2, |columns| {
        label(&mut columns[0], "Color", false);
        egui::ComboBox::from_id_salt(id.with("color"))
            .selected_text(perspective.color.map_or("None", PerspectiveColor::label))
            .width(columns[0].available_width())
            .show_ui(&mut columns[0], |ui| {
                changed |= ui
                    .selectable_value(&mut perspective.color, None, "None")
                    .changed();
                for color in PerspectiveColor::ALL {
                    changed |= ui
                        .selectable_value(&mut perspective.color, Some(color), color.label())
                        .changed();
                }
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Badge color"));
        label(&mut columns[1], "Border", false);
        egui::ComboBox::from_id_salt(id.with("border"))
            .selected_text(if perspective.dashed {
                "Dashed"
            } else {
                "Solid"
            })
            .width(columns[1].available_width())
            .show_ui(&mut columns[1], |ui| {
                changed |= ui
                    .selectable_value(&mut perspective.dashed, false, "Solid")
                    .changed();
                changed |= ui
                    .selectable_value(&mut perspective.dashed, true, "Dashed")
                    .changed();
            })
            .response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Badge border"));
    });
    changed
}
