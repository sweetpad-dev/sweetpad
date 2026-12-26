import AppOnly
import Feature
import Kit
import SwiftUI

@main
struct PackageApp: App {
    init() {
        Registry.shared.add("app")
        AppOnly.mark()
    }

    var body: some Scene {
        WindowGroup {
            VStack {
                Text(Kit.text)
                Text(FeatureContent.text)
                Text(FeatureContent.localized)
                Text(FeatureContent.coreText)
                Text(FeatureContent.hasColor ? "color found" : "color missing")
            }
        }
    }
}
