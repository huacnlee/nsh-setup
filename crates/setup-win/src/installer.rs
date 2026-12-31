// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Products of Windows Installer.

use crate::{
    error::{Code, Result},
    library::{self, Returned},
    path_in_system,
    text::{from_wide, wide_zero},
};

const NO_MORE_ITEMS: u32 = 259;
const MORE_DATA: u32 = 234;

/// The version of the first product with an upgrade code, or `None` if there is no such product.
pub fn related_product_version(upgrade_code: &str) -> Result<Option<String>> {
    let library = library::load(&path_in_system("msi.dll"), false)?;
    let enumerate = library::function(library, "MsiEnumRelatedProductsW")?;
    let info = library::function(library, "MsiGetProductInfoW")?;
    let status = |returned: Returned| Code::status(returned.integer as u32);
    let code = wide_zero(upgrade_code);
    let mut product = [0_u16; 39];
    // SAFETY: the text ends with a zero, and there is room for a product code.
    let found = status(unsafe {
        library::call(
            enumerate,
            &[code.as_ptr() as u64, 0, 0, product.as_mut_ptr() as u64],
        )
    });
    match found {
        Err(Code(NO_MORE_ITEMS)) => return Ok(None),
        found => found?,
    }
    let property = wide_zero("VersionString");
    let mut version = vec![0_u16; 17];
    let mut length = 16_u32;
    for _ in 0..2 {
        // SAFETY: the texts end with a zero, and the buffer is as long as said.
        let found = status(unsafe {
            library::call(
                info,
                &[
                    product.as_ptr() as u64,
                    property.as_ptr() as u64,
                    version.as_mut_ptr() as u64,
                    &raw mut length as u64,
                ],
            )
        });
        match found {
            Err(Code(MORE_DATA)) => {
                length += 1;
                version = vec![0; length as usize];
            }
            found => {
                found?;
                return Ok(Some(from_wide(&version[..length as usize])));
            }
        }
    }
    Err(Code(MORE_DATA))
}
