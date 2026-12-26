// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Resourceful",
    defaultLocalization: "en",
    platforms: [.iOS(.v18)],
    products: [.library(name: "ResourceKit", targets: ["ResourceKit"])],
    targets: [
        .target(name: "ResourceCore", resources: [.process("Resources")]),
        .target(name: "ResourceKit", dependencies: ["ResourceCore"], resources: [.process("Resources")]),
    ],
    swiftLanguageModes: [.v5]
)
