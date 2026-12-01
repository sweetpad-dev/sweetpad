// Xcode fails the build on a deprecation message it cannot read as a literal.
import AppIntents

enum DeprecationMessages {
    static var replacement: LocalizedStringResource { "Use another intent" }
    static func message() -> LocalizedStringResource { "Use another intent" }
}

struct MemberMessageProbe: DeprecatedAppIntent {
    static let title: LocalizedStringResource = "Member message"
    static var deprecation: IntentDeprecation<Never> {
        IntentDeprecation(message: DeprecationMessages.replacement)
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct FunctionMessageProbe: DeprecatedAppIntent {
    static let title: LocalizedStringResource = "Function message"
    static var deprecation: IntentDeprecation<Never> {
        IntentDeprecation(message: DeprecationMessages.message())
    }
    func perform() async throws -> some IntentResult { .result() }
}
