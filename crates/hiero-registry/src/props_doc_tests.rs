//! Every field an element's or arrow's props can have is named in its type's `PROPS_DOC`, which
//! the MCP server's `list_diagram_types` gives agents. A new field left out of it fails here.

use hiero_core::engine::DiagramType;
use serde::de::{self, Deserialize, Deserializer, Visitor};

use crate::Drawn;

/// The JSON field names of the struct `T`, read from its `Deserialize` impl. Empty for a struct
/// with a flattened field, which serde reads as a map: use `source_fields` for those.
fn fields_of<'de, T: Deserialize<'de>>() -> &'static [&'static str] {
    let mut fields = Fields(None);
    let _ = T::deserialize(&mut fields);
    fields.0.unwrap_or_default()
}

/// A deserializer that only notes the field names a struct asks for.
struct Fields(Option<&'static [&'static str]>);

impl<'de> Deserializer<'de> for &mut Fields {
    type Error = de::value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("not a struct"))
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        _: V,
    ) -> Result<V::Value, Self::Error> {
        self.0 = Some(fields);
        Err(de::Error::custom("noted"))
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier
        ignored_any
    }
}

/// The camelCase names of the fields of `pub struct name` in Rust `source`, but those
/// `#[serde(flatten)]`ed.
fn source_fields(source: &str, name: &str) -> Vec<String> {
    let start = source
        .find(&format!("pub struct {name} {{"))
        .unwrap_or_else(|| panic!("no struct {name}"));
    let body = &source[start..];
    let body = &body[..body.find("\n}").expect("the struct's end")];
    let mut flatten = false;
    let mut fields = Vec::new();
    for line in body.lines().skip(1).map(str::trim) {
        if line.starts_with("#[serde(flatten)]") {
            flatten = true;
        } else if let Some((field, _)) = line.strip_prefix("pub ").and_then(|l| l.split_once(':'))
            && !std::mem::take(&mut flatten)
        {
            fields.push(camel(field));
        }
    }
    fields
}

fn camel(snake: &str) -> String {
    let mut parts = snake.split('_');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |mut out, part| {
        let mut chars = part.chars();
        if let Some(c) = chars.next() {
            out.extend(c.to_uppercase());
            out.push_str(chars.as_str());
        }
        out
    })
}

/// The fields of `T`'s element props and arrow props, read from their `Deserialize`.
fn derived<T: DiagramType>() -> Vec<String> {
    let props = fields_of::<T::Props>();
    assert!(
        !props.is_empty(),
        "no props fields read: is one flattened? Use source_fields"
    );
    props
        .iter()
        .chain(fields_of::<T::Arrow>())
        .map(|f| (*f).to_owned())
        .collect()
}

/// Of `fields`, those `T`'s `PROPS_DOC` doesn't name.
fn undocumented<T: Drawn>(fields: &[String]) -> Vec<String> {
    fields
        .iter()
        .filter(|f| !T::PROPS_DOC.contains(f.as_str()))
        .cloned()
        .collect()
}

fn check<T: Drawn>() -> Vec<String> {
    undocumented::<T>(&derived::<T>())
}

/// C4's props and arrows flatten their model details, so serde reads them as maps: their fields
/// are read from the source.
const C4_MODEL: &str = include_str!("../../diagrams/hiero-c4/src/model.rs");

#[test]
fn the_field_reader_sees_a_structs_fields() {
    assert!(fields_of::<hiero_conceptual::model::ConceptualProps>().contains(&"cloudHosted"));
}

#[test]
fn the_source_reader_skips_flattened_fields() {
    let fields = source_fields(C4_MODEL, "C4Props");
    assert!(fields.contains(&"containerType".to_owned()));
    assert!(!fields.contains(&"details".to_owned()));
}

#[test]
fn every_props_field_is_in_its_types_props_doc() {
    let c4: Vec<String> = ["C4Props", "C4Arrow", "ModelDetails"]
        .iter()
        .flat_map(|name| source_fields(C4_MODEL, name))
        .collect();
    let missing = [
        ("conceptual", check::<hiero_conceptual::Conceptual>()),
        ("physical", check::<hiero_physical::Physical>()),
        ("deployed", check::<hiero_deployed::DeployedComponent>()),
        ("c4", undocumented::<hiero_c4::C4>(&c4)),
        ("flowchart", check::<hiero_flowchart::Flowchart>()),
        ("sequence", check::<hiero_sequence::Sequence>()),
        ("high level", check::<hiero_high_level::HighLevel>()),
        ("archimate", check::<hiero_archimate::Archimate>()),
    ];
    // Every type with elements is listed above: the C4 Model type has none of its own.
    assert_eq!(
        missing.len() + 1,
        crate::types().len(),
        "a type is missing from this list"
    );
    let missing: Vec<_> = missing.into_iter().filter(|(_, m)| !m.is_empty()).collect();
    assert!(
        missing.is_empty(),
        "props fields missing from PROPS_DOC: {missing:?}"
    );
}
