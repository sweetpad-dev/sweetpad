import Foundation
import PackagePlugin

@main
struct Probe: BuildToolPlugin {
    func createBuildCommands(context: PluginContext, target: Target) throws -> [Command] {
        let project = context.package.directoryURL
        guard let module = target as? SwiftSourceModuleTarget, module.kind == .test,
            module.directoryURL == project, module.name == "AppTests"
        else {
            Diagnostics.error("Expected the real AppTests target")
            return []
        }
        let sources = Set(module.sourceFiles.filter { $0.type == .source }.map(\.url.path))
        let resources = module.sourceFiles.filter { $0.type == .resource }.map(\.url.path)
        guard
            sources == [
                project.appending(path: "App/Shared.swift").path,
                project.deletingLastPathComponent().appending(path: "External.swift").path,
            ],
            resources == [project.appending(path: "App/en.lproj/Info.strings").path]
        else {
            Diagnostics.error("Unexpected target membership")
            return []
        }
        guard module.pluginGeneratedSources.map(\.lastPathComponent) == ["Generated.swift"],
            module.pluginGeneratedResources.map(\.lastPathComponent) == ["PluginInputs.txt"]
        else {
            Diagnostics.error("GenPlugin must run first")
            return []
        }

        let output = context.pluginWorkDirectoryURL.appending(path: "prebuild")
        return [
            .prebuildCommand(
                displayName: "Inspect AppTests",
                executable: URL(fileURLWithPath: "/bin/sh"),
                arguments: [
                    "-c", #"test ! -f fail-planning || exit 17; mkdir -p "$1"; echo "$CONTENT" > "$1/Prebuilt.swift""#,
                    "inspect", output.path,
                ],
                environment: ["CONTENT": "let prebuilt = 42"], outputFilesDirectory: output)
        ]
    }
}
