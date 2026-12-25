# Upgrading to a new Xcode

These steps keep the Linux App Intents extractor matching Xcode when a new Xcode
or iOS SDK ships. Run them from the repository root on a Mac with XcodeGen.

## Know what the build Mac decides

Xcode's registration depends on the macOS it runs on, as well as on Xcode.
`UTType` constants are numbered by the host's UniformTypeIdentifiers, and
Apple Intelligence schema data comes from the host. The extractor assumes each
Xcode runs on its own macOS: Xcode 26 on macOS 26, Xcode 27 on macOS 27. Record
an Xcode's fingerprints on that macOS. If your Mac runs a different one, take
the capture from CI instead: `macos.yaml` runs on `macos-26` with the newest
stable Xcode.

```sh
gh workflow run macos.yaml --ref <branch>
gh run download <run-id> --name appintents-registrations --dir .build/ci-captures
```

`extract()` in `src/cli/appintents/metadata.rs` picks the registration format
from the Xcode build: 17-series builds get `Xcode26`, and every other build gets
`Current`. A new Xcode therefore lands on `Current` without any warning. Your
first job is to prove that this is correct. If the new Xcode registers anything
differently, add a format for it rather than changing what the existing Xcodes
get.

## 1. Select Xcode and build

```sh
export DEVELOPER_DIR=/Applications/Xcode-<version>.app/Contents/Developer
cargo build --locked -p sweetpad-cli --bin sweetpad
```

## 2. Check the SDK inventory

```sh
python3 -B -I sweetpad-cli/fixtures/appintents/sdk_coverage.py
```

The check fails when the SDK adds a declaration the checklist doesn't list,
drops one it does list, changes an overload, or changes the `UTType` constants.
For a new SDK major, copy `sdk-<old>.md` to `sdk-<new>.md` and set `BASELINE`
in `sdk_coverage.py`. Classify each new key as Match, No effect or Diagnostic,
and link its evidence: a probe line and the Xcode registration for a match, an
extractor diagnostic and its test otherwise. Once every key is reviewed, record
the overloads with `--update-signatures`.

New `UTType` constants go into `metadata/content_types.rs` in the order Xcode
numbers them, with the iOS major that introduced them. Get that order by
building `ContentTypesProbe` and `ContentTypesRejected`, not from
`UTCoreTypes.h`.

## 3. Capture and replay every probe

Use an empty directory for each Xcode.

```sh
python3 -B -I sweetpad-cli/fixtures/appintents/regen.py --export-registration .build/intent-captures-<build>
python3 -B -I sweetpad-cli/fixtures/appintents/verify_registration.py .build/intent-captures-<build>
SWEETPAD_TRAINING_CAPTURES=.build/intent-captures-<build> cargo test -p sweetpad-cli training_matches_xcode_captures -- --ignored
```

The last command trains each App Shortcuts probe again and compares its phrase
models and `root.ssu.yaml` with Xcode's. Fix each difference in the extractor or
the trainer, never in the comparison. When the replay
is clean, run `verify_registration.py` again with `--update-registrations` to
write `sdk-<version>-registration.json`. If the new Xcode is the newest one,
also run `regen.py` without `--export-registration` to refresh the checked-in
captures that the Rust tests replay.

## 4. Take new schema data from Xcode's output

`metadata/schemas.rs` was generated once by `schema_catalog.py`, which reads
the host's private `AppIntentSchemas.sqlite`. Don't extend that path. Committing
data copied out of Apple's private catalog raises licensing doubts. Xcode's own
output gives the same facts, and it's how the `UTType` fingerprints are
recorded too. `SchemasProbe.swift` came from the catalog as well, so leave it
as it is and put new adoptions in a hand-written probe, for example
`Schemas28Probe.swift`. Add that probe to `PROBES` and `DEVICE` in `regen.py`.

1. List the new schemas. The SDK check reports new
   `schema.<kind>.<domain>.<member>` keys, and `schema_catalog.sdk_schemas()`
   reads each `AppSchema` member and its schema name from the SDK interface.
2. Write a type that adopts each new schema with `@AppIntent(schema:)`,
   `@AppEntity(schema:)` or `@AppEnum(schema:)`, marked with the new iOS
   version's `@available`. Build it and follow the schema macro's errors, such
   as "Missing required property 'aperture'" or "requires type of parameter
   'destination' to be ...", until Xcode accepts it.
3. Build with the new Xcode on its own macOS and read `extract.actionsdata`.
   The capture's `__appSchemaIntent`, `__appSchemaEntity` or `__appSchemaEnum`
   literal names the schema (`domain.member`) each type adopts.
   - The schema's name, version and public identifier are in
     `assistantDefinedSchemas` on the action, entity or enum.
   - An entity property's Spotlight key is its `spotlightAttributeKey`.
   - A schema default shows up as `capabilities` 1 on a parameter whose source
     sets no default. An empty list also registers
     `LNValueTypeSpecificMetadataKeyDefaultValue` with `{"array":{"elements":[]}}`
     or `{"set":...}`, and a Boolean registers only the capability. So far the
     only defaults are `[]`, `false` and `true`.
   - An update intent has a non-empty `assistantDefinedSchemaTraits`. It names
     the entity of the intent's `target` parameter, and an intent with no
     `target` registers no trait.
4. Add the rows to `schemas.rs`. No script does this yet. The first time, write
   one (`schema_observe.py`) that turns a capture into rows, and change the
   file's "generated from the catalog" header to match.
5. Let the replay confirm the existing schemas. Replaying `SchemasProbe`
   against the new Xcode catches a schema whose version, Spotlight key or
   default changed.

## 5. Differences found so far

These are worth checking first on a new Xcode, since they're where Xcode
versions and hosts have differed before.

- Xcode 26.6 on macOS 26 has no `.markdown`, so it numbers every later `UTType`
  constant one lower than macOS 27 does.
- Xcode 26 has only the `AssistantSchemas` macros, whose capture leaves out the
  schema's name. Xcode reads the schema from the macro's attribute in the Swift
  file the capture names, so a replay needs the probe sources
  (`--source-file-list`).
- Xcode 26 uses an older enum and entity schema, infers an instance parameter
  named `parameterSummary`, and needs Xcode 27 for `@UnionValue`.
- Xcode registers a schema's first catalog version even when it requires a
  newer version's properties: `photos.asset` registers 1.0.0 and needs 1.1.0's
  properties.
- Xcode 27's schema macro rejects some union cases the catalog lists
  (`CallGroup` in `phone.startCall`, `ConversationEntity` in the message
  destinations).
- Only the device SDK has VisualIntelligence, so `SchemasProbe` builds for a
  device.

## 6. Finish

```sh
cargo test -p sweetpad-cli appintents
cargo clippy -p sweetpad-cli --all-targets
```

Update the counts at the top of `sdk-<version>.md`, its table of fingerprint
files, and `README.md`. Record the older Xcode's fingerprints from a CI capture.
Don't release the CLI until main's macOS App Intents CI is green.
