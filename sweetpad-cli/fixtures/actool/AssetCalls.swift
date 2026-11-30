import SwiftUI
import UIKit

@MainActor func useGeneratedResources() {
    _ = UIImage(resource: .routeMarker)
    _ = Image(.routeMarker)
    _ = UIColor(resource: .mapAccent)
    _ = Color(.mapAccent)
}
