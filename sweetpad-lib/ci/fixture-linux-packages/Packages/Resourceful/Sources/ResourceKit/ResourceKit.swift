import ResourceCore
import UIKit

public enum ResourceContent {
    public static var coreText: String { CoreContent.text }
    public static var localized: String {
        NSLocalizedString("greeting", bundle: .module, comment: "")
    }
    public static var hasColor: Bool {
        UIColor(named: "Brand", in: .module, compatibleWith: nil) != nil
    }
    public static var text: String {
        guard let url = Bundle.module.url(forResource: "message", withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8) else { return "missing" }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
