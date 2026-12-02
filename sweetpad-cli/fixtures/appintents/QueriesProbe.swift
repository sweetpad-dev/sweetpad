// String and property queries, their comparators and sorting, and find-intent descriptions.
import AppIntents
import Foundation

struct Book: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Book"
    static let defaultQuery = BookQuery()
    var id: String
    @Property(title: "Title") var title: String
    @Property(title: "Pages") var pages: Int
    @Property(title: "Rating") var rating: Double?
    @Property(title: "Published") var published: Date
    @Property(title: "Read") var isRead: Bool
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct BookQuery: EntityPropertyQuery {
    nonisolated(unsafe) static let properties = QueryProperties {
        Property(\Book.$title) {
            EqualToComparator { $0 }
            NotEqualToComparator { $0 }
            ContainsComparator { $0 }
            HasPrefixComparator { $0 }
            HasSuffixComparator { $0 }
        }
        Property(\Book.$pages) {
            LessThanComparator { "\($0)" }
            GreaterThanComparator { "\($0)" }
            LessThanOrEqualToComparator { "\($0)" }
            GreaterThanOrEqualToComparator { "\($0)" }
            IsBetweenComparator { "\($0)-\($1)" }
        }
        Property(\Book.$rating) {
            EqualToComparator { "\(String(describing: $0))" }
            GreaterThanComparator { "\($0)" }
        }
        Property(\Book.$published) {
            IsBetweenComparator { "\($0)-\($1)" }
            LessThanComparator { "\($0)" }
        }
        Property(\Book.$isRead) {
            EqualToComparator { "\($0)" }
        }
    }
    nonisolated(unsafe) static let sortingOptions = SortingOptions {
        SortableBy(\Book.$title)
        SortableBy(\Book.$pages)
        SortableBy(\Book.$published)
    }
    func entities(for identifiers: [String]) async throws -> [Book] { [] }
    func entities(matching comparators: [String], mode: ComparatorMode, sortedBy: [Sort<Book>], limit: Int?) async throws -> [Book] { [] }
}

struct Author: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Author"
    static let defaultQuery = AuthorQuery()
    var id: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct AuthorQuery: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [Author] { [] }
    func entities(matching string: String) async throws -> [Author] { [] }
}

struct Shelf: AppEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Shelf"
    static let defaultQuery = ShelfQuery()
    var id: String
    @Property(title: "Name") var name: String
    var displayRepresentation: DisplayRepresentation { DisplayRepresentation(title: "\(id)") }
}

struct ShelfQuery: EntityPropertyQuery, EntityStringQuery, EnumerableEntityQuery {
    static let findIntentDescription: IntentDescription? = IntentDescription("Find shelves", categoryName: "Library")
    nonisolated(unsafe) static let properties = QueryProperties {
        Property(\Shelf.$name) {
            EqualToComparator { $0 }
        }
    }
    nonisolated(unsafe) static let sortingOptions = SortingOptions {}
    func entities(for identifiers: [String]) async throws -> [Shelf] { [] }
    func entities(matching string: String) async throws -> [Shelf] { [] }
    func allEntities() async throws -> [Shelf] { [] }
    func entities(matching comparators: [String], mode: ComparatorMode, sortedBy: [Sort<Shelf>], limit: Int?) async throws -> [Shelf] { [] }
}

struct BookSearch: EntityStringQuery {
    func entities(for identifiers: [String]) async throws -> [Book] { [] }
    func entities(matching string: String) async throws -> [Book] { [] }
}

struct AuthorList: EntityQuery {
    func entities(for identifiers: [String]) async throws -> [Author] { [] }
}

struct QueriesIntent: AppIntent {
    static let title: LocalizedStringResource = "Queries"
    static let description = IntentDescription("Find things", categoryName: "Library")
    @Parameter(title: "Book") var book: Book
    @Parameter(title: "Author") var author: Author
    @Parameter(title: "Shelf") var shelf: Shelf
    @Parameter(title: "Searched", query: BookSearch()) var searched: Book
    @Parameter(title: "Listed", query: AuthorList()) var listed: Author
    @Parameter(title: "Authors") var authors: [Author]
    func perform() async throws -> some IntentResult { .result() }
}
