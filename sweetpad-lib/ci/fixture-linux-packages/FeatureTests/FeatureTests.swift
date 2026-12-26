import Feature
import XCTest

/// Runs without the app.
final class FeatureTests: XCTestCase {
    func testTheTestBundleHasTheResourcesItUsesThroughAFramework() {
        XCTAssertEqual(FeatureContent.text, "package resource")
        XCTAssertEqual(FeatureContent.localized, "Hello from a package")
        XCTAssertEqual(FeatureContent.coreText, "core resource")
        XCTAssertTrue(FeatureContent.hasColor)
    }
}
