import AppIntents
import Foundation

enum Hue: String, AppEnum {
    case red, green, blue
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Hue"
    static let caseDisplayRepresentations: [Hue: DisplayRepresentation] = [.red: "Red", .green: "Green", .blue: "Blue"]
}

struct Thing: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Thing"
    static let defaultQuery = ThingQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct ThingQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Thing] { [] }
}

#if compiler(>=6.4)
@available(iOS 27.0, *)
@UnionValue
enum Pick {
    case thing(Thing)
    case hue(Hue)
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Pick"
    static let caseDisplayRepresentations: [PickCases: DisplayRepresentation] = [.thing: "A thing", .hue: DisplayRepresentation(title: "A hue", subtitle: "Color")]
}

@available(iOS 27.0, *)
struct UnionTitlesIntent: AppIntent {
    static let title: LocalizedStringResource = "Union titles"
    @Parameter(title: "Pick") var pick: Pick
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct DefaultsIntent: AppIntent {
    static let title: LocalizedStringResource = "Defaults"
    @Parameter(title: "Hues", default: [.red, .blue]) var hues: [Hue]
    @Parameter(title: "Optional hue", default: .green) var optionalHue: Hue?
    @Parameter(title: "Optional count", default: 3) var optionalCount: Int?
    @Parameter(title: "Optional text", default: "hi") var optionalText: String?
    @Parameter(title: "Optional flag", default: true) var optionalFlag: Bool?
    @Parameter(title: "Level", default: 2) var level: Double
    @Parameter(title: "Negative", default: -4) var negative: Int
    @Parameter(title: "Flags", default: [true, false]) var flags: [Bool]
    @Parameter(title: "Levels", default: [1.5, 2]) var levels: [Double]
    @Parameter(title: "Components", default: DateComponents(year: 2024)) var components: DateComponents
    func perform() async throws -> some IntentResult { .result() }
}
