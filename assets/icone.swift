// Desenha o ícone do tpp. Uso: swift assets/icone.swift saida.png
import AppKit

let size = 1024
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)

func color(_ hex: Int, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(
        deviceRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
        blue: CGFloat(hex & 255) / 255, alpha: alpha)
}

// fundo: o quadrado arredondado que o Mac usa, com a margem de costume
let body = NSBezierPath(
    roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
NSGradient(starting: color(0x11111b), ending: color(0x313244))!.draw(in: body, angle: 90)
color(0x585b70).setStroke()
body.lineWidth = 6
body.stroke()

func line(_ points: [(CGFloat, CGFloat)], _ hex: Int, _ width: CGFloat) {
    let path = NSBezierPath()
    path.move(to: NSPoint(x: points[0].0, y: points[0].1))
    for p in points.dropFirst() { path.line(to: NSPoint(x: p.0, y: p.1)) }
    path.lineWidth = width
    path.lineCapStyle = .round
    path.lineJoinStyle = .round
    color(hex).setStroke()
    path.stroke()
}

func plus(_ x: CGFloat, _ hex: Int) {
    let (y, arm): (CGFloat, CGFloat) = (512, 74)
    line([(x - arm, y), (x + arm, y)], hex, 52)
    line([(x, y - arm), (x, y + arm)], hex, 52)
}

// ❯ do prompt, e os dois "plus"
line([(246, 672), (386, 512), (246, 352)], 0xa6e3a1, 76)
plus(540, 0x89b4fa)
plus(752, 0xcba6f7)

try! rep.representation(using: .png, properties: [:])!
    .write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
