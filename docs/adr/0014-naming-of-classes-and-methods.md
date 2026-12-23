# 0014 – Naming of classes and methods

- Status: accepted
- Date: 2026-12-19

## Context

While reviewing the flow designs for M1, several names said the same thing twice, for example `AreaCommitter.commit_area` or `PersonalKeyUnlocker.unlock_personal_key`. Others used words that few developers know, such as `roster`, `admit` or `issue` in the sense of "hand out". Both make the code harder to read for newcomers, and Mentalibra is meant to be community-driven.

## Decision

- A class is named after its responsibility. A class that carries out a process is named after the behavior as a noun, with the object in front when needed (`DeviceSync`, `FamilyKeyRotation`); its methods name the steps. A class that takes care of a thing is named after the thing (`HouseholdDevices`, `PersonalKey`); its methods are the verbs for what happens to it. Class and method never say the same thing twice.
- Names use common words and established conventions (CRUD, `add`/`remove`, `open`/`close`, `load`/`save`), following *keep it simple* and the *principle of least astonishment*.
- A name says what it is about: `HouseholdInvitations` instead of `Invitations`.
- Role suffixes (`…Page`, `…Interactors`, `…Rules`, `…Codec`, `…Mapper`, `…Store`, `…Provider`) stay. A `…Store` keeps data encrypted and goes through a `…Provider` for the disk.
- "Vault" means only the user-facing vault.
- Data objects hold no behavior. Mapping lives in its own file; creating with domain rules lives in a `…Factory`; `…Rules` only check and decide.

The details live in [the coding guidelines](../coding-guidelines.md).

Renamings agreed for M1:

| Before | After |
| --- | --- |
| `AreaCommitter.commit_area(s)` | `AreaChanges.commit` |
| `DeviceSyncer.sync_with_devices` / `answer_device` | `DeviceSync.run` / `answer` |
| `InvitationIssuer.issue_invitation` | `HouseholdInvitations.create` |
| `Invitation`, `InvitationSecret`, `InvitationPurpose`, `OpenInvitations` | `HouseholdInvitation`, `HouseholdInvitationSecret`, `HouseholdInvitationPurpose`, `OpenHouseholdInvitations` |
| `DeviceApprover.approve_device` | `HouseholdDevices.add` |
| `DeviceLister.list_devices` | `HouseholdDevices.list` |
| `JoinApprovalSealer` + `JoinApprovalOpener` | `JoinApprovalEnvelope.seal` / `open` |
| `KeyRotator.rotate_family_key` / `add_second_family_key` / `drop_old_family_key` | `FamilyKeyRotation.run` / `add_second_key` / `drop_old_key` |
| `PersonalKeyUnlocker.unlock_personal_key` | `PersonalKey.unlock` |
| `PrivateAreaCreator.complete_private_area` | `PrivateArea.complete` |
| `QrCodeReader` + `QrImageRenderer` | `QrCode.read` / `render` |
| `SheetComposer.compose_sheet` | `SheetLayout.compose` |
| `VaultRecorder.record_vault` | `VaultEntry.record` |
| `PinKeyDeriver.derive_pin_key` | `PinKeyDeriver.derive` |
| `HouseholdDocumentMapper.mark_device_removed`, `add_device`, `add_member` | decision in `HouseholdDevices.remove` / `add`; mapper only `write_device` / `write_member` |
| `HouseholdDocumentMapper.merge_areas` | `AreaMerge.run` |
| `HouseholdDocumentMapper.create_household_documents` | `HouseholdFactory.create` (start state), then the mapper writes the documents |
| `SetupRules.summarize_household` | `HouseholdSummary` from `Household` via mapping (`impl From`) |
| `HouseholdDocumentMapper.record_recovery_wrap` / `record_vault_wrap` | `write_recovery_wrap` / `write_vault_wrap` |

## Consequences

- Classes that are already built are renamed in a separate change; flow designs and code keep the same names.
- New names are checked against the guidelines in flow design and in review.
- Some classes keep agent names where they bundle several related operations (`Encryptor`, `KeyWrapper`, `KeyMatcher`).
