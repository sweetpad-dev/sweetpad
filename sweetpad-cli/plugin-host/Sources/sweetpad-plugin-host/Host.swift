import Foundation
import SweetPadSwiftPM

@main struct PluginHost {
    static func main() async {
        if CommandLine.arguments.dropFirst() == ["--version"] {
            print(PluginPlanner.version)
            return
        }
        do {
            let plan = try await PluginPlanner.plan(FileHandle.standardInput.readDataToEndOfFile())
            FileHandle.standardOutput.write(plan)
        } catch {
            FileHandle.standardError.write(Data("sweetpad-plugin-host: \(error)\n".utf8))
            exit(1)
        }
    }
}
