use crate::models::object::ObjectaItem;
use rusqlite::{params, Connection, Result};
use std::path::Path;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DocumentRevision {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    pub item_count: usize,
}

pub struct ObjectaDatabase {
    conn: Connection,
}

impl ObjectaDatabase {
    /// Ouvre ou crée un fichier .objecta à l'emplacement indiqué
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let conn = Connection::open(path)?;
        
        // Optimisations SQLite pour une application desktop réactive
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let db = Self { conn };
        db.init_schema()?;
        Ok(db)
    }

    /// Crée la structure interne du fichier .objecta
    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS objects (
                id TEXT PRIMARY KEY,
                object_type TEXT NOT NULL,
                x REAL NOT NULL,
                y REAL NOT NULL,
                width REAL NOT NULL,
                height REAL NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS properties (
                object_id TEXT NOT NULL,
                key TEXT NOT NULL,
                value TEXT NOT NULL,
                PRIMARY KEY (object_id, key),
                FOREIGN KEY (object_id) REFERENCES objects(id) ON DELETE CASCADE
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS objects_fts USING fts5(
                id UNINDEXED,
                content
            );
            CREATE TABLE IF NOT EXISTS blobs (
                id TEXT PRIMARY KEY,
                mime_type TEXT NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS blobs (
                id TEXT PRIMARY KEY,
                mime_type TEXT NOT NULL,
                data BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS revisions (
                id TEXT PRIMARY KEY,
                label TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                snapshot_json TEXT NOT NULL
            );


            ",
        )?;
        Ok(())
    }

    /// Insère ou met à jour un objet dans le document
    pub fn upsert_object(&self, item: &ObjectaItem) -> Result<()> {
        self.conn.execute(
            "
            INSERT INTO objects (id, object_type, x, y, width, height, content, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT(id) DO UPDATE SET
                x = excluded.x,
                y = excluded.y,
                width = excluded.width,
                height = excluded.height,
                content = excluded.content,
                updated_at = excluded.updated_at
            ",
            params![
                item.id,
                item.object_type,
                item.x,
                item.y,
                item.width,
                item.height,
                item.content,
                item.created_at,
                item.updated_at
            ],
        )?;

        // Mise à jour de l'index de recherche plein texte uniquement pour les blocs texte
        // (pour ne pas écraser le texte OCR des images lorsqu'on les déplace ou redimensionne)
        if item.object_type == "text" || item.object_type == "link" || item.object_type == "table   " || item.object_type == "document_replica" {
            self.conn
                .execute("DELETE FROM objects_fts WHERE id = ?1", params![item.id])?;
            self.conn.execute(
                "INSERT INTO objects_fts (id, content) VALUES (?1, ?2)",
                params![item.id, item.content],
            )?;
        }

        Ok(())
    }

    /// Charge tous les objets présents dans le fichier .objecta
    pub fn load_all_objects(&self) -> Result<Vec<ObjectaItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, object_type, x, y, width, height, content, created_at, updated_at FROM objects",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(ObjectaItem {
                id: row.get(0)?,
                object_type: row.get(1)?,
                x: row.get(2)?,
                y: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                content: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?;

        let mut items = Vec::new();
        for item in rows {
            items.push(item?);
        }
        Ok(items)
    }

    pub fn save_blob(&self, id: &str, mime_type: &str, data: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO blobs (id, mime_type, data) VALUES (?1, ?2, ?3)",
            params![id, mime_type, data],
        )?;
        Ok(())
    }

    pub fn load_blob(&self, id: &str) -> Result<(String, Vec<u8>)> {
        self.conn.query_row(
            "SELECT mime_type, data FROM blobs WHERE id = ?1",
            params![id],

            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    


    /// Supprime un objet, ses propriétés, son index de recherche et son média associé
    pub fn delete_object(&self, id: &str) -> Result<()> {
        // 1. Récupère le type et le contenu (blob_id) avant suppression
        let info: Result<(String, String)> = self.conn.query_row(
            "SELECT object_type, content FROM objects WHERE id = ?1",
            params![id],

            |row| Ok((row.get(0)?, row.get(1)?)),
        );

        // 2. Supprime les entrées liées dans les tables annexes
        self.conn
            .execute("DELETE FROM properties WHERE object_id = ?1", params![id])?;
        self.conn
            .execute("DELETE FROM objects_fts WHERE id = ?1", params![id])?;

        // 3. Supprime l'objet principal
        self.conn
            .execute("DELETE FROM objects WHERE id = ?1", params![id])?;

        // 4. Si c'était une image, supprime aussi le fichier binaire dans `blobs`
        if let Ok((object_type, blob_id)) = info {
            if object_type == "image" {
                self.conn
                    .execute("DELETE FROM blobs WHERE id = ?1", params![blob_id])?;
            }
        }

        Ok(())
    }

    /// Recherche plein texte instantanée via l'index FTS5 (blocs texte + contenu OCR des images)
    pub fn search_objects(&self, query: &str) -> Result<Vec<String>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        // Prépare une requête préfixe FTS5 sécurisée (ex: "police*" trouve "POLICE", "policier"...)
        let sanitized: String = trimmed
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect();

        let fts_query = sanitized
            .split_whitespace()
            .map(|word| format!("{}*", word))
            .collect::<Vec<_>>()
            .join(" ");

        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = self
            .conn
            .prepare("SELECT id FROM objects_fts WHERE content MATCH ?1")?;

        let rows = stmt.query_map(params![fts_query], |row| row.get::<_, String>(0))?;

        let mut matching_ids = Vec::new();
        for id in rows {
            matching_ids.push(id?);
        }
        Ok(matching_ids)
    }


        /// Enregistre le texte OCR d'une image dans ses propriétés et dans l'index de recherche
    pub fn save_ocr_text(&self, object_id: &str, ocr_text: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO properties (object_id, key, value) VALUES (?1, 'ocr_text', ?2)",
            params![object_id, ocr_text],
        )?;

        self.conn
            .execute("DELETE FROM objects_fts WHERE id = ?1", params![object_id])?;
        self.conn.execute(
            "INSERT INTO objects_fts (id, content) VALUES (?1, ?2)",
            params![object_id, ocr_text],
        )?;
        Ok(())
    }

    /// Récupère le texte OCR d'un objet s'il existe
    pub fn get_ocr_text(&self, object_id: &str) -> Result<String> {
        self.conn.query_row(
            "SELECT value FROM properties WHERE object_id = ?1 AND key = 'ocr_text'",
            params![object_id],

            |row| row.get(0),
        )
    }


        /// Récupère toutes les propriétés (clé -> valeur) d'un objet
    pub fn get_properties(&self, object_id: &str) -> Result<std::collections::HashMap<String, String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM properties WHERE object_id = ?1")?;
        let rows = stmt.query_map(params![object_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    /// Enregistre ou met à jour une propriété (author, project, tags, ocr_text...)
    pub fn set_property(&self, object_id: &str, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO properties (object_id, key, value) VALUES (?1, ?2, ?3)",
            params![object_id, key, value],
        )?;

        // Si le texte OCR est modifié manuellement, on met à jour l'index de recherche FTS5
        if key == "ocr_text" {
            self.conn
                .execute("DELETE FROM objects_fts WHERE id = ?1", params![object_id])?;
            self.conn.execute(
                "INSERT INTO objects_fts (id, content) VALUES (?1, ?2)",
                params![object_id, value],
            )?;
        }
        Ok(())
    }

    /// Exporte proprement l'intégralité de la base SQLite (.objecta) vers un nouveau fichier
    pub fn save_as<P: AsRef<Path>>(&self, target_path: P) -> Result<()> {
        let path_str = target_path
            .as_ref()
            .to_str()
            .ok_or(rusqlite::Error::InvalidPath(target_path.as_ref().to_path_buf()))?;

        // Supprime le fichier cible s'il existe déjà pour que VACUUM INTO puisse le créer
        if target_path.as_ref().exists() {
            let _ = std::fs::remove_file(target_path.as_ref());
        }

        let escaped = path_str.replace('\'', "''");
        self.conn.execute(&format!("VACUUM INTO '{}'", escaped), [])?;
        Ok(())
    }

    /// Crée un instantané (snapshot) complet de tous les objets du document
    pub fn create_revision(&self, id: &str, label: &str, created_at: i64) -> Result<DocumentRevision> {
        let items = self.load_all_objects()?;
        let item_count = items.len();
        let snapshot_json = serde_json::to_string(&items)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

        self.conn.execute(
            "INSERT INTO revisions (id, label, created_at, snapshot_json) VALUES (?1, ?2, ?3, ?4)",
            params![id, label, created_at, snapshot_json],
        )?;

        Ok(DocumentRevision {
            id: id.to_string(),
            label: label.to_string(),
            created_at,
            item_count,
        })
    }

    /// Liste toutes les révisions du fichier .objecta (de la plus récente à la plus ancienne)
    pub fn list_revisions(&self) -> Result<Vec<DocumentRevision>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, label, created_at, snapshot_json FROM revisions ORDER BY created_at DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            let json_str: String = row.get(3)?;
            let count = serde_json::from_str::<Vec<ObjectaItem>>(&json_str)
                .map(|v| v.len())
                .unwrap_or(0);

            Ok(DocumentRevision {
                id: row.get(0)?,
                label: row.get(1)?,
                created_at: row.get(2)?,
                item_count: count,
            })
        })?;

        let mut list = Vec::new();
        for rev in rows {
            list.push(rev?);
        }
        Ok(list)
    }

    /// Restaure le plan de travail tel qu'il était lors de la révision choisie
    pub fn restore_revision(&self, revision_id: &str) -> Result<Vec<ObjectaItem>> {
        let snapshot_json: String = self.conn.query_row(
            "SELECT snapshot_json FROM revisions WHERE id = ?1",
            params![revision_id],

            |row| row.get(0),
        )?;

        let items: Vec<ObjectaItem> = serde_json::from_str(&snapshot_json)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

        // Remplace les objets actuels par ceux de l'instantané (les images dans `blobs` restent intactes)
        self.conn.execute("DELETE FROM objects", [])?;
        self.conn.execute("DELETE FROM objects_fts", [])?;

        for item in &items {
            self.upsert_object(item)?;
            // Si c'est une image avec du texte OCR déjà sauvegardé dans `properties`, on réindexe FTS5
            if item.object_type == "image" {
                if let Ok(ocr) = self.get_ocr_text(&item.id) {
                    if !ocr.trim().is_empty() {
                        let _ = self.save_ocr_text(&item.id, &ocr);
                    }
                }
            }
        }
        Ok(items)
    }

    /// Génère un rapport Markdown complet regroupant objets, texte OCR, liens et métadonnées
    pub fn export_markdown(&self, doc_title: &str) -> Result<String> {
        let mut items = self.load_all_objects()?;

        // Trie les objets selon l'ordre naturel de lecture (de haut en bas, puis de gauche à droite)
        items.sort_by(|a, b| {
            let row_a = (a.y / 60.0).round() as i64;
            let row_b = (b.y / 60.0).round() as i64;
            row_a
                .cmp(&row_b)
                .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });

        let mut md = String::new();
        md.push_str(&format!("# Rapport Objecta — {}\n\n", doc_title));
        md.push_str(&format!("*Nombre total d'objets : {}*\n\n---\n\n", items.len()));

        for (index, item) in items.iter().enumerate() {
            let props = self.get_properties(&item.id).unwrap_or_default();
            let author = props.get("author").map(|s| s.trim()).unwrap_or("");
            let project = props.get("project").map(|s| s.trim()).unwrap_or("");
            let tags = props.get("tags").map(|s| s.trim()).unwrap_or("");

            // En-tête de section selon le type d'objet
            match item.object_type.as_str() {
                "text" => md.push_str(&format!("## {}. Note texte\n\n", index + 1)),
                "image" => md.push_str(&format!("## {}. Capture d'écran / Image\n\n", index + 1)),
                "link" => md.push_str(&format!("## {}. Lien intelligent\n\n", index + 1)),
                other => md.push_str(&format!("## {}. Objet ({})\n\n", index + 1, other)),
            }

            // Affichage des métadonnées si renseignées
            let mut meta_lines = Vec::new();
            if !author.is_empty() {
                meta_lines.push(format!("**Auteur :** {}", author));
            }
            if !project.is_empty() {
                meta_lines.push(format!("**Projet :** {}", project));
            }
            if !tags.is_empty() {
                meta_lines.push(format!("**Tags :** `{}`", tags));
            }
            if !meta_lines.is_empty() {
                md.push_str(&format!("> {}\n\n", meta_lines.join(" | ")));
            }

            // Contenu principal
            match item.object_type.as_str() {
                "text" => {
                    if item.content.trim().is_empty() {
                        md.push_str("*(Note vide)*\n\n");
                    } else {
                        md.push_str(&format!("{}\n\n", item.content.trim()));
                    }
                }
                "image" => {
                    let ocr = props.get("ocr_text").map(|s| s.trim()).unwrap_or("");
                    if ocr.is_empty() {
                        md.push_str("*(Aucun texte OCR extrait pour cette image)*\n\n");
                    } else {
                        md.push_str("**Texte extrait (OCR) :**\n```text\n");
                        md.push_str(ocr);
                        md.push_str("\n```\n\n");
                    }
                }
                "link" => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&item.content) {
                        let title = val["title"].as_str().unwrap_or("Lien");
                        let url = val["url"].as_str().unwrap_or("");
                        md.push_str(&format!("- **[{}]({})**\n\n", title, url));
                    } else {
                        md.push_str(&format!("- {}\n\n", item.content));
                    }
                }
                _ => {
                    md.push_str(&format!("{}\n\n", item.content));
                }
            }

            md.push_str("---\n\n");
        }

        Ok(md)
    }
    /// Génère un rapport HTML complet prêt pour la conversion en PDF (avec images intégrées)
    pub fn export_html(&self, doc_title: &str) -> Result<String> {
        let mut items = self.load_all_objects()?;
        items.sort_by(|a, b| {
            let row_a = (a.y / 60.0).round() as i64;
            let row_b = (b.y / 60.0).round() as i64;
            row_a
                .cmp(&row_b)
                .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
        });

        let mut html = format!(
            r#"<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="UTF-8">
<title>Rapport Objecta — {title}</title>
<style>
  body {{ font-family: 'Segoe UI', Arial, sans-serif; color: #1e293b; max-width: 800px; margin: 40px auto; line-height: 1.6; }}
  h1 {{ color: #0f172a; border-bottom: 2px solid #2563eb; padding-bottom: 8px; }}
  h2 {{ color: #1e40af; margin-top: 28px; font-size: 16px; }}
  .meta {{ background: #f1f5f9; padding: 8px 12px; border-left: 3px solid #3b82f6; font-size: 12px; margin-bottom: 12px; }}
  .ocr {{ background: #f8fafc; border: 1px solid #e2e8f0; padding: 10px; font-family: Consolas, monospace; font-size: 11px; white-space: pre-wrap; }}
  img {{ max-width: 100%; max-height: 420px; border: 1px solid #cbd5e1; border-radius: 6px; margin: 10px 0; }}
  hr {{ border: none; border-top: 1px solid #e2e8f0; margin: 24px 0; }}
</style>
</head>
<body>
<h1>Rapport Objecta — {title}</h1>
<p><em>Nombre total d'objets : {count}</em></p><hr>"#,
            title = doc_title,
            count = items.len()
        );

        for (index, item) in items.iter().enumerate() {
            let props = self.get_properties(&item.id).unwrap_or_default();
            let author = props.get("author").map(|s| s.trim()).unwrap_or("");
            let project = props.get("project").map(|s| s.trim()).unwrap_or("");
            let tags = props.get("tags").map(|s| s.trim()).unwrap_or("");

            let type_label = match item.object_type.as_str() {
                "text" => "Note texte",
                "image" => "Capture d'écran / Image",
                "link" => "Lien intelligent",
                other => other,
            };
            html.push_str(&format!("<h2>{}. {}</h2>", index + 1, type_label));

            let mut meta_parts = Vec::new();
            if !author.is_empty() { meta_parts.push(format!("<strong>Auteur :</strong> {}", author)); }
            if !project.is_empty() { meta_parts.push(format!("<strong>Projet :</strong> {}", project)); }
            if !tags.is_empty() { meta_parts.push(format!("<strong>Tags :</strong> {}", tags)); }
            if !meta_parts.is_empty() {
                html.push_str(&format!("<div class='meta'>{}</div>", meta_parts.join(" &nbsp;|&nbsp; ")));
            }

            match item.object_type.as_str() {
                "text" => {
                    let safe_text = item.content.replace('<', "&lt;").replace('>', "&gt;").replace('\n', "<br>");
                    html.push_str(&format!("<p>{}</p>", safe_text));
                }
                "image" => {
                    if let Ok((mime, bytes)) = self.load_blob(&item.content) {
                        let b64 = base64_encode(&bytes);
                        html.push_str(&format!("<img src='data:{};base64,{}' />", mime, b64));
                    }
                    let ocr = props.get("ocr_text").map(|s| s.trim()).unwrap_or("");
                    if !ocr.is_empty() {
                        let safe_ocr = ocr.replace('<', "&lt;").replace('>', "&gt;");
                        html.push_str(&format!("<p><strong>Texte extrait (OCR) :</strong></p><div class='ocr'>{}</div>", safe_ocr));
                    }
                }
                "link" => {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&item.content) {
                        let title = val["title"].as_str().unwrap_or("Lien");
                        let url = val["url"].as_str().unwrap_or("");
                        html.push_str(&format!("<p><a href='{}'>{}</a> ({})</p>", url, title, url));
                    }
                }
                _ => {}
            }
            html.push_str("<hr>");
        }

        html.push_str("</body></html>");
        Ok(html)
    }


    /// Charge toutes les propriétés de tous les objets du document (pour gérer les groupes/parents)
    pub fn load_all_properties(&self) -> Result<std::collections::HashMap<String, std::collections::HashMap<String, String>>> {
        let mut stmt = self.conn.prepare("SELECT object_id, key, value FROM properties")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;

        let mut all_props = std::collections::HashMap::new();
        for row in rows {
            let (obj_id, key, val) = row?;
            all_props
                .entry(obj_id)
                .or_insert_with(std::collections::HashMap::new)
                .insert(key, val);
        }
        Ok(all_props)
    }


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
        out.push(if chunk.len() > 1 { CHARS[((b1 & 0x0f) << 2) | (b2 >> 6)] as char } else { '=' });
        out.push(if chunk.len() > 2 { CHARS[b2 & 0x3f] as char } else { '=' });
    }
    out
}
