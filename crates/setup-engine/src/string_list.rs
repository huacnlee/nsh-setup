//! Lists of texts as Delphi has them, for scripts.

use std::cmp::Ordering;

/// Compares two texts. The last argument is whether their case counts.
pub type Compare = fn(&str, &str, bool) -> Ordering;

/// What to do with a text that a sorted list has already.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Duplicates {
    /// Leave the new one out.
    #[default]
    Ignore,
    /// Add it.
    Accept,
    /// Fail.
    Error,
}

/// A list of texts, each with the number of an object.
#[derive(Clone, Debug)]
pub struct StringList {
    /// The class that errors name.
    pub class: &'static str,
    /// The texts and their objects.
    pub items: Vec<(String, u64)>,
    /// What stands between the texts of [`delimited`](Self::delimited).
    pub delimiter: char,
    /// What stands around texts that have delimiters in them.
    pub quote: char,
    /// What stands between a name and its value.
    pub separator: char,
    /// Whether spaces are no delimiters.
    pub is_strict: bool,
    /// Whether the case counts where texts are compared.
    pub is_case_sensitive: bool,
    /// What happens to a second text in a sorted list.
    pub duplicates: Duplicates,
    /// Whether the list is kept in order.
    pub is_sorted: bool,
    /// Whether these are the items of a list of Windows, which checks less.
    pub is_native: bool,
    /// How texts are compared.
    pub compare: Compare,
}

type Result<T> = std::result::Result<T, String>;

const SORTED: &str = "Operation not allowed on sorted list";

/// The error for a place that a list of a class does not have.
pub(crate) fn index_error(class: &str, index: i64, count: usize) -> String {
    let end = match count {
        0 => format!("{class} is empty"),
        count => format!("{class} range is 0..{}", count - 1),
    };
    format!("List index out of bounds ({index}).  {end}")
}

fn is_blank(character: char) -> bool {
    ('\u{1}'..=' ').contains(&character)
}

impl StringList {
    /// An empty list.
    pub fn new(class: &'static str, compare: Compare) -> Self {
        Self {
            class,
            items: Vec::new(),
            delimiter: ',',
            quote: '"',
            separator: '=',
            is_strict: false,
            is_case_sensitive: false,
            duplicates: Duplicates::Ignore,
            is_sorted: false,
            is_native: false,
            compare,
        }
    }

    fn compare(&self, a: &str, b: &str) -> Ordering {
        (self.compare)(a, b, self.is_case_sensitive)
    }

    /// Checks a place.
    pub fn index(&self, index: i64) -> Result<usize> {
        usize::try_from(index)
            .ok()
            .filter(|index| *index < self.items.len())
            .ok_or_else(|| index_error(self.class, index, self.items.len()))
    }

    /// Looks for a text in a sorted list. Returns whether it is there, and its place or the one where it belongs.
    pub fn search(&self, text: &str) -> (bool, usize) {
        let place = self
            .items
            .partition_point(|(item, _)| self.compare(item, text) == Ordering::Less);
        let found = self
            .items
            .get(place)
            .is_some_and(|(item, _)| self.compare(item, text) == Ordering::Equal);
        (found, place)
    }

    /// Adds a text. Returns its place.
    pub fn add(&mut self, text: &str, object: u64) -> Result<usize> {
        let mut place = self.items.len();
        if self.is_sorted && self.is_native {
            place = self.native_place(text);
        } else if self.is_sorted {
            let (found, sorted) = self.search(text);
            place = sorted;
            match self.duplicates {
                Duplicates::Ignore if found => return Ok(place),
                Duplicates::Error if found => {
                    return Err("String list does not allow duplicates".to_owned());
                }
                _ => {}
            }
        }
        self.items.insert(place, (text.to_owned(), object));
        Ok(place)
    }

    /// Where Windows puts a text into a list that it keeps in order.
    fn native_place(&self, text: &str) -> usize {
        let (mut start, mut end) = (0, self.items.len());
        while start < end {
            let middle = usize::midpoint(start, end);
            match self.compare(&self.items[middle].0, text) {
                Ordering::Less => start = middle + 1,
                Ordering::Equal => return middle,
                Ordering::Greater => end = middle,
            }
        }
        start
    }

    /// Adds a text at a place.
    pub fn insert(&mut self, index: i64, text: &str) -> Result<()> {
        if self.is_native {
            let place = match index {
                -1 => self.items.len(),
                index => usize::try_from(index).unwrap_or(usize::MAX),
            };
            if place > self.items.len() {
                return Err("Unable to insert a line".to_owned());
            }
            self.items.insert(place, (text.to_owned(), 0));
            return Ok(());
        }
        if self.is_sorted {
            return Err(SORTED.to_owned());
        }
        let place = usize::try_from(index)
            .ok()
            .filter(|index| *index <= self.items.len())
            .ok_or_else(|| index_error(self.class, index, self.items.len() + 1))?;
        self.items.insert(place, (text.to_owned(), 0));
        Ok(())
    }

    /// Changes a text.
    pub fn set(&mut self, index: i64, text: &str) -> Result<()> {
        if self.is_sorted && !self.is_native {
            return Err(SORTED.to_owned());
        }
        let index = self.index(index)?;
        text.clone_into(&mut self.items[index].0);
        Ok(())
    }

    /// Removes a text.
    pub fn delete(&mut self, index: i64) -> Result<()> {
        let index = match self.index(index) {
            Err(_) if self.is_native => return Ok(()),
            index => index?,
        };
        self.items.remove(index);
        Ok(())
    }

    /// The place of a text.
    pub fn index_of(&self, text: &str) -> Option<usize> {
        if self.is_sorted && !self.is_native {
            let (found, place) = self.search(text);
            return found.then_some(place);
        }
        self.items
            .iter()
            .position(|(item, _)| self.compare(item, text) == Ordering::Equal)
    }

    /// Puts the texts in order, once.
    pub fn sort(&mut self) {
        if let Some(last) = self.items.len().checked_sub(1) {
            self.sort_part(0, last);
        }
    }

    /// Sorts as Delphi does, which matters for texts that only differ in their case.
    fn sort_part(&mut self, mut left: usize, right: usize) {
        while left < right {
            let (mut i, mut j) = (left as isize, right as isize);
            let mut middle = isize::midpoint(i, j);
            let order = |list: &Self, a: isize, b: isize| {
                list.compare(&list.items[a as usize].0, &list.items[b as usize].0)
            };
            while i <= j {
                while i != middle && order(self, i, middle).is_lt() {
                    i += 1;
                }
                while j != middle && order(self, j, middle).is_gt() {
                    j -= 1;
                }
                if i <= j {
                    if i != j {
                        self.items.swap(i as usize, j as usize);
                    }
                    if middle == i {
                        middle = j;
                    } else if middle == j {
                        middle = i;
                    }
                    i += 1;
                    j -= 1;
                }
            }
            if j > left as isize {
                self.sort_part(left, j as usize);
            }
            left = i as usize;
        }
    }

    /// Keeps the texts in order from now on.
    pub fn set_sorted(&mut self, is_sorted: bool) {
        if is_sorted && !self.is_sorted {
            self.sort();
        }
        self.is_sorted = is_sorted;
    }

    /// All texts as lines.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (item, _) in &self.items {
            text.push_str(item);
            text.push_str("\r\n");
        }
        text
    }

    fn replace(&mut self, texts: impl IntoIterator<Item = String>) -> Result<()> {
        self.items.clear();
        for text in texts {
            self.add(&text, 0)?;
        }
        Ok(())
    }

    /// Takes the texts from lines.
    pub fn set_text(&mut self, text: &str) -> Result<()> {
        self.replace(lines(text))
    }

    /// All texts, with delimiters between them.
    pub fn delimited(&self, delimiter: char, quote: char) -> String {
        if let [(text, _)] = self.items.as_slice()
            && text.is_empty()
        {
            return format!("{quote}{quote}");
        }
        let is_special = |character: char| {
            character == '\0'
                || character == delimiter
                || character == quote
                || !self.is_strict && is_blank(character)
        };
        let mut out = Vec::new();
        for (text, _) in &self.items {
            // A zero ends a text of Windows, so nothing behind it is looked at.
            let first = text.chars().find(|character| is_special(*character));
            out.push(match first {
                Some('\0') | None => text.clone(),
                Some(_) if quote == '\0' => text.clone(),
                Some(_) => {
                    let doubled = text.replace(quote, &format!("{quote}{quote}"));
                    format!("{quote}{doubled}{quote}")
                }
            });
        }
        out.join(&delimiter.to_string())
    }

    /// Takes the texts from one with delimiters.
    pub fn set_delimited(&mut self, text: &str, delimiter: char, quote: char) -> Result<()> {
        let texts = split(text, delimiter, quote, self.is_strict);
        self.replace(texts)
    }
}

/// Splits a text into its lines.
pub fn lines(text: &str) -> Vec<String> {
    let text = text.split('\0').next().unwrap_or_default();
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        lines.push(rest[..end].to_owned());
        rest = &rest[end..];
        rest = rest.strip_prefix('\r').unwrap_or(rest);
        rest = rest.strip_prefix('\n').unwrap_or(rest);
    }
    lines
}

fn split(text: &str, delimiter: char, quote: char, is_strict: bool) -> Vec<String> {
    let text = text.split('\0').next().unwrap_or_default();
    let mut characters = text.chars().peekable();
    let mut texts = Vec::new();
    let is_space = |character: &char| !is_strict && is_blank(*character);
    while characters.next_if(is_space).is_some() {}
    while let Some(&first) = characters.peek() {
        let mut item = String::new();
        if first == quote {
            characters.next();
            while let Some(character) = characters.next() {
                if character == quote && characters.next_if_eq(&quote).is_none() {
                    break;
                }
                item.push(character);
            }
        } else {
            while let Some(character) =
                characters.next_if(|next| *next != delimiter && !is_space(next))
            {
                item.push(character);
            }
        }
        texts.push(item);
        while characters.next_if(is_space).is_some() {}
        if characters.next_if_eq(&delimiter).is_some() {
            if characters.peek().is_none() {
                texts.push(String::new());
            }
            while characters.next_if(is_space).is_some() {}
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare(a: &str, b: &str, is_case_sensitive: bool) -> Ordering {
        match is_case_sensitive {
            true => a.cmp(b),
            false => a.to_lowercase().cmp(&b.to_lowercase()),
        }
    }

    fn list(texts: &[&str]) -> StringList {
        let mut list = StringList::new("TStringList", compare);
        for text in texts {
            list.add(text, 0).unwrap();
        }
        list
    }

    fn texts(list: &StringList) -> Vec<&str> {
        list.items.iter().map(|(text, _)| text.as_str()).collect()
    }

    #[test]
    fn a_text_becomes_lines_and_back() {
        let mut own = list(&[]);
        own.set_text("a\r\nb\n\rc").unwrap();
        assert_eq!(texts(&own), ["a", "b", "", "c"]);
        assert_eq!(own.text(), "a\r\nb\r\n\r\nc\r\n");
        assert_eq!(lines("a\r\n"), ["a"]);
    }

    #[test]
    fn equal_texts_are_sorted_as_in_delphi() {
        let mut own = list(&["b", "ins", "a", "B"]);
        own.sort();
        assert_eq!(texts(&own), ["a", "B", "b", "ins"]);
    }

    #[test]
    fn windows_checks_less() {
        let mut own = list(&[]);
        (own.is_native, own.is_sorted) = (true, true);
        own.set_text("b\nB\na").unwrap();
        assert_eq!(texts(&own), ["a", "B", "b"]);
        own.insert(0, "z").unwrap();
        assert!(own.insert(9, "z").is_err());
        own.delete(9).unwrap();
        assert_eq!(texts(&own), ["z", "a", "B", "b"]);
    }

    #[test]
    fn delimiters_are_quoted() {
        let mut own = list(&["a", "b c", "d\"e", "f,g", ""]);
        let text = own.delimited(',', '"');
        assert_eq!(text, r#"a,"b c","d""e","f,g","#);
        own.set_delimited(&text, ',', '"').unwrap();
        assert_eq!(texts(&own), ["a", "b c", "d\"e", "f,g", ""]);
        own.set_delimited(" x  y , z", ',', '"').unwrap();
        assert_eq!(texts(&own), ["x", "y", "z"]);
        own.is_strict = true;
        own.set_delimited(" x  y , z", ',', '"').unwrap();
        assert_eq!(texts(&own), [" x  y ", " z"]);
        assert_eq!(list(&[""]).delimited(',', '"'), "\"\"");
    }

    #[test]
    fn a_sorted_list_stays_in_order() {
        let mut own = list(&["b", "A", "c"]);
        own.set_sorted(true);
        assert_eq!(texts(&own), ["A", "b", "c"]);
        assert_eq!(own.add("B", 0), Ok(1));
        assert_eq!(own.items.len(), 3);
        own.duplicates = Duplicates::Error;
        assert!(own.add("a", 0).is_err() && own.insert(0, "x").is_err());
        assert_eq!(own.index_of("C"), Some(2));
        assert_eq!(own.search("bb"), (false, 2));
    }

    #[test]
    fn a_wrong_place_is_an_error() {
        assert_eq!(
            list(&["a"]).index(1).unwrap_err(),
            "List index out of bounds (1).  TStringList range is 0..0"
        );
        assert_eq!(
            list(&[]).delete(-1).unwrap_err(),
            "List index out of bounds (-1).  TStringList is empty"
        );
    }
}
