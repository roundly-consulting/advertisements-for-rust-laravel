//! The text ad's attribute bag: the defaults (`class`, `style`, `data-advertisement`) merged with
//! the caller's attributes as Blade's `ComponentAttributeBag::merge` does (`class` and `style`
//! appended, anything else wins, every value escaped as PHP's `e()`), and rendered as
//! `key="value"` pairs.

/// PHP's `e()` (`htmlspecialchars` with `ENT_QUOTES`, double-encoding).
pub(crate) fn escape(text: &str) -> String {
    let mut markup = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => markup.push_str("&amp;"),
            '<' => markup.push_str("&lt;"),
            '>' => markup.push_str("&gt;"),
            '"' => markup.push_str("&quot;"),
            '\'' => markup.push_str("&#039;"),
            other => markup.push(other),
        }
    }
    markup
}

/// PHP's falsy strings, which `array_filter` drops.
fn falsy(value: &str) -> bool {
    value.is_empty() || value == "0"
}

fn finish(value: &str, cap: char) -> String {
    let trimmed = value.trim_end_matches(cap);
    format!("{trimmed}{cap}")
}

/// The merged attributes, in Blade's order: the defaults first (overridden in place), then the
/// caller's new `class`/`style`, then the caller's other new attributes.
pub(crate) fn merge(defaults: &[(&str, String)], given: &[(String, String)]) -> Vec<(String, String)> {
    let defaults: Vec<(String, String)> = defaults
        .iter()
        .map(|(key, value)| ((*key).to_owned(), escape(value)))
        .collect();
    let given: Vec<(String, String)> = given.iter().map(|(key, value)| (key.clone(), escape(value))).collect();
    let default_of = |key: &str| {
        defaults
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    };

    let mut merged: Vec<(String, String)> = Vec::new();
    for (key, value) in given.iter().filter(|(key, _)| key == "class" || key == "style") {
        let mut default = default_of(key).unwrap_or_default();
        let mut value = value.clone();
        if key == "style" {
            value = finish(&value, ';');
            if !default.is_empty() {
                default = finish(&default, ';');
            }
        }
        let mut parts: Vec<String> = Vec::new();
        for part in [default, value] {
            if !falsy(&part) && !parts.contains(&part) {
                parts.push(part);
            }
        }
        put(&mut merged, key, parts.join(" "));
    }
    for (key, value) in given.iter().filter(|(key, _)| key != "class" && key != "style") {
        put(&mut merged, key, value.clone());
    }

    let mut result = defaults;
    for (key, value) in merged {
        put(&mut result, &key, value);
    }
    result
}

fn put(list: &mut Vec<(String, String)>, key: &str, value: String) {
    match list.iter_mut().find(|(name, _)| name == key) {
        Some(entry) => entry.1 = value,
        None => list.push((key.to_owned(), value)),
    }
}

/// The attributes as markup (`class="a" id="b"`), values trimmed and `"` slashed as Blade does.
pub(crate) fn render(attributes: &[(String, String)]) -> String {
    attributes
        .iter()
        .map(|(key, value)| format!("{key}=\"{}\"", value.trim().replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn a_style_without_a_default_style_lands_before_other_attributes() {
        let merged = merge(
            &[("class", "a".to_owned()), ("data-x", "1".to_owned())],
            &pairs(&[("id", "i"), ("style", "color:red"), ("class", "a")]),
        );
        assert_eq!(render(&merged), r#"class="a" data-x="1" style="color:red;" id="i""#);
    }

    #[test]
    fn escaping_matches_php() {
        assert_eq!(escape(r"<a href='x'>&amp;"), "&lt;a href=&#039;x&#039;&gt;&amp;amp;");
        assert_eq!(finish("a;;", ';'), "a;");
    }
}
