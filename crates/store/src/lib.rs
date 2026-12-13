//! Encrypted storage and key management.
//!
//! Every area is encrypted with its own [`AreaKey`](keys::AreaKey). The device
//! keeps these keys in its [`Keyring`](keys::Keyring): the family key opens
//! with the device, the personal key only with the app PIN.

mod aead;
pub mod key_wrapper;
pub mod keyring_codec;
pub mod keys;
pub mod pin_key_deriver;
pub mod secret_provider;
