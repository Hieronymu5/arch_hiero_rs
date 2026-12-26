//! Properties panel context (`PropsCx`) and arrow routing/reconnect helpers.

use egui::{Id, RichText, Ui};
use hiero_core::arrow_path::{
    ANCHOR_MARGIN, ArrowRoute, BEND_SNAP, ConnectionAnchor, Routing, is_near_rect_perimeter,
    prune_invalid_elbow_vertices, snap_anchor_on_rect,
};
use hiero_core::engine::{ArrowEnd, Conn, DiagramType, El, Engine, Laid, validate_label};
use hiero_core::geometry::{Point, Rect};
use hiero_core::model::{ConnectionId, ElementId};

use super::{Bend, DiagramView};
use crate::theme::page_button;
use crate::widgets::{self, select, text_field};

/// A change to apply from a properties panel.
pub(super) type Op<T> = Box<dyn FnOnce(&mut Engine<T>)>;

/// Where `end` of the arrow `id`, dragged to `pointer`, goes: onto another element it can go
/// to there, or along the border of `current`, the element it's on, with its box, when the
/// pointer is near it, or neither. Inside `current`, it goes onto another element only when
/// that's drawn over it, such as one inside it, never onto what's underneath.
pub(super) fn end_drag_place<T: DiagramType>(
    eng: &Engine<T>,
    id: &ConnectionId,
    end: ArrowEnd,
    current: Option<&(ElementId, Rect)>,
    pointer: Point,
) -> (Option<ElementId>, Option<ConnectionAnchor>) {
    let target = eng
        .reconnect_target_at(id, end, pointer)
        .filter(|t| current.is_none_or(|(c, _)| c != t));
    if let Some(target) = target {
        let index = |e: &ElementId| eng.layout().iter().position(|l| l.id() == e);
        let inside = current.is_some_and(|(_, rect)| rect.contains_point(pointer));
        let above = current.is_some_and(|(c, _)| index(&target) > index(c));
        if !inside || above {
            return (Some(target), None);
        }
    }
    match current {
        Some((_, rect)) if is_near_rect_perimeter(*rect, pointer, ANCHOR_MARGIN) => {
            (None, Some(snap_anchor_on_rect(*rect, pointer, BEND_SNAP)))
        }
        _ => (None, None),
    }
}

/// The change that gives the arrow `bend` the line style `routing`: changed to elbowed, it keeps
/// only the corners on its elbowed line.
pub(super) fn routing_change<T: DiagramType>(
    bend: &Bend,
    routing: Routing,
) -> impl FnOnce(&mut Engine<T>) + 'static {
    let geometry = &bend.line.geometry;
    let vertices = if routing == Routing::Elbow {
        prune_invalid_elbow_vertices(&bend.line.base, &geometry.vertices)
    } else {
        geometry.vertices.clone()
    };
    let id = bend.id.clone();
    let what = format!("set to {}", routing.label().to_lowercase());
    move |eng| eng.set_arrow_corners(&id, routing, vertices, &what)
}

/// What a properties panel works with: the engine to read, and changes to apply after it's
/// drawn, each grouped with the field it came from so typing is undone in one step.
pub struct PropsCx<'a, T: DiagramType> {
    pub eng: &'a Engine<T>,
    pub(super) ops: Vec<(Option<String>, Op<T>)>,
    pub(super) salt: Id,
}

impl<T: DiagramView> PropsCx<'_, T> {
    /// The arrow's line style, Straight, Elbowed, or Curved, with a hint on adding corners,
    /// and Reset Route while it has any, for a type whose arrows bend; then where its labels
    /// are along it, for those that can be moved.
    pub fn routing_field(&mut self, ui: &mut Ui, connection: &Conn<T>) {
        let lines = T::arrow_lines(self.eng, self.eng.layout(), None);
        let Some(bend) = lines
            .into_iter()
            .find(|l| l.id == connection.id)
            .and_then(|l| l.bend)
        else {
            return;
        };
        let geometry = &bend.line.geometry;
        let mut routing = geometry.routing;
        widgets::label(ui, "Line style", false);
        let mut changed = false;
        ui.horizontal(|ui| {
            for option in Routing::ALL {
                changed |= ui
                    .radio_value(&mut routing, option, option.label())
                    .changed();
            }
        });
        if changed {
            self.apply(None, routing_change(&bend, routing));
        }
        ui.label(
            RichText::new(
                "Drag a line endpoint along an element’s border to move it, or onto another \
                 element to reconnect. Drag any point on the line to add a corner; double-click \
                 a corner to remove it.",
            )
            .weak()
            .small(),
        );
        if (!geometry.vertices.is_empty() || geometry.pinned)
            && page_button(ui, "Reset route", false).clicked()
        {
            let id = bend.id.clone();
            let routing = geometry.routing;
            self.apply(None, move |eng| {
                eng.set_arrow_route(
                    &id,
                    ArrowRoute {
                        routing,
                        ..ArrowRoute::default()
                    },
                    "route reset",
                );
            });
        }
        self.label_position_fields(ui, connection);
    }

    /// For each of the arrow's labels that can be moved along it, such as its caption, a slider
    /// from its start, 0%, to its end, 100%, with Reset while it's been moved.
    pub fn label_position_fields(&mut self, ui: &mut Ui, connection: &Conn<T>) {
        for label in T::movable_labels(&connection.props) {
            let current = T::label_position(&connection.props, label.part);
            let shown = current.map_or_else(
                || {
                    label
                        .default
                        .map_or_else(|| "Start".to_owned(), |d| format!("{d}%"))
                },
                |p| format!("{p}%"),
            );
            ui.horizontal(|ui| {
                widgets::label(ui, label.name, false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(&shown).weak());
                });
            });
            let mut value = current.or(label.default).unwrap_or(0);
            let mut reset = false;
            ui.horizontal(|ui| {
                let slider = ui.add(
                    egui::Slider::new(&mut value, 0..=100)
                        .show_value(false)
                        .step_by(1.0),
                );
                slider.widget_info(|| egui::WidgetInfo::slider(true, f64::from(value), label.name));
                if slider.changed() {
                    let id = connection.id.clone();
                    let part = label.part;
                    self.apply(Some(format!("{id}:{}", label.name)), move |eng| {
                        eng.set_label_position(&id, part, Some(value));
                    });
                }
                reset = current.is_some() && page_button(ui, "Reset", false).clicked();
            });
            if reset {
                let id = connection.id.clone();
                let part = label.part;
                self.apply(None, move |eng| eng.set_label_position(&id, part, None));
            }
        }
    }
}

impl<T: DiagramType> PropsCx<'_, T> {
    /// The id of an element's field, so what's typed in it is kept until it's selected again.
    pub fn field_id(&self, element: &ElementId, field: &str) -> Id {
        self.salt.with((element.as_str(), field))
    }

    pub fn arrow_field_id(&self, arrow: &ConnectionId, field: &str) -> Id {
        self.salt.with(("arrow", arrow.as_str(), field))
    }

    /// Applies `change` after the panel is drawn. Changes with the same `group` in a row are
    /// undone together.
    pub fn apply(&mut self, group: Option<String>, change: impl FnOnce(&mut Engine<T>) + 'static) {
        self.ops.push((group, Box::new(change)));
    }

    /// The element's name field. Updates `with` and returns whether it changed.
    pub fn name_field(&self, ui: &mut Ui, element: &Laid<T>, with: &mut El<T>) -> bool {
        match text_field(
            ui,
            self.field_id(element.id(), "label"),
            "Name",
            &element.el.label,
            false,
            validate_label,
        ) {
            Some(label) => {
                with.label = label;
                true
            }
            None => false,
        }
    }

    /// A field for the container the element sits in, when it could sit in any. Returns the
    /// new container when it changed. With `required`, there's no empty choice.
    pub fn parent_field(
        &self,
        ui: &mut Ui,
        element: &Laid<T>,
        required: bool,
    ) -> Option<Option<ElementId>> {
        let label = self.eng.parent_field_label()?;
        let options = self.eng.parent_options();
        select(
            ui,
            self.field_id(element.id(), "parent"),
            &label,
            &element.el.parent_id,
            (!required).then_some("None"),
            &options,
        )
    }

    /// Applies an edited element if it's valid: its fields, and its container when `parent`
    /// says it moved.
    pub fn commit(
        &mut self,
        element: &Laid<T>,
        with: El<T>,
        parent: Option<Option<ElementId>>,
        field: &str,
    ) {
        if T::validate_element(&with).is_err() {
            return;
        }
        let id = element.id().clone();
        let parent = parent.unwrap_or_else(|| element.el.parent_id.clone());
        self.apply(Some(format!("{id}:{field}")), move |eng| {
            T::apply_element(eng, &id, with, parent);
        });
    }
}
