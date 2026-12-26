import Foundation
import KitCore

public final class Registry {
    public static let shared = Registry()
    public private(set) var entries: [String] = []
    public func add(_ entry: String) { entries.append(entry) }
}

public enum Kit {
    public static var coreMarks: [String] { CoreMarks.shared.names }
    public static var text: String { contents(of: "kit") }

    private static func contents(of name: String) -> String {
        guard let url = Bundle.module.url(forResource: name, withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else { return "missing" }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
