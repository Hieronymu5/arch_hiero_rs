//! The physical diagram's kinds, element and arrow properties, and colours.

use hiero_core::arrow_path::{ConnectionAnchor, Routing};
use hiero_core::count::InstanceCount;
use hiero_core::figures::PhysicalFigure;
use hiero_core::geometry::{Point, Size};
use hiero_core::icon_packs::IconPack;
use hiero_core::model::{ColorScheme, KindInfo};
pub use hiero_core::name_align::NameAlign;
use hiero_core::palette;
use hiero_core::perspectives::Perspective;
use serde::{Deserialize, Serialize};

use crate::icons::{self, Icon};

/// The physical diagram type.
pub struct Physical;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PhysicalKind {
    User,
    Server,
    Database,
    Firewall,
    LoadBalancer,
    Gateway,
    Storage,
    Network,
    Zone,
    /// An icon of one of the diagram's icon packs, such as Amazon EC2's.
    Icon,
}

impl PhysicalKind {
    /// The kind of element added for `icon`: a zone for an AWS group, such as a VPC.
    pub const fn for_icon(icon: &Icon) -> Self {
        match icon.pack {
            IconPack::AwsGroups => Self::Zone,
            _ => Self::Icon,
        }
    }
}

/// Where a zone's name sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NamePosition {
    Top,
    Bottom,
}

/// The size of a zone's name unless it has its own.
pub const ZONE_FONT_SIZE: u32 = 14;

/// Which database a database is. Unset means a database of no particular kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DatabaseType {
    Postgresql,
    Mysql,
    Oracle,
    Mongodb,
    Mssql,
    Cassandra,
}

/// A database's name, the abbreviation shown on its figure, and its usual port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabaseInfo {
    pub label: &'static str,
    pub abbreviation: &'static str,
    pub port: &'static str,
}

/// A database of no particular kind: shown as "DB", with PostgreSQL's port.
pub const GENERIC_DATABASE: DatabaseInfo = DatabaseInfo {
    label: "Database",
    abbreviation: "DB",
    port: "5432",
};

impl DatabaseType {
    pub const ALL: [Self; 6] = [
        Self::Postgresql,
        Self::Mysql,
        Self::Oracle,
        Self::Mongodb,
        Self::Mssql,
        Self::Cassandra,
    ];

    pub const fn info(self) -> DatabaseInfo {
        let (label, abbreviation, port) = match self {
            Self::Postgresql => ("PostgreSQL", "PSQL", "5432"),
            Self::Mysql => ("MySQL", "MySQL", "3306"),
            Self::Oracle => ("Oracle", "ORCL", "1521"),
            Self::Mongodb => ("MongoDB", "Mongo", "27017"),
            Self::Mssql => ("Microsoft SQL Server", "MSSQL", "1433"),
            Self::Cassandra => ("Cassandra", "Cass", "9042"),
        };
        DatabaseInfo {
            label,
            abbreviation,
            port,
        }
    }
}

/// What a server is other than physical, which sets its figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServerType {
    VirtualMachine,
    Container,
}

impl ServerType {
    pub const ALL: [Self; 2] = [Self::VirtualMachine, Self::Container];

    pub const fn label(self) -> &'static str {
        match self {
            Self::VirtualMachine => "Virtual Machine",
            Self::Container => "Container",
        }
    }

    pub const fn figure(self) -> PhysicalFigure {
        match self {
            Self::VirtualMachine => PhysicalFigure::VirtualMachine,
            Self::Container => PhysicalFigure::ContainerStack,
        }
    }
}

/// The colour of a zone outside a network other than blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZoneColor {
    Red,
    Yellow,
    Green,
}

/// A zone colour's label, fill, and darker border.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneColorInfo {
    pub label: &'static str,
    pub fill: &'static str,
    pub border: &'static str,
}

pub const BLUE_ZONE: ZoneColorInfo = ZoneColorInfo {
    label: "Blue",
    fill: palette::BLUE.fill,
    border: palette::BLUE.border,
};

impl ZoneColor {
    pub const ALL: [Self; 3] = [Self::Red, Self::Yellow, Self::Green];

    pub const fn info(self) -> ZoneColorInfo {
        match self {
            Self::Red => ZoneColorInfo {
                label: "Red",
                fill: palette::RED.fill,
                border: palette::RED.border,
            },
            Self::Yellow => ZoneColorInfo {
                label: "Yellow",
                fill: palette::INTERNAL_DEPENDENCY.fill,
                border: "#806614",
            },
            Self::Green => ZoneColorInfo {
                label: "Green",
                fill: palette::GREEN.fill,
                border: palette::GREEN.border,
            },
        }
    }
}

/// What a physical element can have beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalProps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database_type: Option<DatabaseType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_type: Option<ServerType>,
    /// How many run, such as a database's nodes, or a range such as "50-100". Unset means one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_count: Option<InstanceCount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone_color: Option<ZoneColor>,
    /// A zone behind a firewall: each arrow into it from outside shows one on its edge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub firewall: bool,
    /// A zone outside a network drawn as only its border, which can lie over other zones: what's
    /// put inside it isn't in it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub overlay: bool,
    /// The icon an icon element is drawn as, or the one in a network's or zone's top-left
    /// corner, by its id in `icons`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_id: Option<String>,
    /// The size of a zone's name in pixels. Unset means `ZONE_FONT_SIZE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<u32>,
    /// Where a zone's name sits. Unset means at the bottom in a network, or else at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_position: Option<NamePosition>,
    /// How a zone's name is aligned across it. Unset means left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_align: Option<NameAlign>,
    /// Views of it from one angle each, such as "Security", shown while the diagram is
    /// viewed from one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub perspectives: Vec<Perspective>,
}

impl PhysicalProps {
    /// The size of a zone's name.
    pub fn font_size(&self) -> u32 {
        self.font_size.unwrap_or(ZONE_FONT_SIZE)
    }

    /// The icon it has, if any.
    pub fn icon(&self) -> Option<&'static Icon> {
        self.icon_id.as_deref().and_then(icons::icon)
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

/// What travels along an arrow and the port it's sent to, such as HTTPS on 443.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalArrow {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub port: String,
    /// How the arrow's line is shaped. Unset means straight.
    #[serde(default, skip_serializing_if = "Routing::is_straight")]
    pub routing: Routing,
    /// The corners the line passes through, set by hand, in canvas pixels, from its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertices: Vec<Point>,
    /// Where its start was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_anchor: Option<ConnectionAnchor>,
    /// Where its end was moved to on its element's border. Unset means where it's routed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_anchor: Option<ConnectionAnchor>,
    /// How far along the line its protocol and port have been moved, from 0 at its start to 100
    /// at its end. Unset means the middle, moved off any firewall in the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_position: Option<u8>,
}

impl PhysicalArrow {
    /// Such as "HTTPS:443".
    pub fn tag(&self) -> String {
        [self.protocol.as_str(), self.port.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(":")
    }
}

/// The longest protocol and port, and the most instances.
pub const PROTOCOL_MAX: usize = 20;
pub const PORT_MAX: usize = 20;
pub const MAX_INSTANCE_COUNT: u32 = 9999;

/// The protocol and port a new arrow starts with, as most traffic is web traffic.
pub const DEFAULT_PROTOCOL: &str = "HTTPS";
pub const DEFAULT_PORT: &str = "443";
/// The protocol a new arrow to a database starts with.
pub const DATABASE_PROTOCOL: &str = "TCP";

/// The colours a physical diagram is drawn in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhysicalColors {
    pub users: String,
    pub servers: String,
    pub data: String,
    pub appliances: String,
    pub networks: String,
    pub zones: String,
    pub arrows: String,
    pub protocols: String,
    pub lines: String,
    pub labels: String,
    pub network_names: String,
    pub zone_names: String,
}

impl Default for PhysicalColors {
    fn default() -> Self {
        Self {
            users: "#d0e6fb".into(),
            servers: "#c5e0b4".into(),
            data: "#ffe599".into(),
            // The red the other types use, rather than the prototype's pink.
            appliances: palette::RED.fill.into(),
            networks: "#e0e0e0".into(),
            zones: "#f5f5f5".into(),
            arrows: hiero_core::look::ARROWS.into(),
            protocols: "#eeeeee".into(),
            lines: "#333333".into(),
            labels: "#0b3d91".into(),
            network_names: "#0b3d91".into(),
            zone_names: "#0b3d91".into(),
        }
    }
}

impl ColorScheme for PhysicalColors {
    const FIELDS: &'static [(&'static str, &'static str)] = &[
        ("users", "Users"),
        ("servers", "Servers"),
        ("data", "Databases and Storage"),
        ("appliances", "Firewalls, Load Balancers, and Gateways"),
        ("networks", "Networks"),
        ("zones", "Zones"),
        ("arrows", "Arrows"),
        ("protocols", "Protocols"),
        ("lines", "Lines"),
        ("labels", "Labels"),
        ("networkNames", "Network Names"),
        ("zoneNames", "Zone Names"),
    ];
}

/// The size of a new network and of the zones that divide it.
pub const NETWORK_SIZE: Size = Size::new(600.0, 240.0);
pub const ZONE_SIZE: Size = Size::new(600.0, 200.0);
/// The area of every figure: the figure at the top, with room for a two-line name.
pub const FIGURE_AREA: Size = Size::new(120.0, 100.0);
/// The zones a network is divided into when there's no other network to copy.
pub const DEFAULT_NETWORK_ZONES: [&str; 3] = ["Perimeter", "Business", "Restricted"];

use PhysicalKind as K;

/// Kinds of element that arrows join, any of them to any other.
const CONNECTED: &[PhysicalKind] = &[
    K::User,
    K::Server,
    K::Database,
    K::Firewall,
    K::LoadBalancer,
    K::Gateway,
    K::Storage,
    K::Icon,
];

const fn figure_kind(kind: PhysicalKind, label: &'static str) -> KindInfo<PhysicalKind> {
    KindInfo {
        size: Some(FIGURE_AREA),
        connects_to: CONNECTED,
        ..KindInfo::new(kind, label)
    }
}

/// The elements offered in a physical diagram's palette.
pub static PALETTE: [KindInfo<PhysicalKind>; 10] = [
    figure_kind(K::User, "User"),
    figure_kind(K::Server, "Server"),
    figure_kind(K::Database, "Database"),
    figure_kind(K::Storage, "Storage"),
    figure_kind(K::Firewall, "Firewall"),
    figure_kind(K::LoadBalancer, "Load Balancer"),
    figure_kind(K::Gateway, "Gateway"),
    KindInfo {
        can_contain: &[K::Zone],
        padding: Some(0.0),
        size: Some(NETWORK_SIZE),
        ..KindInfo::new(K::Network, "Network")
    },
    KindInfo {
        can_contain: &[
            K::User,
            K::Server,
            K::Database,
            K::LoadBalancer,
            K::Gateway,
            K::Storage,
            K::Icon,
        ],
        header: Some(20.0),
        footer: Some(20.0),
        size: Some(ZONE_SIZE),
        ..KindInfo::new(K::Zone, "Zone")
    },
    // Offered as each of its packs' icons, rather than by itself.
    KindInfo {
        palette_hidden: true,
        ..figure_kind(K::Icon, "Icon")
    },
];

/// Which of the diagram's colours fills an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Users,
    Servers,
    Data,
    Appliances,
    Networks,
    Zones,
    /// White: an icon has colours of its own.
    Plain,
}

impl Fill {
    pub fn of(self, c: &PhysicalColors) -> &str {
        match self {
            Self::Users => &c.users,
            Self::Servers => &c.servers,
            Self::Data => &c.data,
            Self::Appliances => &c.appliances,
            Self::Networks => &c.networks,
            Self::Zones => &c.zones,
            Self::Plain => hiero_core::look::BOX_FILL,
        }
    }
}

impl PhysicalKind {
    pub const fn fill(self) -> Fill {
        match self {
            Self::User => Fill::Users,
            Self::Server => Fill::Servers,
            Self::Database | Self::Storage => Fill::Data,
            Self::Firewall | Self::LoadBalancer | Self::Gateway => Fill::Appliances,
            Self::Network => Fill::Networks,
            Self::Zone => Fill::Zones,
            Self::Icon => Fill::Plain,
        }
    }

    /// The figure a kind is drawn as. Networks and zones are regions.
    pub const fn figure(self) -> Option<PhysicalFigure> {
        Some(match self {
            Self::User => PhysicalFigure::User,
            Self::Server => PhysicalFigure::Server,
            Self::Database => PhysicalFigure::DatabaseCylinder,
            Self::Firewall => PhysicalFigure::Firewall,
            Self::LoadBalancer => PhysicalFigure::LoadBalancer,
            Self::Gateway => PhysicalFigure::Gateway,
            Self::Storage => PhysicalFigure::StorageArray,
            Self::Icon => PhysicalFigure::Icon,
            Self::Network | Self::Zone => return None,
        })
    }

    /// Whether elements of this kind stack top to bottom in their container, as zones divide
    /// a network.
    pub const fn stacks(self) -> bool {
        matches!(self, Self::Zone)
    }

    /// Whether this kind holds stacked elements, as a network holds zones.
    pub const fn holds_stack(self) -> bool {
        matches!(self, Self::Network)
    }

    pub const fn has_zone_color(self) -> bool {
        matches!(self, Self::Zone)
    }

    pub const fn has_firewall(self) -> bool {
        matches!(self, Self::Zone)
    }

    /// Whether, outside a network, it can be an overlay: a border that holds nothing.
    pub const fn has_overlay(self) -> bool {
        matches!(self, Self::Zone)
    }

    /// Whether it can have an icon of a pack.
    pub const fn has_icon(self) -> bool {
        matches!(self, Self::Icon | Self::Network | Self::Zone)
    }

    /// Whether its name's size, and where it sits, can be set.
    pub const fn has_name_format(self) -> bool {
        matches!(self, Self::Zone)
    }

    pub const fn has_database_type(self) -> bool {
        matches!(self, Self::Database)
    }

    pub const fn has_server_type(self) -> bool {
        matches!(self, Self::Server)
    }

    /// What the instance count is called, and what each one is.
    pub const fn instances(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Server | Self::Icon => Some(("Instance count", "instance")),
            Self::Database => Some(("Node count", "node")),
            _ => None,
        }
    }

    /// The protocol and port a new arrow to this kind starts with, apart from databases.
    pub const fn arrow_defaults(self) -> (&'static str, &'static str) {
        match self {
            // File shares over SMB.
            Self::Storage => ("TCP", "445"),
            _ => (DEFAULT_PROTOCOL, DEFAULT_PORT),
        }
    }
}

/// What agents can put in an element's and an arrow's `props`.
pub const PROPS_DOC: &str = concat!(
    "Element props: server {@server@}; database {@database@}; icon {@icon@}; network {@network@}; zone {@zone.firewall@, @zone.iconId@, @zone.fontSize@, @zone.namePosition@, @zone.nameAlign@; and, outside a network, @zone.zoneColor@, @zone.overlay@}. An AWS or Google Cloud service is an icon element, labelled with its name; an AWS group, such as a VPC, a subnet, or a region, is a zone with its icon, and usually an overlay when it's outside a network and goes round other zones; zones added later are drawn over earlier ones. The iconId of a service is its pack and its name in kebab case, such as aws:amazon-ec2, aws-res:amazon-vpc-internet-gateway, aws-grp:region, or gcp:cloud-run; arch-hiero://types/physical/iconId lists them all, and an unknown one is refused with those like it. The diagram's icon packs only set what the app's palette offers. Zones go in networks and fill them; users, servers, databases, load balancers, gateways, storage, and icons go in zones; firewalls stand on their own. ",
    "Arrow props: {@arrow@}; a new arrow starts with the target's usual protocol and port. ",
    hiero_core::arrow_routing_doc!(),
    " ",
    hiero_core::perspectives_doc!(),
    "elements (but networks and zones) without it.",
);
