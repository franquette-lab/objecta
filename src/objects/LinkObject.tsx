import React from "react";
import { openUrl } from "@tauri-apps/plugin-opener";

interface LinkMetadata {
  url: string;
  title: string;
  description: string;
  is_internal: boolean;
}

interface LinkObjectProps {
  content: string;
  onJumpToInternalObject: (targetId: string) => void;
}

export const LinkObject: React.FC<LinkObjectProps> = ({
  content,
  onJumpToInternalObject,
}) => {
  let meta: LinkMetadata;
  try {
    meta = JSON.parse(content);
  } catch {
    meta = {
      url: content,
      title: content,
      description: "Lien",
      is_internal: content.startsWith("objecta://"),
    };
  }

  const handleOpen = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (meta.is_internal) {
      const targetId = meta.url.replace("objecta://", "").trim();
      onJumpToInternalObject(targetId);
    } else {
      await openUrl(meta.url);
    }
  };

  return (
    <div
      style={{
        padding: 12,
        display: "flex",
        flexDirection: "column",
        justifyContent: "space-between",
        height: "100%",
        boxSizing: "border-box",
        background: meta.is_internal ? "#f0fdf4" : "#ffffff",
        borderBottomLeftRadius: 6,
        borderBottomRightRadius: 6,
      }}
    >
      <div>
        <div
          style={{
            fontWeight: 600,
            fontSize: 13,
            color: meta.is_internal ? "#166534" : "#0f172a",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
            marginBottom: 4,
          }}
          title={meta.title}
        >
          {meta.is_internal ? "🧭 " : "🌐 "}
          {meta.title}
        </div>
        <div
          style={{
            fontSize: 11,
            color: "#64748b",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
          title={meta.url}
        >
          {meta.url}
        </div>
      </div>

      <button
        onMouseDown={(e) => e.stopPropagation()}
        onClick={handleOpen}
        style={{
          alignSelf: "flex-start",
          marginTop: 6,
          padding: "4px 10px",
          fontSize: 11,
          fontWeight: 600,
          borderRadius: 5,
          border: meta.is_internal ? "1px solid #86efac" : "1px solid #cbd5e1",
          background: meta.is_internal ? "#dcfce7" : "#f8fafc",
          color: meta.is_internal ? "#15803d" : "#2563eb",
          cursor: "pointer",
        }}
      >
        {meta.is_internal ? "Aller à l'objet →" : "Ouvrir dans le navigateur ↗"}
      </button>
    </div>
  );
};
