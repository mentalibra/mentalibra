//! Rules for setting up a household.

use mentalibra_core::{
    device_log::{DeviceLog, LogChange},
    household::{Household, HouseholdDraft},
};

use crate::dialog::{HouseholdSummary, InputProblem};

/// Fewest digits of an app PIN.
const MIN_PIN_DIGITS: usize = 6;

/// How far the setup of a household got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupState {
    Ready(HouseholdSummary),
    /// No recovery sheet was confirmed yet.
    SheetMissing(HouseholdSummary),
}

/// Decides what a valid and what a finished setup is.
#[derive(Debug)]
pub struct SetupRules;

impl SetupRules {
    /// The draft without surrounding spaces, or everything wrong with it.
    pub fn check_input(
        draft: &HouseholdDraft,
        pin: &str,
    ) -> Result<HouseholdDraft, Vec<InputProblem>> {
        let draft = HouseholdDraft {
            household_name: draft.household_name.trim().to_owned(),
            member_name: draft.member_name.trim().to_owned(),
            device_name: draft.device_name.trim().to_owned(),
        };
        let problems: Vec<_> = [
            (
                draft.household_name.is_empty(),
                InputProblem::HouseholdNameMissing,
            ),
            (
                draft.member_name.is_empty(),
                InputProblem::MemberNameMissing,
            ),
            (
                draft.device_name.is_empty(),
                InputProblem::DeviceNameMissing,
            ),
            (Self::check_pin(pin).is_err(), InputProblem::PinTooShort),
        ]
        .into_iter()
        .filter_map(|(is_wrong, problem)| is_wrong.then_some(problem))
        .collect();
        if problems.is_empty() {
            Ok(draft)
        } else {
            Err(problems)
        }
    }

    /// Everything wrong with what restoring a household needs.
    pub fn check_restore_input(device_name: &str, pin: &str) -> Vec<InputProblem> {
        let name_problem = device_name
            .is_empty()
            .then_some(InputProblem::DeviceNameMissing);
        let pin_problem = Self::check_pin(pin).err();
        name_problem.into_iter().chain(pin_problem).collect()
    }

    /// Whether the app PIN is long enough.
    pub fn check_pin(pin: &str) -> Result<(), InputProblem> {
        if pin.chars().filter(char::is_ascii_digit).count() < MIN_PIN_DIGITS {
            Err(InputProblem::PinTooShort)
        } else {
            Ok(())
        }
    }

    /// Setup is finished once a recovery sheet was confirmed.
    pub fn determine_setup_state(household: &Household, log: &DeviceLog) -> SetupState {
        let summary = HouseholdSummary::from(household);
        let mut entries = log.entries.values();
        if entries.any(|entry| matches!(entry.entry.change, LogChange::SheetReplaced(_))) {
            SetupState::Ready(summary)
        } else {
            SetupState::SheetMissing(summary)
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::household::{HouseholdId, Member, MemberId, Timestamp};

    use super::*;
    use crate::setup_interactors::test_data::{founding_log, id_of, valid_sheet, write_log};

    const PIN: &str = "123456";

    fn draft(household: &str, member: &str, device: &str) -> HouseholdDraft {
        HouseholdDraft {
            household_name: household.into(),
            member_name: member.into(),
            device_name: device.into(),
        }
    }

    fn household() -> Household {
        let member = |number, name: &str| Member {
            member_id: MemberId::from_bytes([number; 16]),
            name: name.into(),
        };
        Household {
            household_id: HouseholdId::from_bytes([1; 16]),
            name: "Sample household".into(),
            founded_at: Timestamp { unix_millis: 0 },
            members: vec![member(1, "Alex"), member(2, "Robin")],
            device_names: Vec::new(),
            areas: Vec::new(),
            relay_urls: Vec::new(),
        }
    }

    fn summary() -> HouseholdSummary {
        HouseholdSummary {
            household_name: "Sample household".into(),
            member_names: vec!["Alex".into(), "Robin".into()],
        }
    }

    #[test]
    fn valid_input_is_trimmed() {
        assert_eq!(
            SetupRules::check_input(&draft(" Sample household ", "Alex\t", " Phone"), PIN),
            Ok(draft("Sample household", "Alex", "Phone"))
        );
    }

    #[test]
    fn each_missing_name_is_reported() {
        for empty in ["", "  \t"] {
            for (draft, problem) in [
                (draft(empty, "b", "c"), InputProblem::HouseholdNameMissing),
                (draft("a", empty, "c"), InputProblem::MemberNameMissing),
                (draft("a", "b", empty), InputProblem::DeviceNameMissing),
            ] {
                assert_eq!(SetupRules::check_input(&draft, PIN), Err(vec![problem]));
            }
        }
    }

    #[test]
    fn pin_needs_six_digits() {
        let draft = draft("a", "b", "c");
        for pin in ["", "12345", "12345x", "abcdef"] {
            assert_eq!(
                SetupRules::check_input(&draft, pin),
                Err(vec![InputProblem::PinTooShort]),
                "{pin:?}"
            );
        }
        for pin in ["123456", "1234567"] {
            assert!(SetupRules::check_input(&draft, pin).is_ok(), "{pin:?}");
        }
    }

    #[test]
    fn all_problems_are_reported_at_once() {
        assert_eq!(
            SetupRules::check_input(&draft("", "", ""), ""),
            Err(vec![
                InputProblem::HouseholdNameMissing,
                InputProblem::MemberNameMissing,
                InputProblem::DeviceNameMissing,
                InputProblem::PinTooShort,
            ])
        );
    }

    #[test]
    fn setup_is_finished_with_a_recovery_sheet() {
        let (phone, log) = founding_log();
        let state = |log| SetupRules::determine_setup_state(&household(), log);
        assert_eq!(state(&log), SetupState::SheetMissing(summary()));
        let sheet = valid_sheet(1, id_of(&phone)).sheet;
        let log = write_log(&log, &phone, LogChange::SheetReplaced(sheet));
        assert_eq!(state(&log), SetupState::Ready(summary()));
    }
}
