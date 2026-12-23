//! Checks setup input and the vault parameters read from the keyring.

use mentalibra_core::household::StoreProblem;
use mentalibra_store::{keys::VaultWrap, pin_key_deriver::PinKeyDeriver};

use crate::dialog::InputProblem;

const MIN_PASSWORD_LENGTH: usize = 12;
// XChaCha20-Poly1305 adds a 16-byte tag to the 32-byte area key.
const WRAPPED_KEY_LENGTH: usize = 48;

#[derive(Debug)]
pub struct VaultRules;

impl VaultRules {
    pub fn check_set_up(
        password: &str,
        loss_confirmed: bool,
        private_open: bool,
        vault_exists: bool,
    ) -> Result<&str, Vec<InputProblem>> {
        let checks = [
            (
                password.chars().count() < MIN_PASSWORD_LENGTH,
                InputProblem::PasswordTooShort,
            ),
            (!loss_confirmed, InputProblem::VaultLossNotConfirmed),
            (!private_open, InputProblem::PrivateAreaLocked),
            (vault_exists, InputProblem::VaultAlreadyExists),
        ];
        let problems: Vec<_> = checks
            .into_iter()
            .filter_map(|(invalid, problem)| invalid.then_some(problem))
            .collect();
        if problems.is_empty() {
            Ok(password)
        } else {
            Err(problems)
        }
    }

    pub fn check_parameters(wrap: &VaultWrap) -> Result<(), StoreProblem> {
        if wrap.wrapped.ciphertext.len() == WRAPPED_KEY_LENGTH
            && PinKeyDeriver::is_vault_cost_allowed(&wrap.pin_parameters)
        {
            Ok(())
        } else {
            Err(StoreProblem::AreaDamaged(wrap.wrapped.area_id))
        }
    }
}
