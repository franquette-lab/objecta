use windows::{
    core::Result,
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

/// Extrait le texte d'une image PNG (en octets) via l'OCR natif de Windows
pub fn extract_text_from_png(png_bytes: &[u8]) -> Result<String> {
    // Initialise WinRT sur le thread courant pour autoriser les API Windows.Media.Ocr
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let result = (|| -> Result<String> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png_bytes)?;
        writer.StoreAsync()?.join()?;
        writer.FlushAsync()?.join()?;
        stream.Seek(0)?;

        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let bitmap = decoder.GetSoftwareBitmapAsync()?.join()?;

        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let ocr_result = engine.RecognizeAsync(&bitmap)?.join()?;

        let lines = ocr_result.Lines()?;
        let mut extracted = Vec::new();
        for line in lines {
            extracted.push(line.Text()?.to_string_lossy());
        }

        Ok(extracted.join("\n"))
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    result
}
