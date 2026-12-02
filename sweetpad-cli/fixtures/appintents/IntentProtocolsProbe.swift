// AppIntent-refining protocols outside SystemIntent and their registration encodings.
import AppIntents
import Foundation
import UIKit
import WidgetKit

struct IntentProbeEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Item"
    static let defaultQuery = IntentProbeEntityQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

struct IntentProbeEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [IntentProbeEntity] { [] }
}

// The 27 SDK publishes CancellableIntent with 26.4 availability; earlier SDKs lack it.
#if compiler(>=6.4)
struct CancellableProbe: CancellableIntent {
    static let title: LocalizedStringResource = "Cancellable"
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct ControlConfigurationProbe: ControlConfigurationIntent {
    static let title: LocalizedStringResource = "Control configuration"
    @Parameter(title: "Item") var item: IntentProbeEntity?
}

// A configuration intent joins the top-level action list when it implements perform().
struct ControlPerformProbe: ControlConfigurationIntent {
    static let title: LocalizedStringResource = "Control perform"
    func perform() async throws -> some IntentResult { .result() }
}

struct WidgetPerformProbe: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Widget perform"
    func perform() async throws -> some IntentResult { .result() }
}

struct HiddenWidgetPerformProbe: WidgetConfigurationIntent {
    static let title: LocalizedStringResource = "Hidden widget perform"
    static let isDiscoverable = false
    func perform() async throws -> some IntentResult { .result() }
}

struct CustomIntentMigratedProbe: CustomIntentMigratedAppIntent {
    static let title: LocalizedStringResource = "Migrated"
    static let intentClassName = "MigratedProbeIntent"
    func perform() async throws -> some IntentResult { .result() }
}

// Xcode registers a migrated intent with a computed class name under its type name.
struct ComputedClassNameProbe: CustomIntentMigratedAppIntent {
    static let title: LocalizedStringResource = "Computed class name"
    static var intentClassName: String { ["Computed", "ClassName"].joined() }
    func perform() async throws -> some IntentResult { .result() }
}

struct ReplacedByComputedProbe: DeprecatedAppIntent {
    static let title: LocalizedStringResource = "Replaced by computed"
    static var deprecation: IntentDeprecation<ComputedClassNameProbe> {
        IntentDeprecation(replacedBy: ComputedClassNameProbe.self)
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct DeprecatedMessageProbe: DeprecatedAppIntent {
    static let title: LocalizedStringResource = "Deprecated message"
    static var deprecation: IntentDeprecation<Never> {
        IntentDeprecation(message: "Use the replacement")
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct DeprecatedReplacementProbe: DeprecatedAppIntent {
    static let title: LocalizedStringResource = "Deprecated replacement"
    static var deprecation: IntentDeprecation<PredictableProbe> {
        IntentDeprecation(replacedBy: PredictableProbe.self)
    }
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS, deprecated: 26.0)
struct ForegroundContinuableProbe: ForegroundContinuableIntent {
    static let title: LocalizedStringResource = "Foreground continuable"
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS, deprecated: 26.0)
struct ForegroundContinuableOpenProbe: ForegroundContinuableIntent {
    static let title: LocalizedStringResource = "Foreground continuable open"
    static let openAppWhenRun = true
    func perform() async throws -> some IntentResult { .result() }
}

struct PredictableProbe: PredictableIntent {
    static let title: LocalizedStringResource = "Predictable"
    @Parameter(title: "Name") var name: String
    static var predictionConfiguration: some IntentPredictionConfiguration {
        IntentPrediction(parameters: (\.$name)) { name in
            DisplayRepresentation(title: "\(name)")
        }
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct ProgressReportingProbe: ProgressReportingIntent {
    static let title: LocalizedStringResource = "Progress reporting"
    func perform() async throws -> some IntentResult { .result() }
}

struct FocusFilterProbe: SetFocusFilterIntent {
    static let title: LocalizedStringResource = "Focus filter"
    @Parameter(title: "Quiet") var quiet: Bool?
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "Focus")
    }
    func perform() async throws -> some IntentResult { .result() }
}

struct SetValueProbe: SetValueIntent {
    static let title: LocalizedStringResource = "Set value"
    @Parameter(title: "Value") var value: Bool
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct TargetContentProbe: TargetContentProvidingIntent {
    static let title: LocalizedStringResource = "Target content"
}

@available(iOS 26.0, *)
struct SceneProbe: UISceneAppIntent {
    static let title: LocalizedStringResource = "Scene"
}

struct URLRepresentableProbe: URLRepresentableIntent {
    static let title: LocalizedStringResource = "URL representable"
    static var urlRepresentation: URLRepresentation {
        "https://example.com/open"
    }
}

// Each explicit supportedModes form Xcode registers as its own mode mask.
@available(iOS 26.0, *)
struct ModesBackgroundProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes Background"
    static let supportedModes: IntentModes = .background
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesForegroundProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes Foreground"
    static let supportedModes: IntentModes = .foreground
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesImmediateProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes Immediate"
    static let supportedModes: IntentModes = .foreground(.immediate)
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesDeferredProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes Deferred"
    static let supportedModes: IntentModes = .foreground(.deferred)
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesDynamicProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes Dynamic"
    static let supportedModes: IntentModes = .foreground(.dynamic)
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesBackgroundDynamicProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes BackgroundDynamic"
    static let supportedModes: IntentModes = [.background, .foreground(.dynamic)]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesBackgroundDeferredProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes BackgroundDeferred"
    static let supportedModes: IntentModes = [.background, .foreground(.deferred)]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct ModesBackgroundForegroundProbe: AppIntent {
    static let title: LocalizedStringResource = "Modes BackgroundForeground"
    static let supportedModes: IntentModes = [.background, .foreground]
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 27.0, *)
struct LongRunningProbe: LongRunningIntent {
    static let title: LocalizedStringResource = "Long running"
    func perform() async throws -> some IntentResult { .result() }
}
#endif

struct IntentProtocolsShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: CustomIntentMigratedProbe(), phrases: ["Migrate in \(.applicationName)"], shortTitle: "Migrate", systemImageName: "arrow.right")
    }
}
