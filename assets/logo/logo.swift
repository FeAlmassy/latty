// Desenha o mascote do latty, em SVG e PNG. Uso: swift assets/logo/logo.swift pasta
import AppKit

typealias R = (x: Double, y: Double, w: Double, h: Double, c: Int)
let bege = 0xf2e3c9, luz = 0xfff6e3, sombra = 0xcdb592, escuro = 0x9c8465
let tela = 0x1e1e2e, verde = 0xa6e3a1, lilas = 0xf5e0ff, laranja = 0xfab387, rosa = 0xf38ba8

// a grade tem 24 x 24 quadradinhos, de cima para baixo
func mascote(dormindo: Bool, susto: Bool = false, bravo: Bool = false) -> [R] {
    var r: [R] = [
        // pezinhos
        (5, 20, 2, 2, sombra), (9, 20, 2, 2, sombra), (13, 20, 2, 2, sombra), (17, 20, 2, 2, sombra),
        // bracinhos
        (2, 10, 2, 2, sombra), (20, 10, 2, 2, sombra),
        // monitor
        (4, 3, 16, 12, bege), (4, 3, 16, 1, luz), (4, 14, 16, 1, sombra),
        (6, 5, 12, 8, tela),
        // pescoço
        (7, 15, 10, 1, escuro),
        // teclado, com a listra colorida da época
        (2, 16, 20, 4, bege), (2, 16, 20, 1, luz), (2, 19, 20, 1, sombra),
        (4, 17.5, 1, 1, 0xf38ba8), (5, 17.5, 1, 1, 0xfab387), (6, 17.5, 1, 1, 0xf9e2af),
        (7, 17.5, 1, 1, 0xa6e3a1), (8, 17.5, 1, 1, 0x89b4fa),
        (11, 17.5, 1, 1, escuro), (13, 17.5, 1, 1, escuro), (15, 17.5, 1, 1, escuro),
        (17, 17.5, 3, 1, escuro),
    ]
    if dormindo {
        r += [(7, 9, 3, 1, verde), (14, 9, 3, 1, verde), (11, 11, 2, 1, verde)]
        // z z
        r += [(19, -2, 4, 1, lilas), (21, -1, 1, 1, lilas), (20, 0, 1, 1, lilas), (19, 1, 4, 1, lilas)]
    } else if bravo {
        // sobrancelhas franzidas, olhos apertados e a boca virada para baixo
        r += [(7, 5, 1, 1, rosa), (8, 6, 1, 1, rosa), (9, 7, 1, 1, rosa),
              (16, 5, 1, 1, rosa), (15, 6, 1, 1, rosa), (14, 7, 1, 1, rosa),
              (8, 7, 1, 2, verde), (9, 8, 1, 1, verde), (15, 7, 1, 2, verde), (14, 8, 1, 1, verde),
              (11, 10, 2, 1, verde), (10, 11, 1, 1, verde), (13, 11, 1, 1, verde)]
    } else if susto {
        // a boca aberta, e um "!" em cima
        r += [(8, 6, 2, 3, verde), (14, 6, 2, 3, verde), (11, 10, 2, 2, verde),
              (11, -4, 2, 3.5, laranja), (11, 0.5, 2, 1.5, laranja)]
    } else {
        r += [(8, 6, 2, 3, verde), (14, 6, 2, 3, verde),
              (10, 10, 1, 1, verde), (11, 11, 2, 1, verde), (13, 10, 1, 1, verde)]
    }
    return r
}

// a versão simples: uma peça só, quatro cores, sem sombra nem teclado
func simples(dormindo: Bool) -> [R] {
    var r: [R] = [
        (5, 18, 2, 2, bege), (9, 18, 2, 2, bege), (13, 18, 2, 2, bege), (17, 18, 2, 2, bege),
        (2, 9, 2, 2, bege), (20, 9, 2, 2, bege),
        (4, 3, 16, 15, bege), (6, 5, 12, 8, tela),
        (13, 15, 5, 1, tela),  // a entrada do disquete
    ]
    if dormindo {
        r += [(7, 9, 3, 1, verde), (14, 9, 3, 1, verde)]
    } else {
        r += [(8, 6, 2, 3, verde), (14, 6, 2, 3, verde),
              (10, 10, 1, 1, verde), (11, 11, 2, 1, verde), (13, 10, 1, 1, verde)]
    }
    return r
}

func cor(_ h: Int) -> NSColor {
    NSColor(deviceRed: CGFloat(h >> 16) / 255, green: CGFloat(h >> 8 & 255) / 255,
            blue: CGFloat(h & 255) / 255, alpha: 1)
}

func salva(_ nome: String, _ rs: [R], fundo: Bool, liso: Bool = false) {
    let u = fundo ? (liso ? 28.0 : 27.0) : 40.0
    let topo = rs.map(\.y).min()!, base = rs.map { $0.y + $0.h }.max()!
    let ox = (1024 - 24 * u) / 2, oy = (1024 - (base - topo) * u) / 2 - topo * u
    var svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1024 1024\" shape-rendering=\"crispEdges\">"
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: 1024, pixelsHigh: 1024, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    if fundo {
        let b = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
        NSGradient(starting: cor(liso ? 0x5f5490 : 0x45406b), ending: cor(liso ? 0x5f5490 : 0x7a6bb0))!.draw(in: b, angle: 90)
        svg += "<defs><linearGradient id=\"f\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop stop-color=\"#\(liso ? "5f5490" : "7a6bb0")\"/><stop offset=\"1\" stop-color=\"#\(liso ? "5f5490" : "45406b")\"/></linearGradient></defs><rect x=\"100\" y=\"100\" width=\"824\" height=\"824\" rx=\"186\" fill=\"url(#f)\" shape-rendering=\"auto\"/>"
    }
    NSGraphicsContext.current!.shouldAntialias = false
    for r in rs {
        let x = ox + r.x * u, y = oy + r.y * u
        cor(r.c).setFill()
        NSRect(x: x, y: 1024 - y - r.h * u, width: r.w * u, height: r.h * u).fill()
        svg += "<rect x=\"\(x)\" y=\"\(y)\" width=\"\(r.w * u)\" height=\"\(r.h * u)\" fill=\"#\(String(format: "%06x", r.c))\"/>"
    }
    let dir = URL(fileURLWithPath: CommandLine.arguments[1])
    try! rep.representation(using: .png, properties: [:])!.write(to: dir.appendingPathComponent(nome + ".png"))
    try! (svg + "</svg>\n").write(to: dir.appendingPathComponent(nome + ".svg"), atomically: true, encoding: .utf8)
}

salva("latty-icone", mascote(dormindo: false), fundo: true)
salva("latty", mascote(dormindo: false), fundo: false)
salva("latty-dormindo", mascote(dormindo: true), fundo: false)
salva("latty-icone-dormindo", mascote(dormindo: true), fundo: true)
salva("latty-icone-susto", mascote(dormindo: false, susto: true), fundo: true)
salva("latty-icone-bravo", mascote(dormindo: false, bravo: true), fundo: true)
salva("latty-simples-icone", simples(dormindo: false), fundo: true, liso: true)
salva("latty-simples", simples(dormindo: false), fundo: false)
salva("latty-simples-icone-dormindo", simples(dormindo: true), fundo: true, liso: true)
salva("latty-simples-dormindo", simples(dormindo: true), fundo: false)
