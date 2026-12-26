import Foundation

public enum CoreContent {
    public static var text: String {
        guard let url = Bundle.module.url(forResource: "core", withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else { return "missing" }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
