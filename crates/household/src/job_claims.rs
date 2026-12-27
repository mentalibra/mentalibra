//! Making sure that only one device works on a job.

use std::time::Duration;

use mentalibra_core::{
    job::{DueJob, JobClaim, JobOutcome},
    job_claim_factory::JobClaimFactory,
    job_document_mapper::JobDocumentMapper,
    job_result_factory::JobResultFactory,
    job_rules::JobRules,
};
use mentalibra_store::keys::KeyedArea;
use tracing::warn;

use crate::{
    area_changes::AreaChanges, clock_provider::ClockProvider, partner_sync::PartnerSync,
    session::Session,
};

/// Many slow devices must not use up the claim before the work begins. The
/// last call may take four more minutes, which leaves enough of the ten.
const SYNC_TIME: Duration = Duration::from_mins(3);

/// Claims jobs for this device and releases them again.
#[derive(Debug)]
pub struct JobClaims {
    session: Session,
    changes: AreaChanges,
    partner_sync: PartnerSync,
}

impl JobClaims {
    pub const fn new(session: Session, changes: AreaChanges, partner_sync: PartnerSync) -> Self {
        Self {
            session,
            changes,
            partner_sync,
        }
    }

    /// Writes a claim, syncs, and looks whether it still stands. `None` if
    /// another device works on the job or has finished it in the meantime.
    ///
    /// Devices that cannot reach each other may both get it, and so may two
    /// that claim it while they sync with each other. Whatever a job does must
    /// bear that.
    pub fn request(&self, due: &DueJob) -> Option<JobClaim> {
        let claim = self.write_claim(due)?;
        self.partner_sync.run_within(SYNC_TIME);
        self.holds(due, &claim).then_some(claim)
    }

    /// Writes how the run ended, unless the claim was lost: then the result of
    /// the other device counts. Returns whether it was written.
    pub fn finish(&self, due: &DueJob, claim: &JobClaim, outcome: JobOutcome) -> bool {
        let saved = self.changes.save_quietly(|open| {
            let now = ClockProvider::read_clock();
            let KeyedArea { document, key } = open.into_area(due.area_id)?;
            let current = JobDocumentMapper::find(&document, due.job.job_id)?.job;
            if !JobRules::is_won(&current, &due.job, claim, now) {
                return None;
            }
            let result = JobResultFactory::create(&current, claim.device_id, outcome, now);
            let document = JobDocumentMapper::write_result(document, current.job_id, &result);
            Some(vec![KeyedArea { document, key }])
        });
        saved.unwrap_or_else(|error| {
            warn!("the result of a job was not saved: {error}");
            false
        })
    }

    /// Whether the claim is the one that counts.
    fn holds(&self, due: &DueJob, claim: &JobClaim) -> bool {
        let now = ClockProvider::read_clock();
        let open = self.session.read_syncable_household();
        open.and_then(|open| open.into_area(due.area_id))
            .and_then(|area| JobDocumentMapper::find(&area.document, due.job.job_id))
            .is_some_and(|current| JobRules::is_won(&current.job, &due.job, claim, now))
    }

    /// Nobody else can change the area here at the same time. What another
    /// device claimed since the job was chosen must not be overwritten.
    fn write_claim(&self, due: &DueJob) -> Option<JobClaim> {
        let mut written = None;
        let saved = self.changes.save_quietly(|open| {
            let now = ClockProvider::read_clock();
            let device_id = open.keyring.device_id;
            let KeyedArea { document, key } = open.into_area(due.area_id)?;
            let current = JobDocumentMapper::find(&document, due.job.job_id)?.job;
            if !JobRules::is_free(&current, &due.job, device_id, now) {
                return None;
            }
            let claim = JobClaimFactory::create(device_id, now);
            written = Some(claim);
            let document = JobDocumentMapper::write_claim(document, current.job_id, &claim);
            Some(vec![KeyedArea { document, key }])
        });
        match saved {
            Ok(_) => written,
            Err(error) => {
                warn!("a job was not claimed: {error}");
                None
            }
        }
    }
}

/// A job to try things out with.
#[cfg(test)]
pub(crate) mod test_data {
    use mentalibra_core::{
        household::{FeedId, JobId, Timestamp},
        job::{Job, JobKind},
        job_document_mapper::JobDocumentMapper,
    };

    use crate::sync_interactors::test_data::TestHome;

    pub(crate) const JOB: JobId = JobId::from_bytes([7; 16]);

    /// In the family area, due for a long time.
    pub(crate) fn add_job(home: &TestHome) {
        let job = Job {
            job_id: JOB,
            kind: JobKind::Feed(FeedId::from_bytes([8; 16])),
            needs: Vec::new(),
            every_minutes: 15,
            next_run_at: Timestamp { unix_millis: 0 },
            claim: None,
            last_run: None,
        };
        let (mut area, _) = home.open_areas();
        area.document = JobDocumentMapper::write(area.document, &job);
        home.changes().commit(area).unwrap();
    }

    pub(crate) fn find_job(home: &TestHome) -> Job {
        let (area, _) = home.open_areas();
        let found = JobDocumentMapper::find(&area.document, JOB);
        found.expect("the job is there").job
    }
}

#[cfg(test)]
mod tests {
    use mentalibra_core::{
        household::{AreaDocument, DeviceId},
        job::JobTrigger,
        server_problem::ServerProblem,
    };
    use mentalibra_sync::sync_peer_provider::test_data::{loopback_peers, try_for_a_while};

    use super::*;
    use crate::{
        household_invitation_rules::HouseholdInvitationPurpose,
        household_jobs::HouseholdJobs,
        job_claims::test_data::{JOB, add_job, find_job},
        sync_interactors::test_data::TestHome,
    };

    /// A phone and a laptop that both know the job.
    fn homes() -> (TestHome, TestHome) {
        let mut peers = loopback_peers(2).into_iter();
        let phone = TestHome::founded(peers.next().unwrap());
        add_job(&phone);
        let own = HouseholdInvitationPurpose::OwnDevice;
        let laptop = phone.invite(peers.next().unwrap(), own);
        (phone, laptop)
    }

    fn claims(home: &TestHome) -> JobClaims {
        let partner_sync = home.sync.partner_sync();
        JobClaims::new(home.session.clone(), home.changes(), partner_sync)
    }

    fn due(home: &TestHome) -> DueJob {
        DueJob {
            job: find_job(home),
            area_id: home.open_areas().0.key.area_id,
        }
    }

    fn change_job(home: &TestHome, change: impl FnOnce(AreaDocument) -> AreaDocument) {
        let (mut area, _) = home.open_areas();
        area.document = change(area.document);
        home.changes().commit(area).unwrap();
    }

    fn claim_of(home: &TestHome, device_id: DeviceId) -> JobClaim {
        let claim = JobClaimFactory::create(device_id, ClockProvider::read_clock());
        change_job(home, |area| {
            JobDocumentMapper::write_claim(area, JOB, &claim)
        });
        claim
    }

    #[test]
    fn a_claimed_job_is_left_alone_until_its_result_arrives() {
        let (phone, laptop) = homes();
        phone.sync.start_answering();
        laptop.sync.start_answering();
        let due_on_laptop = due(&laptop);
        let due = due(&phone);
        // The first call may come before the laptop can be found.
        let claim = try_for_a_while(|| {
            let claim = claims(&phone).request(&due);
            find_job(&laptop).claim.and(claim)
        })
        .expect("the laptop hears of the claim");
        phone.sync_until(|| find_job(&laptop).claim == Some(claim));
        assert_eq!(claims(&laptop).request(&due_on_laptop), None);
        assert_eq!(find_job(&laptop).claim, Some(claim));

        assert!(claims(&phone).finish(&due, &claim, JobOutcome::Succeeded(0)));
        phone.sync_until(|| find_job(&laptop).last_run.is_some());
        let job = find_job(&laptop);
        assert_eq!(job, find_job(&phone));
        assert_eq!(job.claim, None);
        assert_eq!(job.last_run.unwrap().device_id, phone.device_id());
        assert_eq!(claims(&laptop).request(&due_on_laptop), None, "it is done");
    }

    /// Both claim it before either hears of the other.
    #[test]
    fn exactly_one_of_two_devices_keeps_the_job() {
        let (phone, laptop) = homes();
        let on_laptop = due(&laptop);
        let of_laptop = claims(&laptop).request(&on_laptop).unwrap();
        phone.sync.start_answering();
        laptop.sync.start_answering();
        let on_phone = due(&phone);
        let of_phone = claims(&phone).write_claim(&on_phone).unwrap();
        phone.sync_until(|| find_job(&phone).claim == find_job(&laptop).claim);

        let outcome = JobOutcome::Failed(ServerProblem::NotReachable);
        let finished = [
            claims(&phone).finish(&on_phone, &of_phone, outcome),
            claims(&laptop).finish(&on_laptop, &of_laptop, outcome),
        ];
        assert_eq!(finished.iter().filter(|finished| **finished).count(), 1);
        phone.sync_until(|| find_job(&phone) == find_job(&laptop));
        assert_eq!(find_job(&phone).last_run.unwrap().failed_runs, 1);
    }

    #[test]
    fn a_change_during_the_run_is_not_planned_away() {
        let (phone, _laptop) = homes();
        let chosen = due(&phone);
        let claim = claims(&phone).request(&chosen).unwrap();
        let mut changed = chosen.job.clone();
        changed.next_run_at = ClockProvider::read_clock();
        change_job(&phone, |area| JobDocumentMapper::write(area, &changed));
        assert!(!claims(&phone).finish(&chosen, &claim, JobOutcome::Succeeded(0)));
        assert_eq!(find_job(&phone).next_run_at, changed.next_run_at);
    }

    #[test]
    fn devices_that_are_not_called_in_time_count_as_not_reached() {
        let (phone, laptop) = homes();
        phone.sync.start_answering();
        laptop.sync.start_answering();
        phone.sync_until(|| find_job(&laptop) == find_job(&phone));
        let claim = claim_of(&phone, phone.device_id());
        phone.sync.partner_sync().run_within(Duration::ZERO);
        assert_eq!(find_job(&laptop).claim, None);
        let is_missing = || {
            let laptop = [laptop.device_id()];
            let signals = phone.sync.wake_signals();
            !signals
                .take_due(&laptop, std::time::Instant::now())
                .signals
                .is_empty()
        };
        assert!(is_missing());
        phone.sync_until(|| find_job(&laptop).claim == Some(claim));
    }

    #[test]
    fn jobs_in_the_private_area_are_left_alone() {
        let (phone, _laptop) = homes();
        let (_, mut private) = phone.open_areas();
        private.document = JobDocumentMapper::write(private.document, &find_job(&phone));
        phone.changes().commit(private).unwrap();
        let (jobs, _) = HouseholdJobs::list(phone.session.read_open_household());
        let family = phone.open_areas().0.key.area_id;
        let areas: Vec<_> = jobs.iter().map(|entry| entry.area_id).collect();
        assert_eq!(areas, [family]);
        let keys = phone.session.read_locked_keyring().background.unwrap();
        let mut background = phone.open_area(keys.area_key.area_id);
        background.document = JobDocumentMapper::write(background.document, &find_job(&phone));
        phone.changes().commit(background).unwrap();
        let (jobs, _) = HouseholdJobs::list(phone.session.read_open_household());
        assert_eq!(jobs.len(), 2);
    }

    #[test]
    fn a_claim_that_came_in_between_is_not_overwritten() {
        let (phone, laptop) = homes();
        let chosen = due(&phone);
        let claim = claim_of(&phone, laptop.device_id());
        assert_eq!(claims(&phone).request(&chosen), None);
        assert_eq!(find_job(&phone).claim, Some(claim));
    }

    #[test]
    fn a_result_without_the_claim_is_discarded() {
        let (phone, laptop) = homes();
        let chosen = due(&phone);
        let claim = claims(&phone).request(&chosen).unwrap();
        assert!(claims(&phone).holds(&chosen, &claim));
        claim_of(&phone, laptop.device_id());
        assert!(!claims(&phone).holds(&chosen, &claim), "lost to the laptop");
        let before = find_job(&phone);
        assert!(!claims(&phone).finish(&chosen, &claim, JobOutcome::Succeeded(0)));
        assert_eq!(find_job(&phone), before);
    }

    #[test]
    fn a_job_that_is_gone_is_neither_claimed_nor_brought_back() {
        let (phone, _laptop) = homes();
        let chosen = due(&phone);
        let claim = claims(&phone).request(&chosen).unwrap();
        change_job(&phone, |area| JobDocumentMapper::remove(area, JOB));
        assert!(!claims(&phone).finish(&chosen, &claim, JobOutcome::Succeeded(0)));
        assert_eq!(claims(&phone).request(&chosen), None);
        let (family, _) = phone.open_areas();
        assert_eq!(JobDocumentMapper::list(&family.document), []);
    }

    /// What a removed device claims reaches nobody, and does not stop anyone.
    #[test]
    fn a_removed_device_cannot_keep_a_job_from_the_others() {
        let (phone, removed) = homes();
        phone.sync.start_answering();
        removed.sync.start_answering();
        phone.remove(removed.device_id());
        for _ in 0..3 {
            claims(&removed).request(&due(&removed));
        }
        let chosen = due(&phone);
        let claim = claims(&phone).request(&chosen).unwrap();
        claims(&removed).request(&due(&removed));
        assert!(claims(&phone).finish(&chosen, &claim, JobOutcome::Succeeded(0)));
        assert_eq!(
            find_job(&phone).last_run.unwrap().device_id,
            phone.device_id()
        );
    }

    #[test]
    fn a_locked_app_still_does_shared_jobs() {
        let (phone, _laptop) = homes();
        let chosen = due(&phone);
        let mut app = phone.device.launch_app(&phone.session);
        app.start();
        assert!(!phone.session.is_open());
        let claim = claims(&phone).request(&chosen).unwrap();
        assert!(claims(&phone).finish(&chosen, &claim, JobOutcome::Succeeded(0)));
        let jobs = HouseholdJobs::list(phone.session.read_syncable_household().unwrap()).0;
        assert!(jobs[0].job.last_run.is_some());
    }

    #[test]
    fn the_job_is_chosen_only_while_it_is_due() {
        let (phone, _laptop) = homes();
        let jobs = HouseholdJobs::new(phone.session.clone());
        let status = mentalibra_core::job::DeviceStatus {
            device_id: phone.device_id(),
            has_mains_power: true,
            seen_at: ClockProvider::read_clock(),
        };
        let list = || jobs.list_due(JobTrigger::Scheduled, &status, ClockProvider::read_clock());
        let chosen = list();
        assert_eq!(chosen, [due(&phone)]);
        let claim = claims(&phone).request(&chosen[0]).unwrap();
        claims(&phone).finish(&chosen[0], &claim, JobOutcome::Succeeded(0));
        assert_eq!(list(), []);
    }
}
