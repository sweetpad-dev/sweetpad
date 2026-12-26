import Foundation
import PackagePlugin

@main
struct GenPlugin: BuildToolPlugin {
    func createBuildCommands(context: PluginContext, target: Target) throws -> [Command] {
        generate(into: context.pluginWorkDirectoryURL, with: try context.tool(named: "GenTool").url)
    }
}

func generate(into folder: URL, with tool: URL) -> [Command] {
    let source = folder.appending(path: "Generated.swift")
    return [
        .buildCommand(
            displayName: "Generate greeting", executable: tool, arguments: [source.path],
            outputFiles: [source])
    ]
}

#if canImport(XcodeProjectPlugin)
import XcodeProjectPlugin

extension GenPlugin: XcodeBuildToolPlugin {
    func createBuildCommands(context: XcodePluginContext, target: XcodeTarget) throws -> [Command] {
        generate(into: context.pluginWorkDirectoryURL, with: try context.tool(named: "GenTool").url)
    }
}
#endif
