//! Every field an element's or arrow's props can have — both serde fields on `<Type>Props` /
//! `<Type>Arrow` and every key in its declarative `file_check` tables (`declared_prop_keys`) —
//! must be named in its type's `PROPS_DOC`, which `list_diagram_types` gives agents. A new field
//! left out of `PROPS_DOC`, or a value its table allows, fails here.

use hiero_core::engine::DiagramType;
use hiero_core::file_check::FieldRule;
use serde::de::{self, Deserialize, Deserializer, Visitor};

/// The JSON field names of the struct `T`, read from its `Deserialize` impl. Empty for a struct
/// with a flattened field, which serde reads as a map; `DiagramType::declared_prop_keys()` covers
/// those via the type's declarative `file_check` tables without parsing Rust source text.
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

/// Values a file can have that agents aren't told of: an enterprise's boundary only comes from
/// Structurizr workspaces.
const NOT_OFFERED: [&str; 1] = ["enterprise"];

/// All prop keys of `T` that `T::PROPS_DOC` doesn't name, checking both its serde struct fields
/// (when non-flattened) and its declarative `file_check` key tables (`declared_prop_keys`).
fn check<T: DiagramType>() -> Vec<&'static str> {
    let mut keys: Vec<&'static str> = T::declared_prop_keys();
    for &f in fields_of::<T::Props>()
        .iter()
        .chain(fields_of::<T::Arrow>())
    {
        if !keys.contains(&f) {
            keys.push(f);
        }
    }
    assert!(
        !keys.is_empty(),
        "no prop keys discovered for {}",
        T::ID.label()
    );
    let doc = T::props_doc();
    assert!(!doc.contains('@'), "a mark not filled in: {doc}");
    let mut missing: Vec<&'static str> = keys.into_iter().filter(|f| !doc.contains(*f)).collect();
    // Nor may a field's table allow a value its text doesn't mention.
    let kinds = T::kinds().into_iter().flat_map(|k| T::file_fields(k.kind));
    for field in kinds.chain(T::ARROW_FIELDS) {
        if let FieldRule::OneOf { values, .. } = field.rule {
            let unsaid =
                |v: &&&str| !NOT_OFFERED.contains(*v) && !doc.contains(&format!("\"{v}\""));
            missing.extend(values.iter().filter(unsaid));
        }
    }
    missing
}

#[test]
fn the_field_reader_sees_a_structs_fields() {
    assert!(fields_of::<hiero_conceptual::model::ConceptualProps>().contains(&"cloudHosted"));
}

#[test]
fn declared_prop_keys_covers_flattened_c4_fields() {
    let keys = <hiero_c4::C4 as DiagramType>::declared_prop_keys();
    for expected in [
        "containerType",
        "modelId",
        "labels",
        "perspectives",
        "routing",
        "instanceCount",
    ] {
        assert!(
            keys.contains(&expected),
            "C4 declared_prop_keys missing {expected}"
        );
    }
}

#[test]
fn every_props_field_is_in_its_types_props_doc() {
    let missing = [
        ("conceptual", check::<hiero_conceptual::Conceptual>()),
        ("physical", check::<hiero_physical::Physical>()),
        ("deployed", check::<hiero_deployed::DeployedComponent>()),
        ("c4", check::<hiero_c4::C4>()),
        ("flowchart", check::<hiero_flowchart::Flowchart>()),
        ("sequence", check::<hiero_sequence::Sequence>()),
        ("high level", check::<hiero_high_level::HighLevel>()),
        ("archimate", check::<hiero_archimate::Archimate>()),
        ("state", check::<hiero_state::State>()),
        ("erd", check::<hiero_erd::Erd>()),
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
