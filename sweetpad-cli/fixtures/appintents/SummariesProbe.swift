// Conditional parameter summaries, localization tables, and widget family conditions.
import AppIntents
import Foundation
import WidgetKit

enum Shade: String, AppEnum {
    case light, dark, auto
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Shade"
    static let caseDisplayRepresentations: [Shade: DisplayRepresentation] = [.light: "Light", .dark: "Dark", .auto: "Auto"]
}

struct Place: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Place"
    static let defaultQuery = PlaceQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct PlaceQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Place] { [] }
}

struct Numbered: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Numbered"
    static let defaultQuery = NumberedQuery()
    var id: Int
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct NumberedQuery: EntityQuery {
    func entities(for identifiers: [Int]) async throws -> [Numbered] { [] }
}

struct HasValueSummary: AppIntent {
    static let title: LocalizedStringResource = "Has value"
    @Parameter(title: "Note") var note: String?
    static var parameterSummary: some ParameterSummary {
        When(\.$note, .hasAnyValue) { Summary("Note \(\.$note)") } otherwise: { Summary("No note") }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct HasNoValueSummary: AppIntent {
    static let title: LocalizedStringResource = "Has no value"
    @Parameter(title: "Note") var note: String?
    @Parameter(title: "Count") var count: Int
    static var parameterSummary: some ParameterSummary {
        When(\.$note, .hasNoValue) { Summary("Empty") { \.$count } } otherwise: { Summary("\(\.$note)") }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct EqualSummary: AppIntent {
    static let title: LocalizedStringResource = "Equal"
    @Parameter(title: "Flag") var flag: Bool
    @Parameter(title: "Count") var count: Int
    @Parameter(title: "Shade") var shade: Shade
    @Parameter(title: "Name") var name: String
    static var parameterSummary: some ParameterSummary {
        When(\.$flag, .equalTo, true) {
            When(\.$count, .notEqualTo, 3) { Summary("Not three \(\.$count)") } otherwise: { Summary("Three") }
        } otherwise: {
            When(\.$shade, .equalTo, .dark) { Summary("Dark") } otherwise: {
                When(\.$name, .equalTo, "a") { Summary("A") } otherwise: { Summary("\(\.$name)") }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct CompareSummary: AppIntent {
    static let title: LocalizedStringResource = "Compare"
    @Parameter(title: "Count") var count: Int
    @Parameter(title: "Level") var level: Double
    @Parameter(title: "Optional count") var maybe: Int?
    static var parameterSummary: some ParameterSummary {
        When(\.$count, .greaterThan, 1) {
            When(\.$level, .lessThanOrEqualTo, 0.5) { Summary("Low") } otherwise: { Summary("High") }
        } otherwise: {
            When(\.$maybe, .greaterThanOrEqualTo, 2) { Summary("Maybe") } otherwise: {
                When(\.$count, .lessThan, -1) { Summary("Negative") } otherwise: { Summary("Zero") }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct OneOfSummary: AppIntent {
    static let title: LocalizedStringResource = "One of"
    @Parameter(title: "Count") var count: Int
    @Parameter(title: "Shade") var shade: Shade
    @Parameter(title: "Optional name") var name: String?
    static var parameterSummary: some ParameterSummary {
        When(\.$count, .oneOf, [1, 2]) {
            When(\.$shade, .oneOf, [.light, .auto]) { Summary("Bright") } otherwise: { Summary("Dim") }
        } otherwise: {
            When(\.$name, .equalTo, "x") { Summary("X") } otherwise: { Summary("Other") }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct IdentifierSummary: AppIntent {
    static let title: LocalizedStringResource = "Identifier"
    @Parameter(title: "Place") var place: Place
    @Parameter(title: "Numbered") var numbered: Numbered
    static var parameterSummary: some ParameterSummary {
        When(\.$place, identifier: .equalTo, "home") {
            When(\.$place, identifier: .oneOf, ["a", "b"]) { Summary("AB") } otherwise: { Summary("Home") }
        } otherwise: {
            When(\.$place, identifier: .hasPrefix, "work") { Summary("Work") } otherwise: {
                When(\.$numbered, identifier: .greaterThan, 5) { Summary("Big") } otherwise: {
                    When(\.$numbered, identifier: .oneOf, [1, 2]) { Summary("Small") } otherwise: {
                        When(\.$numbered, identifier: .equalTo, 3) { Summary("Three") } otherwise: { Summary("\(\.$place)") }
                    }
                }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct SwitchSummary: AppIntent {
    static let title: LocalizedStringResource = "Switch"
    @Parameter(title: "Shade") var shade: Shade
    @Parameter(title: "Count") var count: Int
    static var parameterSummary: some ParameterSummary {
        Switch(\.$shade) {
            Case(.light) { Summary("Light \(\.$count)") }
            Case([.dark, .auto]) {
                Switch(\.$count) {
                    Case(1) { Summary("One") }
                    Case([2, 3]) { Summary("Few") }
                    DefaultCase { Summary("Many") }
                }
            }
            DefaultCase { Summary("Other") }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct SwitchStrings: AppIntent {
    static let title: LocalizedStringResource = "Switch strings"
    @Parameter(title: "Name") var name: String
    static var parameterSummary: some ParameterSummary {
        Switch(\.$name) {
            Case("a") { Summary("A") }
            Case("b") { Summary("B \(\.$name)") }
            DefaultCase { Summary("Other") { \.$name } }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct TableSummary: AppIntent {
    static let title: LocalizedStringResource = "Table"
    @Parameter(title: "Name") var name: String
    static var parameterSummary: some ParameterSummary { Summary("Hello \(\.$name)", table: "Probe") }
    func perform() async throws -> some IntentResult { .result() }
}

struct FamilySummary: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Family"
    @Parameter(title: "Name") var name: String?
    static var parameterSummary: some ParameterSummary {
        When(widgetFamily: .equalTo, .systemSmall) { Summary("Small") } otherwise: {
            When(widgetFamily: .oneOf, [.systemMedium, .systemLarge]) { Summary("Wide \(\.$name)") } otherwise: {
                Switch(.widgetFamily) {
                    Case(.accessoryCircular) { Summary("Circle") }
                    DefaultCase { Summary("Any") }
                }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct MoreSummary: AppIntent {
    static let title: LocalizedStringResource = "More"
    @Parameter(title: "Place") var place: Place
    @Parameter(title: "Level") var level: Double
    @Parameter(title: "Flag") var flag: Bool?
    @Parameter(title: "Shade") var shade: Shade?
    static var parameterSummary: some ParameterSummary {
        When(\.$place, identifier: .contains, "a") { Summary("Contains") } otherwise: {
            When(\.$place, identifier: .doesNotContain, "b") { Summary("Lacks") } otherwise: {
                When(\.$place, identifier: .hasSuffix, "c") { Summary("Suffix") } otherwise: {
                    When(\.$level, .equalTo, 1.0) { Summary("One") } otherwise: {
                        When(\.$flag, .notEqualTo, false) { Summary("Flag") } otherwise: {
                            When(\.$shade, .equalTo, .auto) { Summary("Auto") } otherwise: {
                                Switch(\.$level) {
                                    Case(2.5) { Summary("Two and a half") }
                                    Case([3.0, 4]) { Summary("Whole") }
                                    DefaultCase { Summary("Other") }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct FamilyCases: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Family cases"
    static var parameterSummary: some ParameterSummary {
        Switch(.widgetFamily) {
            Case([.systemSmall, .systemMedium]) { Summary("Home") }
            Case(.accessoryInline) { Summary("Inline") }
            DefaultCase { Summary("Any") }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 27.0, *)
@UnionValue
enum Target {
    case place(Place)
    case name(String)
    case count(Int)
}

@available(iOS 27.0, *)
struct UnionSummary: AppIntent {
    static let title: LocalizedStringResource = "Union"
    @Parameter(title: "Target") var target: Target
    @Parameter(title: "Optional target") var maybe: Target?
    static var parameterSummary: some ParameterSummary {
        When(\.$target, .equalTo, .place) { Summary("Place") } otherwise: {
            When(\.$maybe, .oneOf, [.name, .count]) { Summary("Simple") } otherwise: {
                When(\.$maybe, .equalTo, .count) { Summary("Count") } otherwise: {
                    Switch(\.$target) {
                        Case(.name) { Summary("Name") }
                        Case([.count, .place]) { Summary("Count or place") }
                        DefaultCase { Summary("Other") }
                    }
                }
            }
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}
#endif
