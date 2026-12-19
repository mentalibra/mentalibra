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

### Classes are things, methods are verbs

- A class is named after the **thing or topic** it takes care of, as a noun: `AreaChanges`, `PinAttempts`, `HouseholdDevices`, `Session`.
- A method is the **verb** for what happens to that thing, without repeating the class name: `area_changes.commit(area)`, `pin_attempts.check(now)`, `household_devices.add(device)`.
- Avoid classes named after their single activity (`…er`, `…or`) whose method repeats that activity, such as `AreaCommitter.commit_area`. Tool-like classes with several related methods may keep an agent name, for example `Encryptor` (encrypt, decrypt, seal, open) or `KeyWrapper`.
- The name says what it is about, not just what kind of thing it is: `HouseholdInvitations`, not `Invitations`.
- Add an object to the verb only when the class handles several kinds of things and the verb alone would be ambiguous.

### Role suffixes

Some suffixes say which role a class plays in the flow design. They stay, because they carry information:

| Suffix | Role | Example |
| --- | --- | --- |
| `…Page` | Svelte page; shows data and calls an interaction | `PrivatePage` |
| `…Interactors` | One class per dialog; the only entry point the UI calls | `PrivateInteractors` |
| `…Rules` | Domain logic without I/O | `SetupRules` |
| `…Codec` | Turns data into bytes or text and back | `AreaCodec` |
| `…Mapper` | Reads and writes a domain object in an Automerge document | `HouseholdDocumentMapper` |
| `…Store` | Keeps data encrypted on the device and opens it again, similar to a repository | `AreaStore` |
| `…Provider` | The only access to an outside resource (disk, OS keystore, clock, randomness, network); replaced in tests | `HouseholdFileProvider` |

A `…Store` never touches the disk itself; it goes through a `…Provider`. Do not confuse `KeyringStore` (our file) with the OS keystore behind `KeystoreProvider`.

### Reserved words

- **Vault** means only the user-facing vault with its own PIN (`VaultPage`, `VaultInteractors`). Do not use it for storage in general.
- **Area** is one encrypted Automerge document (family, private, vault).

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
