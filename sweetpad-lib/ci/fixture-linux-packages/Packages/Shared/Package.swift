// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Shared",
    platforms: [.iOS(.v18)],
    products: [
        .library(name: "Kit", targets: ["Kit"]),
        .library(name: "AppOnly", targets: ["AppOnly"]),
    ],
    targets: [
        .target(name: "KitCore"),
        .target(name: "Kit", dependencies: ["KitCore"], resources: [.process("kit.txt")]),
        .target(name: "AppOnly", dependencies: ["KitCore"]),
    ],
    swiftLanguageModes: [.v5]
)
