//! The master key and the AES-256-GCM sealing of provider API keys
//! (ADR-0005). The master key lives only in the server's environment, so a
//! database dump holds nothing but ciphertext.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};

/// Length of an AES-GCM nonce in bytes.
const NONCE_LEN: usize = 12;

/// The 256-bit key that encrypts every provider API key. Never printed.
#[derive(Clone)]
pub struct MasterKey(Key<Aes256Gcm>);

/// Why a master key could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the master key must be 64 hex characters (32 bytes), e.g. from `openssl rand -hex 32`")]
pub struct MasterKeyError;

impl MasterKey {
    /// Reads 32 bytes written as 64 hex characters (surrounding whitespace
    /// is ignored).
    pub fn from_hex(text: &str) -> Result<Self, MasterKeyError> {
        let text = text.trim();
        if text.len() != 64 || !text.is_ascii() {
            return Err(MasterKeyError);
        }
        let mut bytes = [0u8; 32];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let pair = std::str::from_utf8(pair).map_err(|_| MasterKeyError)?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| MasterKeyError)?;
        }
        Ok(Self(bytes.into()))
    }

    /// A fresh random key (tests, or a first-time setup helper).
    pub fn generate() -> Self {
        Self(Aes256Gcm::generate_key(OsRng))
    }

    /// A key of its own for `purpose` (an HMAC key, say), so the master key
    /// itself never signs anything. The same master key and purpose always
    /// give the same bytes.
    pub(crate) fn derive(&self, purpose: &str) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update(b"ai-video-generator/derived-key/");
        hash.update(purpose.as_bytes());
        hash.update([0]);
        hash.update(self.0.as_slice());
        hash.finalize().into()
    }

    /// The key as 64 lowercase hex characters, the form `from_hex` reads.
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Encrypts `plaintext`, bound to `context` (authenticated, not secret).
    /// Returns the fresh nonce and the ciphertext.
    pub(crate) fn seal(&self, context: &str, plaintext: &str) -> (Vec<u8>, Vec<u8>) {
        let nonce = Aes256Gcm::generate_nonce(OsRng);
        let ciphertext = Aes256Gcm::new(&self.0)
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: context.as_bytes(),
                },
            )
            .expect("AES-GCM encryption of a short key cannot fail");
        (nonce.to_vec(), ciphertext)
    }

    /// Decrypts what [`MasterKey::seal`] produced for the same `context`.
    /// `None` when the master key or context differ or the data was altered.
    pub(crate) fn open(&self, context: &str, nonce: &[u8], ciphertext: &[u8]) -> Option<String> {
        if nonce.len() != NONCE_LEN {
            return None;
        }
        let plaintext = Aes256Gcm::new(&self.0)
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: context.as_bytes(),
                },
            )
            .ok()?;
        String::from_utf8(plaintext).ok()
    }
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(..)")
    }
}
