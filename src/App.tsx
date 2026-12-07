import { useEffect, useState } from "react";
import { InfiniteCanvas } from "./canvas/InfiniteCanvas";

import {
  createNewDocumentDialog,
  deleteObject,
  exportReportDialog,
  getCurrentFile,
  loadAllProperties,
  loadObjects,
  openDocumentDialog,
  pasteClipboardImage,
  pasteClipboardLink,
  reconstructInvoiceFromImage,
  saveDocumentAsDialog,
  saveObject,
  setObjectProperty,
} from "./services/tauriApi";

import { ObjectaItem } from "./types/objecta";
import "./App.css";

function App() {
  const [items, setItems] = useState<ObjectaItem[]>([]);
  const [propertiesMap, setPropertiesMap] = useState<
    Record<string, Record<string, string>>
  >({});
  const [currentFilePath, setCurrentFilePath] = useState<string>("");

  const refreshAllData = async () => {
    try {
      const [loadedItems, loadedProps] = await Promise.all([
        loadObjects(),
        loadAllProperties(),
      ]);
      setItems(loadedItems);
      setPropertiesMap(loadedProps);
    } catch (err) {
      console.error("Erreur de chargement :", err);
    }
  };

  useEffect(() => {
    getCurrentFile()
      .then((path) => setCurrentFilePath(path))
      .catch((err) => console.error(err));

    refreshAllData();
  }, []);

  // Collage intelligent (Lien web / lien interne objecta:// / Image)
  useEffect(() => {
    const handleKeyDown = async (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
        const activeTag = document.activeElement?.tagName.toLowerCase();
        if (activeTag === "textarea" || activeTag === "input") return;

        try {
          const linkItem = await pasteClipboardLink(140, 140);
          if (linkItem) {
            setItems((prev) => [...prev, linkItem]);
            return;
          }

          const newImageItem = await pasteClipboardImage(120, 120);
          setItems((prev) => [...prev, newImageItem]);
          // Recharge les propriétés extraites par l'OCR (prix, date, email, référence...)
          const updatedProps = await loadAllProperties();
          setPropertiesMap(updatedProps);
        } catch (err) {
          alert("Erreur lors du collage : " + String(err));
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  const handleCreateItem = (x: number, y: number, initialContent = "") => {
    const now = Date.now();
    const newItem: ObjectaItem = {
      id: crypto.randomUUID(),
      object_type: "text",
      x,
      y,
      width: 280,
      height: 160,
      content: initialContent,
      created_at: now,
      updated_at: now,
    };

    setItems((prev) => [...prev, newItem]);
    saveObject(newItem).catch((err) =>
      console.error("Erreur sauvegarde :", err),
    );
  };

  // Met à jour un ou plusieurs objets simultanément (utile lors du déplacement d'un groupe)
  const handleUpdateItems = (updatedList: ObjectaItem[]) => {
    const map = new Map(updatedList.map((u) => [u.id, u]));
    setItems((prev) => prev.map((item) => map.get(item.id) || item));
    updatedList.forEach((item) => {
      saveObject(item).catch((err) =>
        console.error("Erreur mise à jour :", err),
      );
    });
  };

  const handleUpdateProperty = async (
    id: string,
    key: string,
    value: string,
  ) => {
    setPropertiesMap((prev) => ({
      ...prev,
      [id]: { ...(prev[id] || {}), [key]: value },
    }));
    try {
      await setObjectProperty(id, key, value);
    } catch (err) {
      console.error(`Erreur propriété ${key} :`, err);
    }
  };

  // Crée un groupe englobant les objets sélectionnés (Ctrl + G)
  const handleCreateGroup = async (selectedIds: string[]) => {
    const targets = items.filter((i) => selectedIds.includes(i.id));
    if (targets.length === 0) return;

    // Vérifie si tous les objets sélectionnés partagent le même groupe parent actuel
    const parentIds = new Set(
      targets.map((t) => propertiesMap[t.id]?.parent_id || ""),
    );
    const commonParentId = parentIds.size === 1 ? [...parentIds][0] : "";

    const padding = 24;
    const headerHeight = 36;
    const minX = Math.min(...targets.map((t) => t.x)) - padding;
    const minY = Math.min(...targets.map((t) => t.y)) - padding - headerHeight;
    const maxX = Math.max(...targets.map((t) => t.x + t.width)) + padding;
    const maxY = Math.max(...targets.map((t) => t.y + t.height)) + padding;

    const now = Date.now();
    const groupItem: ObjectaItem = {
      id: crypto.randomUUID(),
      object_type: "group",
      x: minX,
      y: minY,
      width: Math.max(240, maxX - minX),
      height: Math.max(120, maxY - minY),
      content: "Nouveau Groupe",
      created_at: now,
      updated_at: now,
    };

    setItems((prev) => [...prev, groupItem]);
    await saveObject(groupItem);

    // Si on groupe des éléments déjà à l'intérieur d'un groupe parent, le nouveau groupe hérite ce parent
    if (commonParentId) {
      await handleUpdateProperty(groupItem.id, "parent_id", commonParentId);
    }

    for (const target of targets) {
      await handleUpdateProperty(target.id, "parent_id", groupItem.id);
    }

    return groupItem.id;
  };

  // Dissocie un groupe (libère ses enfants dans le parent supérieur et supprime le cadre)
  const handleUngroup = async (groupId: string) => {
    const grandParentId = propertiesMap[groupId]?.parent_id || "";
    const children = items.filter(
      (i) => propertiesMap[i.id]?.parent_id === groupId,
    );

    for (const child of children) {
      await handleUpdateProperty(child.id, "parent_id", grandParentId);
    }

    await handleDeleteItem(groupId, false);
  };

  // Récupère récursivement tous les descendants d'un groupe
  const getDescendantIds = (rootId: string): string[] => {
    const directChildren = items
      .filter((i) => propertiesMap[i.id]?.parent_id === rootId)
      .map((i) => i.id);
    return directChildren.reduce<string[]>(
      (acc, childId) => [...acc, childId, ...getDescendantIds(childId)],
      [],
    );
  };

  const handleDeleteItem = async (id: string, cascade = true) => {
    const idsToDelete = cascade ? [id, ...getDescendantIds(id)] : [id];

    setItems((prev) => prev.filter((item) => !idsToDelete.includes(item.id)));
    setPropertiesMap((prev) => {
      const next = { ...prev };
      idsToDelete.forEach((delId) => delete next[delId]);
      return next;
    });

    for (const delId of idsToDelete) {
      try {
        await deleteObject(delId);
      } catch (err) {
        console.error("Erreur suppression SQLite :", err);
      }
    }
  };

  const handleNewDocument = async () => {
    try {
      const res = await createNewDocumentDialog();
      if (res) {
        setCurrentFilePath(res.path);
        setItems(res.items);
        setPropertiesMap({});
      }
    } catch (err) {
      alert("Erreur création document : " + String(err));
    }
  };

  const handleOpenDocument = async () => {
    try {
      const res = await openDocumentDialog();
      if (res) {
        setItems([]);
        setCurrentFilePath(res.path);
        const loadedProps = await loadAllProperties();
        setPropertiesMap(loadedProps);
        setTimeout(() => setItems(res.items), 10);
      }
    } catch (err) {
      alert("Erreur ouverture document : " + String(err));
    }
  };

  const handleSaveDocumentAs = async () => {
    try {
      const newPath = await saveDocumentAsDialog();
      if (newPath) {
        setCurrentFilePath(newPath);
        alert("Document enregistré sous :\n" + newPath);
      }
    } catch (err) {
      alert("Erreur sauvegarde sous : " + String(err));
    }
  };

  const handleExportReport = async () => {
    try {
      const exportedPath = await exportReportDialog(currentFilePath);
      if (exportedPath) {
        alert("Rapport généré avec succès :\n" + exportedPath);
      }
    } catch (err) {
      alert("Erreur lors de l'exportation : " + String(err));
    }
  };

  const handleCreateFormula = (formula = '=COUNT(tags:"Urgent")') => {
    const now = Date.now();
    const newItem: ObjectaItem = {
      id: crypto.randomUUID(),
      object_type: "formula",
      x: 180,
      y: 180,
      width: 240,
      height: 120,
      content: formula,
      created_at: now,
      updated_at: now,
    };

    setItems((prev) => [...prev, newItem]);
    saveObject(newItem).catch((err) =>
      console.error("Erreur sauvegarde :", err),
    );
  };

  const handleReconstructInvoice = async (sourceImage: ObjectaItem) => {
    try {
      const data = await reconstructInvoiceFromImage(sourceImage.id);
      const baseX = sourceImage.x + sourceImage.width + 60;
      const baseY = sourceImage.y;
      const now = Date.now();

      // 1. Bloc Texte En-tête & Coordonnées
      const headerItem: ObjectaItem = {
        id: crypto.randomUUID(),
        object_type: "text",
        x: baseX,
        y: baseY,
        width: 440,
        height: 170,
        content: data.header_text,
        created_at: now,
        updated_at: now,
      };

      // 2. Bloc Texte Tableau des Prestations
      const tableItem: ObjectaItem = {
        id: crypto.randomUUID(),
        object_type: "text",
        x: baseX,
        y: baseY + 185,
        width: 440,
        height: 220,
        content: data.table_text,
        created_at: now,
        updated_at: now,
      };

      // 3. Objet Formule KPI (Total TTC)
      const totalFormulaItem: ObjectaItem = {
        id: crypto.randomUUID(),
        object_type: "formula",
        x: baseX,
        y: baseY + 420,
        width: 240,
        height: 110,
        content: `=SUM(prix)`,
        created_at: now,
        updated_at: now,
      };

      // 4. Conteneur Groupe Intelligent
      const groupItem: ObjectaItem = {
        id: crypto.randomUUID(),
        object_type: "group",
        x: baseX - 20,
        y: baseY - 52,
        width: 480,
        height: 605,
        content: data.title,
        created_at: now,
        updated_at: now,
      };

      const newItems = [headerItem, tableItem, totalFormulaItem, groupItem];
      setItems((prev) => [...prev, ...newItems]);
      for (const it of newItems) {
        await saveObject(it);
      }

      // Lie les 3 objets au groupe parent et attache les métadonnées extraites
      await handleUpdateProperty(headerItem.id, "parent_id", groupItem.id);
      await handleUpdateProperty(tableItem.id, "parent_id", groupItem.id);
      await handleUpdateProperty(
        totalFormulaItem.id,
        "parent_id",
        groupItem.id,
      );

      if (data.date)
        await handleUpdateProperty(groupItem.id, "date", data.date);
      if (data.reference)
        await handleUpdateProperty(groupItem.id, "reference", data.reference);
      if (data.total_amount)
        await handleUpdateProperty(groupItem.id, "prix", data.total_amount);
    } catch (err) {
      alert("Erreur reconstitution facture : " + String(err));
    }
  };

  return (
    <InfiniteCanvas
      items={items}
      propertiesMap={propertiesMap}
      currentFilePath={currentFilePath}
      onCreateItem={handleCreateItem}
      onUpdateItems={handleUpdateItems}
      onUpdateProperty={handleUpdateProperty}
      onCreateGroup={handleCreateGroup}
      onUngroup={handleUngroup}
      onDeleteItem={handleDeleteItem}
      onNewDocument={handleNewDocument}
      onOpenDocument={handleOpenDocument}
      onSaveDocumentAs={handleSaveDocumentAs}
      onRestoreDocument={async (restoredItems) => {
        setItems(restoredItems);
        const loadedProps = await loadAllProperties();
        setPropertiesMap(loadedProps);
      }}
      onExportReport={handleExportReport}
      onCreateFormula={handleCreateFormula}
      onReconstructInvoice={handleReconstructInvoice}
    />
  );
}

export default App;
