//! Every diagram type Arch Hiero knows, behind one object-safe interface that doesn't need a
//! UI: new content, validation, layout, scenes and exports, and the edits agents make. The app
//! and the MCP server both use it, so a new diagram type is added in one place.

pub mod archimate_xml;
pub mod c4_model;
pub mod c4_model_edit;
pub mod edit;
pub mod import_files;
pub mod reference;
pub mod structurizr_export;
pub mod structurizr_import;

use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use hiero_archimate::Archimate;
use hiero_c4::C4;
use hiero_conceptual::Conceptual;
use hiero_core::engine::{DiagramType, Engine};
use hiero_core::export::drawio::{Heading, Stamp};
use hiero_core::export::svg::scene_to_svg;
use hiero_core::file::{DiagramFileError, SubDiagram, diagram_from_json, read_zip_files};
use hiero_core::file_check;
use hiero_core::geometry::Rect;
use hiero_core::model::{ColorScheme, DiagramId, DiagramTypeId, ElementId, LineWeight, Resizable};
use hiero_core::scene::Scene;
use hiero_core::stored::{ContentError, StoredContent, StoredDiagram};
use hiero_deployed::DeployedComponent;
use hiero_erd::Erd;
use hiero_flowchart::Flowchart;
use hiero_high_level::HighLevel;
use hiero_physical::Physical;
use hiero_sequence::Sequence;
use serde::Serialize;
use serde_json::{Map, Value};

pub use edit::{EditError, EditOp, EditOutcome};
/// A sequence diagram as js-sequence-diagrams DSL, written and read.
pub use hiero_sequence::dsl as sequence_dsl;

/// A kind of element, as agents and the docs describe it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindDescription {
    pub kind: String,
    pub label: &'static str,
    pub has_description: bool,
    pub can_contain: Vec<String>,
    pub connects_to: Vec<String>,
    pub resizable: &'static str,
}

/// One of the values a prop can take, such as a technology for a deployed component's
/// `techStack`.
#[derive(Debug, Clone, Serialize)]
pub struct PropValue {
    pub id: &'static str,
    pub label: &'static str,
    /// What it's grouped under, such as "Database".
    pub group: &'static str,
}

/// What a diagram added for an element starts as, where the element's type says: its sub type,
/// and what's on it.
#[derive(Debug, Clone, PartialEq)]
pub struct SubDiagramStart {
    pub subtype: &'static str,
    pub content: StoredContent,
}

/// A diagram type, without its UI.
pub trait TypeOps: Send + Sync {
    fn id(&self) -> DiagramTypeId;
    fn label(&self) -> &'static str {
        self.id().label()
    }
    /// The colours a diagram can change, with their labels.
    fn color_fields(&self) -> &'static [(&'static str, &'static str)];
    /// Every colour's default.
    fn default_colors(&self) -> BTreeMap<String, String>;
    /// Only the colours in `colors` that differ from the defaults, and are valid.
    fn normalize_colors(&self, colors: &BTreeMap<String, String>) -> BTreeMap<String, String>;
    /// What a new diagram starts with, such as a physical diagram's zones.
    fn new_content(&self) -> StoredContent;
    /// Checks that content can be opened as this type, and that every element and arrow is valid.
    fn validate(&self, content: &StoredContent) -> Result<(), ContentError>;
    /// Writes each element's kind under its current name, such as a kind once named otherwise
    /// and still read by that name. Leaves a kind it doesn't know as it is.
    fn rename_kinds(&self, content: &mut StoredContent);
    /// Checks a file's diagram object of this type, from its description on, returning the
    /// message for the first rule it breaks (see `hiero_core::file_check`).
    fn check_file_diagram(&self, diagram: &Map<String, Value>) -> Result<(), String>;
    /// The content as the type arranges it, such as zones filling their networks.
    fn arranged(
        &self,
        content: &StoredContent,
        colors: &BTreeMap<String, String>,
    ) -> Result<StoredContent, ContentError>;
    /// Each element's laid-out area, in drawing order.
    fn layout(&self, diagram: &StoredDiagram) -> Result<Vec<(ElementId, Rect)>, ContentError>;
    /// The diagram drawn.
    fn scene(&self, diagram: &StoredDiagram) -> Result<Scene, ContentError>;
    /// The palette, for agents.
    fn palette(&self) -> Vec<KindDescription>;
    /// The Rust name of the type's kind enum, such as `ConceptualKind`; empty for a type with no
    /// elements of its own.
    fn kind_enum(&self) -> &'static str {
        ""
    }
    /// What agents can put in an element's and an arrow's `props`.
    fn props_doc(&self) -> &'static str;
    /// The values that props with a fixed list take, by prop name.
    fn prop_values(&self) -> BTreeMap<&'static str, Vec<PropValue>>;
    /// Applies agent edits, in order, all or nothing.
    fn apply(&self, diagram: &StoredDiagram, ops: &[EditOp]) -> Result<EditOutcome, EditError>;

    /// What a diagram of this type added for `element`, on a diagram of this type, starts as,
    /// such as a C4 container diagram with a boundary round the system it was added for. None
    /// for an element whose diagram starts as any new one does.
    fn sub_diagram_start(
        &self,
        element: &hiero_core::stored::StoredElement,
    ) -> Option<SubDiagramStart>;

    /// The diagram as a draw.io file, with its name and description above it, and, for a type
    /// with a legend, given a `stamp`, a legend beside it saying when the file was made and
    /// which version it shows.
    fn to_drawio(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError>;

    /// Checks the diagram's own fields for its type, such as a C4 diagram's
    /// `structurizrView`, as a file of it would be.
    fn check_fields(&self, diagram: &StoredDiagram) -> Result<(), String>;

    /// Applies updates to this type's declared diagram-level fields (see
    /// `DiagramTypeId::diagram_field_specs`), rejecting fields not owned by this type and
    /// validating the resulting fields with `check_fields`.
    fn apply_fields(
        &self,
        diagram: &mut StoredDiagram,
        updates: &Map<String, Value>,
    ) -> Result<(), String> {
        if updates.is_empty() {
            return Ok(());
        }
        let specs = self.id().diagram_field_specs();
        for (key, value) in updates {
            let Some(spec) = specs.iter().find(|s| s.key == key.as_str()) else {
                return Err(format!(
                    "“{key}” isn’t a field a {} diagram has.",
                    self.label()
                ));
            };
            match spec.kind {
                hiero_core::model::DiagramFieldKind::BoolFlag => match value {
                    Value::Bool(on) => diagram.set_flag(spec.key, *on),
                    Value::Null => diagram.set_flag(spec.key, false),
                    _ => return Err(format!("“{}” must be true or false.", spec.key)),
                },
                hiero_core::model::DiagramFieldKind::Object => {
                    diagram.set_field(spec.key, value.clone());
                }
            }
        }
        self.check_fields(diagram)
    }

    /// The diagram as an SVG document, and, for a type with a legend, given a `stamp`, a
    /// legend beside the drawing, as in its draw.io file.
    fn to_svg(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError>;

    /// The type's own fields a new diagram starts with, such as a C4 model's starter
    /// workspace.
    fn new_fields(&self) -> BTreeMap<String, Value> {
        BTreeMap::new()
    }
}

/// The scene and agent docs a type adds to its rules.
pub trait Drawn: DiagramType {
    fn scene(eng: &Engine<Self>) -> Scene;
    /// Adds the type's legend, stamped with `stamp`, beside the drawing in `scene`, for a type
    /// that has one.
    fn add_legend(_eng: &Engine<Self>, _scene: &mut Scene, _stamp: Stamp) {}
    /// The diagram as a draw.io file. A type with a legend draws one given a `stamp`.
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, stamp: Option<&Stamp>) -> String;
    /// The values that props with a fixed list take, by prop name.
    fn prop_values() -> BTreeMap<&'static str, Vec<PropValue>> {
        BTreeMap::new()
    }
    /// The sub type a diagram added for `element` starts as, and the element it starts with.
    fn sub_diagram(
        _element: &hiero_core::engine::El<Self>,
    ) -> Option<(&'static str, hiero_core::engine::El<Self>)> {
        None
    }
}

impl Drawn for Conceptual {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, stamp: Option<&Stamp>) -> String {
        hiero_conceptual::drawio::to_drawio(eng, title, Some(heading), stamp.cloned())
    }
    fn add_legend(eng: &Engine<Self>, scene: &mut Scene, stamp: Stamp) {
        hiero_conceptual::scene::legend_beside(eng, stamp).add_to(scene);
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_conceptual::scene::scene(eng)
    }
}

impl Drawn for Physical {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_physical::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_physical::scene::scene(eng)
    }
}

impl Drawn for DeployedComponent {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, stamp: Option<&Stamp>) -> String {
        hiero_deployed::drawio::to_drawio(eng, title, Some(heading), stamp.cloned())
    }
    fn add_legend(eng: &Engine<Self>, scene: &mut Scene, stamp: Stamp) {
        hiero_deployed::scene::legend_beside(eng, stamp).add_to(scene);
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_deployed::scene::scene(eng)
    }
    fn prop_values() -> BTreeMap<&'static str, Vec<PropValue>> {
        let tech = hiero_deployed::tech_stack::TECH_STACK
            .iter()
            .map(|t| PropValue {
                id: t.id,
                label: t.label,
                group: t.category.label(),
            })
            .collect();
        BTreeMap::from([("techStack", tech)])
    }
}

impl Drawn for C4 {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_c4::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_c4::scene::scene(eng)
    }
    fn sub_diagram(
        element: &hiero_core::engine::El<Self>,
    ) -> Option<(&'static str, hiero_core::engine::El<Self>)> {
        hiero_c4::rules::sub_diagram(element)
    }
}

impl Drawn for Flowchart {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_flowchart::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_flowchart::scene::scene(eng)
    }
}

impl Drawn for Sequence {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_sequence::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_sequence::scene::scene(eng)
    }
}

impl Drawn for HighLevel {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_high_level::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_high_level::scene::scene(eng)
    }
}

struct Entry<T>(PhantomData<fn() -> T>);

fn kind_name<K: Serialize>(kind: &K) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// An engine for stored content, measuring text with the bundled font.
pub fn engine_for<T: DiagramType>(
    content: &StoredContent,
    colors: &BTreeMap<String, String>,
) -> Result<Engine<T>, ContentError> {
    let (elements, connections) = content.to_typed()?;
    Ok(Engine::new(
        elements,
        connections,
        T::Colors::from_overrides(colors),
    ))
}

/// An engine for a stored diagram, to edit: with its colours and settings.
pub fn diagram_engine<T: DiagramType>(diagram: &StoredDiagram) -> Result<Engine<T>, ContentError> {
    let mut eng = engine_for::<T>(&diagram.content, &diagram.colors)?;
    eng.set_settings(diagram.settings());
    Ok(eng)
}

/// An engine for a stored diagram, to draw: with its colours, settings, and line weight.
fn drawing_engine<T: DiagramType>(diagram: &StoredDiagram) -> Result<Engine<T>, ContentError> {
    let mut eng = diagram_engine::<T>(diagram)?;
    eng.set_line_weight(diagram.line_weight());
    Ok(eng)
}

impl<T: Drawn> TypeOps for Entry<T> {
    fn id(&self) -> DiagramTypeId {
        T::ID
    }

    fn color_fields(&self) -> &'static [(&'static str, &'static str)] {
        T::Colors::FIELDS
    }

    fn default_colors(&self) -> BTreeMap<String, String> {
        let defaults = T::Colors::default();
        T::Colors::FIELDS
            .iter()
            .filter_map(|(k, _)| defaults.get(k).map(|v| ((*k).to_owned(), v)))
            .collect()
    }

    fn normalize_colors(&self, colors: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        T::Colors::from_overrides(colors).overrides()
    }

    fn rename_kinds(&self, content: &mut StoredContent) {
        for element in &mut content.elements {
            let current = serde_json::from_value::<T::Kind>(Value::String(element.kind.clone()))
                .ok()
                .and_then(|kind| serde_json::to_value(kind).ok());
            if let Some(Value::String(name)) = current {
                element.kind = name;
            }
        }
    }

    fn new_content(&self) -> StoredContent {
        let eng = Engine::<T>::new_diagram(T::Colors::default());
        StoredContent::from_typed(eng.elements(), eng.connections())
    }

    fn validate(&self, content: &StoredContent) -> Result<(), ContentError> {
        let (elements, connections) = content.to_typed::<T::Kind, T::Props, T::Arrow>()?;
        for element in &elements {
            T::validate_element(element)
                .map_err(|e| ContentError(format!("“{}”: {e}", element.label)))?;
        }
        for connection in &connections {
            T::validate_arrow(&connection.props).map_err(ContentError)?;
        }
        if !T::ID.has_arrows() && !connections.is_empty() {
            return Err(ContentError(format!(
                "{} diagrams have no arrows.",
                T::ID.label()
            )));
        }
        Ok(())
    }

    fn check_file_diagram(&self, diagram: &Map<String, Value>) -> Result<(), String> {
        file_check::check_diagram::<T>(diagram)
    }

    fn arranged(
        &self,
        content: &StoredContent,
        colors: &BTreeMap<String, String>,
    ) -> Result<StoredContent, ContentError> {
        let mut eng = engine_for::<T>(content, colors)?;
        let elements = eng.elements().to_vec();
        eng.set_elements(elements);
        Ok(StoredContent::from_typed(eng.elements(), eng.connections()))
    }

    fn layout(&self, diagram: &StoredDiagram) -> Result<Vec<(ElementId, Rect)>, ContentError> {
        let eng = diagram_engine::<T>(diagram)?;
        Ok(eng
            .layout()
            .iter()
            .map(|l| (l.el.id.clone(), l.rect))
            .collect())
    }

    fn scene(&self, diagram: &StoredDiagram) -> Result<Scene, ContentError> {
        let eng = drawing_engine::<T>(diagram)?;
        Ok(T::scene(&eng))
    }

    fn check_fields(&self, diagram: &StoredDiagram) -> Result<(), String> {
        let unknown = diagram
            .fields
            .keys()
            .find(|k| !T::ID.diagram_fields().contains(&k.as_str()));
        if let Some(key) = unknown {
            return Err(format!(
                "“{key}” isn’t a field a {} diagram has.",
                T::ID.label()
            ));
        }
        let fields: Map<String, Value> = diagram
            .fields
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let elements: Vec<Value> = diagram
            .content
            .elements
            .iter()
            .map(hiero_core::stored::StoredElement::to_json)
            .collect();
        T::check_file_diagram(&fields, &elements)?;
        file_check::check_diagram_flags(&fields, T::ID)
    }

    fn to_svg(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        let eng = drawing_engine::<T>(diagram)?;
        let mut scene = T::scene(&eng);
        if let Some(stamp) = stamp {
            T::add_legend(&eng, &mut scene, stamp.clone());
        }
        Ok(scene_to_svg(&diagram.meta.name, &scene))
    }

    fn kind_enum(&self) -> &'static str {
        let name = std::any::type_name::<T::Kind>();
        name.rsplit("::").next().unwrap_or(name)
    }

    fn palette(&self) -> Vec<KindDescription> {
        T::kinds()
            .into_iter()
            .map(|k| KindDescription {
                kind: kind_name(&k.kind),
                label: k.label,
                has_description: k.has_description,
                can_contain: k.can_contain.iter().map(kind_name).collect(),
                connects_to: k.connects_to.iter().map(kind_name).collect(),
                resizable: match k.resizable {
                    Resizable::No if !k.can_contain.is_empty() => "both",
                    Resizable::No => "no",
                    Resizable::Both => "both",
                    Resizable::Width => "width",
                },
            })
            .collect()
    }

    fn props_doc(&self) -> &'static str {
        T::PROPS_DOC
    }

    fn prop_values(&self) -> BTreeMap<&'static str, Vec<PropValue>> {
        T::prop_values()
    }

    fn apply(&self, diagram: &StoredDiagram, ops: &[EditOp]) -> Result<EditOutcome, EditError> {
        edit::apply::<T>(diagram, ops)
    }

    fn sub_diagram_start(
        &self,
        element: &hiero_core::stored::StoredElement,
    ) -> Option<SubDiagramStart> {
        let alone = StoredContent {
            elements: vec![hiero_core::stored::StoredElement {
                parent_id: None,
                ..element.clone()
            }],
            connections: Vec::new(),
        };
        let (elements, _) = alone.to_typed::<T::Kind, T::Props, T::Arrow>().ok()?;
        let (subtype, first) = T::sub_diagram(elements.first()?)?;
        Some(SubDiagramStart {
            subtype,
            content: StoredContent::from_typed::<T::Kind, T::Props, T::Arrow>(&[first], &[]),
        })
    }

    fn to_drawio(
        &self,
        diagram: &StoredDiagram,
        stamp: Option<&Stamp>,
    ) -> Result<String, ContentError> {
        let eng = drawing_engine::<T>(diagram)?;
        let heading = Heading {
            name: diagram.meta.name.clone(),
            description: diagram.meta.description.clone(),
        };
        Ok(T::drawio(&eng, &diagram.meta.name, &heading, stamp))
    }
}

impl Drawn for Archimate {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_archimate::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_archimate::scene::scene(eng)
    }
}

impl Drawn for Erd {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_erd::drawio::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_erd::scene::scene(eng)
    }
}

static CONCEPTUAL: Entry<Conceptual> = Entry(PhantomData);
static PHYSICAL: Entry<Physical> = Entry(PhantomData);
static DEPLOYED: Entry<DeployedComponent> = Entry(PhantomData);
static C4_TYPE: Entry<C4> = Entry(PhantomData);
static FLOWCHART: Entry<Flowchart> = Entry(PhantomData);
static SEQUENCE: Entry<Sequence> = Entry(PhantomData);
static HIGH_LEVEL: Entry<HighLevel> = Entry(PhantomData);
static ARCHIMATE: Entry<Archimate> = Entry(PhantomData);
static ERD: Entry<Erd> = Entry(PhantomData);

/// Every diagram type, in menu order.
pub fn types() -> [&'static dyn TypeOps; DiagramTypeId::ALL.len()] {
    DiagramTypeId::ALL.map(ops)
}

/// The operations of a diagram type.
pub fn ops(id: DiagramTypeId) -> &'static dyn TypeOps {
    match id {
        DiagramTypeId::Conceptual => &CONCEPTUAL,
        DiagramTypeId::DeployedComponent => &DEPLOYED,
        DiagramTypeId::Physical => &PHYSICAL,
        DiagramTypeId::C4 => &C4_TYPE,
        DiagramTypeId::Flowchart => &FLOWCHART,
        DiagramTypeId::Sequence => &SEQUENCE,
        DiagramTypeId::HighLevelConceptual => &HIGH_LEVEL,
        DiagramTypeId::C4Model => &c4_model::C4_MODEL,
        DiagramTypeId::Archimate => &ARCHIMATE,
        DiagramTypeId::Erd => &ERD,
    }
}

/// The diagram an element opens, from its stored properties.
pub fn sub_diagram_of(element: &hiero_core::stored::StoredElement) -> Option<DiagramId> {
    element
        .props
        .get("subDiagramId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(DiagramId::from)
}

/// A diagram as a draw.io file, with the diagrams its elements open (and the ones theirs open)
/// as more pages after it, then any of `sub_diagrams` (its sub diagrams, and theirs) no
/// element opens. Each such element links to its diagram's page. `load` gives a diagram by
/// id, with the stamp for its legend; one it can't give, or that can't be drawn, is left out,
/// with no link to it. Only the first diagram's own problems are errors.
pub fn drawio_with_sub_diagrams(
    diagram: &StoredDiagram,
    stamp: Option<&Stamp>,
    sub_diagrams: &[DiagramId],
    load: impl Fn(&DiagramId) -> Option<(StoredDiagram, Option<Stamp>)>,
) -> Result<String, ContentError> {
    use hiero_core::export::drawio::{DrawioPage, FIRST_PAGE_ID, combine_pages};
    let first = ops(diagram.meta.diagram_type).to_drawio(diagram, stamp)?;
    // Every diagram reached, in order, drawn; ones that can't be drawn are dropped.
    let mut pages: Vec<(StoredDiagram, String)> = vec![(diagram.clone(), first)];
    let mut seen: BTreeSet<DiagramId> = BTreeSet::from([diagram.meta.id.clone()]);
    let mut next = 0;
    let mut unlinked = sub_diagrams.iter();
    loop {
        // What the next page links to; once every page's links are followed, the next sub
        // diagram nothing links to, with what it links to after it.
        let targets: Vec<DiagramId> = match pages.get(next) {
            Some((current, _)) => {
                next += 1;
                current
                    .content
                    .elements
                    .iter()
                    .filter_map(sub_diagram_of)
                    .collect()
            }
            None => match unlinked.find(|id| !seen.contains(*id)) {
                Some(id) => vec![id.clone()],
                None => break,
            },
        };
        for target in targets {
            if !seen.insert(target.clone()) {
                continue;
            }
            if let Some((found, stamp)) = load(&target)
                && let Ok(file) = ops(found.meta.diagram_type).to_drawio(&found, stamp.as_ref())
            {
                pages.push((found, file));
            }
        }
    }
    let page_ids: BTreeMap<&DiagramId, String> = pages
        .iter()
        .enumerate()
        .map(|(i, (d, _))| {
            let page = if i == 0 {
                FIRST_PAGE_ID.to_owned()
            } else {
                d.meta.id.to_string()
            };
            (&d.meta.id, page)
        })
        .collect();
    let pages: Vec<DrawioPage> = pages
        .iter()
        .map(|(d, file)| DrawioPage {
            id: page_ids[&d.meta.id].clone(),
            file: file.clone(),
            links: d
                .content
                .elements
                .iter()
                .filter_map(|e| {
                    let page = page_ids.get(&sub_diagram_of(e)?)?;
                    Some((e.id.clone(), page.clone()))
                })
                .collect(),
        })
        .collect();
    if let [only] = pages.as_slice()
        && only.links.is_empty()
    {
        return Ok(only.file.clone());
    }
    Ok(combine_pages(&pages))
}

/// The diagram in a parsed diagram file, if the file follows every rule in
/// `hiero_core::file_check`. Otherwise, the message for the first rule it breaks.
pub fn diagram_from_file(file: &Value) -> Result<StoredDiagram, DiagramFileError> {
    let (diagram, diagram_type) = file_check::check_file(file).map_err(DiagramFileError)?;
    let ops = ops(diagram_type);
    ops.check_file_diagram(diagram).map_err(DiagramFileError)?;
    let mut stored = diagram_from_json(&file["diagram"])?;
    // A file from before a kind was renamed is stored under the new name.
    ops.rename_kinds(&mut stored.content);
    // A line's bend from a prototype build before corners, which the check let through on a
    // type whose arrows bend, isn't kept: its corners hold the line's shape.
    for connection in &mut stored.content.connections {
        connection.props.remove("bend");
    }
    // A file that doesn't say how thick its lines are, such as the prototype's, gets medium
    // ones, as a new diagram does.
    if file["diagram"].get("lineWeight").is_none() {
        stored.set_line_weight(LineWeight::Medium);
    }
    // The file's rules include the type's own, so this only guards against the two drifting
    // apart and letting in a diagram the editor can't open.
    ops.validate(&stored.content)
        .map_err(|e| DiagramFileError(e.0))?;
    Ok(stored)
}

/// The diagram in a `.zip` diagram file, checked as `diagram_from_file` checks it.
pub fn read_diagram_file(bytes: &[u8]) -> Result<StoredDiagram, DiagramFileError> {
    Ok(read_diagram_files(bytes)?.diagram)
}

/// What a `.zip` diagram file holds: its diagram, and the sub diagrams exported with it.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramFile {
    pub diagram: StoredDiagram,
    /// Each after the diagram it's a sub diagram of.
    pub sub_diagrams: Vec<SubDiagram>,
}

/// The diagram in a `.zip` diagram file and its sub diagrams, each checked as
/// `diagram_from_file` checks it. Each sub diagram must be one of the diagram's, or of a sub
/// diagram before it.
pub fn read_diagram_files(bytes: &[u8]) -> Result<DiagramFile, DiagramFileError> {
    let (top, subs) = read_zip_files(bytes)?;
    diagram_files_from(&top, &subs)
}

/// The diagram file `top`, and the files of its sub diagrams, `subs`, each checked as
/// `diagram_from_file` checks it. Each sub diagram must be one of the diagram's, or of a sub
/// diagram before it.
pub fn diagram_files_from(top: &Value, subs: &[Value]) -> Result<DiagramFile, DiagramFileError> {
    let diagram = diagram_from_file(top)?;
    let mut ids: BTreeSet<DiagramId> = BTreeSet::from([diagram.meta.id.clone()]);
    let mut sub_diagrams = Vec::with_capacity(subs.len());
    for file in subs {
        let name = file["diagram"]["name"].as_str().unwrap_or("?");
        let at = |message: &str| DiagramFileError(format!("The sub diagram “{name}”: {message}"));
        let sub = diagram_from_file(file).map_err(|e| at(&e.0))?;
        let parent = file["parentId"]
            .as_str()
            .map(|p| DiagramId(p.to_owned()))
            .filter(|p| ids.contains(p))
            .ok_or_else(|| at("It isn’t under the diagram or another of its sub diagrams."))?;
        if !ids.insert(sub.meta.id.clone()) {
            return Err(at(&format!("The id {} is used twice.", sub.meta.id)));
        }
        sub_diagrams.push(SubDiagram {
            parent,
            diagram: sub,
        });
    }
    Ok(DiagramFile {
        diagram,
        sub_diagrams,
    })
}

/// A new diagram of `diagram_type`, with what it starts with. Its lines are medium; the type's
/// default only stands for diagrams from before line weights could be chosen.
pub fn new_diagram(
    diagram_type: DiagramTypeId,
    name: &str,
    description: Option<String>,
) -> StoredDiagram {
    let mut diagram = StoredDiagram {
        meta: hiero_core::model::DiagramMeta {
            id: hiero_core::model::DiagramId::new_v4(),
            diagram_type,
            name: name.trim().to_owned(),
            description: description
                .map(|d| d.trim().to_owned())
                .filter(|d| !d.is_empty()),
            created_at: String::new(),
            updated_at: String::new(),
        },
        colors: BTreeMap::new(),
        line_weight: None,
        subtype: None,
        tags: Vec::new(),
        scenes: Vec::new(),
        fields: ops(diagram_type).new_fields(),
        content: ops(diagram_type).new_content(),
    };
    diagram.set_line_weight(LineWeight::Medium);
    diagram
}

#[cfg(test)]
mod props_doc_tests;

#[cfg(test)]
mod tests;
