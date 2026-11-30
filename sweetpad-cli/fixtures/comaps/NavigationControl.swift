import UIKit

@objc(MWMNavigationDashboardManager) @objcMembers
private final class DashboardOwner: NSObject {
    var navigationControlView: NavigationControl?
    func settingsButtonAction() {}
    func ttsButtonAction() {}
    func stopRoutingButtonAction() {}
}

@objc(MWMNavigationControlView) @objcMembers
private final class NavigationControl: UIView {
    var speedBackground, extendedView, activeTrackRecordingButton, mapPositionButton, progressView: UIView?
    var speedLabel, speedLegendLabel, speedWithLegendLabel, timeLabel: UILabel?
    var distanceLabel, distanceLegendLabel, distanceWithLegendLabel: UILabel?
    var trackRecordingButton, ttsButton, extendButton: UIButton?
    var timePageControl: UIPageControl?
    var routingProgress: NSLayoutConstraint?
    func toggleInfoAction() {}
    func extendAction() {}
    func trackRecordingAction() {}
}

@objc(MWMButton) private class MapButton: UIButton {}
@objc(MWMStopButton) private final class StopButton: MapButton {
    @objc var localizedText: String?
}

@available(iOS 17.0, *)
@MainActor func checkNavigationControl(_ nib: String, on parent: UIViewController) {
    let owner = DashboardOwner()
    let objects = UINib(nibName: nib, bundle: .main).instantiate(withOwner: owner)
    guard let view = objects.first as? NavigationControl, owner.navigationControlView === view,
          let speed = view.speedBackground,
          let width = speed.constraints.first(where: { $0.firstAttribute == .width && $0.secondItem == nil }) else {
        fatalError("Missing CoMaps speed panel or width constraint in \(nib)")
    }
    precondition(view.extendButton?.image(for: .normal) != nil, "Missing CoMaps menu icon in \(nib)")
    checkWidthVariants(width, of: speed, in: view, on: parent, nib: nib)
}
