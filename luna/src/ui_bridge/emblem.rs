//! The emblem at the top of the screen (item 54). Slint does not mipmap, so Slint shrinking the PNG to 44 px
//! serrates its edges. Here the PNG is resized once, with Lanczos3, to the exact physical size it takes on the
//! screen, and Slint draws it 1:1. The size is redone when the text size or the window's scale factor changes.

/// The emblem as shipped: 510 px square, RGBA, transparent around the art (the file name says 512).
static EMBLEM_PNG: &[u8] = include_bytes!("../../../assets/arch-luna-emblem-512.png");

/// Side of the emblem in physical pixels: the logical side times the window's scale factor, rounded, at least 1.
pub fn physical_px(logical: f32, scale_factor: f32) -> u32 {
    (logical * scale_factor).round().max(1.0) as u32
}

/// Premultiplies the alpha of RGBA8 pixels in place, so a resize does not darken the edges of the art.
pub fn premultiply(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        for c in &mut px[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
}

/// The emblem's source image, and the size it was last drawn at (0 = not drawn yet). No Slint here: the owner
/// (`mod.rs`) turns the pixels into an image.
pub struct Emblem {
    source: image::RgbaImage,
    shown: u32,
}

impl Emblem {
    pub fn new() -> Self {
        let source = image::load_from_memory_with_format(EMBLEM_PNG, image::ImageFormat::Png)
            .expect("the emblem PNG is built into the binary")
            .to_rgba8();
        Self { source, shown: 0 }
    }

    /// The new pixels when the size changed since the last call: the side in pixels, and its premultiplied RGBA.
    /// `None` when the size did not change (cheap then). `logical` is the emblem's size on screen.
    pub fn update(&mut self, logical: f32, scale_factor: f32) -> Option<(u32, Vec<u8>)> {
        let px = physical_px(logical, scale_factor);
        if px == self.shown {
            return None;
        }
        let mut rgba = self.source.clone().into_raw();
        premultiply(&mut rgba);
        let premultiplied = image::RgbaImage::from_raw(self.source.width(), self.source.height(), rgba)
            .expect("the buffer has the source's size");
        let resized = image::imageops::resize(&premultiplied, px, px, image::imageops::FilterType::Lanczos3);
        self.shown = px;
        Some((px, resized.into_raw()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_physical_side_follows_the_text_size_and_the_scale_factor() {
        assert_eq!(physical_px(44.0, 1.0), 44);
        assert_eq!(physical_px(44.0 * 1.25, 1.0), 55);
        assert_eq!(physical_px(44.0 * 1.5, 1.0), 66);
        assert_eq!(physical_px(44.0, 2.0), 88);
        assert_eq!(physical_px(44.0 * 1.25, 1.5), 83);
    }

    #[test]
    fn a_tiny_size_is_at_least_one_pixel() {
        assert_eq!(physical_px(0.2, 1.0), 1);
        assert_eq!(physical_px(0.0, 1.0), 1);
    }

    #[test]
    fn premultiply_scales_colour_by_alpha_and_keeps_the_alpha() {
        let mut px = [200, 100, 0, 128, 255, 255, 255, 0, 10, 20, 30, 255];
        premultiply(&mut px);
        assert_eq!(px, [100, 50, 0, 128, 0, 0, 0, 0, 10, 20, 30, 255]);
    }

    #[test]
    fn the_built_in_emblem_is_a_510_square() {
        let emblem = Emblem::new();
        assert_eq!((emblem.source.width(), emblem.source.height()), (510, 510));
    }
}
