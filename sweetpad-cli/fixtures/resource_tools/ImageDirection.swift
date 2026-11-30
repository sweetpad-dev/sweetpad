import UIKit

private let maskSide = 64

@available(iOS 17.0, *)
@MainActor private func mask(_ name: String, in bundle: Bundle, rtl: Bool, scale: CGFloat = 1, on controller: UIViewController) -> [UInt8] {
    controller.traitOverrides.layoutDirection = rtl ? .rightToLeft : .leftToRight
    let box = UIView(frame: CGRect(x: 0, y: 0, width: maskSide, height: maskSide))
    box.semanticContentAttribute = rtl ? .forceRightToLeft : .forceLeftToRight
    controller.view.addSubview(box)
    defer { box.removeFromSuperview() }
    let view = UIImageView(frame: box.bounds)
    view.semanticContentAttribute = box.semanticContentAttribute
    view.tintColor = .black
    box.addSubview(view)
    view.traitOverrides.displayScale = scale
    view.traitOverrides.userInterfaceStyle = .light
    view.updateTraitsIfNeeded()
    precondition(view.traitCollection.displayScale == scale,
                 "\(name) source scale \(scale), image view scale \(view.traitCollection.displayScale)")
    let traits = view.traitCollection.modifyingTraits {
        $0.layoutDirection = rtl ? .rightToLeft : .leftToRight
        $0.displayScale = scale
        $0.userInterfaceStyle = .light
    }
    guard let image = UIImage(named: name, in: bundle, compatibleWith: traits) else {
        fatalError("Missing \(name) in \(bundle.bundleURL.lastPathComponent)")
    }
    view.image = image
    box.layoutIfNeeded()
    precondition(view.effectiveUserInterfaceLayoutDirection == (rtl ? .rightToLeft : .leftToRight))
    let context = CGContext(data: nil, width: maskSide, height: maskSide, bitsPerComponent: 8, bytesPerRow: maskSide * 4,
                            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.clear(box.bounds)
    box.layer.render(in: context)
    let pixels = context.data!.assumingMemoryBound(to: UInt8.self)
    let alpha = (0..<(maskSide * maskSide)).map { pixels[$0 * 4 + 3] }
    precondition(alpha.contains(0) && alpha.contains { $0 > 0 }, "\(name) rendered an empty or solid mask")
    return alpha
}

private func mirror(_ alpha: [UInt8]) -> [UInt8] {
    return alpha.indices.map { alpha[($0 / maskSide) * maskSide + maskSide - 1 - $0 % maskSide] }
}

@available(iOS 17.0, *)
@MainActor func checkMirror(_ name: String, in bundle: Bundle, scale: CGFloat, on controller: UIViewController) {
    let ltr = mask(name, in: bundle, rtl: false, scale: scale, on: controller)
    let rtl = mask(name, in: bundle, rtl: true, scale: scale, on: controller)
    precondition(ltr != rtl && mirror(ltr) == rtl, "\(name) failed to mirror at \(scale)x in \(bundle.bundleURL.lastPathComponent)")
}

@available(iOS 17.0, *)
@MainActor func checkImageDirections(linux: Bundle, xcode: Bundle, on controller: UIViewController) {
    let explicitRight = mask("Pair", in: xcode, rtl: true, on: controller)
    for bundle in [xcode, linux] {
        let fixed = mask("Neutral", in: bundle, rtl: false, on: controller)
        precondition(fixed != mirror(fixed) && mask("Neutral", in: bundle, rtl: true, on: controller) == fixed)
        for name in ["Forward", "Vector", "Preserved"] {
            for scale: CGFloat in [1, 2, 3] { checkMirror(name, in: bundle, scale: scale, on: controller) }
        }
        checkMirror("Reverse", in: bundle, scale: 1, on: controller)
        precondition(mask("Forward", in: bundle, rtl: false, on: controller) == fixed, "Wrong LTR source orientation in \(bundle)")
        precondition(mask("Reverse", in: bundle, rtl: true, on: controller) == fixed, "Wrong RTL source orientation in \(bundle)")
        precondition(mask("Pair", in: bundle, rtl: false, on: controller) == fixed, "Wrong explicit LTR artwork in \(bundle)")
        precondition(explicitRight != fixed && explicitRight != mirror(fixed))
        precondition(mask("Pair", in: bundle, rtl: true, on: controller) == explicitRight, "Wrong explicit RTL artwork in \(bundle)")
    }
}
