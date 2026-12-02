import AppIntents
import Foundation

struct NumberFromURL: Resolver {
    func resolve(from input: URL, context: IntentParameterContext<Int>) async throws -> Int? { nil }
}

struct ResolverProbe: AppIntent {
    static let title: LocalizedStringResource = "Resolver"
    @Parameter(title: "Number", resolvers: { NumberFromURL() }) var number: Int
    func perform() async throws -> some IntentResult { .result() }
}
