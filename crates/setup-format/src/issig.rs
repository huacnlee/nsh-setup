// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! `.issig` signature files and the public keys that verify them.

use std::fmt;

use p256::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier};
use sha2::{Digest, Sha256};

/// Larger files are malformed.
const SIZE_LIMIT: usize = 2500;

/// A public key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicKey {
    x: [u8; 32],
    y: [u8; 32],
}

/// Why a signature does not verify a file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerifyError {
    /// The signature file is not in the format.
    Malformed,
    /// None of the allowed keys made the signature.
    KeyNotFound,
    /// The signature does not match what the file says.
    Bad,
}

/// What a signature file says of the signed file, once verified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signed {
    /// The file name, or an empty text when the signature does not have it.
    pub file_name: String,
    /// The size.
    pub size: u64,
    /// The SHA-256 digest.
    pub hash: [u8; 32],
    /// The ID of the key that made the signature.
    pub key_id: String,
}

impl PublicKey {
    /// Creates a key from its coordinates in hexadecimal.
    ///
    /// # Errors
    ///
    /// Returns a message when one of them is not 64 hexadecimal digits.
    pub fn new(x: &str, y: &str) -> Result<Self, &'static str> {
        Ok(Self {
            x: parse_hash(x)?,
            y: parse_hash(y)?,
        })
    }

    /// Reads the text of a key file. Returns `None` when it is malformed.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = Lines(text);
        let format = lines.value("format", false)?;
        let key_id = lines.hash("key-id")?;
        let key = Self {
            x: lines.hash("public-x")?,
            y: lines.hash("public-y")?,
        };
        // The key of a private key file has the same first lines.
        match format {
            "issig-public-key" => {}
            "issig-private-key" => drop(lines.hash("private-d")?),
            _ => return None,
        }
        (lines.0.is_empty() && key.id_bytes() == key_id).then_some(key)
    }

    /// The ID, which is a digest of the key.
    #[must_use]
    pub fn id(&self) -> String {
        to_hex(&self.id_bytes())
    }

    /// Whether an ID, in any case, is this key's.
    #[must_use]
    pub fn has_id(&self, id: &str) -> bool {
        parse_hash(id) == Ok(self.id_bytes())
    }

    /// The coordinates in hexadecimal.
    #[must_use]
    pub fn coordinates(&self) -> (String, String) {
        (to_hex(&self.x), to_hex(&self.y))
    }

    fn id_bytes(&self) -> [u8; 32] {
        Sha256::new()
            .chain_update(self.x)
            .chain_update(self.y)
            .finalize()
            .into()
    }

    fn verifies(&self, hash: &[u8; 32], r: [u8; 32], s: [u8; 32]) -> bool {
        let point = [&[4][..], &self.x, &self.y].concat();
        let (Ok(key), Ok(signature)) = (
            VerifyingKey::from_sec1_bytes(&point),
            Signature::from_scalars(r, s),
        ) else {
            return false;
        };
        key.verify_prehash(hash, &signature).is_ok()
    }
}

/// Decodes a signature or key file. Returns an empty text, which is malformed, for one that is not valid.
#[must_use]
pub fn decode(data: &[u8]) -> &str {
    let valid = |b: &u8| matches!(b, b'\n' | b'\r' | 32..=126 | 128..=244);
    if data.len() > SIZE_LIMIT || !data.iter().all(valid) {
        return "";
    }
    std::str::from_utf8(data).unwrap_or("")
}

/// Verifies the text of a signature file with the allowed keys.
///
/// The caller compares the result with the file itself.
///
/// # Errors
///
/// Returns an error when the text is malformed, or when no allowed key made the signature.
pub fn verify(text: &str, allowed: &[PublicKey]) -> Result<Signed, VerifyError> {
    let malformed = VerifyError::Malformed;
    if text.encode_utf16().count() > SIZE_LIMIT {
        return Err(malformed);
    }
    if allowed.is_empty() {
        return Err(VerifyError::KeyNotFound);
    }
    let mut lines = Lines(text);
    let has_name = match lines.value("format", false) {
        Some("issig-v1") => false,
        Some("issig-v2") => true,
        _ => return Err(malformed),
    };
    let read = |lines: &mut Lines<'_>| {
        let quoted = |lines: &mut Lines<'_>, name| {
            if has_name {
                lines.value(name, true).map(str::to_owned)
            } else {
                Some(String::new())
            }
        };
        let file_name = quoted(lines, "file-name")?;
        let size = lines.value("file-size", false)?;
        let is_number = (1..=16).contains(&size.len()) && size.bytes().all(|b| b.is_ascii_digit());
        if !is_number || size.len() > 1 && size.starts_with('0') {
            return None;
        }
        let hash = lines.hash("file-hash")?;
        let tag = quoted(lines, "file-tag")?;
        let key_id = lines.hash("key-id")?;
        let signature = (lines.hash("sig-r")?, lines.hash("sig-s")?);
        lines.0.is_empty().then_some((
            file_name,
            size.parse::<u64>().ok()?,
            hash,
            tag,
            key_id,
            signature,
        ))
    };
    let (file_name, size, hash, tag, key_id, (r, s)) = read(&mut lines).ok_or(malformed)?;
    let key = allowed
        .iter()
        .find(|key| key.id_bytes() == key_id)
        .ok_or(VerifyError::KeyNotFound)?;

    let mut digest = Sha256::new();
    if has_name {
        for text in [&file_name, &tag] {
            digest.update((text.len() as u32).to_le_bytes());
            digest.update(text);
        }
    }
    digest.update(size.to_le_bytes());
    digest.update(hash);
    if key.verifies(&digest.finalize().into(), r, s) {
        Ok(Signed {
            file_name,
            size,
            hash,
            key_id: to_hex(&key_id),
        })
    } else {
        Err(VerifyError::Bad)
    }
}

/// Reads a SHA-256 digest written as 64 hexadecimal digits.
///
/// # Errors
///
/// Returns a message when it is not.
pub fn parse_hash(text: &str) -> Result<[u8; 32], &'static str> {
    if text.encode_utf16().count() != 64 {
        return Err("Invalid string length");
    }
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid digit character");
    }
    let mut hash = [0; 32];
    for (at, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).unwrap_or(0);
    }
    Ok(hash)
}

/// Writes bytes as lowercase hexadecimal digits.
#[must_use]
pub fn to_hex(bytes: &[u8]) -> String {
    use fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// The lines that are left to read.
struct Lines<'a>(&'a str);

impl<'a> Lines<'a> {
    /// Reads a line of a name and a value. The line must end with a line break.
    fn value(&mut self, name: &str, quoted: bool) -> Option<&'a str> {
        let (line, rest) = self.0.split_once('\n')?;
        let line = line.strip_suffix('\r').unwrap_or(line);
        let value = line.strip_prefix(name)?.strip_prefix(' ')?;
        let value = if quoted {
            value.strip_prefix('"')?.strip_suffix('"')?
        } else {
            value
        };
        if value.contains(['"', '\r']) {
            return None;
        }
        self.0 = rest;
        Some(value)
    }

    fn hash(&mut self, name: &str) -> Option<[u8; 32]> {
        let value = self.value(name, false)?;
        if value.bytes().any(|b| b.is_ascii_uppercase()) {
            None
        } else {
            parse_hash(value).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{SigningKey, signature::hazmat::PrehashSigner};

    use super::*;

    /// The key `def01` that Inno Setup publishes.
    const KEY: &str = "format issig-public-key\r\n\
        key-id def0147c3bbc17ab99bf7b7a9c2de1390283f38972152418d7c2a4a7d7131a38\r\n\
        public-x e3e943066aff8f28d2219fd71c9ffff4c8d1aa26bc4225434be67180ab5e242d\r\n\
        public-y e419041c3f54551e86a1c47f387005cd535dfc9d64339b30d37f9a4f7866b650\r\n";

    fn sign(name: &str, size: u64, hash: [u8; 32]) -> (PublicKey, String) {
        let private = SigningKey::from_slice(&[7; 32]).unwrap();
        let point = private.verifying_key().to_sec1_point(false);
        let key = PublicKey {
            x: (*point.x().unwrap()).into(),
            y: (*point.y().unwrap()).into(),
        };
        let mut digest = Sha256::new();
        digest.update((name.len() as u32).to_le_bytes());
        digest.update(name);
        digest.update(0_u32.to_le_bytes());
        digest.update(size.to_le_bytes());
        digest.update(hash);
        let signature: Signature = private.sign_prehash(&digest.finalize()).unwrap();
        let (r, s) = signature.split_bytes();
        let text = format!(
            "format issig-v2\nfile-name \"{name}\"\nfile-size {size}\nfile-hash {}\nfile-tag \"\"\nkey-id {}\n\
             sig-r {}\nsig-s {}\n",
            to_hex(&hash),
            key.id(),
            to_hex(&r),
            to_hex(&s)
        );
        (key, text)
    }

    #[test]
    fn reads_a_published_key() {
        let key = PublicKey::parse(KEY).unwrap();
        assert!(key.has_id("DEF0147c3bbc17ab99bf7b7a9c2de1390283f38972152418d7c2a4a7d7131a38"));
        let (x, y) = key.coordinates();
        assert_eq!(PublicKey::new(&x, &y), Ok(key));
        assert_eq!(PublicKey::parse(&KEY.replace("def01", "def02")), None);
        assert_eq!(PublicKey::parse(KEY.trim_end()), None);
        assert_eq!(PublicKey::new("12", &y), Err("Invalid string length"));
    }

    #[test]
    fn verifies_signatures() {
        let (key, text) = sign("Grüße.exe", 42, [3; 32]);
        let published = PublicKey::parse(KEY).unwrap();
        let signed = verify(&text, &[published, key]).unwrap();
        assert_eq!(
            (signed.file_name.as_str(), signed.size, signed.hash),
            ("Grüße.exe", 42, [3; 32])
        );
        assert_eq!(signed.key_id, key.id());
        assert_eq!(verify(&text, &[published]), Err(VerifyError::KeyNotFound));
        assert_eq!(
            verify(&text.replace("file-size 42", "file-size 43"), &[key]),
            Err(VerifyError::Bad)
        );
        assert_eq!(
            verify(&text.replace("file-size 42", "file-size 042"), &[key]),
            Err(VerifyError::Malformed)
        );
        assert_eq!(
            verify(&format!("{text}\n"), &[key]),
            Err(VerifyError::Malformed)
        );
        assert_eq!(verify("", &[key]), Err(VerifyError::Malformed));
    }
}
