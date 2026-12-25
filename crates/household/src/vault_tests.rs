use std::{fs, sync::Barrier, thread};

use mentalibra_core::household::{StoreProblem, Timestamp};
use mentalibra_store::{
    household_file_provider::HouseholdFileProvider,
    keyring_protector::KeyringProtector,
    keyring_store::{KeyringStore, LoadedKeyring},
    keys::{Keyring, PinAttemptRecord},
};

use crate::{
    area_access_interactors::AreaAccessInteractors,
    dialog::InputProblem,
    pin_attempts::FREE_ATTEMPTS,
    private_interactors::OpenPrivateOutcome,
    session::Session,
    setup_interactors::{StartOutcome, UnlockOutcome, test_data::*},
    vault_interactors::{OpenVaultOutcome, SetUpVaultOutcome, VaultInteractors, VaultStatus},
    vault_rules::VaultRules,
};

const PASSWORD: &str = "sample vault password";
const WRONG_PASSWORD: &str = "another sample password";

#[test]
fn password_checks_count_unicode_and_spaces_as_entered() {
    for password in ["123456789012", "       abcde", "äöü漢字🙂äöü漢字🙂"] {
        assert_eq!(
            VaultRules::check_set_up(password, true, true, false),
            Ok(password)
        );
    }
    for password in ["12345678901", "      abcde", "äöü漢字🙂äöü漢字"] {
        assert_eq!(
            VaultRules::check_set_up(password, true, true, false),
            Err(vec![InputProblem::PasswordTooShort])
        );
    }
    assert_eq!(
        VaultRules::check_set_up(PASSWORD, false, true, true),
        Err(vec![
            InputProblem::VaultLossNotConfirmed,
            InputProblem::VaultAlreadyExists
        ])
    );
}

#[test]
fn each_cost_and_wrapping_length_is_bounded_before_derivation() {
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::PinKey, secret_provider::SecretProvider,
    };
    let secrets = SecretProvider::draw_vault_secrets();
    let key = PinKey(SecretProvider::draw_personal_key().secret);
    let wrap = KeyWrapper::wrap_vault_key(&key, &secrets);
    assert_eq!(VaultRules::check_parameters(&wrap), Ok(()));
    let mut lower = wrap.clone();
    lower.pin_parameters.memory_kib = 8;
    lower.pin_parameters.iterations = 1;
    lower.pin_parameters.lanes = 1;
    assert_eq!(VaultRules::check_parameters(&lower), Ok(()));
    let damage = Err(StoreProblem::AreaDamaged(secrets.area_key.area_id));
    for length in [47, 49] {
        let mut bad = wrap.clone();
        bad.wrapped.ciphertext.resize(length, 0);
        assert_eq!(VaultRules::check_parameters(&bad), damage);
    }
    for field in [0, 1, 2] {
        for invalid in [0, [64 * 1024 + 1, 4, 5][field]] {
            let mut bad = wrap.clone();
            let parameters = &mut bad.pin_parameters;
            *[
                &mut parameters.memory_kib,
                &mut parameters.iterations,
                &mut parameters.lanes,
            ][field] = invalid;
            assert_eq!(VaultRules::check_parameters(&bad), damage);
        }
    }
}

fn founded() -> (TestDevice, Session) {
    let device = TestDevice::new();
    let session = Session::default();
    device
        .launch_app(&session)
        .create_household(&draft(), PIN)
        .unwrap();
    (device, session)
}

fn vault(device: &TestDevice, session: &Session) -> VaultInteractors {
    VaultInteractors::new(
        device.folder.path(),
        device.keystore.clone(),
        session.clone(),
    )
}

#[test]
fn area_locks_invalidate_vault_requests_and_finish_a_private_reopen() {
    let (device, session) = founded();
    let access = AreaAccessInteractors::new(session.clone());
    let vault = vault(&device, &session);
    let starting = access.lock_generation();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, starting),
        SetUpVaultOutcome::Created
    );

    access.lock_vault();
    assert_eq!(access.lock_generation(), starting + 1);
    assert!(!session.is_vault_open());
    assert!(session.is_private_area_open());
    assert_eq!(
        vault.open_vault(PASSWORD, access.lock_generation()),
        OpenVaultOutcome::Opened
    );

    access.lock_private_area();
    assert_eq!(access.lock_generation(), starting + 2);
    assert!(!session.is_vault_open());
    assert!(!session.is_private_area_open());
    access.finish_private_area_lock();
    assert_eq!(access.lock_generation(), starting + 2);

    assert_eq!(
        device
            .private_interactors(&session)
            .open_private_area(PIN)
            .unwrap(),
        OpenPrivateOutcome::Opened
    );
    access.finish_private_area_lock();
    assert!(!session.is_private_area_open());
    assert_eq!(access.lock_generation(), starting + 3);
}

fn keyrings(device: &TestDevice) -> KeyringStore {
    KeyringStore::new(
        HouseholdFileProvider::new(device.folder.path()),
        KeyringProtector::new(device.keystore.clone()),
    )
}

fn saved(device: &TestDevice) -> Keyring {
    let LoadedKeyring::Found(keyring) = keyrings(device).load_keyring() else {
        panic!("the keyring is readable");
    };
    keyring
}

fn area_count(device: &TestDevice) -> usize {
    fs::read_dir(device.folder.path().join("areas"))
        .unwrap()
        .count()
}

fn restart(device: &TestDevice) -> Session {
    let session = Session::default();
    let mut setup = device.launch_app(&session);
    assert_eq!(setup.start(), StartOutcome::Locked);
    assert!(matches!(
        setup.unlock_app(PIN).unwrap(),
        UnlockOutcome::SheetMissing(_)
    ));
    session
}

#[test]
fn setup_requires_an_open_private_area_and_valid_input_from_the_page() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(vault.status(), VaultStatus::NotSetUp);
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Locked
    );
    session.forget_private_area();
    assert_eq!(vault.status(), VaultStatus::PrivateLocked);
    assert_eq!(
        vault.set_up_vault("abcdefghijk", false, session.lock_generation()),
        SetUpVaultOutcome::Invalid(vec![
            InputProblem::PasswordTooShort,
            InputProblem::VaultLossNotConfirmed,
            InputProblem::PrivateAreaLocked,
        ])
    );
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Locked
    );
    assert_eq!(area_count(&device), 2);
}

#[test]
fn the_vault_stays_out_of_the_household_and_out_of_another_devices_sync() {
    use crate::{session::OpenHousehold, sync_rules::SyncRules};
    use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;

    let (device, session) = founded();
    let vault = vault(&device, &session);
    let before = session.read_open_household();
    let folder = device.folder.path().join("areas");
    let originals: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|file| {
            let path = file.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    assert_eq!(vault.status(), VaultStatus::Open);
    assert_eq!(area_count(&device), 3);
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    let mut local = saved(&device);
    local.vault_attempts.failed = 1;
    keyrings(&device).rewrite_keyring(&local).unwrap();
    session.replace_keyring(local);

    let OpenHousehold {
        keyring,
        area_keys,
        documents,
    } = session.read_syncable_household().unwrap();
    assert!(keyring.vault.is_none());
    assert_eq!(keyring.vault_attempts, PinAttemptRecord::default());
    assert_eq!(area_keys.len(), 2);
    assert_eq!(documents.len(), 2);
    let household = HouseholdDocumentMapper::read_household(&documents);
    assert_eq!(
        household,
        HouseholdDocumentMapper::read_household(&before.documents)
    );
    let id = saved(&device).vault.unwrap().wrapped.area_id;
    assert!(
        session
            .change_open_area(id, |_| panic!("vault available to sync"))
            .is_none()
    );
    let own = &household.devices[0];
    let other_device = mentalibra_store::secret_provider::SecretProvider::draw_new_household_keys();
    let mut peer = own.clone();
    peer.device_id = other_device.ids.device_id;
    peer.public_keys = other_device.ids.device_public_keys;
    let family = before.into_family_area();
    let family = HouseholdDocumentMapper::write_device(family.document, &peer);
    let mut with_peer = HouseholdDocumentMapper::read_household(&[family]);
    let partner = SyncRules::find_sync_partner(&with_peer, &peer.public_keys.endpoint).unwrap();
    let shared =
        SyncRules::select_shared_areas(&partner, session.read_syncable_household().unwrap());
    assert_eq!(shared.len(), 2);
    assert!(shared.iter().all(|area| area.key.area_id != id));
    with_peer
        .devices
        .iter_mut()
        .find(|device| device.device_id == peer.device_id)
        .unwrap()
        .removal = Some(mentalibra_core::household::DeviceRemoval {
        removed_at: Timestamp { unix_millis: 0 },
        removed_by: own.member_id,
    });
    assert!(SyncRules::find_sync_partner(&with_peer, &peer.public_keys.endpoint).is_none());

    let session = restart(&device);
    let restarted = self::vault(&device, &session);
    assert_eq!(restarted.status(), VaultStatus::Locked);
    assert_eq!(
        restarted.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Opened
    );
    session.forget_private_area();
    assert_eq!(restarted.status(), VaultStatus::PrivateLocked);
    assert!(!session.is_vault_open());
}

#[test]
fn two_concurrent_setups_create_only_one_vault() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    let start = Barrier::new(2);
    let outcomes = thread::scope(|scope| {
        let set_up = || {
            start.wait();
            vault.set_up_vault(PASSWORD, true, session.lock_generation())
        };
        let first = scope.spawn(set_up);
        [set_up(), first.join().unwrap()]
    });
    assert!(outcomes.contains(&SetUpVaultOutcome::Created));
    assert!(outcomes.contains(&SetUpVaultOutcome::Invalid(vec![
        InputProblem::VaultAlreadyExists
    ])));
    assert_eq!(area_count(&device), 3);
}

#[test]
fn failure_saving_the_area_leaves_the_keyring_untouched() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    let folder = device.folder.path();
    fs::rename(folder.join("areas"), folder.join("held-areas")).unwrap();
    fs::write(folder.join("areas"), b"file in place of folder").unwrap();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::SaveFailed
    );
    assert!(saved(&device).vault.is_none());
    assert_eq!(vault.status(), VaultStatus::NotSetUp);
    fs::remove_file(folder.join("areas")).unwrap();
    fs::rename(folder.join("held-areas"), folder.join("areas")).unwrap();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
}

#[test]
fn failure_recording_the_vault_leaves_only_the_orphan_and_can_be_retried() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    let blocked = device.folder.path().join("keyring.new");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::SaveFailed
    );
    assert_eq!(area_count(&device), 3);
    assert!(saved(&device).vault.is_none());
    assert_eq!(vault.status(), VaultStatus::NotSetUp);
    fs::remove_dir(blocked).unwrap();
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    assert_eq!(area_count(&device), 4);
}

#[test]
fn vault_attempts_survive_restart_without_affecting_the_app_pin() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    let mut private = device.private_interactors(&session);
    assert_eq!(
        private.open_private_area("000000").unwrap(),
        OpenPrivateOutcome::WrongPin
    );
    assert_eq!(saved(&device).vault_attempts, PinAttemptRecord::default());
    let app_attempts = saved(&device).pin_attempts;
    assert_eq!(app_attempts.failed, 1);
    for count in 1..=FREE_ATTEMPTS + 1 {
        assert_eq!(
            vault.open_vault(WRONG_PASSWORD, session.lock_generation()),
            OpenVaultOutcome::WrongPassword
        );
        assert_eq!(session.read_locked_keyring().vault_attempts.failed, count);
        assert_eq!(saved(&device).vault_attempts.failed, count);
    }
    assert_eq!(saved(&device).pin_attempts, app_attempts);

    let session = restart(&device);
    let vault = self::vault(&device, &session);
    assert!(matches!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Wait(1..=30)
    ));
    let mut keyring = saved(&device);
    keyring.vault_attempts.wait_until = Some(Timestamp { unix_millis: 0 });
    keyrings(&device).rewrite_keyring(&keyring).unwrap();
    session.replace_keyring(keyring);
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Opened
    );
    assert_eq!(saved(&device).vault_attempts, PinAttemptRecord::default());
}

#[test]
fn missing_and_corrupt_vault_files_are_reported() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    let id = saved(&device).vault.unwrap().wrapped.area_id;
    let path = device
        .folder
        .path()
        .join("areas")
        .join(format!("{id}.area"));
    fs::write(&path, b"damaged").unwrap();
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Problem(StoreProblem::AreaDamaged(id))
    );
    fs::remove_file(path).unwrap();
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Problem(StoreProblem::AreaMissing(id))
    );
    assert_eq!(vault.status(), VaultStatus::Locked);
}

#[test]
fn damaged_vault_parameters_leave_the_app_working_after_restart() {
    let (device, session) = founded();
    assert_eq!(
        vault(&device, &session).set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    let mut keyring = saved(&device);
    let wrap = keyring.vault.as_mut().unwrap();
    let id = wrap.wrapped.area_id;
    wrap.pin_parameters.memory_kib = u32::MAX;
    keyrings(&device).rewrite_keyring(&keyring).unwrap();
    let session = restart(&device);
    assert_eq!(
        vault(&device, &session).open_with(PASSWORD, session.lock_generation(), |_, _| {
            panic!("damaged parameters must be rejected before derivation");
        }),
        OpenVaultOutcome::Problem(StoreProblem::AreaDamaged(id))
    );
    assert_eq!(saved(&device).vault_attempts, PinAttemptRecord::default());
}

#[test]
fn losing_the_attempt_write_blocks_opening_until_restart() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    let blocked = device.folder.path().join("keyring.new");
    fs::create_dir(&blocked).unwrap();
    let problem = OpenVaultOutcome::Problem(StoreProblem::KeyringDamaged);
    assert_eq!(
        vault.open_vault(WRONG_PASSWORD, session.lock_generation()),
        problem
    );
    assert_eq!(
        session.read_locked_keyring().vault_attempts,
        saved(&device).vault_attempts
    );
    fs::remove_dir(blocked).unwrap();
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        problem
    );
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::SaveFailed
    );
    let session = restart(&device);
    assert_eq!(
        self::vault(&device, &session).open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Opened
    );
}

#[test]
fn each_lock_during_derivation_discards_the_in_flight_vault() {
    use mentalibra_store::pin_key_deriver::PinKeyDeriver;
    for lock_private in [false, true] {
        let (device, session) = founded();
        let vault = vault(&device, &session);
        let derive = |password: &str, parameters: &_| {
            if lock_private {
                session.forget_private_area();
            } else {
                vault.lock_vault();
            }
            PinKeyDeriver::derive(password, parameters)
        };
        assert_eq!(
            vault.set_up_with(PASSWORD, true, session.lock_generation(), derive),
            SetUpVaultOutcome::Locked
        );
        assert!(saved(&device).vault.is_some());
        assert!(!session.is_vault_open());
        if lock_private {
            assert_eq!(
                device
                    .private_interactors(&session)
                    .open_private_area(PIN)
                    .unwrap(),
                OpenPrivateOutcome::Opened
            );
        }
        assert_eq!(
            vault.open_with(PASSWORD, session.lock_generation(), derive),
            OpenVaultOutcome::Locked
        );
        assert!(!session.is_vault_open());
    }
}

#[test]
fn a_lock_while_waiting_to_begin_invalidates_both_requests() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    let generation = session.lock_generation();
    vault.lock_vault();
    let derive = |_: &str, _: &_| panic!("a stale request must not derive a key");
    assert_eq!(
        vault.set_up_with(PASSWORD, true, generation, derive),
        SetUpVaultOutcome::Locked
    );
    assert_eq!(area_count(&device), 2);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    assert_eq!(
        vault.open_with(PASSWORD, generation, derive),
        OpenVaultOutcome::Locked
    );
    assert!(!session.is_vault_open());
}

#[test]
fn failure_to_reset_attempts_keeps_the_saved_count_without_blocking_a_retry() {
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    assert_eq!(
        vault.open_vault(WRONG_PASSWORD, session.lock_generation()),
        OpenVaultOutcome::WrongPassword
    );
    let blocked = device.folder.path().join("keyring.new");
    fs::create_dir(&blocked).unwrap();
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Problem(StoreProblem::KeyringDamaged)
    );
    assert_eq!(saved(&device).vault_attempts.failed, 1);
    assert_eq!(session.read_locked_keyring().vault_attempts.failed, 1);
    fs::remove_dir(blocked).unwrap();
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Opened
    );
    assert_eq!(saved(&device).vault_attempts, PinAttemptRecord::default());
}

#[test]
fn recording_error_after_replacement_reloads_the_saved_vault() {
    use crate::vault_entry::VaultEntry;
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::PinKey, secret_provider::SecretProvider,
    };

    let (device, session) = founded();
    let entry = VaultEntry::new(keyrings(&device), session.clone());
    let secrets = SecretProvider::draw_vault_secrets();
    let key = PinKey(SecretProvider::draw_personal_key().secret);
    {
        let _saving = session.wait_for_saving();
        let result = entry.record_with(KeyWrapper::wrap_vault_key(&key, &secrets), |ring| {
            keyrings(&device).rewrite_keyring(ring)?;
            Err(std::io::Error::other("simulated failure after replacement").into())
        });
        assert!(result.is_err());
    }
    let vault = vault(&device, &session);
    assert_eq!(
        session.read_locked_keyring().vault.unwrap().wrapped.area_id,
        saved(&device).vault.unwrap().wrapped.area_id
    );
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Invalid(vec![InputProblem::VaultAlreadyExists])
    );
    assert_eq!(area_count(&device), 2);
}

#[test]
fn attempt_error_after_replacement_keeps_the_count_and_allows_the_next_attempt() {
    use crate::vault_key::VaultKey;
    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    vault.lock_vault();
    let vault_key = VaultKey::new(keyrings(&device), session.clone());
    let record = PinAttemptRecord {
        failed: 1,
        wait_until: None,
    };
    {
        let _saving = session.wait_for_saving();
        assert!(
            vault_key
                .remember_attempts_with(record, true, |ring| {
                    keyrings(&device).rewrite_keyring(ring)?;
                    Err(std::io::Error::other("simulated failure after replacement").into())
                })
                .is_err()
        );
    }
    assert_eq!(saved(&device).vault_attempts, record);
    assert_eq!(session.read_locked_keyring().vault_attempts, record);
    assert_eq!(
        vault.open_vault(WRONG_PASSWORD, session.lock_generation()),
        OpenVaultOutcome::WrongPassword
    );
    assert_eq!(saved(&device).vault_attempts.failed, 2);
}

#[test]
fn unreadable_keyring_after_recording_error_blocks_access_for_this_session() {
    use crate::vault_entry::VaultEntry;
    use mentalibra_store::{
        key_wrapper::KeyWrapper, keys::PinKey, secret_provider::SecretProvider,
    };

    let (device, session) = founded();
    let entry = VaultEntry::new(keyrings(&device), session.clone());
    let secrets = SecretProvider::draw_vault_secrets();
    let key = PinKey(SecretProvider::draw_personal_key().secret);
    let path = device.folder.path().join("keyring");
    let previous = fs::read(&path).unwrap();
    {
        let _saving = session.wait_for_saving();
        assert!(
            entry
                .record_with(KeyWrapper::wrap_vault_key(&key, &secrets), |_| {
                    fs::write(&path, b"damaged")?;
                    Err(std::io::Error::other("simulated failure during replacement").into())
                })
                .is_err()
        );
    }
    fs::write(path, previous).unwrap();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::SaveFailed
    );
    assert_eq!(
        vault.open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Problem(StoreProblem::KeyringDamaged)
    );
    let restarted = restart(&device);
    assert_eq!(
        self::vault(&device, &restarted).set_up_vault(PASSWORD, true, restarted.lock_generation()),
        SetUpVaultOutcome::Created
    );
}

#[test]
fn syncing_and_removing_a_device_keep_the_vault() {
    use crate::{family_key_rotation::FamilyKeyRotation, sync_notices::SyncNotices};
    use mentalibra_core::household_document_mapper::HouseholdDocumentMapper;

    let (device, session) = founded();
    let vault = vault(&device, &session);
    assert_eq!(
        vault.set_up_vault(PASSWORD, true, session.lock_generation()),
        SetUpVaultOutcome::Created
    );
    let ciphertext = |ring: Keyring| ring.vault.map(|vault| vault.wrapped.ciphertext);
    let expected = ciphertext(saved(&device));
    assert!(expected.is_some());
    let rotation = FamilyKeyRotation::new(
        device.folder.path(),
        device.keystore.clone(),
        session.clone(),
        unheard_queue(),
        SyncNotices::default(),
    );
    let family = session.read_open_household().into_family_area();
    let household = HouseholdDocumentMapper::read_household(std::slice::from_ref(&family.document));
    let own_id = household.devices[0].device_id;
    let other = mentalibra_store::secret_provider::SecretProvider::draw_new_household_keys();
    let mut peer = household.devices[0].clone();
    peer.device_id = other.ids.device_id;
    peer.public_keys = other.ids.device_public_keys;
    let received = HouseholdDocumentMapper::write_device(family.document, &peer);

    rotation.receive(received, own_id).unwrap();
    assert_eq!(ciphertext(session.read_locked_keyring()), expected);
    assert_eq!(vault.status(), VaultStatus::Open);

    let version = session.read_locked_keyring().family_key.version;
    rotation.run(peer.device_id, None).unwrap();
    assert!(session.read_locked_keyring().family_key.version > version);
    assert_eq!(ciphertext(session.read_locked_keyring()), expected);
    assert_eq!(ciphertext(saved(&device)), expected);

    let session = restart(&device);
    assert_eq!(
        self::vault(&device, &session).open_vault(PASSWORD, session.lock_generation()),
        OpenVaultOutcome::Opened
    );
}
