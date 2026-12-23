//! Version history support: the content a version captures, its hash for the Release/Draft
//! status, and the undo/redo stack.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::model::LineWeight;
use crate::stored::{
    StoredConnection, StoredContent, StoredDiagram, StoredElement, canonical_json,
};
use crate::tags::{DiagramScene, DiagramTag};

/// The longest description a saved version can have.
pub const VERSION_DESCRIPTION_MAX: usize = 200;

/// Checks a version's description, returning the message to show when it isn't valid.
pub fn validate_version_description(text: &str) -> Result<(), &'static str> {
    if text.chars().count() > VERSION_DESCRIPTION_MAX {
        Err("Description must be 200 characters or fewer.")
    } else {
        Ok(())
    }
}

/// Everything a version captures: what a user can change about a diagram. The id and type
/// never change, and the dates aren't content.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramSnapshot {
    pub name: String,
    pub description: Option<String>,
    pub colors: BTreeMap<String, String>,
    pub line_weight: Option<LineWeight>,
    pub subtype: Option<String>,
    pub tags: Vec<DiagramTag>,
    pub scenes: Vec<DiagramScene>,
    pub fields: BTreeMap<String, Value>,
    pub content: StoredContent,
}

impl DiagramSnapshot {
    pub fn of(diagram: &StoredDiagram) -> Self {
        Self {
            name: diagram.meta.name.clone(),
            description: diagram.meta.description.clone(),
            colors: diagram.colors.clone(),
            line_weight: diagram.line_weight,
            subtype: diagram.subtype.clone(),
            tags: diagram.tags.clone(),
            scenes: diagram.scenes.clone(),
            fields: diagram.fields.clone(),
            content: diagram.content.clone(),
        }
    }

    /// Applies the snapshot to `diagram`, keeping its id, type, and dates.
    pub fn apply_to(&self, diagram: &mut StoredDiagram) {
        diagram.meta.name.clone_from(&self.name);
        diagram.meta.description.clone_from(&self.description);
        diagram.colors.clone_from(&self.colors);
        diagram.line_weight = self.line_weight;
        diagram.subtype.clone_from(&self.subtype);
        diagram.tags.clone_from(&self.tags);
        diagram.scenes.clone_from(&self.scenes);
        diagram.fields.clone_from(&self.fields);
        diagram.content.clone_from(&self.content);
    }

    fn to_json(&self) -> Value {
        let mut value = json!({
            "name": self.name,
            "description": self.description,
            "colors": self.colors,
            "elements": self.content.elements.iter().map(StoredElement::to_json).collect::<Vec<_>>(),
            "connections": self.content.connections.iter().map(StoredConnection::to_json).collect::<Vec<_>>(),
        });
        // Left out when unset, so the hashes of diagrams from before it existed don't change.
        if let Some(weight) = self.line_weight {
            value["lineWeight"] = json!(weight);
        }
        // Left out at the type's first, for the same reason.
        if let Some(subtype) = &self.subtype {
            value["subtype"] = json!(subtype);
        }
        // Left out when there are none, for the same reason.
        if !self.tags.is_empty() {
            value["tags"] = json!(self.tags);
        }
        if !self.scenes.is_empty() {
            value["scenes"] = json!(self.scenes);
        }
        // Each of the type's own fields, as a file has it: none, for the same reason.
        for (key, field) in &self.fields {
            value[key] = field.clone();
        }
        value
    }

    /// The SHA-256 of the snapshot's canonical JSON, as lowercase hex.
    pub fn hash(&self) -> String {
        let digest = sha256(canonical_json(&self.to_json()).as_bytes());
        digest.iter().fold(String::with_capacity(64), |mut out, b| {
            use std::fmt::Write as _;
            let _ = write!(out, "{b:02x}");
            out
        })
    }
}

/// SHA-256 (FIPS 180-4) digest of `data`.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    let mut out = [0u8; 32];
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *chunk = word.to_be_bytes();
    }
    out
}

/// The hash of a diagram's current content, compared with its latest version's.
pub fn content_hash(diagram: &StoredDiagram) -> String {
    DiagramSnapshot::of(diagram).hash()
}

/// Undo and redo, as lists of earlier and later states, capped in length.
#[derive(Debug, Clone)]
pub struct UndoStack<T> {
    past: Vec<T>,
    future: Vec<T>,
    limit: usize,
    /// Groups consecutive changes with the same key into one step, such as typing in a field.
    last_key: Option<String>,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self::new(500)
    }
}

impl<T> UndoStack<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
            limit: limit.max(1),
            last_key: None,
        }
    }

    /// Records `before`, the state before a change. Clears redo.
    pub fn push(&mut self, before: T) {
        self.push_keyed(before, None);
    }

    /// Records `before` unless the previous change had the same `key`, so a run of changes,
    /// such as typing in one field, is undone in one step.
    pub fn push_keyed(&mut self, before: T, key: Option<String>) {
        self.future.clear();
        if key.is_some() && key == self.last_key && !self.past.is_empty() {
            return;
        }
        self.last_key = key;
        self.past.push(before);
        if self.past.len() > self.limit {
            self.past.remove(0);
        }
    }

    /// Ends any group of keyed changes, so the next change is a step of its own.
    pub fn break_group(&mut self) {
        self.last_key = None;
    }

    /// The state to go back to, given the current one, which becomes redoable.
    pub fn undo(&mut self, current: T) -> Option<T> {
        let previous = self.past.pop()?;
        self.future.push(current);
        self.last_key = None;
        Some(previous)
    }

    /// The state to go forward to, given the current one, which becomes undoable.
    pub fn redo(&mut self, current: T) -> Option<T> {
        let next = self.future.pop()?;
        self.past.push(current);
        self.last_key = None;
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Puts `state` onto the redo list, as a change that was overtaken by someone else's.
    pub fn push_redo(&mut self, state: T) {
        self.future.push(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DiagramMeta, DiagramTypeId};
    use serde_json::json;

    fn diagram(name: &str) -> StoredDiagram {
        StoredDiagram {
            meta: DiagramMeta {
                id: "d".into(),
                diagram_type: DiagramTypeId::Conceptual,
                name: name.into(),
                description: None,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: "2026-01-01T00:00:00.000Z".into(),
            },
            colors: BTreeMap::new(),
            tags: Vec::new(),
            scenes: Vec::new(),
            fields: std::collections::BTreeMap::new(),
            line_weight: None,
            subtype: None,
            content: StoredContent {
                elements: vec![
                    StoredElement::from_json(&json!({
                        "id": "e", "kind": "actor", "label": "A", "agent": true, "x": 40, "y": 40
                    }))
                    .unwrap(),
                ],
                connections: vec![],
            },
        }
    }

    #[test]
    fn hash_ignores_dates_but_not_content() {
        let a = diagram("One");
        let mut b = a.clone();
        b.meta.updated_at = "2027-01-01T00:00:00.000Z".into();
        assert_eq!(content_hash(&a), content_hash(&b));
        b.meta.name = "Two".into();
        assert_ne!(content_hash(&a), content_hash(&b));
        let mut c = a.clone();
        c.line_weight = Some(crate::model::LineWeight::Thin);
        assert_ne!(content_hash(&a), content_hash(&c));
        // A sub type changes the hash, but only where it's not the type's first.
        let mut c4 = a.clone();
        c4.meta.diagram_type = crate::model::DiagramTypeId::C4;
        let first = content_hash(&c4);
        c4.set_subtype("context");
        assert_eq!(content_hash(&c4), first);
        c4.set_subtype("component");
        assert_ne!(content_hash(&c4), first);
        assert_eq!(content_hash(&a).len(), 64);
    }

    #[test]
    fn undo_and_redo() {
        let mut stack = UndoStack::new(10);
        stack.push(1);
        stack.push(2);
        assert_eq!(stack.undo(3), Some(2));
        assert_eq!(stack.undo(2), Some(1));
        assert_eq!(stack.undo(1), None);
        assert_eq!(stack.redo(1), Some(2));
        stack.push(5);
        assert!(!stack.can_redo());
    }

    #[test]
    fn keyed_changes_group() {
        let mut stack = UndoStack::new(10);
        stack.push_keyed(1, Some("name".into()));
        stack.push_keyed(2, Some("name".into()));
        stack.push_keyed(3, Some("other".into()));
        assert_eq!(stack.undo(4), Some(3));
        assert_eq!(stack.undo(3), Some(1));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let hex = |bytes: &[u8]| {
            sha256(bytes)
                .iter()
                .fold(String::with_capacity(64), |mut out, b| {
                    use std::fmt::Write as _;
                    let _ = write!(out, "{b:02x}");
                    out
                })
        };
        assert_eq!(
            hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn limit_drops_oldest() {
        let mut stack = UndoStack::new(2);
        stack.push(1);
        stack.push(2);
        stack.push(3);
        assert_eq!(stack.undo(4), Some(3));
        assert_eq!(stack.undo(3), Some(2));
        assert_eq!(stack.undo(2), None);
    }
}
