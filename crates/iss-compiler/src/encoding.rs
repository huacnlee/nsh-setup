// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Text in code pages.

use encoding_rs::Encoding;

const BOM: &[u8] = b"\xef\xbb\xbf";

/// Whether text can be read from a code page.
pub(crate) fn is_supported(code_page: u16) -> bool {
    codepage::to_encoding(code_page).is_some()
}

/// The code page for programs that do not use Unicode.
fn system_code_page() -> u16 {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            safe fn GetACP() -> u32;
        }
        u16::try_from(GetACP()).unwrap_or(1252)
    }
    #[cfg(not(windows))]
    {
        1252
    }
}

/// Decodes text in a code page, where 0 is that of the system. Returns `None` when it is not valid.
pub(crate) fn decode(data: &[u8], code_page: u16) -> Option<String> {
    let code_page = if code_page == 0 {
        system_code_page()
    } else {
        code_page
    };
    let encoding: &Encoding = codepage::to_encoding(code_page)?;
    encoding
        .decode_without_bom_handling_and_without_replacement(data)
        .map(Into::into)
}

/// Decodes a script or messages file: UTF-8 when it is valid, else text in a code page.
pub(crate) fn decode_script(data: &[u8], code_page: u16) -> Option<String> {
    if let Some(data) = data.strip_prefix(BOM) {
        return String::from_utf8(data.to_vec()).ok();
    }
    match std::str::from_utf8(data) {
        Ok(text) => Some(text.to_owned()),
        Err(_) => decode(data, code_page),
    }
}

/// Decodes a file with a script: UTF-8 when it is valid, else text in the code page of the system.
///
/// # Errors
///
/// Returns a message when the text is not valid, or has a null character.
pub fn decode_script_file(data: &[u8]) -> Result<String, String> {
    let text = decode_script(data, 0)
        .ok_or("No mapping for the Unicode character exists in the target multi-byte code page.")?;
    match text.find('\0') {
        Some(at) => Err(format!(
            "Illegal null character on line {}",
            text[..at].matches('\n').count() + 1
        )),
        None => Ok(text),
    }
}

/// Prepares a text file for the installer, which reads Unicode text after a byte order mark, and RTF.
///
/// `convert` returns the code page of text that is neither, or `None` to keep its bytes.
pub(crate) fn text_file<E>(
    data: Vec<u8>,
    convert: impl FnOnce() -> Result<Option<u16>, E>,
) -> Result<Option<Vec<u8>>, E> {
    let is_unicode = data.starts_with(b"\xff\xfe") || data.starts_with(BOM);
    if is_unicode || data.starts_with(b"{\\rtf1") {
        return Ok(Some(data));
    }
    if !data.is_ascii() && std::str::from_utf8(&data).is_ok() {
        return Ok(Some([BOM, &data].concat()));
    }
    let Some(code_page) = convert()? else {
        return Ok(Some(data));
    };
    let Some(text) = decode(&data, code_page) else {
        return Ok(None);
    };
    let units = std::iter::once(0xfeff).chain(text.encode_utf16());
    Ok(Some(units.flat_map(u16::to_le_bytes).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_scripts() {
        assert_eq!(decode_script(b"\xef\xbb\xbfa", 932).as_deref(), Some("a"));
        assert_eq!(decode_script("ä".as_bytes(), 1252).as_deref(), Some("ä"));
        assert_eq!(decode_script(b"\xe4", 1252).as_deref(), Some("ä"));
        assert_eq!(decode_script(b"\x93\xfa", 932).as_deref(), Some("日"));
        assert_eq!(decode_script(b"\x93", 932), None);
        assert_eq!(decode_script(b"\xef\xbb\xbf\xff", 1252), None);
    }

    #[test]
    fn converts_text_files() {
        let convert = |data: &[u8], code_page| {
            text_file(data.to_vec(), || {
                Ok::<_, std::convert::Infallible>(code_page)
            })
            .unwrap()
            .unwrap()
        };
        assert_eq!(convert(b"{\\rtf1 \xe4", Some(1252)), b"{\\rtf1 \xe4");
        assert_eq!(convert("ä".as_bytes(), Some(1252)), "\u{feff}ä".as_bytes());
        assert_eq!(convert(b"\xe4", Some(1252)), b"\xff\xfe\xe4\0");
        assert_eq!(convert(b"\xe4", None), b"\xe4");
    }
}
