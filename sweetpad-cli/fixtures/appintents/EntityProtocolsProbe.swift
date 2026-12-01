// AppEntity, AppEnum, and EntityQuery refining protocols and their registration encodings.
import AppIntents
import CoreSpotlight
import Foundation
import UniformTypeIdentifiers

struct IndexedProbeEntity: IndexedEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Indexed"
    static let defaultQuery = IndexedProbeQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

struct IndexedProbeQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [IndexedProbeEntity] { [] }
}

struct FileProbeEntity: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Document"
    static let defaultQuery = FileProbeQuery()
    static let supportedContentTypes: [UTType] = [
        .plainText, .item, .css, .makefile, .heics, .linkPresentationMetadata,
        UTType(exportedAs: "dev.sweetpad.probe-document"),
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "Document")
    }
}

struct FileProbeQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [FileProbeEntity] { [] }
}

struct URLProbeEntity: URLRepresentableEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Link"
    static let defaultQuery = URLProbeQuery()
    static var urlRepresentation: URLRepresentation {
        "https://example.com/items/\(.id)"
    }
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

struct URLProbeQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [URLProbeEntity] { [] }
}

enum URLProbeEnum: String, URLRepresentableEnum {
    case alpha
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Link choice"
    static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [.alpha: "Alpha"]
    static var urlRepresentation: URLRepresentation {
        URLRepresentation([.alpha: "https://example.com/choices/alpha"])
    }
}

struct TransientProbeEntity: TransientAppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Draft"
    @Property(title: "Body") var body: String
    init() {
        body = ""
    }
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "Draft")
    }
}

struct UniqueProbeEntity: UniqueAppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Settings"
    static let defaultQuery = UniqueProbeQuery()
    var id: String { "settings" }
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "Settings")
    }
}

struct UniqueProbeQuery: UniqueAppEntityQuery {
    func uniqueEntity() async throws -> UniqueProbeEntity { UniqueProbeEntity() }
}

struct EnumerableProbeEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Listed"
    static let defaultQuery = EnumerableProbeQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

struct EnumerableProbeQuery: EnumerableEntityQuery {
    func entities(for identifiers: [String]) async throws -> [EnumerableProbeEntity] { [] }
    func allEntities() async throws -> [EnumerableProbeEntity] { [] }
}

struct EntityProtocolsIntent: AppIntent {
    static let title: LocalizedStringResource = "Use entities"
    @Parameter(title: "Indexed") var indexed: IndexedProbeEntity
    @Parameter(title: "File") var file: FileProbeEntity
    @Parameter(title: "Link") var link: URLProbeEntity
    @Parameter(title: "Choice") var choice: URLProbeEnum
    @Parameter(title: "Draft") var draft: TransientProbeEntity
    @Parameter(title: "Settings") var settings: UniqueProbeEntity
    @Parameter(title: "Listed") var listed: EnumerableProbeEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 18.1, *)
enum DatedProbeEnum: String, AppEnum {
    case early
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Dated choice"
    static let caseDisplayRepresentations: [Self: DisplayRepresentation] = [.early: "Early"]
}

@available(iOS 18.1, *)
struct DatedProbeEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Dated"
    static let defaultQuery = DatedProbeQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

@available(iOS 18.1, *)
struct DatedProbeQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [DatedProbeEntity] { [] }
}

@available(iOS 18.1, *)
struct DatedProbeIntent: AppIntent {
    static let title: LocalizedStringResource = "Use dated types"
    @Parameter(title: "Choice") var choice: DatedProbeEnum
    @Parameter(title: "Dated") var dated: DatedProbeEntity
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
@available(iOS 27.0, *)
struct SyncableProbeEntity: SyncableEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Synced"
    static let defaultQuery = SyncableProbeQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

@available(iOS 27.0, *)
struct SyncableProbeQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SyncableProbeEntity] { [] }
}

@available(iOS 27.0, *)
struct OwnedProbeEntity: OwnershipProvidingEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Owned"
    static let defaultQuery = OwnedProbeQuery()
    var id: String
    var ownership: EntityOwnership { .shared }
    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(id)")
    }
}

@available(iOS 27.0, *)
struct OwnedProbeQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [OwnedProbeEntity] { [] }
}

@available(iOS 27.0, *)
struct IndexedListProbeQuery: IndexedEntityQuery {
    func entities(for identifiers: [String]) async throws -> [IndexedProbeEntity] { [] }
    func reindexEntities(for identifiers: [String], indexDescription: CSSearchableIndexDescription) async throws {}
    func reindexAllEntities(indexDescription: CSSearchableIndexDescription) async throws {}
}

@available(iOS 27.0, *)
struct EntityProtocols27Intent: AppIntent {
    static let title: LocalizedStringResource = "Use iOS 27 entities"
    @Parameter(title: "Synced") var synced: SyncableProbeEntity
    @Parameter(title: "Owned") var owned: OwnedProbeEntity
    func perform() async throws -> some IntentResult { .result() }
}
#endif
