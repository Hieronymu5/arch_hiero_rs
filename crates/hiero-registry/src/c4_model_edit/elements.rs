//! Edits of a model's elements, and deleting from it.

use super::{
    AddableType, BTreeMap, Batch, Deserialize, Details, ElementFields, blank_none, element_in,
    element_name_problem, index_model, with_details, with_element_fields, with_new_element,
    without_items,
};

/// The kinds of element added outside deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ElementType {
    Person,
    SoftwareSystem,
    Container,
    Component,
    Element,
}

impl ElementType {
    const fn addable(self) -> AddableType {
        match self {
            Self::Person => AddableType::Person,
            Self::SoftwareSystem => AddableType::SoftwareSystem,
            Self::Container => AddableType::Container,
            Self::Component => AddableType::Component,
            Self::Element => AddableType::CustomElement,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddElement {
    #[serde(default, rename = "ref")]
    pub name_ref: Option<String>,
    #[serde(rename = "type")]
    pub element_type: ElementType,
    pub name: String,
    /// A container's system, or a component's container.
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateElement {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub technology: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub properties: Option<BTreeMap<String, String>>,
}

/// Deletes elements, with what they hold, and relationships, with what they imply.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    pub ids: Vec<String>,
}

impl Batch {
    pub(super) fn add_element(&mut self, op: &AddElement) -> Result<(), String> {
        let AddElement {
            name_ref,
            element_type,
            name,
            parent_id,
            description,
            technology,
            group,
        } = op;
        let parent = parent_id
            .as_deref()
            .map(|id| self.resolve(id))
            .transpose()?;
        let needs_parent = matches!(
            element_type,
            ElementType::Container | ElementType::Component
        );
        if needs_parent && parent.is_none() {
            return Err("A container goes in a software system, and a component in a container: give parent_id.".to_owned());
        }
        let (next, id) = with_new_element(
            &self.ws,
            element_type.addable(),
            name,
            parent.as_deref(),
        )
        .ok_or_else(|| {
            "Its parent_id isn't a software system for a container, or a container for a component."
                .to_owned()
        })?;
        self.ws = next;
        let current = element_in(&self.ws, &id)
            .map(|e| e.fields)
            .unwrap_or_default();
        if current.name != name.trim() {
            self.messages.push(format!(
                "“{}” was taken there, so it's called “{}”.",
                name.trim(),
                current.name
            ));
        }
        self.ws = with_element_fields(
            &self.ws,
            &id,
            &ElementFields {
                description: blank_none(description.clone()),
                technology: blank_none(technology.clone()),
                group: blank_none(group.clone()),
                ..current
            },
        );
        self.messages
            .push(format!("Added “{}” ({id}).", name.trim()));
        self.name(name_ref.as_ref(), id);
        Ok(())
    }

    pub(super) fn update_element(&mut self, op: &UpdateElement) -> Result<(), String> {
        let UpdateElement {
            id,
            name,
            description,
            technology,
            group,
            tags,
            url,
            properties,
        } = op;
        let id = self.resolve(id)?;
        self.element_type(&id)?;
        let current = element_in(&self.ws, &id).ok_or_else(|| {
            "An instance is named after what it's an instance of: use set_instance_of.".to_owned()
        })?;
        if let Some(name) = name
            && let Some(problem) = element_name_problem(&self.ws, &id, name)
        {
            return Err(problem);
        }
        let pick = |given: &Option<String>, now: Option<String>| match given {
            Some(text) => blank_none(Some(text.clone())),
            None => now,
        };
        let fields = ElementFields {
            name: name
                .clone()
                .map_or(current.fields.name.clone(), |n| n.trim().to_owned()),
            description: pick(description, current.fields.description.clone()),
            technology: pick(technology, current.fields.technology.clone()),
            group: pick(group, current.fields.group.clone()),
        };
        self.ws = with_element_fields(&self.ws, &id, &fields);
        if tags.is_some() || url.is_some() || properties.is_some() {
            let details = Details {
                labels: tags.clone().unwrap_or(current.details.labels),
                url: match url {
                    Some(u) => blank_none(Some(u.clone())),
                    None => current.details.url,
                },
                properties: properties.clone().unwrap_or(current.details.properties),
                perspectives: current.details.perspectives,
            };
            self.ws = with_details(&self.ws, &id, &details);
        }
        self.messages.push(format!("Updated “{}”.", fields.name));
        Ok(())
    }

    pub(super) fn delete(&mut self, op: &Delete) -> Result<(), String> {
        let Delete { ids } = op;
        let index = index_model(&self.ws);
        let mut elements = Vec::new();
        let mut relationships = Vec::new();
        for id in ids {
            let id = self.resolve(id)?;
            if index.element(&id).is_some() {
                elements.push(id);
            } else if index.relationship(&id).is_some() {
                relationships.push(id);
            } else {
                return Err(format!("There's nothing with the id “{id}” in the model."));
            }
        }
        let deleted = without_items(&self.ws, &elements, &relationships);
        self.messages.push(deleted.summary());
        self.ws = deleted.workspace;
        Ok(())
    }
}
