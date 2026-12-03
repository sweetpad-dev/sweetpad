// An App Shortcut phrase naming the app, in an app with INAlternativeAppNames and a French
// localization that translates the app's name (AppNamesProbe/). Xcode trains English with the
// app's name and every alternative name, repeats included, and French with its translated name
// alone.
import AppIntents

struct DictateIntent: AppIntent {
    static let title: LocalizedStringResource = "Dictate"
    func perform() async throws -> some IntentResult { .result() }
}

struct AppNamesShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: DictateIntent(), phrases: ["Dictate to \(.applicationName)"], shortTitle: "Dictate", systemImageName: "mic")
    }
}
