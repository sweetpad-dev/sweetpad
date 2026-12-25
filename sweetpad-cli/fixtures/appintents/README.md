# App Intents compiler captures

The Swift files are synthetic probes owned by this repository.
`regen.py` builds the probes with Xcode through the local sweetpad binary.
It requires macOS, Xcode, and XcodeGen.

```sh
cargo build -p sweetpad-cli --bin sweetpad
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer python3 -I sweetpad-cli/fixtures/appintents/regen.py
```

The checked-in Swift compiler captures use Xcode 27.2 (`27B52`).
The generator normalizes source paths to file names.
The tests normalize the generator identity, the order of resolver sets,
and the order of `typeSpecificMetadata`, `systemProtocols`, and
`systemProtocolMetadata` (`V2`) entries, which Xcode writes in hash order.
The language-model test compares decoded phrases and negative examples.
It ignores native phrase order and generation timestamps.
`AppNamesProbe` takes its `Info.plist` and string tables from `AppNamesProbe/`: it
lists `INAlternativeAppNames` and translates its name into French. English trains
every alternative name after the app's name, repeats included, and French trains its
translated name alone. Its `root.ssu.yaml` and each locale's model are checked in
beside its registration.
Xcode's phrase validator checks only plain String Catalog entries. It skips any
localization with variations, and the training processor reads no compiled
`AppShortcuts.stringsdict`. The validator reads only the last catalog it recognizes by
name, reads strings tables as UTF-8 in the old-style property list format, and
reports a table key on every line whose text contains it. Its messages differ
between Xcode 26 and 27, so the extractor picks them by the metadata's
`version.json`.
`linux-appintents-checks.py` compares its controls with Xcode's own validator.

Registration covers basic intents, primitive parameters, enums, entities,
queries, widget configuration, the intent, entity, enum, and query protocols in
the SDK checklist, authentication policies,
App Shortcuts, `String.IntentInputOptions`, output flags, and parameter summaries.
The input options probe covers scalar strings, arrays, and sets. The summary
probes cover omitted text, an explicit empty string, interpolation, and a
trailing list of parameters. The `*.actions.json` files hold the probe actions.
`ParameterOptionsProbe` covers the value-type options of `@Parameter`, such as
measurement units, number ranges and date formats, and `ParameterLookupProbe`
covers queries, options providers, collection sizes and supported enum cases. `SummariesProbe` covers `When` and `Switch` summaries on
parameters, entity identifiers, unions and the widget family, and localization
tables. `QueriesProbe` covers string and property queries, their comparators,
whose resolvers register no input types, sorting, and find-intent descriptions.
`ResolversProbe` covers custom resolvers, which add their input type's inputs,
`PackageProbe` an app's own `AppIntentsPackage` (a target
whose only type is its package still gets an empty registration), and `DefaultsProbe` enum,
optional and array defaults, enums with raw values, which Xcode identifies by
raw value except in summary conditions, and a union's declared case titles
and type names, which register as an enum's do.
`ShortcutsProbe` covers App Shortcuts whose phrases name an entity or enum
parameter, several phrases per shortcut, and the `TypeDisplayRepresentation`
initializer's numeric formats and synonyms. Its strings data and language model
are checked in beside its registration. Xcode trains such a phrase once per
title (an entity's type name or each enum case's title), translated through the
locale's `Localizable.strings`. Once a locale's `AppShortcuts.strings`
translates any phrase of a shortcut, only that shortcut's translated phrases
are trained. `ShortcutOptionsProbe` covers a provider's tile color and
negative phrases, and shortcuts without a short title or image, with a
parameter presentation, or inside `if #available`. Xcode gives a shortcut the
platforms of the last such block before it, even one after the block, and
registers none from a nested block, which the compiler records empty. Xcode trains the negative phrases ahead of its own,
treats them as one group for translation, and records each parameter type a
trained phrase names with its first title. Both shortcut probes check in the
`root.ssu.yaml` Xcode archives beside the model. Xcode trains each phrase as a
template: `{…}` is optional, `(…)` groups, `|` separates alternatives and a
backslash escapes one of `$|(){}`. Titles and the app name are templates too,
read without surrounding spaces; Xcode skips one it can't read unless it comes
first, and Xcode 27 also skips empty titles. `static/` holds an app that
statically links a framework with App Intents: the app registers the
framework's metadata with its own, and its package lists the framework's
package. `static/regen.py` captures it, since `regen.py` builds one target.
A type also stops extraction when it adopts an `AppIntents` intent, entity, enum,
or query protocol missing from the SDK checklist, and so does a `@UnionValue` case
without a declared title whose name holds a character outside the casing tables in
`case_title.rs`.
A system intent stops extraction when it sets `openAppWhenRun` to false where the
protocol requires the app to open. So do search criteria other than
`StringSearchCriteria`, video categories or search scopes that aren't constant cases
from the iOS 27.2 SDK, and `UTType` initializers whose first argument is not a string
literal. A `UTType` constant also stops extraction when the target
Xcode fails the build on it: `.jpegxl` with Xcode 27.2, and nine more constants with
Xcode 26.6.

`SchemasProbe` adopts each of the 304 Apple Intelligence schemas the iOS 27.2 SDK
declares. Xcode takes a schema's name, version, Spotlight keys, parameter
defaults and update target from the build Mac's private AppIntentSchemas
catalog, not from Xcode or the SDK. `schema_probe.py` writes the probe from that
catalog, and `schema_catalog.py` writes the extractor's schema table from it, so
rerun both when a macOS update changes the catalog. The probe builds for a
device, since only the device SDK has VisualIntelligence. The older
`AssistantSchemas` macros, the only ones Xcode 26.6 has, leave the schema's name
out of the compiler capture. Xcode reads it from the macro's attribute in the
Swift file the capture names, and so does the extractor. `AssistantSchemasProbe`
adopts the 165 schemas those macros offer and builds with both Xcodes.
Localized shortcut phrase models and availability beyond the platform annotations
in the snippet probe need more coverage. Device registration and Siri interaction
require separate runtime tests.

## SDK upgrade checks

The iOS 27.2 checklist links each parameter option, result protocol, summary
form, and adopted protocol to its evidence. It also lists the two result compositions involving
`OpensIntent`. The iOS 26.5 and 27.2 inventories record the public overloads
within each family. Xcode 26.6 uses an earlier enum and entity schema and infers
an instance parameter named `parameterSummary` from its name and type. Xcode
27.2 emits the explicit wrapper options for that property.
[SDK coverage and remaining gaps](sdk-27.2.md) · [Upgrading to a new Xcode](XCODE_UPGRADE.md)

On a Mac with XcodeGen, run the following from the repository root. Use an empty
capture directory for each Xcode version. Set `DEVELOPER_DIR` to select Xcode.

```sh
cargo build --locked -p sweetpad-cli --bin sweetpad
python3 -B -I sweetpad-cli/fixtures/appintents/sdk_coverage.py
python3 -B -I sweetpad-cli/fixtures/appintents/regen.py --export-registration .build/intent-captures
```

Copy the capture directory to Linux, build the CLI with the same Cargo command,
and run the replay. CI transfers the synthetic compiler inputs and registrations
between its macOS and Linux jobs.

```sh
python3 -B -I sweetpad-cli/fixtures/appintents/verify_registration.py .build/intent-captures
```

The capture also keeps each App Shortcuts probe's app as Xcode built it: its
`Info.plist`, string tables, `root.ssu.yaml` and phrase models. A Rust test trains
each again and compares the result with Xcode's. It sorts locales and variables,
which Xcode writes in hash order, and compares English models in full. Another
language trains without the prefixes and negative examples a Mac's SDK export
supplies, so its phrases must be a subset of Xcode's:

```sh
SWEETPAD_TRAINING_CAPTURES=.build/intent-captures cargo test -p sweetpad-cli training_matches_xcode_captures -- --ignored
```

The replay compares every field in `extract.actionsdata` and `version.json`
for each supported probe. It checks the two generator identities separately
and preserves the pairing of keys and values in unordered metadata. It also
checks native controls and the named diagnostics for unsupported declarations.
The SDK-specific fingerprints cover both documents for all twenty-two native probes,
including the negative cases. Xcode must fail to build `ContentTypesRejected`, and
the replay checks that Xcode names the same `UTType` constants the extractor rejects.
Xcode must also fail to build `ComputedDeprecationRejected`, and the extractor must
stop on its computed deprecation message. The replay checks the Xcode build identifier
literally before computing fingerprints that can be compared across builds.

On an SDK upgrade, inspect new declarations, overloads and registration changes.
Add evidence to the versioned checklist, regenerate the affected fixtures, then
run `sdk_coverage.py --update-signatures` and replay the fresh captures with
`verify_registration.py CAPTURES --update-registrations` to record the reviewed
baselines. If the SDK check reports a new `UTType` constant, add it to
`ContentTypesProbe.swift`, or to `ContentTypesRejected.swift` when Xcode fails the
build on it. Build the probe with each Xcode and add the constant to `content_types.rs`
at the position Xcode numbers it, with whether each Xcode builds it. Xcode numbers
the constants the build Mac knows, in an order that differs from `UTCoreTypes.h`, so
the same Xcode numbers them differently on macOS 26 and macOS 27. The extractor
follows macOS 26 for Xcode 26 and macOS 27 for Xcode 27, so replay Xcode 26 captures
from a macOS 26 runner. The schema probes depend on the build Mac's schema catalog
the same way, so the replay refuses a `ContentTypesProbe`, `SchemasProbe` or
`AssistantSchemasProbe` capture from any other macOS. CI runs these checks on pushes to `main` and weekly.
