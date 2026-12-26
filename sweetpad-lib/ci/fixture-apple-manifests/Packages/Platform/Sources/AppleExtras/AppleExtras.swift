import Foundation
import PlatformKit

public var appleExtras: String {
    let text = Bundle.module.url(forResource: "extras", withExtension: "txt")
        .flatMap { try? String(contentsOf: $0, encoding: .utf8) }
    return "AppleExtras over \(platformKit): \(text ?? "missing")"
}
