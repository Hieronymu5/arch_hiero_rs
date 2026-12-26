//! The diagram model: ids, elements, connections, element kinds, and colour schemes. Each
//! diagram type supplies its own kind enum `K`, element properties `P`, arrow properties `A`,
//! and colour scheme; this module holds what they share.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::geometry::Size;

mod diagram_type_id;
mod line_weight;
mod noun;

pub use diagram_type_id::{
    COMPACT_FIELD, DOMAIN_LETTERS_FIELD, DiagramFieldKind, DiagramFieldSpec, DiagramTypeId,
    ENTITY_ATTRIBUTES_FIELD, STRUCTURIZR_VIEW_FIELD, Subtype, WORKSPACE_FIELD,
};
pub use line_weight::LineWeight;
pub use noun::Noun;

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// A new random (v4 UUID) id.
            pub fn new_v4() -> Self {
                Self(uuid::Uuid::new_v4().to_string())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self(value.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }
    };
}

id_type!(
    /// A diagram's id. Prototype files use UUIDs, but any non-empty string is accepted.
    DiagramId
);
id_type!(
    /// An element's id, unique within its diagram.
    ElementId
);
id_type!(
    /// An arrow's id, unique within its diagram.
    ConnectionId
);

/// What an arrow carries, shown as an icon beside its start: an e-mail (an envelope) or a file
/// (a page). `None`, the default, shows nothing and is left out when stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArrowPayload {
    #[default]
    None,
    Email,
    File,
}

impl ArrowPayload {
    /// Every payload, in the order offered.
    pub const ALL: [Self; 3] = [Self::None, Self::Email, Self::File];

    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Email => "E-mail",
            Self::File => "File",
        }
    }

    /// Such as "an e-mail", as read out.
    pub const fn spoken(self) -> &'static str {
        match self {
            Self::None => "nothing shown",
            Self::Email => "an e-mail",
            Self::File => "a file",
        }
    }
}

/// Serialises whole-number coordinates without a decimal point, as the prototype's JSON has
/// them, so files and agents see `40` rather than `40.0`.
pub mod num {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
        if value.fract() == 0.0 && value.abs() < 9e15 {
            s.serialize_i64(*value as i64)
        } else {
            s.serialize_f64(*value)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        f64::deserialize(d)
    }

    pub mod opt {
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(value: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
            match value {
                Some(v) => super::serialize(v, s),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
            Option::<f64>::deserialize(d)
        }
    }
}

/// An element placed on a diagram. Positions are canvas pixels from the top-left corner.
/// `K` is the diagram type's kinds and `P` its per-element properties, flattened into the
/// same JSON object as the common fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Element<K, P> {
    pub id: ElementId,
    pub kind: K,
    /// The element's name, shown in bold. Starts as the kind's label.
    pub label: String,
    /// Shown under the name for kinds with a description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Id of the container element this element sits in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<ElementId>,
    /// The diagram this element opens: a more detailed diagram of what it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_diagram_id: Option<DiagramId>,
    /// The ids of the diagram's tags the element is in, each once, in the order of the
    /// diagram's tags. It shows while any of them does; one in no tag always shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub props: P,
    /// Size set by resizing. Unset means the kind's natural size.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub height: Option<f64>,
    #[serde(with = "num")]
    pub x: f64,
    #[serde(with = "num")]
    pub y: f64,
}

impl<K, P> Element<K, P> {
    /// The element with `parent_id` set, or cleared.
    pub fn with_parent(mut self, parent_id: Option<ElementId>) -> Self {
        self.parent_id = parent_id;
        self
    }
}

/// An arrow drawn from one element to another, with the diagram type's arrow properties `A`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection<A> {
    pub id: ConnectionId,
    pub source_id: ElementId,
    pub target_id: ElementId,
    /// The ids of the diagram's tags the arrow is in, each once, in the order of the diagram's
    /// tags, where tags hold arrows rather than elements, as a sequence diagram's messages: see
    /// [`DiagramTypeId::tags_hold_arrows`]. It shows while any of them does; one in no tag
    /// always shows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(flatten)]
    pub props: A,
}

/// How a container is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerLook {
    /// A filled region with its name as a header, such as a domain.
    Region,
    /// Looks like any other box until it holds elements, when its text moves to the top.
    Boxed,
}

/// Whether elements of a kind can be resized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resizable {
    No,
    Both,
    /// Across only, from handles on the left and right ends, such as a section.
    Width,
    /// Across only too, but from handles on the corners, such as a table, which leaves its sides
    /// free for the handle that draws an arrow.
    WidthFromCorners,
}

impl Resizable {
    /// Whether only the width can change.
    pub fn is_across_only(self) -> bool {
        matches!(self, Self::Width | Self::WidthFromCorners)
    }

    /// Whether the handles sit on the middle of the left and right ends, not on two corners.
    pub fn has_side_handles(self) -> bool {
        self == Self::Width
    }
}

/// A kind of element that can be placed on a diagram: what every diagram type's editor
/// understands. Each type keeps its own extra settings in its own tables.
#[derive(Debug, Clone, Copy)]
pub struct KindInfo<K: 'static> {
    pub kind: K,
    pub label: &'static str,
    /// Whether elements of this kind show a description under their name.
    pub has_description: bool,
    /// Size in pixels. Unset means `DEFAULT_ELEMENT_SIZE`.
    pub size: Option<Size>,
    /// Kinds of element this kind can hold. Containers grow to fit what they hold.
    pub can_contain: &'static [K],
    pub container_look: ContainerLook,
    /// Height of a container's header. Unset means `CONTAINER_HEADER`.
    pub header: Option<f64>,
    /// Space a container keeps below what it holds, on top of its padding.
    pub footer: Option<f64>,
    /// Gap a container keeps around what it holds. Unset means `CONTAINER_PADDING`.
    pub padding: Option<f64>,
    /// Whether it can be resized. Containers always can.
    pub resizable: Resizable,
    /// The smallest a resizable element of this kind can be made, such as one that starts
    /// shorter than other elements. Unset means `MIN_ELEMENT_SIZE`, or `MIN_CONTAINER_SIZE` for
    /// a region.
    pub min_size: Option<Size>,
    /// Drawing order for elements not in a container: lower layers behind higher ones.
    pub layer: i32,
    /// Kinds of element this kind can draw arrows to.
    pub connects_to: &'static [K],
    /// A heading the palette shows above this entry, starting a group of entries, such as a
    /// C4 diagram's "Containers".
    pub palette_heading: Option<&'static str>,
    /// The entry's text in the palette, and the name of an element added from it, when it
    /// differs from the kind's label, such as a C4 boundary's "System" under "Boundaries".
    pub palette_label: Option<&'static str>,
    /// Left out of the palette, such as a C4 deployment node, which only a deployment diagram
    /// offers: elements of its kind are still drawn and edited as any other's. Such entries go
    /// after the others, so theirs keep their shortcuts.
    pub palette_hidden: bool,
}

impl<K: Copy> KindInfo<K> {
    /// A kind with the usual settings: a plain, unresizable box of the default size.
    pub const fn new(kind: K, label: &'static str) -> Self {
        Self {
            kind,
            label,
            has_description: false,
            size: None,
            can_contain: &[],
            container_look: ContainerLook::Region,
            header: None,
            footer: None,
            padding: None,
            resizable: Resizable::No,
            min_size: None,
            layer: 0,
            connects_to: &[],
            palette_heading: None,
            palette_label: None,
            palette_hidden: false,
        }
    }

    /// The entry's text in the palette.
    pub fn entry_label(&self) -> &'static str {
        self.palette_label.unwrap_or(self.label)
    }

    pub fn size(&self) -> Size {
        self.size.unwrap_or(crate::layout::DEFAULT_ELEMENT_SIZE)
    }

    pub fn header(&self) -> f64 {
        self.header.unwrap_or(crate::layout::CONTAINER_HEADER)
    }

    pub fn padding(&self) -> f64 {
        self.padding.unwrap_or(crate::layout::CONTAINER_PADDING)
    }

    pub fn footer(&self) -> f64 {
        self.footer.unwrap_or(0.0)
    }
}

/// A diagram's colours: a struct of `#rrggbb` strings with defaults, edited generically
/// through `FIELDS` and stored as the values that differ from the defaults.
pub trait ColorScheme:
    Clone + Default + PartialEq + fmt::Debug + Serialize + DeserializeOwned + Send + Sync + 'static
{
    /// Every colour's key (as serialised) and label, in the order offered.
    const FIELDS: &'static [(&'static str, &'static str)];

    /// The defaults with `overrides` applied. Unknown keys and malformed colours are ignored.
    fn from_overrides(overrides: &BTreeMap<String, String>) -> Self {
        let mut value = serde_json::to_value(Self::default()).unwrap_or_default();
        if let Some(map) = value.as_object_mut() {
            for (key, color) in overrides {
                if map.contains_key(key) && crate::color::is_hex_color(color) {
                    map.insert(key.clone(), serde_json::Value::String(color.to_lowercase()));
                }
            }
        }
        serde_json::from_value(value).unwrap_or_default()
    }

    /// The colours that differ from the defaults.
    fn overrides(&self) -> BTreeMap<String, String> {
        let defaults = Self::default();
        Self::FIELDS
            .iter()
            .filter_map(|(key, _)| {
                let mine = self.get(key)?;
                (Some(mine.clone()) != defaults.get(key)).then(|| ((*key).to_owned(), mine))
            })
            .collect()
    }

    fn get(&self, key: &str) -> Option<String> {
        serde_json::to_value(self)
            .ok()?
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }

    fn set(&mut self, key: &str, color: &str) {
        let mut overrides = self.overrides();
        overrides.insert(key.to_owned(), color.to_owned());
        *self = Self::from_overrides(&overrides);
    }
}

/// The colour scheme of a diagram type without custom colours.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NoColors {}

impl ColorScheme for NoColors {
    const FIELDS: &'static [(&'static str, &'static str)] = &[];
}

/// The properties of an element or arrow with nothing beyond the common fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NoProps {}

/// A diagram's name, type, description, and dates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagramMeta {
    pub id: DiagramId,
    #[serde(rename = "type")]
    pub diagram_type: DiagramTypeId,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// RFC 3339 UTC.
    pub created_at: String,
    pub updated_at: String,
}

/// The current time as RFC 3339 UTC with milliseconds, as the prototype's `toISOString`.
pub fn now_rfc3339() -> String {
    jiff::Timestamp::now()
        .round(jiff::TimestampRound::new().smallest(jiff::Unit::Millisecond))
        .map_or_else(|_| jiff::Timestamp::now().to_string(), |t| t.to_string())
}

/// The longest diagram name, and description.
pub const NAME_MAX: usize = 100;
pub const DESCRIPTION_MAX: usize = 1000;

/// Checks a diagram's name, returning the message to show when it isn't valid.
pub fn validate_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        Err("Enter a name.")
    } else if name.chars().count() > NAME_MAX {
        Err("Name must be 100 characters or fewer.")
    } else {
        Ok(())
    }
}

/// Checks a diagram's description, returning the message to show when it isn't valid.
pub fn validate_description(description: &str) -> Result<(), &'static str> {
    if description.chars().count() > DESCRIPTION_MAX {
        Err("Description must be 1000 characters or fewer.")
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
