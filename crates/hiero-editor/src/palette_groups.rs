//! A palette's entries in their groups, each under its heading, as a type such as ArchiMate
//! offers them, and those a filter's text picks. UI-free.

/// Entries under one heading, or none before the first heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<E> {
    pub heading: Option<&'static str>,
    pub entries: Vec<E>,
}

/// `entries` in groups: a new one starts at each entry `heading_of` gives a heading, and
/// entries before the first go in one without. With a `query` (its case and the space round it
/// ignored), only the entries whose `label_of` or whose group's heading contains it are kept,
/// and groups left empty are dropped.
pub fn group_entries<E>(
    entries: Vec<E>,
    heading_of: impl Fn(&E) -> Option<&'static str>,
    label_of: impl Fn(&E) -> &str,
    query: &str,
) -> Vec<Group<E>> {
    let mut groups: Vec<Group<E>> = Vec::new();
    for entry in entries {
        let heading = heading_of(&entry);
        match groups.last_mut() {
            Some(group) if heading.is_none() => group.entries.push(entry),
            _ => groups.push(Group {
                heading,
                entries: vec![entry],
            }),
        }
    }
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .filter_map(|group| {
            let heading_matches = group
                .heading
                .is_some_and(|h| h.to_lowercase().contains(&query));
            let entries: Vec<E> = group
                .entries
                .into_iter()
                .filter(|e| heading_matches || label_of(e).to_lowercase().contains(&query))
                .collect();
            (!entries.is_empty()).then_some(Group {
                heading: group.heading,
                entries,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ArchiMate's palette, in part: its name, and the heading it starts, if it does.
    const ENTRIES: [(&str, Option<&str>); 6] = [
        ("Role", Some("Common")),
        ("Process", None),
        ("Business Actor", Some("Business")),
        ("Business Object", None),
        ("Node", Some("Technology")),
        ("Device", None),
    ];

    fn grouped(query: &str) -> Vec<(Option<&'static str>, Vec<&'static str>)> {
        group_entries(ENTRIES.to_vec(), |e| e.1, |e| e.0, query)
            .into_iter()
            .map(|g| (g.heading, g.entries.into_iter().map(|e| e.0).collect()))
            .collect()
    }

    #[test]
    fn entries_go_under_the_heading_before_them() {
        assert_eq!(
            grouped(""),
            [
                (Some("Common"), vec!["Role", "Process"]),
                (Some("Business"), vec!["Business Actor", "Business Object"]),
                (Some("Technology"), vec!["Node", "Device"]),
            ]
        );
        // Entries before any heading are a group of their own.
        let plain = group_entries(vec![("Box", None), ("Line", None)], |e| e.1, |e| e.0, "");
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].heading, None);
        assert_eq!(plain[0].entries.len(), 2);
    }

    #[test]
    fn a_filter_keeps_entries_named_by_it_or_in_a_group_named_by_it() {
        // Any case, and the space round it ignored.
        assert_eq!(
            grouped("  OBJ "),
            [(Some("Business"), vec!["Business Object"])]
        );
        // A heading keeps its whole group.
        assert_eq!(
            grouped("techno"),
            [(Some("Technology"), vec!["Node", "Device"])]
        );
        assert_eq!(
            grouped("es"),
            [
                (Some("Common"), vec!["Process"]),
                (Some("Business"), vec!["Business Actor", "Business Object"]),
            ]
        );
        assert!(grouped("nothing like it").is_empty());
    }
}
