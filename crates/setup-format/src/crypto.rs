// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Encryption by a password: XChaCha20, with a key that PBKDF2 derives.

use chacha20::{
    XChaCha20,
    cipher::{KeyIvInit, StreamCipher},
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// What is encrypted.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum EncryptionUse {
    /// Nothing.
    #[default]
    None,
    /// The files.
    Files,
    /// The files and the settings (`Encryption=full`).
    Full,
}

/// What an installer needs to derive the key from a password.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct EncryptionHeader {
    /// What is encrypted.
    pub usage: EncryptionUse,
    /// The salt of the key.
    pub salt: [u8; 16],
    /// The iterations of the key derivation.
    pub iterations: u32,
    /// The nonce that every chunk's nonce is made from.
    pub nonce: [u8; 24],
    /// The encrypted form of zeros, by which a password is recognized.
    pub password_test: [u8; 4],
}

/// An encryption key.
#[derive(Clone)]
pub struct Key([u8; 32]);

/// What a stream of encrypted data is for. Each has a nonce of its own.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stream {
    /// The chunk that starts at an offset of a slice.
    Chunk {
        /// The slice in which the chunk starts.
        first_slice: u32,
        /// Where the chunk starts in that slice.
        start_offset: u64,
    },
    /// The settings.
    Data,
    /// The password test.
    PasswordTest,
}

impl EncryptionHeader {
    /// Creates a header with a random salt and nonce, and the key for a password.
    ///
    /// # Errors
    ///
    /// Returns an error when the system has no random numbers to give.
    #[cfg(feature = "compress")]
    pub fn create(
        usage: EncryptionUse,
        password: &str,
        iterations: u32,
    ) -> std::io::Result<(Self, Key)> {
        let mut header = Self {
            usage,
            iterations,
            ..Self::default()
        };
        getrandom::fill(&mut header.salt).map_err(std::io::Error::other)?;
        getrandom::fill(&mut header.nonce).map_err(std::io::Error::other)?;
        let key = header.derive_key(password);
        header.password_test = header.password_test_for(&key);
        Ok((header, key))
    }

    /// Returns the key for a password, or `None` when it is the wrong password.
    #[must_use]
    pub fn unlock(&self, password: &str) -> Option<Key> {
        let key = self.derive_key(password);
        (self.password_test_for(&key) == self.password_test).then_some(key)
    }

    /// Returns the cipher of a stream. Encryption and decryption are the same operation.
    #[must_use]
    pub fn cipher(&self, key: &Key, stream: Stream) -> Cipher {
        let (offset, slice) = match stream {
            // Slice numbers stay far below the numbers used for the other streams.
            Stream::Chunk {
                first_slice,
                start_offset,
            } => (start_offset, first_slice),
            Stream::PasswordTest => (0, u32::MAX),
            Stream::Data => (0, u32::MAX - 1),
        };
        let mut nonce = self.nonce;
        let unique = offset.to_le_bytes().into_iter().chain(slice.to_le_bytes());
        for (byte, value) in nonce.iter_mut().zip(unique) {
            *byte ^= value;
        }
        Cipher(XChaCha20::new(&key.0.into(), &nonce.into()))
    }

    /// Returns the key for a password, whether it is the right one or not.
    #[must_use]
    pub fn derive_key(&self, password: &str) -> Key {
        let mut key = [0; 32];
        pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &self.salt, self.iterations, &mut key);
        Key(key)
    }

    fn password_test_for(&self, key: &Key) -> [u8; 4] {
        let mut test = [0; 4];
        self.cipher(key, Stream::PasswordTest).apply(&mut test);
        test
    }
}

/// Encrypts or decrypts a stream from its start.
pub struct Cipher(XChaCha20);

impl Cipher {
    /// Encrypts or decrypts the next bytes in place.
    pub fn apply(&mut self, data: &mut [u8]) {
        self.0.apply_keystream(data);
    }
}

#[cfg(all(test, feature = "compress"))]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_password() {
        let (header, key) = EncryptionHeader::create(EncryptionUse::Files, "secret", 10).unwrap();
        assert_eq!(header.unlock("secret").unwrap().0, key.0);
        assert!(header.unlock("Secret").is_none());
    }

    #[test]
    fn streams_differ() {
        let (header, key) = EncryptionHeader::create(EncryptionUse::Files, "secret", 10).unwrap();
        let first = |stream| {
            let mut data = [0; 16];
            header.cipher(&key, stream).apply(&mut data);
            data
        };
        let chunk = |first_slice, start_offset| Stream::Chunk {
            first_slice,
            start_offset,
        };
        let streams = [
            chunk(0, 0),
            chunk(0, 1),
            chunk(1, 0),
            Stream::Data,
            Stream::PasswordTest,
        ]
        .map(first);
        for (i, a) in streams.iter().enumerate() {
            assert!(!streams[i + 1..].contains(a));
        }
    }
}
