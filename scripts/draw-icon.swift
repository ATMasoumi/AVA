import AppKit
import CoreGraphics

let size = 1024
let space = CGColorSpace(name: CGColorSpace.sRGB)!
let canvas = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
                       bytesPerRow: size * 4, space: space,
                       bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!

func ink(_ rgb: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat(rgb >> 16) / 255,
            green: CGFloat((rgb >> 8) & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: a)
}

func rounded(_ rect: CGRect, _ radius: CGFloat) -> CGPath {
    CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
}

func pill(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ color: CGColor) {
    canvas.addPath(rounded(CGRect(x: x, y: y, width: w, height: h), min(w, h) / 2))
    canvas.setFillColor(color)
    canvas.fillPath()
}

let tile = rounded(CGRect(x: 86, y: 96, width: 852, height: 852), 196)
canvas.saveGState()
canvas.setShadow(offset: CGSize(width: 0, height: -19), blur: 39, color: ink(0x020d13, 0.36))
canvas.setFillColor(ink(0x0d2931))
canvas.addPath(tile)
canvas.fillPath()
canvas.restoreGState()

canvas.saveGState()
canvas.addPath(tile)
canvas.clip()
let enamel = CGGradient(colorsSpace: space,
                        colors: [ink(0x195963), ink(0x123a46), ink(0x0b2430)] as CFArray,
                        locations: [0, 0.55, 1])!
canvas.drawLinearGradient(enamel, start: CGPoint(x: 196, y: 915),
                          end: CGPoint(x: 802, y: 112), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
let glow = CGGradient(colorsSpace: space,
                      colors: [ink(0x58b8a4, 0.23), ink(0x58b8a4, 0)] as CFArray,
                      locations: [0, 1])!
let light = CGPoint(x: 352, y: 824)
canvas.drawRadialGradient(glow, startCenter: light, startRadius: 0, endCenter: light,
                          endRadius: 510, options: [])
canvas.restoreGState()

let rim = CGGradient(colorsSpace: space,
                     colors: [ink(0xcefff0, 0.48), ink(0x091a25, 0.32)] as CFArray,
                     locations: [0, 1])!
canvas.saveGState()
canvas.addPath(rounded(CGRect(x: 89, y: 99, width: 846, height: 846), 193))
canvas.setLineWidth(4)
canvas.replacePathWithStrokedPath()
canvas.clip()
canvas.drawLinearGradient(rim, start: CGPoint(x: 255, y: 950),
                         end: CGPoint(x: 735, y: 95), options: [])
canvas.restoreGState()

let ivory = ink(0xf6f2e7)
canvas.saveGState()
canvas.setShadow(offset: CGSize(width: 0, height: -7), blur: 17, color: ink(0x041c26, 0.34))
pill(352, 471, 157, 265, ivory)
let stand = CGMutablePath()
stand.move(to: CGPoint(x: 307, y: 535))
stand.addCurve(to: CGPoint(x: 431, y: 411), control1: CGPoint(x: 307, y: 466), control2: CGPoint(x: 362, y: 411))
stand.addCurve(to: CGPoint(x: 555, y: 535), control1: CGPoint(x: 500, y: 411), control2: CGPoint(x: 555, y: 466))
stand.move(to: CGPoint(x: 431, y: 411))
stand.addLine(to: CGPoint(x: 431, y: 346))
stand.move(to: CGPoint(x: 380, y: 346))
stand.addLine(to: CGPoint(x: 482, y: 346))
canvas.setLineCap(.round)
canvas.setLineJoin(.round)
canvas.setLineWidth(30)
canvas.setStrokeColor(ivory)
canvas.addPath(stand)
canvas.strokePath()
pill(606, 631, 115, 27, ivory)
pill(606, 564, 149, 27, ivory)
pill(606, 497, 85, 27, ink(0x8cdfc7))
canvas.restoreGState()

pill(399, 630, 64, 13, ink(0x174753))
pill(399, 594, 64, 13, ink(0x174753))
pill(399, 558, 64, 13, ink(0x174753))

let image = NSBitmapImageRep(cgImage: canvas.makeImage()!)
try image.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
