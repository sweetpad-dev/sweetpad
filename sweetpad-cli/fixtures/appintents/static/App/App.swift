import AppIntents
import Kit
import SwiftUI

@main struct ProbeApp: App { var body: some Scene { WindowGroup { Text("P") } } }

struct AppPackage: AppIntentsPackage {
    static var includedPackages: [any AppIntentsPackage.Type] { [KitPackage.self] }
}

struct AppIntentUsingKit: AppIntent {
    static let title: LocalizedStringResource = "Uses kit"
    @Parameter(title: "Choice") var choice: KitChoice
    func perform() async throws -> some IntentResult { .result() }
}

enum AppMood: String, AppEnum {
    case up
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Mood"
    static let caseDisplayRepresentations: [AppMood: DisplayRepresentation] = [.up: "Up"]
}

enum ZZAppLast: String, AppEnum {
    case z
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Last"
    static let caseDisplayRepresentations: [ZZAppLast: DisplayRepresentation] = [.z: "Z"]
}

struct UsesItem: AppIntent {
    static let title: LocalizedStringResource = "Uses item"
    @Parameter(title: "Item") var item: KitItem
    @Parameter(title: "Mood") var mood: AppMood
    @Parameter(title: "Last") var last: ZZAppLast
    func perform() async throws -> some IntentResult { .result() }
}
