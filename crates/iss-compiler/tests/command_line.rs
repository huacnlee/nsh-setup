//! Compares `ISCC` with what the original's does for the same command lines. See tests/differential/README.md.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use differential::{shorten_command, write_compiler_dir};

/// The lines whose results differ on purpose, or because this is not Windows.
fn differs(line: &str) -> bool {
    let version = line.starts_with("--version");
    // The system's directory is a variable, and paths of a command line are those of the system.
    let unix = line.contains("/$v+")
        || [r".\sub\..\a.iss /O-", r"sub\c.iss /O-", r"nope\a.iss /O-"].contains(&line);
    // Wine denies access to the root of a drive, and Windows does not find it. `ISCC` says what the system does.
    let is_root = line == "/ /O-";
    version || !cfg!(windows) && unix || cfg!(windows) && is_root
}

/// Splits a line, whose quotes only start or end a part with spaces.
fn split(line: &str) -> Vec<String> {
    let mut quoted = false;
    line.split(|c| {
        quoted ^= c == '"';
        c == ' ' && !quoted
    })
    .filter(|arg| !arg.is_empty())
    .map(|arg| arg.replace('"', ""))
    .collect()
}

fn copy_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let (from, to) = {
            let entry = entry.unwrap();
            (entry.path(), to.join(entry.file_name()))
        };
        if from.is_dir() {
            copy_files(&from, &to);
        } else {
            fs::copy(from, to).unwrap();
        }
    }
}

/// Whether a line is part of the banner, which is another one than the original's.
fn is_banner(line: &str) -> bool {
    ["Inno Setup", "Portions", "Copyright", "https:"]
        .iter()
        .any(|text| line.contains(text))
}

/// Runs a line, and returns the result in the form that `command_line.sh` writes.
fn run(line: &str, compiler_dir: &Path, dir: &Path) -> String {
    let (line, input) = match line.strip_prefix('<') {
        Some(line) => (line, fs::File::open(dir.join("a.iss")).unwrap().into()),
        None => (line, Stdio::null()),
    };
    let output = Command::new(env!("CARGO_BIN_EXE_ISCC"))
        .args(split(line))
        .current_dir(dir)
        .env("NSH_SETUP_DIR", compiler_dir)
        .stdin(input)
        .output()
        .unwrap();
    let mut out = format!("exit {}\n", output.status.code().unwrap());
    let names = [(dir, "<dir>"), (compiler_dir, "<compiler>")].map(|(dir, name)| {
        let dir = dir.to_str().unwrap();
        (dir.replace('/', "\\"), dir.to_owned(), name)
    });
    let mut add = |mark: &str, line: &str| {
        let mut line = line.replace("\\\\", "\\");
        for (windows, unix, name) in &names {
            line = line.replace(windows, name).replace(unix, name);
        }
        // The original ran in Wine, whose words for these errors are others than those of Windows.
        line = line.replace(
            "The system cannot find the file specified.",
            "File not found.",
        );
        line = line.replace(
            "The system cannot find the path specified.",
            "Path not found.",
        );
        if !cfg!(windows) {
            line = line.replace("r>/", "r>\\");
        }
        line = line.replace("Access is denied.", "Access denied.");
        out.push_str(format!("{mark} {line}").trim_end());
        out.push('\n');
    };
    for line in String::from_utf8(output.stderr).unwrap().lines() {
        add("!", line);
    }
    let text = String::from_utf8(output.stdout).unwrap();
    let mut in_banner = text.contains("Copyright");
    for line in text.lines() {
        if line.starts_with("Compiler engine version") {
            in_banner = false;
            add(">", "Compiler engine version");
        } else if let Some((start, end)) = line
            .split_once('(')
            .filter(|(_, end)| line.starts_with("Successful compile") && end.contains(" sec)"))
        {
            let (_, end) = end.split_once(" sec)").unwrap();
            add(">", &format!("{start}(T sec){end}"));
        } else if !in_banner || !is_banner(line) {
            add(">", line);
        }
    }
    out
}

#[test]
fn the_command_does_what_the_original_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/differential");
    let lines = fs::read_to_string(root.join("command_line.txt")).unwrap();
    let lines: Vec<&str> = lines
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let expected = fs::read_to_string(root.join("command_line_expected.txt")).unwrap();
    let expected: Vec<&str> = expected.lines().collect();
    assert_eq!(lines.len(), expected.len());

    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("command_line");
    let compiler_dir = work.join("compiler");
    write_compiler_dir(&compiler_dir).unwrap();
    let mut failures = Vec::new();
    for (line, expected) in lines.iter().zip(expected) {
        // These need the programs of the compiler.
        if line.contains('!') || differs(line) {
            continue;
        }
        let dir = work.join("files");
        let _ = fs::remove_dir_all(&dir);
        copy_files(&root.join("command_line"), &dir);
        let result = run(line, &compiler_dir, &dir);
        if shorten_command(&result) != expected {
            failures.push(format!("{line}\n  original: {expected}\n{result}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
