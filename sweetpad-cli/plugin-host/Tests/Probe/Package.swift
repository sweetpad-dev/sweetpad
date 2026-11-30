// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "Probe",
    products: [.plugin(name: "Probe", targets: ["Probe"])],
    targets: [.plugin(name: "Probe", capability: .buildTool())]
)
