import React from "react";
import { ObjectaItem } from "../types/objecta";

interface GroupObjectProps {
  item: ObjectaItem;
  childCount: number;
  isCollapsed: boolean;
  chromeVisible: boolean;
  editable: boolean;
  onToggleCollapse: () => void;
  onRename: (newTitle: string) => void;
  onUngroup: () => void;
}

export const GroupObject: React.FC<GroupObjectProps> = ({
  item,
  childCount,
  isCollapsed,
  chromeVisible,
  editable,
  onToggleCollapse,
  onRename,
  onUngroup,
}) => {
  return (
    <div
      className="objecta-group-frame"
      style={{
        width: "100%",
        height: "100%",
        background: chromeVisible
          ? isCollapsed
            ? "#eff6ff"
            : "rgba(241, 245, 249, 0.18)"
          : "transparent",
        border: chromeVisible ? "2px dashed #3b82f6" : "2px solid transparent",
        borderRadius: 10,
        boxSizing: "border-box",
        display: "flex",
        flexDirection: "column",
      }}
    >
      {/* Barre supérieure du groupe */}
      {chromeVisible && (
        <div
          style={{
            height: 32,
            background: "#dbeafe",
            borderBottom: isCollapsed ? "none" : "1px solid #bfdbfe",
            borderRadius: isCollapsed ? 8 : "8px 8px 0 0",
            padding: "0 10px",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 8,
          }}
        >
          <div
            style={{ display: "flex", alignItems: "center", gap: 6, flex: 1 }}
          >
            <button
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onToggleCollapse();
              }}
              title={isCollapsed ? "Déployer le groupe" : "Réduire le groupe"}
              style={{
                border: "none",
                background: "transparent",
                cursor: "pointer",
                fontSize: 12,
                color: "#1e40af",
                padding: 0,
              }}
            >
              {isCollapsed ? "▶" : "▼"}
            </button>

            <span>📁</span>

            <input
              type="text"
              value={item.content}
              onMouseDown={(e) => e.stopPropagation()}
              onChange={(e) => onRename(e.target.value)}
              readOnly={!editable}
              placeholder="Nom du groupe..."
              style={{
                border: "none",
                background: "transparent",
                fontWeight: 700,
                fontSize: 13,
                color: "#1e3a8a",
                outline: "none",
                width: "100%",
              }}
            />
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
            <span
              style={{
                fontSize: 11,
                background: "#bfdbfe",
                color: "#1e40af",
                padding: "1px 6px",
                borderRadius: 10,
                fontWeight: 600,
              }}
            >
              {childCount}
            </span>

            <button
              onMouseDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                onUngroup();
              }}
              title="Dissocier le groupe (conserve les objets)"
              style={{
                border: "1px solid #93c5fd",
                background: "white",
                color: "#1d4ed8",
                borderRadius: 4,
                fontSize: 10,
                padding: "2px 6px",
                cursor: "pointer",
              }}
            >
              Dissocier
            </button>
          </div>
        </div>
      )}

      {/* Corps du groupe lorsqu'il est réduit */}
      {isCollapsed && chromeVisible && (
        <div
          style={{
            padding: "8px 12px",
            fontSize: 12,
            color: "#475569",
            fontStyle: "italic",
          }}
        >
          Groupe réduit ({childCount} élément{childCount > 1 ? "s" : ""})
        </div>
      )}
    </div>
  );
};
