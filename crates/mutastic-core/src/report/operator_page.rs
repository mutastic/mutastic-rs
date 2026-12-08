//! An operator's section in an edition's docs, read for what `explain` and SARIF's rules say it
//! does. Each section opens with a paragraph that names the operator and its set, then says what
//! it changes: "`mutastic/boundary`, in the defaults. `<` becomes `<=`, … never notice." The
//! editions' pages open them the same way, so each reads its own pages with this.

/// What `operator` changes and when a test misses it, as its section on `page` opens, after the
/// sentence naming it and its set: "`<` becomes `<=`, `>=` becomes `>`, and the other way round. …
/// never notice." `None` when the page has no section for it.
pub fn explanation(page: &str, operator: &str) -> Option<String> {
    let opening = format!("`{operator}`, ");
    let paragraph: Vec<&str> = page
        .lines()
        .skip_while(|line| !line.starts_with(&opening))
        .take_while(|line| !line.trim().is_empty())
        .map(str::trim)
        .collect();
    let paragraph = paragraph.join(" ");
    let (_, rest) = paragraph.split_once(". ")?;
    // A paragraph that opens a table of what becomes what ends as a sentence here.
    Some(match rest.strip_suffix(':') {
        Some(before) => format!("{before}."),
        None => rest.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "# Conditions

| Operator | Changes |
|---|---|
| [`mutastic/boundary`](#boundary) | `<` and `<=` |

## Boundary

`mutastic/boundary`, in the defaults. `<` becomes `<=`, and the other way round.
  It finds the off-by-one.

The bug it stands for: the off-by-one.

## Remove filter

`mutastic/remove-filter`, in `stronger`. A filter keeps everything. What it does:

| From | To |
";

    #[test]
    fn an_explanation_is_the_opening_paragraph_after_its_first_sentence() {
        assert_eq!(
            explanation(PAGE, "mutastic/boundary").as_deref(),
            Some("`<` becomes `<=`, and the other way round. It finds the off-by-one.")
        );
        assert_eq!(
            explanation(PAGE, "mutastic/remove-filter").as_deref(),
            Some("A filter keeps everything. What it does."),
            "a paragraph that opens a table ends as a sentence"
        );
        assert_eq!(explanation(PAGE, "acme/remove-trim"), None);
    }
}
