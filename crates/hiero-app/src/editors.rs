//! The one place the app names every diagram type's editor.

use hiero_archimate::Archimate;
use hiero_c4::C4;
use hiero_conceptual::Conceptual;
use hiero_core::model::DiagramTypeId;
use hiero_core::stored::{ContentError, StoredDiagram};
use hiero_deployed::DeployedComponent;
use hiero_editor::{DiagramEditor, Editor};
use hiero_erd::Erd;
use hiero_flowchart::Flowchart;
use hiero_high_level::HighLevel;
use hiero_physical::Physical;
use hiero_sequence::Sequence;
use hiero_state::State;

/// An editor for `diagram`, of its type.
pub fn editor_for(diagram: &StoredDiagram) -> Result<Box<dyn DiagramEditor>, ContentError> {
    let salt = egui::Id::unique(("editor", diagram.meta.id.as_str()));
    let (content, colors) = (&diagram.content, &diagram.colors);
    let mut editor: Box<dyn DiagramEditor> = match diagram.meta.diagram_type {
        DiagramTypeId::Conceptual => {
            Box::new(Editor::<Conceptual>::from_stored(content, colors, salt)?)
        }
        DiagramTypeId::Physical => {
            Box::new(Editor::<Physical>::from_stored(content, colors, salt)?)
        }
        DiagramTypeId::DeployedComponent => Box::new(Editor::<DeployedComponent>::from_stored(
            content, colors, salt,
        )?),
        DiagramTypeId::C4 => Box::new(Editor::<C4>::from_stored(content, colors, salt)?),
        DiagramTypeId::Flowchart => {
            Box::new(Editor::<Flowchart>::from_stored(content, colors, salt)?)
        }
        // A sequence diagram's page has its DSL too.
        DiagramTypeId::Sequence => Box::new(crate::sequence_page::SequencePage::new(
            Editor::<Sequence>::from_stored(content, colors, salt)?,
            &diagram.meta.name,
        )),
        DiagramTypeId::HighLevelConceptual => {
            Box::new(Editor::<HighLevel>::from_stored(content, colors, salt)?)
        }
        DiagramTypeId::Archimate => {
            Box::new(Editor::<Archimate>::from_stored(content, colors, salt)?)
        }
        DiagramTypeId::State => Box::new(Editor::<State>::from_stored(content, colors, salt)?),
        DiagramTypeId::Erd => Box::new(Editor::<Erd>::from_stored(content, colors, salt)?),
        // A C4 model's page is its own: a tree of its model, and the views drawn from it.
        DiagramTypeId::C4Model => {
            let mut editor = crate::c4_model::ModelEditor::new(diagram);
            editor.set_meta(&diagram.meta.name, diagram.meta.description.as_deref());
            return Ok(Box::new(editor));
        }
    };
    editor.set_line_weight(diagram.line_weight());
    editor.set_meta(&diagram.meta.name, diagram.meta.description.as_deref());
    editor.set_settings(diagram.settings());
    editor.set_tags(&diagram.tags, &diagram.scenes);
    Ok(editor)
}

#[cfg(test)]
mod tests {
    use hiero_editor::testing::check_every_layout;

    use super::*;

    /// Every kind's properties and handles, in every type: a new type goes here too.
    #[test]
    fn no_types_controls_are_drawn_over_each_other() {
        let checks: [fn(); DiagramTypeId::ALL.len() - 1] = [
            check_every_layout::<Conceptual>,
            check_every_layout::<Physical>,
            check_every_layout::<DeployedComponent>,
            check_every_layout::<C4>,
            check_every_layout::<Flowchart>,
            check_every_layout::<Sequence>,
            check_every_layout::<HighLevel>,
            check_every_layout::<Archimate>,
            check_every_layout::<Erd>,
            check_every_layout::<State>,
        ];
        for check in checks {
            check();
        }
    }
}
