// UTType constants some Xcode fails the build on. regen.py expects the build to fail and records
// the constants Xcode names; the replay checks the extractor rejects exactly those.
import AppIntents
import UniformTypeIdentifiers

@available(iOS 18.2, *)
struct RejectedContentTypes: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Rejected"
    static let defaultQuery = RejectedContentTypesQuery()
    static let supportedContentTypes: [UTType] = [
        .css, .heics, .exr, .dng, .jpegxl, .tarArchive, .ahap, .geoJSON, .linkPresentationMetadata,
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Rejected") }
}

@available(iOS 18.2, *)
struct RejectedContentTypesQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [RejectedContentTypes] { [] }
}

@available(iOS 18.2, *)
struct RejectedContentTypesIntent: AppIntent {
    static let title: LocalizedStringResource = "Rejected content types"
    @Parameter(title: "Rejected") var rejected: RejectedContentTypes
    func perform() async throws -> some IntentResult { .result() }
}
