//! Creates the request of a device that wants to join.

use mentalibra_core::household::JoinRequest;
use mentalibra_store::keys::{DeviceSecrets, JoiningDevice};

#[derive(Debug)]
pub struct JoinRequestFactory;

impl JoinRequestFactory {
    /// The request of a new device. Only the public keys leave it.
    pub fn create(device_secrets: DeviceSecrets, device_name: &str) -> JoiningDevice {
        JoiningDevice {
            request: JoinRequest {
                device_name: device_name.trim().to_owned(),
                public_keys: device_secrets.public_keys(),
            },
            device_secrets,
        }
    }
}
