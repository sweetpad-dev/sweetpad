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

@available(iOS 27.0, *)
@UnionValue
enum PickNamed {
    case thing(Thing)
    case hue(Hue)
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Named pick")
}

@available(iOS 27.0, *)
@UnionValue
enum PickCounted {
    case thing(Thing)
    case hue(Hue)
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Counted pick", numericFormat: "\(placeholder: .int) picks")
}

@available(iOS 27.0, *)
@UnionValue
enum PickAliased {
    case thing(Thing)
    case hue(Hue)
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Aliased pick", synonyms: ["Choice"])
}

// Untitled cases take their titles from their names.
@available(iOS 27.0, *)
@UnionValue
enum PickSpelled {
    case _leadingName(Thing)
    case UIViewModel(Hue)
}

@available(iOS 27.0, *)
@UnionValue
enum PickSnaked {
    case my_HTTPServer(String)
    case caféBar(Int)
}

@available(iOS 27.0, *)
@UnionValue
enum PickAcronym {
    case ABcD(String)
    case aBC1(Int)
}

@available(iOS 27.0, *)
struct UnionNamesIntent: AppIntent {
    static let title: LocalizedStringResource = "Union names"
    @Parameter(title: "Named") var named: PickNamed
    @Parameter(title: "Counted") var counted: PickCounted
    @Parameter(title: "Aliased") var aliased: PickAliased
    @Parameter(title: "Spelled") var spelled: PickSpelled
    @Parameter(title: "Snaked") var snaked: PickSnaked
    @Parameter(title: "Acronym") var acronym: PickAcronym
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

enum Size: Int, AppEnum {
    case small = 1, large = 2
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Size"
    static let caseDisplayRepresentations: [Size: DisplayRepresentation] = [.small: "Small", .large: "Large"]
}

enum Level: Int, AppEnum {
    case low, mid = 5, high, top = -3, bottom
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Level"
    static let caseDisplayRepresentations: [Level: DisplayRepresentation] = [.low: "Low", .mid: "Mid", .high: "High", .top: "Top", .bottom: "Bottom"]
}

enum Code: String, AppEnum {
    case alpha = "A", beta, gamma = "g-1"
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Code"
    static let caseDisplayRepresentations: [Code: DisplayRepresentation] = [.gamma: "Gamma", .alpha: "Alpha", .beta: "Beta"]
}

struct RawValuesIntent: AppIntent {
    static let title: LocalizedStringResource = "Raw values"
    @Parameter(title: "Size", default: .large) var size: Size
    @Parameter(title: "Level", default: .high) var level: Level
    @Parameter(title: "Bottom", default: .bottom) var bottom: Level
    @Parameter(title: "Code", default: .gamma) var code: Code
    @Parameter(title: "Codes", default: [.alpha, .beta]) var codes: [Code]
    @Parameter(title: "Limited", supportedValues: [Code.beta, Code.gamma]) var limited: Code
    @Parameter(title: "Links", default: [URL(string: "https://a.example")!, URL(string: "https://b.example")!]) var links: [URL]
    // Xcode 26 infers no key path root for an enum condition.
    #if compiler(>=6.4)
    static var parameterSummary: some ParameterSummary {
        When(\.$code, .equalTo, .gamma) {
            Summary("Gamma \(\.$code)")
        } otherwise: {
            Switch(\.$size) {
                Case(.large) { Summary("Large \(\.$size)") }
                DefaultCase { Summary("Other \(\.$level)") }
            }
        }
    }
    #endif
    func perform() async throws -> some IntentResult { .result() }
}


struct MoreDefaultsIntent: AppIntent {
    static let title: LocalizedStringResource = "More defaults"
    @Parameter(title: "Words", default: ["a", "b"]) var words: [String]
    @Parameter(title: "Counts", default: [1, -2]) var counts: [Int]
    @Parameter(title: "Empty", default: []) var empty: [String]
    @Parameter(title: "Size", default: .large) var size: Size
    @Parameter(title: "Links", default: [URL(string: "https://a.example")!]) var links: [URL]
    @Parameter(title: "Big", default: 9_000_000_000) var big: Int
    @Parameter(title: "Exp", default: 1e3) var exp: Double
    @Parameter(title: "Neg", default: -0.5) var neg: Double
    @Parameter(title: "Escaped", default: "a \"q\" \\ é\n") var escaped: String
    @Parameter(title: "No links", default: []) var noLinks: [URL]
    @Parameter(title: "Three links", default: [URL(string: "https://a.example")!, URL(string: "https://b.example")!, URL(string: "https://c.example")!]) var threeLinks: [URL]
    @Parameter(title: "Optional words", default: ["z"]) var optionalWords: [String]?
    func perform() async throws -> some IntentResult { .result() }
}
