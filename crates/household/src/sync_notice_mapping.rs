//! Turns problems with received changes into notices, and those into what the
//! page shows.

use mentalibra_core::{
    area_merge::MergeProblem,
    household::{DeviceId, Household},
    received_area_rules::ReceivedAreaProblem,
};

use crate::{
    dialog::{SyncNoticeKind, SyncNoticeSummary},
    sync_notices::SyncNotice,
};

impl From<(MergeProblem, DeviceId)> for SyncNotice {
    fn from((problem, sender): (MergeProblem, DeviceId)) -> Self {
        match problem {
            MergeProblem::Split => Self::SplitHistory(sender),
            MergeProblem::DifferentAreas | MergeProblem::Rejected(_) => {
                Self::InvalidChanges(sender)
            }
        }
    }
}

impl From<(ReceivedAreaProblem, DeviceId)> for SyncNotice {
    fn from((problem, sender): (ReceivedAreaProblem, DeviceId)) -> Self {
        match problem {
            ReceivedAreaProblem::NewerApp => Self::AppUpdateNeeded,
            ReceivedAreaProblem::Invalid => Self::InvalidChanges(sender),
        }
    }
}

impl From<(SyncNotice, &Household)> for SyncNoticeSummary {
    fn from((notice, household): (SyncNotice, &Household)) -> Self {
        let (kind, device_id) = match notice {
            SyncNotice::AppUpdateNeeded => (SyncNoticeKind::AppUpdateNeeded, None),
            SyncNotice::InvalidChanges(id) => (SyncNoticeKind::InvalidChanges, Some(id)),
            SyncNotice::SplitHistory(id) => (SyncNoticeKind::SplitHistory, Some(id)),
            SyncNotice::UnusableKey(id) => (SyncNoticeKind::UnusableKey, Some(id)),
            SyncNotice::NewerEntries(id) => (SyncNoticeKind::NewerEntries, Some(id)),
            SyncNotice::ManyEntries(id) => (SyncNoticeKind::ManyEntries, Some(id)),
            SyncNotice::ThisDeviceRemoved => (SyncNoticeKind::ThisDeviceRemoved, None),
            SyncNotice::UnusableSheet => (SyncNoticeKind::UnusableSheet, None),
        };
        let mut devices = household.devices.iter();
        Self {
            kind,
            device_name: devices
                .find(|device| Some(device.device_id) == device_id)
                .map(|device| device.name.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::device_log::EntryId;
    use mentalibra_core::{
        household::{HouseholdDraft, Timestamp},
        household_factory::HouseholdFactory,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;

    #[test]
    fn problems_become_notices_about_the_sender() {
        let sender = DeviceId::from_bytes([1; 16]);
        let merge = |problem: MergeProblem| SyncNotice::from((problem, sender));
        assert_eq!(merge(MergeProblem::Split), SyncNotice::SplitHistory(sender));
        for problem in [
            MergeProblem::DifferentAreas,
            MergeProblem::Rejected("no".into()),
        ] {
            assert_eq!(merge(problem), SyncNotice::InvalidChanges(sender));
        }
        assert_eq!(
            SyncNotice::from((ReceivedAreaProblem::NewerApp, sender)),
            SyncNotice::AppUpdateNeeded
        );
        assert_eq!(
            SyncNotice::from((ReceivedAreaProblem::Invalid, sender)),
            SyncNotice::InvalidChanges(sender)
        );
    }

    #[test]
    fn the_page_reads_the_name_of_the_device() {
        let ids = SecretProvider::draw_new_household_keys().ids;
        let draft = HouseholdDraft {
            household_name: "Sample household".into(),
            member_name: "Alex".into(),
            device_name: "Test phone".into(),
        };
        let household =
            HouseholdFactory::create(&draft, &ids, EntryId([1; 32]), Timestamp { unix_millis: 0 });
        let phone = ids.device_id;
        for (notice, kind) in [
            (
                SyncNotice::InvalidChanges(phone),
                SyncNoticeKind::InvalidChanges,
            ),
            (
                SyncNotice::SplitHistory(phone),
                SyncNoticeKind::SplitHistory,
            ),
            (SyncNotice::UnusableKey(phone), SyncNoticeKind::UnusableKey),
        ] {
            assert_eq!(
                SyncNoticeSummary::from((notice, &household)),
                SyncNoticeSummary {
                    kind,
                    device_name: Some("Test phone".into()),
                }
            );
        }
        for (notice, kind) in [
            (SyncNotice::AppUpdateNeeded, SyncNoticeKind::AppUpdateNeeded),
            (SyncNotice::UnusableSheet, SyncNoticeKind::UnusableSheet),
            (
                SyncNotice::SplitHistory(DeviceId::from_bytes([0; 16])),
                SyncNoticeKind::SplitHistory,
            ),
        ] {
            assert_eq!(
                SyncNoticeSummary::from((notice, &household)),
                SyncNoticeSummary {
                    kind,
                    device_name: None,
                }
            );
        }
    }
}
