import AppIntents
import Foundation

enum SampleChoice: String, AppEnum {
    case first, second
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Choice"
    static let caseDisplayRepresentations: [SampleChoice: DisplayRepresentation] = [
        .second: "Second",
        .first: DisplayRepresentation(title: "First", subtitle: "First choice", image: .init(systemName: "1.circle")),
    ]
}

struct SampleEntity: AppEntity {
    let id: String
    @Property(title: "Name") var name: String
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Item"
    static let defaultQuery = SampleQuery()
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Item") }
}

struct SampleQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SampleEntity] { [] }
}

struct TypesIntent: AppIntent {
    static let title: LocalizedStringResource = "Types"
    static let description = IntentDescription("Metadata type coverage")
    static let openAppWhenRun = true

    @Parameter(title: "Text") var text: String?
    @Parameter(title: "Count", default: 3) var count: Int
    @Parameter(title: "Enabled", default: true) var enabled: Bool
    @Parameter(title: "Amount", default: 1.5) var amount: Double
    @Parameter(title: "URL") var url: URL
    @Parameter(title: "Date") var date: Date
    @Parameter(title: "Strings") var strings: [String]
    @Parameter(title: "Choice") var choice: SampleChoice
    @Parameter(title: "Item") var item: SampleEntity?

    func perform() async throws -> some IntentResult { .result() }
}

struct ConfigurationIntent: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Configuration"
    @Parameter(title: "Choice", default: .first) var choice: SampleChoice
}

struct AuthenticatedIntent: AppIntent {
    static let title: LocalizedStringResource = "Authenticated"
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresAuthentication
    func perform() async throws -> some IntentResult { .result() }
}

struct LocalAuthenticationIntent: AppIntent {
    static let title: LocalizedStringResource = "Local authentication"
    static let authenticationPolicy: IntentAuthenticationPolicy = .requiresLocalDeviceAuthentication
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
// Xcode registers a union through its generated Cases enum, titled from the case names, and an
// alternative value type. Union parameters need iOS 27 and the Xcode 27 SDK.
@available(iOS 27.0, *)
@UnionValue
enum SampleUnion {
    case item(SampleEntity)
    case choice(SampleChoice)
    case favoriteText(String)
    case count(Int)
    case albumV2(Bool)
    case iOSApp(Double)
    case snake_case(URL)
    case track10Mix(Date)
}

@available(iOS 27.0, *)
@UnionValue
enum TitledUnion {
    case item(SampleEntity)
    case choice(SampleChoice)
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Titled"
}

@available(iOS 27.0, *)
struct UnionHolder: AppEntity {
    let id: String
    @Property(title: "Value") var value: TitledUnion?
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Holder"
    static let defaultQuery = UnionHolderQuery()
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Holder") }
}

@available(iOS 27.0, *)
struct UnionHolderQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [UnionHolder] { [] }
}

@available(iOS 27.0, *)
struct UnionIntent: AppIntent {
    static let title: LocalizedStringResource = "Union"
    @Parameter(title: "Value") var value: SampleUnion
    @Parameter(title: "Titled") var titled: TitledUnion?
    @Parameter(title: "List") var list: [TitledUnion]
    @Parameter(title: "Holder") var holder: UnionHolder?
    func perform() async throws -> some IntentResult & ReturnsValue<SampleUnion> { .result(value: .count(1)) }
}
#endif
