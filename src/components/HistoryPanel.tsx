import React, { useEffect, useState } from "react";
import {
  createRevision,
  DocumentRevision,
  listRevisions,
  restoreRevision,
} from "../services/tauriApi";
import { ObjectaItem } from "../types/objecta";

interface HistoryPanelProps {
  isOpen: boolean;
  onClose: () => void;
  onRestoreItems: (items: ObjectaItem[]) => void;
}

export const HistoryPanel: React.FC<HistoryPanelProps> = ({
  isOpen,
  onClose,
  onRestoreItems,
}) => {
  const [revisions, setRevisions] = useState<DocumentRevision[]>([]);
  const [label, setLabel] = useState("");

  useEffect(() => {
    if (!isOpen) return;
    listRevisions()
      .then(setRevisions)
      .catch((err) => console.error("Erreur chargement historique :", err));
  }, [isOpen]);

  if (!isOpen) return null;

  const handleCreateSnapshot = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleanLabel =
      label.trim() || `Version du ${new Date().toLocaleTimeString()}`;
    try {
      const created = await createRevision(cleanLabel);
      setRevisions((prev) => [created, ...prev]);
      setLabel("");
    } catch (err) {
      alert("Erreur sauvegarde version : " + String(err));
    }
  };

  const handleRestore = async (rev: DocumentRevision) => {
    const confirmed = window.confirm(
      `Restaurer la version « ${rev.label} » (${rev.item_count} objets) ?\nPensez à enregistrer votre état actuel avant si besoin.`,
    );
    if (!confirmed) return;

    try {
      const restoredItems = await restoreRevision(rev.id);
      onRestoreItems(restoredItems);
    } catch (err) {
      alert("Erreur lors de la restauration : " + String(err));
    }
  };

  return (
    <aside
      className="objecta-history"
      onMouseDown={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
      style={{
        position: "fixed",
        top: 68,
        left: 16,
        bottom: 16,
        width: 310,
        background: "white",
        border: "1px solid #e2e8f0",
        borderRadius: 10,
        boxShadow: "0 8px 24px rgba(0,0,0,0.12)",
        zIndex: 110,
        display: "flex",
        flexDirection: "column",
        padding: 16,
        gap: 12,
        color: "#1e293b",
        fontSize: 13,
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          borderBottom: "1px solid #f1f5f9",
          paddingBottom: 10,
        }}
      >
        <strong style={{ fontSize: 14 }}>🕰️ Historique du document</strong>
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

      {/* Formulaire de création d'un point de sauvegarde */}
      <form
        onSubmit={handleCreateSnapshot}
        style={{ display: "flex", flexDirection: "column", gap: 6 }}
      >
        <input
          type="text"
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          placeholder="Nom de la version (ex: Brouillon v1)..."
          style={{
            padding: "6px 8px",
            borderRadius: 6,
            border: "1px solid #cbd5e1",
            fontSize: 12,
            outline: "none",
          }}
        />
        <button
          type="submit"
          style={{
            padding: "7px 10px",
            borderRadius: 6,
            border: "none",
            background: "#0f172a",
            color: "white",
            fontWeight: 600,
            fontSize: 12,
            cursor: "pointer",
          }}
        >
          📸 Figer l'état actuel (Snapshot)
        </button>
      </form>

      {/* Liste chronologique des révisions */}
      <div
        style={{
          flex: 1,
          overflowY: "auto",
          display: "flex",
          flexDirection: "column",
          gap: 8,
          marginTop: 4,
        }}
      >
        {revisions.length === 0 ? (
          <div
            style={{
              fontSize: 12,
              color: "#64748b",
              textAlign: "center",
              marginTop: 20,
            }}
          >
            Aucune révision enregistrée dans ce fichier .objecta.
          </div>
        ) : (
          revisions.map((rev) => (
            <div
              key={rev.id}
              style={{
                padding: 10,
                borderRadius: 8,
                border: "1px solid #e2e8f0",
                background: "#f8fafc",
                display: "flex",
                flexDirection: "column",
                gap: 6,
              }}
            >
              <div style={{ fontWeight: 600, fontSize: 12, color: "#0f172a" }}>
                {rev.label}
              </div>
              <div style={{ fontSize: 11, color: "#64748b" }}>
                {new Date(rev.created_at).toLocaleString()} • {rev.item_count}{" "}
                objet(s)
              </div>
              <button
                onClick={() => handleRestore(rev)}
                style={{
                  alignSelf: "flex-start",
                  padding: "4px 8px",
                  borderRadius: 5,
                  border: "1px solid #cbd5e1",
                  background: "white",
                  color: "#2563eb",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                }}
              >
                ⏪ Restaurer cet état
              </button>
            </div>
          ))
        )}
      </div>
    </aside>
  );
};
