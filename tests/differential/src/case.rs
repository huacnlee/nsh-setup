//! The files with cases.
//!
//! A case starts with a line `== name`, and its script follows. Four lines go before it, which give the directives that
//! every script needs, so the first line of the case is line 5. Lines that start with `-- ` are not part of the script:
//!
//! - `-- raw`: the script has all of its lines.
//! - `-- each`: the lines up to the next line of this kind each make a case of their own, in which they replace `@@`. In
//!   them, `\n` is a line break.
//! - `-- across`: a second list like this, for `%%`. Each of its lines is combined with each of the first list.
//! - `-- file NAME`: the lines that follow are a file beside the script.
//! - `-- hex NAME`: the same, for a file whose bytes are written as hexadecimal numbers.
//! - `-- script`: ends one of the lists above.
//! - `-- option NAME=VALUE`: an option for the compiler. `\1` is the character that ends an item of a list.
//! - `-- mutate`: makes many cases that each have one mistake in the section `[Code]`: a token is left out, is there
//!   twice, changes its place with the next one, or is another one.
//! - `-- preprocess`: stops after preprocessing. What it makes is recorded.
//! - `-- windows`: the result depends on Windows, so the case does not run on other systems.
//! - `-- original`: needs files of the original's compiler, so the case only runs beside those.

use std::{fs, io, path::Path};

const HEADER: &str = "[Setup]\nAppName=a\nAppVersion=1\nDefaultDirName={autopf}\\a\n";

/// A script with what belongs to it.
#[derive(Clone, Debug, Default)]
pub struct Case {
    /// The name, with the number of the variant if it has any.
    pub name: String,
    /// The script.
    pub script: String,
    /// The options for the compiler, by their names in its DLL.
    pub options: Vec<(String, String)>,
    /// The files beside the script.
    pub files: Vec<(String, Vec<u8>)>,
    /// Whether what the preprocessor makes is the result.
    pub preprocess: bool,
    /// Whether the case only runs on Windows.
    pub windows: bool,
    /// Whether the case needs the original's files.
    pub original: bool,
}

/// Where the lines go that are read next.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Target {
    Script,
    Variants,
    Across,
    File,
    Hex,
}

/// Reads the cases of all files in a directory, in the order of their names.
///
/// # Errors
///
/// Fails when a file cannot be read, or is not valid.
pub fn cases(dir: &Path) -> io::Result<Vec<Case>> {
    let mut files: Vec<_> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    files.sort();
    let mut cases = Vec::new();
    for file in files {
        let prefix = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let text = fs::read_to_string(&file)?;
        for part in text.split("\n== ").skip(1) {
            let (name, body) = part.split_once('\n').unwrap_or((part, ""));
            read(&format!("{prefix}/{}", name.trim()), body, &mut cases)
                .map_err(|error| io::Error::other(format!("{prefix}/{name}: {error}")))?;
        }
    }
    Ok(cases)
}

fn read(name: &str, body: &str, cases: &mut Vec<Case>) -> Result<(), String> {
    let mut case = Case {
        name: name.to_owned(),
        script: HEADER.to_owned(),
        options: vec![("Output".to_owned(), "no".to_owned())],
        ..Case::default()
    };
    let mut variants = Vec::new();
    let mut across = Vec::new();
    let mut target = Target::Script;
    let mut mutate = false;
    for line in body.lines() {
        let Some(command) = line.strip_prefix("-- ") else {
            match target {
                Target::Script => {
                    case.script.push_str(line);
                    case.script.push('\n');
                }
                Target::Variants => variants.push(line.replace("\\n", "\n")),
                Target::Across => across.push(line.replace("\\n", "\n")),
                Target::File => {
                    let (_, data) = case.files.last_mut().ok_or("no file")?;
                    data.extend(line.bytes().chain(*b"\n"));
                }
                Target::Hex => {
                    let (_, data) = case.files.last_mut().ok_or("no file")?;
                    for byte in line.split_whitespace() {
                        data.push(u8::from_str_radix(byte, 16).map_err(|error| error.to_string())?);
                    }
                }
            }
            continue;
        };
        let (command, argument) = command.split_once(' ').unwrap_or((command, ""));
        match command {
            "raw" => case.script.clear(),
            "each" => target = Target::Variants,
            "across" => target = Target::Across,
            "script" => target = Target::Script,
            "file" | "hex" => {
                target = if command == "file" {
                    Target::File
                } else {
                    Target::Hex
                };
                case.files.push((argument.to_owned(), Vec::new()));
            }
            "option" => {
                let (name, value) = argument
                    .split_once('=')
                    .ok_or("an option without a value")?;
                case.options
                    .retain(|(other, _)| other != name || name.starts_with("SignTool"));
                case.options
                    .push((name.to_owned(), value.replace("\\1", "\u{1}")));
            }
            "preprocess" => {
                case.preprocess = true;
                case.options
                    .push(("PreprocessOnly".to_owned(), "yes".to_owned()));
            }
            "mutate" => mutate = true,
            "windows" => case.windows = true,
            "original" => case.original = true,
            _ => return Err(format!("unknown command {command}")),
        }
    }
    if mutate {
        let (start, code) = case
            .script
            .split_once("[Code]\n")
            .ok_or("no section to change")?;
        let variants = mutations(code)
            .into_iter()
            .enumerate()
            .map(|(number, code)| Case {
                name: format!("{name}#{}", number + 1),
                script: format!("{start}[Code]\n{code}"),
                ..case.clone()
            });
        cases.extend(variants);
        return Ok(());
    }
    if variants.is_empty() && across.is_empty() {
        cases.push(case);
        return Ok(());
    }
    // A list that is not there leaves its mark as it is.
    if variants.is_empty() {
        variants.push("@@".to_owned());
    }
    if across.is_empty() {
        across.push("%%".to_owned());
    }
    let mut number = 0;
    for variant in &variants {
        for other in &across {
            number += 1;
            cases.push(case.variant(number, variant, other));
        }
    }
    Ok(())
}

/// The texts that have one mistake each.
fn mutations(code: &str) -> Vec<String> {
    let tokens = tokens(code);
    let mut texts = Vec::new();
    for (index, &(start, end)) in tokens.iter().enumerate() {
        let token = &code[start..end];
        let mut replace = |end: usize, by: &str| {
            texts.push(format!("{}{by}{}", &code[..start], &code[end..]));
        };
        replace(end, "");
        replace(end, &format!("{token} {token}"));
        for other in ["x", "1", ";", "(", "begin", "end", "'"] {
            if other != token {
                replace(end, other);
            }
        }
        if let Some(&(next, next_end)) = tokens.get(index + 1) {
            replace(
                next_end,
                &format!("{}{}{token}", &code[next..next_end], &code[end..next]),
            );
        }
    }
    texts
}

/// Where the tokens of a script are. Comments count as space.
fn tokens(code: &str) -> Vec<(usize, usize)> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(first) = code[at..].chars().next() {
        let rest = &code[at..];
        let len = if first.is_alphanumeric() || "_#$".contains(first) {
            rest.char_indices()
                .skip(1)
                .find(|(_, char)| !char.is_alphanumeric() && *char != '_')
                .map_or(rest.len(), |(at, _)| at)
        } else if first == '\'' {
            rest[1..].find('\'').map_or(rest.len(), |at| at + 2)
        } else if first == '{' {
            rest.find('}').map_or(rest.len(), |at| at + 1)
        } else if [":=", "<>", "<=", ">=", ".."]
            .iter()
            .any(|token| rest.starts_with(token))
        {
            2
        } else {
            first.len_utf8()
        };
        if !first.is_whitespace() && first != '{' {
            tokens.push((at, at + len));
        }
        at += len;
    }
    tokens
}

impl Case {
    /// The case with the marks replaced by a line of each list.
    fn variant(&self, number: usize, variant: &str, other: &str) -> Self {
        let fill = |text: &str| text.replace("%%", other).replace("@@", variant);
        let mut case = self.clone();
        case.name = format!("{}#{number}", self.name);
        case.script = fill(&self.script);
        for (_, value) in &mut case.options {
            *value = fill(value);
        }
        for (_, data) in &mut case.files {
            if let Ok(text) = std::str::from_utf8(data) {
                *data = fill(text).into_bytes();
            }
        }
        case
    }

    /// Writes the files of the case into a new directory.
    ///
    /// # Errors
    ///
    /// Fails when a file cannot be written.
    pub fn write_files(&self, dir: &Path) -> io::Result<()> {
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir)?;
        for (name, data) in &self.files {
            let file = dir.join(name);
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(file, data)?;
        }
        Ok(())
    }
}
