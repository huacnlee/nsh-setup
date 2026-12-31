// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The log file.

use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
};

use setup_win::system::{Time, ticks_now, utc_to_local};

const SHARE_READ: u32 = 1;
const TICKS_PER_MINUTE: i64 = 60 * 10_000_000;
const INDENT: &str = "                          ";

/// Writes what the program does to a file, once it is started.
#[derive(Debug, Default)]
pub struct Log {
    file: Option<File>,
    filename: String,
    /// How far local time is ahead, as it was when the log was opened.
    bias: i64,
}

impl Log {
    /// Writes to a new file in the directory for temporary files, whose name starts with `prefix`.
    pub fn start(&mut self, prefix: &str) -> io::Result<()> {
        if self.is_active() {
            return Ok(());
        }
        self.set_bias();
        let time = self.now();
        let directory = setup_win::temp::directory();
        let date = format!("{:04}-{:02}-{:02}", time.year, time.month, time.day);
        for number in 1.. {
            let filename = format!("{directory}{prefix} Log {date} #{number:03}.txt");
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(SHARE_READ)
                .open(&filename)
            {
                Ok(file) => return self.open(file, filename),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Writes to a file with a name.
    pub fn start_at(&mut self, filename: &str) -> io::Result<()> {
        if self.is_active() {
            return Ok(());
        }
        self.set_bias();
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(SHARE_READ)
            .open(filename)?;
        self.open(file, filename.to_owned())
    }

    fn set_bias(&mut self) {
        let now = ticks_now();
        self.bias = utc_to_local(now) as i64 - now as i64;
    }

    fn open(&mut self, mut file: File, filename: String) -> io::Result<()> {
        file.write_all("\u{feff}".as_bytes())?;
        self.file = Some(file);
        self.filename = filename;
        let sign = if self.bias < 0 { '-' } else { '+' };
        let minutes = self.bias.abs() / TICKS_PER_MINUTE;
        self.write(&format!(
            "Log opened. (Time zone: UTC{sign}{:02}:{:02})",
            minutes / 60,
            minutes % 60
        ));
        Ok(())
    }

    /// Local time. The offset does not change while the program runs.
    fn now(&self) -> Time {
        Time::from_ticks(ticks_now().saturating_add_signed(self.bias)).unwrap_or_else(Time::now)
    }

    /// The name of the file, or an empty text.
    pub fn filename(&self) -> &str {
        &self.filename
    }

    /// Whether there is a file.
    pub fn is_active(&self) -> bool {
        self.file.is_some()
    }

    /// Adds a text. More lines than one are indented.
    pub fn write(&mut self, text: &str) {
        let time = self.now();
        let Some(file) = &mut self.file else {
            return;
        };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}   {}\r\n",
            time.year,
            time.month,
            time.day,
            time.hour,
            time.minute,
            time.second,
            time.millisecond,
            text.replace('\n', &format!("\n{INDENT}")),
        );
        // A log that cannot be written must not stop the program.
        if file.write_all(line.as_bytes()).is_err() {
            self.file = None;
        }
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        self.write("Log closed.");
    }
}
