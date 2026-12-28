//! Encrypted storage and key management.
//!
//! Every area is encrypted with its own [`AreaKey`](keys::AreaKey). The device
//! keeps these keys in its [`Keyring`](keys::Keyring): the family key opens
//! with the device, the personal key only with the app PIN.

mod aead;
pub mod area_store;
pub mod background_key_deriver;
pub mod backup;
pub mod backup_codec;
pub mod backup_envelope;
pub mod backup_part_rules;
pub mod backup_settings_store;
pub mod device_log_store;
pub mod encryptor;
pub mod household_file_provider;
pub mod household_store;
pub mod key_matcher;
pub mod key_wrapper;
pub mod keyring_codec;
pub mod keyring_protector;
pub mod keyring_store;
pub mod keys;
pub mod keystore_provider;
pub mod message_signer;
pub mod pin_key_deriver;
pub mod reminder_store;
pub mod save_error;
pub mod secret_provider;
pub mod shown_notice_store;
pub mod wake_number_store;
