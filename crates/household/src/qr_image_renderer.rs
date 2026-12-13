//! Draws QR codes.

use qrcode::{Color, QrCode};

use crate::dialog::QrImage;

/// Turns an invitation code into a QR code.
#[derive(Debug)]
pub struct QrImageRenderer;

impl QrImageRenderer {
    /// The QR code of a short text, without the quiet zone around it.
    ///
    /// # Panics
    /// If the text does not fit into a QR code, so beyond about 2,000 bytes.
    pub fn render_qr_image(invitation_code: &str) -> QrImage {
        let code = QrCode::new(invitation_code).expect("an invitation code fits into a QR code");
        QrImage {
            size: code.width(),
            modules: code
                .to_colors()
                .into_iter()
                .map(|color| color == Color::Dark)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the image with another library, the way a camera would see it.
    #[test]
    fn rendered_code_can_be_scanned() {
        const SCALE: usize = 4;
        const QUIET_ZONE: usize = 4;
        let text = "ABCD-EFGH-JKMN-PQRS";
        let image = QrImageRenderer::render_qr_image(text);
        assert_eq!(image.modules.len(), image.size * image.size);

        let side = (image.size + 2 * QUIET_ZONE) * SCALE;
        let mut photo = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
            let module = |pixel: usize| {
                (pixel / SCALE)
                    .checked_sub(QUIET_ZONE)
                    .filter(|&module| module < image.size)
            };
            match (module(x), module(y)) {
                (Some(x), Some(y)) if image.modules[y * image.size + x] => 0,
                _ => 255,
            }
        });
        let grids = photo.detect_grids();
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].decode().unwrap().1, text);
    }
}
