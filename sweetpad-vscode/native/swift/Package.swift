// swift-tools-version: 5.9

import PackageDescription

// The addon's Swift parser: Apple's SwiftSyntax behind one C function. `../build.rs` builds it
// and links it into the addon.
let package = Package(
  name: "SwiftSource",
  platforms: [.macOS(.v11)],
  products: [
    .library(name: "SwiftSource", type: .static, targets: ["SwiftSource"])
  ],
  dependencies: [
    .package(url: "https://github.com/swiftlang/swift-syntax.git", exact: "604.0.0")
  ],
  targets: [
    .target(
      name: "SwiftSource",
      dependencies: [
        .product(name: "SwiftParser", package: "swift-syntax"),
        .product(name: "SwiftSyntax", package: "swift-syntax"),
      ]
    )
  ]
)
