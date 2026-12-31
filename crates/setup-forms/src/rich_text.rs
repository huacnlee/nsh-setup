//! Reads documents in the Rich Text Format, as far as license texts need it.

/// Where the lines of a paragraph start.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
}

/// Some letters with the same look.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub struct Run {
    pub text: String,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
    /// The size in points, or nothing for the usual one.
    pub size: Option<f64>,
    /// The color as red, green and blue.
    pub color: Option<[u8; 3]>,
    /// Where a click leads.
    pub link: Option<String>,
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(missing_docs, reason = "the names say it")]
pub struct Paragraph {
    pub alignment: Alignment,
    /// How far it is moved in, in points.
    pub indent: f64,
    /// Whether it is an item of a list.
    pub is_item: bool,
    pub runs: Vec<Run>,
}

impl Paragraph {
    /// The letters alone.
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

#[derive(Clone, Debug, Default)]
struct State {
    run: Run,
    alignment: Alignment,
    indent: f64,
    /// How many letters stand for a Unicode one, for programs that do not know it.
    skipped_after_unicode: usize,
    destination: Destination,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Destination {
    #[default]
    Text,
    Colors,
    /// The instruction of a field, such as a link.
    Instruction,
    ListText,
    Ignored,
}

/// The upper half of code page 1252.
fn latin() -> &'static [char; 128] {
    const LATIN: [char; 128] = {
        let mut table = ['\0'; 128];
        let mut index = 0;
        while index < 128 {
            table[index] = (index as u8 + 128) as char;
            index += 1;
        }
        let special = [
            (0x80, '€'),
            (0x82, '‚'),
            (0x83, 'ƒ'),
            (0x84, '„'),
            (0x85, '…'),
            (0x86, '†'),
            (0x87, '‡'),
            (0x88, 'ˆ'),
            (0x89, '‰'),
            (0x8A, 'Š'),
            (0x8B, '‹'),
            (0x8C, 'Œ'),
            (0x8E, 'Ž'),
            (0x91, '‘'),
            (0x92, '’'),
            (0x93, '“'),
            (0x94, '”'),
            (0x95, '•'),
            (0x96, '–'),
            (0x97, '—'),
            (0x98, '˜'),
            (0x99, '™'),
            (0x9A, 'š'),
            (0x9B, '›'),
            (0x9C, 'œ'),
            (0x9E, 'ž'),
            (0x9F, 'Ÿ'),
        ];
        let mut index = 0;
        while index < special.len() {
            table[special[index].0 - 128] = special[index].1;
            index += 1;
        }
        table
    };
    &LATIN
}

/// Turns bytes of a code page into text.
pub type Decode<'a> = &'a dyn Fn(u32, &[u8]) -> String;

/// Decodes bytes as those of Western Windows.
pub fn decode_latin(_code_page: u32, bytes: &[u8]) -> String {
    let table = latin();
    let letters = bytes.iter().map(|byte| match byte {
        0..=127 => char::from(*byte),
        _ => table[usize::from(byte - 128)],
    });
    letters.collect()
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
    state: State,
    stack: Vec<State>,
    code_page: u32,
    decode: Decode<'a>,
    colors: Vec<Option<[u8; 3]>>,
    color: [u8; 3],
    is_color_set: bool,
    instruction: String,
    link: Option<String>,
    bytes: Vec<u8>,
    surrogate: Option<u16>,
    skipped: usize,
    default_size: f64,
    paragraph: Paragraph,
    paragraphs: Vec<Paragraph>,
}

/// Whether a document is written in the Rich Text Format.
pub fn is_rtf(document: &[u8]) -> bool {
    document.starts_with(b"{\\rtf")
}

/// Reads a plain text.
pub fn read_text(text: &str) -> Vec<Paragraph> {
    let lines = text.lines().map(|line| Paragraph {
        runs: vec![Run {
            text: line.to_owned(),
            ..Run::default()
        }],
        ..Paragraph::default()
    });
    lines.collect()
}

/// Reads a document in the Rich Text Format, or a plain text in Unicode or in the code page of the system.
pub fn read_document(document: &[u8], decode: Decode<'_>) -> Vec<Paragraph> {
    match is_rtf(document) {
        true => read_rtf(document, decode),
        false => read_text(&decode_text(document, decode)),
    }
}

/// The letters of a plain text. The first bytes say whether it is in Unicode.
pub fn decode_text(text: &[u8], decode: Decode<'_>) -> String {
    /// The number for the code page of the system.
    const SYSTEM: u32 = 0;
    if let Some(units) = text.strip_prefix(b"\xff\xfe") {
        let units = units.as_chunks().0.iter();
        let units: Vec<u16> = units.map(|unit| u16::from_le_bytes(*unit)).collect();
        return String::from_utf16_lossy(&units);
    }
    match text.strip_prefix(b"\xef\xbb\xbf") {
        Some(text) => String::from_utf8_lossy(text).into_owned(),
        None => decode(SYSTEM, text),
    }
}

/// Reads a document in the Rich Text Format.
pub fn read_rtf(document: &[u8], decode: Decode<'_>) -> Vec<Paragraph> {
    let mut reader = Reader {
        data: document,
        position: 0,
        state: State {
            skipped_after_unicode: 1,
            ..State::default()
        },
        stack: Vec::new(),
        code_page: 1252,
        decode,
        colors: Vec::new(),
        color: [0; 3],
        is_color_set: false,
        instruction: String::new(),
        link: None,
        bytes: Vec::new(),
        surrogate: None,
        skipped: 0,
        default_size: 12.0,
        paragraph: Paragraph::default(),
        paragraphs: Vec::new(),
    };
    reader.run();
    reader.flush();
    if !reader.paragraph.runs.is_empty() {
        reader.end_paragraph();
    }
    reader.paragraphs
}

/// The letters of a document alone.
pub fn plain_text(paragraphs: &[Paragraph]) -> String {
    let lines: Vec<String> = paragraphs.iter().map(Paragraph::text).collect();
    lines.join("\r\n")
}

impl Reader<'_> {
    fn run(&mut self) {
        while let Some(&byte) = self.data.get(self.position) {
            self.position += 1;
            match byte {
                b'{' => {
                    self.flush();
                    self.stack.push(self.state.clone());
                    self.skipped = 0;
                }
                b'}' => {
                    self.flush();
                    self.end_group();
                }
                b'\\' => self.read_control(),
                b'\r' | b'\n' | 0 => {}
                _ => self.add_byte(byte),
            }
        }
    }

    fn end_group(&mut self) {
        let ended = self.state.destination;
        if let Some(state) = self.stack.pop() {
            self.state = state;
        }
        if ended == Destination::Instruction && self.state.destination != Destination::Instruction {
            let words = self.instruction.trim();
            let target = words.strip_prefix("HYPERLINK").map(str::trim);
            self.link = target.map(|target| target.trim_matches('"').to_owned());
            self.instruction.clear();
        }
    }

    fn add_byte(&mut self, byte: u8) {
        if self.skipped > 0 {
            self.skipped -= 1;
            return;
        }
        if self.state.destination == Destination::Colors {
            if byte == b';' {
                let color = self.is_color_set.then_some(self.color);
                self.colors.push(color);
                self.color = [0; 3];
                self.is_color_set = false;
            }
            return;
        }
        self.bytes.push(byte);
    }

    fn flush(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let text = (self.decode)(self.code_page, &bytes);
        self.add_text(&text);
    }

    fn add_text(&mut self, text: &str) {
        match self.state.destination {
            Destination::Text => {}
            Destination::Instruction => {
                self.instruction.push_str(text);
                return;
            }
            Destination::ListText => {
                self.paragraph.is_item = true;
                return;
            }
            Destination::Colors | Destination::Ignored => return,
        }
        let look = Run {
            link: self.state.run.link.clone(),
            ..self.state.run.clone()
        };
        if let Some(last) = self.paragraph.runs.last_mut() {
            let same = Run {
                text: String::new(),
                ..last.clone()
            };
            if same == look {
                last.text.push_str(text);
                return;
            }
        }
        self.paragraph.runs.push(Run {
            text: text.to_owned(),
            ..look
        });
    }

    fn end_paragraph(&mut self) {
        let mut paragraph = std::mem::take(&mut self.paragraph);
        paragraph.alignment = self.state.alignment;
        paragraph.indent = self.state.indent;
        self.paragraphs.push(paragraph);
    }

    fn read_control(&mut self) {
        let Some(&first) = self.data.get(self.position) else {
            return;
        };
        if !first.is_ascii_alphabetic() {
            self.position += 1;
            match first {
                b'\\' | b'{' | b'}' => self.add_byte(first),
                b'\'' => {
                    let digits = self.data.get(self.position..self.position + 2);
                    let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
                    self.position += 2;
                    if let Some(byte) = digits.and_then(|text| u8::from_str_radix(text, 16).ok()) {
                        self.add_byte(byte);
                    }
                }
                b'~' => self.add_word("\u{a0}"),
                b'_' => self.add_word("\u{2011}"),
                b'*' => self.state.destination = Destination::Ignored,
                b'\r' | b'\n' => self.new_paragraph(),
                _ => {}
            }
            return;
        }
        let start = self.position;
        while self
            .data
            .get(self.position)
            .is_some_and(u8::is_ascii_alphabetic)
        {
            self.position += 1;
        }
        let word = String::from_utf8_lossy(&self.data[start..self.position]).into_owned();
        let start = self.position;
        if self.data.get(self.position) == Some(&b'-') {
            self.position += 1;
        }
        while self.data.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        let number = std::str::from_utf8(&self.data[start..self.position]);
        let number = number.ok().and_then(|text| text.parse::<i32>().ok());
        if self.data.get(self.position) == Some(&b' ') {
            self.position += 1;
        }
        if word == "bin" {
            self.position += usize::try_from(number.unwrap_or(0)).unwrap_or(0);
            return;
        }
        self.flush();
        self.apply(&word, number);
    }

    fn add_word(&mut self, text: &str) {
        self.flush();
        self.add_text(text);
    }

    fn new_paragraph(&mut self) {
        self.flush();
        if self.state.destination == Destination::Text {
            self.end_paragraph();
        }
    }

    fn apply(&mut self, word: &str, number: Option<i32>) {
        let is_on = number != Some(0);
        let run = &mut self.state.run;
        match word {
            "ansicpg" => {
                self.code_page = number
                    .and_then(|page| u32::try_from(page).ok())
                    .unwrap_or(1252)
            }
            "deff" | "rtf" | "ansi" => {}
            "par" | "row" => self.new_paragraph(),
            "line" => self.add_text("\n"),
            "tab" | "cell" => self.add_text("\t"),
            "pard" => {
                self.state.alignment = Alignment::Start;
                self.state.indent = 0.0;
            }
            "plain" => {
                *run = Run {
                    link: run.link.take(),
                    ..Run::default()
                }
            }
            "b" => run.is_bold = is_on,
            "i" => run.is_italic = is_on,
            "ul" => run.is_underlined = is_on,
            "ulnone" => run.is_underlined = false,
            "fs" => {
                let size = f64::from(number.unwrap_or(24)) / 2.0;
                run.size = (size != self.default_size).then_some(size);
            }
            "cf" => {
                let index = usize::try_from(number.unwrap_or(0)).unwrap_or(0);
                run.color = self.colors.get(index).copied().flatten();
            }
            "ql" | "qj" => self.state.alignment = Alignment::Start,
            "qc" => self.state.alignment = Alignment::Center,
            "qr" => self.state.alignment = Alignment::End,
            "li" => self.state.indent = f64::from(number.unwrap_or(0).max(0)) / 20.0,
            "red" | "green" | "blue" => {
                let index = match word {
                    "red" => 0,
                    "green" => 1,
                    _ => 2,
                };
                self.color[index] = u8::try_from(number.unwrap_or(0)).unwrap_or(0);
                self.is_color_set = true;
            }
            "uc" => {
                let count = usize::try_from(number.unwrap_or(1)).unwrap_or(1);
                self.state.skipped_after_unicode = count;
            }
            "u" => self.add_unicode(number.unwrap_or(0)),
            "lquote" => self.add_text("‘"),
            "rquote" => self.add_text("’"),
            "ldblquote" => self.add_text("“"),
            "rdblquote" => self.add_text("”"),
            "bullet" => self.add_text("•"),
            "endash" => self.add_text("–"),
            "emdash" => self.add_text("—"),
            "emspace" | "enspace" | "qmspace" => self.add_text(" "),
            "colortbl" => self.state.destination = Destination::Colors,
            "fldinst" => self.state.destination = Destination::Instruction,
            "fldrslt" => self.state.run.link = self.link.take(),
            "listtext" | "pntext" => self.state.destination = Destination::ListText,
            "fonttbl" | "stylesheet" | "info" | "pict" | "object" | "header" | "headerf"
            | "footer" | "footerf" | "footnote" | "generator" | "listtable"
            | "listoverridetable" | "themedata" | "datastore" | "xmlnstbl" | "pntxta"
            | "pntxtb" => self.state.destination = Destination::Ignored,
            _ => {}
        }
    }

    fn add_unicode(&mut self, number: i32) {
        // Numbers above 32767 are written as negative ones, and others as two halves.
        let unit = number as u16;
        let text = match (self.surrogate.take(), unit) {
            (_, 0xD800..=0xDBFF) => {
                self.surrogate = Some(unit);
                String::new()
            }
            (Some(high), 0xDC00..=0xDFFF) => String::from_utf16_lossy(&[high, unit]),
            _ => String::from_utf16_lossy(&[unit]),
        };
        self.add_text(&text);
        self.skipped = self.state.skipped_after_unicode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_texts() {
        let utf16: Vec<u8> = "\u{feff}caf\u{e9}\r\n\u{4e2d}"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        for (document, second) in [
            (utf16.as_slice(), "\u{4e2d}"),
            ("\u{feff}caf\u{e9}\r\n\u{4e2d}".as_bytes(), "\u{4e2d}"),
            (b"caf\xe9\r\nend", "end"),
        ] {
            let texts: Vec<String> = read_document(document, &decode_latin)
                .iter()
                .map(Paragraph::text)
                .collect();
            assert_eq!(texts, ["caf\u{e9}", second]);
        }
    }

    fn read(text: &str) -> Vec<Paragraph> {
        read_rtf(text.as_bytes(), &decode_latin)
    }

    #[test]
    fn letters_have_a_look() {
        let document = read(
            r"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0 Arial;}}{\colortbl ;\red255\green0\blue0;}\f0\fs24 One \b two\b0  \cf1 red\cf0\par\qc\i Three\i0\par}",
        );
        assert_eq!(document.len(), 2);
        assert_eq!(document[0].text(), "One two red");
        let runs = &document[0].runs;
        assert!(runs[1].is_bold && runs[1].text == "two");
        assert_eq!(runs[3].color, Some([255, 0, 0]));
        assert_eq!(document[1].alignment, Alignment::Center);
        assert!(document[1].runs[0].is_italic);
    }

    #[test]
    fn special_characters_are_read() {
        let document = read(r"{\rtf1\ansi caf\'e9 \u8364? \{x\}\u-10179?\u-8704?\par}");
        assert_eq!(document[0].text(), "café € {x}😀");
    }

    #[test]
    fn a_link_leads_somewhere() {
        let document = read(
            r#"{\rtf1 See {\field{\*\fldinst{HYPERLINK "https://example.com/" }}{\fldrslt{\ul here}}} now\par}"#,
        );
        assert_eq!(document[0].text(), "See here now");
        let link = &document[0].runs[1];
        assert_eq!(link.link.as_deref(), Some("https://example.com/"));
        assert!(link.is_underlined);
    }

    #[test]
    fn unknown_parts_are_left_out() {
        let document =
            read(r"{\rtf1{\*\generator Riched20;}{\info{\title Secret}}{\pict 0123}Text}");
        assert_eq!(plain_text(&document), "Text");
    }
}
