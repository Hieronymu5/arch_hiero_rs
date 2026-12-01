//! What an import couldn't bring over, or brought over differently, to tell whoever imported
//! it. Notes of the same kind are gathered into one line, naming each thing once, in the order
//! found: "Image views aren’t imported: Logo, Pipeline." or, without names, counted: "Text
//! longer than ArchHiero keeps was shortened (3 times)."

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Each kind of note, in the order first noted, with what it's about and how often.
    notes: Vec<(String, Vec<String>, usize)>,
}

impl ImportReport {
    /// Notes `what`, about `item`, such as a view's key, when it's one of several.
    pub fn add(&mut self, what: &str, item: Option<&str>) {
        let at = self.notes.iter().position(|(w, _, _)| w == what);
        let note = match at {
            Some(i) => &mut self.notes[i],
            None => {
                self.notes.push((what.to_owned(), Vec::new(), 0));
                self.notes.last_mut().expect("just added")
            }
        };
        note.2 += 1;
        if let Some(item) = item
            && !note.1.iter().any(|i| i == item)
        {
            note.1.push(item.to_owned());
        }
    }

    /// Each kind of note as a sentence, in the order first noted.
    pub fn lines(&self) -> Vec<String> {
        self.notes
            .iter()
            .map(|(what, items, count)| {
                if !items.is_empty() {
                    format!("{what}: {}.", items.join(", "))
                } else if *count > 1 {
                    format!("{what} ({count} times).")
                } else {
                    format!("{what}.")
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_of_a_kind_are_one_line() {
        let mut report = ImportReport::default();
        report.add("Image views aren’t imported", Some("Logo"));
        report.add("Text was shortened", None);
        report.add("Image views aren’t imported", Some("Pipeline"));
        report.add("Image views aren’t imported", Some("Logo"));
        report.add("Text was shortened", None);
        assert_eq!(
            report.lines(),
            [
                "Image views aren’t imported: Logo, Pipeline.",
                "Text was shortened (2 times)."
            ]
        );
    }
}
