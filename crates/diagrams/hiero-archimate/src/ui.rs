//! The ArchiMate 4 properties panels and its place in the shared editor.

use egui::Ui;
use hiero_core::archimate::ArchimateShape;
use hiero_core::arrow_style::LinePreview;
use hiero_core::engine::{Conn, DiagramType, Engine, Laid, validate_length};
use hiero_core::geometry::{Point, Rect};
use hiero_core::look::ArrowText;
use hiero_core::model::{ConnectionId, KindInfo};
use hiero_core::scene::Scene;
use hiero_editor::Slide;
use hiero_editor::formatting::{
    ArrowChoice, ArrowFormatting, ArrowMenu, ElementFormatting, Format,
};
use hiero_editor::widgets::{self, text_field};
use hiero_editor::{ArrowLine, Bend, DiagramView, PropsCx};

use crate::model::{
    AccessType, Archimate, ArchimateArrow, ArchimateKind, INFLUENCE_MAX, JunctionType, LABEL_MAX,
    MULTIPLICITY_MAX, Notation, Relation,
};
use crate::rules::{arrow_title, normalized_arrow};
use crate::scene::{drawn_arrows, scene_of};

/// Stores `arrow` on the relationship `id`, once it's checked, as one undo step per `field`.
fn change_arrow(
    cx: &mut PropsCx<'_, Archimate>,
    id: &ConnectionId,
    current: &ArchimateArrow,
    arrow: ArchimateArrow,
    field: &str,
) {
    let arrow = normalized_arrow(arrow);
    if Archimate::validate_arrow(&arrow).is_ok() && arrow != *current {
        let target = id.clone();
        cx.apply(Some(format!("{id}:{field}")), move |eng| {
            eng.set_connection_props(&target, arrow);
        });
    }
}

/// A relationship of kind `relation` drawn small, as its dropdown shows it.
fn relation_preview(relation: Relation) -> LinePreview {
    ArchimateArrow {
        relation_type: relation,
        ..ArchimateArrow::default()
    }
    .preview()
}

/// An access in the direction `access` drawn small.
fn access_preview(access: AccessType) -> LinePreview {
    ArchimateArrow {
        relation_type: Relation::Access,
        access_type: access,
        ..ArchimateArrow::default()
    }
    .preview()
}

/// Whether `element` holds any other element.
fn holds_any(eng: &Engine<Archimate>, element: &Laid<Archimate>) -> bool {
    eng.layout()
        .iter()
        .any(|e| e.el.parent_id.as_ref() == Some(element.id()))
}

impl DiagramView for Archimate {
    const HELP: &'static str = crate::HELP;

    /// Its seven domains, and the elements common to them, in groups that start closed.
    const PALETTE_COLLAPSIBLE: bool = true;

    /// Clear of the corner symbol, in the bottom-right corner of a box that has one, and of a
    /// symbol's lines.
    fn link_mark_at(eng: &Engine<Self>, element: &Laid<Self>) -> Point {
        let kind = element.el.kind;
        let holds = eng
            .layout()
            .iter()
            .any(|e| e.el.parent_id.as_ref() == Some(element.id()));
        let shape = kind.drawn_shape(&element.el.props, holds);
        let has_icon = kind.icon().is_some() && !matches!(shape, ArchimateShape::Symbol(_));
        hiero_core::archimate::link_mark_at(shape, element.rect, has_icon)
    }

    /// Its symbol, in its domain's colour, outlined in black.
    fn palette_icon(
        _eng: &Engine<Self>,
        entry: &'static KindInfo<ArchimateKind>,
    ) -> Option<Vec<hiero_core::scene::Node>> {
        let kind = entry.kind;
        let colors = kind.colors();
        Some(hiero_core::archimate::palette_icon(
            kind.shape(None),
            kind.icon(),
            colors.fill,
            colors.border,
        ))
    }

    /// The symbol notation, for an element that can be drawn as its symbol.
    fn element_formatting(eng: &Engine<Self>, element: &Laid<Self>) -> ElementFormatting {
        let kind = element.el.kind;
        ElementFormatting {
            symbol: kind
                .icon()
                .filter(|_| kind.can_be_symbol(holds_any(eng, element)))
                .map(|icon| (element.el.props.notation.is_some(), icon)),
            ..ElementFormatting::default()
        }
    }

    fn with_format(
        eng: &Engine<Self>,
        element: &Laid<Self>,
        format: &Format,
    ) -> Option<hiero_core::engine::El<Self>> {
        match format {
            Format::Symbol(on) if element.el.kind.can_be_symbol(holds_any(eng, element)) => {
                let mut with = element.el.clone();
                with.props.notation = on.then_some(Notation::Symbol);
                Some(with)
            }
            _ => None,
        }
    }

    /// The relationship's kind, and an access's direction, each choice drawn small.
    fn arrow_formatting(_eng: &Engine<Self>, connection: &Conn<Self>) -> ArrowFormatting {
        let arrow = &connection.props;
        let mut menus = vec![ArrowMenu {
            id: "relation",
            title: "Relationship".into(),
            value: arrow.relation_type.label().to_owned(),
            preview: arrow.preview(),
            options: Relation::GROUPS
                .iter()
                .flat_map(|(heading, kinds)| {
                    kinds.iter().map(|r| ArrowChoice {
                        value: r.label().to_owned(),
                        label: r.label().to_owned(),
                        group: Some(*heading),
                        preview: relation_preview(*r),
                    })
                })
                .collect(),
        }];
        if arrow.relation_type == Relation::Access {
            menus.push(ArrowMenu {
                id: "access",
                title: "Access".into(),
                value: arrow.access_type.label().to_owned(),
                preview: access_preview(arrow.access_type),
                options: AccessType::ALL
                    .into_iter()
                    .map(|a| ArrowChoice {
                        value: a.label().to_owned(),
                        label: a.label().to_owned(),
                        group: None,
                        preview: access_preview(a),
                    })
                    .collect(),
            });
        }
        ArrowFormatting {
            menus,
            ..ArrowFormatting::default()
        }
    }

    fn with_arrow_format(
        _eng: &Engine<Self>,
        connection: &Conn<Self>,
        format: &Format,
    ) -> Option<ArchimateArrow> {
        let Format::ArrowMenu(menu, value) = format else {
            return None;
        };
        let current = connection.props.clone();
        let arrow = match *menu {
            "relation" => ArchimateArrow {
                relation_type: Relation::ALL.into_iter().find(|r| r.label() == value)?,
                ..current
            },
            "access" => ArchimateArrow {
                access_type: AccessType::ALL.into_iter().find(|a| a.label() == value)?,
                ..current
            },
            _ => return None,
        };
        Some(normalized_arrow(arrow))
    }

    /// Its domain's fill: their borders are all black.
    fn palette_color(
        _eng: &Engine<Self>,
        entry: &'static KindInfo<ArchimateKind>,
    ) -> Option<String> {
        let colors = entry.kind.domain().colors();
        Some(colors.fill.to_owned())
    }

    fn scene(eng: &Engine<Self>, layout: &[Laid<Self>], _slide: Option<Slide<'_>>) -> Scene {
        scene_of(eng, layout)
    }

    fn arrow_texts(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
    ) -> Vec<(ConnectionId, ArrowText, Rect)> {
        drawn_arrows(eng, layout)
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
        if field == ArrowText::Label {
            arrow.label.clone().unwrap_or_default()
        } else {
            String::new()
        }
    }

    fn with_arrow_text(arrow: &Self::Arrow, field: ArrowText, text: &str) -> Self::Arrow {
        let mut arrow = arrow.clone();
        if field == ArrowText::Label {
            arrow.label = (!text.trim().is_empty()).then(|| text.trim().to_owned());
        }
        arrow
    }

    fn arrow_lines(
        eng: &Engine<Self>,
        layout: &[Laid<Self>],
        _slide: Option<Slide<'_>>,
    ) -> Vec<ArrowLine> {
        drawn_arrows(eng, layout)
            .into_iter()
            .map(|a| ArrowLine {
                bend: Some(Bend {
                    id: a.id.clone(),
                    line: a.bend,
                }),
                id: a.id,
                from: a.look.from,
                to: a.look.to,
                boxes: Vec::new(),
                labels: Vec::new(),
            })
            .collect()
    }

    fn element_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, element: &Laid<Self>) {
        let mut with = element.el.clone();
        let mut field = None;
        if element.el.kind == ArchimateKind::Junction {
            widgets::label(ui, "Junction type", false);
            ui.horizontal_wrapped(|ui| {
                for value in JunctionType::CHOICES {
                    if ui
                        .radio_value(
                            &mut with.props.junction_type,
                            value,
                            JunctionType::label(value),
                        )
                        .changed()
                    {
                        field = Some("junctionType");
                    }
                }
            });
        } else if cx.name_field(ui, element, &mut with) {
            field = Some("label");
        }
        let parent = cx.parent_field(ui, element, false);
        if parent.is_some() {
            field = Some("parent");
        }
        if element.el.kind.can_be_symbol(holds_any(cx.eng, element)) {
            let mut symbol = with.props.notation.is_some();
            if ui.checkbox(&mut symbol, "Display as symbol").changed() {
                with.props.notation = symbol.then_some(Notation::Symbol);
                field = Some("notation");
            }
        }
        if let Some(field) = field {
            cx.commit(element, with, parent, field);
        }
    }

    fn arrow_properties(ui: &mut Ui, cx: &mut PropsCx<'_, Self>, connection: &Conn<Self>) {
        let id = connection.id.clone();
        let current = connection.props.clone();
        let groups: Vec<_> = Relation::GROUPS
            .iter()
            .map(|(heading, kinds)| {
                let options = kinds
                    .iter()
                    .map(|r| (*r, r.label().to_owned(), relation_preview(*r)))
                    .collect();
                (Some(*heading), options)
            })
            .collect();
        if let Some(relation) = widgets::preview_select(
            ui,
            cx.arrow_field_id(&id, "relationType"),
            "Relationship",
            &current.relation_type,
            &current.preview(),
            &groups,
        ) {
            let arrow = ArchimateArrow {
                relation_type: relation,
                ..current.clone()
            };
            change_arrow(cx, &id, &current, arrow, "relationType");
        }
        match current.relation_type {
            Relation::Access => {
                let options: Vec<_> = AccessType::ALL
                    .into_iter()
                    .map(|a| (a, a.label().to_owned(), access_preview(a)))
                    .collect();
                if let Some(access) = widgets::preview_select(
                    ui,
                    cx.arrow_field_id(&id, "accessType"),
                    "Access",
                    &current.access_type,
                    &access_preview(current.access_type),
                    &[(None, options)],
                ) {
                    let arrow = ArchimateArrow {
                        access_type: access,
                        ..current.clone()
                    };
                    change_arrow(cx, &id, &current, arrow, "accessType");
                }
            }
            Relation::Influence => {
                if let Some(v) = text_field(
                    ui,
                    cx.arrow_field_id(&id, "influenceStrength"),
                    "Strength, such as + or --",
                    current.influence_strength.as_deref().unwrap_or_default(),
                    false,
                    |t| validate_length("Influence strength", t, INFLUENCE_MAX),
                ) {
                    let arrow = ArchimateArrow {
                        influence_strength: Some(v),
                        ..current.clone()
                    };
                    change_arrow(cx, &id, &current, arrow, "influenceStrength");
                }
            }
            Relation::Association => {
                let mut directed = current.directed;
                if widgets::checkbox(ui, &mut directed, "Directed").changed() {
                    let arrow = ArchimateArrow {
                        directed,
                        ..current.clone()
                    };
                    change_arrow(cx, &id, &current, arrow, "directed");
                }
            }
            _ => {}
        }
        if let Some(v) = text_field(
            ui,
            cx.arrow_field_id(&id, "label"),
            "Label",
            current.label.as_deref().unwrap_or_default(),
            true,
            |t| validate_length("Label", t, LABEL_MAX),
        ) {
            let arrow = ArchimateArrow {
                label: Some(v),
                ..current.clone()
            };
            change_arrow(cx, &id, &current, arrow, "label");
        }
        for (key, name, text) in [
            (
                "sourceMultiplicity",
                "Source multiplicity",
                &current.source_multiplicity,
            ),
            (
                "targetMultiplicity",
                "Target multiplicity",
                &current.target_multiplicity,
            ),
        ] {
            if let Some(v) = text_field(
                ui,
                cx.arrow_field_id(&id, key),
                name,
                text.as_deref().unwrap_or_default(),
                false,
                |t| validate_length(name, t, MULTIPLICITY_MAX),
            ) {
                let mut arrow = current.clone();
                if key == "sourceMultiplicity" {
                    arrow.source_multiplicity = Some(v);
                } else {
                    arrow.target_multiplicity = Some(v);
                }
                change_arrow(cx, &id, &current, arrow, key);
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

    #[test]
    fn the_help_says_how_to_nest_and_relate_elements() {
        assert!(Archimate::HELP.contains("inside"));
        assert!(Archimate::HELP.contains("relationship"));
    }
}
