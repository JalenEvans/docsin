//! GitHub-style heading anchors.

use std::collections::{HashMap, HashSet};

/// Converts heading text to a GitHub anchor slug: lowercase, spaces become
/// `-`, and everything except letters, digits, `-` and `_` is dropped.
pub fn slugify(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// Assigns unique slugs in document order, suffixing duplicates with `-N`
/// and skipping suffixes that are already taken.
pub fn unique_slugs<'a>(headings: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut taken = HashSet::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for heading in headings {
        let base = slugify(heading);
        let mut slug = base.clone();
        while taken.contains(&slug) {
            let count = counts.entry(base.clone()).or_insert(0);
            *count += 1;
            slug = format!("{base}-{count}");
        }
        taken.insert(slug);
    }
    taken
}
