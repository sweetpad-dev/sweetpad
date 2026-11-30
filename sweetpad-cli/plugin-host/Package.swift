// swift-tools-version: 6.1
import PackageDescription

let package = Package(
    name: "SweetPadPluginHost",
    dependencies: [
        // swift-6.4.2-RELEASE, matching sweetpad-lib/ci/linux-toolchain.json.
        .package(url: "https://github.com/swiftlang/swift-package-manager.git",
                 revision: "8054c59f07a9c8cc8e67b3ec57870710c7154854"),
    ],
    targets: [
        .executableTarget(name: "sweetpad-plugin-host", dependencies: [
            .product(name: "SwiftPMDataModel-auto", package: "swift-package-manager"),
        ]),
    ],
    swiftLanguageModes: [.v5]
)
