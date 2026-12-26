//! The views the DSL parser builds, with the rules Structurizr's Java views keep: which
//! elements each kind of view can hold, what `include *` adds, how relationships come with the
//! elements they join, animation steps, and a dynamic view's numbered steps. See Structurizr's
//! `ModelView.java` and its subclasses, and the prototype's `dsl-views.ts`.

use serde_json::{Map, Value, json};

use super::model::{ElementRef, ElementType, Model, RelationshipRef};

/// Why an element can't go in a view: one it can't hold, which `include *` and expressions
/// skip without a word, or a mistake, which stops the parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewError {
    NotPermitted(String),
    Model(String),
}

pub type ViewResult<T> = Result<T, ViewError>;

fn not_permitted<T>(message: impl Into<String>) -> ViewResult<T> {
    Err(ViewError::NotPermitted(message.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    SystemLandscape,
    SystemContext,
    Container,
    Component,
    Dynamic,
    Deployment,
    Custom,
}

/// A relationship on a view, or a dynamic view's step.
#[derive(Debug, Clone, PartialEq)]
pub struct RelationshipInView {
    pub relationship: RelationshipRef,
    pub description: Option<String>,
    pub order: Option<String>,
    pub response: bool,
    pub url: Option<String>,
    pub properties: Vec<(String, String)>,
}

impl RelationshipInView {
    fn of(relationship: RelationshipRef) -> Self {
        Self {
            relationship,
            description: None,
            order: None,
            response: false,
            url: None,
            properties: Vec::new(),
        }
    }
}

/// An animation step: what it adds, in the order added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimationStep {
    pub elements: Vec<ElementRef>,
    pub relationships: Vec<RelationshipRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelViewBuilder {
    pub kind: ViewKind,
    pub key: String,
    pub generated_key: bool,
    pub order: i64,
    pub title: String,
    pub description: String,
    pub properties: Vec<(String, String)>,
    pub automatic_layout: Option<Value>,
    /// The software system, container, or dynamic view's element in scope, if any.
    pub scope: Option<ElementRef>,
    /// In the order added, each once.
    pub elements: Vec<ElementRef>,
    /// In the order added, each once.
    pub relationships: Vec<RelationshipInView>,
    /// A dynamic view's steps, in the order added, each a relationship, maybe again.
    pub steps: Vec<RelationshipInView>,
    pub animations: Vec<AnimationStep>,
    sequence: SequenceNumber,
    /// A deployment view's environment.
    pub environment: String,
}

impl ModelViewBuilder {
    pub fn new(
        kind: ViewKind,
        model: &Model,
        key: String,
        order: i64,
        description: String,
        scope: Option<ElementRef>,
    ) -> ViewResult<Self> {
        let mut view = Self {
            kind,
            key,
            generated_key: false,
            order,
            title: String::new(),
            description,
            properties: Vec::new(),
            automatic_layout: None,
            scope,
            elements: Vec::new(),
            relationships: Vec::new(),
            steps: Vec::new(),
            animations: Vec::new(),
            sequence: SequenceNumber::default(),
            environment: String::new(),
        };
        if kind == ViewKind::SystemContext
            && let Some(scope) = scope
        {
            view.add_element(model, scope, true)?;
        }
        Ok(view)
    }

    /// The software system this view is of, or its scope's.
    pub fn software_system(&self, model: &Model) -> Option<ElementRef> {
        let scope = self.scope?;
        if model.element(scope).element_type == ElementType::Container {
            model.element(scope).parent
        } else {
            Some(scope)
        }
    }

    /// The view's name, as Structurizr's Java views give it.
    pub fn name(&self, model: &Model) -> String {
        let system = self
            .software_system(model)
            .map_or(String::new(), |s| model.element(s).name.clone());
        let scope = self.scope.map(|s| model.element(s));
        match self.kind {
            ViewKind::SystemLandscape => "System Landscape View".into(),
            ViewKind::SystemContext => format!("System Context View: {system}"),
            ViewKind::Container => format!("Container View: {system}"),
            ViewKind::Component => format!(
                "Component View: {system} - {}",
                scope.map_or("", |s| s.name.as_str())
            ),
            ViewKind::Dynamic => match scope {
                None => "Dynamic View".into(),
                Some(s) if s.element_type == ElementType::Container => {
                    format!("Dynamic View: {system} - {}", s.name)
                }
                Some(s) => format!("Dynamic View: {}", s.name),
            },
            ViewKind::Deployment => {
                if self.software_system(model).is_some() {
                    format!("Deployment View: {system} - {}", self.environment)
                } else {
                    format!("Deployment View: {}", self.environment)
                }
            }
            ViewKind::Custom => format!("Custom View: {}", self.title),
        }
    }

    pub fn has(&self, e: ElementRef) -> bool {
        self.elements.contains(&e)
    }

    pub fn has_relationship(&self, r: RelationshipRef) -> bool {
        self.relationships.iter().any(|v| v.relationship == r)
    }

    // Adding and removing.

    pub fn add_element(
        &mut self,
        model: &Model,
        e: ElementRef,
        add_relationships: bool,
    ) -> ViewResult<()> {
        self.check(model, e)?;
        if !self.has(e) {
            self.elements.push(e);
        }
        if add_relationships {
            for &r in &model.element(e).relationships {
                if self.has(model.relationship(r).destination) {
                    self.add_relationship_view(r);
                }
            }
            for other in self.elements.clone() {
                for &r in &model.element(other).relationships {
                    if model.relationship(r).destination == e {
                        self.add_relationship_view(r);
                    }
                }
            }
        }
        Ok(())
    }

    /// Adds `e`, skipping it when the view can't hold it.
    pub fn try_add(
        &mut self,
        model: &Model,
        e: ElementRef,
        add_relationships: bool,
    ) -> ViewResult<()> {
        match self.add_element(model, e, add_relationships) {
            Err(ViewError::NotPermitted(_)) => Ok(()),
            other => other,
        }
    }

    pub fn remove_element(&mut self, model: &Model, e: ElementRef) -> ViewResult<()> {
        if self.kind == ViewKind::SystemContext && Some(e) == self.scope {
            return Err(ViewError::Model(format!(
                "The element named '{}' cannot be removed from this view.",
                model.element(e).name
            )));
        }
        self.elements.retain(|&x| x != e);
        self.relationships.retain(|v| {
            let r = model.relationship(v.relationship);
            r.source != e && r.destination != e
        });
        Ok(())
    }

    /// Adds `r` when both its ends are in the view.
    pub fn add_relationship(&mut self, model: &Model, r: RelationshipRef) {
        let rel = model.relationship(r);
        if self.has(rel.source) && self.has(rel.destination) {
            self.add_relationship_view(r);
        }
    }

    pub fn remove_relationship(&mut self, r: RelationshipRef) {
        self.relationships.retain(|v| v.relationship != r);
    }

    fn add_relationship_view(&mut self, r: RelationshipRef) {
        if !self.has_relationship(r) {
            self.relationships.push(RelationshipInView::of(r));
        }
    }

    // Rules.

    fn check(&self, model: &Model, e: ElementRef) -> ViewResult<()> {
        let element = model.element(e);
        let t = element.element_type;
        let system = self.software_system(model);
        match self.kind {
            ViewKind::SystemLandscape | ViewKind::SystemContext => {
                if !matches!(
                    t,
                    ElementType::CustomElement | ElementType::Person | ElementType::SoftwareSystem
                ) {
                    return not_permitted(format!(
                        "Only people and software systems can be added to a {} view.",
                        if self.kind == ViewKind::SystemContext {
                            "system context"
                        } else {
                            "system landscape"
                        }
                    ));
                }
                Ok(())
            }
            ViewKind::Container => match t {
                ElementType::CustomElement | ElementType::Person => Ok(()),
                ElementType::SoftwareSystem => {
                    if Some(e) == system {
                        return not_permitted(
                            "The software system in scope cannot be added to a container view.",
                        );
                    }
                    self.check_parent_and_children(model, e)
                }
                ElementType::Container => self.check_parent_and_children(model, e),
                _ => not_permitted(
                    "Only people, software systems, and containers can be added to a container view.",
                ),
            },
            ViewKind::Component => match t {
                ElementType::CustomElement | ElementType::Person => Ok(()),
                ElementType::SoftwareSystem => {
                    if self.scope.and_then(|s| model.element(s).parent) == Some(e) {
                        return not_permitted(
                            "The software system in scope cannot be added to a component view.",
                        );
                    }
                    self.check_parent_and_children(model, e)
                }
                ElementType::Container => {
                    if Some(e) == self.scope {
                        return not_permitted(
                            "The container in scope cannot be added to a component view.",
                        );
                    }
                    self.check_parent_and_children(model, e)
                }
                ElementType::Component => self.check_parent_and_children(model, e),
                _ => not_permitted(
                    "Only people, software systems, containers, and components can be added to a component view.",
                ),
            },
            ViewKind::Custom => {
                if t != ElementType::CustomElement {
                    return not_permitted("Only custom elements can be added to a custom view.");
                }
                Ok(())
            }
            ViewKind::Deployment => self.check_deployment(model, e),
            ViewKind::Dynamic => self.check_dynamic(model, e),
        }
    }

    fn check_parent_and_children(&self, model: &Model, e: ElementRef) -> ViewResult<()> {
        let mut parent = model.element(e).parent;
        while let Some(p) = parent {
            if self.has(p) {
                return not_permitted(format!(
                    "A parent of {} is already in this view.",
                    model.element(e).name
                ));
            }
            parent = model.element(p).parent;
        }
        for &other in &self.elements {
            let mut parent = model.element(other).parent;
            while let Some(p) = parent {
                if p == e {
                    return not_permitted(format!(
                        "A child of {} is already in this view.",
                        model.element(e).name
                    ));
                }
                parent = model.element(p).parent;
            }
        }
        Ok(())
    }

    fn check_deployment(&self, model: &Model, e: ElementRef) -> ViewResult<()> {
        let element = model.element(e);
        if element.element_type == ElementType::CustomElement {
            return Ok(());
        }
        if !matches!(
            element.element_type,
            ElementType::DeploymentNode
                | ElementType::InfrastructureNode
                | ElementType::SoftwareSystemInstance
                | ElementType::ContainerInstance
        ) {
            return not_permitted(
                "Only deployment nodes, infrastructure nodes, software system instances, and container instances can be added to deployment views.",
            );
        }
        if element.environment != self.environment {
            return not_permitted(format!(
                "Only elements in the {} deployment environment can be added to this view.",
                self.environment
            ));
        }
        let system = self.software_system(model);
        if system.is_some()
            && element.element_type == ElementType::SoftwareSystemInstance
            && element.instance_of == system
        {
            return not_permitted(
                "The software system in scope cannot be added to a deployment view.",
            );
        }
        if element.element_type == ElementType::SoftwareSystemInstance {
            let systems: Vec<Option<ElementRef>> = self
                .elements
                .iter()
                .filter(|&&x| model.element(x).element_type == ElementType::ContainerInstance)
                .map(|&x| {
                    model
                        .element(x)
                        .instance_of
                        .and_then(|o| model.element(o).parent)
                })
                .collect();
            if systems.contains(&element.instance_of) {
                return not_permitted(format!(
                    "A child of {} is already in this view.",
                    element.name
                ));
            }
        }
        if element.element_type == ElementType::ContainerInstance {
            let systems: Vec<Option<ElementRef>> = self
                .elements
                .iter()
                .filter(|&&x| model.element(x).element_type == ElementType::SoftwareSystemInstance)
                .map(|&x| model.element(x).instance_of)
                .collect();
            if systems.contains(&element.instance_of.and_then(|o| model.element(o).parent)) {
                return not_permitted(format!(
                    "A parent of {} is already in this view.",
                    element.name
                ));
            }
        }
        Ok(())
    }

    fn check_dynamic(&self, model: &Model, e: ElementRef) -> ViewResult<()> {
        let element = model.element(e);
        if matches!(
            element.element_type,
            ElementType::CustomElement | ElementType::Person
        ) {
            return Ok(());
        }
        if !element.is_static() {
            return not_permitted(
                "Only people, software systems, containers and components can be added to dynamic views.",
            );
        }
        let scope = self.scope;
        let scope_type = scope.map(|s| model.element(s).element_type);
        if scope_type == Some(ElementType::SoftwareSystem) {
            if Some(e) == scope {
                return not_permitted(format!(
                    "{} is already the scope of this view and cannot be added to it.",
                    element.name
                ));
            }
            match element.element_type {
                ElementType::SoftwareSystem | ElementType::Container => {
                    self.check_parent_and_children(model, e)?;
                }
                ElementType::Component => {
                    return not_permitted(
                        "Components can't be added to a dynamic view when the scope is a software system.",
                    );
                }
                _ => {}
            }
        }
        if scope_type == Some(ElementType::Container) {
            if Some(e) == scope || Some(e) == scope.and_then(|s| model.element(s).parent) {
                return not_permitted(format!(
                    "{} is already the scope of this view and cannot be added to it.",
                    element.name
                ));
            }
            self.check_parent_and_children(model, e)?;
        }
        if scope.is_none() && element.element_type != ElementType::SoftwareSystem {
            return not_permitted(
                "Only people and software systems can be added to this dynamic view.",
            );
        }
        Ok(())
    }

    // Default elements: what `include *` adds.

    pub fn add_default_elements(&mut self, model: &Model, greedy: bool) -> ViewResult<()> {
        let system = self.software_system(model);
        match self.kind {
            ViewKind::SystemLandscape => {
                for s in model.top_level(ElementType::SoftwareSystem) {
                    self.try_add(model, s, true)?;
                }
                for p in model.top_level(ElementType::Person) {
                    self.try_add(model, p, true)?;
                }
                for e in self.elements.clone() {
                    self.add_nearest_neighbours(model, e, &[ElementType::CustomElement])?;
                }
            }
            ViewKind::SystemContext => {
                let Some(system) = system else { return Ok(()) };
                self.add_nearest_neighbours(model, system, &[ElementType::CustomElement])?;
                self.add_nearest_neighbours(model, system, &[ElementType::Person])?;
                self.add_nearest_neighbours(model, system, &[ElementType::SoftwareSystem])?;
                if !greedy {
                    self.remove_relationships_not_connected_to(model, &[system]);
                }
            }
            ViewKind::Container => {
                let Some(system) = system else { return Ok(()) };
                let containers = model.element(system).children.clone();
                for &container in &containers {
                    self.add_element(model, container, true)?;
                    self.add_nearest_neighbours(model, container, &[ElementType::CustomElement])?;
                    self.add_nearest_neighbours(model, container, &[ElementType::Person])?;
                    self.add_nearest_neighbours(model, container, &[ElementType::SoftwareSystem])?;
                }
                if !greedy {
                    self.remove_relationships_not_connected_to(model, &containers);
                }
            }
            ViewKind::Component => {
                let Some(container) = self.scope else {
                    return Ok(());
                };
                let components = model.element(container).children.clone();
                let siblings = system.map_or_else(Vec::new, |s| model.element(s).children.clone());
                for &component in &components {
                    self.add_element(model, component, true)?;
                    for &other in &siblings {
                        if model.efferent(other, component, None).is_some()
                            || model.efferent(component, other, None).is_some()
                        {
                            self.add_element(model, other, true)?;
                        }
                    }
                    self.add_nearest_neighbours(model, component, &[ElementType::CustomElement])?;
                    self.add_nearest_neighbours(model, component, &[ElementType::Person])?;
                    self.add_nearest_neighbours(model, component, &[ElementType::SoftwareSystem])?;
                }
                if !greedy {
                    self.remove_relationships_not_connected_to(model, &components);
                }
            }
            ViewKind::Custom => {
                for e in model.top_level(ElementType::CustomElement) {
                    self.try_add(model, e, true)?;
                }
            }
            ViewKind::Deployment => {
                for node in model.top_level(ElementType::DeploymentNode) {
                    if model.element(node).environment == self.environment {
                        self.add_deployment_node(model, node, true)?;
                    }
                }
                for e in self.elements.clone() {
                    self.add_nearest_neighbours(model, e, &[ElementType::CustomElement])?;
                }
            }
            ViewKind::Dynamic => {}
        }
        Ok(())
    }

    /// `e`, and the elements of `types` it has relationships with, either way.
    pub fn add_nearest_neighbours(
        &mut self,
        model: &Model,
        e: ElementRef,
        types: &[ElementType],
    ) -> ViewResult<()> {
        match self.add_element(model, e, true) {
            Err(ViewError::NotPermitted(_)) => return Ok(()),
            Err(other) => return Err(other),
            Ok(()) => {}
        }
        for &r in &model.relationships {
            let rel = model.relationship(r);
            if rel.source == e && types.contains(&model.element(rel.destination).element_type) {
                self.try_add(model, rel.destination, true)?;
            }
        }
        for &r in &model.relationships {
            let rel = model.relationship(r);
            if rel.destination == e && types.contains(&model.element(rel.source).element_type) {
                self.try_add(model, rel.source, true)?;
            }
        }
        Ok(())
    }

    fn remove_relationships_not_connected_to(&mut self, model: &Model, elements: &[ElementRef]) {
        self.relationships.retain(|v| {
            let r = model.relationship(v.relationship);
            elements.contains(&r.source) || elements.contains(&r.destination)
        });
    }

    // Deployment views.

    /// A deployment node, with everything deployed on it, and its parents, when it holds any.
    pub fn add_deployment_node(
        &mut self,
        model: &Model,
        node: ElementRef,
        add_relationships: bool,
    ) -> ViewResult<()> {
        if self.add_deployed_on(model, node, add_relationships)? {
            let mut parent = model.element(node).parent;
            while let Some(p) = parent {
                self.add_element(model, p, add_relationships)?;
                parent = model.element(p).parent;
            }
        }
        Ok(())
    }

    fn add_deployed_on(
        &mut self,
        model: &Model,
        node: ElementRef,
        add_relationships: bool,
    ) -> ViewResult<bool> {
        let mut holds = false;
        let children = model.element(node).children.clone();
        let of = |t: ElementType| -> Vec<ElementRef> {
            children
                .iter()
                .copied()
                .filter(|&c| model.element(c).element_type == t)
                .collect()
        };
        for instance in of(ElementType::SoftwareSystemInstance) {
            match self.add_element(model, instance, add_relationships) {
                Ok(()) => holds = true,
                Err(ViewError::NotPermitted(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let system = self.software_system(model);
        for instance in of(ElementType::ContainerInstance) {
            let of_system = model
                .element(instance)
                .instance_of
                .and_then(|o| model.element(o).parent);
            if system.is_none() || of_system == system {
                match self.add_element(model, instance, add_relationships) {
                    Ok(()) => holds = true,
                    Err(ViewError::NotPermitted(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        for infrastructure in of(ElementType::InfrastructureNode) {
            self.add_element(model, infrastructure, add_relationships)?;
            holds = true;
        }
        for child in of(ElementType::DeploymentNode) {
            holds = self.add_deployed_on(model, child, add_relationships)? || holds;
        }
        if holds {
            self.add_element(model, node, add_relationships)?;
        }
        Ok(holds)
    }

    /// An infrastructure node or instance, and the deployment nodes it's on.
    pub fn add_deployed(&mut self, model: &Model, e: ElementRef) -> ViewResult<()> {
        self.add_element(model, e, true)?;
        let mut parent = model.element(e).parent;
        while let Some(p) = parent {
            self.add_element(model, p, true)?;
            parent = model.element(p).parent;
        }
        Ok(())
    }

    pub fn remove_deployment_node(&mut self, model: &Model, node: ElementRef) -> ViewResult<()> {
        for child in model.element(node).children.clone() {
            if model.element(child).element_type == ElementType::DeploymentNode {
                self.remove_deployment_node(model, child)?;
            } else {
                self.remove_element(model, child)?;
            }
        }
        self.remove_element(model, node)
    }

    // Animation.

    /// An animation step adding `elements`, those not in an earlier step, with the
    /// relationships between them and what earlier steps added. A deployment view's step adds
    /// the deployment nodes they're on too.
    pub fn add_animation(&mut self, model: &Model, elements: &[ElementRef]) -> ViewResult<()> {
        let mut before: Vec<ElementRef> = self
            .animations
            .iter()
            .flat_map(|step| step.elements.iter().copied())
            .collect();
        let mut added: Vec<ElementRef> = Vec::new();
        for &e in elements {
            if self.has(e) && !before.contains(&e) {
                before.push(e);
                added.push(e);
                if self.kind == ViewKind::Deployment {
                    let mut node = model.element(e).parent;
                    while let Some(n) = node {
                        if !before.contains(&n) {
                            before.push(n);
                            added.push(n);
                        }
                        node = model.element(n).parent;
                    }
                }
            }
        }
        if added.is_empty() {
            return Err(ViewError::Model(
                "None of the specified elements exist in this view.".into(),
            ));
        }
        let mut relationships = Vec::new();
        for v in &self.relationships {
            let r = model.relationship(v.relationship);
            if ((added.contains(&r.source) && before.contains(&r.destination))
                || (before.contains(&r.source) && added.contains(&r.destination)))
                && !relationships.contains(&v.relationship)
            {
                relationships.push(v.relationship);
            }
        }
        self.animations.push(AnimationStep {
            elements: added,
            relationships,
        });
        Ok(())
    }

    // Dynamic views.

    /// A step from `source` to `destination`: their relationship, the last with `technology`
    /// when it's given, else the one with `description`, else any; or, when the view already
    /// has the relationship the other way, its answer. Returns the step's index.
    pub fn add_step(
        &mut self,
        model: &Model,
        source: ElementRef,
        description: &str,
        technology: &str,
        destination: ElementRef,
    ) -> ViewResult<usize> {
        self.check(model, source)?;
        self.check(model, destination)?;
        let with_technology = |from: ElementRef, to: ElementRef| {
            model
                .element(from)
                .relationships
                .iter()
                .copied()
                .rfind(|&r| {
                    let rel = model.relationship(r);
                    rel.destination == to && rel.technology == technology
                })
        };
        let relationship = if technology.is_empty() {
            model
                .efferent(source, destination, Some(description))
                .or_else(|| model.efferent(source, destination, None))
        } else {
            with_technology(source, destination)
        };
        if let Some(r) = relationship {
            self.add_element(model, source, false)?;
            self.add_element(model, destination, false)?;
            return Ok(self.add_step_view(r, description, false));
        }
        let back = if technology.is_empty() {
            model.efferent(destination, source, None)
        } else {
            with_technology(destination, source)
        };
        if let Some(r) = back
            && self.steps.iter().any(|s| s.relationship == r)
        {
            self.add_element(model, source, false)?;
            self.add_element(model, destination, false)?;
            return Ok(self.add_step_view(r, description, true));
        }
        let (s, d) = (
            &model.element(source).name,
            &model.element(destination).name,
        );
        Err(ViewError::Model(if technology.is_empty() {
            format!("A relationship between {s} and {d} does not exist in model.")
        } else {
            format!(
                "A relationship between {s} and {d} with technology {technology} does not exist in model."
            )
        }))
    }

    /// A step that's `r`, by its identifier. Returns the step's index.
    pub fn add_relationship_step(
        &mut self,
        model: &Model,
        r: RelationshipRef,
        description: &str,
    ) -> ViewResult<usize> {
        let rel = model.relationship(r);
        let (source, destination) = (rel.source, rel.destination);
        self.check(model, source)?;
        self.check(model, destination)?;
        self.add_element(model, source, false)?;
        self.add_element(model, destination, false)?;
        Ok(self.add_step_view(r, description, false))
    }

    fn add_step_view(&mut self, r: RelationshipRef, description: &str, response: bool) -> usize {
        let order = self.sequence.next();
        self.steps.push(RelationshipInView {
            relationship: r,
            description: Some(description.to_owned()),
            order: Some(order),
            response,
            url: None,
            properties: Vec::new(),
        });
        self.steps.len() - 1
    }

    pub fn start_parallel_sequence(&mut self) {
        self.sequence.start_parallel();
    }

    pub fn end_parallel_sequence(&mut self, continue_numbering: bool) {
        self.sequence.end_parallel(continue_numbering);
    }

    // As JSON.

    pub fn to_json(&self, model: &Model) -> Value {
        let dynamic = self.kind == ViewKind::Dynamic;
        // Java keeps a view's relationships in a set ordered by "id/order", so a step repeated
        // with its order is kept once, and steps with the same order come by id.
        let key = |r: &RelationshipInView| {
            format!(
                "{}/{}",
                model.relationship(r.relationship).id,
                r.order.as_deref().unwrap_or("null")
            )
        };
        let mut kept: Vec<&RelationshipInView> = Vec::new();
        for r in if dynamic {
            &self.steps
        } else {
            &self.relationships
        } {
            if !kept.iter().any(|k| key(k) == key(r)) {
                kept.push(r);
            }
        }
        kept.sort_by_key(|r| key(r));
        if dynamic {
            let numeric = kept
                .iter()
                .all(|r| r.order.as_deref().is_some_and(|o| js_number(o).is_some()));
            if numeric {
                kept.sort_by(|a, b| {
                    let n = |r: &RelationshipInView| {
                        r.order.as_deref().and_then(js_number).unwrap_or(0.0)
                    };
                    n(a).total_cmp(&n(b))
                });
            } else {
                kept.sort_by(|a, b| {
                    a.order
                        .as_deref()
                        .unwrap_or_default()
                        .cmp(b.order.as_deref().unwrap_or_default())
                });
            }
        }
        let mut map = view_json(
            &self.key,
            self.generated_key,
            &self.name(model),
            self.order,
            &self.title,
            &self.description,
            &self.properties,
        );
        match self.kind {
            ViewKind::SystemLandscape | ViewKind::SystemContext => {
                map.insert("enterpriseBoundaryVisible".into(), json!(true));
            }
            ViewKind::Container => {
                map.insert(
                    "externalSoftwareSystemBoundariesVisible".into(),
                    json!(false),
                );
            }
            ViewKind::Component => {
                map.insert("externalContainerBoundariesVisible".into(), json!(false));
            }
            ViewKind::Dynamic => {
                map.insert("externalBoundariesVisible".into(), json!(false));
            }
            _ => {}
        }
        match self.kind {
            ViewKind::Component => {
                if let Some(scope) = self.scope {
                    map.insert("containerId".into(), json!(model.element(scope).id));
                }
            }
            ViewKind::Dynamic => {
                if let Some(scope) = self.scope {
                    map.insert("elementId".into(), json!(model.element(scope).id));
                }
            }
            _ => {
                if let Some(system) = self.software_system(model) {
                    map.insert("softwareSystemId".into(), json!(model.element(system).id));
                }
            }
        }
        if self.kind == ViewKind::Deployment {
            map.insert("environment".into(), json!(self.environment));
        }
        if let Some(layout) = &self.automatic_layout {
            map.insert("automaticLayout".into(), layout.clone());
        }
        // Java keeps a view's elements in a set ordered by id.
        let mut elements = self.elements.clone();
        elements.sort_by_key(|&e| model.element(e).id.parse::<i64>().unwrap_or(0));
        map.insert(
            "elements".into(),
            Value::Array(
                elements
                    .iter()
                    .map(|&e| json!({"id": model.element(e).id, "x": 0, "y": 0}))
                    .collect(),
            ),
        );
        map.insert(
            "relationships".into(),
            Value::Array(
                kept.iter()
                    .map(|r| {
                        let mut m = Map::new();
                        m.insert("id".into(), json!(model.relationship(r.relationship).id));
                        if let Some(d) = r.description.as_deref().filter(|d| !d.is_empty()) {
                            m.insert("description".into(), json!(d));
                        }
                        if let Some(o) = &r.order {
                            m.insert("order".into(), json!(o));
                        }
                        if dynamic {
                            m.insert("response".into(), json!(r.response));
                        }
                        if let Some(u) = r.url.as_deref().filter(|u| !u.is_empty()) {
                            m.insert("url".into(), json!(u));
                        }
                        if !r.properties.is_empty() {
                            m.insert("properties".into(), properties_json(&r.properties));
                        }
                        Value::Object(m)
                    })
                    .collect(),
            ),
        );
        if !self.animations.is_empty() {
            map.insert(
                "animations".into(),
                Value::Array(
                    self.animations
                        .iter()
                        .enumerate()
                        .map(|(i, step)| {
                            let mut m = Map::new();
                            m.insert("order".into(), json!(i + 1));
                            m.insert(
                                "elements".into(),
                                json!(
                                    step.elements
                                        .iter()
                                        .map(|&e| model.element(e).id.clone())
                                        .collect::<Vec<_>>()
                                ),
                            );
                            if !step.relationships.is_empty() {
                                m.insert(
                                    "relationships".into(),
                                    json!(
                                        step.relationships
                                            .iter()
                                            .map(|&r| model.relationship(r).id.clone())
                                            .collect::<Vec<_>>()
                                    ),
                                );
                            }
                            Value::Object(m)
                        })
                        .collect(),
                ),
            );
        }
        Value::Object(map)
    }
}

/// `text` as a JavaScript `Number` reads it, when it's a number: blank is 0.
fn js_number(text: &str) -> Option<f64> {
    let t = text.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    t.parse::<f64>().ok().filter(|n| n.is_finite())
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilteredViewBuilder {
    pub key: String,
    pub order: i64,
    pub title: String,
    pub description: String,
    pub properties: Vec<(String, String)>,
    pub base_name: String,
    pub base_view_key: String,
    pub mode: &'static str,
    pub tags: Vec<String>,
}

impl FilteredViewBuilder {
    pub fn to_json(&self) -> Value {
        let mut map = view_json(
            &self.key,
            false,
            &format!("Filtered: {}", self.base_name),
            self.order,
            &self.title,
            &self.description,
            &self.properties,
        );
        map.insert("baseViewKey".into(), json!(self.base_view_key));
        map.insert("mode".into(), json!(self.mode));
        let mut tags = self.tags.clone();
        tags.sort();
        map.insert("tags".into(), json!(tags));
        Value::Object(map)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImageViewBuilder {
    pub key: String,
    pub generated_key: bool,
    pub order: i64,
    pub title: String,
    pub description: String,
    pub properties: Vec<(String, String)>,
    pub element: Option<ElementRef>,
    pub content: Option<String>,
    pub content_light: Option<String>,
    pub content_dark: Option<String>,
    pub content_type: Option<String>,
}

impl ImageViewBuilder {
    pub fn to_json(&self, model: &Model) -> Value {
        let mut map = view_json(
            &self.key,
            self.generated_key,
            &self.title,
            self.order,
            &self.title,
            &self.description,
            &self.properties,
        );
        if let Some(e) = self.element {
            map.insert("elementId".into(), json!(model.element(e).id));
        }
        for (key, value) in [
            ("content", &self.content),
            ("contentLight", &self.content_light),
            ("contentDark", &self.content_dark),
            ("contentType", &self.content_type),
        ] {
            if let Some(v) = value.as_deref().filter(|v| !v.is_empty()) {
                map.insert(key.into(), json!(v));
            }
        }
        Value::Object(map)
    }
}

pub fn properties_json(properties: &[(String, String)]) -> Value {
    Value::Object(
        properties
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect(),
    )
}

fn view_json(
    key: &str,
    generated_key: bool,
    name: &str,
    order: i64,
    title: &str,
    description: &str,
    properties: &[(String, String)],
) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("key".into(), json!(key));
    if generated_key {
        map.insert("generatedKey".into(), json!(true));
    }
    if !name.is_empty() {
        map.insert("name".into(), json!(name));
    }
    map.insert("order".into(), json!(order));
    if !title.is_empty() {
        map.insert("title".into(), json!(title));
    }
    if !description.is_empty() {
        map.insert("description".into(), json!(description));
    }
    if !properties.is_empty() {
        map.insert("properties".into(), properties_json(properties));
    }
    map
}

/// A dynamic view's step numbers: 1, 2, 3, and the same again for steps in parallel.
#[derive(Debug, Clone, Default, PartialEq)]
struct SequenceNumber {
    /// The counters, the innermost last: each parallel sequence starts one.
    counters: Vec<Counter>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Counter {
    sequence: i64,
    incremented: bool,
}

impl SequenceNumber {
    fn top(&mut self) -> &mut Counter {
        if self.counters.is_empty() {
            self.counters.push(Counter::default());
        }
        self.counters.last_mut().expect("a counter")
    }

    fn next(&mut self) -> String {
        let counter = self.top();
        counter.sequence += 1;
        counter.incremented = true;
        counter.sequence.to_string()
    }

    fn start_parallel(&mut self) {
        let sequence = self.top().sequence;
        self.counters.push(Counter {
            sequence,
            incremented: false,
        });
    }

    fn end_parallel(&mut self, continue_numbering: bool) {
        if self.counters.len() < 2 {
            return;
        }
        let inner = self.counters.pop().expect("a parallel counter");
        if continue_numbering {
            let parent = self.top();
            parent.sequence = inner.sequence;
            if !inner.incremented {
                parent.sequence += 1;
                parent.incremented = true;
            }
        }
    }
}
