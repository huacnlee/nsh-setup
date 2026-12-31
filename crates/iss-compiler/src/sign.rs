// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Running sign tools.

use std::{
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::{
    compiler::{Compiler, Progress, same_text},
    error::{Failure, Result, abort, message},
};

/// Fills in a command: `$p` is the parameters, `$f` the quoted file, `$q` a quote and `$$` a dollar sign.
///
/// Also returns whether the command names the file.
fn fill_in(command: &str, params: &str, file: &str) -> (String, bool) {
    let mut out = String::with_capacity(command.len() + file.len());
    let mut names_file = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('p') => out.push_str(params),
            Some('f') => {
                out.push('"');
                out.push_str(file);
                out.push('"');
                names_file = true;
            }
            Some('q') => out.push('"'),
            Some('$') => out.push('$'),
            _ => {
                out.push('$');
                continue;
            }
        }
        chars.next();
    }
    (out, names_file)
}

/// Splits a command line as Windows programs do: a backslash is only special before a quote.
#[cfg(any(not(windows), test))]
fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = line.trim_start().chars().peekable();
    while chars.peek().is_some() {
        let mut arg = String::new();
        let mut quoted = false;
        let mut backslashes = 0;
        for c in chars.by_ref() {
            match c {
                '\\' => {
                    backslashes += 1;
                    continue;
                }
                '"' => {
                    arg.extend(std::iter::repeat_n('\\', backslashes / 2));
                    if backslashes % 2 == 1 {
                        arg.push('"');
                    } else {
                        quoted = !quoted;
                    }
                }
                _ => {
                    arg.extend(std::iter::repeat_n('\\', backslashes));
                    if c.is_whitespace() && !quoted {
                        backslashes = 0;
                        break;
                    }
                    arg.push(c);
                }
            }
            backslashes = 0;
        }
        arg.extend(std::iter::repeat_n('\\', backslashes));
        args.push(arg);
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
    }
    args
}

#[cfg(not(windows))]
fn command(line: &str) -> Command {
    let mut args = split_command_line(line).into_iter();
    let mut command = Command::new(args.next().unwrap_or_default());
    command.args(args);
    command
}

#[cfg(windows)]
fn command(line: &str) -> Command {
    use std::os::windows::process::CommandExt;
    const CREATE_DEFAULT_ERROR_MODE: u32 = 0x0400_0000;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let line = line.trim_start();
    let (program, rest) = match line.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => line.split_at(line.find(char::is_whitespace).unwrap_or(line.len())),
    };
    let mut command = Command::new(program);
    command
        .raw_arg(rest.trim_start())
        .creation_flags(CREATE_DEFAULT_ERROR_MODE | CREATE_NO_WINDOW);
    command
}

impl Compiler<'_> {
    /// Signs a file with each tool of `SignTool`.
    pub(crate) fn sign(&mut self, file: &Path) -> Result<()> {
        let file = file.to_string_lossy();
        for (name, params) in self.settings.sign_with.clone() {
            // The directive has been checked, so the tool exists.
            let tool = self
                .settings
                .sign_tools
                .iter()
                .find(|tool| same_text(&tool.name, &name));
            let Some(tool) = tool.cloned() else {
                return Err("Unknown sign tool".into());
            };
            let (params, in_params) = fill_in(&params, "", &file);
            let (command, in_command) = fill_in(&tool.command, &params, &file);
            if !in_params && !in_command {
                abort!(SIGN_TOOL_FILE_NAME_SEQUENCE_NOT_FOUND, tool.name);
            }
            let retries = self.settings.sign_retry_count;
            for left in (0..=retries).rev() {
                match self.run_sign_command(&tool.name, &command) {
                    Ok(()) => break,
                    Err(Failure::Message(error)) if left > 0 => {
                        self.status(&message!(STATUS_WILL_RETRY_SIGNING, error, left))?;
                        thread::sleep(Duration::from_millis(self.settings.sign_retry_delay.into()));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    fn run_sign_command(&mut self, name: &str, line: &str) -> Result<()> {
        let minimum = Duration::from_millis(self.settings.sign_minimum_time_between.into());
        let delay = self.last_signed.map_or(Duration::ZERO, |last| {
            minimum.saturating_sub(last.elapsed())
        });
        if delay.is_zero() {
            self.status(&message!(STATUS_SIGNING, name, line))?;
        } else {
            self.status(&message!(
                STATUS_SIGNING_WITH_DELAY,
                name,
                delay.as_millis(),
                line
            ))?;
            thread::sleep(delay);
        }
        self.last_signed = Some(Instant::now());

        let mut command = command(line);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command.current_dir(crate::path::on_disk(&self.settings.compiler_dir));
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                abort!(
                    SIGN_TOOL_CREATE_PROCESS_FAILED,
                    error.raw_os_error().unwrap_or(0),
                    error
                )
            }
        };
        let (sender, lines) = mpsc::channel();
        let read = |pipe: Option<Box<dyn Read + Send>>, is_error: bool| {
            let sender = sender.clone();
            thread::spawn(move || {
                let Some(pipe) = pipe else { return };
                for line in BufReader::new(pipe)
                    .split(b'\n')
                    .map_while(std::result::Result::ok)
                {
                    let line = String::from_utf8_lossy(&line).trim_end().to_owned();
                    if !line.is_empty() && sender.send((line, is_error)).is_err() {
                        return;
                    }
                }
            });
        };
        read(child.stdout.take().map(|pipe| Box::new(pipe) as _), false);
        read(child.stderr.take().map(|pipe| Box::new(pipe) as _), true);
        drop(sender);
        // A half-signed file is of no use to anyone, so a request to stop waits until the tool has ended.
        let mut aborted = false;
        let mut show = |host: &mut dyn crate::Host, (line, is_error): (String, bool)| {
            aborted |= !host.status(&format!("   {line}"), is_error);
        };
        let status = loop {
            match lines.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => show(&mut *self.host, line),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.host.progress(Progress::default());
                    // A program that the tool leaves running may keep the pipes open.
                    if let Some(status) = child
                        .try_wait()
                        .map_err(|error| ispp::system_message(&error))?
                    {
                        break status;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break child.wait().map_err(|error| ispp::system_message(&error))?;
                }
            }
        };
        while let Ok(line) = lines.try_recv() {
            show(&mut *self.host, line);
        }
        if aborted {
            return Err(Failure::Aborted);
        }
        match status.code() {
            Some(0) => Ok(()),
            code => Err(format!(
                "Sign Tool command failed with exit code 0x{:x}",
                code.unwrap_or(-1)
            )
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_commands() {
        let fill = |command| fill_in(command, "/a", r"C:\x y.exe");
        assert_eq!(fill("t $p $f"), (r#"t /a "C:\x y.exe""#.to_owned(), true));
        assert_eq!(fill("$q$$f$q $x $"), ("\"$f\" $x $".to_owned(), false));
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(
            split_command_line(r#" "a b"  c\d "e\"f" g\\"h i\\" "#),
            ["a b", r"c\d", "e\"f", r"g\h i\"]
        );
        assert_eq!(split_command_line(r#"x "" \\y"#), ["x", "", r"\\y"]);
    }
}
