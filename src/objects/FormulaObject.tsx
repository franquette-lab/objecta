import React, { useState, useEffect } from "react";
import { ObjectaItem } from "../types/objecta";
import { evaluateFormula } from "../engine/formulaEngine";

interface FormulaObjectProps {
  item: ObjectaItem;
  items: ObjectaItem[];
  propertiesMap: Record<string, Record<string, string>>;
  onChangeFormula: (newFormula: string) => void;
}

export const FormulaObject: React.FC<FormulaObjectProps> = ({
  item,
  items,
  propertiesMap,
  onChangeFormula,
}) => {
  const [isEditing, setIsEditing] = useState(false);
  const [, setTick] = useState(0);

  // Rafraîchit automatiquement l'heure toutes les 30 secondes si la formule utilise =NOW()
  useEffect(() => {
    if (!item.content.toUpperCase().includes("NOW()")) return;
    const timer = setInterval(() => setTick((t) => t + 1), 30000);
    return () => clearInterval(timer);
  }, [item.content]);

  const result = evaluateFormula(item.content, items, propertiesMap);

  return (
    <div
      onDoubleClick={(e) => {
        e.stopPropagation();
        setIsEditing(true);
      }}
      style={{
        width: "100%",
        height: "100%",
        background: "linear-gradient(135deg, #f8fafc 0%, #eff6ff 100%)",
        borderBottomLeftRadius: 6,
        borderBottomRightRadius: 6,
        padding: 12,
        boxSizing: "border-box",
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        alignItems: "center",
        textAlign: "center",
      }}
    >
      {isEditing ? (
        <div
          onMouseDown={(e) => e.stopPropagation()}
          style={{
            width: "94%",
            display: "flex",
            gap: 6,
            alignItems: "center",
          }}
        >
          <input
            type="text"
            autoFocus
            value={item.content}
            onChange={(e) => onChangeFormula(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === "Escape") setIsEditing(false);
            }}
            placeholder='Ex: =COUNT(tags:"Urgent")'
            style={{
              flex: 1,
              padding: "6px 8px",
              fontSize: 13,
              fontFamily: "Consolas, monospace",
              border: "1px solid #3b82f6",
              borderRadius: 6,
              outline: "none",
              background: "#ffffff",
              color: "#0f172a",
            }}
          />
          <button
            onClick={() => setIsEditing(false)}
            style={{
              padding: "6px 10px",
              borderRadius: 6,
              border: "none",
              background: "#2563eb",
              color: "#ffffff",
              fontWeight: 600,
              fontSize: 12,
              cursor: "pointer",
            }}
          >
            OK
          </button>
        </div>
      ) : (
        <>
          <div
            style={{
              fontSize: 28,
              fontWeight: 800,
              color: "#1e3a8a",
              lineHeight: 1.2,
              wordBreak: "break-word",
            }}
          >
            {result}
          </div>
          <div
            title="Double-cliquez pour modifier la formule"
            style={{
              marginTop: 6,
              fontSize: 11,
              fontFamily: "Consolas, monospace",
              color: "#64748b",
              background: "rgba(255,255,255,0.7)",
              padding: "2px 6px",
              borderRadius: 4,
              cursor: "pointer",
            }}
          >
            {item.content}
          </div>
        </>
      )}
    </div>
  );
};
