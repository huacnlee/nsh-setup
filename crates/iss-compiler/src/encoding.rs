// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Text in code pages.

use encoding_rs::Encoding;

const BOM: &[u8] = b"\xef\xbb\xbf";

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetACP() -> u32;
    safe fn IsValidCodePage(code_page: u32) -> i32;
    fn MultiByteToWideChar(
        code_page: u32,
        flags: u32,
        text: *const u8,
        len: i32,
        wide: *mut u16,
        wide_len: i32,
    ) -> i32;
}

/// Whether text can be read from a code page. Other systems than Windows only know the common ones.
pub(crate) fn is_supported(code_page: u16) -> bool {
    #[cfg(windows)]
    if IsValidCodePage(code_page.into()) != 0 {
        return true;
    }
    codepage::to_encoding(code_page).is_some()
}

/// Whether Windows has a code page that this system cannot read.
pub(crate) fn is_windows_only(code_page: u16) -> bool {
    matches!(code_page, 437 | 708 | 720 | 737 | 775 | 850..=870 | 1026 | 1047 | 1140..=1149 | 1361 | 10001..=10082)
        && !is_supported(code_page)
}

/// Decodes text with the code pages of Windows.
#[cfg(windows)]
fn decode_with_system(data: &[u8], code_page: u16) -> Option<String> {
    const MB_ERR_INVALID_CHARS: u32 = 8;
    if data.is_empty() {
        return Some(String::new());
    }
    let len = i32::try_from(data.len()).ok()?;
    let convert = |wide: &mut [u16]| {
        // SAFETY: Both buffers have the lengths that are passed. A length of 0 asks for the one that is needed.
        unsafe {
            MultiByteToWideChar(
                code_page.into(),
                MB_ERR_INVALID_CHARS,
                data.as_ptr(),
                len,
                wide.as_mut_ptr(),
                wide.len() as i32,
            )
        }
    };
    let mut wide = vec![0; usize::try_from(convert(&mut [])).ok()?];
    if convert(&mut wide) == 0 {
        return None;
    }
    String::from_utf16(&wide).ok()
}

/// The code page for programs that do not use Unicode.
fn system_code_page() -> u16 {
    #[cfg(windows)]
    {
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
    let Some(encoding): Option<&Encoding> = codepage::to_encoding(code_page) else {
        #[cfg(windows)]
        return decode_with_system(data, code_page);
        #[cfg(not(windows))]
        return None;
    };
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
