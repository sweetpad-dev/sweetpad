// Parameter resolvers: Apple's add nothing, and a custom resolver adds its input type's inputs.
import AppIntents
import Foundation

struct ResolvedItem: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Resolved item"
    static let defaultQuery = ResolvedItemQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct ResolvedItemQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [ResolvedItem] { [] }
}

struct ItemFromInt: Resolver {
    func resolve(from input: Int, context: IntentParameterContext<ResolvedItem>) async throws -> ResolvedItem? { nil }
}

struct ItemFromURL: Resolver {
    func resolve(from input: URL, context: IntentParameterContext<ResolvedItem>) async throws -> ResolvedItem? { nil }
}

struct IntFromURL: Resolver {
    func resolve(from input: URL, context: IntentParameterContext<Int>) async throws -> Int? { nil }
}

struct DateFromInt: Resolver {
    func resolve(from input: Int, context: IntentParameterContext<Date>) async throws -> Date? { nil }
}

struct ResolversIntent: AppIntent {
    static let title: LocalizedStringResource = "Resolvers"
    @Parameter(title: "Int double", resolvers: { IntFromDoubleResolver() }) var intDouble: Int
    @Parameter(title: "Int both", resolvers: { IntFromStringResolver(); IntFromDoubleResolver() }) var intBoth: Int
    @Parameter(title: "Item int", resolvers: { ItemFromInt() }) var itemInt: ResolvedItem
    @Parameter(title: "Item URL", resolvers: { ItemFromURL() }) var itemURL: ResolvedItem
    @Parameter(title: "Item both", resolvers: { ItemFromInt(); ItemFromURL() }) var itemBoth: ResolvedItem
    @Parameter(title: "Int URL", resolvers: { IntFromURL() }) var intURL: Int
    @Parameter(title: "Date int", resolvers: { DateFromInt() }) var dateInt: Date
    @Parameter(title: "Plain item") var plain: ResolvedItem
    func perform() async throws -> some IntentResult { .result() }
}

struct Target: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Target"
    static let defaultQuery = TargetQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct TargetQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Target] { [] }
}

struct Other: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Other"
    static let defaultQuery = OtherQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct OtherQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Other] { [] }
}

enum Mood: String, AppEnum {
    case happy, sad
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Mood"
    static let caseDisplayRepresentations: [Mood: DisplayRepresentation] = [.happy: "Happy", .sad: "Sad"]
}

struct FromBool: Resolver { func resolve(from input: Bool, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromDouble: Resolver { func resolve(from input: Double, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromDate: Resolver { func resolve(from input: Date, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromMood: Resolver { func resolve(from input: Mood, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromOther: Resolver { func resolve(from input: Other, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromFile: Resolver { func resolve(from input: IntentFile, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromLength: Resolver { func resolve(from input: Measurement<UnitLength>, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct FromComponents: Resolver { func resolve(from input: DateComponents, context: IntentParameterContext<Target>) async throws -> Target? { nil } }
struct MoodFromString: Resolver { func resolve(from input: String, context: IntentParameterContext<Mood>) async throws -> Mood? { nil } }
struct StringFromURL: Resolver { func resolve(from input: URL, context: IntentParameterContext<String>) async throws -> String? { nil } }

struct ResolverInputsIntent: AppIntent {
    static let title: LocalizedStringResource = "Resolver inputs"
    @Parameter(title: "Bool", resolvers: { FromBool() }) var bool: Target
    @Parameter(title: "Double", resolvers: { FromDouble() }) var double: Target
    @Parameter(title: "Date", resolvers: { FromDate() }) var date: Target
    @Parameter(title: "Mood", resolvers: { FromMood() }) var mood: Target
    @Parameter(title: "Other", resolvers: { FromOther() }) var other: Target
    @Parameter(title: "File", resolvers: { FromFile() }) var file: Target
    @Parameter(title: "Length", resolvers: { FromLength() }) var length: Target
    @Parameter(title: "Components", resolvers: { FromComponents() }) var components: Target
    @Parameter(title: "Mood string", resolvers: { MoodFromString() }) var moodString: Mood
    @Parameter(title: "String URL", resolvers: { StringFromURL() }) var stringURL: String
    @Parameter(title: "Optional", resolvers: { FromBool() }) var optional: Target?
    func perform() async throws -> some IntentResult { .result() }
}
