use image::{GenericImageView, ImageFormat};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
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
    ImageFragment {
        #[serde(rename = "sourceArea")]
        source_area: Rect,
        #[serde(rename = "dataUrl")]
        data_url: String,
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

/// Reconstruit le document en mode hybride : texte/tableau si confidence >= 0.95, sinon fragment bitmap exact
pub fn build_document_replica_from_png(png_bytes: &[u8]) -> Result<DocumentReplicaPayload> {
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let res = (|| -> Result<DocumentReplicaPayload> {
        let dyn_img = image::load_from_memory(png_bytes)
            .map_err(|_| windows::core::Error::empty())?;
        let img_w = dyn_img.width() as f64;
        let img_h = dyn_img.height() as f64;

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

        // Extraction brute sans aucune altération ni remplacement de caractère
        let mut words = Vec::new();
        for line in ocr_result.Lines()? {
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let raw_text = word.Text()?.to_string_lossy();
                let conf = estimate_word_confidence(&raw_text, r.Height as f64);

                words.push(WordBox {
                    x: r.X as f64,
                    y: r.Y as f64,
                    w: r.Width as f64,
                    h: r.Height as f64,
                    text: raw_text,
                    confidence: conf,
                });
            }
        }

        // Tri vertical puis horizontal
        words.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupement en lignes visuelles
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
        let mut table_min_confidence = 1.0_f64;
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
                    let row_conf = row
                        .iter()
                        .map(|w| w.confidence)
                        .fold(1.0_f64, f64::min);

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

                    let row_strings: Vec<String> = cells.into_iter().map(|c| c.join(" ")).collect();

                    // Si la ligne contient un symbole illisible (ex: 0/0) ou une cellule finale manquante
                    // sur une ligne chiffrée, sa confiance chute sous 0.95 -> préservée en image-fragment
                    let has_missing_total_cell =
                        row_strings.last().map(|s| s.trim().is_empty()).unwrap_or(true);
                    let effective_row_conf = if has_missing_total_cell {
                        0.72
                    } else {
                        row_conf
                    };

                    if effective_row_conf < 0.95 {
                        // Crée un fragment image exact de cette ligne du tableau pour ne rien perdre
                        if let Some(ref tb) = table_bounds {
                            let frag_area = Rect {
                                x: tb.x,
                                y: min_y - 6.0,
                                width: tb.width,
                                height: (max_y - min_y) + 14.0,
                            };
                            if let Some(data_url) = crop_to_data_url(&dyn_img, &frag_area) {
                                layout_items.push(LayoutItem {
                                    id: format!("frag-{:03}", item_counter),
                                    bounds: frag_area.clone(),
                                    confidence: effective_row_conf,
                                    content: ContentKind::ImageFragment {
                                        source_area: frag_area,
                                        data_url,
                                    },
                                    style: default_style(12.0, 400, "left"),
                                });
                                item_counter += 1;
                            }
                        }
                        // Conserve aussi la ligne vide/brute dans le tableau pour garder l'espacement vertical
                        table_rows_data.push(vec![String::new(); n_cols]);
                    } else {
                        table_min_confidence = table_min_confidence.min(effective_row_conf);
                        table_rows_data.push(row_strings);
                    }

                    if let Some(ref mut tb) = table_bounds {
                        tb.height = (max_y + 12.0) - tb.y;
                    }
                    continue;
                }
            }

            // Hors tableau : segmente en blocs autonomes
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
                let min_conf = seg.iter().map(|w| w.confidence).fold(1.0_f64, f64::min);
                let text_val = seg
                    .into_iter()
                    .map(|w| w.text)
                    .collect::<Vec<_>>()
                    .join(" ");

                // Mode hybride obligatoire : si confidence < 0.95, bascule en image-fragment exact
                if min_conf < 0.95 {
                    let area = Rect {
                        x: (sx - 4.0).max(0.0),
                        y: (sy - 4.0).max(0.0),
                        width: (sw + 8.0).min(img_w - sx),
                        height: (sh + 8.0).min(img_h - sy),
                    };
                    if let Some(data_url) = crop_to_data_url(&dyn_img, &area) {
                        layout_items.push(LayoutItem {
                            id: format!("frag-{:03}", item_counter),
                            bounds: area.clone(),
                            confidence: (min_conf * 100.0).round() / 100.0,
                            content: ContentKind::ImageFragment {
                                source_area: area,
                                data_url,
                            },
                            style: default_style(12.0, 400, "left"),
                        });
                        item_counter += 1;
                    }
                    continue;
                }

                let is_title = sh > avg_h * 1.35 || text_val.to_uppercase() == "FACTURE";
                let font_size = (sh * 0.88).clamp(11.0, 56.0).round();
                let align = if sx > img_w * 0.55 { "right" } else { "left" };

                layout_items.push(LayoutItem {
                    id: format!("obj-{:03}", item_counter),
                    bounds: Rect {
                        x: sx,
                        y: sy,
                        width: sw.max(30.0),
                        height: sh.max(16.0),
                    },
                    confidence: (min_conf * 100.0).round() / 100.0,
                    content: ContentKind::Text { content: text_val },
                    style: default_style(font_size, if is_title { 700 } else { 400 }, align),
                });
                item_counter += 1;
            }
        }

        // Insertion de l'objet tableau unique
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
                confidence: (table_min_confidence * 100.0).round() / 100.0,
                content: ContentKind::Table {
                    columns: table_columns,
                    col_widths,
                    rows: table_rows_data,
                },
                style: default_style(13.0, 400, "left"),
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

/// Évalue la confiance OCR d'un mot sans modifier son contenu
fn estimate_word_confidence(raw: &str, height_px: f64) -> f64 {
    // Détecte les artefacts connus d'OCR ambigu (ex: "0/0" au lieu de "%", "n0" au lieu de "n°", caractères isolés)
    if raw.contains("0/0") || raw.contains("o/o") || raw.contains("n0") || raw.contains("N0") {
        return 0.78;
    }
    if height_px < 11.0 {
        return 0.88;
    }
    0.98
}

/// Découpe une zone exacte de l'image source en Data URL PNG base64
fn crop_to_data_url(img: &image::DynamicImage, area: &Rect) -> Option<String> {
    let x = area.x.max(0.0).round() as u32;
    let y = area.y.max(0.0).round() as u32;
    let w = (area.width.round() as u32).min(img.width().saturating_sub(x));
    let h = (area.height.round() as u32).min(img.height().saturating_sub(y));
    if w == 0 || h == 0 {
        return None;
    }

    let cropped = img.crop_imm(x, y, w, h);
    let mut buf = Vec::new();
    cropped
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .ok()?;
    Some(format!("data:image/png;base64,{}", base64_encode(&buf)))
}

fn base64_encode(data: &[u8]) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = if chunk.len() > 1 { chunk[1] as usize } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as usize } else { 0 };
        out.push(CHARS[b0 >> 2] as char);
        out.push(CHARS[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(if chunk.len() > 1 {
            CHARS[((b1 & 0x0f) << 2) | (b2 >> 6)] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            CHARS[b2 & 0x3f] as char
        } else {
            '='
        });
    }
    out
}

fn default_style(font_size: f64, font_weight: u16, align: &str) -> Style {
    Style {
        font_family: "Inter, Segoe UI, sans-serif".to_string(),
        font_size,
        font_weight,
        italic: false,
        underline: false,
        color: "#1e293b".to_string(),
        align: align.to_string(),
    }
}
