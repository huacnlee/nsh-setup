// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Addresses of files on web servers.

use std::fmt;

/// The parts of an address.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Url {
    /// `http` or `https`, or something else, in lower case.
    pub scheme: String,
    /// The name of the user, as it is written.
    pub user: String,
    /// The password of the user, as it is written.
    pub password: String,
    /// The name of the server.
    pub host: String,
    /// The port, when it is not the usual one.
    pub port: Option<u16>,
    /// The path, which starts with a slash.
    pub path: String,
    /// What follows the path: the query with its question mark, and the fragment with its number sign.
    pub rest: String,
}

/// Whether a byte can stand in an address as it is. `%` is there as well, as escapes stay what they are.
fn is_plain(byte: u8, more: &[u8]) -> bool {
    byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=%".contains(&byte) || more.contains(&byte)
}

/// What a path can have besides the plain characters.
const PATH: &[u8] = b":@/";
/// What a server is sent of a query.
const QUERY: &[u8] = b":@/?";
/// What an address shows after its path.
const REST: &[u8] = b":@/?#{}|^`";

fn escape(text: &str, more: &[u8]) -> String {
    text.bytes()
        .map(|byte| match is_plain(byte, more) {
            true => char::from(byte).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect()
}

/// Splits `text` before the first of the characters.
fn split_before<'a>(text: &'a str, characters: &[char]) -> (&'a str, &'a str) {
    text.split_at(text.find(characters).unwrap_or(text.len()))
}

/// Removes `.` and `..` from a path.
fn resolve(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let mut last_is_dir = false;
    for part in path.split('/').skip(1) {
        last_is_dir = matches!(part, "." | "..");
        match part {
            "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    let end = if last_is_dir { "/" } else { "" };
    format!("/{}{end}", parts.join("/")).replace("//", "/")
}

impl Url {
    /// Reads an address. Returns `None` when it has no scheme or no server.
    pub fn parse(text: &str) -> Option<Self> {
        let (scheme, rest) = text.trim().split_once(':')?;
        let rest = rest.strip_prefix("//")?;
        let (authority, rest) = split_before(rest, &['/', '?', '#']);
        let (path, rest) = split_before(rest, &['?', '#']);
        let (login, server) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (user, password) = login.split_once(':').unwrap_or((login, ""));
        // An address of version 6 has colons, but in brackets.
        let colon = server.rfind(':').filter(|&at| !server[at..].contains(']'));
        let (host, port) = match colon {
            Some(at) => (&server[..at], Some(&server[at + 1..])),
            None => (server, None),
        };
        let port = match port {
            None | Some("") => None,
            Some(port) => Some(port.parse().ok()?),
        };
        let scheme = scheme.to_ascii_lowercase();
        if host.is_empty() || !scheme.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return None;
        }
        let mut url = Self {
            scheme,
            user: user.to_owned(),
            password: password.to_owned(),
            host: host.to_ascii_lowercase(),
            port: None,
            path: match path {
                "" => "/".to_owned(),
                path => escape(path, PATH),
            },
            rest: escape(rest, REST),
        };
        url.port = port.filter(|&port| port != url.port());
        Some(url)
    }

    /// Whether the connection is encrypted.
    pub fn is_secure(&self) -> bool {
        self.scheme == "https"
    }

    /// The port to connect to.
    pub fn port(&self) -> u16 {
        self.port.unwrap_or(if self.is_secure() { 443 } else { 80 })
    }

    /// What the server is asked for.
    pub fn target(&self) -> String {
        let (query, _) = split_before(&self.rest, &['#']);
        format!("{}{}", self.path, escape(query, QUERY))
    }

    /// Where a server that was asked for this address leads with `location`.
    pub fn join(&self, location: &str) -> Option<Self> {
        if let Some(rest) = location.strip_prefix("//") {
            return Self::parse(&format!("{}://{rest}", self.scheme));
        }
        let (start, _) = split_before(location, &['/', '?', '#']);
        if start.contains(':') {
            return Self::parse(location);
        }
        let (path, rest) = split_before(location, &['?', '#']);
        let path = match path {
            "" => self.path.clone(),
            path if path.starts_with('/') => path.to_owned(),
            path => {
                let dir = self.path.rfind('/').map_or(0, |at| at + 1);
                format!("{}{path}", &self.path[..dir])
            }
        };
        Some(Self {
            path: escape(&resolve(&path), PATH),
            rest: escape(rest, REST),
            ..self.clone()
        })
    }

    /// Whether another address is on the same server.
    pub fn has_same_origin(&self, other: &Self) -> bool {
        self.scheme == other.scheme
            && self.host.eq_ignore_ascii_case(&other.host)
            && self.port() == other.port()
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://", self.scheme)?;
        if !self.user.is_empty() {
            // The original escapes what is escaped already.
            let escape = |text: &str| escape(text, b"").replace('%', "%25");
            f.write_str(&escape(&self.user))?;
            if !self.password.is_empty() {
                write!(f, ":{}", escape(&self.password))?;
            }
            f.write_str("@")?;
        }
        f.write_str(&self.host)?;
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        write!(f, "{}{}", self.path, self.rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_writes() {
        for (text, out) in [
            ("http://example.com", "http://example.com/"),
            ("HTTPS://example.com:443/a b", "https://example.com/a%20b"),
            (
                "http://e.com:8080/x?y=1&z=%20#f",
                "http://e.com:8080/x?y=1&z=%20#f",
            ),
            ("http://[::1]:81/", "http://[::1]:81/"),
            ("http://[::1]/", "http://[::1]/"),
            ("http://e.com?q", "http://e.com/?q"),
        ] {
            assert_eq!(Url::parse(text).unwrap().to_string(), out);
        }
        for text in ["", "abc", "http:", "http://", "http://e.com:x/", "/a/b"] {
            assert_eq!(Url::parse(text), None, "{text}");
        }
    }

    #[test]
    fn has_logins() {
        let url = Url::parse("http://me%40x:p%3Aq@e.com/f").unwrap();
        assert_eq!(
            (url.user.as_str(), url.password.as_str()),
            ("me%40x", "p%3Aq")
        );
        assert_eq!(url.to_string(), "http://me%2540x:p%253Aq@e.com/f");
    }

    #[test]
    fn joins() {
        let url = Url::parse("http://e.com:81/a/b?c").unwrap();
        for (location, out) in [
            ("https://f.com/x", "https://f.com/x"),
            ("//f.com/x", "http://f.com/x"),
            ("/x?y", "http://e.com:81/x?y"),
            ("x", "http://e.com:81/a/x"),
            ("../x/", "http://e.com:81/x/"),
            ("./", "http://e.com:81/a/"),
            ("?z", "http://e.com:81/a/b?z"),
        ] {
            assert_eq!(url.join(location).unwrap().to_string(), out, "{location}");
        }
        assert!(url.has_same_origin(&Url::parse("http://E.com:81/").unwrap()));
        assert!(!url.has_same_origin(&Url::parse("http://e.com/").unwrap()));
    }

    #[test]
    fn has_targets() {
        assert_eq!(Url::parse("http://e.com/a?b#c").unwrap().target(), "/a?b");
        let url = Url::parse("http://E.com/a?{b}").unwrap();
        assert_eq!(url.target(), "/a?%7Bb%7D");
        assert_eq!(url.to_string(), "http://e.com/a?{b}");
    }
}
