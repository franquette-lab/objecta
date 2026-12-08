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

/// Extrait le texte ligne par ligne en alignant les mots sur les colonnes détectées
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



        let mut words: Vec<(f32, f32, String)> = Vec::new();
        for line in ocr_result.Lines()? {
            for word in line.Words()? {
                let rect = word.BoundingRect()?;
                let cleaned_word = word
                    .Text()?
                    .to_string_lossy()
                    .replace("0/0", "%")
                    .replace("o/o", "%")
                    .replace("n0", "n°")
                    .replace("N0", "N°");
                words.push((rect.X, rect.Y, cleaned_word));
            }
        }



        

        words.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupe par ligne horizontale (tolérance Y = 14 px)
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

        // Repère les positions X des en-têtes de colonnes (DESCRIPTION, PRIX, QUANTITE, TOTAL)
        let mut col_anchors: Vec<f32> = Vec::new();
        for row in &mut rows {
            row.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let row_upper: String = row.iter().map(|(_, t)| t.to_uppercase()).collect::<Vec<_>>().join(" ");
            if row_upper.contains("DESCRIPTION") && row_upper.contains("PRIX") {
                col_anchors = row.iter().map(|(x, _)| *x).collect();
                break;
            }
        }

        let mut formatted_rows = Vec::new();
        for mut row in rows {
            row.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

            // Si on a détecté les 4 colonnes d'en-tête et que la ligne se situe dans le tableau
            if col_anchors.len() >= 3 && row[0].0 >= col_anchors[0] - 40.0 {
                let num_cols = col_anchors.len();
                let mut cols: Vec<Vec<String>> = vec![Vec::new(); num_cols];

                for (x, word_text) in row {
                    // Assigne chaque mot à la colonne dont l'ancre X est la plus proche
                    // (avec un biais à gauche pour que la description reste groupée)
                    let mut best_col = 0;
                    for (c_idx, &anchor_x) in col_anchors.iter().enumerate() {
                        if x >= anchor_x - 35.0 {
                            best_col = c_idx;
                        }
                    }
                    cols[best_col].push(word_text);
                }

                let joined_cols: Vec<String> = cols.into_iter().map(|c| c.join(" ")).collect();
                formatted_rows.push(joined_cols.join("  |  "));
            } else {
                let simple_line: String = row.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" ");
                formatted_rows.push(simple_line);
            }
        }

        Ok(formatted_rows)
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    result
}
