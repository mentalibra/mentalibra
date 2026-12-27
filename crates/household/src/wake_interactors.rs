//! Waking phones: the page about it, and what happens in the background.

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use mentalibra_core::wake_endpoint::CurrentWakeEndpoint;
use mentalibra_dav::{server_address_rules::ServerAddressRules, wake_provider::WakeProvider};
use mentalibra_store::{
    area_store::AreaStore, household_file_provider::HouseholdFileProvider,
    keystore_provider::KeystoreProvider, save_error::SaveError, wake_number_store::WakeNumberStore,
};

use crate::{
    area_changes::AreaChanges,
    dialog::{WakeMethod, WakeMethodOutcome, WakeSettings},
    push_provider::PushProvider,
    session::Session,
    sync_notices::SyncNotices,
    sync_queue::SyncQueue,
    wake_endpoints::WakeEndpoints,
    wake_rules::WakeRules,
    wake_signals::WakeSignals,
};

/// The interactions around waking.
#[derive(Debug)]
pub struct WakeInteractors {
    session: Session,
    endpoints: WakeEndpoints,
    signals: WakeSignals,
    push: Arc<dyn PushProvider>,
    wake: Arc<dyn WakeProvider>,
}

impl WakeInteractors {
    /// Works on the household in `folder` that is open in `session`.
    #[expect(clippy::too_many_arguments, reason = "each of them is shared")]
    pub fn new(
        folder: &Path,
        keystore: KeystoreProvider,
        session: Session,
        sync_queue: SyncQueue,
        notices: SyncNotices,
        signals: WakeSignals,
        push: Arc<dyn PushProvider>,
        wake: Arc<dyn WakeProvider>,
    ) -> Self {
        let files = HouseholdFileProvider::new(folder);
        let changes = AreaChanges::new(
            session.clone(),
            AreaStore::new(files.clone()),
            sync_queue,
            notices,
        );
        let numbers = WakeNumberStore::new(files, keystore);
        Self {
            endpoints: WakeEndpoints::new(session.clone(), changes, numbers),
            session,
            signals,
            push,
            wake,
        }
    }

    /// `None` on a device that nobody has to wake: a computer that runs is
    /// connected anyway.
    pub fn show_wake_settings(&self) -> Option<WakeSettings> {
        let push = self.push.read_state()?;
        Some(WakeSettings::from((push, self.find_own())))
    }

    /// The address arrives later, see
    /// [`WakeInteractors::update_wake_endpoint`].
    pub fn choose_wake_method(&self, method: &WakeMethod) -> Result<WakeMethodOutcome, SaveError> {
        match method {
            WakeMethod::PeriodicOnly => {
                self.push.unregister();
                self.endpoints.save(None)?;
            }
            WakeMethod::Distributor(distributor_id) => {
                let push = self.push.read_state().unwrap_or_default();
                if !WakeRules::has_distributor(&push, distributor_id) {
                    return Ok(WakeMethodOutcome::NoDistributor);
                }
                self.push.register(distributor_id);
            }
        }
        Ok(WakeMethodOutcome::Chosen)
    }

    /// The push service has given this phone a new address, or with `None`
    /// has taken it away. An address that the others must not call is as good
    /// as none.
    pub fn update_wake_endpoint(&self, url: Option<String>) -> Result<(), SaveError> {
        let allowed = url.filter(|url| ServerAddressRules::check(url).is_ok());
        self.endpoints.save(allowed)
    }

    /// Looks whether the push service is still there, and asks it for the
    /// address once more: somebody may have written over it.
    pub fn renew_registration(&self) -> Result<(), SaveError> {
        let Some(push) = self.push.read_state() else {
            return Ok(());
        };
        let own = self.find_own();
        if WakeRules::is_abandoned(&push, own.as_ref()) {
            return self.endpoints.save(None);
        }
        let chosen = push.chosen_distributor_id.as_deref();
        if let Some(chosen) = chosen.filter(|chosen| WakeRules::has_distributor(&push, chosen)) {
            self.push.register(chosen);
        }
        Ok(())
    }

    /// Wakes the phones that lack a change of this device. Takes a moment.
    /// Returns when to call it again, if somebody had a signal just now.
    pub fn wake_devices(&self) -> Option<Duration> {
        let endpoints = self.endpoints.list();
        let phones: Vec<_> = endpoints
            .iter()
            .filter(|endpoint| endpoint.url.is_some())
            .map(|endpoint| endpoint.device_id)
            .collect();
        let due = self.signals.take_due(&phones, Instant::now());
        for signal in due.signals {
            let mut endpoints = endpoints.iter();
            let endpoint = endpoints.find(|endpoint| endpoint.device_id == signal.device_id);
            // An address that was refused stays: only the phone itself may
            // take it back.
            if endpoint.is_some_and(|endpoint| self.send(endpoint)) {
                self.signals.note_sent(&signal);
            }
        }
        due.next_in
    }

    fn send(&self, endpoint: &CurrentWakeEndpoint) -> bool {
        let url = endpoint.url.as_deref();
        // Checked here again: the phone may have signed anything.
        let allowed = url.and_then(|url| ServerAddressRules::check(url).ok());
        allowed.is_some_and(|url| self.wake.send(&url))
    }

    fn find_own(&self) -> Option<CurrentWakeEndpoint> {
        self.session.read_syncable_household()?;
        self.endpoints
            .find(self.session.read_locked_keyring().device_id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, PoisonError};

    use mentalibra_core::{
        household::AreaDocument, wake_endpoint_document_mapper::WakeEndpointDocumentMapper,
    };
    use mentalibra_dav::wake_provider::test_data::MemorySignals;
    use mentalibra_store::{keys::KeyedArea, message_signer::MessageSigner};
    use mentalibra_sync::sync_peer_provider::test_data::loopback_peers;

    use super::*;
    use crate::{
        dialog::{DistributorSummary, WakeState},
        household_invitation_rules::HouseholdInvitationPurpose,
        push_provider::{Distributor, PushState},
        sync_interactors::test_data::{TestHome, robin},
    };

    const NTFY: &str = "io.heckel.ntfy";

    /// The push service of a phone, or of a computer that has none.
    #[derive(Debug, Default)]
    struct TestPush {
        state: Mutex<Option<PushState>>,
    }

    impl TestPush {
        fn with_apps(ids: &[&str]) -> Self {
            let push = Self::default();
            push.install(ids);
            push
        }

        fn install(&self, ids: &[&str]) {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let distributors = ids.iter().map(|id| Distributor {
                distributor_id: (*id).to_owned(),
                name: "ntfy".into(),
            });
            state.get_or_insert_default().distributors = distributors.collect();
        }

        fn choose(&self, distributor_id: Option<&str>) {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.get_or_insert_default().chosen_distributor_id = distributor_id.map(str::to_owned);
        }
    }

    impl PushProvider for TestPush {
        fn read_state(&self) -> Option<PushState> {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.clone()
        }

        fn register(&self, distributor_id: &str) {
            self.choose(Some(distributor_id));
        }

        fn unregister(&self) {
            self.choose(None);
        }
    }

    struct Phone {
        home: TestHome,
        push: Arc<TestPush>,
        sent: Arc<MemorySignals>,
        wake: WakeInteractors,
    }

    impl Phone {
        fn new(home: TestHome) -> Self {
            let push = Arc::new(TestPush::with_apps(&[NTFY]));
            let sent = Arc::new(MemorySignals::default());
            let wake = WakeInteractors::new(
                home.device.folder.path(),
                home.device.keystore.clone(),
                home.session.clone(),
                home.queue.clone(),
                home.notices.clone(),
                home.sync.wake_signals(),
                push.clone(),
                sent.clone(),
            );
            Self {
                home,
                push,
                sent,
                wake,
            }
        }

        /// Turns waking on, as if the push service had answered.
        fn register(&self, name: &str) {
            let method = WakeMethod::Distributor(NTFY.into());
            let outcome = self.wake.choose_wake_method(&method).unwrap();
            assert_eq!(outcome, WakeMethodOutcome::Chosen);
            self.wake.update_wake_endpoint(Some(url(name))).unwrap();
        }

        /// As after a restart.
        fn lock(&self) {
            self.home.device.launch_app(&self.home.session).start();
            assert!(!self.home.session.is_open());
        }

        fn state(&self) -> WakeState {
            self.wake.show_wake_settings().unwrap().state
        }

        /// Whom it wakes after a sync.
        fn wake(&self) -> Vec<String> {
            self.home.sync.partner_sync().run();
            self.wake.wake_devices();
            self.sent.take()
        }

        /// Takes over the family area of another device, without a network.
        fn hear_from(&self, other: &Self) {
            let (area, _) = other.home.open_areas();
            let sender = other.home.device_id();
            self.home.changes().commit_received(area, sender).unwrap();
        }
    }

    fn url(name: &str) -> String {
        format!("https://push.example/{name}")
    }

    /// Alex's phone and tablet and Robin's phone. Each can be woken, and none
    /// of them can be reached.
    fn asleep() -> (Phone, Phone, Phone) {
        let mut peers = loopback_peers(3).into_iter();
        let phone = Phone::new(TestHome::founded(peers.next().unwrap()));
        let own = HouseholdInvitationPurpose::OwnDevice;
        let tablet = Phone::new(phone.home.invite(peers.next().unwrap(), own));
        let robin = Phone::new(phone.home.invite(peers.next().unwrap(), robin()));
        phone.register("phone");
        tablet.register("tablet");
        robin.register("robin");
        // The tablet joined before Robin did.
        tablet.home.hear_from(&phone.home);
        phone.hear_from(&tablet);
        phone.hear_from(&robin);
        robin.hear_from(&phone);
        robin.hear_from(&tablet);
        for home in [&phone, &tablet, &robin] {
            home.home.queue.take_changed_areas();
        }
        (phone, tablet, robin)
    }

    #[test]
    fn whoever_may_see_a_change_is_woken_once() {
        let (phone, _, robin) = asleep();
        phone.home.note_for_family("milk");
        let mut woken = phone.wake();
        woken.sort();
        assert_eq!(woken, [url("robin"), url("tablet")]);
        assert_eq!(phone.wake(), Vec::<String>::new(), "nothing has changed");

        robin.home.note_in_private("diary");
        assert_eq!(robin.wake(), Vec::<String>::new(), "a secret of Robin's");
    }

    #[test]
    fn personal_changes_wake_only_the_own_devices() {
        for note in [TestHome::note_in_private, TestHome::note_in_background] {
            let (phone, _, _) = asleep();
            note(&phone.home, "diary");
            assert_eq!(phone.wake(), [url("tablet")]);
        }
    }

    #[test]
    fn whoever_got_the_change_is_not_woken() {
        let (phone, tablet, robin) = asleep();
        phone.home.sync.start_answering();
        tablet.home.sync.start_answering();
        phone.home.note_for_family("milk");
        phone.home.sync_until(|| tablet.home.has_note("milk").0);
        phone.wake.wake_devices();
        assert_eq!(phone.sent.take(), [url("robin")]);
        // What it received is no news of its own.
        assert_eq!(tablet.wake(), Vec::<String>::new());
        drop(robin);
    }

    #[test]
    fn a_failed_signal_is_not_forgotten() {
        let (phone, _, _) = asleep();
        phone.sent.set_offline(true);
        phone.home.note_in_private("diary");
        assert_eq!(phone.wake(), Vec::<String>::new());
        phone.sent.set_offline(false);
        let next_in = phone.wake.wake_devices().unwrap();
        assert!(next_in > Duration::from_secs(50), "{next_in:?}");
        assert_eq!(phone.sent.take(), Vec::<String>::new());
    }

    #[test]
    fn a_removed_phone_is_not_woken() {
        let (phone, _, robin) = asleep();
        phone.home.remove(robin.home.device_id());
        assert_eq!(phone.wake(), [url("tablet")]);
    }

    fn forged(phone: &Phone, change: impl FnOnce(AreaDocument) -> AreaDocument) {
        let (area, _) = phone.home.open_areas();
        let document = change(area.document);
        let area = KeyedArea { document, ..area };
        phone.home.changes().commit(area).unwrap();
    }

    /// Robin would like to know when something happens on Alex's tablet.
    #[test]
    fn nobody_puts_an_own_address_in_the_place_of_another_phone() {
        let (phone, tablet, robin) = asleep();
        let own = robin.wake.endpoints.list();
        let robins_url = |endpoint: &&CurrentWakeEndpoint| endpoint.url == Some(url("robin"));
        assert!(own.iter().any(|endpoint| robins_url(&endpoint)));
        forged(&robin, |document| {
            let signed = WakeEndpointDocumentMapper::list(&document);
            let robins = signed
                .iter()
                .find(|signed| {
                    let endpoint = MessageSigner::verify_wake_endpoint(signed).unwrap();
                    endpoint.url == Some(url("robin"))
                })
                .unwrap();
            WakeEndpointDocumentMapper::write(document, tablet.home.device_id(), robins)
        });
        phone.hear_from(&robin);
        phone.home.note_in_private("diary");
        assert_eq!(phone.wake(), Vec::<String>::new(), "rather nobody");

        // The tablet notices when it starts, and says it again.
        tablet.hear_from(&robin);
        assert_eq!(tablet.state(), WakeState::Registering);
        tablet.wake.renew_registration().unwrap();
        tablet
            .wake
            .update_wake_endpoint(Some(url("tablet")))
            .unwrap();
        assert_eq!(tablet.state(), WakeState::On);
        phone.hear_from(&tablet);
        let due = phone.wake.endpoints.find(tablet.home.device_id());
        assert_eq!(due.unwrap().url, Some(url("tablet")));
    }

    #[test]
    fn an_old_address_is_not_used_again() {
        let (phone, tablet, robin) = asleep();
        let old = WakeEndpointDocumentMapper::list(&robin.home.open_areas().0.document);
        tablet.wake.update_wake_endpoint(Some(url("new"))).unwrap();
        phone.hear_from(&tablet);
        assert!(phone.wake.wake_devices().is_none());
        forged(&robin, |document| {
            let tablet = tablet.home.device_id();
            old.iter().fold(document, |document, signed| {
                let endpoint = MessageSigner::verify_wake_endpoint(signed).unwrap();
                if endpoint.url == Some(url("tablet")) {
                    WakeEndpointDocumentMapper::write(document, tablet, signed)
                } else {
                    document
                }
            })
        });
        // Robin has heard of the new one, too, and writes the old one over it.
        let endpoints = || phone.wake.endpoints.find(tablet.home.device_id());
        assert_eq!(endpoints().unwrap().url, Some(url("new")));
        let (area, _) = robin.home.open_areas();
        let session = &phone.home.session;
        session.change_open_area(area.document.area_id, |_| area.document);
        assert_eq!(endpoints(), None);
    }

    #[test]
    fn the_page_shows_how_far_it_is() {
        let phone = Phone::new(TestHome::founded(loopback_peers(1).remove(0)));
        let settings = phone.wake.show_wake_settings().unwrap();
        assert_eq!(settings.state, WakeState::PeriodicOnly);
        let ntfy = DistributorSummary {
            distributor_id: NTFY.into(),
            name: "ntfy".into(),
        };
        assert_eq!(settings.distributors, [ntfy]);
        let choose = |method| phone.wake.choose_wake_method(&method).unwrap();
        assert_eq!(
            choose(WakeMethod::Distributor("gone".into())),
            WakeMethodOutcome::NoDistributor
        );
        assert_eq!(phone.state(), WakeState::PeriodicOnly);
        choose(WakeMethod::Distributor(NTFY.into()));
        assert_eq!(phone.state(), WakeState::Registering);
        let update = |url: &str| phone.wake.update_wake_endpoint(Some(url.into())).unwrap();
        for not_allowed in ["http://push.example/", "https://192.168.0.1/", "nonsense"] {
            update(not_allowed);
            assert_eq!(phone.state(), WakeState::Registering, "{not_allowed}");
        }
        update("https://push.example/topic");
        assert_eq!(phone.state(), WakeState::On);

        phone.push.install(&[]);
        assert_eq!(phone.state(), WakeState::DistributorMissing);
        phone.wake.renew_registration().unwrap();
        let own = || phone.wake.endpoints.find(phone.home.device_id()).unwrap();
        assert_eq!(own().url, None, "nobody tries the old address any more");

        phone.push.install(&[NTFY]);
        update("https://push.example/topic");
        assert_eq!(choose(WakeMethod::PeriodicOnly), WakeMethodOutcome::Chosen);
        assert_eq!(phone.state(), WakeState::PeriodicOnly);
        assert_eq!(own().url, None);
    }

    /// The answer of the push service often comes while nobody uses the app.
    #[test]
    fn a_locked_app_can_be_woken_and_wakes() {
        let (phone, tablet, _) = asleep();
        tablet.lock();
        tablet.wake.update_wake_endpoint(Some(url("new"))).unwrap();
        assert_eq!(tablet.state(), WakeState::On);
        tablet.push.install(&[]);
        assert_eq!(tablet.state(), WakeState::DistributorMissing);
        phone.lock();
        phone.home.note_in_background("feed");
        assert_eq!(phone.wake(), [url("tablet")]);
    }

    #[test]
    fn a_known_address_is_not_written_again() {
        let phone = Phone::new(TestHome::founded(loopback_peers(1).remove(0)));
        phone.register("phone");
        phone.home.queue.take_changed_areas();
        phone.register("phone");
        assert!(phone.home.queue.take_changed_areas().is_empty());
        let number = || phone.wake.endpoints.list()[0].number;
        let before = number();
        phone.register("other");
        assert!(number() > before);
    }

    #[test]
    fn without_a_household_or_a_push_service_nothing_happens() {
        let phone = Phone::new(TestHome::new(loopback_peers(1).remove(0)));
        phone.wake.renew_registration().unwrap();
        phone.wake.update_wake_endpoint(Some(url("x"))).unwrap();
        assert_eq!(phone.wake.wake_devices(), None);
        assert_eq!(phone.state(), WakeState::PeriodicOnly);
        *phone.push.state.lock().unwrap() = None;
        assert_eq!(phone.wake.show_wake_settings(), None);
        phone.wake.renew_registration().unwrap();
    }
}
