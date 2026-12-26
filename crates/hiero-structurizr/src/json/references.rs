//! Checking that what refers to something refers to something that's there.

use std::collections::HashMap;

use serde_json::Value;

use super::JsonError;
use super::read::Ignored;
use crate::workspace::{DeploymentNode, Element, ModelView, Relationship, Views, Workspace};

/// What a model element or relationship is, by the list it's in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Person,
    SoftwareSystem,
    Container,
    Component,
    CustomElement,
    DeploymentNode,
    InfrastructureNode,
    SoftwareSystemInstance,
    ContainerInstance,
    Relationship,
}

impl Kind {
    const ELEMENTS: &[Self] = &[
        Self::Person,
        Self::SoftwareSystem,
        Self::Container,
        Self::Component,
        Self::CustomElement,
        Self::DeploymentNode,
        Self::InfrastructureNode,
        Self::SoftwareSystemInstance,
        Self::ContainerInstance,
    ];

    /// Such as "a container" or "an infrastructure node".
    fn with_article(self) -> &'static str {
        match self {
            Self::Person => "a person",
            Self::SoftwareSystem => "a software system",
            Self::Container => "a container",
            Self::Component => "a component",
            Self::CustomElement => "a custom element",
            Self::DeploymentNode => "a deployment node",
            Self::InfrastructureNode => "an infrastructure node",
            Self::SoftwareSystemInstance => "a software system instance",
            Self::ContainerInstance => "a container instance",
            Self::Relationship => "a relationship",
        }
    }
}

/// Every id in the model, with what it is and where.
#[derive(Default)]
struct Items {
    found: HashMap<String, (Kind, String)>,
    relationships: Vec<(Relationship, String)>,
    /// What each instance is an instance of, with what it must be and where it's said.
    instances_of: Vec<(String, Kind, String)>,
}

impl Items {
    fn add(&mut self, id: &str, kind: Kind, path: String) -> Result<(), JsonError> {
        if let Some((_, before)) = self.found.get(id) {
            return Err(JsonError(format!(
                "{path}: the id {} is already used by {before}.",
                quote(id)
            )));
        }
        self.found.insert(id.to_owned(), (kind, path));
        Ok(())
    }

    fn add_element(
        &mut self,
        id: &str,
        relationships: Option<&Vec<Relationship>>,
        kind: Kind,
        path: &str,
    ) -> Result<(), JsonError> {
        self.add(id, kind, path.to_owned())?;
        for (i, r) in relationships.into_iter().flatten().enumerate() {
            let at = format!("{path}.relationships[{i}]");
            self.add(&r.item.id, Kind::Relationship, at.clone())?;
            self.relationships.push((r.clone(), at));
        }
        Ok(())
    }

    fn element(&mut self, e: &Element, kind: Kind, path: &str) -> Result<(), JsonError> {
        self.add_element(&e.item.id, e.relationships.as_ref(), kind, path)
    }

    fn node(&mut self, node: &DeploymentNode, at: &str) -> Result<(), JsonError> {
        self.element(&node.element, Kind::DeploymentNode, at)?;
        for (i, e) in node.infrastructure_nodes.iter().flatten().enumerate() {
            self.element(
                &e.element,
                Kind::InfrastructureNode,
                &format!("{at}.infrastructureNodes[{i}]"),
            )?;
        }
        for (i, e) in node.software_system_instances.iter().flatten().enumerate() {
            let at = format!("{at}.softwareSystemInstances[{i}]");
            let instance = &e.instance;
            self.add_element(
                &instance.item.id,
                instance.relationships.as_ref(),
                Kind::SoftwareSystemInstance,
                &at,
            )?;
            self.instances_of.push((
                e.software_system_id.clone(),
                Kind::SoftwareSystem,
                format!("{at}.softwareSystemId"),
            ));
        }
        for (i, e) in node.container_instances.iter().flatten().enumerate() {
            let at = format!("{at}.containerInstances[{i}]");
            let instance = &e.instance;
            self.add_element(
                &instance.item.id,
                instance.relationships.as_ref(),
                Kind::ContainerInstance,
                &at,
            )?;
            self.instances_of.push((
                e.container_id.clone(),
                Kind::Container,
                format!("{at}.containerId"),
            ));
        }
        for (i, child) in node.children.iter().flatten().enumerate() {
            self.node(child, &format!("{at}.children[{i}]"))?;
        }
        Ok(())
    }

    /// Fails unless `id` is one of `kinds`, saying where it's referred to from.
    fn expect(&self, id: Option<&str>, kinds: &[Kind], at: &str) -> Result<(), JsonError> {
        let Some(id) = id else {
            return Ok(());
        };
        if self
            .found
            .get(id)
            .is_some_and(|(kind, _)| kinds.contains(kind))
        {
            return Ok(());
        }
        let what = if kinds.len() == 1 {
            kinds[0].with_article()
        } else {
            "an element"
        };
        Err(JsonError(format!("{at}: {} isn’t {what}.", quote(id))))
    }
}

/// `text` in double quotes, as JSON writes it.
fn quote(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// Fails when an id is used twice, or a relationship, instance, view, or animation refers to an
/// element, relationship, or view that isn't there, or that's the wrong kind. A default view
/// that isn't there is left out, and listed in `ignored`, as Structurizr opens the first view.
pub(super) fn check_references(
    workspace: &mut Workspace,
    ignored: &mut Ignored,
) -> Result<(), JsonError> {
    let mut items = Items::default();
    if let Some(model) = &workspace.model {
        for (i, e) in model.people.iter().flatten().enumerate() {
            items.element(&e.element, Kind::Person, &format!("model.people[{i}]"))?;
        }
        for (i, e) in model.custom_elements.iter().flatten().enumerate() {
            items.element(
                &e.element,
                Kind::CustomElement,
                &format!("model.customElements[{i}]"),
            )?;
        }
        for (i, system) in model.software_systems.iter().flatten().enumerate() {
            let at = format!("model.softwareSystems[{i}]");
            items.element(&system.element, Kind::SoftwareSystem, &at)?;
            for (j, container) in system.containers.iter().flatten().enumerate() {
                let at = format!("{at}.containers[{j}]");
                items.element(&container.element, Kind::Container, &at)?;
                for (k, component) in container.components.iter().flatten().enumerate() {
                    items.element(
                        &component.element,
                        Kind::Component,
                        &format!("{at}.components[{k}]"),
                    )?;
                }
            }
        }
        for (i, node) in model.deployment_nodes.iter().flatten().enumerate() {
            items.node(node, &format!("model.deploymentNodes[{i}]"))?;
        }
    }
    for (r, at) in &items.relationships {
        items.expect(
            Some(&r.source_id),
            Kind::ELEMENTS,
            &format!("{at}.sourceId"),
        )?;
        items.expect(
            Some(&r.destination_id),
            Kind::ELEMENTS,
            &format!("{at}.destinationId"),
        )?;
        items.expect(
            r.linked_relationship_id.as_deref(),
            &[Kind::Relationship],
            &format!("{at}.linkedRelationshipId"),
        )?;
    }
    for (id, kind, at) in &items.instances_of {
        items.expect(Some(id), &[*kind], at)?;
    }
    if let Some(views) = &mut workspace.views {
        check_views(views, &items, ignored)?;
    }
    Ok(())
}

/// The views' keys, each with where it is, and those of static views, which a filtered view
/// can be of.
#[derive(Default)]
struct Keys {
    all: HashMap<String, String>,
    statics: Vec<String>,
}

impl Keys {
    fn add(&mut self, key: &str, at: &str, is_static: bool) -> Result<(), JsonError> {
        if let Some(before) = self.all.get(key) {
            return Err(JsonError(format!(
                "{at}: the key {} is already used by {before}.",
                quote(key)
            )));
        }
        self.all.insert(key.to_owned(), at.to_owned());
        if is_static {
            self.statics.push(key.to_owned());
        }
        Ok(())
    }
}

/// Checks each view's key, scope, elements, relationships, and animation steps.
fn check_views(views: &mut Views, items: &Items, ignored: &mut Ignored) -> Result<(), JsonError> {
    let mut keys = Keys::default();
    let check_model_view = |view: &ModelView, at: &str| -> Result<(), JsonError> {
        for (i, e) in view.elements.iter().flatten().enumerate() {
            items.expect(
                Some(&e.id),
                Kind::ELEMENTS,
                &format!("{at}.elements[{i}].id"),
            )?;
        }
        for (i, r) in view.relationships.iter().flatten().enumerate() {
            items.expect(
                Some(&r.id),
                &[Kind::Relationship],
                &format!("{at}.relationships[{i}].id"),
            )?;
        }
        for (i, step) in view.animations.iter().flatten().enumerate() {
            for (j, id) in step.elements.iter().flatten().enumerate() {
                items.expect(
                    Some(id),
                    Kind::ELEMENTS,
                    &format!("{at}.animations[{i}].elements[{j}]"),
                )?;
            }
            for (j, id) in step.relationships.iter().flatten().enumerate() {
                items.expect(
                    Some(id),
                    &[Kind::Relationship],
                    &format!("{at}.animations[{i}].relationships[{j}]"),
                )?;
            }
        }
        Ok(())
    };
    let system = &[Kind::SoftwareSystem];
    for (i, v) in views.system_landscape_views.iter().flatten().enumerate() {
        let at = format!("views.systemLandscapeViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.system_context_views.iter().flatten().enumerate() {
        let at = format!("views.systemContextViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.container_views.iter().flatten().enumerate() {
        let at = format!("views.containerViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.component_views.iter().flatten().enumerate() {
        let at = format!("views.componentViews[{i}]");
        keys.add(&v.view.view.key, &at, true)?;
        items.expect(
            Some(&v.container_id),
            &[Kind::Container],
            &format!("{at}.containerId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.dynamic_views.iter().flatten().enumerate() {
        let at = format!("views.dynamicViews[{i}]");
        keys.add(&v.view.view.key, &at, false)?;
        items.expect(
            v.element_id.as_deref(),
            &[Kind::SoftwareSystem, Kind::Container],
            &format!("{at}.elementId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.deployment_views.iter().flatten().enumerate() {
        let at = format!("views.deploymentViews[{i}]");
        keys.add(&v.view.view.key, &at, false)?;
        items.expect(
            v.view.software_system_id.as_deref(),
            system,
            &format!("{at}.softwareSystemId"),
        )?;
        check_model_view(&v.view, &at)?;
    }
    for (i, v) in views.custom_views.iter().flatten().enumerate() {
        let at = format!("views.customViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        check_model_view(v, &at)?;
    }
    for (i, v) in views.image_views.iter().flatten().enumerate() {
        let at = format!("views.imageViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        items.expect(
            v.element_id.as_deref(),
            Kind::ELEMENTS,
            &format!("{at}.elementId"),
        )?;
    }
    // After the others, as a filtered view's base is one of them.
    for (i, v) in views.filtered_views.iter().flatten().enumerate() {
        let at = format!("views.filteredViews[{i}]");
        keys.add(&v.view.key, &at, false)?;
        if !keys.statics.contains(&v.base_view_key) {
            return Err(JsonError(format!(
                "{at}.baseViewKey: {} isn’t the key of a system landscape, system context, \
                 container, or component view.",
                quote(&v.base_view_key)
            )));
        }
    }
    if let Some(configuration) = &mut views.configuration {
        for (name, value) in [
            ("defaultView", &mut configuration.default_view),
            ("lastSavedView", &mut configuration.last_saved_view),
        ] {
            if let Some(key) = value.as_deref()
                && !keys.all.contains_key(key)
            {
                ignored.add(format!("views.configuration.{name} = {}", quote(key)));
                *value = None;
            }
        }
    }
    Ok(())
}
