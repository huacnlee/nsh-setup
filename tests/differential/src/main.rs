//! Runs the corpus with a compiler DLL, and records what it reports.

use std::{env, error::Error, fs, path::Path, process::ExitCode};

use differential::{Case, cases, expected};

#[cfg(windows)]
mod dll;
#[cfg(windows)]
mod protocol;

const USAGE: &str = "Usage:
  differential show CASES NAME                  Prints the script and the options of a case
  differential prepare DIR                      Writes the files that a compiler needs into DIR
  differential library CASES DIR WORK           Runs our library with the compiler's files in DIR
  differential dll DLL CASES DIR WORK [N/M[+K]]
                                                Runs a compiler DLL, for part N of M. After a crash,
                                                K says at which case, and it goes on after that
  differential protocol DLL DIR WORK            Calls a compiler DLL in unusual ways
  differential record REPORT FILE               Shortens the reports of the original for expected.txt
  differential record-lines REPORT FILE         The same for the results of command_line.sh";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// The cases that can run with the compiler's files in a directory.
fn selected(list: &str, dir: &str) -> std::io::Result<Vec<Case>> {
    let is_original = Path::new(dir).join("Setup.e64").exists();
    let mut cases = cases(Path::new(list))?;
    cases.retain(|case| case.original == is_original && (!case.windows || cfg!(windows)));
    Ok(cases)
}

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    match args {
        ["show", list, name] => {
            let cases = cases(Path::new(list))?;
            let case = cases
                .iter()
                .find(|case| case.name == *name)
                .ok_or("no such case")?;
            print!("{:?}\n{}", case.options, case.script);
        }
        ["prepare", dir] => differential::write_compiler_dir(Path::new(dir))?,
        ["library", list, dir, work] => {
            for case in selected(list, dir)? {
                let report = differential::run(&case, Path::new(dir), Path::new(work))?;
                print!("== {}\n{}", case.name, report.full());
            }
        }
        #[cfg(windows)]
        ["dll", library, list, dir, work, part @ ..] => {
            let (part, parts) = part
                .first()
                .and_then(|part| part.split_once('/'))
                .unwrap_or(("0", "1"));
            let (parts, done) = parts.split_once('+').unwrap_or((parts, "0"));
            let (part, parts, done): (usize, usize, usize) =
                (part.parse()?, parts.parse()?, done.parse()?);
            let library = dll::Library::load(library)?;
            let cases = selected(list, dir)?;
            let mut cases = cases
                .iter()
                .skip(part)
                .step_by(parts)
                .skip(done.saturating_sub(1));
            if done > 0
                && let Some(case) = cases.next()
            {
                println!("== {}\ncrashed", case.name);
            }
            for case in cases {
                let report = library.run(case, Path::new(dir), Path::new(work))?;
                print!("== {}\n{}", case.name, report.full());
            }
        }
        #[cfg(windows)]
        ["protocol", library, dir, work] => protocol::run(
            &dll::Library::load(library)?,
            Path::new(dir),
            Path::new(work),
        )?,
        ["record", report, file] => {
            fs::write(file, expected::record(&fs::read_to_string(report)?))?;
        }
        ["record-lines", report, file] => {
            fs::write(file, expected::record_lines(&fs::read_to_string(report)?))?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
