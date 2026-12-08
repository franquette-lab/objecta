use serde::{Deserialize, Serialize};
use windows::{
    core::Result,
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecomposedItem {
    pub temp_id: String,
    pub parent_temp_id: Option<String>,
    pub object_type: String, // "text", "table", "group"
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub content: String,
}

struct WordBox {
    x: f64,
    y: f64,
    _w: f64,
    h: f64,
    text: String,
}

/// Analyse une image PNG et la décompose en objets et groupes logiques autonomes pour le canvas Objecta
pub fn decompose_image_to_objects(
    png_bytes: &[u8],
    origin_x: f64,
    origin_y: f64,
) -> Result<Vec<DecomposedItem>> {
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let res = (|| -> Result<Vec<DecomposedItem>> {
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
                let clean = word
                    .Text()?
                    .to_string_lossy()
                    .replace("0/0", "%")
                    .replace("o/o", "%")
                    .replace("n0", "n°")
                    .replace("N0", "N°");
                words.push(WordBox {
                    x: r.X as f64,
                    y: r.Y as f64,
                    _w: r.Width as f64,
                    h: r.Height as f64,
                    text: clean,
                });
            }
        }

        words.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

        // Regroupe en lignes visuelles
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

        // Facteur d'échelle confortable sur le canvas (largeur ~ 620px)
        let scale = if img_w > 0.0 { 620.0 / img_w } else { 1.0 };

        let mut items: Vec<DecomposedItem> = Vec::new();
        let root_group_id = "grp-root".to_string();

        // Repère l'en-tête du tableau
        let mut table_header_idx = None;
        let mut col_anchors: Vec<f64> = Vec::new();
        for (idx, row) in visual_rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let upper: String = row
                .iter()
                .map(|w| w.text.to_uppercase())
                .collect::<Vec<_>>()
                .join(" ");
            if upper.contains("DESCRIPTION") && (upper.contains("PRIX") || upper.contains("TOTAL")) {
                table_header_idx = Some(idx);
                col_anchors = row.iter().map(|w| w.x).collect();
                break;
            }
        }

        let mut header_lines = Vec::new();
        let mut sender_lines = Vec::new();
        let mut client_lines = Vec::new();
        let mut table_matrix: Vec<Vec<String>> = Vec::new();
        let mut totals_lines = Vec::new();
        let mut payment_left_lines = Vec::new();
        let mut payment_right_lines = Vec::new();
        let mut footer_lines = Vec::new();

//      let mut table_y_px = img_h * 0.35;
//      let mut table_h_px = img_h * 0.32;
        let mut in_table = false;
        let mut after_table = false;

        for (idx, mut row) in visual_rows.into_iter().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
//          let min_x = row.first().map(|w| w.x).unwrap_or(0.0);
            let min_y = row.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);
//          let max_y = row.iter().map(|w| w.y + w.h).fold(0.0, f64::max);
            let line_str = row.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let upper = line_str.to_uppercase();

            if Some(idx) == table_header_idx {
                in_table = true;
//              table_y_px = min_y;
                table_matrix.push(row.iter().map(|w| w.text.clone()).collect());
                continue;
            }

            if in_table {
                if upper.contains("PAIEMENT")
                    || upper.contains("MERCI")
                    || upper.contains("CONDITIONS")
                    || upper.contains("RÈGLEMENT")
                {
                    in_table = false;
                    after_table = true;
                } else if upper.contains("SOUS TOTAL")
                    || upper.contains("SOUS-TOTAL")
                    || upper.contains("TVA")
                    || (upper.contains("TOTAL") && !upper.contains("DESCRIPTION"))
                {
                    // Zone Totaux séparée du tableau de prestations pour être un objet indépendant
                    totals_lines.push(line_str);
//                  table_h_px = (min_y - table_y_px).max(160.0);
                    continue;
                } else {
                    let n_cols = col_anchors.len().max(1);
                    let mut cells = vec![Vec::new(); n_cols];
                    for w in &row {
                        let mut ci = 0;
                        for (i, &ax) in col_anchors.iter().enumerate() {
                            if w.x >= ax - 48.0 {
                                ci = i;
                            }
                        }
                        cells[ci].push(w.text.clone());
                    }
                    table_matrix.push(cells.into_iter().map(|c| c.join(" ")).collect());
//                  table_h_px = (max_y - table_y_px).max(160.0);
                    continue;
                }
            }

            if !after_table && table_header_idx.map(|ti| idx < ti).unwrap_or(true) {
                // Zone supérieure (avant le tableau)
                if min_y < img_h * 0.24 {
                    header_lines.push(line_str);
                } else {
                    // Sépare colonne gauche (Émetteur) et colonne droite (Destinataire)
                    let mid_x = img_w * 0.48;
                    let left_words: Vec<String> = row
                        .iter()
                        .filter(|w| w.x < mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    let right_words: Vec<String> = row
                        .iter()
                        .filter(|w| w.x >= mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    if !left_words.is_empty() {
                        sender_lines.push(left_words.join(" "));
                    }
                    if !right_words.is_empty() {
                        client_lines.push(right_words.join(" "));
                    }
                }
            } else {
                // Zone inférieure (après le tableau)
                if upper.contains("MERCI") {
                    footer_lines.push(line_str);
                } else {
                    let mid_x = img_w * 0.48;
                    let left_words: Vec<String> = row
                        .iter()
                        .filter(|w| w.x < mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    let right_words: Vec<String> = row
                        .iter()
                        .filter(|w| w.x >= mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    if !left_words.is_empty() {
                        payment_left_lines.push(left_words.join(" "));
                    }
                    if !right_words.is_empty() {
                        payment_right_lines.push(right_words.join(" "));
                    }
                }
            }
        }

        let doc_w = (img_w * scale).round();
        let mut cursor_y = origin_y + 44.0;

        // 1. Objet Titre & Référence (TitleObject)
        if !header_lines.is_empty() {
            items.push(DecomposedItem {
                temp_id: "obj-title".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "text".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: 85.0,
                content: header_lines.join("\n"),
            });
            cursor_y += 100.0;
        }
        // 2. Sous-Groupes Coordonnées Émetteur (gauche) & Destinataire (droite)
        let col_w = (doc_w - 60.0) / 2.0;
        if !sender_lines.is_empty() {
            items.push(DecomposedItem {
                temp_id: "grp-sender".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "group".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: col_w,
                height: 155.0,
                content: "Émetteur".to_string(),
            });
            items.push(DecomposedItem {
                temp_id: "obj-sender-txt".to_string(),
                parent_temp_id: Some("grp-sender".to_string()),
                object_type: "text".to_string(),
                x: origin_x + 30.0,
                y: cursor_y + 38.0,
                width: col_w - 20.0,
                height: 105.0,
                content: sender_lines.join("\n"),
            });
        }

        if !client_lines.is_empty() {
            items.push(DecomposedItem {
                temp_id: "grp-client".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "group".to_string(),
                x: origin_x + 40.0 + col_w,
                y: cursor_y,
                width: col_w,
                height: 155.0,
                content: "Client / Destinataire".to_string(),
            });
            items.push(DecomposedItem {
                temp_id: "obj-client-txt".to_string(),
                parent_temp_id: Some("grp-client".to_string()),
                object_type: "text".to_string(),
                x: origin_x + 50.0 + col_w,
                y: cursor_y + 38.0,
                width: col_w - 20.0,
                height: 105.0,
                content: client_lines.join("\n"),
            });
        }
        cursor_y += 170.0;

        // 3. Tableau des Prestations (TableObject autonome)
        if !table_matrix.is_empty() {
            let tbl_h = (table_matrix.len() as f64 * 34.0 + 36.0).max(220.0);
            items.push(DecomposedItem {
                temp_id: "obj-table".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "table".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: tbl_h,
                content: serde_json::to_string(&table_matrix).unwrap_or_else(|_| "[]".to_string()),
            });
            cursor_y += tbl_h + 16.0;
        }

        // 4. Zone Totaux (Groupe indépendant à droite)
        if !totals_lines.is_empty() {
            let tot_w = 260.0;
            items.push(DecomposedItem {
                temp_id: "grp-totals".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "group".to_string(),
                x: origin_x + doc_w - tot_w - 20.0,
                y: cursor_y,
                width: tot_w,
                height: 135.0,
                content: "Zone Totaux".to_string(),
            });
            items.push(DecomposedItem {
                temp_id: "obj-totals-txt".to_string(),
                parent_temp_id: Some("grp-totals".to_string()),
                object_type: "text".to_string(),
                x: origin_x + doc_w - tot_w - 10.0,
                y: cursor_y + 38.0,
                width: tot_w - 20.0,
                height: 85.0,
                content: totals_lines.join("\n"),
            });
            cursor_y += 150.0;
        }

        // 5. Informations & Conditions de Paiement (2 sous-groupes côte à côte)
        if !payment_left_lines.is_empty() || !payment_right_lines.is_empty() {
            if !payment_left_lines.is_empty() {
                items.push(DecomposedItem {
                    temp_id: "grp-pay-info".to_string(),
                    parent_temp_id: Some(root_group_id.clone()),
                    object_type: "group".to_string(),
                    x: origin_x + 20.0,
                    y: cursor_y,
                    width: col_w,
                    height: 120.0,
                    content: "Informations de paiement".to_string(),
                });
                items.push(DecomposedItem {
                    temp_id: "obj-pay-info-txt".to_string(),
                    parent_temp_id: Some("grp-pay-info".to_string()),
                    object_type: "text".to_string(),
                    x: origin_x + 30.0,
                    y: cursor_y + 38.0,
                    width: col_w - 20.0,
                    height: 70.0,
                    content: payment_left_lines.join("\n"),
                });
            }
            if !payment_right_lines.is_empty() {
                items.push(DecomposedItem {
                    temp_id: "grp-pay-cond".to_string(),
                    parent_temp_id: Some(root_group_id.clone()),
                    object_type: "group".to_string(),
                    x: origin_x + 40.0 + col_w,
                    y: cursor_y,
                    width: col_w,
                    height: 120.0,
                    content: "Conditions de paiement".to_string(),
                });
                items.push(DecomposedItem {
                    temp_id: "obj-pay-cond-txt".to_string(),
                    parent_temp_id: Some("grp-pay-cond".to_string()),
                    object_type: "text".to_string(),
                    x: origin_x + 50.0 + col_w,
                    y: cursor_y + 38.0,
                    width: col_w - 20.0,
                    height: 70.0,
                    content: payment_right_lines.join("\n"),
                });
            }
            cursor_y += 135.0;
        }

        // 6. Pied de page
        if !footer_lines.is_empty() {
            items.push(DecomposedItem {
                temp_id: "obj-footer".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "text".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: 55.0,
                content: footer_lines.join("\n"),
            });
            cursor_y += 70.0;
        }

        // 7. Conteneur Racine englobant l'ensemble des objets et sous-groupes
        let root_title = header_lines
            .first()
            .cloned()
            .unwrap_or_else(|| "Document décomposé".to_string());

        items.push(DecomposedItem {
            temp_id: root_group_id,
            parent_temp_id: None,
            object_type: "group".to_string(),
            x: origin_x,
            y: origin_y,
            width: doc_w,
            height: (cursor_y - origin_y + 16.0).max(400.0),
            content: root_title,
        });

        Ok(items)
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    res
}
