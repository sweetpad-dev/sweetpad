import AppIntents
import SwiftUI
@main struct ProbeApp: App { var body: some Scene { WindowGroup { Text("Probe") } } }
struct DictateIntent: AppIntent {
    static let title: LocalizedStringResource = "Dictate"
    func perform() async throws -> some IntentResult { .result() }
}
struct Shortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: DictateIntent(), phrases: ["Dictate to \(.applicationName)"], shortTitle: "Dictate", systemImageName: "mic")
    }
}
