// App Shortcuts with entity and enum parameters, several phrases each, and the
// TypeDisplayRepresentation initializer's numeric formats and synonyms.
import AppIntents

enum Size: Int, AppEnum {
    case small = 3, large
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Size"
    static let caseDisplayRepresentations: [Size: DisplayRepresentation] = [.large: "Large", .small: DisplayRepresentation(title: "Small", subtitle: "Tiny")]
}

enum Mood: String, AppEnum {
    case calm, angry
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Mood", numericFormat: "\(placeholder: .int) moods")
    static let caseDisplayRepresentations: [Mood: DisplayRepresentation] = [.calm: "Calm", .angry: "Angry"]
}

struct Note: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Notebook entry", numericFormat: "\(placeholder: .int) entries")
    static let defaultQuery = NoteQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct NoteQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Note] { [] }
}

struct PlainIntent: AppIntent {
    static let title: LocalizedStringResource = "Plain title"
    func perform() async throws -> some IntentResult { .result() }
}

struct MixedIntent: AppIntent {
    static let title: LocalizedStringResource = "Mixed title"
    @Parameter(title: "Size") var size: Size
    @Parameter(title: "Mood") var mood: Mood?
    @Parameter(title: "Note") var note: Note
    @Parameter(title: "Moods") var moods: [Mood]
    @Parameter(title: "Text") var text: String
    func perform() async throws -> some IntentResult { .result() }
}

struct Shortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: PlainIntent(), phrases: ["Plain in \(.applicationName)", "Another plain in \(.applicationName)"], shortTitle: "Plain short", systemImageName: "star")
        AppShortcut(intent: MixedIntent(), phrases: ["Mix \(\.$size) in \(.applicationName)", "Mix in \(.applicationName)"], shortTitle: "Mixed short", systemImageName: "star")
        AppShortcut(intent: PlainIntent(), phrases: ["Plain again in \(.applicationName)"], shortTitle: "Again", systemImageName: "star")
    }
}

enum IntE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Int thing", numericFormat: "\(placeholder: .int) int things")
    static let caseDisplayRepresentations: [IntE: DisplayRepresentation] = [.one: "One"]
}

enum UintE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Uint thing", numericFormat: "\(placeholder: .uint) things")
    static let caseDisplayRepresentations: [UintE: DisplayRepresentation] = [.one: "One"]
}

enum DoubleE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Double thing", numericFormat: "\(placeholder: .double) things")
    static let caseDisplayRepresentations: [DoubleE: DisplayRepresentation] = [.one: "One"]
}

enum FloatE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Float thing", numericFormat: "\(placeholder: .float) things")
    static let caseDisplayRepresentations: [FloatE: DisplayRepresentation] = [.one: "One"]
}

enum ObjectE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Object thing", numericFormat: "\(placeholder: .object) things")
    static let caseDisplayRepresentations: [ObjectE: DisplayRepresentation] = [.one: "One"]
}

enum SpecE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Spec thing", numericFormat: "\(placeholder: .int, specifier: "%d") things")
    static let caseDisplayRepresentations: [SpecE: DisplayRepresentation] = [.one: "One"]
}

enum SynE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Syn thing", numericFormat: "\(placeholder: .int) syns", synonyms: ["Alias", "Other alias"])
    static let caseDisplayRepresentations: [SynE: DisplayRepresentation] = [.one: "One"]
}

enum SynOnlyE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Syn only", synonyms: ["Alias"])
    static let caseDisplayRepresentations: [SynOnlyE: DisplayRepresentation] = [.one: "One"]
}


enum PlainE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Plain thing")
    static let caseDisplayRepresentations: [PlainE: DisplayRepresentation] = [.one: "One"]
}

enum TwoE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Two thing", numericFormat: "\(placeholder: .int) of \(placeholder: .int)")
    static let caseDisplayRepresentations: [TwoE: DisplayRepresentation] = [.one: "One"]
}

enum TextE: String, AppEnum {
    case one
    static let typeDisplayRepresentation: TypeDisplayRepresentation = TypeDisplayRepresentation(name: "Text thing", numericFormat: "many things")
    static let caseDisplayRepresentations: [TextE: DisplayRepresentation] = [.one: "One"]
}

struct EntityWithFormat: AppEntity {
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Format entity", numericFormat: "\(placeholder: .int) format entities", synonyms: ["Formatted"])
    static let defaultQuery = FormatQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct FormatQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [EntityWithFormat] { [] }
}

struct TypeNamesIntent: AppIntent {
    static let title: LocalizedStringResource = "Type names"
    @Parameter(title: "IntE") var pIntE: IntE
    @Parameter(title: "UintE") var pUintE: UintE
    @Parameter(title: "DoubleE") var pDoubleE: DoubleE
    @Parameter(title: "FloatE") var pFloatE: FloatE
    @Parameter(title: "ObjectE") var pObjectE: ObjectE
    @Parameter(title: "SpecE") var pSpecE: SpecE
    @Parameter(title: "SynE") var pSynE: SynE
    @Parameter(title: "SynOnlyE") var pSynOnlyE: SynOnlyE
    @Parameter(title: "PlainE") var pPlainE: PlainE
    @Parameter(title: "TwoE") var pTwoE: TwoE
    @Parameter(title: "TextE") var pTextE: TextE
    @Parameter(title: "Entity") var entity: EntityWithFormat
    func perform() async throws -> some IntentResult { .result() }
}
