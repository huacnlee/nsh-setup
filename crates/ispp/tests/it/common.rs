//! Test helpers: temporary directories, a `Host` that mimics Windows, and evaluation functions.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use ispp::{
    DateTime, Error, Host, Message, Options, Output, ReadSeek, StdHost,
    host::{
        ExecError, ExecEvent, ExecProcess, ExecRequest, FileInfo, FoundFile, RegValue, RegView,
    },
    preprocess,
};

pub(crate) fn fixtures() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures").into()
}

/// A temporary directory that deletes itself.
pub(crate) struct Temp(pub(crate) PathBuf);

impl Temp {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ispp-it-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        // Windows takes neither `/` nor `.` in the form of a path that this gives.
        let plain = dir.to_str().unwrap().trim_start_matches(r"\\?\");
        Temp(plain.into())
    }

    pub(crate) fn file(&self, name: &str, content: impl AsRef<[u8]>) -> &Self {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
        self
    }

    pub(crate) fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }

    pub(crate) fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }

    pub(crate) fn options(&self) -> Options {
        Options::new(self.path(), self.path())
    }

    pub(crate) fn run(&self, source: &str) -> Result<Output, Error> {
        preprocess(source, &self.options(), &mut StdHost::new())
    }

    pub(crate) fn lines(&self, source: &str) -> Vec<String> {
        texts(&self.run(source).unwrap())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn texts(o: &Output) -> Vec<String> {
    o.lines.iter().map(|l| l.text.clone()).collect()
}

pub(crate) fn run(source: &str) -> Result<Output, Error> {
    preprocess(
        source,
        &Options::new(fixtures(), fixtures()),
        &mut StdHost::new(),
    )
}

/// All output lines.
pub(crate) fn lines(source: &str) -> Vec<String> {
    texts(&run(source).unwrap_or_else(|e| panic!("{e}\n{source}")))
}

/// Value of an expression.
pub(crate) fn eval(expr: &str) -> String {
    lines(&format!("#emit {expr}")).pop().unwrap()
}

/// The error message.
pub(crate) fn fail(source: &str) -> String {
    match run(source) {
        Ok(o) => panic!("expected an error: {source}\n{}", o.text()),
        Err(e) => e.message,
    }
}

/// Runs a script and returns the texts of its messages.
pub(crate) fn messages(source: &str) -> Vec<String> {
    let mut host = StdHost::new();
    preprocess(source, &Options::new(fixtures(), fixtures()), &mut host)
        .unwrap_or_else(|e| panic!("{e}\n{source}"));
    host.messages.into_iter().map(|m| m.text).collect()
}

/// Uses the standard implementation for files, and mimics 64-bit Windows for the rest.
#[derive(Default)]
pub(crate) struct FakeWindows {
    pub(crate) std: StdHost<'static>,
    /// Result of `exec`: lines of output and an exit code, or a system error code.
    pub(crate) exec: Option<Result<(Vec<&'static str>, i32), i32>>,
    pub(crate) requests: Vec<ExecRequest>,
    pub(crate) idles: u32,
    /// Refuses to read include files whose names end with this.
    pub(crate) refuse: Option<&'static str>,
}

struct Fake(std::vec::IntoIter<ExecEvent>);

impl ExecProcess for Fake {
    fn next_event(&mut self) -> io::Result<ExecEvent> {
        self.0
            .next()
            .ok_or_else(|| io::Error::other("no more events"))
    }
}

impl Host for FakeWindows {
    fn current_dir(&self) -> String {
        self.std.current_dir()
    }
    fn file_info(&self, path: &str) -> io::Result<FileInfo> {
        self.std.file_info(path)
    }
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek>> {
        self.std.open(path)
    }
    fn write(&mut self, path: &str, data: &[u8], append: bool) -> io::Result<()> {
        self.std.write(path, data, append)
    }
    fn copy_file(&mut self, from: &str, to: &str) -> io::Result<()> {
        self.std.copy_file(from, to)
    }
    fn remove_file(&mut self, path: &str) -> io::Result<()> {
        self.std.remove_file(path)
    }
    fn create_dir_all(&mut self, path: &str) -> io::Result<()> {
        self.std.create_dir_all(path)
    }
    fn find_files(&self, pattern: &str) -> io::Result<Vec<FoundFile>> {
        self.std.find_files(pattern)
    }
    fn create_temp_file(&mut self, original: &str) -> io::Result<String> {
        self.std.create_temp_file(original)
    }
    fn env_var(&self, name: &str) -> Option<String> {
        match name {
            "ISPP_FAKE" => Some("fake value".into()),
            "ISTESTTOOLPROJ_TEST_ENV" => Some("42".into()),
            _ => self.std.env_var(name),
        }
    }
    fn system_dir(&self) -> Option<String> {
        Some(r"C:\Windows\System32".into())
    }
    fn user_docs_dir(&self) -> Option<String> {
        None
    }
    fn is_win64(&self) -> bool {
        true
    }
    fn now(&self) -> DateTime {
        DateTime {
            year: 2026,
            month: 3,
            day: 9,
            hour: 14,
            minute: 5,
            second: 7,
            millisecond: 8,
        }
    }
    fn read_registry(
        &self,
        root: u32,
        view: RegView,
        key: &str,
        name: &str,
    ) -> Result<Option<RegValue>, String> {
        Ok(match (root, key, name) {
            (0x8000_0002, "Software\\X", "") => Some(RegValue::Str(format!("{view:?}"))),
            (0x8000_0001, "Software\\X", "N") => Some(RegValue::Int(-1)),
            _ => None,
        })
    }
    fn exec(&mut self, request: &ExecRequest) -> Result<Box<dyn ExecProcess>, ExecError> {
        self.requests.push(request.clone());
        let (lines, code) = self.exec.clone().unwrap().map_err(ExecError::Code)?;
        let mut events = vec![ExecEvent::Idle];
        events.extend(lines.into_iter().map(|l| ExecEvent::Line(l.into())));
        events.push(ExecEvent::Exited(code));
        Ok(Box::new(Fake(events.into_iter())))
    }
    fn message(&mut self, message: &Message) -> bool {
        self.std.message(message)
    }
    fn reading_file(&mut self, path: &str) -> bool {
        self.refuse.is_none_or(|r| !path.ends_with(r))
    }
    fn idle(&mut self) {
        self.idles += 1;
    }
}

impl FakeWindows {
    pub(crate) fn eval(&mut self, expr: &str) -> Result<String, Error> {
        let o = Options::new(fixtures(), fixtures());
        preprocess(&format!("#emit {expr}"), &o, self).map(|o| texts(&o).pop().unwrap())
    }
}

pub(crate) fn exists(p: &str) -> bool {
    Path::new(&p.replace('\\', "/")).exists()
}
