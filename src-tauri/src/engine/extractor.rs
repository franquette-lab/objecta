use regex::Regex;
use std::collections::HashMap;

/// Analyse un texte brut (issu de l'OCR ou d'une note) et extrait les propriétés structurées
pub fn extract_structured_entities(text: &str) -> HashMap<String, String> {
    let mut props = HashMap::new();

    // 1. Emails
    if let Ok(re_email) = Regex::new(r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}") {
        let emails: Vec<String> = re_email
            .find_iter(text)
            .map(|m| m.as_str().to_lowercase())
            .collect();
        if !emails.is_empty() {
            props.insert("email".to_string(), dedup_join(emails));
        }
    }

    // 2. Téléphones (formats français 06 12 34 56 78 ou +33 6...)
    if let Ok(re_phone) = Regex::new(r"(?:\+33|0)[1-9](?:[\s.-]?\d{2}){4}") {
        let phones: Vec<String> = re_phone
            .find_iter(text)
            .map(|m| m.as_str().trim().to_string())
            .collect();
        if !phones.is_empty() {
            props.insert("telephone".to_string(), dedup_join(phones));
        }
    }

    // 3. URLs
    if let Ok(re_url) = Regex::new(r#"https?://[^\s<>"{}|\\^`\[\]]+"#) {
        let urls: Vec<String> = re_url
            .find_iter(text)
            .map(|m| {
                m.as_str()
                    .trim_end_matches(&['.', ',', ';', ')'][..])
                    .to_string()
            })
            .collect();
        if !urls.is_empty() {
            props.insert("url".to_string(), dedup_join(urls));
        }
    }


    // 4. Dates (DD/MM/YYYY, DD-MM-YYYY ou YYYY-MM-DD)
    if let Ok(re_date) = Regex::new(r"\b(?:\d{2}[/-]\d{2}[/-]\d{4}|\d{4}-\d{2}-\d{2})\b") {
        if let Some(m) = re_date.find(text) {
            props.insert("date".to_string(), m.as_str().to_string());
        }
    }

    // 5. Références (Facture, Devis, Réf, N°, Commande)
    if let Ok(re_ref) = Regex::new(r"(?i)(?:facture|devis|r[ée]f(?:[ée]rence)?|commande|n°)\s*[:#-]?\s*([A-Z0-9][A-Z0-9/-]{3,})") {
        if let Some(caps) = re_ref.captures(text) {
            if let Some(val) = caps.get(1) {
                props.insert("reference".to_string(), val.as_str().to_uppercase());
            }
        }
    }

    // 6. TVA (ex: "TVA : 60,83 €" ou "TVA 20% 60.83")
    if let Ok(re_tva) = Regex::new(r"(?i)tva[^\d\n]{0,15}(\d+(?:[.,]\d{2})?)\s*(?:€|eur)?") {
        if let Some(caps) = re_tva.captures(text) {
            if let Some(val) = caps.get(1) {
                props.insert("tva".to_string(), val.as_str().replace(',', "."));
            }
        }
    }

    // 7. Montant principal / Prix (priorité aux mentions Total/TTC/Montant, sinon plus grand montant en €)
    let mut main_amount: Option<f64> = None;
    if let Ok(re_total) = Regex::new(r"(?i)(?:total\s*ttc|total|montant|net\s*[àa]\s*payer|prix)[^\d\n]{0,15}(\d+(?:[\s]\d{3})*(?:[.,]\d{2})?)\s*(?:€|eur)?") {
        for caps in re_total.captures_iter(text) {
            if let Some(val) = caps.get(1) {
                if let Some(num) = parse_fr_number(val.as_str()) {
                    main_amount = Some(main_amount.map_or(num, |prev| prev.max(num)));
                }
            }
        }
    }

    // Si aucun libellé explicite trouvé, cherche tous les montants suivis de € ou EUR
    if main_amount.is_none() {
        if let Ok(re_euro) = Regex::new(r"(?i)(\d+(?:[\s]\d{3})*(?:[.,]\d{2})?)\s*(?:€|eur)\b") {
            for caps in re_euro.captures_iter(text) {
                if let Some(val) = caps.get(1) {
                    if let Some(num) = parse_fr_number(val.as_str()) {
                        main_amount = Some(main_amount.map_or(num, |prev| prev.max(num)));
                    }
                }
            }
        }
    }

    if let Some(amount) = main_amount {
        let formatted = if amount.fract() == 0.0 {
            format!("{}", amount as i64)
        } else {
            format!("{:.2}", amount)
        };
        // Enregistre sous "prix" (pour compatibilité directe avec =SUM(prix)) et "montant"
        props.insert("prix".to_string(), formatted.clone());
        props.insert("montant".to_string(), formatted);
    }

    props
}

fn parse_fr_number(raw: &str) -> Option<f64> {
    let cleaned = raw.replace(' ', "").replace(',', ".");
    cleaned.parse::<f64>().ok()
}

fn dedup_join(items: Vec<String>) -> String {
    let mut unique = Vec::new();
    for item in items {
        if !unique.contains(&item) {
            unique.push(item);
        }
    }
    unique.join(", ")
}
