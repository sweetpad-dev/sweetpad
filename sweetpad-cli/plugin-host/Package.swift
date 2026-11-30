// swift-tools-version: 6.1
import PackageDescription

let package = Package(
    name: "SweetPadPluginHost",
    products: [
        .library(name: "SweetPadSwiftPM", type: .static, targets: ["SweetPadSwiftPM"]),
        .executable(name: "sweetpad-plugin-host", targets: ["sweetpad-plugin-host"]),
    ],
    dependencies: [
        // swift-6.4.2-RELEASE, matching sweetpad-lib/ci/linux-toolchain.json.
        .package(url: "https://github.com/swiftlang/swift-package-manager.git",
                 revision: "8054c59f07a9c8cc8e67b3ec57870710c7154854"),
    ],
    targets: [
        .target(name: "SweetPadSwiftPM", dependencies: [
            .product(name: "SwiftPMDataModel-auto", package: "swift-package-manager"),
        ]),
        .executableTarget(name: "sweetpad-plugin-host", dependencies: ["SweetPadSwiftPM"]),
    ],
    swiftLanguageModes: [.v5]
)
