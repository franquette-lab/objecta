import React, { useEffect, useState } from "react";
import { ObjectaItem } from "../types/objecta";
import {
  getObjectOcr,
  getObjectProperties,
  setObjectProperty,
} from "../services/tauriApi";

interface InspectorProps {
  selectedItem: ObjectaItem | null;
  onClose: () => void;
  onCreateTextFromOcr: (x: number, y: number, text: string) => void;
  onReconstructInvoice: (item: ObjectaItem) => void;
}

export const Inspector: React.FC<InspectorProps> = ({
  selectedItem,
  onClose,
  onCreateTextFromOcr,
  onReconstructInvoice,
}) => {
  const [author, setAuthor] = useState("");
  const [project, setProject] = useState("");
  const [tags, setTags] = useState("");
  const [prix, setPrix] = useState("");
  const [ocrText, setOcrText] = useState("");
  const [extractedMeta, setExtractedMeta] = useState<Record<string, string>>(
    {},
  );
  const [isLoadingOcr, setIsLoadingOcr] = useState(false);

  // Charge les propriétés dès qu'on clique sur un objet
  useEffect(() => {
    if (!selectedItem) return;

    getObjectProperties(selectedItem.id)
      .then((props) => {
        setAuthor(props.author || "");
        setProject(props.project || "");
        setTags(props.tags || "");
        setPrix(props.prix || "");
        setOcrText(props.ocr_text || "");
        setExtractedMeta(props);
      })
      .catch((err) => console.error("Erreur chargement propriétés :", err));
  }, [selectedItem?.id]);

  if (!selectedItem) return null;

  const handleSaveProperty = (key: string, value: string) => {
    setObjectProperty(selectedItem.id, key, value).catch((err) =>
      console.error(`Erreur sauvegarde ${key} :`, err),
    );
  };

  const handleRunOcr = async () => {
    setIsLoadingOcr(true);
    try {
      const text = await getObjectOcr(selectedItem.id);
      setOcrText(text);
      const updatedProps = await getObjectProperties(selectedItem.id);
      setPrix(updatedProps.prix || "");
      setExtractedMeta(updatedProps);
    } catch (err) {
      alert("Erreur OCR : " + String(err));
    } finally {
      setIsLoadingOcr(false);
    }
  };

  return (
    <aside
      className="objecta-inspector"
      onMouseDown={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
      style={{
        position: "fixed",
        top: 68,
        right: 16,
        bottom: 16,
        width: 310,
        background: "white",
        border: "1px solid #e2e8f0",
        borderRadius: 10,
        boxShadow: "0 8px 24px rgba(0,0,0,0.1)",
        zIndex: 100,
        display: "flex",
        flexDirection: "column",
        padding: 16,
        gap: 14,
        overflowY: "auto",
        color: "#1e293b",
        fontSize: 13,
      }}
    >
      {/* En-tête */}
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          borderBottom: "1px solid #f1f5f9",
          paddingBottom: 10,
        }}
      >
        <strong style={{ fontSize: 14 }}>
          {selectedItem.object_type === "image"
            ? "🖼️ Inspecteur Image"
            : selectedItem.object_type === "group"
              ? "📁 Inspecteur Groupe"
              : selectedItem.object_type === "formula"
                ? "ƒx Inspecteur Formule"
                : selectedItem.object_type === "link"
                  ? "🔗 Inspecteur Lien"
                  : selectedItem.object_type === "document_replica"
                    ? "📄 Inspecteur Document"
                    : "📝 Inspecteur Texte"}
        </strong>
        <button
          onClick={onClose}
          style={{
            border: "none",
            background: "transparent",
            cursor: "pointer",
            fontSize: 14,
            color: "#64748b",
          }}
        >
          ✕
        </button>
      </div>

      {/* Informations générales */}
      <div style={{ fontSize: 11, color: "#64748b", lineHeight: 1.5 }}>
        <div>
          Position : {Math.round(selectedItem.x)}, {Math.round(selectedItem.y)}
        </div>
        <div>
          Taille : {Math.round(selectedItem.width)} ×{" "}
          {Math.round(selectedItem.height)} px
        </div>
        <div>
          Modifié : {new Date(selectedItem.updated_at).toLocaleTimeString()}
        </div>
      </div>

      {/* Métadonnées intelligentes */}
      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 11, fontWeight: 600, color: "#475569" }}>
            Auteur
          </span>
          <input
            type="text"
            value={author}
            onChange={(e) => {
              setAuthor(e.target.value);
              handleSaveProperty("author", e.target.value);
            }}
            placeholder="Ex : Jean Dupont"
            style={inputStyle}
          />
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 11, fontWeight: 600, color: "#475569" }}>
            Projet
          </span>
          <input
            type="text"
            value={project}
            onChange={(e) => {
              setProject(e.target.value);
              handleSaveProperty("project", e.target.value);
            }}
            placeholder="Ex : Spécifications Objecta"
            style={inputStyle}
          />
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 11, fontWeight: 600, color: "#475569" }}>
            Tags (séparés par des virgules)
          </span>
          <input
            type="text"
            value={tags}
            onChange={(e) => {
              setTags(e.target.value);
              handleSaveProperty("tags", e.target.value);
            }}
            placeholder="Ex : urgent, idée, schéma"
            style={inputStyle}
          />
        </label>

        <label style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 11, fontWeight: 600, color: "#475569" }}>
            Prix / Valeur numérique (pour =SUM(prix))
          </span>
          <input
            type="number"
            value={prix}
            onChange={(e) => {
              setPrix(e.target.value);
              handleSaveProperty("prix", e.target.value);
            }}
            placeholder="Ex : 250"
            style={inputStyle}
          />
        </label>
      </div>

      {/* Section dédiée aux images : Données extraites + Texte OCR éditable */}
      {selectedItem.object_type === "image" && (
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 10,
            borderTop: "1px solid #f1f5f9",
            paddingTop: 12,
            flex: 1,
          }}
        >
          {/* Affichage des données structurées détectées automatiquement */}
          <div
            style={{
              background: "#f8fafc",
              border: "1px solid #e2e8f0",
              borderRadius: 8,
              padding: 10,
              display: "flex",
              flexDirection: "column",
              gap: 4,
              fontSize: 12,
            }}
          >
            <strong style={{ fontSize: 11, color: "#0f172a", marginBottom: 2 }}>
              ✨ Données détectées automatiquement
            </strong>
            {extractedMeta.date && (
              <div>
                📅 <strong>Date :</strong> {extractedMeta.date}
              </div>
            )}
            {extractedMeta.montant && (
              <div>
                💶 <strong>Montant :</strong> {extractedMeta.montant} €
              </div>
            )}
            {extractedMeta.tva && (
              <div>
                🧾 <strong>TVA :</strong> {extractedMeta.tva} €
              </div>
            )}
            {extractedMeta.reference && (
              <div>
                🔖 <strong>Réf :</strong> {extractedMeta.reference}
              </div>
            )}
            {extractedMeta.email && (
              <div>
                ✉️ <strong>Email :</strong> {extractedMeta.email}
              </div>
            )}
            {extractedMeta.telephone && (
              <div>
                📞 <strong>Tél :</strong> {extractedMeta.telephone}
              </div>
            )}
            {extractedMeta.url && (
              <div>
                🌐 <strong>URL :</strong> {extractedMeta.url}
              </div>
            )}
            {!extractedMeta.date &&
              !extractedMeta.montant &&
              !extractedMeta.tva &&
              !extractedMeta.email &&
              !extractedMeta.telephone &&
              !extractedMeta.reference &&
              !extractedMeta.url && (
                <span style={{ color: "#94a3b8", fontSize: 11 }}>
                  Aucune donnée structurée détectée (cliquez sur « Relancer OCR
                  »).
                </span>
              )}
          </div>

          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
            }}
          >
            <span style={{ fontSize: 11, fontWeight: 600, color: "#475569" }}>
              Texte OCR reconnu (éditable)
            </span>
            <button
              onClick={handleRunOcr}
              disabled={isLoadingOcr}
              style={{
                fontSize: 11,
                padding: "3px 8px",
                borderRadius: 4,
                border: "1px solid #cbd5e1",
                background: "#f8fafc",
                color: "#1e293b",
                whiteSpace: "nowrap",
                display: "inline-flex",
                alignItems: "center",
                gap: 4,
                cursor: "pointer",
              }}
            >
              {isLoadingOcr ? "Analyse..." : "🔄 Relancer OCR"}
            </button>
          </div>

          <textarea
            value={ocrText}
            onChange={(e) => {
              setOcrText(e.target.value);
              handleSaveProperty("ocr_text", e.target.value);
            }}
            placeholder="Aucun texte extrait pour le moment..."
            style={{
              width: "100%",
              minHeight: 140,
              flex: 1,
              padding: 8,
              borderRadius: 6,
              border: "1px solid #cbd5e1",
              fontSize: 12,
              fontFamily: "inherit",
              resize: "vertical",
              boxSizing: "border-box",
            }}
          />

          <button
            disabled={!ocrText.trim()}
            onClick={() =>
              onCreateTextFromOcr(
                selectedItem.x + selectedItem.width + 24,
                selectedItem.y,
                ocrText,
              )
            }
            style={{
              padding: "8px 12px",
              borderRadius: 6,
              border: "none",
              background: ocrText.trim() ? "#2563eb" : "#cbd5e1",
              color: "white",
              fontWeight: 600,
              fontSize: 12,
              cursor: ocrText.trim() ? "pointer" : "not-allowed",
            }}
          >
            ✨ Convertir en bloc texte éditable
          </button>

          <button
            onClick={() => onReconstructInvoice(selectedItem)}
            style={{
              padding: "8px 12px",
              borderRadius: 6,
              border: "1px solid #3b82f6",
              background: "#eff6ff",
              color: "#1d4ed8",
              fontWeight: 600,
              fontSize: 12,
              cursor: "pointer",
            }}
          >
            🧾 Reconstituer la facture (Groupe)
          </button>
        </div>
      )}
    </aside>
  );
};

const inputStyle: React.CSSProperties = {
  padding: "6px 8px",
  borderRadius: 6,
  border: "1px solid #cbd5e1",
  background: "#ffffff",
  color: "#0f172a",
  fontSize: 12,
  outline: "none",
};
