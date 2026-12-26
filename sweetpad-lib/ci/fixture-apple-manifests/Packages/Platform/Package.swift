// swift-tools-version:5.9
import PackageDescription
#if canImport(Darwin)
import Darwin
#endif

let package = Package(
    name: "Platform",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [.library(name: "PlatformKit", targets: ["PlatformKit"])],
    targets: [.target(name: "PlatformKit")]
)

#if canImport(Darwin) && !os(Linux)
precondition(getenv("PATH") != nil)
package.products.append(.library(name: "AppleExtras", targets: ["AppleExtras"]))
package.targets.append(
    .target(name: "AppleExtras", dependencies: ["PlatformKit"], resources: [.copy("extras.txt")]))
#endif
