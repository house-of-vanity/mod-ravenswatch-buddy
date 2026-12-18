// Draw both Finder resolutions using the same display face as the app.
import AppKit

let destination = URL(fileURLWithPath: CommandLine.arguments[1])
let font = URL(fileURLWithPath: "data/germania-one/GermaniaOne-Regular.ttf")
CTFontManagerRegisterFontsForURL(font as CFURL, .process, nil)
let titleFace = NSFont(name: "GermaniaOne-Regular", size: 37)!
let gold = NSColor(srgbRed: 0.94, green: 0.73, blue: 0.41, alpha: 1)
let paper = NSColor(srgbRed: 0.98, green: 0.92, blue: 0.81, alpha: 1)

func polygon(_ points: [(CGFloat, CGFloat)], _ color: NSColor) {
    let path = NSBezierPath()
    path.move(to: NSPoint(x: points[0].0, y: points[0].1))
    for (x,y) in points.dropFirst() { path.line(to: NSPoint(x: x, y: y)) }
    path.close()
    color.setFill()
    path.fill()
}

func center(_ text: String, _ y: CGFloat, _ font: NSFont, _ color: NSColor) {
    let line = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
    line.draw(at: NSPoint(x: (640 - line.size().width) / 2, y: y))
}

func draw() {
    let sky = NSGradient(colors: [
        NSColor(srgbRed: 0.39, green: 0.31, blue: 0.42, alpha: 1),
        NSColor(srgbRed: 0.16, green: 0.15, blue: 0.22, alpha: 1),
        NSColor(srgbRed: 0.07, green: 0.07, blue: 0.11, alpha: 1)
    ])!
    sky.draw(in: NSRect(x: 0, y: 0, width: 640, height: 384), angle: 90)
    for i in 1...90 {
        let x = CGFloat(i * 197 % 640), y = CGFloat(74 + i * 113 % 309)
        if x > 100 && x < 540 && y > 115 { continue }
        gold.withAlphaComponent(0.18 + CGFloat(i % 5) * 0.1).setFill()
        NSBezierPath(ovalIn: NSRect(x: x, y: y, width: 1.4, height: 1.4)).fill()
    }
    for layer in 0...2 {
        let shade = CGFloat(layer) * 0.05
        let trees = NSColor(srgbRed: 0.16 - shade, green: 0.15 - shade, blue: 0.23 - shade, alpha: 0.94)
        for i in 0...80 {
            let x = CGFloat(i * 8)
            let slope = pow(abs(x - 320) / 320, 4)
            let h = (72 - CGFloat(layer) * 24 + slope * 98) * (0.65 + 0.5 * abs(sin(x * 1.73 + CGFloat(layer))))
            for branch in 0...4 {
                let w = h * (0.065 + 0.026 * CGFloat(branch))
                let top = h * (1 - 0.18 * CGFloat(branch))
                polygon([(x,top), (x-w,top-h*0.32), (x+w,top-h*0.32)], trees)
            }
        }
    }
    center("Ravenswatch Buddy", 298, titleFace, paper)
    for x: CGFloat in [137, 503] {
        let d: CGFloat = x < 320 ? -1 : 1
        polygon([(x-6,320),(x,326),(x+6,320),(x,314)], gold)
        polygon([(x,319),(x,321),(x+d*92,320)], gold)
    }
    polygon([(268,200),(280,207),(292,200),(280,193)], gold)
    polygon([(285,200),(350,202),(338,216),(372,200),(338,184),(350,198)], gold)
    center("Drag Ravenswatch Buddy to Applications", 65, .systemFont(ofSize: 15, weight: .medium), paper)
}

for scale in 1...2 {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 640 * scale, pixelsHigh: 384 * scale,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: 640, height: 384)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    draw()
    NSGraphicsContext.restoreGraphicsState()
    let filename = scale == 1 ? "forest.tiff" : "forest@2x.tiff"
    try rep.tiffRepresentation(using: .lzw, factor: 0)!.write(to: destination.appendingPathComponent(filename))
}
