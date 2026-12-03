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
        .plainText, .item, .makefile,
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

// @ComputedProperty and @DeferredProperty store an EntityProperty next to @Property, which
// Xcode registers in declaration order. An untitled property takes its title from its name.
@available(iOS 26.0, *)
struct PropertyMacrosEntity: IndexedEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Note"
    static let defaultQuery = PropertyMacrosQuery()
    var id: String
    var body: String
    @ComputedProperty var bare: Int { body.count }
    @Property(title: "Title") var title: String
    @ComputedProperty(title: "Length") var length: Int { body.count }
    @ComputedProperty(indexingKey: \.contentDescription) var indexed: String { body }
    @ComputedProperty(title: "Indexed title", indexingKey: \.displayName) var indexedTitle: String { body }
    @ComputedProperty(customIndexingKey: CSCustomAttributeKey(keyName: "noteKey")!) var custom: String { body }
    @ComputedProperty(title: "Custom title", customIndexingKey: CSCustomAttributeKey(keyName: "noteTitleKey")!)
    var customTitle: String { body }
    @DeferredProperty var deferredBare: String { get async throws { body } }
    @DeferredProperty(title: "Summary") var summary: String { get async throws { body } }
    @Property(title: "Tag") var tag: String?
    @ComputedProperty(title: "Optional") var optional: Date? { nil }
    @Property var _rawName: String
    @Property var URLString: String
    @ComputedProperty var caféBar: Int { body.count }
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(title)") }
}

@available(iOS 26.0, *)
struct PropertyMacrosQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [PropertyMacrosEntity] { [] }
}

@available(iOS 26.0, *)
struct PropertyMacrosIntent: AppIntent {
    static let title: LocalizedStringResource = "Property macros"
    @Parameter(title: "Note") var note: PropertyMacrosEntity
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
// A deferred property with an indexing key needs iOS 27.
@available(iOS 27.0, *)
struct DeferredIndexedEntity: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Deferred"
    static let defaultQuery = DeferredIndexedQuery()
    var id: String
    @DeferredProperty(indexingKey: \.keywords) var deferredIndexed: [String] { get async throws { [] } }
    @DeferredProperty(title: "Deferred title", indexingKey: \.title) var deferredIndexedTitle: String {
        get async throws { id }
    }
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

@available(iOS 27.0, *)
struct DeferredIndexedQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [DeferredIndexedEntity] { [] }
}

@available(iOS 27.0, *)
struct DeferredIndexedIntent: AppIntent {
    static let title: LocalizedStringResource = "Deferred indexed"
    @Parameter(title: "Item") var item: DeferredIndexedEntity
    func perform() async throws -> some IntentResult { .result() }
}
#endif
