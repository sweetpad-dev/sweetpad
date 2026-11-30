import Basics
import Foundation
import PackageModel
import SPMBuildCore

/// Swift Build's PIF representation of a custom task.
struct BuildTask: Encodable {
    let commandLine: [String]
    let environment: [[String]]
    let workingDirectory: AbsolutePath
    let executionDescription: String
    let inputFilePaths: [String]
    let outputFilePaths: [AbsolutePath]
    let enableSandboxing = "false"
    let preparesForIndexing = "true"
}

private struct Prebuild {
    let command: [String]
    let environment: [String: String]
    let directory, output: AbsolutePath
    let description: String
}

/// SwiftPM delivers these callbacks serially on the invocation's callback queue.
final class Commands: PluginInvocationDelegate {
    let directory, output: AbsolutePath
    let tools: [String: PluginTool]
    let toolchain: UserToolchain
    private let buildPaths: [String: String]
    var commands: [BuildTask] = []
    private var prebuilds: [Prebuild] = []
    var failed = false

    init(
        directory: AbsolutePath, output: AbsolutePath, tools: [String: PluginTool], toolchain: UserToolchain,
        hostSuffix: String
    ) {
        self.directory = directory
        self.output = output
        self.tools = tools
        self.toolchain = toolchain
        // The plugin API needs real URLs. Its build commands must follow Swift Build's
        // BUILD_DIR and CONFIGURATION overrides when the PIF is executed.
        self.buildPaths = tools.values.filter { $0.source == .built }.reduce(into: [:]) { paths, tool in
            paths[tool.path.pathString] = "${BUILD_DIR}/${CONFIGURATION}" + hostSuffix + "/" + tool.path.basename
        }
    }

    func pluginCompilationStarted(commandLine: [String], environment: [String: String]) {}
    func pluginCompilationEnded(result: PluginCompilationResult) {
        if !result.succeeded { log(result.compilerOutput) }
    }
    func pluginCompilationWasSkipped(cachedResult: PluginCompilationResult) {}
    func pluginEmittedProgress(_ message: String) { log(message) }
    func pluginEmittedOutput(_ data: Data) { FileHandle.standardError.write(data) }
    func pluginEmittedDiagnostic(_ diagnostic: Basics.Diagnostic) {
        log(diagnostic.description)
        if diagnostic.severity == .error { failed = true }
    }

    func pluginDefinedBuildCommand(
        displayName: String?, executable: AbsolutePath, arguments: [String],
        environment: [String: String], workingDirectory: AbsolutePath?,
        inputFiles: [AbsolutePath], outputFiles: [AbsolutePath]
    ) {
        var env = environment
        let host = ProcessInfo.processInfo.environment
        env["PATH"] = [env["PATH"], host["PATH"]].compactMap { $0 }.joined(separator: ":")
        env["LD_LIBRARY_PATH"] =
            ([env["LD_LIBRARY_PATH"]].compactMap { $0 } + toolchain.runtimeLibraryPaths.map(\.pathString)).joined(
                separator: ":")
        let inputs = Set([executable] + tools.values.map(\.path) + inputFiles).sorted()
        let buildPath = { (path: String) in self.buildPaths[path] ?? path }
        commands.append(
            BuildTask(
                commandLine: ([executable.pathString] + arguments).map(buildPath),
                environment: env.sorted { $0.key < $1.key }.map { [$0.key, $0.value] },
                workingDirectory: workingDirectory ?? directory,
                executionDescription: displayName ?? executable.basename,
                inputFilePaths: inputs.map { buildPath($0.pathString) }, outputFilePaths: outputFiles))
    }

    func pluginDefinedPrebuildCommand(
        displayName: String?, executable: AbsolutePath, arguments: [String],
        environment: [String: String], workingDirectory: AbsolutePath?,
        outputFilesDirectory: AbsolutePath
    ) -> Bool {
        // SwiftPM allows prebuilds to use vended executables. Source-built tools are produced by the build.
        if tools.values.contains(where: { $0.path == executable && $0.source == .built }) {
            log("Prebuild command cannot use source-built tool \(executable.basename)")
            failed = true
            return false
        }
        prebuilds.append(
            Prebuild(
                command: [executable.pathString] + arguments, environment: environment,
                directory: workingDirectory ?? directory, output: outputFilesDirectory,
                description: displayName ?? executable.basename))
        return true
    }

    func runPrebuilds() throws -> [AbsolutePath] {
        var files: [AbsolutePath] = []
        for prebuild in prebuilds {
            let command = try Sandbox.apply(
                command: prebuild.command, fileSystem: localFileSystem,
                strictness: .writableTemporaryDirectory, writableDirectories: [output])
            let process = Process()
            process.executableURL = URL(fileURLWithPath: command[0])
            process.arguments = Array(command.dropFirst())
            process.currentDirectoryURL = URL(fileURLWithPath: prebuild.directory.pathString)
            process.environment = ProcessInfo.processInfo.environment.merging(prebuild.environment) { _, plugin in
                plugin
            }
            process.standardInput = FileHandle.nullDevice
            process.standardOutput = FileHandle.standardError
            process.standardError = FileHandle.standardError
            try process.run()
            process.waitUntilExit()
            guard process.terminationStatus == 0 else {
                throw HostError("\(prebuild.description) exited with status \(process.terminationStatus)")
            }
            if localFileSystem.exists(prebuild.output) {
                files += try localFileSystem.getDirectoryContents(prebuild.output).sorted().map {
                    prebuild.output.appending(component: $0)
                }
            }
        }
        return files
    }
}
