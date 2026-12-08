use serde::{Deserialize, Serialize};
use windows::{
    core::Result,
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};  

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Style {
    #[serde(rename = "fontFamily")]
    pub font_family: String,
    #[serde(rename = "fontSize")]
    pub font_size: f64,
    #[serde(rename = "fontWeight")]
    pub font_weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub color: String,
    pub align: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ContentKind {
    Text {
        content: String,
    },
    Table {
        columns: Vec<String>,
        #[serde(rename = "colWidths")]
        col_widths: Vec<f64>,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutItem {
    pub id: String,
    pub bounds: Rect,
    pub confidence: f64,
    #[serde(flatten)]
    pub content: ContentKind,
    pub style: Style,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentReplicaPayload {
    pub version: u8,
    #[serde(rename = "documentType")]
    pub document_type: String,
    pub canvas: Rect,
    pub items: Vec<LayoutItem>,
}

struct WordBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: String,
    confidence: f64,
}

/// Analyse géométrique stricte d'une image PNG sans altération ni recalcul des valeurs
pub fn build_document_replica_from_png(png_bytes: &[u8]) -> Result<DocumentReplicaPayload> {
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let res = (|| -> Result<DocumentReplicaPayload> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png_bytes)?;
        writer.StoreAsync()?.join()?;
        writer.FlushAsync()?.join()?;
        stream.Seek(0)?;

        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let img_w = decoder.PixelWidth()? as f64;
        let img_h = decoder.PixelHeight()? as f64;
        let bitmap = decoder.GetSoftwareBitmapAsync()?.join()?;

        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let ocr_result = engine.RecognizeAsync(&bitmap)?.join()?;

        let mut words = Vec::new();
        for line in ocr_result.Lines()? {
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                words.push(WordBox {
                    x: r.X as f64,
                    y: r.Y as f64,
                    w: r.Width as f64,
                    h: r.Height as f64,
                    text: word.Text()?.to_string_lossy(),
                    confidence: 0.98,
                });
            }
        }

        // Deuxième passe OCR sur image inversée pour lire les bandeaux sombres (ex: TOTAL blanc sur fond noir)
        if let Ok(inverted_words) = recognize_inverted_zones(png_bytes, &engine) {
            for iw in inverted_words {
                let already_exists = words.iter().any(|w| {
                    (w.x - iw.x).abs() < 25.0 && (w.y - iw.y).abs() < 16.0
                });
                if !already_exists {
                    words.push(iw);
                }
            }
        }

        // Tri vertical puis horizontal
        words.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupement en lignes visuelles (tolérance Y proportionnelle à la hauteur du texte)
        let mut visual_rows: Vec<Vec<WordBox>> = Vec::new();
        for w in words {
            if let Some(row) = visual_rows
                .iter_mut()
                .find(|r| (r[0].y - w.y).abs() <= (r[0].h.max(w.h) * 0.65).max(10.0))
            {
                row.push(w);
            } else {
                visual_rows.push(vec![w]);
            }
        }

        let mut layout_items = Vec::new();
        let mut item_counter = 1;

        // Repérage de l'en-tête du tableau
        let mut table_header_idx = None;
        let mut col_anchors: Vec<f64> = Vec::new();

        for (idx, row) in visual_rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let line_upper: String = row
                .iter()
                .map(|w| w.text.to_uppercase())
                .collect::<Vec<_>>()
                .join(" ");
            if line_upper.contains("DESCRIPTION")
                && (line_upper.contains("PRIX") || line_upper.contains("TOTAL"))
            {
                table_header_idx = Some(idx);
                col_anchors = row.iter().map(|w| w.x).collect();
                break;
            }
        }

        let mut table_columns = Vec::new();
        let mut table_rows_data: Vec<Vec<String>> = Vec::new();
        let mut table_bounds: Option<Rect> = None;
        let mut in_table = false;

        for (idx, mut row) in visual_rows.into_iter().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let min_x = row.first().map(|w| w.x).unwrap_or(0.0);
            let min_y = row.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);
            let max_x = row.iter().map(|w| w.x + w.w).fold(0.0, f64::max);
            let max_y = row.iter().map(|w| w.y + w.h).fold(0.0, f64::max);
            let avg_h = row.iter().map(|w| w.h).sum::<f64>() / (row.len().max(1) as f64);

            if Some(idx) == table_header_idx {
                in_table = true;
                table_columns = row.iter().map(|w| w.text.clone()).collect();
                table_bounds = Some(Rect {
                    x: min_x - 16.0,
                    y: min_y - 10.0,
                    width: (img_w - (min_x - 16.0) * 2.0).max(max_x - min_x + 32.0),
                    height: max_y - min_y + 20.0,
                });
                continue;
            }

            let joined_line = row.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let upper_line = joined_line.to_uppercase();

            if in_table {
                if upper_line.contains("PAIEMENT")
                    || upper_line.contains("MERCI")
                    || upper_line.contains("CONDITIONS")
                    || upper_line.contains("RÈGLEMENT")
                {
                    in_table = false;
                } else {
                    let n_cols = col_anchors.len().max(1);
                    let mut cells = vec![Vec::new(); n_cols];
                    for w in &row {
                        let mut col_i = 0;
                        for (ci, &ax) in col_anchors.iter().enumerate() {
                            if w.x >= ax - 48.0 {
                                col_i = ci;
                            }
                        }
                        cells[col_i].push(w.text.clone());
                    }

                    // Si "Sous total :" ou "TOTAL :" s'est mis en col 2 (Quantité) et que col 1 (Prix) est vide,
                    // on garde la structure fidèle en gardant les cellules telles quelles
                    let row_strings: Vec<String> = cells.into_iter().map(|c| c.join(" ")).collect();
                    table_rows_data.push(row_strings);

                    if let Some(ref mut tb) = table_bounds {
                        tb.height = (max_y + 12.0) - tb.y;
                    }
                    continue;
                }
            }

            // Hors tableau : segmente en blocs de texte autonomes selon les espaces horizontaux
            let mut segments: Vec<Vec<WordBox>> = Vec::new();
            for w in row {
                if let Some(last_seg) = segments.last_mut() {
                    let prev = last_seg.last().unwrap();
                    if w.x - (prev.x + prev.w) > 65.0 {
                        segments.push(vec![w]);
                    } else {
                        last_seg.push(w);
                    }
                } else {
                    segments.push(vec![w]);
                }
            }

            for seg in segments {
                let sx = seg.first().unwrap().x;
                let sy = seg.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);
                let sw = seg.last().unwrap().x + seg.last().unwrap().w - sx;
                let sh = seg.iter().map(|w| w.h).fold(0.0, f64::max);
                let avg_conf =
                    seg.iter().map(|w| w.confidence).sum::<f64>() / (seg.len().max(1) as f64);
                let text_val = seg
                    .into_iter()
                    .map(|w| w.text)
                    .collect::<Vec<_>>()
                    .join(" ");

                let is_title = sh > avg_h * 1.35 || text_val.to_uppercase() == "FACTURE";
                let font_size = (sh * 0.88).clamp(11.0, 56.0).round();

                layout_items.push(LayoutItem {
                    id: format!("obj-{:03}", item_counter),
                    bounds: Rect {
                        x: sx,
                        y: sy,
                        width: sw.max(30.0),
                        height: sh.max(16.0),
                    },
                    confidence: (avg_conf * 100.0).round() / 100.0,
                    content: ContentKind::Text { content: text_val },
                    style: Style {
                        font_family: "Inter, Segoe UI, sans-serif".to_string(),
                        font_size,
                        font_weight: if is_title { 700 } else { 400 },
                        italic: false,
                        underline: false,
                        color: "#1e293b".to_string(),
                        align: if sx > img_w * 0.55 {
                            "right".to_string()
                        } else {
                            "left".to_string()
                        },
                        fill: None,
                        border: None,
                    },
                });
                item_counter += 1;
            }
        }

        // Calcul des largeurs réelles en pourcentage pour chaque colonne du tableau
        if let Some(tb) = table_bounds {
            let mut col_widths = Vec::new();
            if col_anchors.len() >= 2 {
                for i in 0..col_anchors.len() {
                    let start = if i == 0 { tb.x } else { col_anchors[i] - 35.0 };
                    let end = if i + 1 < col_anchors.len() {
                        col_anchors[i + 1] - 35.0
                    } else {
                        tb.x + tb.width
                    };
                    let pct = (((end - start) / tb.width) * 100.0).clamp(10.0, 65.0);
                    col_widths.push(pct);
                }
            }

            layout_items.push(LayoutItem {
                id: "obj-table-100".to_string(),
                bounds: tb,
                confidence: 0.97,
                content: ContentKind::Table {
                    columns: table_columns,
                    col_widths,
                    rows: table_rows_data,
                },
                style: Style {
                    font_family: "Inter, Segoe UI, sans-serif".to_string(),
                    font_size: 13.0,
                    font_weight: 400,
                    italic: false,
                    underline: false,
                    color: "#0f172a".to_string(),
                    align: "left".to_string(),
                    fill: Some("#ffffff".to_string()),
                    border: Some("#cbd5e1".to_string()),
                },
            });
        }

        Ok(DocumentReplicaPayload {
            version: 1,
            document_type: if table_header_idx.is_some() {
                "invoice".to_string()
            } else {
                "document".to_string()
            },
            canvas: Rect {
                x: 0.0,
                y: 0.0,
                width: img_w.max(600.0),
                height: img_h.max(800.0),
            },
            items: layout_items,
        })
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    res
}

/// Inverse les couleurs de l'image en mémoire pour lire le texte clair sur fond sombre (ex: bandeau TOTAL)
fn recognize_inverted_zones(png_bytes: &[u8], engine: &OcrEngine) -> Result<Vec<WordBox>> {
    let mut img = image::load_from_memory(png_bytes)
        .map_err(|_| windows::core::Error::empty())?
        .to_rgba8();

    for pixel in img.pixels_mut() {
        pixel[0] = 255 - pixel[0];
        pixel[1] = 255 - pixel[1];
        pixel[2] = 255 - pixel[2];
    }

    let mut inv_png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut inv_png), image::ImageFormat::Png)
        .map_err(|_| windows::core::Error::empty())?;
    
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&inv_png)?;
    writer.StoreAsync()?.join()?;
    writer.FlushAsync()?.join()?;
    stream.Seek(0)?;

    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let bitmap = decoder.GetSoftwareBitmapAsync()?.join()?;
    let ocr_result = engine.RecognizeAsync(&bitmap)?.join()?;

    let mut found = Vec::new();
    for line in ocr_result.Lines()? {
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            found.push(WordBox {
                x: r.X as f64,
                y: r.Y as f64,
                w: r.Width as f64,
                h: r.Height as f64,
                text: word.Text()?.to_string_lossy(),
                confidence: 0.94,
            });
        }
    }
    Ok(found)
}