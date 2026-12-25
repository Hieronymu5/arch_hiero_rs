//! Every diagram type Arch Hiero knows, behind one object-safe interface that doesn't need a
//! UI: new content, validation, layout, scenes and exports, and the edits agents make. The app
//! and the MCP server both use it, so a new diagram type is added in one place.

pub mod archimate_xml;
pub mod c4_model;
pub mod c4_model_edit;
pub mod edit;
pub mod import_files;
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
    const PROPS_DOC: &'static str;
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
        hiero_conceptual::scene::to_drawio(eng, title, Some(heading), stamp.cloned())
    }
    fn add_legend(eng: &Engine<Self>, scene: &mut Scene, stamp: Stamp) {
        hiero_conceptual::scene::legend_beside(eng, stamp).add_to(scene);
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_conceptual::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "Element props: actor {agent: bool (a bot), group: bool (a team or a group, such as a sales team or a swarm of agents: three people, or bots, one in front of two, in the same 120 × 80 area, so its arrows attach as one actor's do)}; domain {namePosition: \"bottom\" (its name centred along its bottom, under the applications it holds; omit for the top)} and a description (≤ 500), wrapped under its name to at most three lines, in a smaller font (down to 8 px) when it needs more, never cut short, its name band growing to fit it and moving the applications it holds down; application {cloudHosted: bool} and a description (≤ 500), its header 60 tall with a description and 40 without; component {componentType: \"database\" | \"storage\" (drawn as that figure, which holds nothing; a component holds another component only as a database or storage, such as the database a service keeps its data in)} and a description (≤ 500), drawn under its name in a smaller regular font, its header 60 tall with a description and 40 without, a box growing taller to fit it (a database's or storage's isn't shown, but kept); process, job, and entity: a description (≤ 500), drawn under the name, the box growing taller to fit it (and kept at least 60 tall while it has one); every description is drawn at 0.85 times its element's name size (14 px under the usual 16, never under 8); domains, applications, components, processes, jobs, and entities also take {fontSize: a whole number of pixels from 8 to 48 (omit for 20 on a domain, 16 on the others; a domain's, application's, or component's header grows to fit its name; a component drawn as a database or storage keeps its name's usual size)}; processes, jobs, and entities can be resized (at least 120 × 40); file has none (a page in the data color, held like an entity). An entity also takes {attributes: [{name (≤ 80), type? (≤ 80, any text, such as \"string\", \"uuid\", or \"DiagramTag[]\"), required?: true (omit when optional)}], in order; [] or omit for none}; while the diagram's showEntityAttributes is on (update_diagram_details), each entity with attributes draws them under its name and a line, one to a row, as \"name: type\" when required (its name bold) and \"name?: type\" when not (lighter), growing as wide as its widest row (to 400) and tall enough for them all, without changing its stored size. Entities connect only to other entities, in relationships; files take arrows but don't start them. Actors take arrows from other actors, applications, components, jobs, and processes, such as a system that sends someone a report. Actors, applications, components, jobs, and processes can point to a domain, such as a system that acts on a whole domain, but not to the domain they're in. Arrow props: {label (≤ 100), mode: \"manual\" (dashed) | \"automated\" (solid; an arrow from an actor that's a person, not an agent, starts manual, and any other starts automated), bidirectional: bool, payload: \"email\" | \"file\" (what it carries, shown as an icon beside its start, opposite its text: an envelope or a page; \"none\" or omit for none), connector (≤ 20, e.g. \"API\"; on an actor's arrow to a process in an application or component, it's drawn where the arrow crosses into that application or component, and the arrow runs on to the process), transformation (≤ 40), manualOffset: number (pins it straight there; arrows run straight where their sides overlap anyway; ignored on an arrow to or from an actor, which always meets the actor in the middle of its side, and on one with routing, vertices, or an anchor)}. A relationship between two entities takes {entityRelation: \"one-to-many\" (a solid dot at its target) | \"many-to-many\" (a solid dot at each end); \"one-to-one\" or omit for a plain line with no head} and its label, routing, vertices, sourceAnchor, targetAnchor, manualOffset, and labelPosition, but no mode, bidirectional, payload, connector, or transformation, which aren't drawn on it; only a relationship between two entities can have an entityRelation. Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)}. Arrows also take {labelPosition: a whole number from 0 to 100 (how far along the line its label is, from its start to its end; omit for beside the start), transformationPosition: 0 to 100 (where its transformation box is along the line; omit, or 50, for the middle)}. Any element can have perspectives: [{name (≤ 100, each once), value? (≤ 200), color? (\"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\"; omit for the accent), dashed?: true (a dashed badge border), description? (≤ 1000), url? (http or https)}], views of it from one angle, such as {name: \"Security\", value: \"High\"}; while viewing, choosing one badges each element with its value and fades the elements (but domains and sections) without it.";
}

impl Drawn for Physical {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_physical::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_physical::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "Element props: server {serverType: \"virtual-machine\" | \"container\" (omit for physical), instanceCount: 1-9999, or text for a minimum \"50+\" or a range \"50-100\"}; database {databaseType: \"postgresql\" | \"mysql\" | \"oracle\" | \"mongodb\" | \"mssql\" | \"cassandra\", instanceCount (the node count, as for a server)}; zone {firewall: true (omit for none): each arrow from outside the zone shows a firewall where it crosses the zone's edge; and, outside a network, zoneColor: \"red\" | \"yellow\" | \"green\" (omit for blue)}. Zones go in networks and fill them; users, servers, databases, load balancers, gateways, and storage go in zones; firewalls stand on their own. Arrow props: {protocol (required, ≤ 20), port (required, ≤ 20)}; a new arrow starts with the target's usual protocol and port. Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)}. Arrows also take {labelPosition: a whole number from 0 to 100 (how far along the line its protocol and port are, from its start to its end; omit, or 50, for the middle, moved off any firewall in the way)}. Any element can have perspectives: [{name (≤ 100, each once), value? (≤ 200), color? (\"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\"; omit for the accent), dashed?: true (a dashed badge border), description? (≤ 1000), url? (http or https)}], views of it from one angle, such as {name: \"Security\", value: \"High\"}; while viewing, choosing one badges each element with its value and fades the elements (but networks and zones) without it.";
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
    const PROPS_DOC: &'static str = "No arrows. Layer props: {characteristics: [string]} (joined ≤ 200). Component props: {protocols: [string] (≤ 5, joined ≤ 100), techStack: [id from propValues.techStack], dependency: \"internal\" | \"external\" (omit for a core component), instanceCount: 1-9999, or text for a minimum \"50+\" or a range \"50-100\"} and a description with one bullet per line (≤ 2000, ≤ 20 lines). Layers stack top to bottom and components sit side by side in them in order; positions only set the order.";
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
        hiero_c4::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_c4::scene::scene(eng)
    }
    fn sub_diagram(
        element: &hiero_core::engine::El<Self>,
    ) -> Option<(&'static str, hiero_core::engine::El<Self>)> {
        hiero_c4::rules::sub_diagram(element)
    }
    const PROPS_DOC: &'static str = "A C4 diagram's subtype (\"context\", \"container\", \"component\", \"landscape\", \"deployment\", or \"dynamic\"; omit for context) names its level. Kinds: person, system, container, component, element (a kind of its own, such as a policy), boundary, and infrastructure-node (on deployment diagrams: a load balancer, a firewall). Element props: every element {color: \"green\" | \"orange\" | \"red\"; omit for blue. By C4's custom, blue is the software system in scope and what's in it, orange another of the organisation's own systems, and red a system outside it. a boundary's line is drawn in it} and a description (≤ 500). person, system, and element {typeName (≤ 40), shown in square brackets in place of [Person], [Software System], or [Element], e.g. \"Customer\"; omit for the usual type}. container {containerType: \"web-application\" (a browser window) | \"static-content\" (a folder) | \"backend\" (a box with a prompt) | \"service\" (a hexagon, 200 × 160: a microservice) | \"queue\" | \"topic\" (a cylinder on its side, 240 × 120: model each queue or topic as its own container, which publishers and subscribers point to) | \"store\" (a bucket) | \"database\" (a cylinder); omit for a plain box; technology (≤ 60), shown as [Container: technology]}. component and infrastructure-node {technology (≤ 60)}: a component is a box with two tabs on its left. boundary {boundaryType: \"container\" | \"group\" (no type shown, a dashed line) | \"deployment-node\" (with technology and instanceCount: 1-9999, \"50+\", or \"2-6\"); omit for a software system}: a line round what it holds, with its name, type, and description in its bottom-left corner; it holds any element, other boundaries too, and takes no relationships. Any element but a boundary can take its own shape {c4Shape: \"box\" | \"square\" | \"person\" | \"browser\" | \"folder\" | \"terminal\" | \"bucket\" | \"cylinder\" | \"pipe\" | \"hexagon\" | \"component\" | \"ellipse\" | \"circle\" | \"diamond\" | \"robot\" | \"window\" | \"shell\" | \"mobile-portrait\" | \"mobile-landscape\"}, and any element its own look {fillColor, strokeColor, fontColor: lower-case #rrggbb, borderStyle: \"dashed\" | \"dotted\", opacity: 0-99, icon: a PNG, JPEG, GIF, WebP, or SVG image as a Base64 data URI (≤ 60000 characters)}. Elements and relationships can carry Structurizr details {modelId (≤ 200), labels: [Structurizr tags, no commas], url (http or https), properties: {name: value}, perspectives: [{name, description?, value?, url?}]}. People are drawn as a box holding their name, type, and description (two lines of it), with their head and shoulders in a white circle centred on its top edge, half above it; a person, like a system, container, or component, is 240 × 160. Arrows are relationships, drawn dashed with their text on the middle: {description (≤ 150), e.g. \"Makes API requests to\", technology (≤ 60), e.g. \"JSON/HTTPS\", shown in square brackets, kind: \"async\" (drawn dotted) or, on a dynamic diagram, \"return\" (an answer to an earlier step), and on a dynamic diagram only order, such as \"2\" or \"2.1\" (a new step is numbered after the last; the same two elements can be joined more than once)}. Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)}. Arrows also take {labelPosition: a whole number from 0 to 100 (how far along the line its description and technology are, from its start to its end; omit, or 50, for the middle)}. A deployment diagram's palette offers systems, containers, elements, groups, deployment nodes, and infrastructure nodes. update_diagram_details takes compact (no descriptions, larger text) and structurizr_view.";
}

impl Drawn for Flowchart {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_flowchart::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_flowchart::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "A flowchart maps out a process. A new one starts with a start and an end. Elements have a name, drawn inside their shape: start and end (pills; nothing leads into a start or out of an end), process (box), decision (diamond; its name is a question, and each arrow out is labelled), input-output (parallelogram), subprocess (box with doubled sides; it can open another flowchart), document (wavy bottom), data-store (cylinder), manual (trapezoid), delay (D shape), connector (40 × 40 circle; its name is at most 3 characters, such as \"A\", and matches its other end), note (folded corner; linked to at most one element). For swimlanes, add a pool (a frame named after the process; it starts with two lanes, \"Lane 1\" and \"Lane 2\") and name its lanes after who does the steps; put each step in its lane with parent_id. A lane added with parent_id of a pool goes after its last lane; lanes fill their pool and stack in order, so positions only set their order. Pool props: {orientation: \"vertical\" (lanes are columns and the flow goes down; omit for rows, the flow going right)}; changing it turns the lanes and keeps each step's place along the flow. Pool and lane props: {nameAlign: \"center\" | \"right\" (how the title is aligned across its top; omit, or \"left\", for left)}. Step props: {color: \"blue\" | \"green\" | \"red\" | \"yellow\" | \"orange\" | \"purple\" | \"teal\" | \"cream\" | \"grey\" | \"white\" (omit for the kind's own: green for a start, red for an end, yellow for a decision, purple for input-output, teal for a document or data store, white for a connector, cream for a note, and blue for the others)}; a flowchart can mix steps in lanes with steps outside any pool. Pools and lanes take no arrows. Arrow props: {label (≤ 40), such as \"Yes\" or \"No\"}; a decision's first two arrows out start as Yes and No, and a decision's arrows meet its diamond at its points. Arrows also take {routing: \"elbow\" (bends at right angles, with rounded corners) | \"curved\" (a smooth curve); omit, or \"straight\", for a straight line, vertices: [{x, y}] (corners the line passes through, in canvas pixels, in order from its start, as Structurizr's vertices: an elbowed line turns at right angles at them, a curved one passes smoothly through them; with corners, each end meets the side of its element facing the nearest corner; [] or null for none), sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)}. Arrows to or from a data store or document are drawn dashed (data), and a note's dotted with no head.";
}

impl Drawn for Sequence {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_sequence::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_sequence::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "A sequence diagram shows the messages its participants send each other over time. A new one starts with an actor \"User\" and an application \"Application\". Participants (actor: a person, or a bot with {agent: true}; application: a box; component: a box, or {componentType: \"database\" | \"storage\"}) stand in a row along the top, each with a dashed lifeline under it; their x only sets their order in the row, left to right (move_element to reorder them; y is ignored), and they're spaced to fit the text of the messages between them. Every participant has {color: \"green\" | \"red\" | \"yellow\" (omit for blue)}, which its lifeline and activations take too. Applications and components have a name, drawn in bold, and an optional description (≤ 500, keeping line breaks) under it in a smaller regular font, on up to three lines; a box grows taller to fit them, in 20 px steps. A component drawn as a database or storage shows only its name, and actors have no description. Messages are arrows from one participant to another, or to itself, and any number can join the same two; their order is time, top to bottom: add_connection puts a message last, and move_connection {id, index} moves it (index 0 is the first). Message props: {kind: \"async\" (an open head: not waited on) | \"return\" (dashed, open head: the answer to a call, sent back to its caller); omit for a call (a solid head), label (≤ 100, with line breaks, each line above the last): the call, such as \"getOrder(id)\", or what a return gives back, such as \"Order\"}. A message added straight back after a call starts as a return. A call opens an activation (a bar on the receiver's lifeline) that the receiver's next return closes; one never answered lasts until the receiver's last message. Notes are connections too, in the same order as the messages: {kind: \"note\", notePlacement: \"left\" | \"right\" (beside its participant: give the same participant as source and target); omit for over, label (≤ 500, with line breaks): the note's text}, drawn as a yellow folded box. A note over one participant has it as source and target; over several, its source and target are the first and last it reaches across, such as add_connection {sourceId: User, targetId: Billing, props: {kind: \"note\", label: \"Pays\"}}. Notes open no activation.";
}

impl Drawn for HighLevel {
    fn drawio(eng: &Engine<Self>, title: &str, heading: &Heading, _: Option<&Stamp>) -> String {
        hiero_high_level::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_high_level::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "A Conceptual - High Level diagram shows a landscape at a glance: blocks (boxes, 160 × 80: an application, a concept, a chapter, or anything else; the kind was called \"application\" before, which is still accepted) and actors (people, such as stakeholders or a team: three person figures, one in front of two, 160 × 120) in groups, and wide arrows between them where they're needed. A group holds blocks, actors, and other groups, set with parent_id, and grows to hold them; it can also be empty, as a boundary for something shown without its parts. Names are bold. A group's name sits at its top, or in its middle while it's empty; a block's is in its middle, and actors' under their figures; any element's optional description (at most 500 characters, keeping line breaks) is under the name in a smaller regular font; in a group's header it wraps to at most three lines, in a smaller font (down to 8 px) when it needs more, never cut short, and the header grows to fit it, moving what the group holds down; in an empty group it shrinks (down to 8 px) to fit under the name instead of being cut. Element props, for every kind: {color: \"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\" (omit for the kind's usual one: blue for a block or actors, grey for a group), fontSize: a whole number of pixels from 8 to 48 (omit for 14 on a block or actors, 16 on a group; a group's header grows to fit its name), dashed: true (omit for a solid border; not for actors, which have none)}. Arrows join any two elements except a group and anything inside it, and are drawn as wide grey block arrows between their facing sides. Arrow props: {twoWay: true (a head at each end; omit for one, at the target)}. Any element can have perspectives: [{name (≤ 100, each once), value? (≤ 200), color? (\"blue\" | \"green\" | \"red\" | \"yellow\" | \"grey\"; omit for the accent), dashed?: true (a dashed badge border), description? (≤ 1000), url? (http or https)}], views of it from one angle, such as {name: \"Security\", value: \"High\"}; while viewing, choosing one badges each element with its value and fades the blocks and actors without it.";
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
        T::check_file_diagram(&fields, &elements)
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
        hiero_archimate::scene::to_drawio(eng, title, Some(heading))
    }
    fn scene(eng: &Engine<Self>) -> Scene {
        hiero_archimate::scene::scene(eng)
    }
    const PROPS_DOC: &'static str = "An ArchiMate 4 diagram shows an enterprise architecture in ArchiMate 4's notation. Elements (160 × 80; a grouping 280 × 180, a junction 20 × 20) are coloured by their domain and drawn in their aspect's outline (square for structure, rounded for behaviour, cut corners for motivation), with their type's symbol in the top-right corner. Kinds, by domain: common: role, collaboration, path, process, function, service, event, grouping (a dashed frame), location, junction; business: business-actor, business-interface, business-object, product; application: application-component, application-interface, data-object; technology: node, technology-interface, device, system-software, equipment, facility, communication-network, distribution-network, artifact, material; implementation & migration: work-package, deliverable, plateau; motivation: stakeholder, driver, assessment, goal, outcome, principle, requirement, meaning, value; strategy: resource, capability, value-stream, course-of-action. Nest an element inside another with parent_id to show it's part of it, such as system-software in a node: the outer one grows to hold it, lightens, and its name moves to its top. A grouping, a location, or a plateau holds any element but a grouping; any other element holds any but a grouping or a junction; a junction holds nothing and shows no name. Junction props: {junctionType: \"or\" (an open dot; omit for And, a filled one)}. Element props: {notation: \"symbol\" (omit for a box)}: draws the element as its kind's ArchiMate symbol in place of a box with a corner symbol, for role, collaboration, process, function, service, event, grouping (a dashed frame named in a tab), location, business-actor, the three interfaces, business-object, data-object, product, application-component, node, device, system-software, facility, artifact, deliverable, meaning (a cloud), value (an oval), and value-stream; an actor, interface, location, collaboration, or system software symbol is a small figure with its name under it, and is drawn as a box again while it holds other elements. Relationships join any two elements. Arrow props: {relationType: \"composition\" | \"aggregation\" | \"assignment\" | \"realization\" | \"serving\" | \"access\" | \"influence\" | \"triggering\" | \"flow\" | \"specialization\" (omit for association); a new one starts as the one ArchiMate most often means between its kinds, such as serving from a node to an application component, assignment from an active element to behaviour, access from behaviour to a passive element, realization into motivation, and influence between motivation elements, accessType (access only): \"read\" | \"read-write\" | \"none\" (omit for write), influenceStrength (influence only, ≤ 12, such as \"+\" or \"--\", shown before the label), directed: true (association only: a half arrowhead at the target), label (≤ 60), labelPosition (0–100 along the line; omit for the middle), sourceMultiplicity, targetMultiplicity (≤ 12 each, such as \"1\" or \"0..*\", shown beside each end), routing: \"elbow\" | \"curved\" (omit for straight), vertices: [{x, y}] (corners the line passes through, in canvas pixels, from its start), sourceAnchor, targetAnchor: {side: \"top\" | \"right\" | \"bottom\" | \"left\", offset: 0-1 (along the side from its top or left)} (where that end was moved to on its element's border, as dragging it there does; omit, or null, for where it's routed; kept as the line is bent, cleared on that end when it's moved onto another element, and an arrow with one isn't slid along its sides)}. A relationship can start or end on another relationship between two elements: give that relationship's id (or ref) as its source_id or target_id, such as an association from a business object to the flow carrying it; it meets the other's line in a T, and goes when that one does. update_diagram's show_domain_letters: true shows each element's domain letter (M, S, C, B, A, T, I) in its corner. Each kind is drawn as ArchiMate draws it: composition a filled diamond at the source, aggregation an open one, assignment a dot at the source and a filled head, realization dashed with an open triangle, serving an open arrowhead, access dotted with open arrowheads in the data's direction, influence dashed with an open arrowhead, triggering a filled head, flow dashed with a filled head, specialization an open triangle.";
}
static CONCEPTUAL: Entry<Conceptual> = Entry(PhantomData);
static PHYSICAL: Entry<Physical> = Entry(PhantomData);
static DEPLOYED: Entry<DeployedComponent> = Entry(PhantomData);
static C4_TYPE: Entry<C4> = Entry(PhantomData);
static FLOWCHART: Entry<Flowchart> = Entry(PhantomData);
static SEQUENCE: Entry<Sequence> = Entry(PhantomData);
static HIGH_LEVEL: Entry<HighLevel> = Entry(PhantomData);
static ARCHIMATE: Entry<Archimate> = Entry(PhantomData);

/// Every diagram type, in menu order.
pub fn types() -> [&'static dyn TypeOps; 9] {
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
mod tests {
    use super::*;

    #[test]
    fn every_type_has_an_entry() {
        for t in types() {
            assert_eq!(ops(t.id()).id(), t.id());
            // A C4 model's elements are in its workspace, not a palette.
            assert_eq!(t.palette().is_empty(), t.id().keeps_workspace());
        }
        assert_eq!(ops(DiagramTypeId::Physical).new_content().elements.len(), 5);
        assert!(
            ops(DiagramTypeId::Conceptual)
                .new_content()
                .elements
                .is_empty()
        );
        assert_eq!(ops(DiagramTypeId::Conceptual).default_colors().len(), 9);
        for t in DiagramTypeId::ALL {
            assert_eq!(
                new_diagram(t, "New", None).line_weight(),
                LineWeight::Medium
            );
        }
        assert_eq!(ops(DiagramTypeId::Physical).color_fields().len(), 12);
        assert!(
            ops(DiagramTypeId::DeployedComponent)
                .color_fields()
                .is_empty()
        );
    }

    #[test]
    fn seeds_draw_as_svg() {
        if let Ok(diagram) = hiero_core::file::diagram_from_json(&serde_json::json!({
            "id": "d", "name": "T", "type": "conceptual",
            "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
        })) {
            let svg = ops(diagram.meta.diagram_type)
                .to_svg(&diagram, None)
                .unwrap();
            assert!(svg.contains(">Sales</text>"));
        }
    }

    #[test]
    fn exports_draw_with_the_diagrams_line_weight() {
        let diagram = hiero_core::file::diagram_from_json(&serde_json::json!({
            "id": "d", "name": "T", "type": "conceptual", "lineWeight": "thin",
            "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
        }))
        .unwrap();
        let ops = ops(diagram.meta.diagram_type);
        let border = hiero_core::color::border_for("#f5f5f5");
        assert!(ops.to_svg(&diagram, None).unwrap().contains(&format!(
            r##"fill="#f5f5f5" stroke="{border}" stroke-width="1""##
        )));
        assert!(
            ops.to_drawio(&diagram, None)
                .unwrap()
                .contains("strokeWidth=1;")
        );
    }

    #[test]
    fn drawio_exports_add_the_diagrams_elements_open_as_linked_pages() {
        let file = |id: &str, name: &str, opens: Option<&str>| {
            let mut element = serde_json::json!(
                {"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}
            );
            if let Some(opens) = opens {
                element["subDiagramId"] = opens.into();
            }
            hiero_core::file::diagram_from_json(&serde_json::json!({
                "id": id, "name": name, "type": "conceptual", "elements": [element]
            }))
            .unwrap()
        };
        let top = file("d1", "Top", Some("d2"));
        let detail = file("d2", "Detail", Some("d1"));
        let xml = drawio_with_sub_diagrams(&top, None, &[], |id| {
            (id.as_str() == "d2").then(|| (detail.clone(), None))
        })
        .unwrap();
        assert!(xml.contains(r#"<diagram id="archhiero-diagram" name="Top">"#));
        assert!(xml.contains(r#"<diagram id="d2" name="Detail">"#));
        assert!(xml.contains(r#"link="data:page/id,d2""#));
        // The detail links back to the first page, which isn't added again.
        assert!(xml.contains(r#"link="data:page/id,archhiero-diagram""#));
        assert_eq!(xml.matches("<diagram ").count(), 2);
        // A sub diagram that can't be drawn is left out, with no link to it.
        let mut broken = file("d4", "Broken", None);
        broken.content.elements[0].kind = "spaceship".into();
        let top = file("d5", "Top", Some("d4"));
        assert_eq!(
            drawio_with_sub_diagrams(&top, None, &[], |_| Some((broken.clone(), None))).unwrap(),
            ops(DiagramTypeId::Conceptual)
                .to_drawio(&top, None)
                .unwrap()
        );
        // Without sub diagrams, it's the diagram's own file.
        let alone = file("d3", "Alone", Some("missing"));
        assert_eq!(
            drawio_with_sub_diagrams(&alone, None, &[], |_| None).unwrap(),
            ops(DiagramTypeId::Conceptual)
                .to_drawio(&alone, None)
                .unwrap()
        );
        // A sub diagram no element opens any more comes after the linked ones.
        let loose = file("d6", "Loose", None);
        let top = file("d1", "Top", Some("d2"));
        let subs = [DiagramId("d6".into()), DiagramId("d2".into())];
        let stamp = |version: &str| Stamp {
            generated: "4 Nov 2026".into(),
            version: version.into(),
        };
        let xml = drawio_with_sub_diagrams(&top, Some(&stamp("Version 2")), &subs, |id| {
            match id.as_str() {
                "d2" => Some((detail.clone(), Some(stamp("Version 7")))),
                "d6" => Some((loose.clone(), None)),
                _ => None,
            }
        })
        .unwrap();
        let (d2, d6) = (xml.find(r#"name="Detail""#), xml.find(r#"name="Loose""#));
        assert!(d2.unwrap() < d6.unwrap());
        assert_eq!(xml.matches("<diagram ").count(), 3);
        // Each conceptual page given a stamp has its own legend, with its own version.
        assert_eq!(xml.matches(r#"value="Legend""#).count(), 2);
        assert!(xml.contains(r#"value="Version 2""#) && xml.contains(r#"value="Version 7""#));
    }

    #[test]
    fn svg_exports_of_conceptual_diagrams_have_a_legend_given_a_stamp() {
        let diagram = |kind: &str, type_name: &str| {
            hiero_core::file::diagram_from_json(&serde_json::json!({
                "id": "d1", "name": "Sales", "type": type_name,
                "elements": [{"id": "a", "kind": kind, "label": "Sales", "x": 40, "y": 40}]
            }))
            .unwrap()
        };
        let stamp = Stamp {
            generated: "4 Nov 2026".into(),
            version: "Draft after version 2".into(),
        };
        let conceptual = diagram("domain", "conceptual");
        let t = ops(DiagramTypeId::Conceptual);
        let plain = t.to_svg(&conceptual, None).unwrap();
        assert!(!plain.contains(">Legend</text>"));
        let svg = t.to_svg(&conceptual, Some(&stamp)).unwrap();
        for text in [
            "Legend",
            "Automated",
            "Manual",
            "Domain",
            "Application",
            "Component",
            "Interface",
            "Entity",
            "Process",
            "Generated 4 Nov 2026",
            "Draft after version 2",
        ] {
            assert!(svg.contains(&format!(">{text}</text>")), "{text}");
        }
        // Both lines end in an arrowhead; the manual one is dashed as the diagram's are.
        assert_eq!(svg.matches(r#"marker-end="url(#arrowhead)""#).count(), 2);
        assert_eq!(svg.matches(r#"stroke-dasharray="8 4""#).count(), 1);
        // The image grows to hold it, to the right of the drawing, and as tall as it.
        let size = |svg: &str, key: &str| -> f64 {
            let at = svg.find(&format!(r#"{key}=""#)).unwrap() + key.len() + 2;
            svg[at..].split('"').next().unwrap().parse().unwrap()
        };
        assert!(size(&svg, "width") >= size(&plain, "width") + 40.0 + 260.0);
        assert!(size(&svg, "height") > 180.0);
        // Other types have none.
        let physical = diagram("firewall", "physical");
        let svg = ops(DiagramTypeId::Physical)
            .to_svg(&physical, Some(&stamp))
            .unwrap();
        assert!(!svg.contains(">Legend</text>"));
    }

    #[test]
    fn zips_hold_sub_diagrams_under_their_parents() {
        use hiero_core::file::{diagram_to_zip, diagram_with_sub_diagrams_to_zip, read_zip_json};
        let file = |id: &str, name: &str| {
            hiero_core::file::diagram_from_json(&serde_json::json!({
                "id": id, "name": name, "type": "conceptual", "lineWeight": "medium",
                "elements": [{"id": "a", "kind": "domain", "label": "Sales", "x": 40, "y": 40}]
            }))
            .unwrap()
        };
        let sub = |id: &str, name: &str, parent: &str| SubDiagram {
            parent: DiagramId(parent.into()),
            diagram: file(id, name),
        };
        let top = file("d1", "Top");
        let subs = vec![sub("d2", "Detail", "d1"), sub("d3", "Deeper", "d2")];
        let zip = diagram_with_sub_diagrams_to_zip(&top, &subs);
        let read = read_diagram_files(&zip).unwrap();
        assert_eq!(read.diagram, top);
        assert_eq!(read.sub_diagrams, subs);
        // The prototype reads only diagram.json, which is as it was.
        assert_eq!(
            read_zip_json(&zip).unwrap(),
            read_zip_json(&diagram_to_zip(&top)).unwrap()
        );
        // A sub diagram must come after its parent.
        let wrong = vec![sub("d3", "Deeper", "d2"), sub("d2", "Detail", "d1")];
        assert_eq!(
            read_diagram_files(&diagram_with_sub_diagrams_to_zip(&top, &wrong))
                .unwrap_err()
                .0,
            "The sub diagram “Deeper”: It isn’t under the diagram or another of its sub diagrams."
        );
        let twice = vec![sub("d1", "Again", "d1")];
        assert_eq!(
            read_diagram_files(&diagram_with_sub_diagrams_to_zip(&top, &twice))
                .unwrap_err()
                .0,
            "The sub diagram “Again”: The id d1 is used twice."
        );
    }

    #[test]
    fn diagrams_added_for_c4_systems_and_containers_start_with_a_boundary() {
        let element = |json: Value| hiero_core::stored::StoredElement::from_json(&json).unwrap();
        let c4 = ops(DiagramTypeId::C4);
        let system = element(serde_json::json!({
            "id": "s", "kind": "system", "label": "Banking", "x": 0, "y": 0, "parentId": "b"
        }));
        let start = c4.sub_diagram_start(&system).unwrap();
        assert_eq!(start.subtype, "container");
        let [boundary] = start.content.elements.as_slice() else {
            panic!("{start:?}");
        };
        assert_eq!(
            (boundary.kind.as_str(), boundary.label.as_str()),
            ("boundary", "Banking")
        );
        assert!(boundary.props.get("boundaryType").is_none());
        let container = element(serde_json::json!({
            "id": "c", "kind": "container", "label": "API", "x": 0, "y": 0,
            "containerType": "service"
        }));
        let start = c4.sub_diagram_start(&container).unwrap();
        assert_eq!(start.subtype, "component");
        assert_eq!(start.content.elements[0].label, "API");
        assert_eq!(
            start.content.elements[0].props.get("boundaryType"),
            Some(&serde_json::json!("container"))
        );
        // It's valid content for a C4 diagram.
        c4.validate(&start.content).unwrap();
        // People, and other types' elements, start as any new diagram does.
        let person = element(serde_json::json!({
            "id": "p", "kind": "person", "label": "User", "x": 0, "y": 0
        }));
        assert!(c4.sub_diagram_start(&person).is_none());
        let actor = element(serde_json::json!({
            "id": "a", "kind": "actor", "label": "User", "x": 0, "y": 0
        }));
        assert!(
            ops(DiagramTypeId::Conceptual)
                .sub_diagram_start(&actor)
                .is_none()
        );
    }

    #[test]
    fn validation_rejects_unknown_kinds() {
        let content = StoredContent {
            elements: vec![
                hiero_core::stored::StoredElement::from_json(&serde_json::json!({
                    "id": "a", "kind": "spaceship", "label": "X", "x": 0, "y": 0
                }))
                .unwrap(),
            ],
            connections: vec![],
        };
        assert!(ops(DiagramTypeId::Conceptual).validate(&content).is_err());
    }
}
