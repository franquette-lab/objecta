use crate::models::object::ObjectaItem;
use crate::storage::database::{DocumentRevision, ObjectaDatabase};
use arboard::Clipboard;
use image::{ImageBuffer, RgbaImage};
use std::io::Cursor;
use std::sync::Mutex;
use tauri::State;
use crate::engine::ocr::extract_text_from_png;
use crate::engine::ocr::extract_spatial_rows_from_png;
use std::path::PathBuf;

pub struct AppState {
    pub db: Mutex<ObjectaDatabase>,
    pub current_path: Mutex<PathBuf>,
}

#[tauri::command]
pub fn save_object(state: State<'_, AppState>, item: ObjectaItem) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_object(&item).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn load_objects(state: State<'_, AppState>) -> Result<Vec<ObjectaItem>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.load_all_objects().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_blob(
    state: State<'_, AppState>,
    id: String,
    mime_type: String,
    data: Vec<u8>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.save_blob(&id, &mime_type, &data).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn load_blob(state: State<'_, AppState>, id: String) -> Result<(String, Vec<u8>), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.load_blob(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_object(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_object(&id).map_err(|e| e.to_string())
}


#[tauri::command]
pub async fn paste_clipboard_image(
    state: State<'_, AppState>,
    id: String,
    blob_id: String,
    x: f64,
    y: f64,
    now: i64,
) -> Result<ObjectaItem, String> {
    // Tout le traitement lourd (presse-papiers, PNG, OCR) tourne en arrière-plan
    let (width, height, png_bytes, ocr_text) = tauri::async_runtime::spawn_blocking(move || {
        let mut clipboard =
            Clipboard::new().map_err(|e| format!("Erreur presse-papiers : {}", e))?;
        let img_data = clipboard
            .get_image()
            .map_err(|_| "Aucune image trouvée dans le presse-papiers Windows".to_string())?;

        let width = img_data.width as u32;
        let height = img_data.height as u32;

        let rgba_img: RgbaImage = ImageBuffer::from_raw(width, height, img_data.bytes.into_owned())
            .ok_or("Impossible de convertir les pixels de l'image")?;

        let mut png_bytes = Vec::new();
        rgba_img
            .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .map_err(|e| format!("Erreur encodage PNG : {}", e))?;

        let ocr_text = extract_text_from_png(&png_bytes).unwrap_or_default();
        Ok::<_, String>((width, height, png_bytes, ocr_text))
    })
    .await
    .map_err(|e| e.to_string())??;

    let max_width = 480.0;
    let ratio = if (width as f64) > max_width {
        max_width / (width as f64)
    } else {
        1.0
    };

    let item = ObjectaItem {
        id,
        object_type: "image".to_string(),
        x,
        y,
        width: (width as f64 * ratio).round(),
        height: (height as f64 * ratio).round() + 22.0,
        content: blob_id.clone(),
        created_at: now,
        updated_at: now,
    };

    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.save_blob(&blob_id, "image/png", &png_bytes)
        .map_err(|e| e.to_string())?;
    db.upsert_object(&item).map_err(|e| e.to_string())?;

    if !ocr_text.trim().is_empty() {
        let _ = db.save_ocr_text(&item.id, &ocr_text);
    }

    Ok(item)
}


#[tauri::command]
pub async fn get_object_ocr(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let existing = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_ocr_text(&id).unwrap_or_default()
    };

    if !existing.trim().is_empty() {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.save_ocr_text(&id, &existing);
        return Ok(existing);
    }
    // 2. Sinon, récupère l'image PNG depuis SQLite et lance l'OCR maintenant
    let png_bytes = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let items = db.load_all_objects().map_err(|e| e.to_string())?;
        let item = items
            .into_iter()
            .find(|i| i.id == id)
            .ok_or("Objet introuvable")?;
        let (_mime, bytes) = db.load_blob(&item.content).map_err(|e| e.to_string())?;
        bytes
    };

    let extracted = tauri::async_runtime::spawn_blocking(move || {
        extract_text_from_png(&png_bytes).map_err(|e| format!("Erreur OCR Windows : {}", e))
    })
    .await
    .map_err(|e| e.to_string())??;

    // 3. Sauvegarde le résultat pour les prochains clics
    if !extracted.trim().is_empty() {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.save_ocr_text(&id, &extracted);
    }

    Ok(extracted)
}

#[tauri::command]
pub fn search_objects(state: State<'_, AppState>, query: String) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.search_objects(&query).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_object_properties(
    state: State<'_, AppState>,
    id: String,
) -> Result<std::collections::HashMap<String, String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.get_properties(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_object_property(
    state: State<'_, AppState>,
    id: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.set_property(&id, &key, &value).map_err(|e| e.to_string())
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct LinkMetadata {
    pub url: String,
    pub title: String,
    pub description: String,
    pub is_internal: bool,
}

#[tauri::command]
pub async fn paste_clipboard_link(
    state: State<'_, AppState>,
    id: String,
    x: f64,
    y: f64,
    now: i64,
) -> Result<Option<ObjectaItem>, String> {
    // 1. Lit le texte du presse-papiers Windows
    let clip_text = tauri::async_runtime::spawn_blocking(|| {
        let mut clipboard = Clipboard::new().ok()?;
        clipboard.get_text().ok()
    })
    .await
    .map_err(|e| e.to_string())?;

    let url = match clip_text {
        Some(t) => t.trim().to_string(),
        None => return Ok(None),
    };

    // Vérifie si le texte copié est bien une URL web ou un lien interne objecta://
    let is_web = url.starts_with("http://") || url.starts_with("https://");
    let is_internal = url.starts_with("objecta://");

    if !is_web && !is_internal {
        return Ok(None); // Ce n'est pas un lien, on laisse l'appelant gérer (image ou texte)
    }

    // 2. Récupère l'aperçu (titre + description)
    let url_clone = url.clone();
    let meta = tauri::async_runtime::spawn_blocking(move || {
        if is_internal {
            let target_id = url_clone.trim_start_matches("objecta://").to_string();
            return LinkMetadata {
                url: url_clone,
                title: format!("Lien interne Objecta (#{})", &target_id[..target_id.len().min(8)]),
                description: "Cliquez pour centrer la vue sur l'objet lié".to_string(),
                is_internal: true,
            };
        }

        // Récupération du titre HTML de la page web
        let html = reqwest::blocking::Client::builder()
            .user_agent("Mozilla/5.0 Objecta/0.1")
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .ok()
            .and_then(|c| c.get(&url_clone).send().ok())
            .and_then(|r| r.text().ok())
            .unwrap_or_default();

        let title = extract_html_tag(&html, "<title>", "</title>")
            .unwrap_or_else(|| url_clone.clone());

        LinkMetadata {
            url: url_clone,
            title,
            description: "Lien web externe".to_string(),
            is_internal: false,
        }
    })
    .await
    .map_err(|e| e.to_string())?;

    let content_json = serde_json::to_string(&meta).map_err(|e| e.to_string())?;

    let item = ObjectaItem {
        id,
        object_type: "link".to_string(),
        x,
        y,
        width: 320.0,
        height: 120.0,
        content: content_json,
        created_at: now,
        updated_at: now,
    };

    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_object(&item).map_err(|e| e.to_string())?;

    Ok(Some(item))
}

fn extract_html_tag(html: &str, open: &str, close: &str) -> Option<String> {
    let lower = html.to_lowercase();
    let start = lower.find(open)? + open.len();
    let end = lower[start..].find(close)? + start;
    Some(html[start..end].trim().replace('\n', " "))
}

/// Renvoie le nom et le chemin du fichier .objecta actuellement ouvert
#[tauri::command]
pub fn get_current_file(state: State<'_, AppState>) -> Result<String, String> {
    let path = state.current_path.lock().map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

/// Ouvre (ou crée s'il n'existe pas) un fichier .objecta et renvoie tous ses objets
#[tauri::command]
pub fn open_document(state: State<'_, AppState>, path: String) -> Result<Vec<ObjectaItem>, String> {
    let new_path = PathBuf::from(&path);
    let new_db = ObjectaDatabase::open(&new_path).map_err(|e| e.to_string())?;
    let items = new_db.load_all_objects().map_err(|e| e.to_string())?;

    {
        let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
        *db_guard = new_db;
    }
    {
        let mut path_guard = state.current_path.lock().map_err(|e| e.to_string())?;
        *path_guard = new_path;
    }

    Ok(items)
}

/// Enregistre sous un nouveau fichier .objecta et bascule dessus
#[tauri::command]
pub fn save_document_as(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let target_path = PathBuf::from(&path);

    {
        let db_guard = state.db.lock().map_err(|e| e.to_string())?;
        db_guard.save_as(&target_path).map_err(|e| e.to_string())?;
    }

    // Bascule la connexion active sur le nouveau fichier sauvegardé
    let new_db = ObjectaDatabase::open(&target_path).map_err(|e| e.to_string())?;
    {
        let mut db_guard = state.db.lock().map_err(|e| e.to_string())?;
        *db_guard = new_db;
    }
    {
        let mut path_guard = state.current_path.lock().map_err(|e| e.to_string())?;
        *path_guard = target_path;
    }

    Ok(())
}

#[tauri::command]
pub fn create_revision(
    state: State<'_, AppState>,
    id: String,
    label: String,
    now: i64,
) -> Result<DocumentRevision, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.create_revision(&id, &label, now).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_revisions(state: State<'_, AppState>) -> Result<Vec<DocumentRevision>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_revisions().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restore_revision(
    state: State<'_, AppState>,
    revision_id: String,
) -> Result<Vec<ObjectaItem>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.restore_revision(&revision_id).map_err(|e| e.to_string())
}



#[tauri::command]
pub fn export_markdown_report(
    state: State<'_, AppState>,
    target_path: String,
) -> Result<String, String> {
    let doc_title = {
        let path_guard = state.current_path.lock().map_err(|e| e.to_string())?;
        path_guard
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Document")
            .to_string()
    };

    let target = std::path::PathBuf::from(&target_path);
    let is_pdf = target
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false);

    if is_pdf {
        let html = {
            let db = state.db.lock().map_err(|e| e.to_string())?;
            db.export_html(&doc_title).map_err(|e| e.to_string())?
        };

        let temp_html = std::env::temp_dir().join(format!("objecta_export_{}.html", std::process::id()));
        std::fs::write(&temp_html, html)
            .map_err(|e| format!("Erreur préparation HTML : {}", e))?;

        let edge_paths = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ];

        let edge_exe = edge_paths
            .iter()
            .find(|p| std::path::Path::new(p).exists())
            .ok_or("Microsoft Edge introuvable pour la génération PDF")?;

        let output = std::process::Command::new(edge_exe)
            .args([
                "--headless",
                "--disable-gpu",
                "--no-pdf-header-footer",
                &format!("--print-to-pdf={}", target.to_string_lossy()),
                &format!("file:///{}", temp_html.to_string_lossy().replace('\\', "/")),
            ])
            .output()
            .map_err(|e| format!("Erreur exécution Edge : {}", e))?;

        let _ = std::fs::remove_file(&temp_html);

        if !output.status.success() {
            return Err("Échec de la génération du fichier PDF".to_string());
        }
    } else {
        let markdown = {
            let db = state.db.lock().map_err(|e| e.to_string())?;
            db.export_markdown(&doc_title).map_err(|e| e.to_string())?
        };

        std::fs::write(&target, markdown)
            .map_err(|e| format!("Erreur écriture Markdown : {}", e))?;
    }

    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn load_all_properties(
    state: State<'_, AppState>,
) -> Result<std::collections::HashMap<String, std::collections::HashMap<String, String>>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.load_all_properties().map_err(|e| e.to_string())
}


#[derive(serde::Serialize)]
pub struct ReconstructedInvoice {
    pub title: String,
    pub header_text: String,
    pub table_rows: Vec<Vec<String>>,
    pub total_amount: String,
    pub tva_amount: String,
    pub date: String,
    pub reference: String,
}

#[tauri::command]
pub async fn reconstruct_invoice_from_image(
    state: State<'_, AppState>,
    id: String,
) -> Result<ReconstructedInvoice, String> {
    let png_bytes = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let items = db.load_all_objects().map_err(|e| e.to_string())?;
        let item = items
            .into_iter()
            .find(|i| i.id == id)
            .ok_or("Image introuvable")?;
        let (_mime, bytes) = db.load_blob(&item.content).map_err(|e| e.to_string())?;
        bytes
    };

    let (rows, raw_ocr) = tauri::async_runtime::spawn_blocking(move || {
        let spatial = extract_spatial_rows_from_png(&png_bytes)
            .map_err(|e| format!("Erreur OCR spatial : {}", e))?;
        let full = crate::engine::ocr::extract_text_from_png(&png_bytes).unwrap_or_default();
        Ok::<_, String>((spatial, full))
    })
    .await
    .map_err(|e| e.to_string())??;

    // Sauvegarde et analyse automatiquement les entités (prix, date, tva, réf...) dans SQLite
    let props = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        if !raw_ocr.trim().is_empty() {
            let _ = db.save_ocr_text(&id, &raw_ocr);
        }
        db.get_properties(&id).unwrap_or_default()
    };

    let mut header_lines = Vec::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut in_table = false;

    for row in &rows {
        let upper = row.to_uppercase();
        if upper.contains("DESCRIPTION") || (upper.contains("PRIX") && upper.contains("TOTAL")) {
            in_table = true;
            let cols: Vec<String> = row.split('|').map(|c| c.trim().to_string()).collect();
            table_rows.push(cols);
            continue;
        }

        if in_table {
            if upper.contains("PAIEMENT") || upper.contains("MERCI") || upper.contains("CONDITIONS") {
                in_table = false;
                header_lines.push(row.replace('|', " • "));
            } else {
                let cols: Vec<String> = row.split('|').map(|c| c.trim().to_string()).collect();
                table_rows.push(cols);
            }
        } else {
            header_lines.push(row.replace('|', " • "));
        }
    }

    let reference = props.get("reference").cloned().unwrap_or_default();
    let date = props.get("date").cloned().unwrap_or_default();
    let mut total_amount = props
        .get("montant")
        .or_else(|| props.get("prix"))
        .cloned()
        .unwrap_or_else(|| "0".to_string());
    let tva_amount = props.get("tva").cloned().unwrap_or_default();

    // Vérifie et complète automatiquement les montants manquants (Sous-total / Total TTC)
    let mut sum_lines = 0.0_f64;
    let mut tva_val = tva_amount.parse::<f64>().unwrap_or(0.0);

    for r in &table_rows {
        if r.len() >= 4 {
            let label = r[0].to_uppercase();
            let last_col = r.last().cloned().unwrap_or_default();
            let num = last_col
                .replace(['€', ' '], "")
                .replace(',', ".")
                .parse::<f64>()
                .unwrap_or(0.0);

            if label.contains("TVA") && num > 0.0 {
                tva_val = num;
            } else if !label.contains("DESCRIPTION")
                && !label.contains("SOUS")
                && !label.contains("TOTAL")
                && !label.contains("TVA")
                && num > 0.0
            {
                sum_lines += num;
            }
        }
    }

    let computed_total = if sum_lines > 0.0 {
        sum_lines + tva_val
    } else {
        total_amount.parse::<f64>().unwrap_or(0.0)
    };

    if computed_total > 0.0 {
        let formatted_total = if computed_total.fract() == 0.0 {
            format!("{}", computed_total as i64)
        } else {
            format!("{:.2}", computed_total)
        };
        total_amount = formatted_total.clone();

        // Complète la ligne TOTAL dans le tableau si la cellule de droite est vide
        for r in &mut table_rows {
            let row_text = r.join(" ").to_uppercase();
            if row_text.contains("TOTAL") && !row_text.contains("SOUS") {
                if let Some(last) = r.last_mut() {
                    *last = format!("{} €", formatted_total);
                }
            }
        }

        // Sauvegarde le montant exact dans les propriétés de l'image pour =SUM(prix)
        if let Ok(db) = state.db.lock() {
            let _ = db.set_property(&id, "prix", &formatted_total);
            let _ = db.set_property(&id, "montant", &formatted_total);
        }
    }

    let title = if !reference.is_empty() {
        format!("Facture {}", reference)
    } else {
        "Facture reconstituée".to_string()
    };

    let mut header_summary = String::new();
    if !reference.is_empty() {
        header_summary.push_str(&format!("Réf : {}\n", reference));
    }
    if !date.is_empty() {
        header_summary.push_str(&format!("Date : {}\n", date));
    }
    if let Some(email) = props.get("email") {
        header_summary.push_str(&format!("Email : {}\n", email));
    }
    if let Some(tel) = props.get("telephone") {
        header_summary.push_str(&format!("Tél : {}\n", tel));
    }
    if !header_summary.is_empty() {
        header_summary.push('\n');
    }
    header_summary.push_str(&header_lines.join("\n"));

    Ok(ReconstructedInvoice {
        title,
        header_text: header_summary,
        table_rows,
        total_amount,
        tva_amount,
        date,
        reference,
    })
}

#[tauri::command]
pub async fn create_document_replica(
    state: State<'_, AppState>,
    source_image_id: String,
    new_id: String,
    x: f64,
    y: f64,
    now: i64,
) -> Result<ObjectaItem, String> {
    let png_bytes = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let items = db.load_all_objects().map_err(|e| e.to_string())?;
        let item = items
            .into_iter()
            .find(|i| i.id == source_image_id)
            .ok_or("Image source introuvable")?;
        let (_mime, bytes) = db.load_blob(&item.content).map_err(|e| e.to_string())?;
        bytes
    };

    let payload = tauri::async_runtime::spawn_blocking(move || {
        crate::engine::replica::build_document_replica_from_png(&png_bytes)
            .map_err(|e| format!("Erreur reconstruction document : {}", e))
    })
    .await
    .map_err(|e| e.to_string())??;

    // Échelle d'affichage confortable sur le canvas (largeur ~ 560px)
    let scale = if payload.canvas.width > 0.0 {
        560.0 / payload.canvas.width
    } else {
        1.0
    };
    let display_w = (payload.canvas.width * scale).round();
    let display_h = (payload.canvas.height * scale).round() + 26.0;

    let content_json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;

    let replica_item = ObjectaItem {
        id: new_id.clone(),
        object_type: "document_replica".to_string(),
        x,
        y,
        width: display_w,
        height: display_h,
        content: content_json,
        created_at: now,
        updated_at: now,
    };

    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.upsert_object(&replica_item).map_err(|e| e.to_string())?;

    // Enregistre les métadonnées sémantiques dans `properties` (exploitable par =SUM(prix) et l'Inspecteur)
    if !payload.metadata.invoice_number.is_empty() {
        let _ = db.set_property(&new_id, "reference", &payload.metadata.invoice_number);
    }
    if !payload.metadata.date.is_empty() {
        let _ = db.set_property(&new_id, "date", &payload.metadata.date);
    }
    if payload.metadata.vat > 0.0 {
        let _ = db.set_property(&new_id, "tva", &payload.metadata.vat.to_string());
    }
    if payload.metadata.total > 0.0 {
        let total_str = payload.metadata.total.to_string();
        let _ = db.set_property(&new_id, "prix", &total_str);
        let _ = db.set_property(&new_id, "montant", &total_str);
    }

    // Retire le prix en double de l'image source pour éviter un double comptage dans =SUM(prix)
    let _ = db.set_property(&source_image_id, "prix", "");

    Ok(replica_item)
}