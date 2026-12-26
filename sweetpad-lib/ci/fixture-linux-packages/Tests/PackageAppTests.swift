import Feature
import Kit
import XCTest

/// Hosted in the app, so these share its process.
final class PackageAppTests: XCTestCase {
    func testTheAppAndItsTestsShareOneCopyOfAProduct() {
        XCTAssertEqual(Registry.shared.entries, ["app"])
    }

    /// The app also links this module statically, through a product only it
    /// links, so the mark it made is in its own copy. Xcode builds it this way
    /// too.
    func testAModuleUnderAnotherProductKeepsItsOwnCopyAsInXcode() {
        XCTAssertEqual(Kit.coreMarks, [])
    }

    func testTheSharedProductFindsItsResources() {
        XCTAssertEqual(Kit.text, "kit resource")
    }

    func testTheAppHasTheResourcesItUsesThroughAFramework() {
        XCTAssertEqual(FeatureContent.text, "package resource")
        XCTAssertEqual(FeatureContent.localized, "Hello from a package")
        XCTAssertEqual(FeatureContent.coreText, "core resource")
        XCTAssertTrue(FeatureContent.hasColor)
    }

    func testTheBundlesAreInTheApp() {
        for name in ["Resourceful_ResourceKit", "Resourceful_ResourceCore", "Shared_Kit"] {
            XCTAssertNotNil(Bundle.main.url(forResource: name, withExtension: "bundle"), name)
        }
    }
}
