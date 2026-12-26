//! Finds new versions of the app, checks them and installs them.
//!
//! None of this needs a household: an update may be what makes a broken one
//! open again.

pub mod app_build_provider;
pub mod app_updates;
pub mod connection_provider;
pub mod installer_provider;
pub mod package_digest;
pub mod release;
pub mod release_provider;
pub mod release_verifier;
#[cfg(test)]
mod test_data;
pub mod update;
pub mod update_file_provider;
pub mod update_interactors;
pub mod update_notice_factory;
pub mod update_rules;
