//! The message files that come with the compiler.

use std::{collections::BTreeMap, fs, path::PathBuf};

use iss_compiler::{CompileError, Host, Options, compile};

/// The translations written for NSH Setup. The others are unaltered copies.
const OWN: [&str; 4] = ["Hindi", "Indonesian", "Persian", "Vietnamese"];

/// The messages whose mnemonics are on the screen together.
const TOGETHER: [&[&str]; 13] = [
    &[
        "ButtonBack",
        "ButtonNext",
        "LicenseAccepted",
        "LicenseNotAccepted",
    ],
    &["ButtonBack", "ButtonNext", "PasswordEditLabel"],
    &[
        "ButtonBack",
        "ButtonNext",
        "UserInfoName",
        "UserInfoOrg",
        "UserInfoSerial",
    ],
    &[
        "ButtonBack",
        "ButtonNext",
        "ButtonWizardBrowse",
        "NoProgramGroupCheck2",
    ],
    &[
        "ButtonBack",
        "ButtonNext",
        "CloseApplications",
        "DontCloseApplications",
    ],
    &["ButtonBack", "ButtonInstall"],
    &["ButtonFinish", "YesRadio", "NoRadio"],
    &["ButtonYes", "ButtonYesToAll", "ButtonNo", "ButtonNoToAll"],
    &["ButtonBrowse", "PathLabel"],
    &[
        "PrivilegesRequiredOverrideAllUsers",
        "PrivilegesRequiredOverrideCurrentUser",
    ],
    &[
        "AbortRetryIgnoreRetry",
        "FileAbortRetryIgnoreSkipNotRecommended",
        "FileAbortRetryIgnoreIgnoreNotRecommended",
    ],
    &[
        "ExistingFileReadOnlyRetry",
        "ExistingFileReadOnlyKeepExisting",
    ],
    &[
        "FileExistsOverwriteExisting",
        "FileExistsKeepExisting",
        "FileExistsOverwriteOrKeepAll",
    ],
];

#[derive(Default)]
struct Log(Vec<String>);

impl Host for Log {
    fn status(&mut self, message: &str, warning: bool) -> bool {
        if warning {
            self.0.push(message.to_owned());
        }
        true
    }
}

fn files() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../files")
}

/// The messages of a file by name.
fn messages(file: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(files().join(file)).unwrap();
    text.lines()
        .skip_while(|line| *line != "[Messages]")
        .filter(|line| !line.starts_with(';'))
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// The arguments, line breaks and names in brackets of a message, sorted.
fn placeholders(text: &str) -> Vec<&str> {
    let mut found: Vec<_> = text
        .match_indices('%')
        .filter_map(|(at, _)| text.get(at..at + 2))
        .chain(
            ["[name]", "[name/ver]", "[gb]", "[mb]"]
                .iter()
                .flat_map(|name| text.matches(name)),
        )
        .collect();
    found.sort_unstable();
    found
}

fn mnemonic(text: &str) -> Option<String> {
    let (_, rest) = text.split_once('&')?;
    rest.chars().next().map(|c| c.to_lowercase().collect())
}

#[test]
fn every_language_compiles_without_warnings() {
    let mut script = "[Setup]\nAppName=a\nAppVersion=1\nDefaultDirName=a\n[Languages]\n".to_owned();
    let mut count = 0;
    for entry in fs::read_dir(files().join("Languages")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap();
        script.push_str(&format!(
            "Name: {name}; MessagesFile: \"compiler:Languages\\{name}.isl\"\n"
        ));
        count += 1;
    }
    assert!(count >= 38, "only {count} languages");
    let mut options = Options::default();
    options.compiler_dir = files().to_string_lossy().into_owned();
    options.source_dir.clone_from(&options.compiler_dir);
    options.output = Some(false);
    options.script = script;
    let mut log = Log::default();
    match compile(options, &mut log).result {
        Ok(_) => assert_eq!(log.0, Vec::<String>::new()),
        Err(CompileError::Failed { message, .. }) => panic!("{message}"),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn own_translations_keep_what_the_english_messages_hold() {
    let english = messages("Default.isl");
    let mut wrong = Vec::new();
    for language in OWN {
        let own = messages(&format!("Languages/{language}.isl"));
        assert!(
            own.keys().eq(english.keys()),
            "{language}: other names than in Default.isl"
        );
        for (name, text) in &english {
            let translated = &own[name];
            let same = placeholders(text) == placeholders(translated)
                && text.is_empty() == translated.is_empty()
                && text.contains('&') == translated.contains('&')
                && text.ends_with("...") == translated.ends_with("...")
                && text.ends_with(':') == translated.ends_with(':')
                && text.ends_with('?') == translated.ends_with(['?', '؟'])
                && (text.ends_with('.') && !text.ends_with("..."))
                    == (translated.ends_with(['.', '।']) && !translated.ends_with("..."));
            if !same {
                wrong.push(format!("{language}: {name}={translated}"));
            }
        }
        for group in TOGETHER {
            let mut used = BTreeMap::new();
            for name in group {
                let key = mnemonic(&own[*name]).unwrap();
                if let Some(other) = used.insert(key, name) {
                    wrong.push(format!("{language}: {other} and {name} have one mnemonic"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
