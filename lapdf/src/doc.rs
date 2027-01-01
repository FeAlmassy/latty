//! O arquivo PDF: abrir, e desenhar uma página numa imagem. Sem tela.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
};

use gpui::RenderImage;
use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{LoadPdfError, Pdf},
    vello_cpu::color::palette::css::WHITE,
};

/// Uma imagem maior que isto pesaria demais na memória (4 bytes por ponto).
const MAX_DOTS: f32 = 24_000_000.0;
const MAX_SIDE: f32 = 8_000.0;

pub fn is(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub struct Doc {
    pdf: Pdf,
    /// Largura e altura de cada página, nas medidas do PDF.
    pub sizes: Vec<(f32, f32)>,
    /// Reconhece o livro, mesmo que ele mude de nome ou de pasta.
    pub key: String,
}

impl Doc {
    pub fn open(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let key = key(&data);
        let read = || {
            let pdf = Pdf::new(Arc::new(data)).map_err(|e| match e {
                LoadPdfError::Decryption(_) => "o PDF tem senha",
                LoadPdfError::Invalid => "o arquivo não é um PDF, ou está com defeito",
            })?;
            let size = |(w, h): (f32, f32)| match w > 0.0 && h > 0.0 {
                true => (w, h),
                false => (595.0, 842.0),
            };
            let pages = pdf.pages().iter();
            let sizes: Vec<_> = pages.map(|p| size(p.render_dimensions())).collect();
            Ok((pdf, sizes))
        };
        // um arquivo estranho não pode derrubar o latty
        let (pdf, sizes) = catch_unwind(AssertUnwindSafe(read))
            .unwrap_or(Err("o arquivo está com defeito"))
            .map_err(str::to_string)?;
        if sizes.is_empty() {
            return Err("o PDF não tem páginas".into());
        }
        Ok(Self { pdf, sizes, key })
    }

    /// Desenha a página com `width` pontos de largura. `None`: não deu.
    pub fn draw(&self, page: usize, width: f32) -> Option<Arc<RenderImage>> {
        let (w, h) = *self.sizes.get(page)?;
        let scale = (width / w)
            .min((MAX_DOTS / (w * h)).sqrt())
            .min(MAX_SIDE / w.max(h));
        let draw = || {
            let page = self.pdf.pages().get(page)?;
            Some(hayro::render(
                page,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings {
                    x_scale: scale,
                    y_scale: scale,
                    bg_color: WHITE,
                },
            ))
        };
        let drawn = catch_unwind(AssertUnwindSafe(draw)).ok()??;
        let (w, h) = (drawn.width().into(), drawn.height().into());
        let mut dots = drawn.data_as_u8_slice().to_vec();
        // o gpui guarda as cores na ordem contrária
        for dot in dots.as_chunks_mut::<4>().0 {
            dot.swap(0, 2);
        }
        let image = image::RgbaImage::from_raw(w, h, dots)?;
        let frames: smallvec::SmallVec<[image::Frame; 1]> =
            smallvec::smallvec![image::Frame::new(image)];
        Some(Arc::new(RenderImage::new(frames)))
    }
}

/// O tamanho, o começo e o fim do arquivo num número só (FNV-1a, que nunca muda de
/// uma versão do Rust para outra).
fn key(data: &[u8]) -> String {
    const PIECE: usize = 64 * 1024;
    let start = &data[..data.len().min(PIECE)];
    let end = &data[data.len().saturating_sub(PIECE)..];
    let size = (data.len() as u64).to_le_bytes();
    let all = size.iter().chain(start).chain(end);
    let sum = all.fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{sum:016x}")
}

/// Um PDF de mentira para os testes, com o número em cada página.
#[doc(hidden)]
pub fn sample(pages: usize) -> Vec<u8> {
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    for i in 0..pages {
        let text = format!("BT /F1 90 Tf 60 650 Td (Pagina {}) Tj ET", i + 1);
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + i * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{text}\nendstream",
            text.len()
        ));
    }
    let mut out = "%PDF-1.4\n".to_string();
    let mut places = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        places.push(out.len());
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let table = out.len();
    let n = objects.len() + 1;
    out += &format!("xref\n0 {n}\n0000000000 65535 f \n");
    for place in places {
        out += &format!("{place:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abre_e_desenha() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.PDF");
        assert!(is(&path) && !is(Path::new("pdf")));
        std::fs::write(&path, sample(3)).unwrap();
        let doc = Doc::open(&path).unwrap();
        assert_eq!(doc.sizes, vec![(600.0, 800.0); 3]);
        let image = doc.draw(1, 300.0).unwrap();
        assert_eq!(image.size(0), gpui::size(300.into(), 400.into()));
        let dots = image.as_bytes(0).unwrap();
        assert_eq!(&dots[..4], [255; 4], "o papel é branco");
        assert!(dots.chunks(4).any(|d| d[0] < 50), "e o texto, preto");
        assert!(doc.draw(3, 300.0).is_none());
    }

    #[test]
    fn com_defeito() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.pdf");
        for bad in [
            b"".to_vec(),
            b"oi".to_vec(),
            sample(0),
            sample(2)[..60].into(),
        ] {
            std::fs::write(&path, bad).unwrap();
            assert!(Doc::open(&path).is_err());
        }
    }

    #[test]
    fn reconhece_o_livro() {
        assert_eq!(key(&sample(2)), key(&sample(2)));
        assert_ne!(key(&sample(2)), key(&sample(3)));
    }
}
