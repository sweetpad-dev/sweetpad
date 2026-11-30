import Basics
import Foundation
import PackageGraph
import PackageLoading
import PackageModel
import SPMBuildCore
import Workspace

struct HostError: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

func log(_ message: String) {
    FileHandle.standardError.write(Data((message + "\n").utf8))
}

struct Attachment: Decodable {
    let package, product: String
    let builtTools: [String: String]

    func resolve(in graph: ModulesGraph, environment: BuildEnvironment, host: Triple, products: AbsolutePath)
        async throws
        -> (PluginModule, [String: PluginTool])
    {
        guard let owner = graph.package(for: .plain(package)),
            let product = owner.products.first(where: { $0.name == self.product && $0.type == .plugin }),
            let resolved = product.modules.first, let plugin = resolved.underlying as? PluginModule,
            case .buildTool = plugin.capability
        else {
            throw HostError("Missing build-tool plugin \(package)/\(product)")
        }
        // The PIF supplies the executable products Swift Build will build. SwiftPM picks the
        // host-compatible executables out of the resolved workspace's installed binary artifacts.
        let tools = try await resolved.preparePluginTools(
            fileSystem: localFileSystem, environment: environment, for: host
        ) {
            name, path in
            let moduleName = owner.modules.first(where: { $0.name == path.basename })?.c99name
            guard let executable = builtTools[name] ?? builtTools[moduleName ?? path.basename] else {
                throw HostError("Missing host tool product for \(name) in \(package)/\(self.product)")
            }
            return products.appending(component: executable)
        }
        return (plugin, tools)
    }
}

struct ProjectTarget: Decodable {
    let guid, name, kind, developmentRegion: String
    let directory, outputDirectory: AbsolutePath
    let sources, resources: [AbsolutePath]
    let plugins: [Attachment]

    func model(dependencies: [PackageIdentity]) throws -> (ResolvedPackage, ResolvedModule) {
        let identity = PackageIdentity.plain("sweetpad-project-" + outputDirectory.basename)
        let manifest = Manifest(
            displayName: name, packageIdentity: identity, path: directory.appending("Package.swift"),
            packageKind: .root(directory), packageLocation: directory.pathString,
            defaultLocalization: developmentRegion, platforms: [], version: nil, revision: nil,
            toolsVersion: .current, pkgConfig: nil, providers: nil, cLanguageStandard: nil,
            cxxLanguageStandard: nil, swiftLanguageVersions: nil, traits: [])
        let members = Sources(paths: sources, root: directory)
        let resources = resources.map { Resource(rule: .copy, path: $0) }
        guard let type = PackageModel.Module.Kind(rawValue: kind) else {
            throw HostError("Invalid target kind \(kind)")
        }
        let module: PackageModel.Module
        if !sources.isEmpty && !sources.contains(where: { $0.extension?.lowercased() == "swift" }) {
            module = try ClangModule(
                name: name, cLanguageStandard: nil, cxxLanguageStandard: nil, includeDir: directory,
                moduleMapType: .none, type: type, path: directory, sources: members,
                resources: resources, usesUnsafeFlags: false, implicit: false)
        } else {
            module = SwiftModule(
                name: name, type: type, path: directory, sources: members, resources: resources,
                packageAccess: false, usesUnsafeFlags: false, implicit: false)
        }
        let package = PackageModel.Package(
            identity: identity, manifest: manifest, path: directory, targets: [module],
            products: [], targetSearchPath: directory, testTargetSearchPath: directory)
        let versions = PlatformVersionProvider(implementation: .minimumDeploymentTargetDefault)
        let target = ResolvedModule(
            packageIdentity: identity, underlying: module, dependencies: [],
            defaultLocalization: developmentRegion, supportedPlatforms: [],
            platformConstraint: .all, platformVersionProvider: versions)
        return (
            ResolvedPackage(
                underlying: package, defaultLocalization: developmentRegion, supportedPlatforms: [],
                dependencies: dependencies, enabledTraits: nil, modules: [target], products: [],
                registryMetadata: nil, platformVersionProvider: versions), target
        )
    }
}

struct Request: Decodable {
    let workspace, resolvedPackages, hostProducts, toolchainBin: AbsolutePath
    let configuration, platform: String
    let targets: [ProjectTarget]

    func plan() async throws -> [String: TargetPlan] {
        let diagnostics = ObservabilitySystem { _, diagnostic in
            if diagnostic.severity == .error || diagnostic.severity == .warning { log(diagnostic.description) }
        }.topScope
        let toolchain = try UserToolchain(swiftSDK: .hostSwiftSDK(toolchainBin), observabilityScope: diagnostics)
        var location = try Workspace.Location(forRootPackage: workspace, fileSystem: localFileSystem)
        location.scratchDirectory = resolvedPackages
        let workspaceModel = try Workspace(
            fileSystem: localFileSystem, location: location, customHostToolchain: toolchain)
        // The CLI has already resolved this workspace and installed its binary artifacts.
        let graph = try await workspaceModel.loadPackageGraph(
            rootInput: .init(packages: [workspace]),
            forceResolvedVersions: localFileSystem.exists(location.resolvedVersionsFile),
            observabilityScope: diagnostics)
        guard !diagnostics.errorsReportedInAnyScope else { throw HostError("Could not load resolved plugin packages") }

        let runner = DefaultPluginScriptRunner(
            fileSystem: localFileSystem, cacheDir: resolvedPackages.appending(components: "plugins", "cache"),
            toolchain: toolchain)
        let destination: PackageModel.Platform
        switch platform {
        case "iOS": destination = .iOS
        case "watchOS": destination = .watchOS
        case "tvOS": destination = .tvOS
        case "visionOS": destination = .visionOS
        case "macOS": destination = .macOS
        case "DriverKit": destination = .driverKit
        default: throw HostError("Unsupported plugin destination \(platform)")
        }
        let environment = BuildEnvironment(
            platform: destination, configuration: configuration.lowercased() == "release" ? .release : .debug)
        let hostSuffix = "-linux-\(runner.hostTriple.archName)"
        let dependencies = graph.rootPackages.flatMap(\.dependencies)
        var result: [String: TargetPlan] = [:]
        for target in targets {
            let (package, module) = try target.model(dependencies: dependencies)
            var packages = graph.packages
            packages.insert(package)
            let projectGraph = try ModulesGraph(
                rootPackages: [package], packages: packages,
                dependencies: graph.requiredDependencies, binaryArtifacts: graph.binaryArtifacts)
            var plan = TargetPlan()
            for attachment in target.plugins {
                let (plugin, tools) = try await attachment.resolve(
                    in: graph, environment: environment,
                    host: runner.hostTriple, products: hostProducts)
                let output = target.outputDirectory.appending(components: attachment.package, plugin.name)
                let delegate = Commands(
                    directory: target.directory, output: output, tools: tools,
                    toolchain: toolchain, hostSuffix: hostSuffix)
                let success = try await plugin.invoke(
                    action: .createBuildToolCommands(
                        package: package, target: module, pluginGeneratedSources: plan.sources,
                        pluginGeneratedResources: plan.resources),
                    buildEnvironment: environment, workers: UInt32(ProcessInfo.processInfo.activeProcessorCount),
                    scriptRunner: runner, workingDirectory: target.directory, outputDirectory: output,
                    toolSearchDirectories: [toolchainBin], accessibleTools: tools, writableDirectories: [output],
                    readOnlyDirectories: [target.directory], allowNetworkConnections: [], pkgConfigDirectories: [],
                    sdkRootPath: nil, fileSystem: localFileSystem, modulesGraph: projectGraph,
                    observabilityScope: diagnostics, callbackQueue: DispatchQueue(label: "swiftpm.plugin"),
                    delegate: delegate)
                guard success && !delegate.failed && !diagnostics.errorsReportedInAnyScope else {
                    throw HostError("Plugin \(plugin.name) failed while planning \(target.name)")
                }
                let outputs = try delegate.runPrebuilds() + delegate.commands.flatMap(\.outputFilePaths)
                let files = TargetSourcesBuilder.computeContents(
                    for: outputs, toolsVersion: package.manifest.toolsVersion,
                    additionalFileRules: FileRuleDescription.xcbuildFileTypes + [
                        .init(rule: .compile, toolsVersion: .v5_5, fileTypes: ["docc"])
                    ],
                    defaultLocalization: target.developmentRegion, module: module.underlying,
                    observabilityScope: diagnostics)
                plan.commands += delegate.commands
                plan.sources += files.sources
                plan.resources += files.resources.keys.sorted()
            }
            guard !diagnostics.errorsReportedInAnyScope else {
                throw HostError("Invalid generated files for \(target.name)")
            }
            result[target.guid] = plan
        }
        return result
    }
}

struct TargetPlan: Encodable {
    var commands: [BuildTask] = []
    var sources: [AbsolutePath] = []
    var resources: [AbsolutePath] = []
}

@main struct PluginHost {
    static func main() async {
        if CommandLine.arguments.dropFirst() == ["--version"] {
            print(SwiftVersion.current.displayString)
            return
        }
        do {
            let request = try JSONDecoder().decode(Request.self, from: FileHandle.standardInput.readDataToEndOfFile())
            let plan = try await request.plan()
            FileHandle.standardOutput.write(try JSONEncoder().encode(plan))
        } catch {
            log("sweetpad-plugin-host: \(error)")
            exit(1)
        }
    }
}
