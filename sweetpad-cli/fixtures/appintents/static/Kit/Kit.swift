import AppIntents

public struct KitPackage: AppIntentsPackage {}

public struct KitIntent: AppIntent {
    public static let title: LocalizedStringResource = "Kit intent"
    @Parameter(title: "Name") public var name: String
    public init() {}
    public func perform() async throws -> some IntentResult { .result() }
}

public enum KitChoice: String, AppEnum {
    case one, two
    public static let typeDisplayRepresentation: TypeDisplayRepresentation = "Kit choice"
    public static let caseDisplayRepresentations: [KitChoice: DisplayRepresentation] = [.one: "One", .two: "Two"]
}

public struct KitItem: AppEntity {
    public static let typeDisplayRepresentation: TypeDisplayRepresentation = "Kit item"
    public static let defaultQuery = KitItemQuery()
    public var id: String
    public var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

public struct KitItemQuery: EntityQuery {
    public init() {}
    public func entities(for identifiers: [String]) async throws -> [KitItem] { [] }
}

public enum AAKitFirst: String, AppEnum {
    case a
    public static let typeDisplayRepresentation: TypeDisplayRepresentation = "First"
    public static let caseDisplayRepresentations: [AAKitFirst: DisplayRepresentation] = [.a: "A"]
}
