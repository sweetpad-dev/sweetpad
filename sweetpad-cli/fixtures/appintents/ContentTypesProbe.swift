// Every UTType constant Xcode registers for a file entity, so the replay checks each constantIndex
// against Xcode's own numbering. Xcode 26 fails the build on the constants it does not know, so
// those build only with the Xcode 27 compiler. ContentTypesRejected covers the rejections.
import AppIntents
import UniformTypeIdentifiers

struct CommonContentTypes: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Common"
    static let defaultQuery = CommonContentTypesQuery()
    static let supportedContentTypes: [UTType] = [
        .item, .content, .compositeContent, .diskImage, .data, .directory, .resolvable,
        .symbolicLink, .executable, .mountPoint, .aliasFile, .urlBookmarkData, .url, .fileURL,
        .text, .plainText, .utf8PlainText, .utf16ExternalPlainText, .utf16PlainText,
        .delimitedText, .commaSeparatedText, .tabSeparatedText, .utf8TabSeparatedText, .rtf, .html,
        .xml, .yaml, .sourceCode, .assemblyLanguageSource, .cSource, .objectiveCSource,
        .swiftSource, .cPlusPlusSource, .objectiveCPlusPlusSource, .cHeader, .cPlusPlusHeader,
        .script, .appleScript, .osaScript, .osaScriptBundle, .javaScript, .shellScript,
        .perlScript, .pythonScript, .rubyScript, .phpScript, .makefile, .json, .propertyList,
        .xmlPropertyList, .binaryPropertyList, .pdf, .rtfd, .flatRTFD, .webArchive, .image, .jpeg,
        .tiff, .gif, .png, .icns, .bmp, .ico, .rawImage, .svg, .livePhoto, .heif, .heic, .webP,
        .threeDContent, .usd, .usdz, .realityFile, .sceneKitScene, .arReferenceObject,
        .audiovisualContent, .movie, .video, .audio, .quickTimeMovie, .mpeg, .mpeg2Video,
        .mpeg2TransportStream, .mp3, .mpeg4Movie, .mpeg4Audio, .appleProtectedMPEG4Audio,
        .appleProtectedMPEG4Video, .avi, .aiff, .wav, .midi, .playlist, .m3uPlaylist, .folder,
        .volume, .package, .bundle, .pluginBundle, .spotlightImporter, .quickLookGenerator,
        .xpcService, .framework, .application, .applicationBundle, .applicationExtension,
        .unixExecutable, .exe, .systemPreferencesPane, .archive, .gzip, .bz2, .zip, .appleArchive,
        .spreadsheet, .presentation, .database, .message, .contact, .vCard, .toDoItem,
        .calendarEvent, .emailMessage, .internetLocation, .internetShortcut, .font, .bookmark,
        .pkcs12, .x509Certificate, .epub, .log,
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Common") }
}

struct CommonContentTypesQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [CommonContentTypes] { [] }
}

struct ContentTypesIntent: AppIntent {
    static let title: LocalizedStringResource = "Content types"
    @Parameter(title: "Common") var common: CommonContentTypes
    func perform() async throws -> some IntentResult { .result() }
}

#if compiler(>=6.4)
struct NewerContentTypes: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Newer"
    static let defaultQuery = NewerContentTypesQuery()
    static let supportedContentTypes: [UTType] = [
        .css, .heics, .exr, .dng, .tarArchive, .ahap, .geoJSON, .linkPresentationMetadata,
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Newer") }
}

struct NewerContentTypesQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [NewerContentTypes] { [] }
}

@available(iOS 27.0, *)
struct LatestContentTypes: FileEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Latest"
    static let defaultQuery = LatestContentTypesQuery()
    static let supportedContentTypes: [UTType] = [
        .markdown,
    ]
    var id: FileEntityIdentifier
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "Latest") }
}

@available(iOS 27.0, *)
struct LatestContentTypesQuery: EntityQuery {
    func entities(for identifiers: [FileEntityIdentifier]) async throws -> [LatestContentTypes] { [] }
}

@available(iOS 27.0, *)
struct NewerContentTypesIntent: AppIntent {
    static let title: LocalizedStringResource = "Newer content types"
    @Parameter(title: "Newer") var newer: NewerContentTypes
    @Parameter(title: "Latest") var latest: LatestContentTypes
    func perform() async throws -> some IntentResult { .result() }
}
#endif
