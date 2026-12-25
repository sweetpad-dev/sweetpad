// SystemIntent-refining protocols and their systemProtocolMetadata encodings.
import AppIntents

struct SystemProbeEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Item"
    static let defaultQuery = SystemProbeEntityQuery()
    var id: String
    @Property(title: "Label") var label: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

struct SystemProbeEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SystemProbeEntity] { [] }
    func suggestedEntities() async throws -> [SystemProbeEntity] { [] }
}

enum SystemProbeEnum: String, AppEnum {
    case alpha
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Choice"
    static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [.alpha: "Alpha"]
}

struct AudioPlaybackProbe: AudioPlaybackIntent {
    static let title: LocalizedStringResource = "Audio playback"
    func perform() async throws -> some IntentResult { .result() }
}

struct AudioRecordingProbe: AudioRecordingIntent {
    static let title: LocalizedStringResource = "Audio recording"
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS, deprecated: 17.0)
struct AudioStartingProbe: AudioStartingIntent {
    static let title: LocalizedStringResource = "Audio starting"
    func perform() async throws -> some IntentResult { .result() }
}

struct CameraCaptureProbe: CameraCaptureIntent {
    static let title: LocalizedStringResource = "Camera capture"
    func perform() async throws -> some IntentResult { .result() }
}

struct DeleteProbe: DeleteIntent {
    static let title: LocalizedStringResource = "Delete"
    @Parameter(title: "Entities") var entities: [SystemProbeEntity]
    func perform() async throws -> some IntentResult { .result() }
}

struct LiveActivityProbe: LiveActivityIntent {
    static let title: LocalizedStringResource = "Live activity"
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS, deprecated: 17.0)
struct LiveActivityStartingProbe: LiveActivityStartingIntent {
    static let title: LocalizedStringResource = "Live activity starting"
    func perform() async throws -> some IntentResult { .result() }
}

struct OpenEntityProbe: OpenIntent {
    static let title: LocalizedStringResource = "Open entity"
    @Parameter(title: "Target") var target: SystemProbeEntity
}

struct OpenEnumProbe: OpenIntent {
    static let title: LocalizedStringResource = "Open enum"
    static let openAppWhenRun = false
    @Parameter(title: "Target") var target: SystemProbeEnum
    func perform() async throws -> some IntentResult { .result() }
}

struct PauseWorkoutProbe: PauseWorkoutIntent {
    static let title: LocalizedStringResource = "Pause workout"
    func perform() async throws -> some IntentResult { .result() }
}

struct PlayVideoProbe: PlayVideoIntent {
    static let title: LocalizedStringResource = "Play video"
    static let supportedCategories: [VideoCategory] = [.movies, .tv, .freeform]
    @Parameter(title: "Term") var term: String
    func perform() async throws -> some IntentResult { .result() }
}

struct PlayVideoEmptyProbe: PlayVideoIntent {
    static let title: LocalizedStringResource = "Play video empty"
    static let supportedCategories: [VideoCategory] = []
    @Parameter(title: "Term") var term: String
    func perform() async throws -> some IntentResult { .result() }
}

struct PushToTalkProbe: PushToTalkTransmissionIntent {
    static let title: LocalizedStringResource = "Push to talk"
    func perform() async throws -> some IntentResult { .result() }
}

struct ResumeWorkoutProbe: ResumeWorkoutIntent {
    static let title: LocalizedStringResource = "Resume workout"
    func perform() async throws -> some IntentResult { .result() }
}

struct ShowInAppSearchDefaultProbe: ShowInAppSearchResultsIntent {
    static let title: LocalizedStringResource = "Search default"
    @Parameter(title: "Criteria") var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

struct ShowInAppSearchScopesProbe: ShowInAppSearchResultsIntent {
    static let title: LocalizedStringResource = "Search scopes"
    static let searchScopes: [StringSearchScope] = [.general, .movies, .tv, .freeformVideo]
    @Parameter(title: "Criteria") var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

struct ShowInAppSearchEmptyScopesProbe: ShowInAppSearchResultsIntent {
    static let title: LocalizedStringResource = "Search empty scopes"
    static let searchScopes: [StringSearchScope] = []
    @Parameter(title: "Criteria") var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

struct StartWorkoutProbe: StartWorkoutIntent {
    static let title: LocalizedStringResource = "Start workout"
    @Parameter(title: "Style") var workoutStyle: SystemProbeEnum
    static var suggestedWorkouts: [StartWorkoutProbe] { [] }
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "Workout")
    }
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 26.0, *)
struct UndoableProbe: UndoableIntent {
    static let title: LocalizedStringResource = "Undoable"
    func perform() async throws -> some IntentResult { .result() }
}

struct CombinedProtocolsProbe: AudioPlaybackIntent, LiveActivityIntent {
    static let title: LocalizedStringResource = "Combined protocols"
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS, deprecated: 17.0)
struct DeduplicatedProtocolsProbe: AudioPlaybackIntent, AudioStartingIntent {
    static let title: LocalizedStringResource = "Deduplicated protocols"
    func perform() async throws -> some IntentResult { .result() }
}
