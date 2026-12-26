//! Edits of a model's relationships.

use super::{
    Batch, Deserialize, Details, InteractionStyle, RelationshipFields, blank_none, relationship_in,
    with_details, with_new_relationship, with_reconnected_relationship, with_relationship_fields,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRelationship {
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
    pub source_id: String,
    pub destination_id: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
    #[serde(default)]
    pub interaction_style: Option<InteractionStyle>,
}

/// Moves a relationship's start or end, or both, onto other elements, keeping what it is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReconnectRelationship {
    pub id: String,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub destination_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRelationship {
    pub id: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
    #[serde(default)]
    pub interaction_style: Option<InteractionStyle>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

impl Batch {
    pub(super) fn add_relationship(&mut self, op: &AddRelationship) -> Result<(), String> {
        let AddRelationship {
            name_ref,
            source_id,
            destination_id,
            description,
            technology,
            interaction_style,
        } = op;
        let (source, destination) = (self.resolve(source_id)?, self.resolve(destination_id)?);
        let (next, id) =
            with_new_relationship(&self.ws, &source, &destination, description.as_deref())?;
        self.ws = next;
        if technology.is_some() || interaction_style.is_some() {
            let current = relationship_in(&self.ws, &id)
                .map(|r| r.fields)
                .ok_or_else(|| "It couldn't be added.".to_owned())?;
            self.ws = with_relationship_fields(
                &self.ws,
                &id,
                &RelationshipFields {
                    technology: blank_none(technology.clone()),
                    interaction_style: interaction_style.unwrap_or(current.interaction_style),
                    ..current
                },
            );
        }
        self.messages.push(format!("Added relationship {id}."));
        self.name(name_ref.as_ref(), id);
        Ok(())
    }

    pub(super) fn reconnect_relationship(
        &mut self,
        op: &ReconnectRelationship,
    ) -> Result<(), String> {
        let ReconnectRelationship {
            id,
            source_id,
            destination_id,
        } = op;
        let id = self.resolve(id)?;
        let current = relationship_in(&self.ws, &id)
            .ok_or_else(|| format!("There's no relationship “{id}” in the model."))?;
        let source = source_id
            .as_ref()
            .map(|s| self.resolve(s))
            .transpose()?
            .unwrap_or(current.source_id);
        let destination = destination_id
            .as_ref()
            .map(|s| self.resolve(s))
            .transpose()?
            .unwrap_or(current.destination_id);
        self.ws = with_reconnected_relationship(&self.ws, &id, &source, &destination)?;
        self.messages
            .push(format!("Reconnected relationship {id}."));
        Ok(())
    }

    pub(super) fn update_relationship(&mut self, op: &UpdateRelationship) -> Result<(), String> {
        let UpdateRelationship {
            id,
            description,
            technology,
            interaction_style,
            tags,
        } = op;
        let id = self.resolve(id)?;
        let current = relationship_in(&self.ws, &id)
            .ok_or_else(|| format!("There's no relationship “{id}” in the model."))?;
        let pick = |given: &Option<String>, now: Option<String>| match given {
            Some(text) => blank_none(Some(text.clone())),
            None => now,
        };
        self.ws = with_relationship_fields(
            &self.ws,
            &id,
            &RelationshipFields {
                description: pick(description, current.fields.description.clone()),
                technology: pick(technology, current.fields.technology.clone()),
                interaction_style: interaction_style.unwrap_or(current.fields.interaction_style),
            },
        );
        if let Some(tags) = tags {
            self.ws = with_details(
                &self.ws,
                &id,
                &Details {
                    labels: tags.clone(),
                    ..current.details
                },
            );
        }
        self.messages.push(format!("Updated relationship {id}."));
        Ok(())
    }
}
