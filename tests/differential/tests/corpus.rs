//! Compares our compiler with what the original reported for the same scripts. See README.md.

use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

use differential::{
    cases,
    expected::{self, CRASHED},
    run, shorten, write_compiler_dir,
};

/// The cases in which we differ on purpose, or cannot do better, by the start of their lines: a name, or a name and the
/// kind of system where it differs.
fn differences(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with(['#', ' ']))
        .filter_map(|line| match line.split_once(" | ") {
            None => Some((line, line)),
            Some((name, system)) => (system == "unix" && cfg!(unix)
                || system == "windows" && cfg!(windows))
            .then_some((name, line)),
        })
        .collect()
}

#[test]
fn the_compiler_reports_what_the_original_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    let expected = expected::read(&read("expected.txt"));
    let text = read("differences.txt");
    let differences = differences(&text);
    let cases = cases(&root.join("cases")).unwrap();
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("corpus");
    let compiler_dir = work.join("compiler");
    write_compiler_dir(&compiler_dir).unwrap();
    // Scripts with an odd OutputDir create it here.
    std::env::set_current_dir(&work).unwrap();

    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(4, usize::from);
    let failures: Vec<String> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|number| {
                let dir = work.join(number.to_string());
                let (next, cases, expected, differences, compiler_dir) =
                    (&next, &cases, &expected, &differences, &compiler_dir);
                scope.spawn(move || {
                    let mut failures = Vec::new();
                    while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if case.original || case.windows && !cfg!(windows) {
                            continue;
                        }
                        let report = run(case, compiler_dir, &dir).unwrap().full();
                        let short = shorten(&report);
                        let Some(original) = expected.get(&case.name) else {
                            failures.push(format!("{} is not in expected.txt", case.name));
                            continue;
                        };
                        // The original could not say what it thinks of these, but none is right.
                        let same = if original.ends_with(CRASHED) {
                            short.contains(" error ")
                        } else {
                            short == *original
                        };
                        match (same, differences.contains_key(case.name.as_str())) {
                            (false, false) => failures.push(format!(
                                "{}\n  original: {original}\n  ours:     {short}\n{report}",
                                case.name
                            )),
                            (true, true) => failures.push(format!(
                                "{} is the same now: take it out of differences.txt",
                                case.name
                            )),
                            _ => {}
                        }
                    }
                    failures
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    let shown: Vec<_> = failures.iter().take(20).map(String::as_str).collect();
    assert!(
        failures.is_empty(),
        "{} cases differ:\n{}",
        failures.len(),
        shown.join("\n")
    );
}
