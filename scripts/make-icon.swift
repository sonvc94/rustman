// Renders Rustman's app icon (an orange rounded square with a white "R" and
// a teal lightning badge for load testing) as a 1024x1024 PNG.
//
//   swift scripts/make-icon.swift <out.png> [inset]
//
// `inset` is the transparent margin in pixels: 100 follows the macOS icon
// grid, a smaller one suits Windows icons. scripts/make-icons.sh calls this
// and builds the .icns/.ico/.png files committed under assets/icon/.
import AppKit
import CoreText

let args = CommandLine.arguments
guard args.count >= 2 else {
    FileHandle.standardError.write("usage: make-icon.swift <out.png> [inset]\n".data(using: .utf8)!)
    exit(2)
}
let out = args[1]
let inset = args.count >= 3 ? CGFloat(Double(args[2]) ?? 100) : 100
let size = 1024
let s = CGFloat(size)

let space = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

// Tile: rounded square with a vertical orange gradient and a soft shadow.
let side = s - 2 * inset
let tile = CGRect(x: inset, y: inset, width: side, height: side)
let radius = side * 0.225
let tilePath = CGPath(roundedRect: tile, cornerWidth: radius, cornerHeight: radius, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -side * 0.012), blur: side * 0.03, color: rgb(0x000000, 0.35))
ctx.addPath(tilePath)
ctx.setFillColor(rgb(0xF26B3A))
ctx.fillPath()
ctx.restoreGState()
ctx.saveGState()
ctx.addPath(tilePath)
ctx.clip()
let gradient = CGGradient(colorsSpace: space, colors: [rgb(0xFF9A5C), rgb(0xF26B3A), rgb(0xD9461F)] as CFArray,
                          locations: [0, 0.55, 1])!
ctx.drawLinearGradient(gradient, start: CGPoint(x: 0, y: tile.maxY), end: CGPoint(x: 0, y: tile.minY), options: [])
ctx.restoreGState()

// The "R": heavy rounded system font, centred a little to the left.
let fontSize = side * 0.72
var font: CTFont = NSFont.systemFont(ofSize: fontSize, weight: .heavy)
if let rounded = NSFont.systemFont(ofSize: fontSize, weight: .heavy).fontDescriptor.withDesign(.rounded) {
    font = CTFontCreateWithFontDescriptor(rounded as CTFontDescriptor, fontSize, nil)
}
var glyph = CGGlyph(0)
var ch: UniChar = 0x52 // "R"
CTFontGetGlyphsForCharacters(font, &ch, &glyph, 1)
let glyphPath = CTFontCreatePathForGlyph(font, glyph, nil)!
let gb = glyphPath.boundingBoxOfPath
let cx = tile.midX - side * 0.04
let cy = tile.midY + side * 0.01
var t = CGAffineTransform(translationX: cx - gb.midX, y: cy - gb.midY)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -side * 0.01), blur: side * 0.02, color: rgb(0x7A2410, 0.35))
ctx.addPath(glyphPath.copy(using: &t)!)
ctx.setFillColor(rgb(0xFFFFFF))
ctx.fillPath()
ctx.restoreGState()

// Teal badge with a white lightning bolt (performance testing), bottom right.
let br = side * 0.19
let bc = CGPoint(x: tile.maxX - side * 0.2, y: tile.minY + side * 0.2)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -side * 0.008), blur: side * 0.02, color: rgb(0x000000, 0.3))
ctx.addEllipse(in: CGRect(x: bc.x - br - side * 0.022, y: bc.y - br - side * 0.022,
                          width: 2 * (br + side * 0.022), height: 2 * (br + side * 0.022)))
ctx.setFillColor(rgb(0xFFFFFF))
ctx.fillPath()
ctx.restoreGState()
ctx.addEllipse(in: CGRect(x: bc.x - br, y: bc.y - br, width: 2 * br, height: 2 * br))
ctx.setFillColor(rgb(0x0FA3A3))
ctx.fillPath()
let u = br / 100
let bolt: [(CGFloat, CGFloat)] = [(12, 68), (-38, -6), (-4, -6), (-14, -68), (38, 10), (4, 10)]
ctx.beginPath()
for (i, p) in bolt.enumerated() {
    let pt = CGPoint(x: bc.x + p.0 * u, y: bc.y + p.1 * u)
    if i == 0 { ctx.move(to: pt) } else { ctx.addLine(to: pt) }
}
ctx.closePath()
ctx.setFillColor(rgb(0xFFFFFF))
ctx.fillPath()

let image = ctx.makeImage()!
let rep = NSBitmapImageRep(cgImage: image)
let data = rep.representation(using: .png, properties: [:])!
try! data.write(to: URL(fileURLWithPath: out))
