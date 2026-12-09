//! GitHub-style heading anchors.

use std::collections::{HashMap, HashSet};

use unicode_general_category::{GeneralCategory, get_general_category};

/// Converts heading text to a GitHub anchor slug: lowercase, spaces become
/// `-`, and everything except `-` and the Unicode letter, mark, number and
/// connector punctuation (e.g. `_`) categories is dropped.
pub fn slugify(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' => Some(c),
            c if is_kept(c) => Some(c),
            _ => None,
        })
        .collect()
}

fn is_kept(c: char) -> bool {
    use GeneralCategory::*;
    matches!(
        get_general_category(c),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | NonspacingMark
            | SpacingMark
            | EnclosingMark
            | DecimalNumber
            | LetterNumber
            | OtherNumber
            | ConnectorPunctuation
    )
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
