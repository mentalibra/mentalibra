//! Which device does which job, and when.
//!
//! No device is in charge. Each one decides on its own, from what the document
//! of the area says. If two decide the same at the same time, Automerge shows
//! the same claim on both, and only that one counts.

use std::cmp::Reverse;

use crate::{
    household::{AreaId, DeviceId, Timestamp},
    job::{
        DeviceCapability, DeviceStatus, DueJob, Job, JobClaim, JobEntry, JobKind, JobTrigger,
        StatusEntry,
    },
};

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// A device that stops in the middle keeps the others waiting for this long.
pub(crate) const CLAIM_MILLIS: i64 = 10 * MINUTE;
/// The clocks of two devices may differ by this much.
const CLOCK_TOLERANCE: i64 = 5 * MINUTE;
/// How long a device without mains power leaves a job to one that has it.
const PHONE_PAUSE: i64 = 2 * MINUTE;
/// How long another device than the last one waits for that one.
const COMPUTER_PAUSE: i64 = 5 * MINUTE;
const SUBSTITUTE_PAUSE: i64 = 30 * MINUTE;
/// The first pause after a failure. It doubles with every further one.
const RETRY_PAUSE: i64 = 15 * MINUTE;
const LONGEST_RETRY_PAUSE: i64 = 6 * HOUR;
/// A device that said nothing for this long may be anywhere.
const STATUS_LIFETIME: i64 = 36 * HOUR;
const STATUS_RHYTHM: i64 = 24 * HOUR;
/// Another device can have written any interval. Outside of these, a job would
/// never rest or never run again.
const SHORTEST_INTERVAL: u32 = 15;
const LONGEST_INTERVAL: u32 = 7 * 24 * 60;

/// Decides about jobs, without a clock of its own.
#[derive(Debug)]
pub struct JobRules;

impl JobRules {
    /// The jobs this device should run now, the longest overdue first. Those
    /// that others can add to come last.
    pub fn select_due(
        jobs: Vec<JobEntry>,
        statuses: &[StatusEntry],
        trigger: JobTrigger,
        own: &DeviceStatus,
        family_area: AreaId,
        now: Timestamp,
    ) -> Vec<DueJob> {
        let mut due: Vec<_> = jobs
            .into_iter()
            .filter(|entry| is_due(entry, statuses, trigger, own, now))
            .map(|JobEntry { job, area_id }| DueJob { job, area_id })
            .collect();
        due.sort_by_key(|due| {
            let is_requested = trigger == JobTrigger::Requested(due.job.job_id);
            let is_shared = due.area_id == family_area;
            (Reverse(is_requested), is_shared, due.job.next_run_at)
        });
        due
    }

    /// Whether the job is still as it was when this device chose it, and free.
    pub fn is_free(current: &Job, chosen: &Job, device_id: DeviceId, now: Timestamp) -> bool {
        is_unchanged(current, chosen) && !is_claimed_by_other(current, device_id, now)
    }

    /// Whether this claim is the one that counts. A device that took too long
    /// has lost it, and so has one whose job was finished by another one or
    /// changed.
    pub fn is_won(current: &Job, chosen: &Job, claim: &JobClaim, now: Timestamp) -> bool {
        current.claim.as_ref() == Some(claim)
            && is_unchanged(current, chosen)
            && is_valid(claim, now)
    }

    /// Whether the area should say something else about this device.
    pub fn is_outdated(own: &DeviceStatus, statuses: &[StatusEntry], area_id: AreaId) -> bool {
        let stored = find_status(statuses, area_id, own.device_id);
        !stored.is_some_and(|stored| {
            let age = millis_between(stored.seen_at, own.seen_at);
            stored.has_mains_power == own.has_mains_power
                && (-CLOCK_TOLERANCE..STATUS_RHYTHM).contains(&age)
        })
    }

    /// What nobody can do right now, among what the job needs.
    pub fn find_missing_capability(
        entry: &JobEntry,
        statuses: &[StatusEntry],
        now: Timestamp,
    ) -> Option<DeviceCapability> {
        let mut statuses = statuses.iter();
        let is_possible = statuses.any(|status| {
            status.area_id == entry.area_id
                && is_current(&status.status, now)
                && can_do(&status.status, &entry.job)
        });
        let first = entry.job.needs.first().copied();
        first.filter(|_| !is_possible)
    }

    /// How long until the next run, in milliseconds.
    pub(crate) fn find_pause(every_minutes: u32, failed_runs: u32) -> i64 {
        match failed_runs {
            0 => i64::from(every_minutes.clamp(SHORTEST_INTERVAL, LONGEST_INTERVAL)) * MINUTE,
            // Five times doubled is already more than the longest.
            _ => (RETRY_PAUSE << (failed_runs - 1).min(5)).min(LONGEST_RETRY_PAUSE),
        }
    }
}

fn is_due(
    JobEntry { job, area_id }: &JobEntry,
    statuses: &[StatusEntry],
    trigger: JobTrigger,
    own: &DeviceStatus,
    now: Timestamp,
) -> bool {
    if job.kind == JobKind::Unknown
        || !can_do(own, job)
        || is_claimed_by_other(job, own.device_id, now)
    {
        return false;
    }
    if trigger == JobTrigger::Requested(job.job_id) {
        return true;
    }
    let pause = match trigger {
        // Somebody waits for it.
        JobTrigger::Started => 0,
        _ => find_turn(job, statuses, *area_id, own, now),
    };
    find_overdue(job, now).is_some_and(|overdue| overdue >= pause)
}

/// For how long the job has been due. `None` before that.
fn find_overdue(job: &Job, now: Timestamp) -> Option<i64> {
    let overdue = millis_between(job.next_run_at, now);
    if overdue >= 0 {
        return Some(overdue);
    }
    // Further away than any pause: a clock was wrong. Nobody has to wait for
    // the others then.
    let failed_runs = job.last_run.as_ref().map_or(0, |run| run.failed_runs);
    let longest = JobRules::find_pause(job.every_minutes, failed_runs);
    (overdue < -(longest + CLOCK_TOLERANCE)).then_some(i64::MAX)
}

/// How long the job must be overdue before it is up to this device.
fn find_turn(
    job: &Job,
    statuses: &[StatusEntry],
    area_id: AreaId,
    own: &DeviceStatus,
    now: Timestamp,
) -> i64 {
    let last = job.last_run.as_ref().map(|last_run| last_run.device_id);
    let was_own = last == Some(own.device_id);
    if own.has_mains_power {
        let last = last.and_then(|last| find_status(statuses, area_id, last));
        let is_other_expected =
            !was_own && last.is_some_and(|last| last.has_mains_power && is_current(last, now));
        if is_other_expected { COMPUTER_PAUSE } else { 0 }
    } else if was_own {
        PHONE_PAUSE
    } else {
        SUBSTITUTE_PAUSE
    }
}

/// Whoever claims it does not change the job.
fn is_unchanged(current: &Job, chosen: &Job) -> bool {
    let without_claim = |job: &Job| Job {
        claim: None,
        ..job.clone()
    };
    without_claim(current) == without_claim(chosen)
}

fn can_do(status: &DeviceStatus, job: &Job) -> bool {
    job.needs.iter().all(|need| match need {
        DeviceCapability::MainsPower => status.has_mains_power,
        DeviceCapability::Unknown => false,
    })
}

fn is_claimed_by_other(job: &Job, device_id: DeviceId, now: Timestamp) -> bool {
    let claim = job.claim.as_ref();
    claim.is_some_and(|claim| claim.device_id != device_id && is_valid(claim, now))
}

/// A claim from the future, or for longer than allowed, never counts: a wrong
/// clock could block a job for years.
fn is_valid(claim: &JobClaim, now: Timestamp) -> bool {
    millis_between(claim.claimed_at, claim.until) <= CLAIM_MILLIS
        && millis_between(now, claim.claimed_at) <= CLOCK_TOLERANCE
        && now < claim.until
}

fn is_current(status: &DeviceStatus, now: Timestamp) -> bool {
    (-CLOCK_TOLERANCE..STATUS_LIFETIME).contains(&millis_between(status.seen_at, now))
}

/// Only what the area of the job says counts there.
fn find_status(
    statuses: &[StatusEntry],
    area_id: AreaId,
    device_id: DeviceId,
) -> Option<&DeviceStatus> {
    let mut statuses = statuses.iter();
    statuses
        .find(|entry| entry.area_id == area_id && entry.status.device_id == device_id)
        .map(|entry| &entry.status)
}

/// Another device can have written any number.
const fn millis_between(from: Timestamp, until: Timestamp) -> i64 {
    until.unix_millis.saturating_sub(from.unix_millis)
}

#[cfg(test)]
mod tests {
    use automerge::AutoCommit;

    use super::*;
    use crate::{
        household::{AreaDocument, JobId},
        job::{
            JobOutcome, JobResult,
            test_data::{
                FAMILY, JOB, NOON, after_noon, claim, device, in_family, new_job, status, success,
            },
        },
        job_claim_factory::JobClaimFactory,
        job_document_mapper::JobDocumentMapper,
        job_result_factory::JobResultFactory,
        server_problem::ServerProblem,
    };

    const OWN_AREA: AreaId = AreaId::from_bytes([2; 16]);
    const PHONE: bool = false;
    const COMPUTER: bool = true;

    fn moved(at: Timestamp, millis: i64) -> Timestamp {
        Timestamp {
            unix_millis: at.unix_millis + millis,
        }
    }

    fn in_area(job: Job, area_id: AreaId) -> JobEntry {
        JobEntry { job, area_id }
    }

    fn select(job: &Job, others: &[DeviceStatus], own: DeviceStatus, now: Timestamp) -> bool {
        select_after(job, others, own, JobTrigger::Scheduled, now)
    }

    fn select_after(
        job: &Job,
        others: &[DeviceStatus],
        own: DeviceStatus,
        trigger: JobTrigger,
        now: Timestamp,
    ) -> bool {
        let statuses: Vec<_> = others.iter().copied().map(in_family).collect();
        let jobs = vec![in_area(job.clone(), FAMILY)];
        let due = JobRules::select_due(jobs, &statuses, trigger, &own, FAMILY, now);
        !due.is_empty()
    }

    /// Run by this device, due again at noon.
    fn last_run_by(number: u8) -> Job {
        Job {
            last_run: Some(success(number, after_noon(-15))),
            ..new_job()
        }
    }

    /// After how many milliseconds past noon the device takes the job.
    fn find_first(job: &Job, others: &[DeviceStatus], own: DeviceStatus) -> i64 {
        let selected = |millis: &i64| select(job, others, own, moved(NOON, *millis));
        let candidates = [0, 2, 5, 30].map(|minutes| minutes * MINUTE);
        let first = candidates.into_iter().find(selected).unwrap();
        assert!(!selected(&(first - 1)), "not earlier");
        first / MINUTE
    }

    #[test]
    fn whoever_did_it_last_goes_on_and_a_computer_comes_before_a_phone() {
        let laptop = status(1, COMPUTER, NOON);
        let phone = status(2, PHONE, NOON);
        assert_eq!(find_first(&new_job(), &[], laptop), 0);
        assert_eq!(find_first(&new_job(), &[], phone), 30);
        assert_eq!(find_first(&last_run_by(1), &[], laptop), 0);
        assert_eq!(find_first(&last_run_by(1), &[laptop], phone), 30);
        assert_eq!(find_first(&last_run_by(2), &[], phone), 2);
        assert_eq!(find_first(&last_run_by(2), &[phone], laptop), 0);
        assert_eq!(find_first(&last_run_by(3), &[], laptop), 0, "nobody knows");
        let other = status(3, COMPUTER, NOON);
        assert_eq!(find_first(&last_run_by(3), &[other], laptop), 5);
        // On mains power itself, and still the last one.
        assert_eq!(find_first(&last_run_by(1), &[laptop, other], laptop), 0);
    }

    #[test]
    fn an_old_status_does_not_count() {
        let laptop = status(1, COMPUTER, NOON);
        let is_first = |seen_at| {
            let other = status(3, COMPUTER, seen_at);
            select(&last_run_by(3), &[other], laptop, NOON)
        };
        assert!(!is_first(moved(NOON, -36 * HOUR + 1)));
        assert!(is_first(moved(NOON, -36 * HOUR)));
        assert!(!is_first(moved(NOON, 5 * MINUTE)));
        assert!(is_first(moved(NOON, 5 * MINUTE + 1)));
    }

    #[test]
    fn a_status_counts_only_in_its_own_area() {
        let laptop = status(1, COMPUTER, NOON);
        let foreign = StatusEntry {
            status: status(3, COMPUTER, NOON),
            area_id: OWN_AREA,
        };
        let jobs = vec![in_area(last_run_by(3), FAMILY)];
        let due = JobRules::select_due(jobs, &[foreign], JobTrigger::Synced, &laptop, FAMILY, NOON);
        assert_eq!(due.len(), 1);
    }

    #[test]
    fn whoever_uses_the_app_does_not_wait_for_others() {
        let phone = status(2, PHONE, NOON);
        let laptop = [status(1, COMPUTER, NOON)];
        let job = last_run_by(1);
        let started = |now| select_after(&job, &laptop, phone, JobTrigger::Started, now);
        assert!(started(NOON));
        assert!(!started(moved(NOON, -1)));
        let requested = |job_id| {
            let trigger = JobTrigger::Requested(job_id);
            select_after(&job, &laptop, phone, trigger, after_noon(-14))
        };
        assert!(requested(JOB));
        assert!(!requested(JobId::from_bytes([8; 16])));
    }

    #[test]
    fn a_time_further_away_than_any_pause_counts_as_reached() {
        let laptop = status(1, COMPUTER, NOON);
        let mut job = last_run_by(1);
        let limit = moved(NOON, -20 * MINUTE);
        assert!(!select(&job, &[], laptop, limit));
        assert!(select(&job, &[], laptop, moved(limit, -1)));
        assert!(select(&job, &[], status(2, PHONE, NOON), moved(limit, -1)));
        // After failures the pause is longer.
        job.last_run.as_mut().unwrap().failed_runs = 2;
        assert!(!select(&job, &[], laptop, moved(NOON, -35 * MINUTE)));
        assert!(select(&job, &[], laptop, moved(NOON, -35 * MINUTE - 1)));
    }

    #[test]
    fn a_claim_keeps_the_others_away_for_ten_minutes() {
        let laptop = status(1, COMPUTER, NOON);
        let claimed = |claim| Job {
            claim: Some(claim),
            ..new_job()
        };
        let foreign = claimed(claim(2, NOON));
        let end = 10 * MINUTE;
        assert!(!select(&foreign, &[], laptop, moved(NOON, end - 1)));
        assert!(select(&foreign, &[], laptop, moved(NOON, end)));
        assert!(select(&foreign, &[], laptop, moved(NOON, end + 1)));
        // Left behind by this device itself.
        assert!(select(&claimed(claim(1, NOON)), &[], laptop, NOON));
        for trigger in [JobTrigger::Requested(JOB), JobTrigger::Started] {
            assert!(!select_after(&foreign, &[], laptop, trigger, NOON));
        }
    }

    #[test]
    fn a_claim_from_the_future_or_for_too_long_never_counts() {
        let laptop = status(1, COMPUTER, NOON);
        let is_ignored = |claim| {
            let job = Job {
                claim: Some(claim),
                ..new_job()
            };
            select(&job, &[], laptop, NOON)
        };
        assert!(!is_ignored(claim(2, moved(NOON, 5 * MINUTE))));
        assert!(is_ignored(claim(2, moved(NOON, 5 * MINUTE + 1))));
        let until = |millis| JobClaim {
            until: moved(NOON, millis),
            ..claim(2, NOON)
        };
        assert!(!is_ignored(until(10 * MINUTE)));
        assert!(is_ignored(until(10 * MINUTE + 1)));
        assert!(is_ignored(until(i64::MAX - NOON.unix_millis)));
        let endless = JobClaim {
            claimed_at: Timestamp {
                unix_millis: i64::MIN,
            },
            ..until(MINUTE)
        };
        assert!(is_ignored(endless));
    }

    #[test]
    fn a_device_leaves_alone_what_it_cannot_do() {
        let needing = |needs: &[DeviceCapability]| Job {
            needs: needs.to_vec(),
            ..new_job()
        };
        let days_later = after_noon(7 * 24 * 60);
        let can = |needs: &[DeviceCapability], power| {
            let own = status(1, power, days_later);
            select(&needing(needs), &[], own, days_later)
        };
        let power = DeviceCapability::MainsPower;
        assert!(can(&[power], COMPUTER));
        assert!(!can(&[power], PHONE), "not even much later");
        assert!(can(&[], PHONE));
        assert!(!can(&[power, DeviceCapability::Unknown], COMPUTER));
        let unknown = Job {
            kind: JobKind::Unknown,
            ..new_job()
        };
        let own = status(1, COMPUTER, NOON);
        assert!(!select_after(
            &unknown,
            &[],
            own,
            JobTrigger::Requested(JOB),
            NOON
        ));
    }

    #[test]
    fn own_jobs_come_before_any_number_of_shared_ones() {
        let numbered = |number: u16, area_id, next_run_at| {
            let mut bytes = [0; 16];
            bytes[..2].copy_from_slice(&number.to_be_bytes());
            let job = Job {
                job_id: JobId::from_bytes(bytes),
                next_run_at,
                ..new_job()
            };
            in_area(job, area_id)
        };
        let mut jobs: Vec<_> = (0..10_000)
            .map(|number| numbered(number, FAMILY, after_noon(-i64::from(number))))
            .collect();
        jobs.push(numbered(10_001, OWN_AREA, NOON));
        let wanted = jobs[3].job.job_id;
        let own = status(1, COMPUTER, NOON);
        let select = |trigger| JobRules::select_due(jobs.clone(), &[], trigger, &own, FAMILY, NOON);
        let due = select(JobTrigger::Scheduled);
        assert_eq!(due.len(), jobs.len());
        assert_eq!(due[0].area_id, OWN_AREA);
        assert_eq!(due[1].job.next_run_at, after_noon(-9_999));
        let due = select(JobTrigger::Requested(wanted));
        assert_eq!(due[0].job.job_id, wanted);
        assert_eq!(due[1].area_id, OWN_AREA);
    }

    #[test]
    fn a_job_is_free_only_as_it_was_chosen() {
        let chosen = last_run_by(1);
        let is_free = |current: &Job| JobRules::is_free(current, &chosen, device(1), NOON);
        assert!(is_free(&chosen));
        let change = |change: fn(&mut Job)| {
            let mut job = chosen.clone();
            change(&mut job);
            job
        };
        assert!(!is_free(&change(|job| job.claim = Some(claim(2, NOON)))));
        assert!(is_free(&change(|job| job.claim = Some(claim(1, NOON)))));
        assert!(!is_free(&change(|job| job.last_run = None)));
        assert!(!is_free(&change(|job| job.next_run_at = after_noon(1))));
        assert!(!is_free(&change(|job| job.every_minutes += 1)));
        assert!(!is_free(&change(|job| job.kind = JobKind::Unknown)));
    }

    #[test]
    fn a_claim_is_won_until_it_ends_or_somebody_else_finished() {
        let chosen = last_run_by(1);
        let own = claim(1, NOON);
        let claimed = Job {
            claim: Some(own),
            ..chosen.clone()
        };
        let is_won = |current: &Job, now| JobRules::is_won(current, &chosen, &own, now);
        assert!(is_won(&claimed, NOON));
        assert!(is_won(&claimed, moved(NOON, 10 * MINUTE - 1)));
        assert!(!is_won(&claimed, moved(NOON, 10 * MINUTE)));
        assert!(!is_won(&chosen, NOON), "it was released");
        let planned_anew = Job {
            next_run_at: after_noon(1),
            ..claimed.clone()
        };
        assert!(!is_won(&planned_anew, NOON));
        let needs_more = Job {
            needs: vec![DeviceCapability::MainsPower],
            ..claimed.clone()
        };
        assert!(!is_won(&needs_more, NOON));
        for other in [claim(2, NOON), claim(1, moved(NOON, 1))] {
            let current = Job {
                claim: Some(other),
                ..chosen.clone()
            };
            assert!(!is_won(&current, NOON));
        }
        let finished = Job {
            last_run: Some(success(2, NOON)),
            ..claimed
        };
        assert!(!is_won(&finished, NOON));
    }

    #[test]
    fn a_status_is_written_again_when_it_changes_or_after_a_day() {
        let own = status(1, COMPUTER, NOON);
        let is_outdated = |stored: StatusEntry| JobRules::is_outdated(&own, &[stored], FAMILY);
        let at = |millis| in_family(status(1, COMPUTER, moved(NOON, millis)));
        assert!(!is_outdated(at(0)));
        assert!(!is_outdated(at(-24 * HOUR + 1)));
        assert!(is_outdated(at(-24 * HOUR)));
        assert!(!is_outdated(at(5 * MINUTE)));
        assert!(is_outdated(at(5 * MINUTE + 1)), "the clock was wrong");
        assert!(is_outdated(in_family(status(1, PHONE, NOON))));
        assert!(is_outdated(in_family(status(2, COMPUTER, NOON))));
        let elsewhere = StatusEntry {
            area_id: OWN_AREA,
            ..at(0)
        };
        assert!(is_outdated(elsewhere));
    }

    #[test]
    fn what_is_missing_is_what_no_current_device_has() {
        let power = DeviceCapability::MainsPower;
        let entry = |needs: &[DeviceCapability]| {
            let job = Job {
                needs: needs.to_vec(),
                ..new_job()
            };
            in_area(job, FAMILY)
        };
        let find = |needs: &[DeviceCapability], status: StatusEntry| {
            JobRules::find_missing_capability(&entry(needs), &[status], NOON)
        };
        let laptop = in_family(status(1, COMPUTER, NOON));
        assert_eq!(find(&[power], laptop), None);
        assert_eq!(find(&[], in_family(status(1, PHONE, NOON))), None);
        let elsewhere = StatusEntry {
            area_id: OWN_AREA,
            ..laptop
        };
        let old = in_family(status(1, COMPUTER, moved(NOON, -36 * HOUR)));
        for status in [in_family(status(1, PHONE, NOON)), elsewhere, old] {
            assert_eq!(find(&[power], status), Some(power));
        }
    }

    #[test]
    fn the_pause_doubles_up_to_six_hours() {
        assert_eq!(JobRules::find_pause(720, 0), 12 * HOUR);
        let interval = |minutes| JobRules::find_pause(minutes, 0) / MINUTE;
        assert_eq!(
            [0, 15, 10_080, u32::MAX].map(interval),
            [15, 15, 10_080, 10_080]
        );
        let minutes = |failed| JobRules::find_pause(720, failed) / MINUTE;
        let expected = [15, 30, 60, 120, 240, 360, 360];
        assert_eq!([1, 2, 3, 4, 5, 6, u32::MAX].map(minutes), expected);
    }

    /// A device with its own copy of the document and its own clock.
    struct TestDevice {
        status: DeviceStatus,
        area: AreaDocument,
        clock_error: i64,
        is_on: bool,
        working: Option<(DueJob, JobClaim)>,
        change_count: usize,
    }

    impl TestDevice {
        fn now(&self, now: Timestamp) -> Timestamp {
            moved(now, self.clock_error)
        }

        fn job(&self) -> Job {
            JobDocumentMapper::find(&self.area, JOB).unwrap().job
        }

        fn change(&mut self, change: impl FnOnce(AreaDocument) -> AreaDocument) {
            let area = AreaDocument {
                area_id: FAMILY,
                document: std::mem::take(&mut self.area.document),
            };
            self.area = change(area);
            self.area.document.commit();
            self.change_count += 1;
            assert!(self.change_count < 200, "too busy for a night");
        }

        /// Takes the job if it is this device's turn.
        fn request(&mut self, now: Timestamp) {
            let now = self.now(now);
            self.status.seen_at = now;
            let status = self.status;
            let stored = JobDocumentMapper::list_statuses(&self.area);
            if JobRules::is_outdated(&status, &stored, FAMILY) {
                self.change(|area| JobDocumentMapper::write_status(area, &status));
            }
            let due = JobRules::select_due(
                JobDocumentMapper::list(&self.area),
                &JobDocumentMapper::list_statuses(&self.area),
                JobTrigger::Scheduled,
                &self.status,
                FAMILY,
                now,
            );
            if let Some(due) = due.into_iter().next() {
                let claim = JobClaimFactory::create(self.status.device_id, now);
                self.change(|area| JobDocumentMapper::write_claim(area, JOB, &claim));
                self.working = Some((due, claim));
            }
        }

        /// Whether this device still holds its claim.
        fn is_working(&self, now: Timestamp) -> bool {
            self.working.as_ref().is_some_and(|(due, claim)| {
                JobRules::is_won(&self.job(), &due.job, claim, self.now(now))
            })
        }

        /// Returns whether the result counted.
        fn finish(&mut self, now: Timestamp) -> bool {
            let is_won = self.is_working(now);
            let Some((due, _)) = self.working.take() else {
                return false;
            };
            if is_won {
                let device_id = self.status.device_id;
                let outcome = JobOutcome::Succeeded(0);
                let result = JobResultFactory::create(&due.job, device_id, outcome, self.now(now));
                self.change(|area| JobDocumentMapper::write_result(area, JOB, &result));
            }
            is_won
        }
    }

    fn devices(powers: &[bool]) -> Vec<TestDevice> {
        let empty = AreaDocument {
            area_id: FAMILY,
            document: AutoCommit::new(),
        };
        let mut area = JobDocumentMapper::write(empty, &new_job());
        let powers = powers.iter().zip(1..);
        powers
            .map(|(has_power, number)| TestDevice {
                status: status(number, *has_power, NOON),
                area: AreaDocument {
                    area_id: FAMILY,
                    document: area.document.fork(),
                },
                clock_error: 0,
                is_on: true,
                working: None,
                change_count: 0,
            })
            .collect()
    }

    fn sync(devices: &mut [TestDevice], one: usize, other: usize) {
        let [one, other] = devices.get_disjoint_mut([one, other]).unwrap();
        let (one, other) = (&mut one.area.document, &mut other.area.document);
        if one.get_heads() != other.get_heads() {
            one.merge(other).unwrap();
            other.merge(one).unwrap();
        }
    }

    /// Everybody with everybody, twice, so that all know the same.
    fn sync_all(devices: &mut [TestDevice]) {
        for _ in 0..2 {
            for one in 0..devices.len() {
                for other in 0..one {
                    if devices[one].is_on && devices[other].is_on {
                        sync(devices, one, other);
                    }
                }
            }
        }
    }

    #[test]
    fn of_several_claims_at_the_same_time_one_counts_everywhere() {
        for pairs in [
            &[(0, 1), (0, 2), (1, 2), (0, 1)][..],
            &[(1, 2), (0, 1), (0, 2), (1, 2)],
            &[(0, 2), (1, 2), (0, 1), (0, 2)],
        ] {
            let mut devices = devices(&[COMPUTER, COMPUTER, COMPUTER]);
            for device in &mut devices {
                device.request(NOON);
                assert!(device.is_working(NOON), "nobody knows better yet");
            }
            for (one, other) in pairs {
                sync(&mut devices, *one, *other);
            }
            let winners = devices.iter().filter(|device| device.is_working(NOON));
            assert_eq!(winners.count(), 1);
            // The others may have begun. Their results do not count.
            let mut finished = 0;
            for device in &mut devices {
                finished += u32::from(device.finish(after_noon(1)));
            }
            assert_eq!(finished, 1);
            sync_all(&mut devices);
            let results = devices.iter().map(|device| device.job().last_run);
            let mut results: Vec<_> = results.collect();
            results.dedup();
            assert_eq!(results.len(), 1);
            assert!(devices.iter().all(|device| device.job().claim.is_none()));
        }
    }

    #[test]
    fn a_late_result_is_dropped() {
        let mut devices = devices(&[COMPUTER, COMPUTER]);
        devices[0].request(NOON);
        sync_all(&mut devices);
        devices[1].request(after_noon(9));
        assert!(!devices[1].is_working(after_noon(9)), "still claimed");
        devices[1].request(after_noon(10));
        assert!(devices[1].finish(after_noon(11)));
        sync_all(&mut devices);
        assert!(!devices[0].finish(after_noon(12)));
        let last_run = devices[0].job().last_run.unwrap();
        assert_eq!(last_run.device_id, device(2));
    }

    /// Eight hours, minute by minute. Returns the longest time between two
    /// results in minutes, and who finished how often.
    fn run_night(
        devices: &mut [TestDevice],
        mut change: impl FnMut(&mut [TestDevice], i64),
    ) -> (i64, Vec<u32>) {
        let mut finished = vec![0; devices.len()];
        let mut last = 0;
        let mut longest = 0;
        for minute in 0..8 * 60 {
            let now = after_noon(minute);
            change(devices, minute);
            for device in devices.iter_mut().filter(|device| device.is_on) {
                device.request(now);
            }
            sync_all(devices);
            let is_on = devices.iter().filter(|device| device.is_on);
            assert!(is_on.filter(|device| device.is_working(now)).count() <= 1);
            for (number, device) in devices.iter_mut().enumerate() {
                if device.is_on && device.finish(now) {
                    finished[number] += 1;
                    longest = longest.max(minute - last);
                    last = minute;
                }
            }
            sync_all(devices);
        }
        (longest.max(8 * 60 - last), finished)
    }

    #[test]
    fn a_night_with_four_devices_has_no_long_gap() {
        let mut home = devices(&[COMPUTER, COMPUTER, PHONE, PHONE]);
        // Otherwise it is up to chance which computer begins.
        home[0].request(NOON);
        sync_all(&mut home);
        let (longest, finished) = run_night(&mut home, |home, minute| {
            // In the middle of a run, never to come back.
            if minute == 120 {
                home[0].request(after_noon(minute));
                sync_all(home);
                home[0].is_on = false;
            }
        });
        assert!(longest <= 45, "{longest}");
        assert_eq!(finished[0], 8);
        assert!(finished[1] > 20);
        assert_eq!(finished[2..], [0, 0]);
    }

    #[test]
    fn a_phone_steps_in_until_the_computer_is_back() {
        let mut home = devices(&[COMPUTER, PHONE]);
        let (longest, finished) = run_night(&mut home, |home, minute| {
            home[0].is_on = !(60..240).contains(&minute);
        });
        assert_eq!(longest, 45);
        // Every 17 minutes from the time it stepped in.
        assert_eq!(finished[1], 9);
        assert!(home[0].job().last_run.unwrap().device_id == device(1));
    }

    #[test]
    fn a_clock_that_jumps_leaves_no_job_behind() {
        for hours in [1, -1] {
            let mut home = devices(&[COMPUTER, PHONE]);
            let (longest, _) = run_night(&mut home, |home, minute| {
                if (100..200).contains(&minute) {
                    home[0].clock_error = hours * HOUR;
                } else {
                    home[0].clock_error = 0;
                }
            });
            assert!(longest <= 60, "{longest} after {hours} h");
        }
    }

    #[test]
    fn a_device_that_stops_never_looks_as_if_it_had_finished() {
        let mut home = devices(&[COMPUTER]);
        home[0].request(NOON);
        assert!(home[0].finish(NOON));
        home[0].request(after_noon(15));
        let last_run = home[0].job().last_run;
        assert_eq!(last_run, Some(success(1, NOON)));
        assert!(home[0].job().claim.is_some());
    }

    #[test]
    fn a_failing_job_is_tried_less_and_less_often() {
        let mut job = new_job();
        let mut now = NOON;
        let outcome = JobOutcome::Failed(ServerProblem::NotReachable);
        for minutes in [15, 30, 60] {
            let result: JobResult = JobResultFactory::create(&job, device(1), outcome, now);
            job.next_run_at = result.next_run_at;
            job.last_run = Some(result);
            now = moved(now, minutes * MINUTE);
            let own = status(1, COMPUTER, now);
            assert!(!select(&job, &[], own, moved(now, -1)));
            assert!(select(&job, &[], own, now));
        }
    }
}
