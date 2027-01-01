//! Uma imagem: reconhecer, abrir, e achar as vizinhas na pasta. Sem tela.

use std::{
    cmp::Ordering,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{Image, ImageFormat, RenderImage, SvgRenderer};

/// As que o latty lê sozinho.
const KNOWN: [&str; 14] = [
    "png", "jpg", "jpeg", "jfif", "gif", "webp", "bmp", "tif", "tiff", "ico", "svg", "ppm", "pgm",
    "pbm",
];
/// As do iPhone e as mais novas: quem lê é o próprio Mac.
const BY_MAC: [&str; 3] = ["heic", "heif", "avif"];

const MAX_BYTES: u64 = 300 * 1024 * 1024;
/// As placas de vídeo não aceitam imagem com um lado maior que isto.
const MAX_SIDE: u32 = 8_000;
/// Um desenho (SVG) é feito grande, para aguentar o zoom.
const SVG_SIDE: f32 = 3_000.0;

fn extension(path: &Path) -> String {
    let ext = path.extension().unwrap_or_default();
    ext.to_string_lossy().to_lowercase()
}

pub fn is(path: &Path) -> bool {
    let ext = extension(path);
    KNOWN.contains(&&*ext) || BY_MAC.contains(&&*ext)
}

/// As que também abrem no editor.
pub fn is_text(path: &Path) -> bool {
    extension(path) == "svg"
}

pub struct Picture {
    pub image: Arc<RenderImage>,
    /// Largura e altura, como estão no arquivo.
    pub size: (u32, u32),
    /// Um desenho, que cresce sem perder qualidade.
    pub vector: bool,
    /// Tem partes transparentes: o fundo que faz o resto aparecer é escuro?
    pub dark_paper: Option<bool>,
    /// Para copiar.
    pub source: Arc<Image>,
}

impl Picture {
    pub fn open(path: &Path, svg: SvgRenderer) -> Result<Self, String> {
        let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        if size > MAX_BYTES {
            return Err("a imagem é grande demais (mais de 300 MB)".into());
        }
        // um arquivo estranho não pode derrubar o latty
        catch_unwind(AssertUnwindSafe(|| Self::read(path, svg)))
            .unwrap_or_else(|_| Err("o arquivo está com defeito".into()))
    }

    fn read(path: &Path, svg: SvgRenderer) -> Result<Self, String> {
        let bytes = match BY_MAC.contains(&&*extension(path)) {
            true => by_mac(path)?,
            false => std::fs::read(path).map_err(|e| e.to_string())?,
        };
        let vector = is_text(path);
        let bad = "o arquivo não é uma imagem, ou está com defeito";
        let format = match vector {
            true => ImageFormat::Svg,
            false => format(&bytes).ok_or(bad)?,
        };
        let source = Arc::new(Image::from_bytes(format, bytes));
        let mut image = source.to_image_data(svg.clone()).map_err(|_| bad)?;
        let dots = |image: &RenderImage| {
            let size = image.size(0);
            (i32::from(size.width) as u32, i32::from(size.height) as u32)
        };
        let mut size = dots(&image);
        if vector {
            // o gpui desenha com o dobro do tamanho
            size = ((size.0 / 2).max(1), (size.1 / 2).max(1));
            let scale = SVG_SIDE / 2.0 / size.0.max(size.1) as f32;
            if scale > 1.0
                && let Ok(large) = svg.render_single_frame(source.bytes(), scale)
            {
                image = large;
            }
        } else if size.0.max(size.1) > MAX_SIDE {
            image = shrink(&image, size).ok_or(bad)?;
        }
        Ok(Self {
            size,
            vector,
            dark_paper: image.as_bytes(0).and_then(dark_paper),
            image,
            source,
        })
    }
}

/// Pelo conteúdo: muito `.png` da internet é outra coisa por dentro.
fn format(bytes: &[u8]) -> Option<ImageFormat> {
    use image::ImageFormat as F;
    Some(match image::guess_format(bytes).ok()? {
        F::Png => ImageFormat::Png,
        F::Jpeg => ImageFormat::Jpeg,
        F::Gif => ImageFormat::Gif,
        F::WebP => ImageFormat::Webp,
        F::Bmp => ImageFormat::Bmp,
        F::Tiff => ImageFormat::Tiff,
        F::Ico => ImageFormat::Ico,
        F::Pnm => ImageFormat::Pnm,
        _ => return None,
    })
}

/// Pede ao Mac para converter. A original não é tocada.
#[cfg(target_os = "macos")]
fn by_mac(path: &Path) -> Result<Vec<u8>, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let to = std::env::temp_dir().join(format!("latty-imagem-{}-{n}.png", std::process::id()));
    let done = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(path)
        .arg("--out")
        .arg(&to)
        .output();
    let bytes = std::fs::read(&to);
    std::fs::remove_file(&to).ok();
    match (done, bytes) {
        (Ok(done), Ok(bytes)) if done.status.success() => Ok(bytes),
        _ => Err("o Mac não conseguiu ler esta imagem".into()),
    }
}

#[cfg(not(target_os = "macos"))]
fn by_mac(_: &Path) -> Result<Vec<u8>, String> {
    Err("este tipo de foto só abre no Mac. Converta para JPG ou PNG".into())
}

fn shrink(image: &RenderImage, (w, h): (u32, u32)) -> Option<Arc<RenderImage>> {
    let whole = image::RgbaImage::from_raw(w, h, image.as_bytes(0)?.to_vec())?;
    let scale = MAX_SIDE as f32 / w.max(h) as f32;
    let side = |n: u32| ((n as f32 * scale) as u32).max(1);
    let small = image::imageops::thumbnail(&whole, side(w), side(h));
    let frames: smallvec::SmallVec<[image::Frame; 1]> =
        smallvec::smallvec![image::Frame::new(small)];
    Some(Arc::new(RenderImage::new(frames)))
}

/// `None` se não há nada transparente. Senão, se o que se vê é claro, e pede fundo escuro.
fn dark_paper(dots: &[u8]) -> Option<bool> {
    let (mut light, mut seen, mut clear) = (0.0, 0.0, 0usize);
    let dots = dots.as_chunks::<4>().0;
    for [b, g, r, a] in dots {
        if *a < 250 {
            clear += 1;
        }
        let a = f64::from(*a) / 255.0;
        light += a * (0.114 * f64::from(*b) + 0.587 * f64::from(*g) + 0.299 * f64::from(*r));
        seen += a;
    }
    (clear * 200 > dots.len()).then(|| light / f64::max(seen, 1.0) > 140.0)
}

/// As imagens da mesma pasta, em ordem de nome.
pub fn around(path: &Path) -> Vec<PathBuf> {
    let files = path.parent().and_then(|d| std::fs::read_dir(d).ok());
    let mut all: Vec<PathBuf> = files
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            let hidden = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            !hidden && is(p) && p.is_file()
        })
        .collect();
    all.sort_by(|a, b| by_name(&a.to_string_lossy(), &b.to_string_lossy()));
    all
}

/// "foto 2" antes de "foto 10".
fn by_name(a: &str, b: &str) -> Ordering {
    let parts = |text: &str| {
        let mut parts: Vec<(u128, String)> = vec![(0, String::new())];
        let mut digits = String::new();
        for c in text.to_lowercase().chars().chain(['\0']) {
            if c.is_ascii_digit() {
                digits.push(c);
                continue;
            }
            if !digits.is_empty() {
                parts.push((digits.parse().unwrap_or(u128::MAX), String::new()));
                digits.clear();
            }
            if let Some(last) = parts.last_mut() {
                last.1.push(c);
            }
        }
        parts
    };
    parts(a).cmp(&parts(b)).then_with(|| a.cmp(b))
}

/// Uma imagem de mentira para os testes.
#[doc(hidden)]
pub fn sample(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba(color));
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(name: &str, bytes: &[u8]) -> Result<Picture, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        Picture::open(&path, SvgRenderer::new(Arc::new(())))
    }

    #[test]
    fn abre() {
        let p = open("a.PNG", &sample(30, 20, [255, 0, 0, 255])).unwrap();
        assert_eq!((p.size, p.vector, p.dark_paper), ((30, 20), false, None));
        assert_eq!(p.image.as_bytes(0).unwrap()[..4], [0, 0, 255, 255]);
        // o nome mente, mas o conteúdo não
        assert!(open("a.jpg", &sample(3, 2, [0; 4])).is_ok());
        for name in ["a.png", "a.svg", "a.gif"] {
            assert!(open(name, b"oi").is_err(), "{name}");
            assert!(open(name, b"").is_err(), "{name}");
        }
    }

    #[test]
    fn transparente_ganha_um_fundo_que_contrasta() {
        let paper = |color| open("a.png", &sample(4, 4, color)).unwrap().dark_paper;
        assert_eq!(paper([255, 255, 255, 100]), Some(true));
        assert_eq!(paper([0, 0, 0, 100]), Some(false));
        assert_eq!(paper([0, 0, 0, 255]), None);
    }

    #[test]
    fn grande_demais_para_a_placa() {
        let p = open("a.png", &sample(10_000, 5, [1, 2, 3, 255])).unwrap();
        assert_eq!(p.size, (10_000, 5));
        assert_eq!(i32::from(p.image.size(0).width), 8_000);
    }

    #[test]
    fn desenho() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#;
        let p = open("a.svg", svg).unwrap();
        assert_eq!((p.size, p.vector), ((40, 20), true));
        assert_eq!(i32::from(p.image.size(0).width), 3_000);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn foto_do_iphone() {
        let dir = tempfile::tempdir().unwrap();
        let (png, heic) = (dir.path().join("a.png"), dir.path().join("a.heic"));
        std::fs::write(&png, sample(64, 48, [9, 99, 200, 255])).unwrap();
        let made = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&png)
            .arg("--out")
            .arg(&heic)
            .output()
            .unwrap();
        assert!(made.status.success());
        let p = Picture::open(&heic, SvgRenderer::new(Arc::new(()))).unwrap();
        assert_eq!(p.size, (64, 48));
    }

    #[test]
    fn vizinhas_em_ordem() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["f10.png", "F2.jpg", "b.txt", ".x.png", "a.svg", "f2b.png"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let found = around(&dir.path().join("f10.png"));
        let names: Vec<_> = found.iter().map(|p| p.file_name().unwrap()).collect();
        assert_eq!(names, ["a.svg", "F2.jpg", "f2b.png", "f10.png"]);
    }
}
