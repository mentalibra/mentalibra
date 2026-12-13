//! XChaCha20-Poly1305 with a random nonce, the one cipher used for storage.

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305,
    aead::{Aead, Payload},
};
use zeroize::Zeroizing;

use crate::keys::Secret;

pub(crate) const NONCE_LENGTH: usize = 24;

/// Encrypts `plaintext` and binds `header` to it without hiding it.
pub(crate) fn seal(key: &Secret, header: &[u8], plaintext: &[u8]) -> ([u8; NONCE_LENGTH], Vec<u8>) {
    // 24 random bytes never repeat in practice, so no counter is needed.
    let nonce = crate::secret_provider::draw_bytes();
    let payload = Payload {
        msg: plaintext,
        aad: header,
    };
    let ciphertext = XChaCha20Poly1305::new(key.expose().into())
        .encrypt(&nonce.into(), payload)
        .expect("area documents are far smaller than the cipher's limit");
    (nonce, ciphertext)
}

/// The plaintext, or `None` if key, header, nonce or ciphertext do not match.
pub(crate) fn open(
    key: &Secret,
    header: &[u8],
    nonce: &[u8; NONCE_LENGTH],
    ciphertext: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    let payload = Payload {
        msg: ciphertext,
        aad: header,
    };
    XChaCha20Poly1305::new(key.expose().into())
        .decrypt(nonce.into(), payload)
        .ok()
        .map(Zeroizing::new)
}
