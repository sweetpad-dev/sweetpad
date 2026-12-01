# iOS App Intents SDK coverage

Xcode 27.2 (27B52) exposes 445 checklist entries: 90 match Xcode, 1 has no effect on registration, and 354 stop extraction with a named diagnostic. Xcode 26.6 (17F113) exposes 312 of them, without the declarations iOS 27 introduced. The inventory covers public `IntentParameter` initializer labels across value types, string input settings and connection cases, protocols refining `IntentResult`, the App Intent summary builders, protocols refining `AppIntent`, `AppEntity`, `AppEnum` and `EntityQuery`, Apple Intelligence schemas, the `AppIntents` macros, `UTType` initializers for file entity content types, and two computed forms of matched declarations. Each match applies to the Swift types and constant expressions in the linked probe. `sdk_coverage.py` prints the count for each classification.

| Xcode | iOS SDK | Public declarations including overloads | Native registration |
| --- | --- | ---: | --- |
| 26.6 (17F113) | 26.5 | [542 declarations](sdk-26.5-signatures.txt) | [Eleven probe fingerprints](sdk-26.5-registration.json) |
| 27.2 (27B52) | 27.2 | [587 declarations](sdk-27.2-signatures.txt) | [Eleven probe fingerprints](sdk-27.2-registration.json) |

CI compares the installed SDK’s public symbol graph, including overlays, with the most recent reviewed snapshot at or below that SDK version. It checks additions, removals and changes to overloads, including declarations that reuse existing labels. The registration check also compares fresh Xcode output to Linux and to the native fingerprints in the table. [SDK check](sdk_coverage.py) · [Registration check](verify_registration.py)

## Parameter initializer options

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `parameter.controlStyle` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.currencyCodes` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.default` | Match | [TypesIntent](Types.swift#L25) · [Types.actionsdata](Types.actionsdata) |
| `parameter.defaultUnit` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.defaultUnitAdjustForLocale` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.defaultValue` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.description` | Match | [FileInputIntent](Files.swift#L5) · [Files.actionsdata](Files.actionsdata) |
| `parameter.displayName` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.displayStyle` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.inclusiveRange` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) · [RangeProbe](Unsupported.swift#L30) |
| `parameter.inputConnectionBehavior` | Match | [ConnectionProbe](ResultProtocols.swift#L69) · [Xcode registration](ResultProtocols.actionsdata#L164) |
| `parameter.inputOptions` | Match | [allOff](InputOptionsProbe.swift#L9) · [Xcode parameter](InputOptionsProbe.actions.json#L29) |
| `parameter.kind` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.mode` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.optionsProvider` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) · [OptionsProviderProbe](Unsupported.swift#L40) |
| `parameter.query` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.requestDisambiguationDialog` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.requestValueDialog` | No effect | [PromptProbe](ResultProtocols.swift#L10) · [Xcode registration](ResultProtocols.actionsdata#L550) · [native control comparison](verify_registration.py#L62) |
| `parameter.resolvers` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.size` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.supportedContentTypes` | Match | [FileInputIntent](Files.swift#L5) · [Files.actionsdata](Files.actionsdata) |
| `parameter.supportedTypeIdentifiers` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.supportedValues` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.supportsNegativeNumbers` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.title` | Match | [TypesIntent](Types.swift#L25) · [Types.actionsdata](Types.actionsdata) |
| `parameter.unit` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |
| `parameter.unitAdjustForLocale` | Diagnostic | [per-option extractor diagnostic](verify_registration.py#L100) |

## Connection behavior

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `connection.connectToPreviousIntentResult` | Match | [ConnectionProbe](ResultProtocols.swift#L69) · [Xcode registration](ResultProtocols.actionsdata#L164) |
| `connection.default` | Match | [ConnectionProbe](ResultProtocols.swift#L69) · [Xcode registration](ResultProtocols.actionsdata#L164) |
| `connection.never` | Match | [ConnectionProbe](ResultProtocols.swift#L69) · [Xcode registration](ResultProtocols.actionsdata#L164) |

## String input options

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `inputOptions.CapitalizationType.allCharacters` | Match | [allOn](InputOptionsProbe.swift#L11) · [Xcode parameter](InputOptionsProbe.actions.json#L125) |
| `inputOptions.CapitalizationType.none` | Match | [allOff](InputOptionsProbe.swift#L9) · [Xcode parameter](InputOptionsProbe.actions.json#L29) |
| `inputOptions.CapitalizationType.sentences` | Match | [url](InputOptionsProbe.swift#L17) · [Xcode parameter](InputOptionsProbe.actions.json#L352) |
| `inputOptions.CapitalizationType.words` | Match | [punct](InputOptionsProbe.swift#L15) · [Xcode parameter](InputOptionsProbe.actions.json#L280) |
| `inputOptions.KeyboardType.URL` | Match | [url](InputOptionsProbe.swift#L17) · [Xcode parameter](InputOptionsProbe.actions.json#L352) |
| `inputOptions.KeyboardType.asciiCapable` | Match | [allOn](InputOptionsProbe.swift#L11) · [Xcode parameter](InputOptionsProbe.actions.json#L125) |
| `inputOptions.KeyboardType.default` | Match | [allOff](InputOptionsProbe.swift#L9) · [Xcode parameter](InputOptionsProbe.actions.json#L29) |
| `inputOptions.KeyboardType.numberPad` | Match | [numberPad](InputOptionsProbe.swift#L19) · [Xcode parameter](InputOptionsProbe.actions.json#L424) |
| `inputOptions.KeyboardType.numbersAndPunctuation` | Match | [punct](InputOptionsProbe.swift#L15) · [Xcode parameter](InputOptionsProbe.actions.json#L280) |
| `inputOptions.autocorrect` | Match | [autocorrect](InputOptionsProbe.swift#L25) · [Xcode parameter](InputOptionsProbe.actions.json#L622) |
| `inputOptions.capitalizationType` | Match | [allOn](InputOptionsProbe.swift#L11) · [Xcode parameter](InputOptionsProbe.actions.json#L125) |
| `inputOptions.keyboardType` | Match | [allOff](InputOptionsProbe.swift#L9) · [Xcode parameter](InputOptionsProbe.actions.json#L29) |
| `inputOptions.multiline` | Match | [allOn](InputOptionsProbe.swift#L11) · [Xcode parameter](InputOptionsProbe.actions.json#L125) |
| `inputOptions.smartDashes` | Match | [dashes](InputOptionsProbe.swift#L23) · [Xcode parameter](InputOptionsProbe.actions.json#L556) |
| `inputOptions.smartQuotes` | Match | [quotes](InputOptionsProbe.swift#L21) · [Xcode parameter](InputOptionsProbe.actions.json#L490) |

## Result protocols and compositions

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `result.IntentResult` | Match | [ConfirmProbe](ResultProtocols.swift#L4) · [Xcode registration](ResultProtocols.actionsdata#L3) |
| `result.OpensIntent` | Match | [OpensProbeIntent](OutputProbe.swift#L22) · [Xcode action](OutputProbe.actions.json#L182) |
| `result.OpensIntent+ProvidesDialog` | Match | [OpensWithDialogProbe](ResultProtocols.swift#L62) · [Xcode registration](ResultProtocols.actionsdata#L476) |
| `result.OpensIntent+ShowsSnippetView` | Match | [OpensWithViewProbe](ResultProtocols.swift#L54) · [Xcode registration](ResultProtocols.actionsdata#L513) |
| `result.ProvidesDialog` | Match | [DialogOnlyProbeIntent](OutputProbe.swift#L5) · [Xcode action](OutputProbe.actions.json#L46) |
| `result.ReturnsValue` | Match | [Greet](DataApp.swift#L3) · [extract.actionsdata](extract.actionsdata) |
| `result.ShowsSnippetIntent` | Match | [InteractiveResultProbe](ResultProtocols.swift#L47) · [Xcode registration](ResultProtocols.actionsdata#L436) · [ConfirmationSnippet](ResultProtocols.swift#L18) |
| `result.ShowsSnippetView` | Match | [SnippetOnlyProbeIntent](OutputProbe.swift#L10) · [Xcode action](OutputProbe.actions.json#L219) |

## Parameter summaries

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `summary.Case` | Diagnostic | [SwitchProbe](Unsupported.swift#L12) · [extractor diagnostic](verify_registration.py#L72) |
| `summary.DefaultCase` | Diagnostic | [SwitchProbe](Unsupported.swift#L12) · [extractor diagnostic](verify_registration.py#L72) |
| `summary.Summary` | Match | [SummaryTwoProbeIntent](OutputProbe.swift#L35) · [Xcode action](OutputProbe.actions.json#L617) |
| `summary.Summary()` | Match | [NoSummaryTextProbeIntent](OutputProbe.swift#L60) · [Xcode action](OutputProbe.actions.json#L131) |
| `summary.Summary(_:)` | Match | [SummaryParametersOnlyProbeIntent](OutputProbe.swift#L74) · [Xcode action](OutputProbe.actions.json#L458) |
| `summary.Summary(_:table:)` | Match | [EmptySummaryTextProbeIntent](OutputProbe.swift#L68) · [Xcode action](OutputProbe.actions.json#L83) |
| `summary.Summary(_:table:_:)` | Match | [SummaryTwoProbeIntent](OutputProbe.swift#L35) · [Xcode action](OutputProbe.actions.json#L617) |
| `summary.Switch` | Diagnostic | [SwitchProbe](Unsupported.swift#L12) · [extractor diagnostic](verify_registration.py#L72) |
| `summary.When` | Diagnostic | [WhenProbe](Unsupported.swift#L3) · [extractor diagnostic](verify_registration.py#L72) |
| `summary.table` | Diagnostic | [TableProbe](Unsupported.swift#L24) · [extractor diagnostic](verify_registration.py#L72) |


An explicit non-nil localization table is covered by `summary.table`. The two plain summary initializers accepting a table match with its default nil value. The conditional probe exercises both branches of `When` and includes `Case` and `DefaultCase` in a single `Switch`; the extractor rejects the enclosing condition.

For the 20 unsupported parameter labels, the test adds each label to a valid compiler capture and requires a named error at the public extractor entry point. Range and dynamic options also have native Swift probes. Supported type identifiers for file contents and the constant input options are limited to the values in their probes. Siri presentation, runtime prompts and interaction with a rendered snippet are outside this registration comparison.

## Adopted protocols

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `protocol.AppUnionValueCasesProviding` | Match | [SampleUnion](Types.swift#L65) · [Xcode registration](Types.actionsdata) · [case titles](../../src/cli/appintents/metadata.rs#L1095) · [Xcode 26 diagnostic](../../src/cli/appintents/metadata/representations.rs#L315) |
| `protocol.AssistantEntity` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AssistantEnum` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AssistantIntent` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AssistantSchemaEntity` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AssistantSchemaEnum` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AssistantSchemaIntent` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `protocol.AudioPlaybackIntent` | Match | [AudioPlaybackProbe](SystemProtocolsProbe.swift#L25) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.AudioRecordingIntent` | Match | [AudioRecordingProbe](SystemProtocolsProbe.swift#L30) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.AudioStartingIntent` | Match | [AudioStartingProbe](SystemProtocolsProbe.swift#L36) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.CameraCaptureIntent` | Match | [CameraCaptureProbe](SystemProtocolsProbe.swift#L41) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.CancellableIntent` | Match | [CancellableProbe](IntentProtocolsProbe.swift#L21) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.ControlConfigurationIntent` | Match | [ControlConfigurationProbe](IntentProtocolsProbe.swift#L27) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.CustomIntentMigratedAppIntent` | Match | [CustomIntentMigratedProbe](IntentProtocolsProbe.swift#L32) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.DeleteIntent` | Match | [DeleteProbe](SystemProtocolsProbe.swift#L46) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.DeprecatedAppIntent` | Match | [DeprecatedMessageProbe](IntentProtocolsProbe.swift#L53) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.EntityPropertyQuery` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L263) |
| `protocol.EntityStringQuery` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L263) |
| `protocol.EnumerableEntityQuery` | Match | [EnumerableProbeQuery](EntityProtocolsProbe.swift#L95) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.FileEntity` | Match | [FileProbeEntity](EntityProtocolsProbe.swift#L20) · [Xcode registration](EntityProtocolsProbe.actionsdata) · [content types](ContentTypesProbe.actionsdata) |
| `protocol.ForegroundContinuableIntent` | Match | [ForegroundContinuableProbe](IntentProtocolsProbe.swift#L70) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.IndexedEntity` | Match | [IndexedProbeEntity](EntityProtocolsProbe.swift#L7) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.IndexedEntityQuery` | Match | [IndexedListProbeQuery](EntityProtocolsProbe.swift#L175) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.LiveActivityIntent` | Match | [LiveActivityProbe](SystemProtocolsProbe.swift#L52) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.LiveActivityStartingIntent` | Match | [LiveActivityStartingProbe](SystemProtocolsProbe.swift#L58) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.LongRunningIntent` | Match | [LongRunningProbe](IntentProtocolsProbe.swift#L132) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.OpenIntent` | Match | [OpenEntityProbe](SystemProtocolsProbe.swift#L63) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.OwnershipProvidingEntity` | Match | [OwnedProbeEntity](EntityProtocolsProbe.swift#L159) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.PauseWorkoutIntent` | Match | [PauseWorkoutProbe](SystemProtocolsProbe.swift#L75) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.PlayVideoIntent` | Match | [PlayVideoProbe](SystemProtocolsProbe.swift#L80) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.PredictableIntent` | Match | [PredictableProbe](IntentProtocolsProbe.swift#L82) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.ProgressReportingIntent` | Match | [ProgressReportingProbe](IntentProtocolsProbe.swift#L93) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.PushToTalkTransmissionIntent` | Match | [PushToTalkProbe](SystemProtocolsProbe.swift#L94) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.ResumeWorkoutIntent` | Match | [ResumeWorkoutProbe](SystemProtocolsProbe.swift#L99) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.SetFocusFilterIntent` | Match | [FocusFilterProbe](IntentProtocolsProbe.swift#L98) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.SetValueIntent` | Match | [SetValueProbe](IntentProtocolsProbe.swift#L107) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.ShowInAppSearchResultsIntent` | Match | [ShowInAppSearchDefaultProbe](SystemProtocolsProbe.swift#L104) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.SnippetIntent` | Match | [ConfirmationSnippet](ResultProtocols.swift#L18) · [Xcode registration](ResultProtocols.actionsdata) |
| `protocol.StartWorkoutIntent` | Match | [StartWorkoutProbe](SystemProtocolsProbe.swift#L124) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.SyncableEntity` | Match | [SyncableProbeEntity](EntityProtocolsProbe.swift#L144) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.SystemIntent` | Match | [LiveActivityProbe](SystemProtocolsProbe.swift#L52) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.TargetContentProvidingIntent` | Match | [TargetContentProbe](IntentProtocolsProbe.swift#L114) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.TransientAppEntity` | Match | [TransientProbeEntity](EntityProtocolsProbe.swift#L62) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.UISceneAppIntent` | Match | [SceneProbe](IntentProtocolsProbe.swift#L119) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.URLRepresentableEntity` | Match | [URLProbeEntity](EntityProtocolsProbe.swift#L37) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.URLRepresentableEnum` | Match | [URLProbeEnum](EntityProtocolsProbe.swift#L53) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.URLRepresentableIntent` | Match | [URLRepresentableProbe](IntentProtocolsProbe.swift#L123) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.UndoableIntent` | Match | [UndoableProbe](SystemProtocolsProbe.swift#L135) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.UniqueAppEntity` | Match | [UniqueProbeEntity](EntityProtocolsProbe.swift#L73) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.UniqueAppEntityQuery` | Match | [UniqueProbeQuery](EntityProtocolsProbe.swift#L82) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.WidgetConfigurationIntent` | Match | [ConfigurationIntent](Types.swift#L43) · [Types.actionsdata](Types.actionsdata) |

Each row is a protocol refining `AppIntent`, `AppEntity`, `AppEnum` or `EntityQuery`. A matched protocol either adds its registration fields or, like `PredictableIntent`, registers nothing beyond the adopting type. The extractor rejects an intent, entity, enum or query protocol from the `AppIntents` module that this table doesn't list. `StartDiveIntent` is watchOS only, so the iOS inventory leaves it out; a unit test covers it ([test](../../src/cli/appintents/metadata.rs#L1014)). File entity content types can list `UTType` constants or initializers. Xcode registers each constant by its position among the constants the build Mac knows, in an order that differs from `UTCoreTypes.h`, and rejects some constants. Xcode 26.6 on macOS 26 has no `.markdown` and numbers every later constant one lower than on macOS 27, so the extractor follows macOS 26 for Xcode 26 and macOS 27 for Xcode 27. The [extractor's table](../../src/cli/appintents/metadata/content_types.rs) comes from building [ContentTypesProbe](ContentTypesProbe.swift) and [ContentTypesRejected](ContentTypesRejected.swift) with each Xcode. The SDK check compares the table with the SDK's `UTType` constants.

## Apple Intelligence schemas

Each row is a schema an intent, entity or enum adopts with `@AppIntent(schema:)`, `@AppEntity(schema:)` or `@AppEnum(schema:)`, keyed by kind, domain and member of `AppSchema`. The older `AssistantSchemas` family spells each schema the same way. The macros add the `AssistantSchemaIntent`, `AssistantSchemaEntity` or `AssistantSchemaEnum` conformance, and the extractor stops on those protocols until a schema's registration is matched.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `schema.entity.audio.album` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.algorithmicRadioStation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.ambientSound` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.artist` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.audiobook` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.classicalMusicRecording` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.liveRadioStation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.newsBrief` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.newsProvider` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.playlist` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.podcastCollection` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.podcastEpisode` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.podcastShow` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.radioShow` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.radioShowEpisode` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.song` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.songCollection` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.audio.warmupAudioQueueResult` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.books.audiobook` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.books.book` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.books.settings` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.browser.bookmark` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.browser.readingListItem` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.browser.tab` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.browser.tabGroup` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.browser.window` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.calendar.attendee` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.calendar.calendar` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.calendar.event` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.clock.alarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.clock.stopwatch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.clock.timer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.files.file` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.journal.entry` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.mail.account` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.mail.draft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.mail.mailbox` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.mail.message` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.mail.thread` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.currentLocation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.navigationSession` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.operatingHours` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.operatingTimeRange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.place` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.maps.rating` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.messages.conversation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.messages.customAttachment` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.messages.message` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.messages.messagePerson` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.notes.account` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.notes.folder` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.notes.note` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.phone.phonePerson` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.photos.album` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.photos.asset` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.photos.recognizedPerson` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.presentation.document` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.presentation.slide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.presentation.template` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reader.document` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reader.page` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reminders.group` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reminders.list` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reminders.locationTrigger` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reminders.reminder` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.reminders.section` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.spreadsheet.document` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.spreadsheet.sheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.spreadsheet.template` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.whiteboard.board` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.whiteboard.item` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.wordProcessor.document` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.wordProcessor.page` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.entity.wordProcessor.template` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.activity` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.affinityState` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.appViewIdentifier` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.invocationSource` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.playbackAttributes` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.audio.queueInsertionLocation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.contentType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.font` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.fontSize` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.navigationDirection` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.pageNavigationSetting` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.relativeCharacterSpacingChange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.relativeFontChange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.relativeLineSpacingChange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.relativeWordSpacingChange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.books.theme` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.browser.clearHistoryTimeFrame` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.calendar.attendeeStatus` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.calendar.attendeeType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.calendar.eventSpan` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.calendar.eventStatus` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.camera.captureDevice` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.camera.captureDuration` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.camera.captureMode` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.clock.alarmTriggerState` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.clock.stopwatchState` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.clock.timerState` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.mail.category` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.amenity` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.incident` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.navigationPreferences` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.operatingStatus` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.priceRange` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.ratingDescriptor` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.maps.transportType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.messages.conversationAttribute` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.messages.customReaction` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.messages.messageAttribute` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.messages.messageEffect` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.messages.messageType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.phone.audioVisualMode` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.photos.albumType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.photos.assetType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.photos.filterType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.photos.rotationDirection` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.reader.documentKind` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.reminders.listType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.reminders.locationTriggerEvent` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.whiteboard.color` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.enum.whiteboard.itemType` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.assistant.activate` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.addToLibrary` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.addToPlaylist` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.createStation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.playAudio` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.recognizeAudio` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.updateAudioAffinity` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.audio.warmupAudioQueue` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.navigatePage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.openBook` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.playAudiobook` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.search` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.updateCharacterSpacing` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.updateFontSize` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.updateLineSpacing` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.updateSettings` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.books.updateWordSpacing` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.bookmarkTab` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.bookmarkURL` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.clearHistory` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.closeTabs` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.closeWindows` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.createTab` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.createWindow` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.deleteBookmarks` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.findOnPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.openBookmark` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.openURLInTab` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.search` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.browser.switchTab` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.calendar.createEvent` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.calendar.deleteEvent` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.calendar.updateEvent` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.camera.openInCaptureMode` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.camera.setDevice` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.camera.startCapture` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.camera.stopCapture` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.camera.switchDevice` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.cancelTimer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.createAlarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.createTimer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.deleteAlarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.dismissAlarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.lapStopwatch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.pauseTimer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.resetStopwatch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.resumeTimer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.snoozeAlarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.startStopwatch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.stopStopwatch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.updateAlarm` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.clock.updateTimer` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.files.createFolder` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.files.deleteFiles` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.files.moveFiles` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.files.openFile` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.files.renameFile` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.journal.createAudioEntry` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.journal.createEntry` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.journal.deleteEntry` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.journal.search` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.journal.updateEntry` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.archiveMail` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.createDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.deleteDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.deleteMail` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.forwardMail` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.openDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.openMessage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.replyMail` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.saveDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.sendDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.updateDraft` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.mail.updateMail` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.reportIncident` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.shareETA` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.startNavigation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.stopNavigation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.stopShareETA` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.maps.updateNavigationWaypoints` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.messages.draftMessage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.messages.editSentMessage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.messages.sendMessage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.messages.setMessageReadStatus` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.messages.unsendMessage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.notes.appendText` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.notes.createNote` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.notes.updateNote` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.phone.startCall` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.addAssetsToAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.cleanupPhoto` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.copyEdits` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.createAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.createAssets` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.crop` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.deleteAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.deleteAssets` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.duplicateAssets` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.editAsset` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.openAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.openAsset` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.pasteEdits` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.postToSharedAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.removeAssetsFromAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.search` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setDepth` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setExposure` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setFilter` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setRotation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setSaturation` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.setWarmth` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.straighten` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.toggleDepth` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.toggleSuggestedEdits` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.updateAlbum` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.updateAsset` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.photos.updateRecognizedPerson` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addAudioToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addCommentToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addImageToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addTextBoxToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addVideoToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.addWebVideoToSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.create` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.createSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.deleteSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.open` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.openSlide` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.setSlideTitle` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.startPlayback` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.stopPlayback` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.presentation.update` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.deletePages` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.enhanceDocuments` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.insertPages` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.openDocument` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.openPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.resizeDocuments` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.rotateDocuments` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.rotatePages` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reader.searchDocuments` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reminders.createList` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reminders.createReminder` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reminders.createSection` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reminders.deleteReminders` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.reminders.updateReminder` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addAudioToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addCommentToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addImageToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addTextBoxToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addVideoToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.addWebVideoToSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.create` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.createSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.delete` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.deleteSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.open` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.openSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.update` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.spreadsheet.updateSheet` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.system.open` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.system.search` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.system.searchInApp` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.visualIntelligence.semanticContentSearch` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.createBoard` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.createItem` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.deleteBoard` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.deleteItem` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.openBoard` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.updateBoard` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.whiteboard.updateItem` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.addAudioToPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.addImageToPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.addTextBoxToPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.addVideoToPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.addWebVideoToPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.create` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.createPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.open` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `schema.intent.wordProcessor.openPage` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |

## Macros

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `macro.AppEntity(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.AppEnum(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.AppIntent(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.AssistantEntity(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.AssistantEnum(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.AssistantIntent(schema:)` | Diagnostic | [schema protocol diagnostic](../../src/cli/appintents/metadata.rs#L110) · [test](../../src/cli/appintents/metadata.rs#L1048) |
| `macro.ComputedProperty()` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.ComputedProperty(customIndexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.ComputedProperty(indexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.ComputedProperty(title:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.ComputedProperty(title:customIndexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.ComputedProperty(title:indexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [ComputedPropertyProbe](Unsupported.swift#L47) |
| `macro.DeferredProperty()` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [DeferredPropertyProbe](Unsupported.swift#L61) |
| `macro.DeferredProperty(indexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [DeferredPropertyProbe](Unsupported.swift#L61) |
| `macro.DeferredProperty(title:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [DeferredPropertyProbe](Unsupported.swift#L61) |
| `macro.DeferredProperty(title:indexingKey:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L129) · [DeferredPropertyProbe](Unsupported.swift#L61) |
| `macro.UnionValue()` | Match | [SampleUnion](Types.swift#L65) · [Xcode registration](Types.actionsdata) · [case titles](../../src/cli/appintents/metadata.rs#L1095) · [Xcode 26 diagnostic](../../src/cli/appintents/metadata/representations.rs#L315) |

## File entity content type forms

Each row is a `UTType` initializer a file entity's `supportedContentTypes` can call instead of listing a constant. Xcode registers the initializer's first string, even a filename extension or MIME type, and registers a string that names a known constant as that constant.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `contentType.init(_:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(exportedAs:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(filenameExtension:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(from:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L243) · [test](../../src/cli/appintents/metadata.rs#L1149) |
| `contentType.init(identifier:allowUndeclared:)` | Match | [LatestContentTypes](ContentTypesProbe.swift#L84) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(importedAs:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(mimeType:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(tag:tagClass:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |

## Computed values

A declaration the checklist matches can still compute a value the compiler capture does not hold as a constant. Xcode fails the build on a computed deprecation message, and the extractor stops on it. Xcode registers a migrated intent under its type name when its class name is computed, and so does the extractor.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `form.computedDeprecationMessage` | Match | [Xcode rejection](ComputedDeprecationRejected.swift#L9) · [extractor diagnostic](../../src/cli/appintents/metadata.rs#L486) |
| `form.computedIntentClassName` | Match | [ComputedClassNameProbe](IntentProtocolsProbe.swift#L39) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
