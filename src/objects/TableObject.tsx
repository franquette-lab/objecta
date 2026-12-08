import React from "react";

interface TableObjectProps {
  content: string;
  onChange: (newContent: string) => void;
  isEditable: boolean;
}

export const TableObject: React.FC<TableObjectProps> = ({
  content,
  onChange,
  isEditable,
}) => {
  let rows: string[][] = [
    ["Colonne 1", "Colonne 2", "Colonne 3"],
    ["", "", ""],
  ];

  try {
    const parsed = JSON.parse(content);
    if (Array.isArray(parsed) && parsed.length > 0) {
      rows = parsed;
    }
  } catch {
    // Garde le tableau par défaut si le JSON est vide
  }

  // Normalise le nombre de colonnes sur toutes les lignes
  const maxCols = Math.max(...rows.map((r) => r.length), 1);
  const normalizedRows = rows.map((r) => {
    const copy = [...r];
    while (copy.length < maxCols) copy.push("");
    return copy;
  });

  const handleCellChange = (rIdx: number, cIdx: number, val: string) => {
    const updated = normalizedRows.map((row, ri) =>
      ri === rIdx ? row.map((cell, ci) => (ci === cIdx ? val : cell)) : row,
    );
    onChange(JSON.stringify(updated));
  };

  const handleAddRow = () => {
    const emptyRow = Array(maxCols).fill("");
    onChange(JSON.stringify([...normalizedRows, emptyRow]));
  };

  const handleAddCol = () => {
    const updated = normalizedRows.map((row, idx) => [
      ...row,
      idx === 0 ? `Col ${maxCols + 1}` : "",
    ]);
    onChange(JSON.stringify(updated));
  };

  return (
    <div
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        background: "white",
        borderBottomLeftRadius: 6,
        borderBottomRightRadius: 6,
        overflow: "hidden",
      }}
    >
      <div style={{ flex: 1, overflow: "auto" }}>
        <table
          style={{
            width: "100%",
            borderCollapse: "collapse",
            fontSize: 12,
            color: "#0f172a",
          }}
        >
          <tbody>
            {normalizedRows.map((row, rIdx) => {
              const isHeader = rIdx === 0;
              return (
                <tr key={rIdx}>
                  {row.map((cell, cIdx) => (
                    <td
                      key={cIdx}
                      style={{
                        border: "1px solid #cbd5e1",
                        padding: 0,
                        background: isHeader ? "#f1f5f9" : "#ffffff",
                      }}
                    >
                      <input
                        type="text"
                        value={cell}
                        readOnly={!isEditable}
                        onDoubleClick={() => {
                          if (!isEditable) {
                            (
                              document.activeElement as HTMLElement | null
                            )?.blur();
                          }
                        }}
                        onMouseDown={(e) => e.stopPropagation()}
                        onChange={(e) =>
                          handleCellChange(rIdx, cIdx, e.target.value)
                        }
                        style={{
                          width: "100%",
                          boxSizing: "border-box",
                          border: "none",
                          outline: "none",
                          padding: "5px 7px",
                          fontSize: 12,
                          fontWeight: isHeader ? 700 : 400,
                          background: "transparent",
                          color: isHeader ? "#1e293b" : "#334155",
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

      {/* Barre inférieure du tableau */}
      {isEditable && (
        <div
          style={{
            height: 24,
            background: "#f8fafc",
            borderTop: "1px solid #e2e8f0",
            display: "flex",
            gap: 6,
            alignItems: "center",
            padding: "0 8px",
          }}
        >
          <button
            onMouseDown={(e) => e.stopPropagation()}
            onClick={handleAddRow}
            style={miniBtnStyle}
          >
            + Ligne
          </button>
          <button
            onMouseDown={(e) => e.stopPropagation()}
            onClick={handleAddCol}
            style={miniBtnStyle}
          >
            + Colonne
          </button>
        </div>
      )}
    </div>
  );
};

const miniBtnStyle: React.CSSProperties = {
  border: "1px solid #cbd5e1",
  background: "white",
  color: "#334155",
  borderRadius: 4,
  fontSize: 10,
  padding: "1px 6px",
  cursor: "pointer",
};
