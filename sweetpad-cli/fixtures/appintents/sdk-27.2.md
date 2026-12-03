# iOS App Intents SDK coverage

Xcode 27.2 (27B52) exposes 445 checklist entries: 443 match Xcode, 1 has no effect on registration, and 1 stops extraction with a named diagnostic. Xcode 26.6 (17F113) exposes 312 of them, without the declarations iOS 27 introduced. The inventory covers public `IntentParameter` initializer labels across value types, string input settings and connection cases, protocols refining `IntentResult`, the App Intent summary builders, protocols refining `AppIntent`, `AppEntity`, `AppEnum` and `EntityQuery`, Apple Intelligence schemas, the `AppIntents` macros, `UTType` initializers for file entity content types, and two computed forms of matched declarations. Each match applies to the Swift types and constant expressions in the linked probe. `sdk_coverage.py` prints the count for each classification.

| Xcode | iOS SDK | Public declarations including overloads | Native registration |
| --- | --- | ---: | --- |
| 26.6 (17F113) | 26.5 | [542 declarations](sdk-26.5-signatures.txt) | [Twenty-one probe fingerprints](sdk-26.5-registration.json) |
| 27.2 (27B52) | 27.2 | [587 declarations](sdk-27.2-signatures.txt) | [Twenty-one probe fingerprints](sdk-27.2-registration.json) |

CI compares the installed SDK’s public symbol graph, including overlays, with the most recent reviewed snapshot at or below that SDK version. It checks additions, removals and changes to overloads, including declarations that reuse existing labels. The registration check also compares fresh Xcode output to Linux and to the native fingerprints in the table. [SDK check](sdk_coverage.py) · [Registration check](verify_registration.py)

## Parameter initializer options

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `parameter.controlStyle` | Match | [NumberOptionsProbe](ParameterOptionsProbe.swift#L472) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.currencyCodes` | Match | [CurrencyOptionsProbe](ParameterOptionsProbe.swift#L488) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.default` | Match | [TypesIntent](Types.swift#L25) · [DefaultsIntent](DefaultsProbe.swift#L39) · [Xcode registration](DefaultsProbe.actionsdata) |
| `parameter.defaultUnit` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L13) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.defaultUnitAdjustForLocale` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L14) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.defaultValue` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L11) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.description` | Match | [FileInputIntent](Files.swift#L5) · [Files.actionsdata](Files.actionsdata) |
| `parameter.displayName` | Match | [MiscOptionsProbe](ParameterOptionsProbe.swift#L531) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.displayStyle` | Match | [MiscOptionsProbe](ParameterOptionsProbe.swift#L533) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.inclusiveRange` | Match | [NumberOptionsProbe](ParameterOptionsProbe.swift#L474) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.inputConnectionBehavior` | Match | [ConnectionProbe](ResultProtocols.swift#L69) · [Xcode registration](ResultProtocols.actionsdata#L164) |
| `parameter.inputOptions` | Match | [allOff](InputOptionsProbe.swift#L9) · [Xcode parameter](InputOptionsProbe.actions.json#L29) |
| `parameter.kind` | Match | [DateOptionsProbe](ParameterOptionsProbe.swift#L498) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.mode` | Match | [PersonOptionsProbe](ParameterOptionsProbe.swift#L511) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.optionsProvider` | Match | [EntityOptionsIntent](ParameterLookupProbe.swift#L51) · [Xcode registration](ParameterLookupProbe.actionsdata) |
| `parameter.query` | Match | [EntityOptionsIntent](ParameterLookupProbe.swift#L50) · [Xcode registration](ParameterLookupProbe.actionsdata) |
| `parameter.requestDisambiguationDialog` | Match | [EntityOptionsIntent](ParameterLookupProbe.swift#L49) · [Xcode registration](ParameterLookupProbe.actionsdata) |
| `parameter.requestValueDialog` | No effect | [PromptProbe](ResultProtocols.swift#L10) · [Xcode registration](ResultProtocols.actionsdata#L550) · [native control comparison](verify_registration.py#L62) |
| `parameter.resolvers` | Match | [ResolversIntent](ResolversProbe.swift#L37) · [Xcode registration](ResolversProbe.actionsdata) |
| `parameter.size` | Match | [EntityOptionsIntent](ParameterLookupProbe.swift#L52) · [Xcode registration](ParameterLookupProbe.actionsdata) |
| `parameter.supportedContentTypes` | Match | [FileInputIntent](Files.swift#L5) · [Files.actionsdata](Files.actionsdata) |
| `parameter.supportedTypeIdentifiers` | Match | [MiscOptionsProbe](ParameterOptionsProbe.swift#L537) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.supportedValues` | Match | [EnumOptionsIntent](ParameterLookupProbe.swift#L62) · [Xcode registration](ParameterLookupProbe.actionsdata) |
| `parameter.supportsNegativeNumbers` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L11) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.title` | Match | [TypesIntent](Types.swift#L25) · [Types.actionsdata](Types.actionsdata) |
| `parameter.unit` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L11) · [Xcode registration](ParameterOptionsProbe.actionsdata) |
| `parameter.unitAdjustForLocale` | Match | [UnitsAccelerationProbe](ParameterOptionsProbe.swift#L11) · [Xcode registration](ParameterOptionsProbe.actionsdata) |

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
| `summary.Case` | Match | [SwitchSummary](SummariesProbe.swift#L129) · [Xcode registration](SummariesProbe.actionsdata) |
| `summary.DefaultCase` | Match | [SwitchSummary](SummariesProbe.swift#L134) · [Xcode registration](SummariesProbe.actionsdata) |
| `summary.Summary` | Match | [SummaryTwoProbeIntent](OutputProbe.swift#L35) · [Xcode action](OutputProbe.actions.json#L617) |
| `summary.Summary()` | Match | [NoSummaryTextProbeIntent](OutputProbe.swift#L60) · [Xcode action](OutputProbe.actions.json#L131) |
| `summary.Summary(_:)` | Match | [SummaryParametersOnlyProbeIntent](OutputProbe.swift#L74) · [Xcode action](OutputProbe.actions.json#L458) |
| `summary.Summary(_:table:)` | Match | [EmptySummaryTextProbeIntent](OutputProbe.swift#L68) · [Xcode action](OutputProbe.actions.json#L83) |
| `summary.Summary(_:table:_:)` | Match | [SummaryTwoProbeIntent](OutputProbe.swift#L35) · [Xcode action](OutputProbe.actions.json#L617) |
| `summary.Switch` | Match | [SwitchSummary](SummariesProbe.swift#L128) · [Xcode registration](SummariesProbe.actionsdata) |
| `summary.When` | Match | [EqualSummary](SummariesProbe.swift#L60) · [Xcode registration](SummariesProbe.actionsdata) |
| `summary.table` | Match | [TableSummary](SummariesProbe.swift#L159) · [Xcode registration](SummariesProbe.actionsdata) |


An explicit non-nil localization table is covered by `summary.table`. The two plain summary initializers accepting a table match with its default nil value. The conditional probe exercises both branches of `When` and includes `Case` and `DefaultCase` in a single `Switch`; the extractor rejects the enclosing condition.

For the 20 unsupported parameter labels, the test adds each label to a valid compiler capture and requires a named error at the public extractor entry point. Range and dynamic options also have native Swift probes. Supported type identifiers for file contents and the constant input options are limited to the values in their probes. Siri presentation, runtime prompts and interaction with a rendered snippet are outside this registration comparison.

## Adopted protocols

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `protocol.AppUnionValueCasesProviding` | Match | [SampleUnion](Types.swift#L65) · [Xcode registration](Types.actionsdata) · [case titles](../../src/cli/appintents/metadata/case_title.rs#L390) · [declared case titles](DefaultsProbe.swift#L28) · [derived case titles](DefaultsProbe.swift#L65) · [Xcode 26 diagnostic](../../src/cli/appintents/metadata/representations.rs#L417) |
| `protocol.AssistantEntity` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AssistantEnum` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AssistantIntent` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AssistantSchemaEntity` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AssistantSchemaEnum` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AssistantSchemaIntent` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `protocol.AudioPlaybackIntent` | Match | [AudioPlaybackProbe](SystemProtocolsProbe.swift#L25) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.AudioRecordingIntent` | Match | [AudioRecordingProbe](SystemProtocolsProbe.swift#L30) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.AudioStartingIntent` | Match | [AudioStartingProbe](SystemProtocolsProbe.swift#L36) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.CameraCaptureIntent` | Match | [CameraCaptureProbe](SystemProtocolsProbe.swift#L41) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.CancellableIntent` | Match | [CancellableProbe](IntentProtocolsProbe.swift#L21) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.ControlConfigurationIntent` | Match | [ControlConfigurationProbe](IntentProtocolsProbe.swift#L27) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.CustomIntentMigratedAppIntent` | Match | [CustomIntentMigratedProbe](IntentProtocolsProbe.swift#L32) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.DeleteIntent` | Match | [DeleteProbe](SystemProtocolsProbe.swift#L46) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.DeprecatedAppIntent` | Match | [DeprecatedMessageProbe](IntentProtocolsProbe.swift#L53) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.EntityPropertyQuery` | Match | [BookQuery](QueriesProbe.swift#L17) · [Xcode registration](QueriesProbe.actionsdata) |
| `protocol.EntityStringQuery` | Match | [AuthorQuery](QueriesProbe.swift#L61) · [Xcode registration](QueriesProbe.actionsdata) |
| `protocol.EnumerableEntityQuery` | Match | [EnumerableProbeQuery](EntityProtocolsProbe.swift#L95) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.FileEntity` | Match | [FileProbeEntity](EntityProtocolsProbe.swift#L20) · [Xcode registration](EntityProtocolsProbe.actionsdata) · [content types](ContentTypesProbe.actionsdata) |
| `protocol.ForegroundContinuableIntent` | Match | [ForegroundContinuableProbe](IntentProtocolsProbe.swift#L70) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.IndexedEntity` | Match | [IndexedProbeEntity](EntityProtocolsProbe.swift#L7) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.IndexedEntityQuery` | Match | [IndexedListProbeQuery](EntityProtocolsProbe.swift#L210) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `protocol.LiveActivityIntent` | Match | [LiveActivityProbe](SystemProtocolsProbe.swift#L52) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.LiveActivityStartingIntent` | Match | [LiveActivityStartingProbe](SystemProtocolsProbe.swift#L58) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.LongRunningIntent` | Match | [LongRunningProbe](IntentProtocolsProbe.swift#L132) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
| `protocol.OpenIntent` | Match | [OpenEntityProbe](SystemProtocolsProbe.swift#L63) · [Xcode actions](SystemProtocolsProbe.actions.json) |
| `protocol.OwnershipProvidingEntity` | Match | [OwnedProbeEntity](EntityProtocolsProbe.swift#L194) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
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
| `protocol.SyncableEntity` | Match | [SyncableProbeEntity](EntityProtocolsProbe.swift#L179) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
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

Each row is a protocol refining `AppIntent`, `AppEntity`, `AppEnum` or `EntityQuery`. A matched protocol either adds its registration fields or, like `PredictableIntent`, registers nothing beyond the adopting type. The extractor rejects an intent, entity, enum or query protocol from the `AppIntents` module that this table doesn't list. `StartDiveIntent` is watchOS only, so the iOS inventory leaves it out; a unit test covers it ([test](../../src/cli/appintents/metadata.rs#L1245)). File entity content types can list `UTType` constants or initializers. Xcode registers each constant by its position among the constants the build Mac knows, in an order that differs from `UTCoreTypes.h`, and rejects some constants. Xcode 26.6 on macOS 26 has no `.markdown` and numbers every later constant one lower than on macOS 27, so the extractor follows macOS 26 for Xcode 26 and macOS 27 for Xcode 27. The [extractor's table](../../src/cli/appintents/metadata/content_types.rs) comes from building [ContentTypesProbe](ContentTypesProbe.swift) and [ContentTypesRejected](ContentTypesRejected.swift) with each Xcode. The SDK check compares the table with the SDK's `UTType` constants.

## Apple Intelligence schemas

Each row is a schema an intent, entity or enum adopts with `@AppIntent(schema:)`, `@AppEntity(schema:)` or `@AppEnum(schema:)`, keyed by kind, domain and member of `AppSchema`. The older `AssistantSchemas` family spells each schema the same way. Its macros, the only ones Xcode 26.6 has, leave the schema's name out of the compiler capture, so the extractor reads it from the Swift source at the declaration's line, as Xcode does ([AssistantSchemasProbe](AssistantSchemasProbe.swift)). Xcode takes each schema's name, version, Spotlight keys, parameter defaults and update target from the build Mac's private AppIntentSchemas catalog. [SchemasProbe](SchemasProbe.swift) adopts every schema with members [generated](schema_probe.py) from that catalog, and the [extractor's table](../../src/cli/appintents/metadata/schemas.rs) is [generated](schema_catalog.py) from it as well.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `schema.entity.audio.album` | Match | [SAlbumEntity](SchemasProbe.swift#L50) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.algorithmicRadioStation` | Match | [SAlgorithmicRadioStationEntity](SchemasProbe.swift#L161) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.ambientSound` | Match | [SAmbientSoundEntity](SchemasProbe.swift#L275) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.artist` | Match | [SArtistEntity](SchemasProbe.swift#L36) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.audiobook` | Match | [SMediaBookEntity](SchemasProbe.swift#L254) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.classicalMusicRecording` | Match | [SClassicalMusicRecordingEntity](SchemasProbe.swift#L127) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.liveRadioStation` | Match | [SLiveRadioStationEntity](SchemasProbe.swift#L146) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.newsBrief` | Match | [SNewsBriefEntity](SchemasProbe.swift#L303) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.newsProvider` | Match | [SNewsProviderEntity](SchemasProbe.swift#L289) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.playlist` | Match | [SPlaylistEntity](SchemasProbe.swift#L96) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.podcastCollection` | Match | [SPodcastCollectionEntity](SchemasProbe.swift#L240) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.podcastEpisode` | Match | [SPodcastEpisodeEntity](SchemasProbe.swift#L222) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.podcastShow` | Match | [SPodcastShowEntity](SchemasProbe.swift#L207) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.radioShow` | Match | [SRadioShowEntity](SchemasProbe.swift#L176) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.radioShowEpisode` | Match | [SRadioShowEpisodeEntity](SchemasProbe.swift#L190) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.song` | Match | [SSongEntity](SchemasProbe.swift#L67) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.songCollection` | Match | [SSongCollectionEntity](SchemasProbe.swift#L113) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.audio.warmupAudioQueueResult` | Match | [SWarmupAudioQueueResult](SchemasProbe.swift#L392) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.books.audiobook` | Match | [SAudiobookEntity](SchemasProbe.swift#L444) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.books.book` | Match | [SBookEntity](SchemasProbe.swift#L463) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.books.settings` | Match | [SBookSettingsEntity](SchemasProbe.swift#L581) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.browser.bookmark` | Match | [SBookmarkEntity](SchemasProbe.swift#L644) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.browser.readingListItem` | Match | [SReadingListItemEntity](SchemasProbe.swift#L780) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.browser.tab` | Match | [STabEntity](SchemasProbe.swift#L659) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.browser.tabGroup` | Match | [STabGroupEntity](SchemasProbe.swift#L809) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.browser.window` | Match | [SWindowEntity](SchemasProbe.swift#L712) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.calendar.attendee` | Match | [SAttendeeEntity](SchemasProbe.swift#L837) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.calendar.calendar` | Match | [SCalendarEntity](SchemasProbe.swift#L854) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.calendar.event` | Match | [SEventEntity](SchemasProbe.swift#L891) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.clock.alarm` | Match | [SAlarmEntity](SchemasProbe.swift#L1028) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.clock.stopwatch` | Match | [SStopwatchEntity](SchemasProbe.swift#L1119) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.clock.timer` | Match | [STimerEntity](SchemasProbe.swift#L1054) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.files.file` | Match | [SFileEntity](SchemasProbe.swift#L1207) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.journal.entry` | Match | [SJournalEntity](SchemasProbe.swift#L1267) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.mail.account` | Match | [SMailAccountEntity](SchemasProbe.swift#L1322) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.mail.draft` | Match | [SMailDraftEntity](SchemasProbe.swift#L1394) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.mail.mailbox` | Match | [SMailboxEntity](SchemasProbe.swift#L1344) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.mail.message` | Match | [SMailMessageEntity](SchemasProbe.swift#L1359) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.mail.thread` | Match | [SMailThreadEntity](SchemasProbe.swift#L1499) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.currentLocation` | Match | [SMapsCurrentLocationEntity](SchemasProbe.swift#L1547) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.navigationSession` | Match | [SMapsNavigationSessionEntity](SchemasProbe.swift#L1684) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.operatingHours` | Match | [SMapsOperatingHoursEntity](SchemasProbe.swift#L1596) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.operatingTimeRange` | Match | [SMapsOperatingTimeRangeEntity](SchemasProbe.swift#L1581) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.place` | Match | [SMapsPlaceEntity](SchemasProbe.swift#L1647) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.maps.rating` | Match | [SMapsRating](SchemasProbe.swift#L1630) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.messages.conversation` | Match | [SConversationEntity](SchemasProbe.swift#L1768) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.messages.customAttachment` | Match | [SCustomAttachment](SchemasProbe.swift#L1788) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.messages.message` | Match | [SMessageEntity](SchemasProbe.swift#L1862) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.messages.messagePerson` | Match | [SMessagePerson](SchemasProbe.swift#L1747) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.notes.account` | Match | [SAccountEntity](SchemasProbe.swift#L1929) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.notes.folder` | Match | [SFolderEntity](SchemasProbe.swift#L1943) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.notes.note` | Match | [SNoteEntity](SchemasProbe.swift#L1959) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.phone.phonePerson` | Match | [SPhonePerson](SchemasProbe.swift#L2016) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.photos.album` | Match | [SPhotoAlbumEntity](SchemasProbe.swift#L2092) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.photos.asset` | Match | [SPhotoEntity](SchemasProbe.swift#L2060) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.photos.recognizedPerson` | Match | [SPhotoPersonEntity](SchemasProbe.swift#L2210) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.presentation.document` | Match | [SPresentationEntity](SchemasProbe.swift#L2345) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.presentation.slide` | Match | [SPresentationSlideEntity](SchemasProbe.swift#L2359) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.presentation.template` | Match | [SPresentationTemplateEntity](SchemasProbe.swift#L2423) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reader.document` | Match | [SReaderDocumentEntity](SchemasProbe.swift#L2532) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reader.page` | Match | [SReaderPageEntity](SchemasProbe.swift#L2504) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reminders.group` | Match | [SGroupEntity](SchemasProbe.swift#L2736) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reminders.list` | Match | [SListEntity](SchemasProbe.swift#L2619) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reminders.locationTrigger` | Match | [SLocationTriggerEntity](SchemasProbe.swift#L2649) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reminders.reminder` | Match | [SReminderEntity](SchemasProbe.swift#L2679) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.reminders.section` | Match | [SSectionEntity](SchemasProbe.swift#L2664) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.spreadsheet.document` | Match | [SSpreadsheetEntity](SchemasProbe.swift#L2768) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.spreadsheet.sheet` | Match | [SSheetEntity](SchemasProbe.swift#L2782) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.spreadsheet.template` | Match | [SSpreadsheetTemplateEntity](SchemasProbe.swift#L2846) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.whiteboard.board` | Match | [SCanvasEntity](SchemasProbe.swift#L2960) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.whiteboard.item` | Match | [SCanvasItemEntity](SchemasProbe.swift#L3015) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.wordProcessor.document` | Match | [SWordProcessorDocumentEntity](SchemasProbe.swift#L3065) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.wordProcessor.page` | Match | [SWordProcessorPageEntity](SchemasProbe.swift#L3081) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.entity.wordProcessor.template` | Match | [SWordProcessorDocumentTemplateEntity](SchemasProbe.swift#L3136) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.activity` | Match | [SAudioActivity](SchemasProbe.swift#L29) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.affinityState` | Match | [SAffinityState](SchemasProbe.swift#L358) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.appViewIdentifier` | Match | [SAudioAppViewIdentifier](SchemasProbe.swift#L365) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.invocationSource` | Match | [SInvocationSource](SchemasProbe.swift#L378) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.playbackAttributes` | Match | [SPlaybackAttributes](SchemasProbe.swift#L385) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.audio.queueInsertionLocation` | Match | [SQueueInsertionLocation](SchemasProbe.swift#L405) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.contentType` | Match | [SBookContentType](SchemasProbe.swift#L482) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.font` | Match | [SBookFont](SchemasProbe.swift#L489) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.fontSize` | Match | [SBookFontSize](SchemasProbe.swift#L496) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.navigationDirection` | Match | [SBookNavigationDirection](SchemasProbe.swift#L503) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.pageNavigationSetting` | Match | [SBookPageNavigationSetting](SchemasProbe.swift#L525) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.relativeCharacterSpacingChange` | Match | [SBookRelativeCharacterSpacingChange](SchemasProbe.swift#L539) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.relativeFontChange` | Match | [SBookRelativeFontChange](SchemasProbe.swift#L546) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.relativeLineSpacingChange` | Match | [SBookRelativeLineSpacingChange](SchemasProbe.swift#L553) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.relativeWordSpacingChange` | Match | [SBookRelativeWordSpacingChange](SchemasProbe.swift#L560) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.books.theme` | Match | [SBookTheme](SchemasProbe.swift#L574) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.browser.clearHistoryTimeFrame` | Match | [SClearHistoryTimeFrameEnum](SchemasProbe.swift#L691) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.calendar.attendeeStatus` | Match | [SParticipantStatus](SchemasProbe.swift#L823) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.calendar.attendeeType` | Match | [SAttendeeType](SchemasProbe.swift#L830) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.calendar.eventSpan` | Match | [SEventSpan](SchemasProbe.swift#L933) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.calendar.eventStatus` | Match | [SEventEntityStatus](SchemasProbe.swift#L876) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.camera.captureDevice` | Match | [SCaptureDevice](SchemasProbe.swift#L965) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.camera.captureDuration` | Match | [SCaptureDuration](SchemasProbe.swift#L972) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.camera.captureMode` | Match | [SCaptureMode](SchemasProbe.swift#L979) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.clock.alarmTriggerState` | Match | [SAlarmTriggerState](SchemasProbe.swift#L1021) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.clock.stopwatchState` | Match | [SStopwatchState](SchemasProbe.swift#L1112) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.clock.timerState` | Match | [STimerState](SchemasProbe.swift#L1047) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.mail.category` | Match | [SMailCategory](SchemasProbe.swift#L1337) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.amenity` | Match | [SMapsAmenityTypeEnum](SchemasProbe.swift#L1540) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.incident` | Match | [SMapsIncidentEnum](SchemasProbe.swift#L1560) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.navigationPreferences` | Match | [SMapsNavigationPreferencesEnum](SchemasProbe.swift#L1567) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.operatingStatus` | Match | [SMapsOperatingStatusEnum](SchemasProbe.swift#L1574) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.priceRange` | Match | [SMapsPriceRangeEnum](SchemasProbe.swift#L1616) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.ratingDescriptor` | Match | [SMapsRatingDescriptor](SchemasProbe.swift#L1623) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.maps.transportType` | Match | [SMapsTransportTypeEnum](SchemasProbe.swift#L1677) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.messages.conversationAttribute` | Match | [SConversationAttribute](SchemasProbe.swift#L1761) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.messages.customReaction` | Match | [SCustomReaction](SchemasProbe.swift#L1803) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.messages.messageAttribute` | Match | [SMessageAttribute](SchemasProbe.swift#L1840) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.messages.messageEffect` | Match | [SMessageEffect](SchemasProbe.swift#L1847) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.messages.messageType` | Match | [SMessageType](SchemasProbe.swift#L1833) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.phone.audioVisualMode` | Match | [SCallAVMode](SchemasProbe.swift#L2009) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.photos.albumType` | Match | [SPhotoAlbumType](SchemasProbe.swift#L2085) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.photos.assetType` | Match | [SPhotoAssetType](SchemasProbe.swift#L2046) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.photos.filterType` | Match | [SPhotoFilterEffectType](SchemasProbe.swift#L2053) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.photos.rotationDirection` | Match | [SPhotoRotationDirection](SchemasProbe.swift#L2233) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.reader.documentKind` | Match | [SReaderDocumentKind](SchemasProbe.swift#L2525) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.reminders.listType` | Match | [SListType](SchemasProbe.swift#L2612) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.reminders.locationTriggerEvent` | Match | [SLocationTriggerEvent](SchemasProbe.swift#L2642) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.whiteboard.color` | Match | [SCanvasColor](SchemasProbe.swift#L2976) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.enum.whiteboard.itemType` | Match | [SCanvasItemType](SchemasProbe.swift#L2990) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.assistant.activate` | Match | [SActivateAssistantIntent](SchemasProbe.swift#L22) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.addToLibrary` | Match | [SAddAudioToLibraryIntent](SchemasProbe.swift#L343) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.addToPlaylist` | Match | [SAddAudioToPlaylistIntent](SchemasProbe.swift#L350) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.createStation` | Match | [SCreateStationIntent](SchemasProbe.swift#L372) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.playAudio` | Match | [SPlayAudioIntent](SchemasProbe.swift#L412) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.recognizeAudio` | Match | [SRecognizeAudioIntent](SchemasProbe.swift#L422) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.updateAudioAffinity` | Match | [SUpdateAudioAffinityIntent](SchemasProbe.swift#L428) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.audio.warmupAudioQueue` | Match | [SWarmupAudioQueueIntent](SchemasProbe.swift#L436) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.navigatePage` | Match | [SNavigateBookPageIntent](SchemasProbe.swift#L510) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.openBook` | Match | [SOpenBookIntent](SchemasProbe.swift#L518) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.playAudiobook` | Match | [SPlayAudiobookIntent](SchemasProbe.swift#L532) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.search` | Match | [SSearchLibraryIntent](SchemasProbe.swift#L567) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.updateCharacterSpacing` | Match | [SUpdateCharacterSpacingIntent](SchemasProbe.swift#L600) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.updateFontSize` | Match | [SUpdateBookFontSizeIntent](SchemasProbe.swift#L608) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.updateLineSpacing` | Match | [SUpdateBookLineSpacingIntent](SchemasProbe.swift#L616) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.updateSettings` | Match | [SUpdateBookSettingsIntent](SchemasProbe.swift#L624) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.books.updateWordSpacing` | Match | [SUpdateWordSpacingIntent](SchemasProbe.swift#L636) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.bookmarkTab` | Match | [SBookmarkTabIntent](SchemasProbe.swift#L675) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.bookmarkURL` | Match | [SBookmarkURLIntent](SchemasProbe.swift#L683) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.clearHistory` | Match | [SClearHistoryIntent](SchemasProbe.swift#L698) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.closeTabs` | Match | [SCloseTabsIntent](SchemasProbe.swift#L705) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.closeWindows` | Match | [SCloseWindowsIntent](SchemasProbe.swift#L727) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.createTab` | Match | [SCreateTabIntent](SchemasProbe.swift#L734) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.createWindow` | Match | [SCreateWindowIntent](SchemasProbe.swift#L742) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.deleteBookmarks` | Match | [SDeleteBookmarksIntent](SchemasProbe.swift#L749) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.findOnPage` | Match | [SFindOnPageIntent](SchemasProbe.swift#L756) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.openBookmark` | Match | [SOpenBookmarkIntent](SchemasProbe.swift#L764) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.openURLInTab` | Match | [SLoadURLInTabIntent](SchemasProbe.swift#L772) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.search` | Match | [SSearchWebIntent](SchemasProbe.swift#L795) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.browser.switchTab` | Match | [SSwitchToTabIntent](SchemasProbe.swift#L802) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.calendar.createEvent` | Match | [SCreateEventIntent](SchemasProbe.swift#L918) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.calendar.deleteEvent` | Match | [SDeleteEventIntent](SchemasProbe.swift#L940) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.calendar.updateEvent` | Match | [SUpdateEventIntent](SchemasProbe.swift#L948) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.camera.openInCaptureMode` | Match | [SNavigateToCaptureModeIntent](SchemasProbe.swift#L986) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.camera.setDevice` | Match | [SSetActiveDeviceIntent](SchemasProbe.swift#L993) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.camera.startCapture` | Match | [SStartCameraCaptureIntent](SchemasProbe.swift#L1000) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.camera.stopCapture` | Match | [SStopCaptureIntent](SchemasProbe.swift#L1009) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.camera.switchDevice` | Match | [SFlipCameraIntent](SchemasProbe.swift#L1015) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.cancelTimer` | Match | [SCancelTimerIntent](SchemasProbe.swift#L1072) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.createAlarm` | Match | [SCreateAlarmIntent](SchemasProbe.swift#L1079) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.createTimer` | Match | [SCreateTimerIntent](SchemasProbe.swift#L1089) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.deleteAlarm` | Match | [SDeleteAlarmIntent](SchemasProbe.swift#L1098) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.dismissAlarm` | Match | [SDismissAlarmIntent](SchemasProbe.swift#L1105) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.lapStopwatch` | Match | [SLapStopwatchIntent](SchemasProbe.swift#L1136) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.pauseTimer` | Match | [SPauseTimerIntent](SchemasProbe.swift#L1143) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.resetStopwatch` | Match | [SResetStopwatchIntent](SchemasProbe.swift#L1150) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.resumeTimer` | Match | [SResumeTimerIntent](SchemasProbe.swift#L1157) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.snoozeAlarm` | Match | [SSnoozeAlarmIntent](SchemasProbe.swift#L1164) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.startStopwatch` | Match | [SStartStopwatchIntent](SchemasProbe.swift#L1172) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.stopStopwatch` | Match | [SStopStopwatchIntent](SchemasProbe.swift#L1178) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.updateAlarm` | Match | [SUpdateAlarmIntent](SchemasProbe.swift#L1185) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.clock.updateTimer` | Match | [SUpdateTimerIntent](SchemasProbe.swift#L1197) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.files.createFolder` | Match | [SCreateFolderIntent](SchemasProbe.swift#L1223) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.files.deleteFiles` | Match | [SDeleteFilesIntent](SchemasProbe.swift#L1231) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.files.moveFiles` | Match | [SMoveFilesIntent](SchemasProbe.swift#L1238) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.files.openFile` | Match | [SOpenFileIntent](SchemasProbe.swift#L1246) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.files.renameFile` | Match | [SRenameFileIntent](SchemasProbe.swift#L1253) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.journal.createAudioEntry` | Match | [SCreateJournalAudioEntryIntent](SchemasProbe.swift#L1261) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.journal.createEntry` | Match | [SCreateJournalEntryIntent](SchemasProbe.swift#L1285) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.journal.deleteEntry` | Match | [SDeleteJournalEntryIntent](SchemasProbe.swift#L1296) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.journal.search` | Match | [SSearchJournalEntriesIntent](SchemasProbe.swift#L1303) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.journal.updateEntry` | Match | [SUpdateJournalEntryIntent](SchemasProbe.swift#L1310) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.archiveMail` | Match | [SArchiveMailIntent](SchemasProbe.swift#L1387) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.createDraft` | Match | [SCreateDraftIntent](SchemasProbe.swift#L1414) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.deleteDraft` | Match | [SDeleteDraftIntent](SchemasProbe.swift#L1427) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.deleteMail` | Match | [SDeleteMailIntent](SchemasProbe.swift#L1434) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.forwardMail` | Match | [SForwardMailIntent](SchemasProbe.swift#L1441) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.openDraft` | Match | [SMailOpenDraft](SchemasProbe.swift#L1455) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.openMessage` | Match | [SMailOpenMessage](SchemasProbe.swift#L1462) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.replyMail` | Match | [SReplyMailIntent](SchemasProbe.swift#L1469) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.saveDraft` | Match | [SSaveDraftIntent](SchemasProbe.swift#L1484) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.sendDraft` | Match | [SSendDraftIntent](SchemasProbe.swift#L1491) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.updateDraft` | Match | [SUpdateDraftIntent](SchemasProbe.swift#L1515) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.mail.updateMail` | Match | [SUpdateMailIntent](SchemasProbe.swift#L1529) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.reportIncident` | Match | [SReportIncidentIntent](SchemasProbe.swift#L1701) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.shareETA` | Match | [SMapsShareETAIntent](SchemasProbe.swift#L1708) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.startNavigation` | Match | [SMapsStartNavigationIntent](SchemasProbe.swift#L1715) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.stopNavigation` | Match | [SStopNavigationIntent](SchemasProbe.swift#L1725) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.stopShareETA` | Match | [SMapsStopShareETAIntent](SchemasProbe.swift#L1732) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.maps.updateNavigationWaypoints` | Match | [SMapsUpdateNavigationWaypointsIntent](SchemasProbe.swift#L1739) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.messages.draftMessage` | Match | [SDraftMessageIntent](SchemasProbe.swift#L1819) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.messages.editSentMessage` | Match | [SEditSentMessageIntent](SchemasProbe.swift#L1892) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.messages.sendMessage` | Match | [SSendMessageIntent](SchemasProbe.swift#L1900) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.messages.setMessageReadStatus` | Match | [SSetMessageReadStatusIntent](SchemasProbe.swift#L1914) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.messages.unsendMessage` | Match | [SUnsendMessageIntent](SchemasProbe.swift#L1922) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.notes.appendText` | Match | [SNoteAppendTextIntent](SchemasProbe.swift#L1979) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.notes.createNote` | Match | [SCreateNoteIntent](SchemasProbe.swift#L1987) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.notes.updateNote` | Match | [SUpdateNoteIntent](SchemasProbe.swift#L1998) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.phone.startCall` | Match | [SStartCallIntent](SchemasProbe.swift#L2038) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.addAssetsToAlbum` | Match | [SAddMediaAssetsToAlbumIntent](SchemasProbe.swift#L2108) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.cleanupPhoto` | Match | [SCleanupMediaIntent](SchemasProbe.swift#L2116) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.copyEdits` | Match | [SCopyMediaEditsIntent](SchemasProbe.swift#L2123) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.createAlbum` | Match | [SCreateMediaAlbumIntent](SchemasProbe.swift#L2130) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.createAssets` | Match | [SCreateMediaAssetsIntent](SchemasProbe.swift#L2137) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.crop` | Match | [SCropMediaIntent](SchemasProbe.swift#L2144) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.deleteAlbum` | Match | [SDeleteMediaAlbumIntent](SchemasProbe.swift#L2151) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.deleteAssets` | Match | [SDeleteMediaAssetsIntent](SchemasProbe.swift#L2158) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.duplicateAssets` | Match | [SDuplicateMediaAssetsIntent](SchemasProbe.swift#L2165) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.editAsset` | Match | [SEditAsset](SchemasProbe.swift#L2172) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.openAlbum` | Match | [SOpenMediaAlbumIntent](SchemasProbe.swift#L2179) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.openAsset` | Match | [SOpenMediaAssetIntent](SchemasProbe.swift#L2186) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.pasteEdits` | Match | [SPasteMediaEditsIntent](SchemasProbe.swift#L2193) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.postToSharedAlbum` | Match | [SPostToSharedAlbumIntent](SchemasProbe.swift#L2200) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.removeAssetsFromAlbum` | Match | [SRemoveMediaAssetsFromAlbumIntent](SchemasProbe.swift#L2225) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.search` | Match | [SSearchMediaIntent](SchemasProbe.swift#L2240) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setDepth` | Match | [SSetMediaApertureIntent](SchemasProbe.swift#L2247) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setExposure` | Match | [SSetMediaExposureIntent](SchemasProbe.swift#L2255) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setFilter` | Match | [SApplyMediaFilterIntent](SchemasProbe.swift#L2263) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setRotation` | Match | [SRotateMediaIntent](SchemasProbe.swift#L2271) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setSaturation` | Match | [SSetMediaSaturationIntent](SchemasProbe.swift#L2279) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.setWarmth` | Match | [SSetMediaWarmthIntent](SchemasProbe.swift#L2287) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.straighten` | Match | [SStraightenMediaIntent](SchemasProbe.swift#L2295) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.toggleDepth` | Match | [SSetMediaDepthIntent](SchemasProbe.swift#L2302) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.toggleSuggestedEdits` | Match | [SEnhanceMediaIntent](SchemasProbe.swift#L2310) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.updateAlbum` | Match | [SUpdateMediaAlbumIntent](SchemasProbe.swift#L2318) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.updateAsset` | Match | [SUpdateMediaAssetIntent](SchemasProbe.swift#L2326) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.photos.updateRecognizedPerson` | Match | [SUpdateMediaPersonIntent](SchemasProbe.swift#L2336) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addAudioToSlide` | Match | [SAddAudioToPresentationSlideIntent](SchemasProbe.swift#L2375) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addCommentToSlide` | Match | [SAddCommentToPresentationSlideIntent](SchemasProbe.swift#L2383) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addImageToSlide` | Match | [SAddImageToPresentationSlideIntent](SchemasProbe.swift#L2391) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addTextBoxToSlide` | Match | [SAddTextBoxToPresentationSlideIntent](SchemasProbe.swift#L2399) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addVideoToSlide` | Match | [SAddVideoToPresentationSlideIntent](SchemasProbe.swift#L2407) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.addWebVideoToSlide` | Match | [SAddWebVideoToPresentationSlideIntent](SchemasProbe.swift#L2415) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.create` | Match | [SCreatePresentationIntent](SchemasProbe.swift#L2437) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.createSlide` | Match | [SCreatePresentationSlideIntent](SchemasProbe.swift#L2444) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.deleteSlide` | Match | [SDeletePresentationSlideIntent](SchemasProbe.swift#L2452) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.open` | Match | [SOpenPresentationIntent](SchemasProbe.swift#L2459) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.openSlide` | Match | [SOpenPresentationSlideIntent](SchemasProbe.swift#L2466) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.setSlideTitle` | Match | [SUpdatePresentationSlideIntent](SchemasProbe.swift#L2473) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.startPlayback` | Match | [SStartPlaybackPresentationIntent](SchemasProbe.swift#L2481) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.stopPlayback` | Match | [SStopPlaybackPresentationIntent](SchemasProbe.swift#L2489) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.presentation.update` | Match | [SUpdatePresentationIntent](SchemasProbe.swift#L2496) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.deletePages` | Match | [SReaderDeletePagesIntent](SchemasProbe.swift#L2518) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.enhanceDocuments` | Match | [SReaderEnhanceDocumentsIntent](SchemasProbe.swift#L2549) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.insertPages` | Match | [SReaderInsertPagesIntent](SchemasProbe.swift#L2556) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.openDocument` | Match | [SReaderOpenDocumentsIntent](SchemasProbe.swift#L2565) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.openPage` | Match | [SReaderOpenPageIntent](SchemasProbe.swift#L2572) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.resizeDocuments` | Match | [SReaderResizeDocumentsIntent](SchemasProbe.swift#L2579) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.rotateDocuments` | Match | [SReaderRotateDocumentsIntent](SchemasProbe.swift#L2588) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.rotatePages` | Match | [SReaderRotatePagesIntent](SchemasProbe.swift#L2596) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reader.searchDocuments` | Match | [SSearchReaderDocumentsIntent](SchemasProbe.swift#L2604) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reminders.createList` | Match | [SCreateListIntent](SchemasProbe.swift#L2634) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reminders.createReminder` | Match | [SCreateReminderIntent](SchemasProbe.swift#L2704) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reminders.createSection` | Match | [SCreateSectionIntent](SchemasProbe.swift#L2721) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reminders.deleteReminders` | Match | [SDeleteRemindersIntent](SchemasProbe.swift#L2729) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.reminders.updateReminder` | Match | [SUpdateReminderIntent](SchemasProbe.swift#L2751) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addAudioToSheet` | Match | [SAddAudioToSheetIntent](SchemasProbe.swift#L2798) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addCommentToSheet` | Match | [SAddCommentToSheetIntent](SchemasProbe.swift#L2806) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addImageToSheet` | Match | [SAddImageToSheetIntent](SchemasProbe.swift#L2814) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addTextBoxToSheet` | Match | [SAddTextboxToSheetIntent](SchemasProbe.swift#L2822) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addVideoToSheet` | Match | [SAddVideoToSheetIntent](SchemasProbe.swift#L2830) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.addWebVideoToSheet` | Match | [SAddWebVideoToSheetIntent](SchemasProbe.swift#L2838) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.create` | Match | [SCreateSpreadsheetIntent](SchemasProbe.swift#L2860) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.createSheet` | Match | [SCreateSheetIntent](SchemasProbe.swift#L2867) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.delete` | Match | [SDeleteSpreadsheetIntent](SchemasProbe.swift#L2874) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.deleteSheet` | Match | [SDeleteSheetIntent](SchemasProbe.swift#L2881) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.open` | Match | [SOpenSpreadsheetIntent](SchemasProbe.swift#L2888) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.openSheet` | Match | [SOpenSheetIntent](SchemasProbe.swift#L2895) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.update` | Match | [SUpdateSpreadsheetIntent](SchemasProbe.swift#L2902) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.spreadsheet.updateSheet` | Match | [SUpdateSheetIntent](SchemasProbe.swift#L2910) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.system.open` | Match | [SOpenIntent](SchemasProbe.swift#L2932) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.system.search` | Match | [SShowInAppSearchResultsIntent](SchemasProbe.swift#L2939) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.system.searchInApp` | Match | [SSystemSearchInAppIntent](SchemasProbe.swift#L2946) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.visualIntelligence.semanticContentSearch` | Match | [SShowVisualSearchResultsInAppIntent](SchemasProbe.swift#L2953) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.createBoard` | Match | [SCreateCanvasBoardIntent](SchemasProbe.swift#L2983) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.createItem` | Match | [SCreateCanvasItemIntent](SchemasProbe.swift#L2997) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.deleteBoard` | Match | [SDeleteCanvasBoardIntent](SchemasProbe.swift#L3008) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.deleteItem` | Match | [SDeleteCanvasItemIntent](SchemasProbe.swift#L3034) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.openBoard` | Match | [SOpenCanvasBoardIntent](SchemasProbe.swift#L3041) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.updateBoard` | Match | [SUpdateCanvasBoardIntent](SchemasProbe.swift#L3048) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.whiteboard.updateItem` | Match | [SUpdateCanvasItemIntent](SchemasProbe.swift#L3056) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.addAudioToPage` | Match | [SAddAudioToWordProcessorPageIntent](SchemasProbe.swift#L3096) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.addImageToPage` | Match | [SAddImageToWordProcessorPageIntent](SchemasProbe.swift#L3104) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.addTextBoxToPage` | Match | [SAddTextBoxToWordProcessorPageIntent](SchemasProbe.swift#L3112) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.addVideoToPage` | Match | [SAddVideoToWordProcessorPageIntent](SchemasProbe.swift#L3120) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.addWebVideoToPage` | Match | [SAddWebVideoToWordProcessorPageIntent](SchemasProbe.swift#L3128) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.create` | Match | [SCreateWordProcessorDocumentIntent](SchemasProbe.swift#L3150) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.createPage` | Match | [SCreateWordProcessorPageIntent](SchemasProbe.swift#L3157) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.open` | Match | [SOpenWordProcessorDocumentIntent](SchemasProbe.swift#L3165) · [Xcode registration](SchemasProbe.actionsdata) |
| `schema.intent.wordProcessor.openPage` | Match | [SOpenWordProcessorPageIntent](SchemasProbe.swift#L3172) · [Xcode registration](SchemasProbe.actionsdata) |

## Macros

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `macro.AppEntity(schema:)` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `macro.AppEnum(schema:)` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `macro.AppIntent(schema:)` | Match | [SchemasProbe](SchemasProbe.swift) · [Xcode registration](SchemasProbe.actionsdata) · [schema table](../../src/cli/appintents/metadata/schemas.rs) |
| `macro.AssistantEntity(schema:)` | Match | [SAudiobookEntity](AssistantSchemasProbe.swift#L32) · [Xcode registration](AssistantSchemasProbe.actionsdata) |
| `macro.AssistantEnum(schema:)` | Match | [SBookContentType](AssistantSchemasProbe.swift#L70) · [Xcode registration](AssistantSchemasProbe.actionsdata) |
| `macro.AssistantIntent(schema:)` | Match | [SActivateAssistantIntent](AssistantSchemasProbe.swift#L17) · [Xcode registration](AssistantSchemasProbe.actionsdata) |
| `macro.ComputedProperty()` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.ComputedProperty(customIndexingKey:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.ComputedProperty(indexingKey:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.ComputedProperty(title:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.ComputedProperty(title:customIndexingKey:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.ComputedProperty(title:indexingKey:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.DeferredProperty()` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.DeferredProperty(indexingKey:)` | Match | [DeferredIndexedEntity](EntityProtocolsProbe.swift#L225) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.DeferredProperty(title:)` | Match | [PropertyMacrosEntity](EntityProtocolsProbe.swift#L145) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.DeferredProperty(title:indexingKey:)` | Match | [DeferredIndexedEntity](EntityProtocolsProbe.swift#L225) · [Xcode registration](EntityProtocolsProbe.actionsdata) |
| `macro.UnionValue()` | Match | [SampleUnion](Types.swift#L65) · [Xcode registration](Types.actionsdata) · [case titles](../../src/cli/appintents/metadata/case_title.rs#L390) · [declared case titles](DefaultsProbe.swift#L28) · [derived case titles](DefaultsProbe.swift#L65) · [Xcode 26 diagnostic](../../src/cli/appintents/metadata/representations.rs#L417) |

## File entity content type forms

Each row is a `UTType` initializer a file entity's `supportedContentTypes` can call instead of listing a constant. Xcode registers the initializer's first string, even a filename extension or MIME type, and registers a string that names a known constant as that constant.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `contentType.init(_:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(exportedAs:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(filenameExtension:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(from:)` | Diagnostic | [extractor diagnostic](../../src/cli/appintents/metadata/representations.rs#L266) · [test](../../src/cli/appintents/metadata.rs#L1421) |
| `contentType.init(identifier:allowUndeclared:)` | Match | [LatestContentTypes](ContentTypesProbe.swift#L84) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(importedAs:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(mimeType:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |
| `contentType.init(tag:tagClass:conformingTo:)` | Match | [ContentTypeForms](ContentTypesProbe.swift#L41) · [Xcode registration](ContentTypesProbe.actionsdata) |

## Computed values

A declaration the checklist matches can still compute a value the compiler capture does not hold as a constant. Xcode fails the build on a computed deprecation message, and the extractor stops on it. Xcode registers a migrated intent under its type name when its class name is computed, and so does the extractor.

| Declaration | Classification | Evidence |
| --- | --- | --- |
| `form.computedDeprecationMessage` | Match | [Xcode rejection](ComputedDeprecationRejected.swift#L9) · [extractor diagnostic](../../src/cli/appintents/metadata.rs#L701) |
| `form.computedIntentClassName` | Match | [ComputedClassNameProbe](IntentProtocolsProbe.swift#L39) · [Xcode registration](IntentProtocolsProbe.actionsdata) |
