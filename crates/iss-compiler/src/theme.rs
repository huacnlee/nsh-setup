//! `WizardStyleFile` with a theme in JSON, which the original does not have. `style` makes themes of VCL styles.
//!
//! A theme has the format of `theme.json` in apps made with NSH: `cssVars`, with the sections `theme`, `light` and
//! `dark`. It names tokens of nsh-ui, and only those that it changes.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

/// Every token of nsh-ui, at its default.
const DEFAULT: &str = include_str!("../../../files/Themes/default.json");

const SECTIONS: [&str; 3] = ["theme", "light", "dark"];

/// Whether a file for a style is a theme.
pub(crate) fn is_theme(file: &str) -> bool {
    let start = file.len().saturating_sub(".json".len());
    file.get(start..)
        .is_some_and(|end| end.eq_ignore_ascii_case(".json"))
}

/// The sections of a theme that has them.
fn sections(theme: &Value) -> impl Iterator<Item = &Map<String, Value>> {
    SECTIONS
        .iter()
        .filter_map(|name| theme.get("cssVars")?.get(name)?.as_object())
}

fn section<'a>(theme: &'a Value, name: &str) -> Option<&'a Map<String, Value>> {
    theme.get("cssVars")?.get(name)?.as_object()
}

/// Checks a theme, and completes it. Returns it with the names in it that change nothing.
pub(crate) fn read(data: &[u8]) -> Result<(String, Vec<String>), String> {
    let text = std::str::from_utf8(data).map_err(|_| "it is not UTF-8".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let theme: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let Some(variables) = theme.get("cssVars").and_then(Value::as_object) else {
        return Err("it has no object \"cssVars\"".to_owned());
    };
    if let Some(name) = variables
        .keys()
        .find(|name| !SECTIONS.contains(&name.as_str()))
    {
        return Err(format!(
            "\"cssVars\" has \"{name}\", and can have \"theme\", \"light\" and \"dark\""
        ));
    }
    let default: Value = serde_json::from_str(DEFAULT).map_err(|error| error.to_string())?;
    let mut result = json!({ "cssVars": variables });
    complete(&mut result, &default);
    check(&theme, &result, &default)?;

    let result = result.to_string();
    let known: BTreeSet<&String> = sections(&default).flat_map(Map::keys).collect();
    let names: BTreeSet<&String> = sections(&theme).flat_map(Map::keys).collect();
    let unknown = names
        .into_iter()
        .filter(|name| !known.contains(name) && *name != "font-sans")
        // A theme can have variables of its own, for its other values.
        .filter(|name| !result.contains(&format!("var(--{name}")))
        .cloned()
        .collect();
    Ok((result, unknown))
}

/// Puts tokens for one of light and dark over those of a theme, which may be an empty text.
pub(crate) fn with(theme: &str, is_dark: bool, tokens: Map<String, Value>) -> String {
    let mut theme = serde_json::from_str(theme).unwrap_or_else(|_| json!({ "cssVars": {} }));
    let section = if is_dark { "dark" } else { "light" };
    for (name, value) in tokens {
        theme["cssVars"][section][name] = value;
    }
    theme.to_string()
}

/// Gives a token that only one of `light` and `dark` sets its default in the other. NSH would take the light value for
/// both, and a dark window would have the background of a light one.
fn complete(theme: &mut Value, default: &Value) {
    for (from, to) in [("light", "dark"), ("dark", "light")] {
        let missing: Vec<(String, Value)> = section(theme, from)
            .into_iter()
            .flat_map(Map::keys)
            .filter(|name| section(theme, to).is_none_or(|section| !section.contains_key(*name)))
            .filter_map(|name| Some((name.clone(), section(default, to)?.get(name)?.clone())))
            .collect();
        for (name, value) in missing {
            theme["cssVars"][to][name] = value;
        }
    }
}

/// Checks that each token has a value of its kind: a color, or a number.
fn check(theme: &Value, complete: &Value, default: &Value) -> Result<(), String> {
    let read = |theme: &Value| {
        nsh_base::Theme::from_json(&theme.to_string()).map_err(|error| error.to_string())
    };
    let kinds = read(default)?;
    // NSH leaves out what it cannot read. So each value is read a second time, under a name that has no default.
    let mut values = default.clone();
    for name in SECTIONS {
        for (token, value) in section(complete, name).into_iter().flatten() {
            values["cssVars"][name][token] = value.clone();
        }
    }
    let mut checks = Vec::new();
    for name in SECTIONS {
        for (token, value) in section(theme, name).into_iter().flatten() {
            let check = format!("nsh-setup-check-{}", checks.len());
            values["cssVars"]["theme"][&check] = value.clone();
            checks.push((token, value, check));
        }
    }
    let values = read(&values)?;
    for (token, value, check) in checks {
        let is_wrong = (kinds.color(token).is_some() && values.color(&check).is_none())
            || (kinds.number(token).is_some() && values.number(&check).is_none());
        if is_wrong {
            return Err(format!("\"{token}\" cannot be {value}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_is_checked() {
        let of = |light: &str| format!(r#"{{"name":"x","cssVars":{{"light":{light}}}}}"#);
        let read = |light: &str| super::read(of(light).as_bytes());

        let (short, unknown) =
            read(r##"{"brand":"#e11d48","primary":"var(--brand)","primry":"#fff"}"##).unwrap();
        assert!(!short.contains("\"name\""));
        assert_eq!(unknown, ["primry"]);

        // The other appearance keeps the default.
        let theme: Value = serde_json::from_str(&short).unwrap();
        assert_eq!(theme["cssVars"]["dark"]["primary"], "#e6edf3");

        let error = read(r#"{"primary":"no color"}"#).unwrap_err();
        assert_eq!(error, r#""primary" cannot be "no color""#);
        assert!(read(r##"{"radius":"#fff"}"##).is_err());
        assert!(super::read(b"{}").is_err());
        assert!(super::read(br#"{"cssVars":{"night":{}}}"#).is_err());
        assert!(super::read(DEFAULT.as_bytes()).unwrap().1.is_empty());
    }

    #[test]
    fn a_style_goes_over_a_theme() {
        let tokens = |color: &str| Map::from_iter([("background".to_owned(), color.into())]);
        let light = with("", false, tokens("#ffffff"));
        assert_eq!(light, r##"{"cssVars":{"light":{"background":"#ffffff"}}}"##);
        let both: Value = serde_json::from_str(&with(&light, true, tokens("#000000"))).unwrap();
        assert_eq!(both["cssVars"]["light"]["background"], "#ffffff");
        assert_eq!(both["cssVars"]["dark"]["background"], "#000000");
    }

    #[test]
    fn themes_have_an_extension() {
        assert!(is_theme("Theme.JSON"));
        assert!(!is_theme("style.vsf"));
        assert!(!is_theme("é.js"));
    }
}
