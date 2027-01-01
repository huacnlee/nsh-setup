// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The programs of `[Run]`.

use setup_format::model::{Run, RunOptions, RunWait};
use setup_win::{
    files,
    process::{Command, Output, Wait},
};

use crate::{IS_64BIT, Result, app::Cx, log::Log};

/// Puts what a program writes into the log.
struct OutputLog<'a>(&'a mut Log);

impl Output for OutputLog<'_> {
    fn line(&mut self, text: &str, error: bool, first: bool) {
        if first && !error {
            self.0.write("Output:");
        }
        self.0.write(text);
    }
}

/// Gives what a program writes to a procedure of the script.
struct OutputEvent<'c, 'a> {
    cx: &'c mut Cx<'a>,
    name: &'c str,
    result: Result<()>,
}

impl Output for OutputEvent<'_, '_> {
    fn line(&mut self, text: &str, error: bool, first: bool) {
        if self.result.is_ok() {
            let arguments = [text.into(), error.into(), first.into()];
            self.result = self.cx.run_function(self.name, &arguments).map(drop);
        }
    }
}

impl Cx<'_> {
    /// Runs a program. An error is shown, and does not stop anything.
    pub fn run_program(&mut self, entry: &Run) {
        if let Err(error) = self.try_run_program(entry) {
            self.show_error(&error);
        }
    }

    fn try_run_program(&mut self, entry: &Run) -> Result<()> {
        let options = entry.options;
        self.log("-- Run entry --");
        self.log(match options.contains(RunOptions::RUN_AS_ORIGINAL_USER) {
            true => "Run as: Original user",
            false => "Run as: Current user",
        });
        let uses_shell = options.contains(RunOptions::SHELL_EXEC);
        self.log(match uses_shell {
            true => "Type: ShellExec",
            false => "Type: Exec",
        });
        let is_64bit = self.is_64bit(entry.bitness)?;
        let original = self.expand(&entry.filename)?;
        let parameters = self.expand(&entry.parameters)?;
        let directory = self.expand(&entry.working_dir)?;
        let (filename, directory) = match uses_shell {
            true => (original.clone(), directory),
            false => self.redirect_run(is_64bit, &original, &directory)?,
        };
        self.log(format!("Filename: {filename}"));
        if !options.contains(RunOptions::DONT_LOG_PARAMETERS) && !parameters.is_empty() {
            self.log(format!("Parameters: {parameters}"));
        }
        if !directory.is_empty() {
            self.log(format!("Working directory: {directory}"));
        }
        if options.contains(RunOptions::SKIP_IF_DOESNT_EXIST) {
            if uses_shell && files::attributes(&filename).is_err() {
                self.log("File/directory doesn't exist. Skipping.");
                return Ok(());
            }
            if !uses_shell
                && (original.is_empty()
                    || !files::file_exists(&self.redirect(is_64bit, &original)?))
            {
                self.log("File doesn't exist. Skipping.");
                return Ok(());
            }
        }
        let logs_output = options.contains(RunOptions::LOG_OUTPUT);
        let command = Command {
            filename: &filename,
            parameters: &parameters,
            directory: &directory,
            wait: match entry.wait {
                RunWait::UntilTerminated => Wait::UntilTerminated,
                RunWait::NoWait => Wait::No,
                RunWait::UntilIdle => Wait::UntilIdle,
            },
            show: entry.show_cmd,
            hide_console: logs_output,
            native_files: is_64bit && !IS_64BIT,
        };
        let ui = self.ui.clone();
        let mut idle = || {
            ui.process();
        };
        let original_user = match options.contains(RunOptions::RUN_AS_ORIGINAL_USER) {
            true => self.original_user.clone(),
            false => None,
        };
        let verb = match uses_shell {
            true => Some(self.expand(&entry.verb)?),
            false => None,
        };
        let result = if let Some(client) = original_user {
            client
                .run(&command, verb.as_deref(), &mut idle)
                .map_err(|error| self.spawn_error(error))?
        } else if let Some(verb) = &verb {
            command.open(verb, &mut idle)
        } else if logs_output && !entry.on_log.is_empty() && self.vm.is_some() {
            let mut output = OutputEvent {
                cx: self,
                name: &entry.on_log,
                result: Ok(()),
            };
            let result = command.run(Some(&mut output), &mut idle);
            output.result?;
            result
        } else if logs_output && self.log_file.is_active() {
            command.run(Some(&mut OutputLog(&mut self.log_file)), &mut idle)
        } else {
            command.run(None, &mut idle)
        };
        let function = if uses_shell {
            "ShellExecuteEx"
        } else {
            "CreateProcess"
        };
        let code = result.map_err(|code| {
            let text = self.messages.format("ErrorExecutingProgram", &[&filename]);
            format!(
                "{text}\r\n\r\n{}",
                self.windows_error(function, code).text()
            )
        })?;
        if !uses_shell && command.wait == Wait::UntilTerminated {
            self.log(format!("Process exit code: {code}"));
        }
        Ok(())
    }
}
