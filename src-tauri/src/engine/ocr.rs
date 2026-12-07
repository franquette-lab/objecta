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

/// Extrait le texte ligne par ligne en respectant l'alignement horizontal (idéal pour tableaux/factures)
pub fn extract_spatial_rows_from_png(png_bytes: &[u8]) -> Result<Vec<String>> {
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let result = (|| -> Result<Vec<String>> {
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

        // Récupère chaque mot avec ses coordonnées (x, y)
        let mut words: Vec<(f32, f32, String)> = Vec::new();
        for line in ocr_result.Lines()? {
            for word in line.Words()? {
                let rect = word.BoundingRect()?;
                words.push((rect.X, rect.Y, word.Text()?.to_string_lossy()));
            }
        }

        // Trie de haut en bas (Y)
        words.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupe les mots situés sur la même ligne horizontale (tolérance verticale de 14 px)
        let mut rows: Vec<Vec<(f32, String)>> = Vec::new();
        let mut row_ys: Vec<f32> = Vec::new();

        for (x, y, text) in words {
            if let Some(idx) = row_ys.iter().position(|&ry| (ry - y).abs() <= 14.0) {
                rows[idx].push((x, text));
            } else {
                row_ys.push(y);
                rows.push(vec![(x, text)]);
            }
        }

        // Pour chaque ligne, trie de gauche à droite (X) et sépare les colonnes éloignées par " | "
        let mut formatted_rows = Vec::new();
        for mut row in rows {
            row.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut line_str = String::new();
            let mut prev_end_x = -1.0_f32;

            for (x, word_text) in row {
                if prev_end_x >= 0.0 {
                    let gap = x - prev_end_x;
                    if gap > 45.0 {
                        line_str.push_str("  |  ");
                    } else {
                        line_str.push(' ');
                    }
                }
                line_str.push_str(&word_text);
                prev_end_x = x + (word_text.chars().count() as f32 * 8.0);
            }
            formatted_rows.push(line_str);
        }

        Ok(formatted_rows)
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    result
}

