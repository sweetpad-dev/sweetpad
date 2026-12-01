import AppIntents
import UniformTypeIdentifiers

struct WhenProbe: AppIntent {
    static let title: LocalizedStringResource = "Conditional"
    @Parameter(title: "Flag") var flag: Bool
    static var parameterSummary: some ParameterSummary {
        When(\.$flag, .equalTo, true) { Summary("On") } otherwise: { Summary("Off") }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct SwitchProbe: AppIntent {
    static let title: LocalizedStringResource = "Alternatives"
    @Parameter(title: "Number") var number: Int
    static var parameterSummary: some ParameterSummary {
        Switch(\.$number) {
            Case(1) { Summary("One") }
            DefaultCase { Summary("Other") }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct TableProbe: AppIntent {
    static let title: LocalizedStringResource = "Localization table"
    static var parameterSummary: some ParameterSummary { Summary("From table", table: "Probe") }
    func perform() async throws -> some IntentResult { .result() }
}

struct RangeProbe: AppIntent {
    static let title: LocalizedStringResource = "Range"
    @Parameter(title: "Count", inclusiveRange: (1, 5)) var count: Int
    func perform() async throws -> some IntentResult { .result() }
}

struct Choices: DynamicOptionsProvider {
    func results() async throws -> [String] { ["First", "Second"] }
}

struct OptionsProviderProbe: AppIntent {
    static let title: LocalizedStringResource = "Choices"
    @Parameter(title: "Choice", optionsProvider: Choices()) var choice: String
    func perform() async throws -> some IntentResult { .result() }
}

struct ComputedClassNameProbe: CustomIntentMigratedAppIntent {
    static let title: LocalizedStringResource = "Computed class name"
    static var intentClassName: String { ["Computed", "ClassName"].joined() }
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ComputedPropertyProbe: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Computed"
    static let defaultQuery = ComputedPropertyQuery()
    var id: String
    @ComputedProperty(title: "Length") var length: Int { id.count }
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Computed") }
}

@available(iOS 26.0, *)
struct ComputedPropertyQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [ComputedPropertyProbe] { [] }
}

@available(iOS 26.0, *)
struct DeferredPropertyProbe: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Deferred"
    static let defaultQuery = DeferredPropertyQuery()
    var id: String
    @DeferredProperty(title: "Summary") var summary: String { get async throws { id } }
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Deferred") }
}

@available(iOS 26.0, *)
struct DeferredPropertyQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [DeferredPropertyProbe] { [] }
}

struct ImportedTypeProbe: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Imported"
    static let defaultQuery = ImportedTypeQuery()
    static let supportedContentTypes: [UTType] = [UTType(importedAs: "com.example.document")]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Imported") }
}

struct ImportedTypeQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [ImportedTypeProbe] { [] }
}

struct ExportedParentProbe: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Exported parent"
    static let defaultQuery = ExportedParentQuery()
    static let supportedContentTypes: [UTType] = [
        UTType(exportedAs: "dev.sweetpad.child-document", conformingTo: .data),
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Exported parent") }
}

struct ExportedParentQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [ExportedParentProbe] { [] }
}
