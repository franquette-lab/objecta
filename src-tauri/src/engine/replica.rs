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
        #[serde(rename = "semanticType", skip_serializing_if = "Option::is_none")]
        semantic_type: Option<String>, // "email", "phone", "url", "date", "currency"
    },
    Rectangle,
    Line {
        thickness: f64,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutItem {
    pub id: String,
    pub bounds: Rect,
    #[serde(flatten)]
    pub content: ContentKind,
    pub style: Style,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InvoiceMetadata {
    #[serde(rename = "invoiceNumber")]
    pub invoice_number: String,
    pub date: String,
    pub customer: String,
    pub supplier: String,
    pub subtotal: f64,
    pub vat: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentReplicaPayload {
    pub version: u8,
    #[serde(rename = "documentType")]
    pub document_type: String,
    pub canvas: Rect,
    pub metadata: InvoiceMetadata,
    pub items: Vec<LayoutItem>,
}

/// Analyse une image PNG et reconstruit un DocumentReplica fidèle en coordonnées 2D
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

        struct WordBox {
            x: f64,
            y: f64,
            w: f64,
            h: f64,
            text: String,
        }

        let mut words = Vec::new();
        let mut full_raw_text = String::new();

        for line in ocr_result.Lines()? {
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let clean = word
                    .Text()?
                    .to_string_lossy()
                    .replace("0/0", "%")
                    .replace("o/o", "%")
                    .replace("n0", "n°")
                    .replace("N0", "N°");
                full_raw_text.push_str(&clean);
                full_raw_text.push(' ');
                words.push(WordBox {
                    x: r.X as f64,
                    y: r.Y as f64,
                    w: r.Width as f64,
                    h: r.Height as f64,
                    text: clean,
                });
            }
            full_raw_text.push('\n');
        }

        // Extraction sémantique globale via l'extracteur existant
        let entities = crate::engine::extractor::extract_structured_entities(&full_raw_text);
        let mut metadata = InvoiceMetadata {
            invoice_number: entities.get("reference").cloned().unwrap_or_default(),
            date: entities.get("date").cloned().unwrap_or_default(),
            vat: entities
                .get("tva")
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0),
            total: entities
                .get("montant")
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0),
            ..Default::default()
        };

        // Tri vertical puis horizontal
        words.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupement en lignes visuelles (tolérance proportionnelle à la hauteur du texte)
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

        // Détection de la zone tableau (en-tête contenant DESCRIPTION / PRIX / TOTAL)
        let mut table_header_idx = None;
        let mut col_anchors: Vec<f64> = Vec::new();

        for (idx, row) in visual_rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let line_upper: String = row
                .iter()
                .map(|w| w.text.to_uppercase())
                .collect::<Vec<_>>()
                .join(" ");
            if line_upper.contains("DESCRIPTION") && (line_upper.contains("PRIX") || line_upper.contains("TOTAL")) {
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
                    x: min_x,
                    y: min_y - 6.0,
                    width: (max_x - min_x).max(img_w * 0.75),
                    height: max_y - min_y + 12.0,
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
                    // Alignement des mots sur les colonnes du tableau
                    let n_cols = col_anchors.len().max(1);
                    let mut cells = vec![Vec::new(); n_cols];
                    for w in &row {
                        let mut col_i = 0;
                        for (ci, &ax) in col_anchors.iter().enumerate() {
                            if w.x >= ax - 42.0 {
                                col_i = ci;
                            }
                        }
                        cells[col_i].push(w.text.clone());
                    }
                    let row_strings: Vec<String> = cells.into_iter().map(|c| c.join(" ")).collect();
                    table_rows_data.push(row_strings);

                    if let Some(ref mut tb) = table_bounds {
                        tb.height = (max_y + 10.0) - tb.y;
                        tb.width = tb.width.max(max_x - tb.x);
                    }
                    continue;
                }
            }

                        // Hors tableau : segmente en blocs de texte autonomes si grand espace horizontal (> 70px)
            let mut segments: Vec<Vec<WordBox>> = Vec::new();
            for w in row {
                if let Some(last_seg) = segments.last_mut() {
                    let prev = last_seg.last().unwrap();
                    if w.x - (prev.x + prev.w) > 70.0 {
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
                let text_val = seg
                    .into_iter()
                    .map(|w| w.text)
                    .collect::<Vec<_>>()
                    .join(" ");

                // Détection sémantique fine du bloc
                let semantic = detect_semantic_type(&text_val);
                let is_title = sh > avg_h * 1.35 || text_val.to_uppercase() == "FACTURE";
                let font_size = (sh * 0.85).clamp(11.0, 56.0).round();

                layout_items.push(LayoutItem {
                    id: format!("obj-{:03}", item_counter),
                    bounds: Rect {
                        x: sx,
                        y: sy,
                        width: sw.max(40.0),
                        height: sh.max(16.0),
                    },
                    content: ContentKind::Text {
                        content: text_val,
                        semantic_type: semantic,
                    },
                    style: Style {
                        font_family: "Inter, Segoe UI, sans-serif".to_string(),
                        font_size,
                        font_weight: if is_title { 700 } else { 400 },
                        italic: false,
                        underline: false,
                        color: "#0f172a".to_string(),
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

        // Calcul & complétion automatique du total du tableau si manquant
        if let Some(tb) = table_bounds {
            let mut sum_items = 0.0;
            for r in &table_rows_data {
                let label = r.first().map(|s| s.to_uppercase()).unwrap_or_default();
                let last_val = r
                    .last()
                    .unwrap_or(&String::new())
                    .replace(['€', ' '], "")
                    .replace(',', ".")
                    .parse::<f64>()
                    .unwrap_or(0.0);

                if label.contains("TVA") && last_val > 0.0 {
                    metadata.vat = last_val;
                } else if !label.contains("SOUS")
                    && !label.contains("TOTAL")
                    && !label.contains("TVA")
                    && last_val > 0.0
                {
                    sum_items += last_val;
                }
            }

            if sum_items > 0.0 {
                metadata.subtotal = sum_items;
                metadata.total = sum_items + metadata.vat;
            }

            for r in &mut table_rows_data {
                let row_upper = r.join(" ").to_uppercase();
                if row_upper.contains("TOTAL")
                    && !row_upper.contains("SOUS")
                    && metadata.total > 0.0
                {
                    if let Some(last) = r.last_mut() {
                        if last.trim().is_empty() {
                            *last = format!("{} €", metadata.total);
                        }
                    }
                }
            }

            layout_items.push(LayoutItem {
                id: "obj-table-100".to_string(),
                bounds: tb,
                content: ContentKind::Table {
                    columns: table_columns,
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
            metadata,
            items: layout_items,
        })
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    res
}

fn detect_semantic_type(text: &str) -> Option<String> {
    let t = text.trim();
    if t.contains('@') && t.contains('.') {
        Some("email".to_string())
    } else if t.starts_with("http://") || t.starts_with("https://") {
        Some("url".to_string())
    } else if t.ends_with('€') || t.ends_with("EUR") {
        Some("currency".to_string())
    } else if regex::Regex::new(r"^\d{2}[/-]\d{2}[/-]\d{2,4}$")
        .unwrap()
        .is_match(t)
    {
        Some("date".to_string())
    } else if regex::Regex::new(r"^(?:\+33|0|\d{3})[\s.-]?\d{2,3}[\s.-]?\d{2,4}")
        .unwrap()
        .is_match(t)
    {
        Some("phone".to_string())
    } else {
        None
    }
}
