//! Capturing a screen region and recognising the text in it.
//!
//! Windows ships an OCR engine, so there is no model to bundle and nothing to download:
//! the whole feature is a `BitBlt`, a pixel format conversion, and one WinRT call.

use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};

use super::{ocr_scale, tidy};
use crate::platform::PxRect;

/// A captured region, ready to recognise: width, height, and BGRA pixels.
pub type Capture = (u32, u32, Vec<u8>);

/// Copies a region of the screen into a BGRA buffer.
///
/// Separate from [`recognise`] because the two belong on different threads: the pixels
/// must be grabbed before the next frame paints, or the selector's own dimming ends up
/// in the capture, while recognition takes long enough to hitch the overlay.
pub fn capture(region: PxRect) -> Option<Capture> {
    if region.w <= 0 || region.h <= 0 {
        return None;
    }
    let width = region.w as u32;
    let height = region.h as u32;

    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }

        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, region.w, region.h);
        let result = (|| {
            if memory.is_invalid() || bitmap.is_invalid() {
                return None;
            }
            let previous = SelectObject(memory, bitmap.into());

            let copied =
                BitBlt(memory, 0, 0, region.w, region.h, Some(screen), region.x, region.y, SRCCOPY);

            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: region.w,
                    // Negative for top-down rows; a DIB is bottom-up by default and the
                    // capture would arrive upside down.
                    biHeight: -region.h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bytes = vec![0u8; (width * height * 4) as usize];
            let read = GetDIBits(
                memory,
                bitmap,
                0,
                height,
                Some(bytes.as_mut_ptr().cast()),
                &raw mut header,
                DIB_RGB_COLORS,
            );

            SelectObject(memory, previous);

            if copied.is_err() || read == 0 {
                return None;
            }
            // `BitBlt` from the screen leaves the alpha byte undefined, and the OCR
            // engine treats a zero alpha as transparent and sees nothing at all.
            let (pixels, _) = bytes.as_chunks_mut::<4>();
            for pixel in pixels {
                pixel[3] = 0xFF;
            }
            Some((width, height, bytes))
        })();

        if !bitmap.is_invalid() {
            let _ = DeleteObject(bitmap.into());
        }
        if !memory.is_invalid() {
            let _ = DeleteDC(memory);
        }
        ReleaseDC(None, screen);

        result
    }
}

/// Hands a captured buffer to the system OCR engine.
///
/// Every step is allowed to fail quietly. The engine is absent on a Windows install with
/// no OCR language pack, which is a legitimate configuration rather than an error, and
/// there is nothing useful to do about it beyond leaving the clipboard alone.
pub fn recognise((width, height, bgra): Capture) -> Option<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;

    let max = OcrEngine::MaxImageDimension().unwrap_or(0);
    let (width, height, bgra) = match ocr_scale(width, height, max) {
        None => (width, height, bgra),
        Some(scale) => downscale(width, height, &bgra, scale)?,
    };

    // `CreateFromByteArray` rather than building an `IBuffer` by hand: the alternative is
    // implementing `IBufferByteAccess`, for one copy that happens once per capture.
    let buffer = CryptographicBuffer::CreateFromByteArray(&bgra).ok()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
    )
    .ok()?;

    let result = engine.RecognizeAsync(&bitmap).ok()?.join().ok()?;
    let text = tidy(&result.Text().ok()?.to_string_lossy());
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Scales a BGRA buffer down to fit the engine's limit.
fn downscale(width: u32, height: u32, bgra: &[u8], scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    let new_w = ((width as f32 * scale).round() as u32).max(1);
    let new_h = ((height as f32 * scale).round() as u32).max(1);

    // `image` works in RGBA, so the channel swap goes out and comes back.
    let mut rgba = bgra.to_vec();
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for pixel in pixels {
        pixel.swap(0, 2);
    }
    let source = image::RgbaImage::from_raw(width, height, rgba)?;
    let resized = image::imageops::resize(
        &source,
        new_w,
        new_h,
        // Lanczos rather than Triangle: this is text, and the engine's accuracy depends
        // on the edges surviving the resize.
        image::imageops::FilterType::Lanczos3,
    );

    let mut out = resized.into_raw();
    let (pixels, _) = out.as_chunks_mut::<4>();
    for pixel in pixels {
        pixel.swap(0, 2);
    }
    Some((new_w, new_h, out))
}
