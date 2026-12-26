import AppleExtras
import Greeting
import SwiftUI

/// Each line reads "missing" when its part of the build went wrong.
@main
struct ManifestApp: App {
    var body: some Scene {
        WindowGroup {
            VStack {
                Text(appleExtras)
                Text("package plugin: \(greeting)")
                Text("app plugin: \(generatedGreeting)")
            }
        }
    }
}
