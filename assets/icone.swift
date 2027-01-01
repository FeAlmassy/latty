// Desenha o ícone do latty. Uso: swift assets/icone.swift saida.png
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


// um z, com o canto de baixo à esquerda em (x, y)
func z(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ hex: Int, _ width: CGFloat) {
    line([(x, y + w), (x + w, y + w), (x, y), (x + w, y)], hex, width)
}

// a seta do prompt tombou de sono, com o cursor ao lado
line([(214, 520), (374, 360), (534, 520)], 0xa6e3a1, 76)
line([(632, 360), (796, 360)], 0x89b4fa, 76)
z(552, 604, 104, 0xcba6f7, 44)
z(708, 740, 72, 0xcba6f7, 34)

try! rep.representation(using: .png, properties: [:])!
    .write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
