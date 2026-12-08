import React, { useEffect, useRef, useState } from "react";

interface LayoutItem {
  id: string;
  bounds: { x: number; y: number; width: number; height: number };
  kind: "text" | "rectangle" | "line" | "table";
  content?: string;
  semanticType?: string;
  columns?: string[];
  rows?: string[][];
  thickness?: number;
  style: {
    fontFamily: string;
    fontSize: number;
    fontWeight: number;
    italic: boolean;
    underline: boolean;
    color: string;
    align: "left" | "center" | "right";
    fill?: string;
    border?: string;
  };
}

interface DocumentReplicaPayload {
  version: number;
  documentType: string;
  canvas: { width: number; height: number };
  metadata: {
    invoiceNumber: string;
    date: string;
    customer: string;
    supplier: string;
    subtotal: number;
    vat: number;
    total: number;
  };
  items: LayoutItem[];
}

interface DocumentReplicaObjectProps {
  content: string;
  onChange: (newJson: string) => void;
}

export const DocumentReplicaObject: React.FC<DocumentReplicaObjectProps> = ({
  content,
  onChange,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [scale, setScale] = useState(1);
  const [selectedSubId, setSelectedSubId] = useState<string | null>(null);
  const [editingSubId, setEditingSubId] = useState<string | null>(null);

  let doc: DocumentReplicaPayload | null = null;
  try {
    doc = JSON.parse(content);
  } catch {
    doc = null;
  }

  // Adapte automatiquement l'échelle du rendu 2D à la taille du cadre sur le canvas
  useEffect(() => {
    if (!containerRef.current || !doc?.canvas.width) return;
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const w = entry.contentRect.width;
        if (w > 0 && doc!.canvas.width > 0) {
          setScale(w / doc!.canvas.width);
        }
      }
    });
    observer.observe(containerRef.current);
    return () => observer.disconnect();
  }, [doc?.canvas.width]);

  if (!doc) {
    return <div style={{ padding: 12, color: "#ef4444" }}>Document invalide</div>;
  }

  const handleTextUpdate = (itemId: string, newText: string) => {
    const updated: DocumentReplicaPayload = {
      ...doc!,
      items: doc!.items.map((it) =>
        it.id === itemId ? { ...it, content: newText } : it
      ),
    };
    onChange(JSON.stringify(updated));
  };

  const handleTableCellUpdate = (
    itemId: string,
    rowIdx: number,
    colIdx: number,
    val: string
  ) => {
    const updated: DocumentReplicaPayload = {
      ...doc!,
      items: doc!.items.map((it) => {
        if (it.id !== itemId || !it.rows) return it;
        const nextRows = it.rows.map((r, ri) =>
          ri === rowIdx ? r.map((c, ci) => (ci === colIdx ? val : c)) : r
        );
        return { ...it, rows: nextRows };
      }),
    };
    onChange(JSON.stringify(updated));
  };

  return (
    <div
      ref={containerRef}
      onMouseDown={() => {
        setSelectedSubId(null);
        setEditingSubId(null);
      }}
      style={{
        width: "100%",
        height: "100%",
        background: "#ffffff",
        overflow: "hidden",
        position: "relative",
        borderBottomLeftRadius: 6,
        borderBottomRightRadius: 6,
      }}
    >
      {/* Calque 2D mis à l'échelle exacte de l'original */}
      <div
        style={{
          width: doc.canvas.width,
          height: doc.canvas.height,
          transform: `scale(${scale})`,
          transformOrigin: "0 0",
          position: "relative",
          background: "#ffffff",
        }}
      >
        {doc.items.map((el) => {
          const isSubSelected = selectedSubId === el.id;
          const isSubEditing = editingSubId === el.id;

          if (el.kind === "table") {
            return (
              <div
                key={el.id}
                onMouseDown={(e) => {
                  e.stopPropagation();
                  setSelectedSubId(el.id);
                }}
                style={{
                  position: "absolute",
                  left: el.bounds.x,
                  top: el.bounds.y,
                  width: el.bounds.width,
                  outline: isSubSelected ? "2px solid #2563eb" : "none",
                }}
              >
                <table
                  style={{
                    width: "100%",
                    borderCollapse: "collapse",
                    fontFamily: el.style.fontFamily,
                    fontSize: el.style.fontSize,
                    color: el.style.color,
                  }}
                >
                  {el.columns && el.columns.length > 0 && (
                    <thead>
                      <tr style={{ background: "#f1f5f9" }}>
                        {el.columns.map((col, ci) => (
                          <th
                            key={ci}
                            style={{
                              borderBottom: "2px solid #0f172a",
                              padding: "6px 8px",
                              textAlign: ci === 0 ? "left" : "right",
                              fontWeight: 700,
                            }}
                          >
                            {col}
                          </th>
                        ))}
                      </tr>
                    </thead>
                  )}
                  <tbody>
                    {(el.rows || []).map((row, ri) => {
                      const isTotalRow = row
                        .join(" ")
                        .toUpperCase()
                        .includes("TOTAL");
                      return (
                        <tr
                          key={ri}
                          style={{
                            background: isTotalRow ? "#0f172a" : "transparent",
                            color: isTotalRow ? "#ffffff" : "#0f172a",
                            fontWeight: isTotalRow ? 700 : 400,
                          }}
                        >
                          {row.map((cell, ci) => (
                            <td
                              key={ci}
                              style={{
                                borderBottom: "1px solid #e2e8f0",
                                padding: "4px 6px",
                              }}
                            >
                              <input
                                type="text"
                                value={cell}
                                onMouseDown={(e) => e.stopPropagation()}
                                onChange={(e) =>
                                  handleTableCellUpdate(
                                    el.id,
                                    ri,
                                    ci,
                                    e.target.value
                                  )
                                }
                                style={{
                                  width: "100%",
                                  border: "none",
                                  outline: "none",
                                  background: "transparent",
                                  color: "inherit",
                                  fontWeight: "inherit",
                                  fontSize: "inherit",
                                  textAlign: ci === 0 ? "left" : "right",
                                }}
                              />
                            </td>
                          ))}
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            );
          }
          // Rendu d'un bloc Texte positionné au pixel près
          return (
            <div
              key={el.id}
              onMouseDown={(e) => {
                e.stopPropagation();
                setSelectedSubId(el.id);
              }}
              onDoubleClick={(e) => {
                e.stopPropagation();
                setEditingSubId(el.id);
              }}
              title={
                el.semanticType
                  ? `Type détecté : ${el.semanticType} (Double-clic pour éditer)`
                  : "Double-clic pour éditer ce texte"
              }
              style={{
                position: "absolute",
                left: el.bounds.x,
                top: el.bounds.y,
                minWidth: el.bounds.width,
                minHeight: el.bounds.height,
                fontFamily: el.style.fontFamily,
                fontSize: el.style.fontSize,
                fontWeight: el.style.fontWeight,
                fontStyle: el.style.italic ? "italic" : "normal",
                textDecoration: el.style.underline ? "underline" : "none",
                color: el.style.color,
                textAlign: el.style.align,
                outline: isSubSelected
                  ? "1.5px dashed #3b82f6"
                  : el.semanticType
                    ? "1px dotted #94a3b8"
                    : "none",
                borderRadius: 3,
                padding: "1px 3px",
                cursor: "text",
                whiteSpace: "pre-wrap",
              }}
            >
              {isSubEditing ? (
                <input
                  type="text"
                  autoFocus
                  value={el.content || ""}
                  onMouseDown={(e) => e.stopPropagation()}
                  onChange={(e) => handleTextUpdate(el.id, e.target.value)}
                  onBlur={() => setEditingSubId(null)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === "Escape") {
                      setEditingSubId(null);
                    }
                  }}
                  style={{
                    fontSize: "inherit",
                    fontWeight: "inherit",
                    fontFamily: "inherit",
                    color: "#0f172a",
                    background: "#eff6ff",
                    border: "1px solid #3b82f6",
                    borderRadius: 3,
                    padding: "0 4px",
                    outline: "none",
                    width: Math.max(el.bounds.width + 40, 140),
                  }}
                />
              ) : (
                el.content
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};