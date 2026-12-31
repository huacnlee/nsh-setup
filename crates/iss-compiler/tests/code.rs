//! The `[Code]` section as a part of a script.

use std::{env, fs, path::PathBuf, process};

use iss::message_ids::MESSAGE_NAMES;
use iss_compiler::{CompileError, Host, Options, Position, compile};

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

/// A compiler directory that is removed after the test.
struct Directory(PathBuf);

impl Directory {
    fn new(test: &str) -> Self {
        let directory = env::temp_dir().join(format!("nsh-setup-{test}-{}", process::id()));
        fs::create_dir_all(&directory).unwrap();
        let mut messages =
            "[LangOptions]\nLanguageName=English\nLanguageID=$0409\nLanguageCodePage=0\n[Messages]\n".to_owned();
        for name in MESSAGE_NAMES {
            messages.push_str(&format!("{name}=text\n"));
        }
        fs::write(directory.join("Default.isl"), messages).unwrap();
        Self(directory)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Compiles entries and code, without output. The first of the lines is line 4. Returns the warnings.
fn run(test: &str, lines: &str) -> Result<Vec<String>, (String, u32)> {
    let directory = Directory::new(test);
    let mut options = Options::default();
    options.compiler_dir = directory.0.to_string_lossy().into_owned();
    options.source_dir.clone_from(&options.compiler_dir);
    options.output = Some(false);
    options.script = format!("[Setup]\nAppName=a\nAppVersion=1\n{lines}");
    let mut log = Log::default();
    match compile(options, &mut log).result {
        Ok(_) => Ok(log.0),
        Err(CompileError::Failed {
            message,
            position: Position { line, .. },
        }) => Err((message, line)),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn finds_support_functions_without_code() {
    run(
        "support",
        "CreateAppDir=no\n[Run]\nFilename: a; Check: Is64BitInstallMode and not IsAdmin\n",
    )
    .unwrap();
}

#[test]
fn reports_missing_functions_where_they_are_used() {
    let entry = "CreateAppDir=no\n[Run]\nFilename: a; Check: Missing\n";
    let missing = "Required function or procedure 'Missing' not found.";
    assert_eq!(run("missing1", entry).unwrap_err(), (missing.to_owned(), 6));
    let code = format!("{entry}[Code]\nfunction Other: Boolean;\nbegin\n  Result := True;\nend;\n");
    assert_eq!(run("missing2", &code).unwrap_err(), (missing.to_owned(), 6));
    let procedure = format!("{entry}[Code]\nprocedure Missing;\nbegin\nend;\n");
    let invalid = "Column 11:\r\nInvalid prototype for 'Missing'.";
    assert_eq!(
        run("prototype", &procedure).unwrap_err(),
        (invalid.to_owned(), 8)
    );
}

#[test]
fn reports_errors_at_the_line_of_the_script() {
    let code = "CreateAppDir=no\n[Code]\nprocedure InitializeWizard;\nbegin\n  Nope;\nend;\n";
    let (message, line) = run("error", code).unwrap_err();
    assert_eq!(
        (message.as_str(), line),
        ("Column 3:\r\nUnknown identifier 'Nope'.", 8)
    );
}

#[test]
fn warns_unless_a_line_says_not_to() {
    let code = "CreateAppDir=no\n[Code]\nprocedure InitializeWizard;\nvar\n  Unused: Integer;\nbegin\nend;\n";
    let warnings = run("warn", code).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 8, Column 3: [Hint]")),
        "{warnings:?}"
    );
    let quiet = run("quiet", &code.replace("Integer;", "Integer; {$nowarn}")).unwrap();
    assert!(!quiet.iter().any(|w| w.contains("[Hint]")), "{quiet:?}");
}

#[test]
fn refuses_the_old_name_of_an_event() {
    let code = "CreateAppDir=no\n[Code]\nfunction SkipCurPage(I: Integer): Boolean;\nbegin\n  Result := False;\nend;\n";
    let (message, _) = run("skip", code).unwrap_err();
    assert!(
        message.contains("SkipCurPage") && message.contains("ShouldSkipPage"),
        "{message}"
    );
}
