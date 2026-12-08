import React, { useState, useRef, useEffect } from "react";
import { ObjectaItem } from "../types/objecta";
import { ImageObject } from "../objects/ImageObject";
import { LinkObject } from "../objects/LinkObject";
import { GroupObject } from "../objects/GroupObject";
import { getObjectOcr, searchObjects } from "../services/tauriApi";
import { Inspector } from "../components/Inspector";
import { HistoryPanel } from "../components/HistoryPanel";
import { FormulaObject } from "../objects/FormulaObject";
import { TableObject } from "../objects/TableObject";
import { DocumentReplicaObject } from "../objects/DocumentReplicaObject";

interface InfiniteCanvasProps {
  items: ObjectaItem[];
  propertiesMap: Record<string, Record<string, string>>;
  currentFilePath: string;
  onUpdateItems: (items: ObjectaItem[]) => void;
  onCreateItem: (x: number, y: number, initialContent?: string) => void;
  onUpdateProperty: (id: string, key: string, value: string) => void;
  onCreateGroup: (selectedIds: string[]) => Promise<string | undefined>;
  onUngroup: (groupId: string) => void;
  onDeleteItem: (id: string) => void;
  onNewDocument: () => void;
  onOpenDocument: () => void;
  onSaveDocumentAs: () => void;
  onRestoreDocument: (items: ObjectaItem[]) => void;
  onExportReport: () => void;
  onCreateFormula: () => void;
  onReconstructInvoice: (item: ObjectaItem) => void;
}

export const InfiniteCanvas: React.FC<InfiniteCanvasProps> = ({
  items,
  propertiesMap,
  currentFilePath,
  onUpdateItems,
  onCreateItem,
  onUpdateProperty,
  onCreateGroup,
  onUngroup,
  onDeleteItem,
  onNewDocument,
  onOpenDocument,
  onSaveDocumentAs,
  onRestoreDocument,
  onExportReport,
  onCreateFormula,
  onReconstructInvoice,
}) => {
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1);
  const [isPanning, setIsPanning] = useState(false);

  // Sélection multiple pour permettre le regroupement (Ctrl + G)
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [resizingId, setResizingId] = useState<string | null>(null);
  const [isHistoryOpen, setIsHistoryOpen] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const [matchedIds, setMatchedIds] = useState<string[]>([]);
  const [matchIndex, setMatchIndex] = useState(0);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const lastMouseWorld = useRef({ x: 0, y: 0 });
  const panStart = useRef({ x: 0, y: 0 });
  const resizeStart = useRef({ mouseX: 0, mouseY: 0, width: 0, height: 0 });

  // Calcule la profondeur hiérarchique d'un objet (0 = racine, 1 = dans un groupe, 2 = sous-groupe...)
  const getDepth = (itemId: string): number => {
    let depth = 0;
    let curr = propertiesMap[itemId]?.parent_id;
    const visited = new Set<string>();
    while (curr && !visited.has(curr)) {
      visited.add(curr);
      depth++;
      curr = propertiesMap[curr]?.parent_id;
    }
    return depth;
  };

  // Vérifie si un objet est masqué par un groupe ancêtre réduit
  const isHiddenByCollapsedAncestor = (itemId: string): boolean => {
    let curr = propertiesMap[itemId]?.parent_id;
    const visited = new Set<string>();
    while (curr && !visited.has(curr)) {
      visited.add(curr);
      if (propertiesMap[curr]?.is_collapsed === "true") {
        return true;
      }
      curr = propertiesMap[curr]?.parent_id;
    }
    return false;
  };

  // Récupère récursivement tous les descendants d'un groupe pour le déplacement en bloc
  const getDescendants = (rootId: string): ObjectaItem[] => {
    const direct = items.filter(
      (i) => propertiesMap[i.id]?.parent_id === rootId,
    );
    return direct.reduce<ObjectaItem[]>(
      (acc, child) => [...acc, child, ...getDescendants(child.id)],
      [],
    );
  };

  // Raccourcis clavier : Suppr (effacer) et Ctrl + G (grouper)
  useEffect(() => {
    const handleKeyDown = async (e: KeyboardEvent) => {
      const activeTag = document.activeElement?.tagName.toLowerCase();
      if (activeTag === "textarea" || activeTag === "input") return;

      if (e.key === "Delete" && selectedIds.length > 0) {
        selectedIds.forEach((id) => onDeleteItem(id));
        setSelectedIds([]);
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "g") {
        e.preventDefault();
        if (selectedIds.length >= 1) {
          const newGroupId = await onCreateGroup(selectedIds);
          if (newGroupId) {
            setSelectedIds([newGroupId]);
          }
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [selectedIds, onDeleteItem, onCreateGroup]);

  // Raccourci Ctrl + F pour la recherche
  useEffect(() => {
    const handleCtrlF = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
      }
    };
    window.addEventListener("keydown", handleCtrlF);
    return () => window.removeEventListener("keydown", handleCtrlF);
  }, []);

  useEffect(() => {
    if (!searchQuery.trim()) {
      setMatchedIds([]);
      setMatchIndex(0);
      return;
    }

    searchObjects(searchQuery)
      .then((ids) => {
        setMatchedIds(ids);
        setMatchIndex(0);
        if (ids.length > 0) {
          focusOnObject(ids[0]);
        }
      })
      .catch((err) => console.error("Erreur recherche :", err));
  }, [searchQuery]);

  const focusOnObject = (id: string) => {
    const target = items.find((i) => i.id === id);
    if (!target) return;

    // Déploie automatiquement les groupes parents si l'objet recherché était caché
    let curr = propertiesMap[id]?.parent_id;
    while (curr) {
      if (propertiesMap[curr]?.is_collapsed === "true") {
        onUpdateProperty(curr, "is_collapsed", "false");
      }
      curr = propertiesMap[curr]?.parent_id;
    }

    const targetZoom = 1;
    const centerX =
      window.innerWidth / 2 - (target.x + target.width / 2) * targetZoom;
    const centerY =
      window.innerHeight / 2 - (target.y + target.height / 2) * targetZoom;

    setZoom(targetZoom);
    setPan({ x: centerX, y: centerY });
    setSelectedIds([id]);
  };

  const handleNextMatch = () => {
    if (matchedIds.length === 0) return;
    const nextIdx = (matchIndex + 1) % matchedIds.length;
    setMatchIndex(nextIdx);
    focusOnObject(matchedIds[nextIdx]);
  };

  const handleWheel = (e: React.WheelEvent) => {
    const scaleFactor = e.deltaY < 0 ? 1.08 : 0.92;
    setZoom((prev) => Math.min(Math.max(prev * scaleFactor, 0.2), 4));
  };

  const handleCanvasMouseDown = (e: React.MouseEvent) => {
    if (e.target === e.currentTarget) {
      setSelectedIds([]);
      setIsPanning(true);
      panStart.current = { x: e.clientX - pan.x, y: e.clientY - pan.y };
    }
  };

  const handleCanvasDoubleClick = (e: React.MouseEvent) => {
    if (e.target === e.currentTarget) {
      const worldX = (e.clientX - pan.x) / zoom;
      const worldY = (e.clientY - pan.y) / zoom;
      onCreateItem(worldX, worldY);
    }
  };

  const handleSelectItem = (e: React.MouseEvent, item: ObjectaItem) => {
    e.stopPropagation();
    if (e.shiftKey) {
      // Shift + Clic : ajoute ou retire de la sélection multiple
      setSelectedIds((prev) =>
        prev.includes(item.id)
          ? prev.filter((id) => id !== item.id)
          : [...prev, item.id],
      );
    } else if (!selectedIds.includes(item.id)) {
      setSelectedIds([item.id]);
    }
  };

  const handleItemMouseDown = (e: React.MouseEvent, item: ObjectaItem) => {
    handleSelectItem(e, item);
    setDraggingId(item.id);
    lastMouseWorld.current = {
      x: (e.clientX - pan.x) / zoom,
      y: (e.clientY - pan.y) / zoom,
    };
  };

  const handleResizeMouseDown = (e: React.MouseEvent, item: ObjectaItem) => {
    e.stopPropagation();
    setSelectedIds([item.id]);
    setResizingId(item.id);
    resizeStart.current = {
      mouseX: e.clientX,
      mouseY: e.clientY,
      width: item.width,
      height: item.height,
    };
  };

  const handleShowOcr = async (item: ObjectaItem) => {
    try {
      const text = await getObjectOcr(item.id);
      if (!text.trim()) {
        alert("Aucun texte détecté dans cette capture.");
        return;
      }
      await navigator.clipboard.writeText(text);
      alert("Texte extrait (copié dans le presse-papiers) :\n\n" + text);
    } catch (err) {
      alert(String(err));
    }
  };
  const handleMouseMove = (e: React.MouseEvent) => {
    if (isPanning) {
      setPan({
        x: e.clientX - panStart.current.x,
        y: e.clientY - panStart.current.y,
      });
    } else if (draggingId) {
      const currentWorldX = (e.clientX - pan.x) / zoom;
      const currentWorldY = (e.clientY - pan.y) / zoom;
      const dx = currentWorldX - lastMouseWorld.current.x;
      const dy = currentWorldY - lastMouseWorld.current.y;
      lastMouseWorld.current = { x: currentWorldX, y: currentWorldY };

      const draggedItem = items.find((i) => i.id === draggingId);
      if (!draggedItem) return;

      // Déplace l'objet saisi ainsi que tous ses descendants s'il s'agit d'un groupe
      const toMove = [draggedItem, ...getDescendants(draggedItem.id)];
      const now = Date.now();
      const updatedBatch = toMove.map((obj) => ({
        ...obj,
        x: obj.x + dx,
        y: obj.y + dy,
        updated_at: now,
      }));

      onUpdateItems(updatedBatch);
    } else if (resizingId) {
      const item = items.find((i) => i.id === resizingId);
      if (item) {
        const deltaX = (e.clientX - resizeStart.current.mouseX) / zoom;
        const deltaY = (e.clientY - resizeStart.current.mouseY) / zoom;

        let newWidth = Math.max(
          140,
          Math.round(resizeStart.current.width + deltaX),
        );
        let newHeight = Math.max(
          70,
          Math.round(resizeStart.current.height + deltaY),
        );

        if (e.shiftKey) {
          const ratio = resizeStart.current.height / resizeStart.current.width;
          newHeight = Math.max(70, Math.round(newWidth * ratio));
        }

        onUpdateItems([
          {
            ...item,
            width: newWidth,
            height: newHeight,
            updated_at: Date.now(),
          },
        ]);
      }
    }
  };

  const handleMouseUp = () => {
    setIsPanning(false);
    setDraggingId(null);
    setResizingId(null);
  };

  // L'inspecteur s'affiche lorsqu'un seul objet (ou groupe) est sélectionné
  const singleSelectedItem =
    selectedIds.length === 1
      ? items.find((i) => i.id === selectedIds[0]) || null
      : null;

  const fileName = currentFilePath
    ? currentFilePath.split(/[\\/]/).pop()
    : "mon-document.objecta";

  // Filtre les objets masqués par un groupe replié
  const visibleItems = items.filter(
    (item) => !isHiddenByCollapsedAncestor(item.id),
  );

  return (
    <div
      onWheel={handleWheel}
      onMouseDown={handleCanvasMouseDown}
      onDoubleClick={handleCanvasDoubleClick}
      onMouseMove={handleMouseMove}
      onMouseUp={handleMouseUp}
      style={{
        width: "100vw",
        height: "100vh",
        overflow: "hidden",
        backgroundColor: "#f8fafc",
        backgroundImage: "radial-gradient(#cbd5e1 1px, transparent 1px)",
        backgroundSize: `${24 * zoom}px ${24 * zoom}px`,
        backgroundPosition: `${pan.x}px ${pan.y}px`,
        cursor: isPanning ? "grabbing" : resizingId ? "nwse-resize" : "grab",
        position: "relative",
        userSelect: "none",
      }}
    >
      {/* Barre supérieure gauche */}
      <div
        style={{
          position: "fixed",
          top: 16,
          left: 16,
          zIndex: 100,
          background: "white",
          padding: "8px 14px",
          borderRadius: 8,
          boxShadow: "0 2px 10px rgba(0,0,0,0.08)",
          fontSize: 13,
          color: "#334155",
          display: "flex",
          gap: 8,
          alignItems: "center",
          flexWrap: "wrap",
        }}
      >
        <strong>Objecta</strong>
        <span
          title={currentFilePath}
          style={{
            background: "#eff6ff",
            color: "#1d4ed8",
            padding: "2px 8px",
            borderRadius: 4,
            fontWeight: 600,
            fontSize: 12,
          }}
        >
          {fileName}
        </span>

        <button onClick={onNewDocument} style={toolbarBtnStyle}>
          📄 Nouveau
        </button>
        <button onClick={onOpenDocument} style={toolbarBtnStyle}>
          📂 Ouvrir
        </button>
        <button onClick={onSaveDocumentAs} style={toolbarBtnStyle}>
          💾 Enregistrer sous
        </button>
        <button
          onClick={() => setIsHistoryOpen((prev) => !prev)}
          style={toolbarBtnStyle}
        >
          🕰️ Historique
        </button>
        <button onClick={onExportReport} style={toolbarBtnStyle}>
          📑 Exporter rapport
        </button>

        <button onClick={() => onCreateFormula()} style={toolbarBtnStyle}>
          ƒx Formule
        </button>

        {/* Bouton de regroupement contextuel lorsque >= 1 objet est sélectionné */}
        {selectedIds.length >= 1 && (
          <button
            onClick={async () => {
              const newGroupId = await onCreateGroup(selectedIds);
              if (newGroupId) setSelectedIds([newGroupId]);
            }}
            title="Regrouper la sélection (Ctrl+G) — Maintenez Maj+Clic pour sélectionner plusieurs objets"
            style={{
              ...toolbarBtnStyle,
              background: "#dbeafe",
              borderColor: "#3b82f6",
              color: "#1e40af",
              fontWeight: 600,
            }}
          >
            📁 Grouper ({selectedIds.length})
          </button>
        )}

        <span style={{ color: "#cbd5e1" }}>|</span>
        <span style={{ fontSize: 12 }}>Zoom : {Math.round(zoom * 100)}%</span>
        <button
          onClick={() => {
            setPan({ x: 0, y: 0 });
            setZoom(1);
          }}
          style={toolbarBtnStyle}
        >
          Recentrer
        </button>
      </div>

      {/* Barre de recherche plein texte en haut à droite */}
      <div
        style={{
          position: "fixed",
          top: 16,
          right: 16,
          zIndex: 100,
          background: "white",
          padding: "6px 12px",
          borderRadius: 8,
          boxShadow: "0 2px 10px rgba(0,0,0,0.08)",
          display: "flex",
          alignItems: "center",
          gap: 8,
          border: searchQuery ? "1px solid #f59e0b" : "1px solid #e2e8f0",
        }}
      >
        <span style={{ fontSize: 13 }}>🔎</span>
        <input
          ref={searchInputRef}
          type="text"
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") handleNextMatch();
            if (e.key === "Escape") setSearchQuery("");
          }}
          placeholder="Rechercher (texte, OCR, groupe)... Ctrl+F"
          style={{
            border: "none",
            outline: "none",
            fontSize: 13,
            width: 230,
            color: "#1e293b",
          }}
        />
        {searchQuery && (
          <>
            <span
              style={{ fontSize: 11, color: "#64748b", whiteSpace: "nowrap" }}
            >
              {matchedIds.length > 0
                ? `${matchIndex + 1} / ${matchedIds.length}`
                : "0 résultat"}
            </span>
            {matchedIds.length > 1 && (
              <button
                onClick={handleNextMatch}
                title="Résultat suivant (Entrée)"
                style={{
                  border: "1px solid #cbd5e1",
                  background: "#f8fafc",
                  borderRadius: 4,
                  cursor: "pointer",
                  fontSize: 11,
                  padding: "2px 6px",
                }}
              >
                ↓
              </button>
            )}
            <button
              onClick={() => setSearchQuery("")}
              title="Effacer la recherche"
              style={{
                border: "none",
                background: "transparent",
                color: "#94a3b8",
                cursor: "pointer",
                fontWeight: "bold",
              }}
            >
              ✕
            </button>
          </>
        )}
      </div>
      {/* Espace infini transformé */}
      <div
        style={{
          transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          transformOrigin: "0 0",
          position: "absolute",
          top: 0,
          left: 0,
        }}
      >
        {visibleItems.map((item) => {
          const isSelected = selectedIds.includes(item.id);
          const isSearchActive = searchQuery.trim().length > 0;
          const isMatch = matchedIds.includes(item.id);
          const isGroup = item.object_type === "group";
          const isCollapsed = propertiesMap[item.id]?.is_collapsed === "true";
          const depth = getDepth(item.id);

          // Les groupes sont placés derrière leurs enfants, tout en respectant l'imbrication
          const zIndex = isGroup ? 1 + depth : 20 + depth;

          return (
            <div
              key={item.id}
              onMouseDown={(e) => handleSelectItem(e, item)}
              style={{
                position: "absolute",
                left: item.x,
                top: item.y,
                width: isGroup && isCollapsed ? 250 : item.width,
                height: isGroup && isCollapsed ? 68 : item.height,
                zIndex,
                background: isGroup ? "transparent" : "white",
                opacity: isSearchActive && !isMatch ? 0.3 : 1,
                border: isGroup
                  ? "none"
                  : isMatch
                    ? "3px solid #f59e0b"
                    : isSelected
                      ? "2px solid #3b82f6"
                      : "1px solid #cbd5e1",
                borderRadius: 8,
                boxShadow: isGroup
                  ? "none"
                  : isMatch
                    ? "0 0 24px rgba(245,158,11,0.45)"
                    : isSelected
                      ? "0 8px 20px rgba(59,130,246,0.18)"
                      : "0 4px 12px rgba(0,0,0,0.06)",
                display: "flex",
                flexDirection: "column",
                boxSizing: "border-box",
                transition: "opacity 0.15s ease",
              }}
            >
              {isGroup ? (
                /* Rendu spécifique d'un Groupe Intelligent */
                <div
                  onMouseDown={(e) => handleItemMouseDown(e, item)}
                  style={{
                    width: "100%",
                    height: "100%",
                    cursor: "move",
                    outline: isSelected ? "2px solid #2563eb" : "none",
                    borderRadius: 10,
                  }}
                >
                  <GroupObject
                    item={item}
                    childCount={
                      items.filter(
                        (i) => propertiesMap[i.id]?.parent_id === item.id,
                      ).length
                    }
                    isCollapsed={isCollapsed}
                    onToggleCollapse={() =>
                      onUpdateProperty(
                        item.id,
                        "is_collapsed",
                        isCollapsed ? "false" : "true",
                      )
                    }
                    onRename={(newTitle) =>
                      onUpdateItems([
                        { ...item, content: newTitle, updated_at: Date.now() },
                      ])
                    }
                    onUngroup={() => onUngroup(item.id)}
                  />
                </div>
              ) : (
                /* Rendu standard des objets (Texte, Image, Lien) */
                <>
                  <div
                    onMouseDown={(e) => handleItemMouseDown(e, item)}
                    style={{
                      height: 22,
                      background: isSelected ? "#eff6ff" : "#f1f5f9",
                      borderBottom: "1px solid #e2e8f0",
                      borderTopLeftRadius: 6,
                      borderTopRightRadius: 6,
                      cursor: "move",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      padding: "0 6px 0 8px",
                      fontSize: 11,
                      color: isSelected ? "#1d4ed8" : "#64748b",
                      flexShrink: 0,
                    }}
                  >
                    <span>
                      {item.object_type === "image"
                        ? "🖼️ Image"
                        : item.object_type === "link"
                          ? "🔗 Lien"
                          : item.object_type === "table"
                            ? "📊 Tableau"
                            : item.object_type === "formula"
                              ? "ƒx Formule"
                              : item.object_type === "document_replica"
                                ? "📄 Document vivant"
                                : "⠿ Texte"}
                    </span>

                    <div
                      style={{ display: "flex", alignItems: "center", gap: 4 }}
                    >
                      {item.object_type === "image" && (
                        <button
                          onMouseDown={(e) => e.stopPropagation()}
                          onClick={(e) => {
                            e.stopPropagation();
                            handleShowOcr(item);
                          }}
                          title="Extraire et copier le texte de l'image"
                          style={{
                            border: "1px solid #cbd5e1",
                            background: "white",
                            color: "#334155",
                            borderRadius: 4,
                            cursor: "pointer",
                            fontSize: 10,
                            padding: "1px 5px",
                          }}
                        >
                          🔍 OCR
                        </button>
                      )}

                      <button
                        onMouseDown={(e) => e.stopPropagation()}
                        onClick={(e) => {
                          e.stopPropagation();
                          navigator.clipboard.writeText(`objecta://${item.id}`);
                          alert(
                            `Lien interne copié : objecta://${item.id}\nCollez-le (Ctrl+V) n'importe où sur le canvas !`,
                          );
                        }}
                        title="Copier le lien interne objecta:// vers cet objet"
                        style={{
                          border: "none",
                          background: "transparent",
                          color: "#64748b",
                          cursor: "pointer",
                          fontSize: 11,
                          padding: "0 4px",
                        }}
                      >
                        🔗
                      </button>
                      <button
                        onMouseDown={(e) => e.stopPropagation()}
                        onClick={(e) => {
                          e.stopPropagation();
                          onDeleteItem(item.id);
                          setSelectedIds((prev) =>
                            prev.filter((id) => id !== item.id),
                          );
                        }}
                        title="Supprimer cet objet"
                        style={{
                          border: "none",
                          background: "transparent",
                          color: "#94a3b8",
                          cursor: "pointer",
                          fontSize: 12,
                          fontWeight: "bold",
                          padding: "0 4px",
                          lineHeight: 1,
                        }}
                      >
                        ✕
                      </button>
                    </div>
                  </div>

                  {item.object_type === "image" ? (
                    <div
                      style={{
                        width: "100%",
                        height: "calc(100% - 22px)",
                        overflow: "hidden",
                      }}
                    >
                      <ImageObject blobId={item.content} />
                    </div>
                  ) : item.object_type === "link" ? (
                    <div style={{ width: "100%", height: "calc(100% - 22px)" }}>
                      <LinkObject
                        content={item.content}
                        onJumpToInternalObject={(targetId) =>
                          focusOnObject(targetId)
                        }
                      />
                    </div>
                  ) : item.object_type === "formula" ? (
                    <div style={{ width: "100%", height: "calc(100% - 22px)" }}>
                      <FormulaObject
                        item={item}
                        items={items}
                        propertiesMap={propertiesMap}
                        onChangeFormula={(newFormula) =>
                          onUpdateItems([
                            {
                              ...item,
                              content: newFormula,
                              updated_at: Date.now(),
                            },
                          ])
                        }
                      />
                    </div>
                  ) : item.object_type === "table" ? (
                    <div style={{ width: "100%", height: "calc(100% - 22px)" }}>
                      <TableObject
                        content={item.content}
                        onChange={(newJson) =>
                          onUpdateItems([
                            {
                              ...item,
                              content: newJson,
                              updated_at: Date.now(),
                            },
                          ])
                        }
                      />
                    </div>
                  ) : item.object_type === "document_replica" ? (
                    <div style={{ width: "100%", height: "calc(100% - 22px)" }}>
                      <DocumentReplicaObject
                        content={item.content}
                        onChange={(newJson) =>
                          onUpdateItems([
                            {
                              ...item,
                              content: newJson,
                              updated_at: Date.now(),
                            },
                          ])
                        }
                      />
                    </div>
                  ) : (
                    <textarea
                      value={item.content}
                      onChange={(e) =>
                        onUpdateItems([
                          {
                            ...item,
                            content: e.target.value,
                            updated_at: Date.now(),
                          },
                        ])
                      }
                      placeholder="Écrivez ici..."
                      style={{
                        width: "100%",
                        height: "calc(100% - 22px)",
                        border: "none",
                        outline: "none",
                        resize: "none",
                        padding: 10,
                        fontSize: 14,
                        fontFamily: "inherit",
                        borderBottomLeftRadius: 6,
                        borderBottomRightRadius: 6,
                        boxSizing: "border-box",
                      }}
                    />
                  )}
                </>
              )}
              {/* Poignée de redimensionnement (masquée si c'est un groupe réduit) */}
              {!(isGroup && isCollapsed) && (
                <div
                  onMouseDown={(e) => handleResizeMouseDown(e, item)}
                  title="Redimensionner (maintenir Maj pour garder les proportions)"
                  style={{
                    position: "absolute",
                    right: -5,
                    bottom: -5,
                    width: 12,
                    height: 12,
                    background: isSelected ? "#3b82f6" : "#94a3b8",
                    border: "2px solid white",
                    borderRadius: 3,
                    cursor: "nwse-resize",
                    boxShadow: "0 1px 3px rgba(0,0,0,0.2)",
                    zIndex: 30,
                  }}
                />
              )}
            </div>
          );
        })}
      </div>

      {/* Panneau latéral Inspecteur */}
      <Inspector
        selectedItem={singleSelectedItem}
        onClose={() => setSelectedIds([])}
        onCreateTextFromOcr={(x, y, text) => onCreateItem(x, y, text)}
        onReconstructInvoice={onReconstructInvoice}
      />

      {/* Panneau latéral Historique (Time Machine) */}
      <HistoryPanel
        isOpen={isHistoryOpen}
        onClose={() => setIsHistoryOpen(false)}
        onRestoreItems={(restoredItems) => {
          setSelectedIds([]);
          onRestoreDocument(restoredItems);
        }}
      />
    </div>
  );
};

const toolbarBtnStyle: React.CSSProperties = {
  padding: "4px 10px",
  borderRadius: 5,
  border: "1px solid #cbd5e1",
  background: "#f8fafc",
  color: "#1e293b",
  cursor: "pointer",
  fontSize: 12,
  fontWeight: 500,
  whiteSpace: "nowrap",
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
};
