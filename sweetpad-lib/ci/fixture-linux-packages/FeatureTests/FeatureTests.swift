import Feature
import XCTest

/// Runs without the app.
final class FeatureTests: XCTestCase {
    /// `Bundle.module` can't find them here, with Xcode either: it looks in the
    /// main bundle, which is the test runner, and beside its own code.
    func testTheTestBundleHasTheResourcesItUsesThroughAFramework() throws {
        let tests = Bundle(for: Self.self)
        for (name, file) in [
            ("Resourceful_ResourceKit", "message"), ("Resourceful_ResourceCore", "core"),
        ] {
            let url = try XCTUnwrap(tests.url(forResource: name, withExtension: "bundle"), name)
            let bundle = try XCTUnwrap(Bundle(url: url), name)
            XCTAssertNotNil(bundle.url(forResource: file, withExtension: "txt"), file)
        }
    }
}
