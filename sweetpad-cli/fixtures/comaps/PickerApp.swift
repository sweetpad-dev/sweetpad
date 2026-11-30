import UIKit

// Supply the outlets, actions and style hook the real CoMaps XIB references.
@objc(MWMOpeningHoursTimeSelectorTableViewCell)
final class TimeSelectorCell: UITableViewCell {
    @IBOutlet var openTimePicker: UIDatePicker!
    @IBOutlet var closeTimePicker: UIDatePicker!
    var actions: [String] = []
    @objc func openValueChanged() { actions.append("open") }
    @objc func closeValueChanged() { actions.append("close") }
}

extension UIView {
    @objc var styleName: String {
        get { "" }
        set { }
    }
}

@available(iOS 17.0, *)
@MainActor func checkCoMapsResources(on controller: UIViewController) {
    let objects = UINib(nibName: "TimeSelector", bundle: .main).instantiate(withOwner: nil)
    guard let cell = objects.first as? TimeSelectorCell,
          let open = cell.openTimePicker, let close = cell.closeTimePicker else {
        fatalError("TimeSelector.nib did not connect both date-picker outlets")
    }
    precondition(open !== close && [open, close].allSatisfy {
        $0.datePickerMode == .time && $0.minuteInterval == 5 &&
        $0.preferredDatePickerStyle == .wheels && $0.locale?.identifier == "ru"
    }, "Date-picker settings differ from the XIB")
    open.sendActions(for: .valueChanged)
    close.sendActions(for: .valueChanged)
    precondition(cell.actions == ["open", "close"], "Date pickers called the wrong actions")
    checkCoMapsImages()

    for nib in ["XcodeNavigation", "LinuxNavigation"] { checkNavigationControl(nib, on: controller) }
    for name in ["ic_24px_manager", "ic_menu_question", "ic_search_mode_list"] {
        for scale: CGFloat in [1, 2, 3] { checkMirror(name, in: .main, scale: scale, on: controller) }
    }
    let xcode = resourceBundle("XcodeCoMaps")
    checkCoMapsAppearances(xcode: xcode)
    checkCoMapsPDFs(xcode: xcode)
    checkCustomSymbols(xcode: xcode, linuxWidget: resourceBundle("LinuxWidget"), xcodeWidget: resourceBundle("XcodeWidget"))
    print("CoMaps corpus passed")
}
