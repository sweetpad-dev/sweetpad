// SchemasProbe's adoptions through the AssistantSchemas macros, keeping the 165 schemas those
// macros offer with Xcode 26.6 and 27.2. Xcode reads each schema from the macro's attribute here.
import AppIntents

import CoreLocation
import Foundation
import GeoToolbox
import LinkPresentation
import UniformTypeIdentifiers
// Only the device SDK has VisualIntelligence, so regen.py builds this probe for a device.
import VisualIntelligence

func sample<T>() -> T { fatalError() }

@available(iOS 27.0, *)
@AssistantIntent(schema: .assistant.activate)
struct SActivateAssistantIntent: AppIntent {
    static let supportedModes: IntentModes = .foreground
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@UnionValue
enum SOwner {
    case person(IntentPerson)
    case name(String)
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Owner"
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .books.audiobook)
struct SAudiobookEntity: IndexedEntity {
    static let defaultQuery = SAudiobookEntityQuery()
    var id: String
    var title: String?
    var seriesTitle: String?
    var author: String?
    var genre: String?
    var purchaseDate: Date?
    var url: URL?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "AudiobookEntity") }
}

@available(iOS 27.0, *)
struct SAudiobookEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SAudiobookEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .books.book)
struct SBookEntity: IndexedEntity {
    static let defaultQuery = SBookEntityQuery()
    var id: String
    var title: String?
    var seriesTitle: String?
    var author: String?
    var genre: String?
    var purchaseDate: Date?
    var url: URL?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "BookEntity") }
}

@available(iOS 27.0, *)
struct SBookEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SBookEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.contentType)
enum SBookContentType: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookContentType: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.font)
enum SBookFont: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookFont: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.fontSize)
enum SBookFontSize: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookFontSize: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.navigationDirection)
enum SBookNavigationDirection: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookNavigationDirection: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.navigatePage)
struct SNavigateBookPageIntent: AppIntent {
    var direction: SBookNavigationDirection
    var target: SBookEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.openBook)
struct SOpenBookIntent: OpenIntent {
    var target: SBookEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.pageNavigationSetting)
enum SBookPageNavigationSetting: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookPageNavigationSetting: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.playAudiobook)
struct SPlayAudiobookIntent: AudioPlaybackIntent {
    var target: SAudiobookEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.relativeCharacterSpacingChange)
enum SBookRelativeCharacterSpacingChange: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookRelativeCharacterSpacingChange: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.relativeFontChange)
enum SBookRelativeFontChange: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookRelativeFontChange: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.relativeLineSpacingChange)
enum SBookRelativeLineSpacingChange: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookRelativeLineSpacingChange: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.relativeWordSpacingChange)
enum SBookRelativeWordSpacingChange: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookRelativeWordSpacingChange: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.search)
struct SSearchLibraryIntent: ShowInAppSearchResultsIntent {
    var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .books.theme)
enum SBookTheme: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SBookTheme: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .books.settings)
struct SBookSettingsEntity: IndexedEntity {
    static let defaultQuery = SBookSettingsEntityQuery()
    var id: String
    var font: SBookFont
    var fontSize: SBookFontSize
    var theme: SBookTheme
    var pageNavigationSetting: SBookPageNavigationSetting
    var isTextJustified: Bool
    var isAllowMultipleColumns: Bool
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "BookSettingsEntity") }
}

@available(iOS 27.0, *)
struct SBookSettingsEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SBookSettingsEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.updateCharacterSpacing)
struct SUpdateCharacterSpacingIntent: AppIntent {
    var target: SBookSettingsEntity
    var changeOperation: SBookRelativeCharacterSpacingChange
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.updateFontSize)
struct SUpdateBookFontSizeIntent: AppIntent {
    var target: SBookSettingsEntity
    var changeOperation: SBookRelativeFontChange
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.updateLineSpacing)
struct SUpdateBookLineSpacingIntent: AppIntent {
    var target: SBookSettingsEntity
    var changeOperation: SBookRelativeLineSpacingChange
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.updateSettings)
struct SUpdateBookSettingsIntent: AppIntent {
    var target: SBookSettingsEntity
    var font: SBookFont?
    var theme: SBookTheme?
    var pageNavigationSetting: SBookPageNavigationSetting?
    var isTextJustified: Bool?
    var isAllowMultipleColumns: Bool?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .books.updateWordSpacing)
struct SUpdateWordSpacingIntent: AppIntent {
    var target: SBookSettingsEntity
    var changeOperation: SBookRelativeWordSpacingChange
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .browser.bookmark)
struct SBookmarkEntity: IndexedEntity {
    static let defaultQuery = SBookmarkEntityQuery()
    var id: String
    var name: String
    var url: URL
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "BookmarkEntity") }
}

@available(iOS 27.0, *)
struct SBookmarkEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SBookmarkEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .browser.tab)
struct STabEntity: IndexedEntity {
    static let defaultQuery = STabEntityQuery()
    var id: String
    var name: String
    var url: URL?
    var isPrivate: Bool
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "TabEntity") }
}

@available(iOS 27.0, *)
struct STabEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [STabEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.bookmarkTab)
struct SBookmarkTabIntent: AppIntent {
    var tab: STabEntity
    var name: String?
    func perform() async throws -> some ReturnsValue<SBookmarkEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.bookmarkURL)
struct SBookmarkURLIntent: AppIntent {
    var url: URL
    var name: String?
    func perform() async throws -> some ReturnsValue<SBookmarkEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .browser.clearHistoryTimeFrame)
enum SClearHistoryTimeFrameEnum: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SClearHistoryTimeFrameEnum: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.clearHistory)
struct SClearHistoryIntent: AppIntent {
    var timeFrame: SClearHistoryTimeFrameEnum
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.closeTabs)
struct SCloseTabsIntent: AppIntent {
    var target: [STabEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .browser.window)
struct SWindowEntity: IndexedEntity {
    static let defaultQuery = SWindowEntityQuery()
    var id: String
    var tabs: [STabEntity]
    var isPrivate: Bool
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "WindowEntity") }
}

@available(iOS 27.0, *)
struct SWindowEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SWindowEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.closeWindows)
struct SCloseWindowsIntent: AppIntent {
    var target: [SWindowEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.createTab)
struct SCreateTabIntent: AppIntent {
    var url: URL?
    var isPrivate: Bool
    func perform() async throws -> some ReturnsValue<STabEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.createWindow)
struct SCreateWindowIntent: AppIntent {
    var isPrivate: Bool
    func perform() async throws -> some ReturnsValue<SWindowEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.deleteBookmarks)
struct SDeleteBookmarksIntent: DeleteIntent {
    var entities: [SBookmarkEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.findOnPage)
struct SFindOnPageIntent: AppIntent {
    var searchPhrase: String
    var tab: STabEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.openBookmark)
struct SOpenBookmarkIntent: OpenIntent {
    var target: SBookmarkEntity
    var tab: STabEntity?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.openURLInTab)
struct SLoadURLInTabIntent: AppIntent {
    var url: URL
    var tab: STabEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.search)
struct SSearchWebIntent: ShowInAppSearchResultsIntent {
    var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .browser.switchTab)
struct SSwitchToTabIntent: OpenIntent {
    var target: STabEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@UnionValue
enum SEventLocation {
    case place(PlaceDescriptor)
    case address(String)
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "EventLocation"
}

@available(iOS 27.0, *)
@UnionValue
enum SEventAlarm {
    case duration(Measurement<UnitDuration>)
    case date(Date)
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "EventAlarm"
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .camera.captureDevice)
enum SCaptureDevice: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SCaptureDevice: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .camera.captureDuration)
enum SCaptureDuration: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SCaptureDuration: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .camera.captureMode)
enum SCaptureMode: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SCaptureMode: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .camera.openInCaptureMode)
struct SNavigateToCaptureModeIntent: OpenIntent {
    var target: SCaptureMode
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .camera.setDevice)
struct SSetActiveDeviceIntent: AppIntent {
    var device: SCaptureDevice
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .camera.startCapture)
struct SStartCameraCaptureIntent: AppIntent {
    var captureMode: SCaptureMode
    var device: SCaptureDevice?
    var timerDuration: SCaptureDuration?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .camera.stopCapture)
struct SStopCaptureIntent: AppIntent {
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .camera.switchDevice)
struct SFlipCameraIntent: AppIntent {
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .files.file)
struct SFileEntity: FileEntity, IndexedEntity {
    static let defaultQuery = SFileEntityQuery()
    static let supportedContentTypes: [UTType] = [.data]
    var id: FileEntityIdentifier
    var creationDate: Date?
    var fileModificationDate: Date?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "FileEntity") }
}

@available(iOS 27.0, *)
struct SFileEntityQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [SFileEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .files.createFolder)
struct SCreateFolderIntent: AppIntent {
    var fileName: String?
    var target: SFileEntity
    func perform() async throws -> some ReturnsValue<SFileEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .files.deleteFiles)
struct SDeleteFilesIntent: DeleteIntent {
    var entities: [SFileEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .files.moveFiles)
struct SMoveFilesIntent: AppIntent {
    var entities: [SFileEntity]
    var destinationFolder: SFileEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .files.openFile)
struct SOpenFileIntent: OpenIntent {
    var target: SFileEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .files.renameFile)
struct SRenameFileIntent: AppIntent {
    var target: SFileEntity
    var newName: String
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .journal.createAudioEntry)
struct SCreateJournalAudioEntryIntent: AudioPlaybackIntent {
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .journal.entry)
struct SJournalEntity: IndexedEntity {
    static let defaultQuery = SJournalEntityQuery()
    var id: String
    var title: String?
    var message: AttributedString?
    var mediaItems: [IntentFile]
    var entryDate: Date?
    var location: PlaceDescriptor?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "JournalEntity") }
}

@available(iOS 27.0, *)
struct SJournalEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SJournalEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .journal.createEntry)
struct SCreateJournalEntryIntent: AppIntent {
    var message: AttributedString
    var title: String?
    var location: PlaceDescriptor?
    var mediaItems: [IntentFile]
    var entryDate: Date?
    func perform() async throws -> some ReturnsValue<SJournalEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .journal.deleteEntry)
struct SDeleteJournalEntryIntent: DeleteIntent {
    var entities: [SJournalEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .journal.search)
struct SSearchJournalEntriesIntent: ShowInAppSearchResultsIntent {
    var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .journal.updateEntry)
struct SUpdateJournalEntryIntent: AppIntent {
    var target: SJournalEntity
    var title: String?
    var message: AttributedString?
    var mediaItems: [IntentFile]?
    var entryDate: Date?
    var location: PlaceDescriptor?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .mail.account)
struct SMailAccountEntity: IndexedEntity {
    static let defaultQuery = SMailAccountEntityQuery()
    var id: String
    var name: String
    var emailAddress: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "MailAccountEntity") }
}

@available(iOS 27.0, *)
struct SMailAccountEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SMailAccountEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .mail.mailbox)
struct SMailboxEntity: IndexedEntity {
    static let defaultQuery = SMailboxEntityQuery()
    var id: String
    var name: String
    var account: SMailAccountEntity
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "MailboxEntity") }
}

@available(iOS 27.0, *)
struct SMailboxEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SMailboxEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .mail.draft)
struct SMailDraftEntity: IndexedEntity {
    static let defaultQuery = SMailDraftEntityQuery()
    var id: String
    var to: [IntentPerson]
    var cc: [IntentPerson]
    var bcc: [IntentPerson]
    var subject: String?
    var body: AttributedString?
    var attachments: [IntentFile]
    var account: SMailAccountEntity
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "MailDraftEntity") }
}

@available(iOS 27.0, *)
struct SMailDraftEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SMailDraftEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .mail.createDraft)
struct SCreateDraftIntent: AppIntent {
    var body: AttributedString?
    var to: [IntentPerson]
    var subject: String?
    var cc: [IntentPerson]
    var bcc: [IntentPerson]
    var account: SMailAccountEntity?
    var attachments: [IntentFile]
    func perform() async throws -> some ReturnsValue<SMailDraftEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .mail.deleteDraft)
struct SDeleteDraftIntent: DeleteIntent {
    var entities: [SMailDraftEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .mail.saveDraft)
struct SSaveDraftIntent: AppIntent {
    var target: SMailDraftEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .mail.sendDraft)
struct SSendDraftIntent: AppIntent {
    var target: SMailDraftEntity
    var sendLaterDate: Date?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .mail.updateDraft)
struct SUpdateDraftIntent: AppIntent {
    var target: SMailDraftEntity
    var to: [IntentPerson]?
    var cc: [IntentPerson]?
    var bcc: [IntentPerson]?
    var subject: String?
    var body: AttributedString?
    var account: SMailAccountEntity?
    var attachments: [IntentFile]?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .photos.assetType)
enum SPhotoAssetType: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SPhotoAssetType: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .photos.filterType)
enum SPhotoFilterEffectType: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SPhotoFilterEffectType: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .photos.asset)
struct SPhotoEntity: IndexedEntity {
    static let defaultQuery = SPhotoEntityQuery()
    var id: String
    var creationDate: Date?
    var location: PlaceDescriptor?
    var assetType: SPhotoAssetType?
    var isFavorite: Bool
    var isHidden: Bool
    var hasSuggestedEdits: Bool
    var aperture: Double?
    var exposure: Double?
    var saturation: Double?
    var warmth: Double?
    var filter: SPhotoFilterEffectType?
    var isPortraitModeEnabled: Bool?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PhotoEntity") }
}

@available(iOS 27.0, *)
struct SPhotoEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPhotoEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .photos.albumType)
enum SPhotoAlbumType: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SPhotoAlbumType: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .photos.album)
struct SPhotoAlbumEntity: IndexedEntity {
    static let defaultQuery = SPhotoAlbumEntityQuery()
    var id: String
    var name: String
    var creationDate: Date?
    var albumType: SPhotoAlbumType
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PhotoAlbumEntity") }
}

@available(iOS 27.0, *)
struct SPhotoAlbumEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPhotoAlbumEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.addAssetsToAlbum)
struct SAddMediaAssetsToAlbumIntent: AppIntent {
    var assets: [SPhotoEntity]
    var album: SPhotoAlbumEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.cleanupPhoto)
struct SCleanupMediaIntent: AppIntent {
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.copyEdits)
struct SCopyMediaEditsIntent: AppIntent {
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.createAlbum)
struct SCreateMediaAlbumIntent: AppIntent {
    var name: String
    func perform() async throws -> some ReturnsValue<SPhotoAlbumEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.createAssets)
struct SCreateMediaAssetsIntent: AppIntent {
    var files: [IntentFile]
    func perform() async throws -> some ReturnsValue<[SPhotoEntity]> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.crop)
struct SCropMediaIntent: AppIntent {
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.deleteAlbum)
struct SDeleteMediaAlbumIntent: DeleteIntent {
    var entities: [SPhotoAlbumEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.deleteAssets)
struct SDeleteMediaAssetsIntent: DeleteIntent {
    var entities: [SPhotoEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.duplicateAssets)
struct SDuplicateMediaAssetsIntent: AppIntent {
    var entities: [SPhotoEntity]
    func perform() async throws -> some ReturnsValue<[SPhotoEntity]> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.openAlbum)
struct SOpenMediaAlbumIntent: OpenIntent {
    var target: SPhotoAlbumEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.openAsset)
struct SOpenMediaAssetIntent: OpenIntent {
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.pasteEdits)
struct SPasteMediaEditsIntent: AppIntent {
    var target: [SPhotoEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.postToSharedAlbum)
struct SPostToSharedAlbumIntent: AppIntent {
    var sharedAlbum: SPhotoAlbumEntity
    var assets: [SPhotoEntity]?
    var files: [IntentFile]?
    var comment: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .photos.recognizedPerson)
struct SPhotoPersonEntity: IndexedEntity {
    static let defaultQuery = SPhotoPersonEntityQuery()
    var id: String
    var name: String
    var isFavorite: Bool
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PhotoPersonEntity") }
}

@available(iOS 27.0, *)
struct SPhotoPersonEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPhotoPersonEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.removeAssetsFromAlbum)
struct SRemoveMediaAssetsFromAlbumIntent: AppIntent {
    var assets: [SPhotoEntity]
    var album: SPhotoAlbumEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .photos.rotationDirection)
enum SPhotoRotationDirection: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SPhotoRotationDirection: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.search)
struct SSearchMediaIntent: ShowInAppSearchResultsIntent {
    var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setDepth)
struct SSetMediaApertureIntent: AppIntent {
    var target: SPhotoEntity
    var value: Double
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setExposure)
struct SSetMediaExposureIntent: AppIntent {
    var target: SPhotoEntity
    var value: Double
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setFilter)
struct SApplyMediaFilterIntent: AppIntent {
    var filterType: SPhotoFilterEffectType
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setRotation)
struct SRotateMediaIntent: AppIntent {
    var target: SPhotoEntity
    var direction: SPhotoRotationDirection
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setSaturation)
struct SSetMediaSaturationIntent: AppIntent {
    var target: SPhotoEntity
    var value: Double
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.setWarmth)
struct SSetMediaWarmthIntent: AppIntent {
    var target: SPhotoEntity
    var value: Double
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.straighten)
struct SStraightenMediaIntent: AppIntent {
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.toggleDepth)
struct SSetMediaDepthIntent: AppIntent {
    var isEnabled: Bool
    var target: SPhotoEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.toggleSuggestedEdits)
struct SEnhanceMediaIntent: AppIntent {
    var target: SPhotoEntity
    var isEnabled: Bool
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.updateAlbum)
struct SUpdateMediaAlbumIntent: AppIntent {
    var target: SPhotoAlbumEntity
    var name: String
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.updateAsset)
struct SUpdateMediaAssetIntent: AppIntent {
    var target: [SPhotoEntity]
    var name: String?
    var isHidden: Bool?
    var isFavorite: Bool?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .photos.updateRecognizedPerson)
struct SUpdateMediaPersonIntent: AppIntent {
    var target: SPhotoPersonEntity
    var isFavorite: Bool?
    var name: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .presentation.document)
struct SPresentationEntity: IndexedEntity {
    static let defaultQuery = SPresentationEntityQuery()
    var id: String
    var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PresentationEntity") }
}

@available(iOS 27.0, *)
struct SPresentationEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPresentationEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .presentation.slide)
struct SPresentationSlideEntity: IndexedEntity {
    static let defaultQuery = SPresentationSlideEntityQuery()
    var id: String
    var presentation: SPresentationEntity
    var slideIndex: Int?
    var title: String?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PresentationSlideEntity") }
}

@available(iOS 27.0, *)
struct SPresentationSlideEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPresentationSlideEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.addCommentToSlide)
struct SAddCommentToPresentationSlideIntent: AppIntent {
    var comment: String?
    var target: SPresentationSlideEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.addTextBoxToSlide)
struct SAddTextBoxToPresentationSlideIntent: AppIntent {
    var text: String
    var target: SPresentationSlideEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.addWebVideoToSlide)
struct SAddWebVideoToPresentationSlideIntent: AppIntent {
    var url: URL
    var target: SPresentationSlideEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .presentation.template)
struct SPresentationTemplateEntity: IndexedEntity {
    static let defaultQuery = SPresentationTemplateEntityQuery()
    var id: String
    var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "PresentationTemplateEntity") }
}

@available(iOS 27.0, *)
struct SPresentationTemplateEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SPresentationTemplateEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.create)
struct SCreatePresentationIntent: AppIntent {
    var template: SPresentationTemplateEntity?
    func perform() async throws -> some ReturnsValue<SPresentationEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.createSlide)
struct SCreatePresentationSlideIntent: AppIntent {
    var presentation: SPresentationEntity
    var slideLayout: String?
    func perform() async throws -> some ReturnsValue<SPresentationSlideEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.deleteSlide)
struct SDeletePresentationSlideIntent: DeleteIntent {
    var entities: [SPresentationSlideEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.open)
struct SOpenPresentationIntent: OpenIntent {
    var target: SPresentationEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.openSlide)
struct SOpenPresentationSlideIntent: OpenIntent {
    var target: SPresentationSlideEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.setSlideTitle)
struct SUpdatePresentationSlideIntent: AppIntent {
    var target: SPresentationSlideEntity
    var title: String
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.startPlayback)
struct SStartPlaybackPresentationIntent: AppIntent {
    var presentation: SPresentationEntity
    var target: SPresentationSlideEntity?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.stopPlayback)
struct SStopPlaybackPresentationIntent: AppIntent {
    var presentation: SPresentationEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .presentation.update)
struct SUpdatePresentationIntent: AppIntent {
    var target: SPresentationEntity
    var name: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .reader.page)
struct SReaderPageEntity: IndexedEntity {
    static let defaultQuery = SReaderPageEntityQuery()
    var id: String
    var label: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "ReaderPageEntity") }
}

@available(iOS 27.0, *)
struct SReaderPageEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SReaderPageEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.deletePages)
struct SReaderDeletePagesIntent: DeleteIntent {
    var entities: [SReaderPageEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .reader.documentKind)
enum SReaderDocumentKind: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SReaderDocumentKind: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .reader.document)
struct SReaderDocumentEntity: IndexedEntity {
    static let defaultQuery = SReaderDocumentEntityQuery()
    var id: String
    var title: String
    var kind: SReaderDocumentKind
    var width: Int?
    var height: Int?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "ReaderDocumentEntity") }
}

@available(iOS 27.0, *)
struct SReaderDocumentEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SReaderDocumentEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.enhanceDocuments)
struct SReaderEnhanceDocumentsIntent: AppIntent {
    var target: [SReaderDocumentEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.insertPages)
struct SReaderInsertPagesIntent: AppIntent {
    var files: [IntentFile]
    var isAfter: Bool
    var page: SReaderPageEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.openDocument)
struct SReaderOpenDocumentsIntent: AppIntent {
    var files: [IntentFile]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.openPage)
struct SReaderOpenPageIntent: OpenIntent {
    var target: SReaderPageEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.resizeDocuments)
struct SReaderResizeDocumentsIntent: AppIntent {
    var documents: [SReaderDocumentEntity]
    var width: Double?
    var height: Double?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.rotateDocuments)
struct SReaderRotateDocumentsIntent: AppIntent {
    var documents: [SReaderDocumentEntity]
    var isClockwise: Bool
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.rotatePages)
struct SReaderRotatePagesIntent: AppIntent {
    var pages: [SReaderPageEntity]
    var isClockwise: Bool
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .reader.searchDocuments)
struct SSearchReaderDocumentsIntent: AppIntent {
    var criteria: String
    var documents: [SReaderDocumentEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .spreadsheet.document)
struct SSpreadsheetEntity: IndexedEntity {
    static let defaultQuery = SSpreadsheetEntityQuery()
    var id: String
    var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "SpreadsheetEntity") }
}

@available(iOS 27.0, *)
struct SSpreadsheetEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SSpreadsheetEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .spreadsheet.sheet)
struct SSheetEntity: IndexedEntity {
    static let defaultQuery = SSheetEntityQuery()
    var id: String
    var name: String
    var sheetIndex: Int
    var spreadsheet: SSpreadsheetEntity
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "SheetEntity") }
}

@available(iOS 27.0, *)
struct SSheetEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SSheetEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.addCommentToSheet)
struct SAddCommentToSheetIntent: AppIntent {
    var comment: String?
    var target: SSheetEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.addTextBoxToSheet)
struct SAddTextboxToSheetIntent: AppIntent {
    var text: String
    var target: SSheetEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.addWebVideoToSheet)
struct SAddWebVideoToSheetIntent: AppIntent {
    var url: URL
    var target: SSheetEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .spreadsheet.template)
struct SSpreadsheetTemplateEntity: IndexedEntity {
    static let defaultQuery = SSpreadsheetTemplateEntityQuery()
    var id: String
    var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "SpreadsheetTemplateEntity") }
}

@available(iOS 27.0, *)
struct SSpreadsheetTemplateEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SSpreadsheetTemplateEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.create)
struct SCreateSpreadsheetIntent: AppIntent {
    var template: SSpreadsheetTemplateEntity?
    func perform() async throws -> some ReturnsValue<SSpreadsheetEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.createSheet)
struct SCreateSheetIntent: AppIntent {
    var spreadsheet: SSpreadsheetEntity
    func perform() async throws -> some ReturnsValue<SSheetEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.delete)
struct SDeleteSpreadsheetIntent: DeleteIntent {
    var entities: [SSpreadsheetEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.deleteSheet)
struct SDeleteSheetIntent: DeleteIntent {
    var entities: [SSheetEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.open)
struct SOpenSpreadsheetIntent: OpenIntent {
    var target: SSpreadsheetEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.openSheet)
struct SOpenSheetIntent: OpenIntent {
    var target: SSheetEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.update)
struct SUpdateSpreadsheetIntent: AppIntent {
    var target: SSpreadsheetEntity
    var name: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .spreadsheet.updateSheet)
struct SUpdateSheetIntent: AppIntent {
    var target: SSheetEntity
    var name: String?
    var position: Int?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
struct SAnyItem: IndexedEntity {
    static let defaultQuery = SAnyItemQuery()
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "AnyItem"
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "AnyItem") }
}

@available(iOS 27.0, *)
struct SAnyItemQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SAnyItem] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .system.search)
struct SShowInAppSearchResultsIntent: ShowInAppSearchResultsIntent {
    var criteria: StringSearchCriteria
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .visualIntelligence.semanticContentSearch)
struct SShowVisualSearchResultsInAppIntent: AppIntent {
    var semanticContent: SemanticContentDescriptor
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .whiteboard.board)
struct SCanvasEntity: IndexedEntity {
    static let defaultQuery = SCanvasEntityQuery()
    var id: String
    var title: String
    var creationDate: Date
    var lastModificationDate: Date
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "CanvasEntity") }
}

@available(iOS 27.0, *)
struct SCanvasEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SCanvasEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .whiteboard.color)
enum SCanvasColor: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SCanvasColor: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.createBoard)
struct SCreateCanvasBoardIntent: AppIntent {
    var title: String?
    func perform() async throws -> some ReturnsValue<SCanvasEntity> { .result(value: sample()) }
}

@available(iOS 27.0, *)
@AssistantEnum(schema: .whiteboard.itemType)
enum SCanvasItemType: String, AppEnum {
    case first, second
    static let caseDisplayRepresentations: [SCanvasItemType: DisplayRepresentation] = [.first: "first", .second: "second"]
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.createItem)
struct SCreateCanvasItemIntent: AppIntent {
    var target: SCanvasEntity
    var itemType: SCanvasItemType?
    var text: AttributedString?
    var mediaItems: [IntentFile]
    var url: URL?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.deleteBoard)
struct SDeleteCanvasBoardIntent: DeleteIntent {
    var entities: [SCanvasEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .whiteboard.item)
struct SCanvasItemEntity: IndexedEntity {
    static let defaultQuery = SCanvasItemEntityQuery()
    var id: String
    var type: SCanvasItemType
    var label: String?
    var x: Double
    var y: Double
    var width: Double?
    var height: Double?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "CanvasItemEntity") }
}

@available(iOS 27.0, *)
struct SCanvasItemEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SCanvasItemEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.deleteItem)
struct SDeleteCanvasItemIntent: DeleteIntent {
    var entities: [SCanvasItemEntity]
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.openBoard)
struct SOpenCanvasBoardIntent: OpenIntent {
    var target: SCanvasEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.updateBoard)
struct SUpdateCanvasBoardIntent: AppIntent {
    var target: SCanvasEntity
    var title: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .whiteboard.updateItem)
struct SUpdateCanvasItemIntent: AppIntent {
    var target: SCanvasItemEntity
    var color: SCanvasColor?
    var label: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .wordProcessor.document)
struct SWordProcessorDocumentEntity: IndexedEntity {
    static let defaultQuery = SWordProcessorDocumentEntityQuery()
    var id: String
    var name: String
    var creationDate: Date?
    var modificationDate: Date?
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "WordProcessorDocumentEntity") }
}

@available(iOS 27.0, *)
struct SWordProcessorDocumentEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SWordProcessorDocumentEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .wordProcessor.page)
struct SWordProcessorPageEntity: IndexedEntity {
    static let defaultQuery = SWordProcessorPageEntityQuery()
    var id: String
    var document: SWordProcessorDocumentEntity
    var pageIndex: Int
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "WordProcessorPageEntity") }
}

@available(iOS 27.0, *)
struct SWordProcessorPageEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SWordProcessorPageEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.addTextBoxToPage)
struct SAddTextBoxToWordProcessorPageIntent: AppIntent {
    var text: String
    var target: SWordProcessorPageEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.addWebVideoToPage)
struct SAddWebVideoToWordProcessorPageIntent: AppIntent {
    var url: URL
    var target: SWordProcessorPageEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantEntity(schema: .wordProcessor.template)
struct SWordProcessorDocumentTemplateEntity: IndexedEntity {
    static let defaultQuery = SWordProcessorDocumentTemplateEntityQuery()
    var id: String
    var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "WordProcessorDocumentTemplateEntity") }
}

@available(iOS 27.0, *)
struct SWordProcessorDocumentTemplateEntityQuery: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [SWordProcessorDocumentTemplateEntity] { [] }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.create)
struct SCreateWordProcessorDocumentIntent: AppIntent {
    var template: SWordProcessorDocumentTemplateEntity?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.createPage)
struct SCreateWordProcessorPageIntent: AppIntent {
    var target: SWordProcessorDocumentEntity
    var template: String?
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.open)
struct SOpenWordProcessorDocumentIntent: OpenIntent {
    var target: SWordProcessorDocumentEntity
    func perform() async throws -> some IntentResult { .result() }
}

@available(iOS 27.0, *)
@AssistantIntent(schema: .wordProcessor.openPage)
struct SOpenWordProcessorPageIntent: OpenIntent {
    var target: SWordProcessorPageEntity
    func perform() async throws -> some IntentResult { .result() }
}
