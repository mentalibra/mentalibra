//! What the app can do with a household. Knows nothing about the UI.

pub mod area_changes;
pub mod clock_provider;
pub mod dialog;
pub mod household_devices;
pub mod household_invitation_codec;
pub mod household_invitation_rules;
pub mod household_invitations;
mod household_summary_mapping;
pub mod join_approval_envelope;
pub mod join_rules;
pub mod open_household_invitations;
pub mod pairing_interactors;
pub mod pending_join_approval;
pub mod pending_sheet;
pub mod personal_key;
pub mod pin_attempts;
pub mod private_area;
pub mod private_interactors;
pub mod qr_code;
pub mod recovery_code_rules;
pub mod recovery_interactors;
pub mod session;
pub mod setup_interactors;
pub mod setup_rules;
pub mod sheet_layout;
pub mod waiting_request;
