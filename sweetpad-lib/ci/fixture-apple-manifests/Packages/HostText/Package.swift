// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "HostText",
    products: [.library(name: "HostText", targets: ["HostText"])],
    targets: [.target(name: "HostText")]
)

#if os(Linux)
package.targets.append(.target(name: "LinuxText"))
package.targets[0].dependencies.append("LinuxText")
#endif
