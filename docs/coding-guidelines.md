# Coding guidelines

These guidelines apply to all code in this repository. They are checked in every review, by people and by AI assistants alike. [CONTRIBUTING.md](../CONTRIBUTING.md) describes the workflow; this file describes how the code should look.

## Guiding principles

- **Keep it simple (KISS).** Don't invent anything new where something established already exists. That applies to names as much as to code.
- **Principle of least astonishment.** Someone new to the codebase should find their way around quickly. Code and names do what a newcomer would expect.
- **Use common conventions.** Prefer patterns that most developers already know, such as CRUD (`create`, `read`, `update`, `delete`), `add`/`remove`, `open`/`close`, `load`/`save`, `encode`/`decode`.

## Language

- Everything in the repository is English: identifiers, comments, commit messages, documentation, issues and pull requests ([ADR 0006](adr/0006-english-in-code-and-github.md)).
- UI texts live in `apps/mentalibra/src/lib/i18n.ts`, with English as the source and German as the first translation.

## Naming

See [ADR 0014](adr/0014-naming-of-classes-and-methods.md) for the reasoning.

### Use common words

A name must be understandable to someone with everyday programming English, without a dictionary. When in doubt, take the simpler word: `add`, not `admit`; `create`, not `issue`; `list`, not `roster`.

### Name a class after its responsibility

A class is named after what it is responsible for:

- **A class that carries out a process** (an operation without its own state) is named after that behavior, as a noun, with the object in front when needed: `DeviceSync`, `FamilyKeyRotation`, `AreaChanges`. Its methods name the **steps or variants** of the process: `device_sync.run(partners)`, `device_sync.answer(device)`.
- **A class that takes care of a thing** (state or data) is named after the thing: `PinAttempts`, `Session`, `HouseholdDevices`, `PersonalKey`. Its methods are the verbs for what happens to it: `household_devices.add(device)`, `personal_key.unlock(pin)`.

In both cases:

- Class and method read like a short sentence and **nothing is said twice**: `area_changes.commit(area)`, not `area_committer.commit_area(area)`.
- Write the behavior as a noun (`Sync`, `Rotation`), not as an agent name (`Syncer`, `Rotator`). Tool-like classes with several related methods may keep an agent name, for example `Encryptor` (encrypt, decrypt, seal, open) or `KeyWrapper`.
- The name says what it is about, not just what kind of thing it is: `HouseholdInvitations`, not `Invitations`.
- Add an object to a method name only when the verb alone would be ambiguous.
- **Check in doubt:** can you say in one sentence, without "and", what the class is responsible for? If not, it does too much.

### Role suffixes

Some suffixes say which role a class plays in the flow design. They stay, because they carry information:

| Suffix | Role | Example |
| --- | --- | --- |
| `…Page` | Svelte page; shows data and calls an interaction | `PrivatePage` |
| `…Interactors` | One class per dialog; the only entry point the UI calls | `PrivateInteractors` |
| `…Rules` | Only checks and decisions without I/O (is it valid, is it allowed, which state) | `SetupRules` |
| `…Factory` | Creates a domain object by applying domain rules | `HouseholdFactory` |
| `…Codec` | Turns data into bytes or text and back | `AreaCodec` |
| `…Mapper` | Only translates between domain objects and an Automerge document (read, write single objects); no domain decisions | `HouseholdDocumentMapper` |
| `…Store` | Keeps data encrypted on the device and opens it again, similar to a repository | `AreaStore` |
| `…Provider` | The only access to an outside resource (disk, OS keystore, clock, randomness, network); replaced in tests | `HouseholdFileProvider` |

A `…Store` never touches the disk itself; it goes through a `…Provider`. Do not confuse `KeyringStore` (our file) with the OS keystore behind `KeystoreProvider`.

### Keep responsibilities single

- Before adding a method to a class, check that it fits the class's responsibility as its name states it. A domain decision does not belong in a `…Mapper`, `…Codec` or `…Store`, even if that is where the data is written.
- If a class needs to do more than its name says, split it or rename it. Never widen a class silently: say so in the flow design or the pull request.
- Example: `HouseholdDocumentMapper` gathered methods such as "mark device removed" and "merge areas". The decision moves to `HouseholdDevices.remove`, `AreaMerge` and `HouseholdFactory`; the mapper only writes the changed `Device`.

### Separate data and behavior

These rules apply in every language; the section for each language says how they are usually written there.

- **Data objects hold data only.** They have fields and no behavior. Standard abilities a language derives automatically (comparing, copying, printing, serializing) are fine.
- **Mapping** turns one data object into another without any domain decision, for example a `HouseholdSummary` from a `Household`. It lives outside the data object, in its own mapping file.
- **Creating** a domain object that needs domain decisions belongs in a `…Factory`, for example `HouseholdFactory.create(draft, ids, now)`: whoever founds a household becomes its first member, with this device and an own private area.
- **Check in doubt:** would the result follow from the inputs without any domain knowledge? Then it is mapping. Does it need a domain decision? Then it is creating.
- `…Rules` only answer questions (valid? allowed? which state?). Creating or reshaping does not belong there.

### Reserved words

- **Vault** means only the user-facing vault with its own PIN (`VaultPage`, `VaultInteractors`). Do not use it for storage in general.
- **Area** is one encrypted Automerge document (family, private, vault).

## In Rust

- A data object is a `struct` with fields and `#[derive(...)]` only. Behavior lives in separate `impl` blocks in other files of the same crate.
- Mapping between data objects is written as `impl From<&Source> for Target` in a separate mapping file, called as `Target::from(&source)` or `source.into()`. Do not use `From` for creating with domain rules.
- A factory is a stateless struct with an associated function: `HouseholdFactory::create(draft, ids, now)`.
- Don't put constructors with domain rules on the data type itself (`Household::create`); that would be behavior on the data object.

## Structure

- **Logic belongs in the core:** domain rules go into `crates/core` (no I/O, deterministic), not into the UI.
- **Pages only show and ask:** a page shows data and calls an interaction. Each outcome of the interaction leads to one page.
- Before a ticket is built, its flow design is written and approved; class and method names are set there and taken over into the code unchanged.

## Tests

- **Test first.** New logic comes with tests.
- Core logic in `crates/core` must pass `cargo mutants` with no missed mutants.
- **No real family data** in tests, examples or issues. Test data is generated.

## Devices

- **Think of cheap devices:** use memory and CPU sparingly; the app must be fully usable without AI.
- No proprietary libraries where a free one exists; Android works without Google services ([ADR 0007](adr/0007-android-without-google-services.md)).

## Decisions

Architecture decisions are recorded as a short file in [`docs/adr/`](adr/README.md).
