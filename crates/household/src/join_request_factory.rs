//! Creates the request of a device that wants to join.

use mentalibra_core::{device_log::JoinOffer, household::JoinRequest};
use mentalibra_store::{
    keys::{DeviceSecrets, JoiningDevice},
    message_signer::MessageSigner,
};

#[derive(Debug)]
pub struct JoinRequestFactory;

impl JoinRequestFactory {
    /// A new device on its own side.
    pub fn create_device(device_secrets: DeviceSecrets, device_name: &str) -> JoiningDevice {
        JoiningDevice {
            device_name: device_name.trim().to_owned(),
            public_keys: device_secrets.public_keys(),
            device_secrets,
        }
    }

    /// Agrees to exactly this offer. Only the public keys leave the device.
    pub fn create(device: &JoiningDevice, offer: &JoinOffer) -> JoinRequest {
        JoinRequest {
            device_name: device.device_name.clone(),
            public_keys: device.public_keys,
            consent: MessageSigner::sign_consent(offer, &device.device_secrets),
        }
    }
}
