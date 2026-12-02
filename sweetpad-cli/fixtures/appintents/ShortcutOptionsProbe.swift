import AppIntents

struct Note: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Note"
    static let defaultQuery = NoteQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct NoteQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Note] { [] }
    func suggestedEntities() async throws -> [Note] { [] }
}

struct OpenNoteIntent: AppIntent {
    static let title: LocalizedStringResource = "Open note"
    @Parameter(title: "Note") var note: Note
    func perform() async throws -> some IntentResult { .result() }
}

struct PlainIntent: AppIntent {
    static let title: LocalizedStringResource = "Plain"
    func perform() async throws -> some IntentResult { .result() }
}

struct Shortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: OpenNoteIntent(), phrases: ["Open \(\.$note) in \(.applicationName)"], shortTitle: "Open", systemImageName: "doc", parameterPresentation: ParameterPresentation(for: \.$note, summary: Summary("Open \(\.$note)"), optionsCollections: {
            OptionsCollection(NoteQuery(), title: "Recent", systemImageName: "clock")
        }))
        AppShortcut(intent: PlainIntent(), phrases: ["Plain in \(.applicationName)"])
        AppShortcut(intent: OpenNoteIntent(), phrases: ["Show \(\.$note) in \(.applicationName)"], shortTitle: "A", systemImageName: "a", parameterPresentation: ParameterPresentation(for: \.$note, summary: Summary("Show \(\.$note)", table: "Presentations"), optionsCollections: {
            OptionsCollection(NoteQuery(), title: "Pinned", systemImageName: "pin")
        }))
        AppShortcut(intent: OpenNoteIntent(), phrases: ["See \(\.$note) in \(.applicationName)"], shortTitle: "B", systemImageName: "b", parameterPresentation: ParameterPresentation(for: \.$note, summary: Summary("Show notes"), optionsCollections: {
            OptionsCollection(NoteQuery(), title: "Pinned", systemImageName: "pin")
        }))
        AppShortcut(intent: OpenNoteIntent(), phrases: ["View \(\.$note) in \(.applicationName)"], shortTitle: "C", systemImageName: "c", parameterPresentation: ParameterPresentation(for: \.$note, summary: Summary("View \(\.$note)"), optionsCollections: {
            OptionsCollection(NoteQuery(), title: "All")
            OptionsCollection(NoteQuery(), title: "Pinned", systemImageName: "pin")
        }))
        AppShortcut(intent: PlainIntent(), phrases: ["Plain short in \(.applicationName)"], shortTitle: "Short")
        if #available(iOS 26.1, macOS 26.0, macCatalyst 26.0, *) {
            AppShortcut(intent: PlainIntent(), phrases: ["Plain later in \(.applicationName)"], shortTitle: "Later", systemImageName: "clock")
            if #available(iOS 26.2, *) {
                AppShortcut(intent: PlainIntent(), phrases: ["Plain nested in \(.applicationName)"], shortTitle: "Nested", systemImageName: "n")
            }
        }
        AppShortcut(intent: PlainIntent(), phrases: ["Plain after in \(.applicationName)"], shortTitle: "After", systemImageName: "a")
    }
    static let shortcutTileColor: ShortcutTileColor = .orange
    static var negativePhrases: NegativeAppShortcutPhrases {
        NegativeAppShortcutPhrases(phrases: ["Do not open \(.applicationName)", "Never mind"])
    }
}
