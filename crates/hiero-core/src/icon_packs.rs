//! The optional icon packs a physical diagram can add to its palette, such as AWS's, and the
//! diagram-level field that names those it has. A port of the packs in the prototype's
//! `model/icon-packs.ts`; the icons themselves are in `hiero-physical`, which draws them.

use std::collections::BTreeMap;

use serde_json::Value;

/// The diagram-level field with a diagram's packs, a list of their ids in [`IconPack::ALL`]'s
/// order, left out when it has none.
pub const ICON_PACKS_FIELD: &str = "iconPacks";

/// An optional set of icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IconPack {
    Aws,
    AwsResources,
    AwsGroups,
    GoogleCloud,
}

impl IconPack {
    /// Every pack, in the order they're offered and stored.
    pub const ALL: [Self; 4] = [
        Self::Aws,
        Self::AwsResources,
        Self::AwsGroups,
        Self::GoogleCloud,
    ];

    /// Every pack's id, in the same order.
    pub const IDS: &'static [&'static str] = &["aws", "aws-resources", "aws-groups", "gcp"];

    /// As stored and in files.
    pub const fn id(self) -> &'static str {
        Self::IDS[self as usize]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Aws => "AWS",
            Self::AwsResources => "AWS Resources",
            Self::AwsGroups => "AWS Groups",
            Self::GoogleCloud => "Google Cloud",
        }
    }

    /// The packs a diagram with these fields of its own has, in order.
    pub fn of(fields: &BTreeMap<String, Value>) -> Vec<Self> {
        let ids = fields.get(ICON_PACKS_FIELD).and_then(Value::as_array);
        Self::ALL
            .into_iter()
            .filter(|p| ids.is_some_and(|ids| ids.iter().any(|id| id == p.id())))
            .collect()
    }

    /// Puts `packs` in a diagram's own fields, in order, leaving the field out for none.
    pub fn set(fields: &mut BTreeMap<String, Value>, packs: &[Self]) {
        let ids: Vec<Value> = Self::ALL
            .iter()
            .filter(|p| packs.contains(p))
            .map(|p| p.id().into())
            .collect();
        if ids.is_empty() {
            fields.remove(ICON_PACKS_FIELD);
        } else {
            fields.insert(ICON_PACKS_FIELD.to_owned(), Value::Array(ids));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_are_kept_in_order_and_left_out_when_there_are_none() {
        let mut fields = BTreeMap::new();
        IconPack::set(&mut fields, &[IconPack::GoogleCloud, IconPack::Aws]);
        assert_eq!(fields[ICON_PACKS_FIELD], serde_json::json!(["aws", "gcp"]));
        assert_eq!(
            IconPack::of(&fields),
            [IconPack::Aws, IconPack::GoogleCloud]
        );
        IconPack::set(&mut fields, &[]);
        assert!(fields.is_empty() && IconPack::of(&fields).is_empty());
    }
}
