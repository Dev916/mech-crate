//! Placeholder expansion for recipe payloads.
//!
//! Recipes ship two very different kinds of file:
//!
//! * **scaffolding** — compose files, Dockerfiles, env files, READMEs. These
//!   carry `{{SERVICE_NAME}}`-style tokens that the installer must substitute.
//! * **app sources** — Blade views, Vue SFCs, Zola themes. These carry `{{ }}`
//!   and `{% %}` that belong to *another* renderer entirely and must reach the
//!   generated project byte-for-byte.
//!
//! Running the payload through a general template engine cannot tell the two
//! apart: Tera parsed `{{ page.title }}` as a variable lookup and
//! `{% extends "base.html" %}` as inheritance, so `mx add` blew up on every
//! recipe that shipped an app tree (bd:mech-crate-bj4, bd:mech-crate-0tj).
//!
//! [`expand_placeholders`] is the narrow substitution that replaces it: it only
//! recognises a bare identifier that is a *known* placeholder, and copies
//! everything else through untouched. Filters, function calls, statement blocks
//! and unknown names are not template syntax here — they are literal text.
//!
//! Tera's whitespace-control markers (`{{- NAME }}`, `{{ NAME -}}`) are honoured
//! so that recipes written against the old engine render byte-identically.

use std::collections::HashMap;

/// Expand `{{ NAME }}` tokens whose `NAME` is a key of `vars`.
///
/// Anything else — `{{ page.title }}`, `{{ x | filter }}`, `{% block %}`,
/// `{{SERVICE_NAME.charAt(0)}}` — is copied through verbatim.
///
/// ```
/// # use std::collections::HashMap;
/// # use mx_lib::template::expand_placeholders;
/// let vars = HashMap::from([("SERVICE_NAME".to_string(), "api".to_string())]);
/// assert_eq!(expand_placeholders("apps/{{SERVICE_NAME}}", &vars), "apps/api");
/// assert_eq!(expand_placeholders("{{ page.title }}", &vars), "{{ page.title }}");
/// ```
pub fn expand_placeholders(input: &str, vars: &HashMap<String, String>) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'{' && bytes.get(i + 1) == Some(&b'{') {
            if let Some(tag) = parse_tag(input, i) {
                if let Some(value) = vars.get(tag.name) {
                    if tag.trim_left {
                        while out.ends_with(char::is_whitespace) {
                            out.pop();
                        }
                    }
                    out.push_str(value);
                    i = tag.end;
                    if tag.trim_right {
                        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                            i += 1;
                        }
                    }
                    continue;
                }
            }
        }

        // Not a placeholder we own — copy one character through unchanged.
        let ch = input[i..].chars().next().expect("index is a char boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Is `value` an affirmative option value (`true`, `yes`, `on`, `1`)?
pub fn is_truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Evaluate a recipe condition against the placeholder values.
///
/// The condition is expanded first, so a recipe writes `"{{SCHEDULER}}"`; a
/// leading `!` negates. Anything that does not expand to an affirmative value,
/// including an unknown placeholder, is false.
///
/// ```
/// # use std::collections::HashMap;
/// # use mx_lib::template::condition_holds;
/// let vars = HashMap::from([("SSR".to_string(), "true".to_string())]);
/// assert!(condition_holds("{{SSR}}", &vars));
/// assert!(!condition_holds("!{{SSR}}", &vars));
/// assert!(!condition_holds("{{NOPE}}", &vars));
/// ```
pub fn condition_holds(condition: &str, vars: &HashMap<String, String>) -> bool {
    let expanded = expand_placeholders(condition, vars);
    let trimmed = expanded.trim();
    match trimmed.strip_prefix('!') {
        Some(rest) => !is_truthy(rest),
        None => is_truthy(trimmed),
    }
}

/// The directive on a conditional marker line, if `line` is one.
enum Marker<'a> {
    If { name: &'a str, negate: bool },
    EndIf,
}

/// Parse `# mx:if NAME`, `# mx:if !NAME` and `# mx:endif` (also behind `//`).
///
/// The marker must be the whole line. The `mx:` prefix inside a comment keeps
/// this out of the way of every renderer whose syntax a recipe payload carries.
fn parse_marker(line: &str) -> Option<Marker<'_>> {
    let t = line.trim();
    let rest = t.strip_prefix('#').or_else(|| t.strip_prefix("//"))?.trim();
    if rest == "mx:endif" {
        return Some(Marker::EndIf);
    }
    let name = rest.strip_prefix("mx:if ")?.trim();
    let (name, negate) = match name.strip_prefix('!') {
        Some(n) => (n.trim(), true),
        None => (name, false),
    };
    let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some(Marker::If { name, negate })
}

/// Keep or drop the blocks between `# mx:if NAME` and `# mx:endif` marker lines.
///
/// A block is kept when the placeholder `NAME` holds an affirmative value
/// (`# mx:if !NAME` inverts that). Marker lines themselves never reach the
/// output, and blocks nest. A file with no markers, or with unbalanced ones, is
/// returned untouched, so a payload that merely mentions the syntax cannot lose
/// lines.
///
/// ```
/// # use std::collections::HashMap;
/// # use mx_lib::template::apply_conditionals;
/// let on = HashMap::from([("SSR".to_string(), "true".to_string())]);
/// let text = "a\n# mx:if SSR\nb\n# mx:endif\nc\n";
/// assert_eq!(apply_conditionals(text, &on), "a\nb\nc\n");
/// assert_eq!(apply_conditionals(text, &HashMap::new()), "a\nc\n");
/// ```
pub fn apply_conditionals(input: &str, vars: &HashMap<String, String>) -> String {
    if !input.contains("mx:if ") {
        return input.to_string();
    }

    let mut out = String::with_capacity(input.len());
    // One entry per open block: is everything up to and including it kept?
    let mut stack: Vec<bool> = Vec::new();
    for line in input.split_inclusive('\n') {
        match parse_marker(line) {
            Some(Marker::If { name, negate }) => {
                let holds = vars.get(name).is_some_and(|v| is_truthy(v)) != negate;
                let parent = stack.last().copied().unwrap_or(true);
                stack.push(parent && holds);
            }
            Some(Marker::EndIf) => {
                if stack.pop().is_none() {
                    return input.to_string();
                }
            }
            None => {
                if stack.last().copied().unwrap_or(true) {
                    out.push_str(line);
                }
            }
        }
    }

    if stack.is_empty() {
        out
    } else {
        input.to_string()
    }
}

/// A parsed `{{ NAME }}` tag.
struct Tag<'a> {
    /// The identifier between the braces.
    name: &'a str,
    /// Byte index just past the closing `}}`.
    end: usize,
    /// `{{-` — swallow whitespace already emitted before the tag.
    trim_left: bool,
    /// `-}}` — swallow whitespace following the tag in the input.
    trim_right: bool,
}

/// Parse `{{ [-] IDENT [-] }}` starting at `start` (which must point at `{{`).
///
/// Returns `None` for anything more elaborate than a bare identifier, which is
/// what keeps foreign template syntax literal.
fn parse_tag(input: &str, start: usize) -> Option<Tag<'_>> {
    let bytes = input.as_bytes();
    let mut i = start + 2;

    let trim_left = bytes.get(i) == Some(&b'-');
    if trim_left {
        i += 1;
    }

    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }

    let name_start = i;
    if !bytes
        .get(i)
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    {
        return None;
    }
    while bytes
        .get(i)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        i += 1;
    }
    let name = &input[name_start..i];

    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }

    let trim_right = bytes.get(i) == Some(&b'-');
    if trim_right {
        i += 1;
    }

    if bytes.get(i) != Some(&b'}') || bytes.get(i + 1) != Some(&b'}') {
        return None;
    }

    Some(Tag {
        name,
        end: i + 2,
        trim_left,
        trim_right,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> HashMap<String, String> {
        HashMap::from([
            ("SERVICE_NAME".to_string(), "my-app".to_string()),
            ("SERVICE_UPPER".to_string(), "MY_APP".to_string()),
        ])
    }

    #[test]
    fn substitutes_known_placeholders() {
        assert_eq!(
            expand_placeholders("apps/{{SERVICE_NAME}}/src", &vars()),
            "apps/my-app/src"
        );
    }

    #[test]
    fn tolerates_inner_whitespace() {
        assert_eq!(
            expand_placeholders("a {{ SERVICE_NAME }} b", &vars()),
            "a my-app b"
        );
    }

    #[test]
    fn honours_left_whitespace_trim() {
        // The shipped env.shared writes `${ {{- SERVICE_UPPER }}_DB_PASSWORD}`.
        assert_eq!(
            expand_placeholders("DB_PASSWORD=${ {{- SERVICE_UPPER }}_DB_PASSWORD}", &vars()),
            "DB_PASSWORD=${MY_APP_DB_PASSWORD}"
        );
    }

    #[test]
    fn honours_right_whitespace_trim() {
        assert_eq!(
            expand_placeholders("[{{ SERVICE_NAME -}}   x]", &vars()),
            "[my-appx]"
        );
    }

    #[test]
    fn leaves_foreign_expressions_alone() {
        for src in [
            "{{ page.title }}",
            "{{ config.base_url | safe }}",
            "{{SERVICE_NAME.charAt(0).toUpperCase()}}",
            "{{ term.pages | length }}",
            "{{ sessionSecret || 'undefined (correct!)' }}",
            "{{ page.date | date(format=\"%B %d, %Y\") }}",
        ] {
            assert_eq!(expand_placeholders(src, &vars()), src, "mangled {src}");
        }
    }

    #[test]
    fn leaves_statement_blocks_alone() {
        let src = "{% extends \"base.html\" %}\n{% block content %}{{ page.title }}{% endblock %}";
        assert_eq!(expand_placeholders(src, &vars()), src);
    }

    #[test]
    fn leaves_unknown_identifiers_alone() {
        assert_eq!(
            expand_placeholders("{{ NOT_A_PLACEHOLDER }}", &vars()),
            "{{ NOT_A_PLACEHOLDER }}"
        );
    }

    #[test]
    fn handles_unterminated_and_empty_tags() {
        for src in ["{{", "{{ }}", "{{SERVICE_NAME", "{{{{", "}}"] {
            assert_eq!(expand_placeholders(src, &vars()), src, "mangled {src}");
        }
    }

    #[test]
    fn is_utf8_safe() {
        assert_eq!(
            expand_placeholders("日本語 {{SERVICE_NAME}} — ✅", &vars()),
            "日本語 my-app — ✅"
        );
    }

    #[test]
    fn substitutes_every_occurrence() {
        assert_eq!(
            expand_placeholders("{{SERVICE_NAME}}/{{SERVICE_NAME}}", &vars()),
            "my-app/my-app"
        );
    }

    #[test]
    fn empty_var_map_is_a_no_op() {
        let src = "apps/{{SERVICE_NAME}}";
        assert_eq!(expand_placeholders(src, &HashMap::new()), src);
    }
}

#[cfg(test)]
mod conditional_tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn blocks_nest_and_negate() {
        let text = "top\n# mx:if A\na\n  // mx:if !B\n  a-not-b\n  // mx:endif\n# mx:endif\nend\n";
        assert_eq!(
            apply_conditionals(text, &vars(&[("A", "true")])),
            "top\na\n  a-not-b\nend\n"
        );
        assert_eq!(
            apply_conditionals(text, &vars(&[("A", "yes"), ("B", "1")])),
            "top\na\nend\n"
        );
        assert_eq!(
            apply_conditionals(text, &vars(&[("B", "true")])),
            "top\nend\n"
        );
    }

    #[test]
    fn unbalanced_markers_leave_the_file_untouched() {
        for text in ["# mx:if A\nx\n", "x\n# mx:endif\n"] {
            assert_eq!(apply_conditionals(text, &vars(&[("A", "true")])), text);
        }
    }

    #[test]
    fn a_marker_must_be_the_whole_line() {
        let text = "echo '# mx:if A' # not a marker\nkeep\n";
        assert_eq!(apply_conditionals(text, &HashMap::new()), text);
    }

    #[test]
    fn a_last_line_without_a_newline_survives() {
        let text = "# mx:if A\nx\n# mx:endif\ntail";
        assert_eq!(apply_conditionals(text, &HashMap::new()), "tail");
    }
}
