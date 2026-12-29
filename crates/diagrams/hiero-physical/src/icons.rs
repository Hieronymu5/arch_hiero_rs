//! The icons of the optional packs, such as AWS's services, for a physical diagram's icon
//! elements, networks, and zones: a port of the prototype's `model/icon-packs.ts` and the data
//! beside it, read from `assets/icons/`, which `scripts/extract-icon-packs.py` writes.

use std::collections::HashMap;
use std::sync::LazyLock;

use hiero_core::base64;
use hiero_core::icon_packs::IconPack;

use crate::model::PhysicalKind;

/// An icon of a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    /// Such as "aws:amazon-ec2", as stored and in files.
    pub id: &'static str,
    pub pack: IconPack,
    pub label: &'static str,
    /// Its category's `value`.
    pub category: &'static str,
    pub svg: &'static str,
}

/// A group of a pack's icons, such as "Compute", and the colour that marks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub value: &'static str,
    pub label: &'static str,
    pub color: &'static str,
}

struct Pack {
    categories: Vec<Category>,
    icons: Vec<Icon>,
}

/// Each pack, in `IconPack::ALL`'s order.
static PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| IconPack::ALL.into_iter().map(read).collect());

static BY_ID: LazyLock<HashMap<&'static str, &'static Icon>> =
    LazyLock::new(|| all().map(|icon| (icon.id, icon)).collect());

/// Reads a pack from its file: a line for each category, then one for each icon.
fn read(pack: IconPack) -> Pack {
    let text = match pack {
        IconPack::Aws => include_str!("../assets/icons/aws.tsv"),
        IconPack::AwsResources => include_str!("../assets/icons/aws-resources.tsv"),
        IconPack::AwsGroups => include_str!("../assets/icons/aws-groups.tsv"),
        IconPack::GoogleCloud => include_str!("../assets/icons/gcp.tsv"),
    };
    let mut categories = Vec::new();
    let mut icons = Vec::new();
    for line in text.lines() {
        let parts: Vec<&'static str> = line.split('\t').collect();
        match parts[..] {
            ["category", value, label, color] => categories.push(Category {
                value,
                label,
                color,
            }),
            ["icon", id, label, category, svg] => icons.push(Icon {
                id,
                pack,
                label,
                category,
                svg,
            }),
            _ => {}
        }
    }
    Pack { categories, icons }
}

/// A pack's categories, in order.
pub fn categories(pack: IconPack) -> &'static [Category] {
    &PACKS[pack as usize].categories
}

/// A pack's icons, in order.
pub fn icons(pack: IconPack) -> &'static [Icon] {
    &PACKS[pack as usize].icons
}

/// Every pack's icons.
pub fn all() -> impl Iterator<Item = &'static Icon> {
    PACKS.iter().flat_map(|p| &p.icons)
}

/// The icon with this id, such as "gcp:cloud-run".
pub fn icon(id: &str) -> Option<&'static Icon> {
    BY_ID.get(id).copied()
}

/// What's wrong with an icon's id: that there's no such icon, with those most like it.
pub fn problem(id: &str) -> Option<String> {
    if icon(id).is_some() {
        return None;
    }
    let name = id.rsplit(':').next().unwrap_or(id).to_lowercase();
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let like: Vec<String> = all()
        .filter(|i| !words.is_empty() && words.iter().all(|w| i.id.contains(w)))
        .take(8)
        .map(|i| format!("“{}”", i.id))
        .collect();
    Some(if like.is_empty() {
        format!("“{id}” isn’t a known icon.")
    } else {
        format!("“{id}” isn’t a known icon. Like it: {}.", like.join(", "))
    })
}

impl Icon {
    /// The icon as a Base64 data URI, as drawings hold it.
    pub fn uri(&self) -> String {
        format!(
            "data:image/svg+xml;base64,{}",
            base64::encode(self.svg.as_bytes())
        )
    }

    /// The kind of element added for it: a zone for an AWS group, such as a VPC.
    pub const fn kind(&self) -> PhysicalKind {
        match self.pack {
            IconPack::AwsGroups => PhysicalKind::Zone,
            _ => PhysicalKind::Icon,
        }
    }

    /// The protocol and port a new arrow to it starts with, when it isn't HTTPS on 443.
    pub fn arrow_defaults(&self) -> Option<(&'static str, &'static str)> {
        Some(match self.id {
            // Databases and caches.
            "aws:amazon-aurora" | "aws:amazon-rds" | "gcp:alloydb" | "gcp:cloud-sql"
            | "gcp:databases" => ("TCP", "5432"),
            "aws:amazon-redshift" => ("TCP", "5439"),
            "aws:amazon-documentdb" => ("TCP", "27017"),
            "aws:amazon-elasticache" | "aws:amazon-memorydb" => ("TCP", "6379"),
            "aws:amazon-keyspaces" => ("TCP", "9142"),
            "aws:amazon-neptune" => ("HTTPS", "8182"),
            // File storage.
            "aws:amazon-efs" | "aws:amazon-fsx-for-netapp-ontap" | "aws:amazon-fsx-for-openzfs" => {
                ("NFS", "2049")
            }
            "aws:amazon-fsx" | "aws:amazon-fsx-for-wfs" => ("SMB", "445"),
            "aws:amazon-fsx-for-lustre" => ("TCP", "988"),
            // Messaging, streaming, and devices.
            "aws:amazon-managed-streaming-for-apache-kafka" => ("TLS", "9094"),
            "aws:amazon-mq" => ("AMQPS", "5671"),
            "aws:aws-iot-core" => ("MQTTS", "8883"),
            // Networking, identity, mail, and remote access.
            "aws:amazon-route-53" => ("DNS", "53"),
            "aws:amazon-simple-email-service" => ("SMTPS", "587"),
            "aws:amazon-workmail" => ("IMAPS", "993"),
            "aws:aws-directory-service" => ("LDAPS", "636"),
            "aws:aws-transfer-family" => ("SFTP", "22"),
            "aws:aws-site-to-site-vpn" => ("IPSEC", "500"),
            "aws:amazon-dcv" => ("TCP", "8443"),
            "aws:amazon-workspaces" => ("TCP", "4195"),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pack_is_read_whole() {
        let counts: Vec<(usize, usize)> = IconPack::ALL
            .into_iter()
            .map(|p| (categories(p).len(), icons(p).len()))
            .collect();
        assert_eq!(counts, [(24, 305), (19, 466), (1, 13), (2, 45)]);
        assert_eq!(BY_ID.len(), 829, "ids are unique");
        for i in all() {
            assert!(i.svg.starts_with("<svg") && i.svg.ends_with("</svg>"));
            assert!(categories(i.pack).iter().any(|c| c.value == i.category));
        }
        assert_eq!(icon("aws:amazon-ec2").unwrap().label, "Amazon EC2");
    }

    #[test]
    fn the_icons_with_a_protocol_of_their_own_are_all_there() {
        // As many as the prototype's `ICON_ARROW_DEFAULTS`, so none is misspelt.
        assert_eq!(all().filter(|i| i.arrow_defaults().is_some()).count(), 28);
    }

    #[test]
    fn an_unknown_id_is_told_those_like_it() {
        assert_eq!(problem("aws:amazon-ec2"), None);
        assert_eq!(problem("aws:zzz").unwrap(), "“aws:zzz” isn’t a known icon.");
        assert!(problem("cloud run").unwrap().contains("“gcp:cloud-run”"));
    }
}
