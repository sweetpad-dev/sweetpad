import UIKit

struct SymbolPixels {
    let width: Int
    let height: Int
    let rgba: [UInt8]

    @MainActor init(_ image: UIImage, scale: CGFloat) {
        let bounds = CGRect(x: 0, y: 0, width: ceil(image.size.width) + 4, height: ceil(image.size.height) + 4)
        let view = UIImageView(frame: bounds)
        view.contentMode = .center
        view.tintColor = UIColor(red: 0.85, green: 0.09, blue: 0.67, alpha: 1)
        view.image = image
        width = Int(bounds.width * scale)
        height = Int(bounds.height * scale)
        let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.scaleBy(x: scale, y: scale)
        view.layer.render(in: context)
        rgba = Array(UnsafeBufferPointer(start: context.data!.assumingMemoryBound(to: UInt8.self), count: width * height * 4))
    }

    func difference(from reference: Self, cached: Bool, fractional: Bool, generated: Bool) -> String? {
        guard width == reference.width && height == reference.height else { return "raster dimensions differ" }
        guard stride(from: 3, to: reference.rgba.count, by: 4).contains(where: { reference.rgba[$0] != 0 }) else {
            return "empty Xcode symbol"
        }
        if rgba == reference.rgba { return nil }
        let offsets = [-width - 1, -width, -width + 1, -1, 0, 1, width - 1, width, width + 1]
        var ink = 0, difference = 0
        for y in 0..<height {
            for x in 0..<width {
                let i = (y * width + x) * 4
                ink += Int(reference.rgba[i + 3])
                var worst = 0
                for channel in 0..<4 {
                    let j = i + channel
                    let value = Int(rgba[j]), expected = Int(reference.rgba[j])
                    let delta = abs(value - expected)
                    worst = max(worst, delta)
                    if delta <= 2 { continue }
                    // Xcode 26 also bakes an intermediate vector that Xcode 27 leaves to UIKit.
                    // Comparing the two Apple catalogs gives a maximum of 21 levels at its contours.
                    guard (cached || (generated && delta <= 21)),
                          x > 0 && y > 0 && x + 1 < width && y + 1 < height,
                          offsets.contains(where: { reference.rgba[j + $0 * 4] != reference.rgba[j] }) else {
                        return "pixel (\(x), \(y)) channel \(channel): expected \(expected), got \(value)"
                    }
                }
                difference += worst
            }
        }
        // A fractional point size also resizes the cached raster. Bound the total
        // error against visible ink so a missing stroke cannot pass in a large frame.
        // The largest difference between Apple's baked and interpolated weights was 2.499% of ink.
        let divisor = cached && fractional ? 8 : (generated ? 40 : 50)
        guard difference * divisor <= ink else {
            return "difference of \(difference) channel levels over \(ink) alpha levels"
        }
        return nil
    }
}
