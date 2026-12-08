import React, { useEffect, useRef, useState } from "react";

interface LayoutItem {
  id: string;
  bounds: { x: number; y: number; width: number; height: number };
  confidence?: number;
  kind: "text" | "table" | "image-fragment";
  content?: string;
  sourceArea?: { x: number; y: number; width: number; height: number };
  dataUrl?: string;
  columns?: string[];
  colWidths?: number[];
  rows?: string[][];
  style: {
    fontFamily: string;
    fontSize: number;
    fontWeight: number;
    italic: boolean;
    underline: boolean;
    color: string;
    align: "left" | "center" | "right";
    lineHeight?: number;
    letterSpacing?: number;
    fill?: string;
    border?: string;
  };
}
interface DocumentReplicaPayload {
  version: number;
  documentType: string;
  canvas: { width: number; height: number };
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
  const [editingTextId, setEditingTextId] = useState<string | null>(null);
  const [editingCell, setEditingCell] = useState<{
    tableId: string;
    row: number;
    col: number;
  } | null>(null);

  let doc: DocumentReplicaPayload | null = null;
  try {
    doc = JSON.parse(content);
  } catch {
    doc = null;
  }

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
    return (
      <div style={{ padding: 12, color: "#ef4444" }}>Document invalide</div>
    );
  }

  const handleTextUpdate = (itemId: string, newText: string) => {
    const updated: DocumentReplicaPayload = {
      ...doc!,
      items: doc!.items.map((it) =>
        it.id === itemId ? { ...it, content: newText } : it,
      ),
    };
    onChange(JSON.stringify(updated));
  };

  const handleTableCellUpdate = (
    itemId: string,
    rowIdx: number,
    colIdx: number,
    val: string,
  ) => {
    const updated: DocumentReplicaPayload = {
      ...doc!,
      items: doc!.items.map((it) => {
        if (it.id !== itemId || !it.rows) return it;
        const nextRows = it.rows.map((r, ri) =>
          ri === rowIdx ? r.map((c, ci) => (ci === colIdx ? val : c)) : r,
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
        setEditingTextId(null);
        setEditingCell(null);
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

          if (el.kind === "image-fragment" && el.dataUrl) {
            return (
              <img
                key={el.id}
                src={el.dataUrl}
                alt="Fragment source préservé"
                title={`Fragment visuel préservé (confiance OCR : ${Math.round((el.confidence || 0.8) * 100)}%)`}
                style={{
                  position: "absolute",
                  left: el.bounds.x,
                  top: el.bounds.y,
                  width: el.bounds.width,
                  height: el.bounds.height,
                  objectFit: "fill",
                  zIndex: 5,
                  pointerEvents: "none",
                }}
              />
            );
          }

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
                  outline: isSubSelected ? "1.5px dashed #3b82f6" : "none",
                }}
              >
                <table
                  style={{
                    width: "100%",
                    borderCollapse: "collapse",
                    tableLayout: "fixed",
                    fontFamily: el.style.fontFamily,
                    fontSize: el.style.fontSize,
                    lineHeight: el.style.lineHeight,
                    letterSpacing: el.style.letterSpacing,
                    color: el.style.color,
                  }}
                >
                  {el.colWidths && el.colWidths.length > 0 && (
                    <colgroup>
                      {el.colWidths.map((wPct, wi) => (
                        <col key={wi} style={{ width: `${wPct}%` }} />
                      ))}
                    </colgroup>
                  )}

                  {el.columns && el.columns.length > 0 && (
                    <thead>
                      <tr style={{ background: "#0f172a", color: "#ffffff" }}>
                        {el.columns.map((col, ci) => (
                          <th
                            key={ci}
                            style={{
                              padding: "8px 10px",
                              textAlign: ci === 0 ? "left" : "right",
                              fontWeight: 700,
                              whiteSpace: "nowrap",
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
                      const rowUpper = row.join(" ").toUpperCase();
                      const isTotalRow =
                        rowUpper.includes("TOTAL") &&
                        !rowUpper.includes("SOUS");
                      const isSubTotalOrVat =
                        rowUpper.includes("SOUS") || rowUpper.includes("TVA");

                      return (
                        <tr
                          key={ri}
                          style={{
                            background: isTotalRow ? "#0f172a" : "#ffffff",
                            color: isTotalRow ? "#ffffff" : "#1e293b",
                            fontWeight:
                              isTotalRow || isSubTotalOrVat ? 700 : 400,
                            borderBottom: isSubTotalOrVat
                              ? "none"
                              : "1px solid #cbd5e1",
                          }}
                        >
                          {row.map((cell, ci) => {
                            const isCellEditing =
                              editingCell?.tableId === el.id &&
                              editingCell?.row === ri &&
                              editingCell?.col === ci;

                            return (
                              <td
                                key={ci}
                                onDoubleClick={(e) => {
                                  e.stopPropagation();
                                  setEditingCell({
                                    tableId: el.id,
                                    row: ri,
                                    col: ci,
                                  });
                                }}
                                title="Double-clic pour éditer la cellule"
                                style={{
                                  padding: "7px 10px",
                                  textAlign: ci === 0 ? "left" : "right",
                                  whiteSpace: ci === 0 ? "normal" : "nowrap",
                                  cursor: "text",
                                }}
                              >
                                {isCellEditing ? (
                                  <input
                                    type="text"
                                    autoFocus
                                    value={cell}
                                    onMouseDown={(e) => e.stopPropagation()}
                                    onChange={(e) =>
                                      handleTableCellUpdate(
                                        el.id,
                                        ri,
                                        ci,
                                        e.target.value,
                                      )
                                    }
                                    onBlur={() => setEditingCell(null)}
                                    onKeyDown={(e) => {
                                      if (
                                        e.key === "Enter" ||
                                        e.key === "Escape"
                                      ) {
                                        setEditingCell(null);
                                      }
                                    }}
                                    style={{
                                      width: "100%",
                                      padding: "2px 4px",
                                      border: "1px solid #3b82f6",
                                      borderRadius: 3,
                                      background: "#ffffff",
                                      color: "#0f172a",
                                      fontSize: "inherit",
                                      fontWeight: "inherit",
                                      textAlign: ci === 0 ? "left" : "right",
                                      outline: "none",
                                    }}
                                  />
                                ) : (
                                  <span>{cell}</span>
                                )}
                              </td>
                            );
                          })}
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            );
          }
          // Rendu texte pur sans champ HTML visible tant qu'il n'y a pas de double-clic
          const isTextEditing = editingTextId === el.id;

          return (
            <div
              key={el.id}
              onMouseDown={(e) => {
                e.stopPropagation();
                setSelectedSubId(el.id);
              }}
              onDoubleClick={(e) => {
                e.stopPropagation();
                setEditingTextId(el.id);
              }}
              title={`Confiance OCR : ${Math.round((el.confidence || 0.98) * 100)}% (Double-clic pour éditer)`}
              style={{
                position: "absolute",
                left: el.bounds.x,
                top: el.bounds.y,
                minWidth: el.bounds.width,
                minHeight: el.bounds.height,
                width: el.bounds.width,
                height: el.bounds.height,
                boxSizing: "border-box",
                fontFamily: el.style.fontFamily,
                fontSize: el.style.fontSize,
                fontWeight: el.style.fontWeight,
                lineHeight: el.style.lineHeight,
                letterSpacing: el.style.letterSpacing,
                fontStyle: el.style.italic ? "italic" : "normal",
                textDecoration: el.style.underline ? "underline" : "none",
                color: el.style.color,
                textAlign: el.style.align,
                outline: isSubSelected ? "1.5px dashed #3b82f6" : "none",
                borderRadius: 2,
                cursor: "text",
                whiteSpace: "pre-wrap",
              }}
            >
              {isTextEditing ? (
                <input
                  type="text"
                  autoFocus
                  value={el.content || ""}
                  onMouseDown={(e) => e.stopPropagation()}
                  onChange={(e) => handleTextUpdate(el.id, e.target.value)}
                  onBlur={() => setEditingTextId(null)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === "Escape") {
                      setEditingTextId(null);
                    }
                  }}
                  style={{
                    fontSize: "inherit",
                    fontWeight: "inherit",
                    fontFamily: "inherit",
                    color: "#0f172a",
                    background: "#ffffff",
                    border: "1px solid #3b82f6",
                    borderRadius: 3,
                    padding: "0 4px",
                    outline: "none",
                    width: Math.max(el.bounds.width + 40, 140),
                  }}
                />
              ) : (
                <span>{el.content}</span>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};
