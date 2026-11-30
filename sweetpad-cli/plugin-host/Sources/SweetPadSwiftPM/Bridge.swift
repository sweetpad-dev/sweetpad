import Foundation

public typealias SwiftPMReply = @convention(c) (UnsafeMutableRawPointer, Int32, UnsafePointer<UInt8>?, Int) -> Void

private func reply(_ data: Data, status: Int32, to completion: SwiftPMReply, context: UnsafeMutableRawPointer) {
    data.withUnsafeBytes { bytes in
        completion(context, status, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count)
    }
}

@_cdecl("sweetpad_swiftpm_version")
public func swiftPMVersion(_ context: UnsafeMutableRawPointer, _ completion: SwiftPMReply) {
    reply(Data(PluginPlanner.version.utf8), status: 0, to: completion, context: context)
}

@_cdecl("sweetpad_swiftpm_plan")
public func swiftPMPlan(
    _ bytes: UnsafePointer<UInt8>, _ count: Int, _ context: UnsafeMutableRawPointer,
    _ completion: @escaping SwiftPMReply
) {
    // Rust can release its input as soon as the call returns.
    let input = Data(bytes: bytes, count: count)
    Task {
        do {
            let plan = try await PluginPlanner.plan(input)
            reply(plan, status: 0, to: completion, context: context)
        } catch {
            reply(Data(String(describing: error).utf8), status: 1, to: completion, context: context)
        }
    }
}
