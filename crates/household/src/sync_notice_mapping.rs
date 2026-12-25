//! Turns problems with received changes into notices, and those into what the
//! page shows.

use mentalibra_core::{
    area_merge::MergeProblem,
    device_log::HouseholdAccess,
    household::{DeviceId, Household},
    received_area_rules::ReceivedAreaProblem,
};

use crate::{
    dialog::{SyncNoticeKind, SyncNoticeSummary},
    household_devices::HouseholdDevices,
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

impl From<(SyncNotice, &HouseholdAccess, &Household)> for SyncNoticeSummary {
    fn from((notice, access, household): (SyncNotice, &HouseholdAccess, &Household)) -> Self {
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
        Self {
            kind,
            device_name: device_id
                .and_then(|id| HouseholdDevices::find_name(access, household, id)),
        }
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        device_log::EntryId, household::Timestamp, household_factory::HouseholdFactory,
    };
    use mentalibra_store::secret_provider::SecretProvider;

    use super::*;
    use crate::setup_interactors::test_data::*;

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
        let now = Timestamp { unix_millis: 0 };
        let household = HouseholdFactory::create(&draft(), &ids, EntryId([1; 32]), now);
        let access = access_of(&[device_access(3, ids.member_id, "Test phone")]);
        let phone = access.devices[0].device_id;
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
                SyncNoticeSummary::from((notice, &access, &household)),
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
                SyncNoticeSummary::from((notice, &access, &household)),
                SyncNoticeSummary {
                    kind,
                    device_name: None,
                }
            );
        }
    }
}
