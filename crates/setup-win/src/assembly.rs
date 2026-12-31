// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.
// Its code for Fusion is based on LibFusion.pas, copyright (c) 2009 by RemObjects Software.

//! The global assembly cache of the .NET Framework.

use std::{
    ffi::c_void,
    ptr::{NonNull, null, null_mut},
};

use crate::{
    library::{self, Library},
    text::wide_zero,
};

type Hresult = i32;

/// The methods of `IAssemblyCache`, in their order.
#[repr(C)]
struct Methods {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    uninstall:
        unsafe extern "system" fn(*mut c_void, u32, *const u16, *const c_void, *mut u32) -> Hresult,
    query_info: usize,
    create_item: usize,
    create_scavenger: usize,
    install: unsafe extern "system" fn(*mut c_void, u32, *const u16, *const c_void) -> Hresult,
}

/// What became of an assembly that was to leave the cache.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Disposition(pub u32);

impl Disposition {
    /// It is gone.
    pub const UNINSTALLED: Self = Self(2);

    /// Its name in the documentation of Fusion.
    pub fn name(self) -> &'static str {
        match self.0 {
            1 => "still in use",
            2 => "uninstalled",
            3 => "already uninstalled",
            4 => "delete pending",
            5 => "has install references",
            6 => "reference not found",
            _ => "unknown",
        }
    }
}

/// Why the cache cannot be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenError {
    /// The library is not there, or is one for another processor.
    Load,
    /// The library has no such function.
    Function,
    /// The function made no cache.
    Create,
}

/// The cache, for as long as its library is loaded.
pub struct AssemblyCache {
    library: Library,
    cache: Option<NonNull<*const Methods>>,
}

impl AssemblyCache {
    /// Opens the cache with `Fusion.dll` of a version of the .NET Framework.
    ///
    /// # Safety
    /// The file must be that library.
    pub unsafe fn open(path: &str) -> Result<Self, OpenError> {
        type Create = unsafe extern "system" fn(*mut *mut c_void, u32) -> Hresult;
        let library = library::load(path, false).map_err(|_| OpenError::Load)?;
        let mut this = Self {
            library,
            cache: None,
        };
        let create =
            library::function(library, "CreateAssemblyCache").map_err(|_| OpenError::Function)?;
        let mut cache = null_mut();
        // SAFETY: this is the type of the function, and there is room for the address of the cache.
        unsafe {
            let create: Create = std::mem::transmute(create.address());
            create(&raw mut cache, 0);
        }
        this.cache = NonNull::new(cache.cast());
        match this.cache {
            Some(_) => Ok(this),
            None => Err(OpenError::Create),
        }
    }

    fn call(&self, method: impl FnOnce(&Methods, *mut c_void) -> Hresult) -> Result<(), i32> {
        let cache = self.cache.expect("an open cache is there");
        // SAFETY: an interface starts with the address of its methods, and lives until `self` is dropped.
        let result = method(unsafe { &**cache.as_ptr() }, cache.as_ptr().cast());
        match result {
            0.. => Ok(()),
            error => Err(error),
        }
    }

    /// Puts a file into the cache, also when it is there already. An error is an `HRESULT`.
    pub fn install(&self, path: &str) -> Result<(), i32> {
        const FORCE_REFRESH: u32 = 2;
        let path = wide_zero(path);
        // SAFETY: the path ends with a zero, and the last value may be null.
        self.call(|methods, cache| unsafe {
            (methods.install)(cache, FORCE_REFRESH, path.as_ptr(), null())
        })
    }

    /// Takes an assembly out of the cache, by its full name, and returns what became of it. An error is an `HRESULT`.
    pub fn uninstall(&self, name: &str) -> Result<Disposition, i32> {
        let name = wide_zero(name);
        let mut disposition = 0;
        // SAFETY: the name ends with a zero, the third value may be null, and there is room for the number.
        self.call(|methods, cache| unsafe {
            (methods.uninstall)(cache, 0, name.as_ptr(), null(), &raw mut disposition)
        })?;
        Ok(Disposition(disposition))
    }
}

impl Drop for AssemblyCache {
    fn drop(&mut self) {
        // SAFETY: nothing uses the cache or its library after this.
        unsafe {
            if let Some(cache) = self.cache {
                ((**cache.as_ptr()).release)(cache.as_ptr().cast());
            }
            library::free(self.library);
        }
    }
}
