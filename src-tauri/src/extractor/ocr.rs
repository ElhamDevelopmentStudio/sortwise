//! Cross-platform offline OCR abstraction.
//! - Windows: uses the built-in WinRT `Windows.Media.Ocr` API (zero external binaries, 100% offline).
//! - macOS / Linux: clean trait stub ready for Apple Vision (`VNRecognizeTextRequest`) or Tesseract.

pub trait OcrEngine: Send + Sync {
    fn is_available(&self) -> bool;
    fn recognize_image_bytes(&self, bytes: &[u8]) -> Result<String, String>;
}

pub fn default_ocr_engine() -> Box<dyn OcrEngine> {
    #[cfg(target_os = "windows")]
    {
        Box::new(WindowsNativeOcr)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Box::new(UnsupportedOcr)
    }
}

#[cfg(target_os = "windows")]
pub struct WindowsNativeOcr;

#[cfg(target_os = "windows")]
impl OcrEngine for WindowsNativeOcr {
    fn is_available(&self) -> bool {
        use windows::Media::Ocr::OcrEngine as WinOcrEngine;
        WinOcrEngine::TryCreateFromUserProfileLanguages().is_ok()
    }

    fn recognize_image_bytes(&self, bytes: &[u8]) -> Result<String, String> {
        use windows::Graphics::Imaging::BitmapDecoder;
        use windows::Media::Ocr::OcrEngine as WinOcrEngine;
        use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

        if bytes.is_empty() {
            return Ok(String::new());
        }

        let engine = WinOcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| format!("Windows OCR unavailable: {e}"))?;

        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("Failed to create OCR stream: {e}"))?;
        let writer = DataWriter::CreateDataWriter(&stream)
            .map_err(|e| format!("Failed to create OCR writer: {e}"))?;
        writer
            .WriteBytes(bytes)
            .map_err(|e| format!("Failed to write image bytes: {e}"))?;
        writer
            .StoreAsync()
            .map_err(|e| format!("StoreAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("StoreAsync wait failed: {e}"))?;
        writer
            .FlushAsync()
            .map_err(|e| format!("FlushAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("FlushAsync wait failed: {e}"))?;
        let _ = writer.DetachStream();
        stream
            .Seek(0)
            .map_err(|e| format!("Stream seek failed: {e}"))?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| format!("BitmapDecoder init failed: {e}"))?
            .get()
            .map_err(|e| format!("Unsupported or corrupt image for OCR: {e}"))?;

        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("Failed to decode bitmap: {e}"))?;

        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("OCR RecognizeAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("OCR recognition failed: {e}"))?;

        let text = result
            .Text()
            .map_err(|e| format!("Failed to read OCR text: {e}"))?
            .to_string();

        Ok(text)
    }
}

#[cfg(not(target_os = "windows"))]
pub struct UnsupportedOcr;

#[cfg(not(target_os = "windows"))]
impl OcrEngine for UnsupportedOcr {
    fn is_available(&self) -> bool {
        false
    }

    fn recognize_image_bytes(&self, _bytes: &[u8]) -> Result<String, String> {
        Err("Offline OCR is not yet configured for this operating system.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_handles_empty_or_invalid_bytes_gracefully() {
        let engine = default_ocr_engine();
        let _ = engine.is_available();
        let res = engine.recognize_image_bytes(b"not a real image");
        assert!(res.is_err());
    }
}
