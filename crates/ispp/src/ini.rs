//! Reading and writing INI files, with the semantics of `GetPrivateProfileString` and `WritePrivateProfileString`.

use crate::strutil::{same_path, trim};

fn section_name(line: &str) -> Option<&str> {
    let body = trim(line).strip_prefix('[')?;
    Some(trim(body.split(']').next().unwrap_or(body)))
}

fn key_of(line: &str) -> Option<(&str, &str)> {
    let l = trim(line);
    if l.starts_with(';') {
        return None;
    }
    l.split_once('=').map(|(k, v)| (trim(k), trim(v)))
}

/// Reads a value. `None` if the section or key does not exist.
pub(crate) fn read(text: &str, section: &str, name: &str) -> Option<String> {
    let mut lines = text
        .lines()
        .skip_while(|l| !section_name(l).is_some_and(|s| same_path(s, section)));
    lines.next()?;
    let (_, v) = lines
        .take_while(|l| section_name(l).is_none())
        .filter_map(key_of)
        .find(|(k, _)| same_path(k, name))?;
    let unquoted = ['"', '\''].iter().find_map(|&q| {
        (v.len() >= 2)
            .then(|| v.strip_prefix(q)?.strip_suffix(q))
            .flatten()
    });
    Some(unquoted.unwrap_or(v).to_owned())
}

/// Returns the whole content of the file after a value is written.
pub(crate) fn write(text: &str, section: &str, name: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let entry = |key: &str| format!("{key}={value}");
    match lines
        .iter()
        .position(|l| section_name(l).is_some_and(|s| same_path(s, section)))
    {
        None => {
            lines.push(format!("[{section}]"));
            lines.push(entry(name));
        }
        Some(start) => {
            let end = lines[start + 1..]
                .iter()
                .position(|l| section_name(l).is_some())
                .map_or(lines.len(), |n| start + 1 + n);
            let hit = (start + 1..end)
                .find(|&i| key_of(&lines[i]).is_some_and(|(k, _)| same_path(k, name)));
            if let Some(i) = hit {
                let key = key_of(&lines[i]).map_or(name, |(k, _)| k).to_owned();
                lines[i] = entry(&key);
            } else {
                let mut at = end;
                while at > start + 1 && trim(&lines[at - 1]).is_empty() {
                    at -= 1;
                }
                lines.insert(at, entry(name));
            }
        }
    }
    lines.iter().flat_map(|l| [l.as_str(), "\r\n"]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_values() {
        let t = "; c\r\n[A]\r\nx = 1 \r\n;y=2\r\nq=\"a b\"\r\n[b]\r\nx=2\r\n";
        assert_eq!(read(t, "a", "X").as_deref(), Some("1"));
        assert_eq!(read(t, "B", "x").as_deref(), Some("2"));
        assert_eq!(read(t, "a", "q").as_deref(), Some("a b"));
        assert_eq!(read(t, "a", "y"), None);
        assert_eq!(read(t, "zz", "x"), None);
    }

    #[test]
    fn write_values() {
        let t = write("", "S", "k", "1");
        assert_eq!(t, "[S]\r\nk=1\r\n");
        let t = write(&t, "s", "K", "2");
        assert_eq!(t, "[S]\r\nk=2\r\n");
        let t = write("[S]\nk=2\n\n[T]\nz=1\n", "S", "n", "3");
        assert_eq!(t, "[S]\r\nk=2\r\nn=3\r\n\r\n[T]\r\nz=1\r\n");
    }
}
