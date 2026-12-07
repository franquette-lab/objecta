use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectaItem {
    pub id: String,
    pub object_type: String, // "text", "image", "link", "pdf", etc.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub content: String,     // Texte brut, JSON ou référence vers un média
    pub created_at: i64,
    pub updated_at: i64,
}
