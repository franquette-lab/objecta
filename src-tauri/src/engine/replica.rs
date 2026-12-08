use serde::{Deserialize, Serialize};
use std::collections::HashMap;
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconstructionDiagnostics {
    pub ocr_blocks: usize,
    pub displayed_blocks: usize,
    pub rendered_object_blocks: usize,
    pub extracted_text: String,
    pub displayed_text: String,
    pub recovered_lines: Vec<String>,
    pub missing_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecompositionResult {
    pub items: Vec<DecomposedItem>,
    pub diagnostics: ReconstructionDiagnostics,
}

#[derive(Clone)]
struct WordBox {
    x: f64,
    y: f64,
    h: f64,
    text: String,
}

/// Décompose une image en objets Objecta granulaires et groupes logiques validés (>= 2 enfants)
pub fn decompose_image_to_objects(
    png_bytes: &[u8],
    origin_x: f64,
    origin_y: f64,
) -> Result<DecompositionResult> {
    let init_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };

    let res = (|| -> Result<DecompositionResult> {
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
                let clean = word.Text()?.to_string_lossy();
                words.push(WordBox {
                    x: r.X as f64,
                    y: r.Y as f64,
                    h: r.Height as f64,
                    text: clean,
                });
            }
        }

        // Passe complémentaire en inversion de contraste pour lire les totaux sur fond sombre (ex: TOTAL 5 580 €)
        if let Ok(inv_words) = recognize_inverted_words(png_bytes, &engine) {
            for iw in inv_words {
                let exists = words
                    .iter()
                    .any(|w| (w.x - iw.x).abs() < 25.0 && (w.y - iw.y).abs() < 16.0);
                if !exists {
                    words.push(iw);
                }
            }
        }

        words.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));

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

        let recognized_lines: Vec<String> = visual_rows
            .iter_mut()
            .map(|row| {
                row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
                row.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ")
            })
            .filter(|line| !line.trim().is_empty())
            .collect();

        let scale = if img_w > 0.0 { 640.0 / img_w } else { 1.0 };
        let mut raw_items: Vec<DecomposedItem> = Vec::new();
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

        let mut title_lines = Vec::new();
        let mut sender_lines = Vec::new();
        let mut client_lines = Vec::new();
        let mut table_matrix: Vec<Vec<String>> = Vec::new();
        let mut totals_lines = Vec::new();
        let mut payment_left_lines = Vec::new();
        let mut payment_right_lines = Vec::new();
        let mut footer_lines = Vec::new();

        let mut in_table = false;
        let mut after_table = false;

        for (idx, mut row) in visual_rows.into_iter().enumerate() {
            row.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
            let min_y = row.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);
            let line_str = row.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let upper = line_str.to_uppercase();

            if Some(idx) == table_header_idx {
                in_table = true;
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
                    totals_lines.push(line_str);
                    continue;
                } else {
                    let n_cols = col_anchors.len().max(1);
                    let mut cells = vec![Vec::new(); n_cols];
                    for w in &row {
                        let mut ci = 0;
                        for (i, &ax) in col_anchors.iter().enumerate() {
                            if w.x >= ax - 32.0 {
                                ci = i;
                            }
                        }
                        cells[ci].push(w.text.clone());
                    }
                    table_matrix.push(cells.into_iter().map(|c| c.join(" ")).collect());
                    continue;
                }
            }

            if !after_table && table_header_idx.map(|ti| idx < ti).unwrap_or(true) {
                if min_y < img_h * 0.24 {
                    title_lines.push(line_str);
                } else {
                    let mid_x = img_w * 0.48;
                    let left_w: Vec<String> = row
                        .iter()
                        .filter(|w| w.x < mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    let right_w: Vec<String> = row
                        .iter()
                        .filter(|w| w.x >= mid_x)
                        .map(|w| w.text.clone())
                        .collect();
                    if !left_w.is_empty() {
                        sender_lines.push(left_w.join(" "));
                    }
                    if !right_w.is_empty() {
                        client_lines.push(right_w.join(" "));
                    }
                }
            } else if upper.contains("MERCI") {
                footer_lines.push(line_str);
            } else {
                let mid_x = img_w * 0.48;
                let left_w: Vec<String> = row
                    .iter()
                    .filter(|w| w.x < mid_x)
                    .map(|w| w.text.clone())
                    .collect();
                let right_w: Vec<String> = row
                    .iter()
                    .filter(|w| w.x >= mid_x)
                    .map(|w| w.text.clone())
                    .collect();
                if !left_w.is_empty() {
                    payment_left_lines.push(left_w.join(" "));
                }
                if !right_w.is_empty() {
                    payment_right_lines.push(right_w.join(" "));
                }
            }
        }

        let doc_w = (img_w * scale).round();
        let mut cursor_y = origin_y + 44.0;
        let mut seq = 1;

        // 1. Titre & Référence (TextObject indépendant)
        if !title_lines.is_empty() {
            raw_items.push(DecomposedItem {
                temp_id: "obj-title".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "text".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: 75.0,
                content: title_lines.join("\n"),
            });
            cursor_y += 90.0;
        }

        // 2. Coordonnées Émetteur & Client : chaque ligne devient un TextObject indépendant dans son groupe
        let col_w = (doc_w - 60.0) / 2.0;
        let sender_h = spawn_grouped_text_lines(
            &mut raw_items,
            &mut seq,
            "grp-sender",
            "Émetteur",
            &root_group_id,
            &sender_lines,
            origin_x + 20.0,
            cursor_y,
            col_w,
        );
        let client_h = spawn_grouped_text_lines(
            &mut raw_items,
            &mut seq,
            "grp-client",
            "Client / Destinataire",
            &root_group_id,
            &client_lines,
            origin_x + 40.0 + col_w,
            cursor_y,
            col_w,
        );
        if sender_h > 0.0 || client_h > 0.0 {
            cursor_y += sender_h.max(client_h) + 18.0;
        }

        // 3. Tableau des prestations (TableObject autonome)
        if !table_matrix.is_empty() {
            let tbl_h = (table_matrix.len() as f64 * 36.0 + 38.0).max(230.0);
            raw_items.push(DecomposedItem {
                temp_id: "obj-table".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "table".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: tbl_h,
                content: serde_json::to_string(&table_matrix).unwrap_or_else(|_| "[]".to_string()),
            });
            cursor_y += tbl_h + 18.0;
        }

        // 4. Zone Totaux (chaque ligne Sous-total, TVA, Total est un TextObject indépendant regroupé)
        let tot_w = 270.0;
        let tot_h = spawn_grouped_text_lines(
            &mut raw_items,
            &mut seq,
            "grp-totals",
            "Zone Totaux",
            &root_group_id,
            &totals_lines,
            origin_x + doc_w - tot_w - 20.0,
            cursor_y,
            tot_w,
        );
        if tot_h > 0.0 {
            cursor_y += tot_h + 18.0;
        }

        // 5. Informations & Conditions de paiement
        let pay_l_h = spawn_grouped_text_lines(
            &mut raw_items,
            &mut seq,
            "grp-pay-info",
            "Informations de paiement",
            &root_group_id,
            &payment_left_lines,
            origin_x + 20.0,
            cursor_y,
            col_w,
        );
        let pay_r_h = spawn_grouped_text_lines(
            &mut raw_items,
            &mut seq,
            "grp-pay-cond",
            "Conditions de paiement",
            &root_group_id,
            &payment_right_lines,
            origin_x + 40.0 + col_w,
            cursor_y,
            col_w,
        );
        if pay_l_h > 0.0 || pay_r_h > 0.0 {
            cursor_y += pay_l_h.max(pay_r_h) + 18.0;
        }

        // 6. Pied de page
        if !footer_lines.is_empty() {
            raw_items.push(DecomposedItem {
                temp_id: "obj-footer".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "text".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: doc_w - 40.0,
                height: 50.0,
                content: footer_lines.join("\n"),
            });
            cursor_y += 64.0;
        }

        // Tout texte OCR qui ne figure dans aucun objet classifié reste visible dans un bloc de secours.
        let extracted_text = recognized_lines.join("\n");
        let classified_text = collect_displayed_text(&raw_items);
        let classified_normalized = normalize_for_comparison(&classified_text);
        let recovered_lines: Vec<String> = recognized_lines
            .iter()
            .filter(|line| {
                let normalized = normalize_for_comparison(line);
                !normalized.is_empty() && !classified_normalized.contains(&normalized)
            })
            .cloned()
            .collect();

        if !recovered_lines.is_empty() {
            let recovery_text = recovered_lines.join("\n");
            let recovery_height = (recovered_lines.len() as f64 * 24.0).max(28.0);
            raw_items.push(DecomposedItem {
                temp_id: "obj-ocr-recovery".to_string(),
                parent_temp_id: Some(root_group_id.clone()),
                object_type: "text".to_string(),
                x: origin_x + 20.0,
                y: cursor_y,
                width: (doc_w - 40.0).max(120.0),
                height: recovery_height,
                content: recovery_text,
            });
            cursor_y += recovery_height + 12.0;
        }

        // 7. Conteneur racine
        let root_title = title_lines
            .first()
            .cloned()
            .unwrap_or_else(|| "Document vivant".to_string());

        raw_items.push(DecomposedItem {
            temp_id: root_group_id,
            parent_temp_id: None,
            object_type: "group".to_string(),
            x: origin_x,
            y: origin_y,
            width: doc_w,
            height: (cursor_y - origin_y + 12.0).max(360.0),
            content: root_title,
        });

        // RÈGLE 2 & 5 : Validation finale — Supprime automatiquement tout groupe avec < 2 enfants
        let items = prune_single_child_groups(raw_items);
        let displayed_text = collect_displayed_text(&items);
        let rendered_object_blocks = items
            .iter()
            .map(|item| match item.object_type.as_str() {
                "text" => item.content.lines().filter(|line| !line.trim().is_empty()).count(),
                "table" => serde_json::from_str::<Vec<Vec<String>>>(&item.content)
                    .map(|rows| rows.iter().filter(|row| row.iter().any(|cell| !cell.trim().is_empty())).count())
                    .unwrap_or(0),
                _ => 0,
            })
            .sum();
        let missing_lines: Vec<String> = recognized_lines
            .iter()
            .filter(|line| {
                let normalized = normalize_for_comparison(line);
                !normalized.is_empty()
                    && !normalize_for_comparison(&displayed_text).contains(&normalized)
            })
            .cloned()
            .collect();
        let displayed_blocks = recognized_lines.len().saturating_sub(missing_lines.len());

        Ok(DecompositionResult {
            diagnostics: ReconstructionDiagnostics {
                ocr_blocks: recognized_lines.len(),
                displayed_blocks,
                rendered_object_blocks,
                extracted_text,
                displayed_text,
                recovered_lines,
                missing_lines,
            },
            items,
        })
    })();

    if init_ok {
        unsafe { RoUninitialize() };
    }

    res
}

/// Crée un groupe contenant des TextObjects individuels (1 par ligne logique)
#[allow(clippy::too_many_arguments)]
fn spawn_grouped_text_lines(
    items: &mut Vec<DecomposedItem>,
    seq: &mut usize,
    group_id: &str,
    group_title: &str,
    root_parent_id: &str,
    lines: &[String],
    x: f64,
    y: f64,
    width: f64,
) -> f64 {
    if lines.is_empty() {
        return 0.0;
    }

    let line_h = 46.0;
    let gap = 8.0;
    let header_offset = 38.0;
    let total_h = header_offset + (lines.len() as f64) * (line_h + gap) + 6.0;

    items.push(DecomposedItem {
        temp_id: group_id.to_string(),
        parent_temp_id: Some(root_parent_id.to_string()),
        object_type: "group".to_string(),
        x,
        y,
        width,
        height: total_h,
        content: group_title.to_string(),
    });

    for (idx, line) in lines.iter().enumerate() {
        *seq += 1;
        items.push(DecomposedItem {
            temp_id: format!("txt-{}", seq),
            parent_temp_id: Some(group_id.to_string()),
            object_type: "text".to_string(),
            x: x + 10.0,
            y: y + header_offset + (idx as f64) * (line_h + gap),
            width: width - 20.0,
            height: line_h,
            content: line.clone(),
        });
    }

    total_h
}

/// RÈGLE 2 & 5 : Supprime tout groupe contenant 0 ou 1 seul enfant et rattache l'enfant au parent supérieur
fn prune_single_child_groups(mut items: Vec<DecomposedItem>) -> Vec<DecomposedItem> {
    loop {
        let mut child_counts: HashMap<String, usize> = HashMap::new();
        for it in &items {
            if let Some(ref pid) = it.parent_temp_id {
                *child_counts.entry(pid.clone()).or_insert(0) += 1;
            }
        }

        // Trouve un groupe ayant strictement moins de 2 enfants
        let useless_group = items
            .iter()
            .find(|it| {
                it.object_type == "group"
                    && it.temp_id != "grp-root"
                    && child_counts.get(&it.temp_id).copied().unwrap_or(0) < 2
            })
            .cloned();

        match useless_group {
            Some(grp) => {
                // Rattache son éventuel unique enfant au parent du groupe supprimé
                for it in &mut items {
                    if it.parent_temp_id.as_deref() == Some(&grp.temp_id) {
                        it.parent_temp_id = grp.parent_temp_id.clone();
                    }
                }
                items.retain(|it| it.temp_id != grp.temp_id);
            }
            None => break,
        }
    }
    items
}

/// Lit les textes clairs sur fond sombre (bandeau TOTAL) par inversion de contraste
fn recognize_inverted_words(png_bytes: &[u8], engine: &OcrEngine) -> Result<Vec<WordBox>> {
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
                h: r.Height as f64,
                text: word.Text()?.to_string_lossy(),
            });
        }
    }
    Ok(found)
}

fn collect_displayed_text(items: &[DecomposedItem]) -> String {
    items
        .iter()
        .filter_map(|item| match item.object_type.as_str() {
            "text" => Some(item.content.clone()),
            "table" => serde_json::from_str::<Vec<Vec<String>>>(&item.content)
                .ok()
                .map(|rows| rows.into_iter().map(|row| row.join(" ")).collect::<Vec<_>>().join("\n")),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_for_comparison(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}