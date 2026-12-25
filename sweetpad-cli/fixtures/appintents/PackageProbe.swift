import AppIntents

// Xcode writes an app's AppIntentsPackage to extract.packagedata.
struct ProbePackage: AppIntentsPackage {}

struct PackageProbeIntent: AppIntent {
    static let title: LocalizedStringResource = "Package"
    func perform() async throws -> some IntentResult { .result() }
}
