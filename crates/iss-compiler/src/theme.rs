//! `WizardStyleFile` with a theme in JSON, which the original does not have. `style` makes themes of VCL styles.
//!
//! A theme has the format of `theme.json` in apps made with NSH: `cssVars`, with the sections `theme`, `light` and
//! `dark`. It names tokens of nsh-ui, and only those that it changes.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

/// Every token of nsh-ui, at its default.
const DEFAULT: &str = include_str!("../../../files/Themes/default.json");

/// The theme of the windows, which that of an author goes over.
const OWN: &str = include_str!("../../../theme.json");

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

/// Every token with the value that the windows give it, or else its default.
fn base() -> Result<Value, String> {
    let read = |text| serde_json::from_str::<Value>(text).map_err(|error| error.to_string());
    let (mut base, own) = (read(DEFAULT)?, read(OWN)?);
    put_over(&mut base, &own);
    Ok(base)
}

/// Puts the values of a theme over those of another one.
fn put_over(base: &mut Value, theme: &Value) {
    for name in SECTIONS {
        for (token, value) in section(theme, name).into_iter().flatten() {
            base["cssVars"][name][token] = value.clone();
        }
    }
}

/// Checks a theme, and completes it. Whatever is wrong is an error here, so that nobody gets an installer with it.
pub(crate) fn read(data: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(data).map_err(|_| "it is not UTF-8".to_owned())?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let theme: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if let Some(name) = SECTIONS.iter().find(|name| theme.get(name).is_some()) {
        return Err(format!("\"{name}\" belongs into \"cssVars\""));
    }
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
    if let Some(name) = variables
        .iter()
        .find_map(|(name, tokens)| (!tokens.is_object()).then_some(name))
    {
        return Err(format!("\"{name}\" is not an object"));
    }
    let base = base()?;
    let known: BTreeSet<&String> = sections(&base).flat_map(Map::keys).collect();
    // A theme can have variables of its own, for its other values.
    let named: BTreeSet<&str> = sections(&theme)
        .flat_map(Map::values)
        .flat_map(names_in)
        .collect();
    if let Some(name) = sections(&theme)
        .flat_map(Map::keys)
        .find(|name| !known.contains(name) && !named.contains(name.as_str()))
    {
        return Err(format!(
            "\"{name}\" is no token. Themes\\default.json lists them all"
        ));
    }
    let mut result = json!({ "cssVars": variables });
    complete(&mut result, &base);
    check(&theme, &result, &base)?;
    finish(&result.to_string())
}

/// Completes a theme from any source, and makes sure that the windows can take it.
pub(crate) fn finish(theme: &str) -> Result<String, String> {
    let mut theme: Value = serde_json::from_str(theme).map_err(|error| error.to_string())?;
    let mut own: Value = serde_json::from_str(OWN).map_err(|error| error.to_string())?;
    let base = base()?;
    complete(&mut theme, &base);
    add_named(&mut theme, &own, &base);
    // They refuse a theme with a value that NSH cannot read, such as two tokens that name each other.
    put_over(&mut own, &theme);
    let (_, refused) =
        nsh_base::Theme::from_json_lenient(&own.to_string()).map_err(|error| error.to_string())?;
    match refused.is_empty() {
        true => Ok(theme.to_string()),
        false => Err(refused.join(", ")),
    }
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

/// The names of the tokens in a value, such as `a` in `var(--a)`.
fn names_in(value: &Value) -> impl Iterator<Item = &str> {
    let parts = value.as_str().unwrap_or_default().split("var(--").skip(1);
    parts.filter_map(|part| part.split([')', ',']).next().map(str::trim))
}

/// Adds the defaults of tokens that only the values of a theme name. The windows know those of their own theme alone.
fn add_named(theme: &mut Value, own: &Value, default: &Value) {
    loop {
        let missing: BTreeSet<String> = sections(theme)
            .flat_map(Map::values)
            .flat_map(names_in)
            .filter(|name| {
                let has = |theme| sections(theme).any(|section| section.contains_key(*name));
                !has(theme) && !has(own) && has(default)
            })
            .map(str::to_owned)
            .collect();
        if missing.is_empty() {
            return;
        }
        for name in missing {
            for part in SECTIONS {
                if let Some(value) = section(default, part).and_then(|section| section.get(&name)) {
                    theme["cssVars"][part][&name] = value.clone();
                }
            }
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
    put_over(&mut values, complete);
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

        let short = read(r##"{"brand":"#e11d48","primary":"var(--brand)"}"##).unwrap();
        assert!(!short.contains("\"name\""));

        // The other appearance keeps the default.
        let theme: Value = serde_json::from_str(&short).unwrap();
        assert_eq!(theme["cssVars"]["dark"]["primary"], "#e6edf3");

        let error = read(r#"{"primary":"no color"}"#).unwrap_err();
        assert_eq!(error, r#""primary" cannot be "no color""#);
        assert!(read(r##"{"radius":"#fff"}"##).is_err());
        let error = read(r##"{"primry":"#fff"}"##).unwrap_err();
        assert!(error.starts_with(r#""primry" is no token"#), "{error}");
        assert!(
            read(r#"{"field":"12px"}"#).is_err(),
            "a token of the windows alone"
        );
        assert!(read(r#"{"primary":"var(--nothing)"}"#).is_err());
        assert!(super::read(br##"{"cssVars":{},"light":{"primary":"#fff"}}"##).is_err());
        assert!(super::read(br#"{"cssVars":{"light":[]}}"#).is_err());
        assert!(super::read(b"{}").is_err());
        assert!(super::read(br#"{"cssVars":{"night":{}}}"#).is_err());
        assert!(super::read(DEFAULT.as_bytes()).is_ok());
    }

    #[test]
    fn each_token_can_be_set_for_one_appearance() {
        let default: Value = serde_json::from_str(DEFAULT).unwrap();
        let own: Value = serde_json::from_str(OWN).unwrap();
        for appearance in ["light", "dark"] {
            let tokens = section(&default, appearance).into_iter().flatten();
            for (token, _) in tokens.chain(section(&own, appearance).into_iter().flatten()) {
                let theme = json!({ "cssVars": { appearance: { token: "#2a2a2d" } } });
                let result = super::read(theme.to_string().as_bytes());
                assert!(result.is_ok(), "{appearance} {token}: {result:?}");
            }
        }
    }

    #[test]
    fn tokens_that_name_each_other_are_an_error() {
        // The windows have a `popover-border` that names `menu-border`.
        let theme = r#"{"cssVars":{"dark":{"menu-border":"var(--popover-border)"}}}"#;
        let error = super::read(theme.as_bytes()).unwrap_err();
        assert!(error.contains("border"), "{error}");
    }

    #[test]
    fn the_windows_take_each_built_in_style() {
        for name in ["polar", "slate", "stellar", "zircon"] {
            for is_dark in [false, true] {
                let tokens = crate::style::built_in(name, is_dark).unwrap();
                let result = finish(&with("", is_dark, tokens));
                assert!(result.is_ok(), "{name} {is_dark}: {result:?}");
            }
        }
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
