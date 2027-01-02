//! As much of the CSS object model as `SVGLoader` reads: the declarations of
//! a `style` attribute (`node.style`) and the rules of a `style` element
//! (`node.sheet.cssRules`). A property's value is kept as it is written, where
//! a browser rounds its numbers and rewrites its colours.

use crate::loaders::obj_loader::parse_float;

/// The declarations of one block, by property.
#[derive(Clone, Debug, Default)]
pub(super) struct Declarations(Vec<(String, String)>);

impl Declarations {
    /// `style[ property ]`; `None` where that is `''` or `undefined`.
    pub(super) fn get(&self, property: &str) -> Option<&str> {
        let entry = self.0.iter().find(|(name, _)| name == property);
        entry.map(|(_, value)| value.as_str())
    }

    fn set(&mut self, property: &str, value: String) {
        match self.0.iter_mut().find(|(name, _)| name == property) {
            Some((_, old)) => *old = value,
            None => self.0.push((property.to_string(), value)),
        }
    }

    /// `Object.assign( this, other )`.
    pub(super) fn assign(&mut self, other: &Self) {
        for (property, value) in &other.0 {
            self.set(property, value.clone());
        }
    }

    /// The text between a rule's braces, or in a `style` attribute.
    pub(super) fn parse(text: &str) -> Self {
        let mut declarations = Self::default();
        let mut important = Vec::new();
        for declaration in split(&without_comments(text), ';') {
            let Some((property, value)) = declaration.split_once(':') else {
                continue;
            };
            let property = property.trim().to_ascii_lowercase();
            let mut value = value.trim();
            let mut is_important = false;
            if let Some((before, after)) = value.rsplit_once('!') {
                if after.trim().eq_ignore_ascii_case("important") {
                    value = before.trim_end();
                    is_important = true;
                }
            }
            if important.contains(&property) && !is_important {
                continue;
            }
            // An invalid declaration is dropped, as a browser does.
            let Some(value) = specified_value(&property, value) else {
                continue;
            };
            declarations.set(&property, value);
            if is_important {
                important.push(property);
            }
        }
        declarations
    }
}

/// The value the CSSOM has for a declaration, if it is valid. Only what the
/// loader would misread is checked.
fn specified_value(property: &str, value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    match property {
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" => {
            let number = parse_float(value);
            (!number.is_nan()).then(|| match value.strip_suffix('%') {
                Some(_) => (number / 100.0).to_string(),
                None => value.to_string(),
            })
        }
        "stroke-width" | "stroke-miterlimit" => {
            (parse_float(value) >= 0.0).then(|| value.to_ascii_lowercase())
        }
        _ if value.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-') => {
            Some(value.to_ascii_lowercase())
        }
        _ => Some(value.to_string()),
    }
}

/// The style rules of a stylesheet: each one's selectors and declarations.
/// At-rules are skipped, with what they contain.
pub(super) fn rules(text: &str) -> Vec<(Vec<String>, Declarations)> {
    let text = without_comments(text);
    let mut rest = text.as_str();
    let mut rules = Vec::new();
    while let Some(end) = find(rest, &['{', ';']) {
        let prelude = rest[..end].trim();
        let is_at_rule = prelude.starts_with('@');
        if rest.as_bytes()[end] == b';' {
            // Only a statement such as `@import` ends here. A rule goes on.
            if is_at_rule {
                rest = &rest[end + 1..];
                continue;
            }
            break;
        }
        let block = &rest[end + 1..];
        let end = block_end(block);
        if !is_at_rule {
            let selectors = split(prelude, ',')
                .map(|selector| selector.trim().to_string())
                .filter(|selector| !selector.is_empty())
                .collect();
            rules.push((selectors, Declarations::parse(&block[..end])));
        }
        rest = block.get(end + 1..).unwrap_or("");
    }
    rules
}

/// Where the block that starts at `text` ends: its `}`, or the end of the text.
fn block_end(text: &str) -> usize {
    let mut depth = 0;
    let mut at = 0;
    while let Some(next) = find(&text[at..], &['{', '}']) {
        at += next;
        if text.as_bytes()[at] == b'{' {
            depth += 1;
        } else if depth == 0 {
            return at;
        } else {
            depth -= 1;
        }
        at += 1;
    }
    text.len()
}

/// The first of `wanted` that is neither quoted nor in parentheses.
fn find(text: &str, wanted: &[char]) -> Option<usize> {
    let mut quote = None;
    let mut depth = 0usize;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (_, '\\') => {
                chars.next();
            }
            (Some(open), _) => quote = Some(open).filter(|&open| open != c),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ if depth == 0 && wanted.contains(&c) => return Some(i),
            _ => {}
        }
    }
    None
}

fn split(text: &str, separator: char) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let text = rest?;
        let end = find(text, &[separator]);
        rest = end.map(|end| &text[end + 1..]);
        Some(&text[..end.unwrap_or(text.len())])
    })
}

fn without_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("/*") {
        out.push_str(before);
        out.push(' ');
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_are_what_a_browser_keeps() {
        let style = Declarations::parse(
            "FILL: Red ; stroke:url(\"data:;,\") none;; stroke-width: -1; /* a:b; */ opacity: 50%;\
             stroke-opacity: x; color: #Fa0 !important; color: blue; nonsense",
        );
        let get = |name| style.get(name);
        assert_eq!(get("fill"), Some("red"));
        assert_eq!(get("stroke"), Some("url(\"data:;,\") none"));
        assert_eq!(get("stroke-width"), None);
        assert_eq!(get("opacity"), Some("0.5"));
        assert_eq!(get("stroke-opacity"), None);
        assert_eq!(get("color"), Some("#Fa0"));
    }

    #[test]
    fn rules_skip_at_rules() {
        let rules = rules(
            "@import url(a;b.css); .a, #b{fill:red} @media print { .a { fill: blue } } \
             @font-face{src:url(x)} .c{stroke:blue",
        );
        let selectors: Vec<_> = rules
            .iter()
            .map(|(selectors, _)| selectors.clone())
            .collect();
        assert_eq!(selectors, [vec![".a", "#b"], vec![".c"]]);
        assert_eq!(rules[1].1.get("stroke"), Some("blue"));
    }
}
