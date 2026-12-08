//! Bahnschrift at a chosen weight, for the headlines. Bahnschrift is a
//! variable font, and fontdue draws only its default instance, so the bold
//! is set through DirectWrite: its font face takes the weight as an axis
//! value, and its glyph runs are rasterized into the same coverage the
//! overlay blends. Where Bahnschrift or DirectWrite is missing, [`bold`] is
//! `None` and the caller uses its own face.

use std::sync::OnceLock;

/// A letter's coverage, placed as fontdue places one: `xmin` from the pen,
/// `ymin` up from the baseline to the bitmap's foot, and `cover` rows top to
/// bottom, `width` by `height`.
pub struct Letter {
    pub advance: f32,
    pub xmin: i32,
    pub ymin: i32,
    pub width: usize,
    pub height: usize,
    pub cover: Vec<u8>,
}

/// The bold headlines' face, at weight 700.
pub fn bold() -> Option<&'static Bold> {
    static BOLD: OnceLock<Option<Bold>> = OnceLock::new();
    BOLD.get_or_init(|| Bold::load(700.0)).as_ref()
}

#[cfg(windows)]
pub struct Bold {
    factory: windows::Win32::Graphics::DirectWrite::IDWriteFactory,
    face: windows::Win32::Graphics::DirectWrite::IDWriteFontFace,
    design_units: f32,
}

#[cfg(windows)]
impl Bold {
    /// Bahnschrift from Windows' fonts folder, at `weight`.
    pub fn load(weight: f32) -> Option<Bold> {
        use windows::Win32::Graphics::DirectWrite::*;
        use windows::core::{HSTRING, Interface};
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
            let fonts = std::path::PathBuf::from(
                std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
            )
            .join("Fonts");
            let path = HSTRING::from(fonts.join("bahnschrift.ttf").as_os_str());
            let file = factory.CreateFontFileReference(&path, None).ok()?;
            let resource = factory
                .cast::<IDWriteFactory6>()
                .ok()?
                .CreateFontResource(&file, 0)
                .ok()?;
            // The defaults for every axis, with the weight set: an axis the
            // font lacks is left out by DirectWrite and it would fall back.
            let mut axes =
                vec![DWRITE_FONT_AXIS_VALUE::default(); resource.GetFontAxisCount() as usize];
            resource.GetDefaultFontAxisValues(&mut axes).ok()?;
            for axis in axes
                .iter_mut()
                .filter(|axis| axis.axisTag == DWRITE_FONT_AXIS_TAG_WEIGHT)
            {
                axis.value = weight;
            }
            let face = resource
                .CreateFontFace(DWRITE_FONT_SIMULATIONS_NONE, &axes)
                .ok()?
                .cast::<IDWriteFontFace>()
                .ok()?;
            let mut metrics = DWRITE_FONT_METRICS::default();
            face.GetMetrics(&mut metrics);
            Some(Bold {
                factory,
                face,
                design_units: f32::from(metrics.designUnitsPerEm),
            })
        }
    }

    /// The letter `c` at an em of `size` pixels; `None` where the face has
    /// no glyph for it.
    pub fn letter(&self, c: char, size: f32) -> Option<Letter> {
        use std::mem::ManuallyDrop;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::DirectWrite::*;
        let index = self.index(c)?;
        let advance = self.advance_of(index, size)?;
        unsafe {
            let mut run = DWRITE_GLYPH_RUN {
                fontFace: ManuallyDrop::new(Some(self.face.clone())),
                fontEmSize: size,
                glyphCount: 1,
                glyphIndices: &index,
                glyphAdvances: std::ptr::null(),
                glyphOffsets: std::ptr::null(),
                isSideways: windows::core::BOOL(0),
                bidiLevel: 0,
            };
            let analysis = self.factory.CreateGlyphRunAnalysis(
                &run,
                1.0,
                None,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                DWRITE_MEASURING_MODE_NATURAL,
                0.0,
                0.0,
            );
            ManuallyDrop::drop(&mut run.fontFace);
            let analysis = analysis.ok()?;
            // The natural modes only give ink in a ClearType texture: three
            // bytes a pixel, one per subpixel. The overlay wants plain
            // coverage, so the three are averaged. A letter without ink (a
            // space) has empty bounds.
            let bounds: RECT = analysis
                .GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1)
                .unwrap_or_default();
            let width = (bounds.right - bounds.left).max(0) as usize;
            let height = (bounds.bottom - bounds.top).max(0) as usize;
            let mut subpixels = vec![0u8; width * height * 3];
            if width > 0 && height > 0 {
                analysis
                    .CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &bounds, &mut subpixels)
                    .ok()?;
            }
            let cover = subpixels
                .chunks_exact(3)
                .map(|p| ((u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3) as u8)
                .collect();
            Some(Letter {
                advance,
                xmin: bounds.left,
                ymin: -bounds.bottom,
                width,
                height,
                cover,
            })
        }
    }

    /// The advance of `c` at an em of `size` pixels.
    pub fn advance(&self, c: char, size: f32) -> Option<f32> {
        self.advance_of(self.index(c)?, size)
    }

    fn index(&self, c: char) -> Option<u16> {
        let mut glyph = 0u16;
        unsafe { self.face.GetGlyphIndices(&(c as u32), 1, &mut glyph) }.ok()?;
        (glyph != 0).then_some(glyph)
    }

    // The design advances hold for the bold weight: DirectWrite's own layout
    // gives Bahnschrift the same widths from 100 to 700 (it changes at 900).
    fn advance_of(&self, index: u16, size: f32) -> Option<f32> {
        use windows::Win32::Graphics::DirectWrite::DWRITE_GLYPH_METRICS;
        let mut metrics = DWRITE_GLYPH_METRICS::default();
        unsafe {
            self.face
                .GetDesignGlyphMetrics(&index, 1, &mut metrics, false)
        }
        .ok()?;
        Some(metrics.advanceWidth as f32 * size / self.design_units)
    }
}

#[cfg(not(windows))]
pub struct Bold;

#[cfg(not(windows))]
impl Bold {
    pub fn load(_weight: f32) -> Option<Bold> {
        None
    }
    pub fn letter(&self, _c: char, _size: f32) -> Option<Letter> {
        None
    }
    pub fn advance(&self, _c: char, _size: f32) -> Option<f32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weight_reaches_the_ink_and_the_advance() {
        let (Some(light), Some(heavy)) = (Bold::load(400.0), Bold::load(700.0)) else {
            return;
        };
        let ink = |b: &Bold| {
            b.letter('o', 40.0)
                .expect("an o")
                .cover
                .iter()
                .map(|&c| u32::from(c))
                .sum::<u32>()
        };
        assert!(
            ink(&heavy) > ink(&light),
            "the 700 o has more ink than the 400 o"
        );
        assert!(heavy.advance('W', 40.0).is_some(), "the W has an advance");
    }
}
