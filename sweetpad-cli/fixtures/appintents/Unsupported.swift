import AppIntents
import Foundation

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

struct NumberFromURL: Resolver {
    func resolve(from input: URL, context: IntentParameterContext<Int>) async throws -> Int? { nil }
}

struct ResolverProbe: AppIntent {
    static let title: LocalizedStringResource = "Resolver"
    @Parameter(title: "Number", resolvers: { NumberFromURL() }) var number: Int
    func perform() async throws -> some IntentResult { .result() }
}
