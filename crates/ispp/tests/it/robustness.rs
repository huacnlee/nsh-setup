//! No input may crash the preprocessor.

use ispp::{Options, StdHost, preprocess};

use crate::common::*;

/// xorshift with a fixed seed, so that failures can be reproduced.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

#[test]
fn mutated_scripts_do_not_panic() {
    const JUNK: &[&str] = &[
        "#",
        "{#",
        "}",
        "(",
        ")",
        "[",
        "]",
        "{",
        "\"",
        "'",
        ",",
        ";",
        "@",
        "=",
        "*",
        "&",
        "<<",
        "-1",
        "0x7FFFFFFFFFFFFFFF",
        "é",
        "😀",
        "\\",
        " \\",
        "Local",
        "void",
        "/*",
        "\0",
        "\t",
    ];
    let source = std::fs::read_to_string(format!("{}/Script.ISPP.Test.iss", fixtures())).unwrap();
    // Leave out loops that may not end, and functions that write files
    let base: Vec<&str> = source
        .lines()
        .filter(|l| {
            !["#for", "Save", "File", "Dir"]
                .iter()
                .any(|w| l.contains(w))
        })
        .collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let options = Options::new(fixtures(), fixtures());
    for _ in 0..rounds() {
        let start = rng.below(base.len());
        let script: Vec<String> = base[start..]
            .iter()
            .take(12)
            .map(|line| {
                let mut c: Vec<char> = line.chars().collect();
                for _ in 0..rng.below(3) {
                    let at = rng.below(c.len() + 1);
                    let junk = JUNK[rng.below(JUNK.len())].chars();
                    let end = (at + rng.below(4)).min(c.len());
                    c.splice(at..end, junk);
                }
                c.into_iter().collect()
            })
            .collect();
        let _ = preprocess(&script.join("\n"), &options, &mut StdHost::new());
    }
}

/// Set `ISPP_FUZZ_ROUNDS` for more rounds.
fn rounds() -> usize {
    std::env::var("ISPP_FUZZ_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300)
}
