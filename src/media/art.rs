//! Album art: decoding, downscaling, and picking a colour to tint the panel with.
//!
//! Portable, so the decode path and the colour choice are tested on any host. The only
//! Windows-specific part is getting the bytes out of the media session, which lives in
//! `media::win`.

use std::sync::Arc;

/// Longest edge the art is kept at. The panel draws it at about 100 logical points, so
/// anything larger is texture memory the overlay holds for the life of a track and never
/// shows.
const MAX_EDGE: u32 = 256;

/// Art is cheap to clone around as an `Arc`: the worker thread decodes it once and every
/// snapshot afterwards shares it.
pub type SharedArt = Arc<AlbumArt>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumArt {
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    /// A colour drawn from the art, for tinting the panel.
    pub accent: [u8; 3],
}

/// Decodes encoded image bytes into downscaled RGBA plus an accent colour.
///
/// Returns None for anything that is not a decodable image, which covers the players
/// that advertise a thumbnail and then hand back an empty or truncated stream.
pub fn decode(bytes: &[u8]) -> Option<AlbumArt> {
    if bytes.is_empty() {
        return None;
    }
    let decoded = image::load_from_memory(bytes).ok()?;
    let decoded = if decoded.width() > MAX_EDGE || decoded.height() > MAX_EDGE {
        // Triangle rather than Lanczos: this runs on a track change and the result is
        // drawn small, so sharpness is not worth the extra milliseconds.
        decoded.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };

    let rgba = decoded.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    if width == 0 || height == 0 {
        return None;
    }
    let raw = rgba.into_raw();
    let accent = accent_colour(&raw);

    Some(AlbumArt { width, height, rgba: raw, accent })
}

/// Picks a tint colour from RGBA pixels.
///
/// Album art is usually one or two strong colours over a lot of near-black or near-white,
/// so a plain average comes out a muddy grey almost every time. This buckets colours
/// coarsely and takes the most common bucket that is neither too dark, too pale nor too
/// grey, which keeps the colour the sleeve actually reads as.
///
/// Falls back to the mean when nothing clears those bars, which is the right answer for
/// genuinely monochrome art.
pub fn accent_colour(rgba: &[u8]) -> [u8; 3] {
    // 4 bits per channel: fine enough to tell a red sleeve from an orange one, coarse
    // enough that shading variation lands in one bucket rather than a hundred.
    const BUCKETS: usize = 16 * 16 * 16;
    let mut counts = vec![0u32; BUCKETS];
    let mut sums = vec![[0u32; 3]; BUCKETS];

    let mut mean = [0u64; 3];
    let mut counted = 0u64;

    let (pixels, _) = rgba.as_chunks::<4>();
    for px in pixels {
        // Skip transparent pixels; some players pad non-square art rather than crop it.
        if px[3] < 128 {
            continue;
        }
        let (r, g, b) = (px[0], px[1], px[2]);
        mean[0] += r as u64;
        mean[1] += g as u64;
        mean[2] += b as u64;
        counted += 1;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let saturation = max.saturating_sub(min);
        if max < 40 || min > 225 || saturation < 28 {
            continue;
        }

        let idx = ((r >> 4) as usize) * 256 + ((g >> 4) as usize) * 16 + ((b >> 4) as usize);
        counts[idx] += 1;
        sums[idx][0] += r as u32;
        sums[idx][1] += g as u32;
        sums[idx][2] += b as u32;
    }

    if counted == 0 {
        return [128, 128, 128];
    }

    let best = counts.iter().enumerate().max_by_key(|(_, &c)| c).map(|(i, _)| i);
    match best {
        Some(i) if counts[i] > 0 => {
            let n = counts[i];
            // Average within the winning bucket, so the result is a real colour from the
            // art rather than the centre of a quantisation cell.
            [(sums[i][0] / n) as u8, (sums[i][1] / n) as u8, (sums[i][2] / n) as u8]
        }
        _ => [(mean[0] / counted) as u8, (mean[1] / counted) as u8, (mean[2] / counted) as u8],
    }
}

/// Blends `t` of `accent` over `base`, per channel.
pub fn blend(base: [u8; 3], accent: [u8; 3], t: f32) -> [u8; 3] {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
    [mix(base[0], accent[0]), mix(base[1], accent[1]), mix(base[2], accent[2])]
}

/// A stable identity for a decoded cover, used to decide when the panel's texture needs
/// re-uploading. Dimensions plus the accent change with the track and cost nothing to
/// compare; hashing the pixels every frame would not.
pub fn identity(art: &AlbumArt) -> String {
    format!(
        "{}x{}-{:02x}{:02x}{:02x}",
        art.width, art.height, art.accent[0], art.accent[1], art.accent[2]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(r: u8, g: u8, b: u8, n: usize) -> Vec<u8> {
        [r, g, b, 255].repeat(n)
    }

    #[test]
    fn a_solid_colour_is_its_own_accent() {
        let a = accent_colour(&solid(200, 40, 40, 64));
        assert_eq!(a, [200, 40, 40]);
    }

    #[test]
    fn a_dominant_colour_beats_a_black_background() {
        // The case a plain average gets wrong: mostly black with a strong accent. The
        // mean here would be near-black; the answer should be the red.
        let mut px = solid(0, 0, 0, 900);
        px.extend(solid(220, 30, 30, 100));
        assert_eq!(accent_colour(&px), [220, 30, 30]);
    }

    #[test]
    fn a_dominant_colour_beats_a_white_background() {
        let mut px = solid(255, 255, 255, 900);
        px.extend(solid(20, 90, 200, 100));
        assert_eq!(accent_colour(&px), [20, 90, 200]);
    }

    #[test]
    fn monochrome_art_falls_back_to_the_mean() {
        // Nothing clears the saturation bar, so the mean is the only sensible answer,
        // and it must not be the [128,128,128] "no pixels" sentinel by accident.
        let mut px = solid(0, 0, 0, 50);
        px.extend(solid(100, 100, 100, 50));
        let a = accent_colour(&px);
        assert_eq!(a, [50, 50, 50]);
    }

    #[test]
    fn transparent_padding_is_ignored() {
        // Players that letterbox non-square art would otherwise drag the tint toward
        // whatever the padding happens to be.
        let mut px = [0u8, 255, 0, 0].repeat(900);
        px.extend(solid(200, 60, 20, 100));
        assert_eq!(accent_colour(&px), [200, 60, 20]);
    }

    #[test]
    fn no_pixels_at_all_gives_neutral_grey() {
        assert_eq!(accent_colour(&[]), [128, 128, 128]);
        assert_eq!(accent_colour(&[10, 10, 10, 0]), [128, 128, 128]);
    }

    #[test]
    fn shading_variation_lands_in_one_bucket() {
        // A gradient of one hue should read as that hue, not split into fragments that
        // each lose to the background.
        let mut px = solid(0, 0, 0, 400);
        for i in 0..200u8 {
            px.extend_from_slice(&[200 - i / 8, 40 + i / 16, 40, 255]);
        }
        let a = accent_colour(&px);
        assert!(a[0] > 150 && a[1] < 100 && a[2] < 100, "got {a:?}");
    }

    #[test]
    fn blend_ends_are_exact() {
        let base = [10, 20, 30];
        let accent = [200, 150, 100];
        assert_eq!(blend(base, accent, 0.0), base);
        assert_eq!(blend(base, accent, 1.0), accent);
    }

    #[test]
    fn blend_is_clamped_and_nan_safe() {
        let base = [10, 20, 30];
        let accent = [200, 150, 100];
        assert_eq!(blend(base, accent, 5.0), accent);
        assert_eq!(blend(base, accent, -1.0), base);
        // NaN would otherwise propagate into a colour channel as 0 after the cast.
        assert_eq!(blend(base, accent, f32::NAN), base);
    }

    #[test]
    fn blend_stays_near_the_base_at_low_strength() {
        // The panel mixes at 0.22, and a pale sleeve must not wash out the text behind.
        let out = blend([12, 12, 16], [255, 255, 255], 0.22);
        assert!(out.iter().all(|&c| c < 80), "got {out:?}");
    }

    #[test]
    fn identity_changes_with_the_art() {
        let a = AlbumArt { width: 64, height: 64, rgba: vec![0; 64 * 64 * 4], accent: [1, 2, 3] };
        let b = AlbumArt { accent: [9, 9, 9], ..a.clone() };
        let c = AlbumArt { width: 32, ..a.clone() };
        assert_ne!(identity(&a), identity(&b));
        assert_ne!(identity(&a), identity(&c));
        assert_eq!(identity(&a), identity(&a.clone()));
    }

    #[test]
    fn decode_rejects_rubbish() {
        assert!(decode(&[]).is_none());
        assert!(decode(b"not an image at all").is_none());
        // A truncated PNG header, which is what a player handing back a short stream
        // looks like.
        assert!(decode(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).is_none());
    }

    #[test]
    fn decode_reads_a_png_and_downscales_it() {
        // Built here rather than committed as a fixture, so the test carries no binary.
        let mut buf = Vec::new();
        let img = image::RgbaImage::from_fn(400, 400, |x, _| {
            if x < 200 {
                image::Rgba([0, 0, 0, 255])
            } else {
                image::Rgba([210, 50, 60, 255])
            }
        });
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();

        let art = decode(&buf).expect("should decode");
        assert!(art.width <= MAX_EDGE && art.height <= MAX_EDGE, "{}x{}", art.width, art.height);
        assert_eq!(art.rgba.len(), (art.width * art.height * 4) as usize);
        assert!(art.accent[0] > 150, "accent was {:?}", art.accent);
    }
}
