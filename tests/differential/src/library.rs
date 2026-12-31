//! Runs cases with the library of our compiler.

use std::{io, path::Path};

use iss_compiler::{CompileError, Host, Options, SignTool, compile};

use crate::{Case, Outcome, Report};

#[derive(Default)]
struct Log(Vec<(String, bool)>);

impl Host for Log {
    fn status(&mut self, message: &str, warning: bool) -> bool {
        self.0.push((message.to_owned(), warning));
        true
    }
}

/// Compiles a case in a directory that is created for it.
///
/// # Errors
///
/// Fails when the files of the case cannot be written.
pub fn run(case: &Case, compiler_dir: &Path, dir: &Path) -> io::Result<Report> {
    case.write_files(dir)?;
    let mut options = Options::default();
    options.compiler_dir = compiler_dir.to_string_lossy().into_owned();
    options.source_dir = dir.to_string_lossy().into_owned();
    options.script.clone_from(&case.script);
    for (name, value) in &case.options {
        let is_on = value == "yes";
        match name.as_str() {
            "Output" => options.output = Some(is_on),
            "OutputDir" => options.output_dir = Some(value.clone()),
            "OutputBaseFilename" => options.output_base_filename = Some(value.clone()),
            "NoCompression" => options.no_compression = is_on,
            "NoSigning" => options.no_signing = is_on,
            "NoSignCheck" => options.no_sign_check = is_on,
            "PreprocessOnly" => options.preprocess_only = is_on,
            _ if name
                .get(..5)
                .is_some_and(|start| start.eq_ignore_ascii_case("ISPP:")) =>
            {
                options
                    .preprocessor_options
                    .push((name.clone(), value.clone()));
            }
            _ => match name.strip_prefix("SignTool-") {
                Some(tool) => options.sign_tools.push(SignTool {
                    name: tool.to_owned(),
                    command: value.clone(),
                }),
                None => {
                    return Ok(Report {
                        name: case.name.clone(),
                        log: Vec::new(),
                        preprocessed: String::new(),
                        included: Vec::new(),
                        outcome: Outcome::Refused(1),
                    });
                }
            },
        }
    }
    let mut log = Log::default();
    let outcome = compile(options, &mut log);
    let report = Report {
        name: case.name.clone(),
        log: log.0,
        preprocessed: outcome.preprocessed.unwrap_or_default(),
        included: outcome
            .included_files
            .into_iter()
            .map(|file| file.path)
            .collect(),
        outcome: match outcome.result {
            Ok(installer) => Outcome::Success(installer.unwrap_or_default()),
            Err(CompileError::Failed { message, position }) => Outcome::Error {
                message,
                file: position.file,
                line: position.line,
            },
            Err(CompileError::Aborted) => Outcome::Aborted,
        },
    };
    let _ = std::fs::remove_dir_all(dir);
    Ok(report.normalize(&compiler_dir.to_string_lossy(), &dir.to_string_lossy()))
}
