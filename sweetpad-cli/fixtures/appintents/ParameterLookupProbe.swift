import AppIntents
import Foundation

struct OptionItem: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Option item"
    static let defaultQuery = OptionItemQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct OptionItemQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [OptionItem] { [] }
}

struct OtherItemQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [OptionItem] { [] }
    func suggestedEntities() async throws -> [OptionItem] { [] }
}

struct ItemOptions: DynamicOptionsProvider {
    func results() async throws -> [OptionItem] { [] }
}

enum OptionChoice: String, AppEnum {
    case first, second, third
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Choice"
    static let caseDisplayRepresentations: [OptionChoice: DisplayRepresentation] = [.first: "First", .second: "Second", .third: "Third"]
}

struct ChoiceOptions: DynamicOptionsProvider {
    func results() async throws -> [OptionChoice] { [.first] }
}

struct CountOptions: DynamicOptionsProvider {
    func results() async throws -> [Int] { [1, 2] }
}

struct NameOptions: DynamicOptionsProvider {
    func results() async throws -> [String] { ["a"] }
}

struct DayOptions: DynamicOptionsProvider {
    func results() async throws -> [Date] { [] }
}


struct EntityOptionsIntent: AppIntent {
    static let title: LocalizedStringResource = "Entity options"
    @Parameter(title: "Disambiguate", requestDisambiguationDialog: "Which one?") var item: OptionItem
    @Parameter(title: "Query", query: OtherItemQuery()) var queried: OptionItem
    @Parameter(title: "Provider", optionsProvider: ItemOptions()) var provided: OptionItem
    @Parameter(title: "Size", size: 3) var sized: [OptionItem]
    @Parameter(title: "Range size", size: IntentCollectionSize(min: 1, max: 4)) var ranged: [OptionItem]
    @Parameter(title: "Family size", size: [.systemSmall: 2, .systemLarge: 5]) var family: [OptionItem]
    @Parameter(title: "Query list", size: 2, query: OtherItemQuery()) var queriedList: [OptionItem]
    @Parameter(title: "Optional query", query: OtherItemQuery()) var optionalQueried: OptionItem?
    func perform() async throws -> some IntentResult { .result() }
}

struct EnumOptionsIntent: AppIntent {
    static let title: LocalizedStringResource = "Enum options"
    @Parameter(title: "Supported", supportedValues: [.first, .second]) var supported: OptionChoice
    @Parameter(title: "Disambiguate", requestDisambiguationDialog: "Which?") var choice: OptionChoice
    @Parameter(title: "Provider", optionsProvider: ChoiceOptions()) var provided: OptionChoice
    @Parameter(title: "Default supported", default: .third, supportedValues: [.third]) var defaulted: OptionChoice
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ValueOptionsIntent: AppIntent {
    static let title: LocalizedStringResource = "Value options"
    @Parameter(title: "Count", optionsProvider: CountOptions()) var count: Int
    @Parameter(title: "Name", optionsProvider: NameOptions()) var name: String
    @Parameter(title: "Day", optionsProvider: DayOptions()) var day: Date
    @Parameter(title: "Both", default: 2, optionsProvider: CountOptions()) var both: Int
    @Parameter(title: "Resolved", resolvers: { IntFromStringResolver() }) var resolved: Int
    func perform() async throws -> some IntentResult { .result() }
}

struct RuntimeDefaultsIntent: AppIntent {
    static let title: LocalizedStringResource = "Runtime defaults"
    @Parameter(title: "Date", default: Date(timeIntervalSince1970: 0)) var date: Date
    @Parameter(title: "Link", default: URL(string: "https://example.com")) var link: URL
    @Parameter(title: "Names", default: ["a", "b"]) var names: [String]
    @Parameter(title: "Counts", default: [1, 2]) var counts: [Int]
    func perform() async throws -> some IntentResult { .result() }
}
