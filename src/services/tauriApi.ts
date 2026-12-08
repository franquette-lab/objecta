import { invoke } from "@tauri-apps/api/core";
import { ObjectaItem } from "../types/objecta";
import { open, save } from "@tauri-apps/plugin-dialog";

export async function loadObjects(): Promise<ObjectaItem[]> {
  return await invoke<ObjectaItem[]>("load_objects");
}

export async function saveObject(item: ObjectaItem): Promise<void> {
  await invoke("save_object", { item });
}

export async function saveBlob(
  id: string,
  mimeType: string,
  data: Uint8Array,
): Promise<void> {
  await invoke("save_blob", { id, mimeType, data: Array.from(data) });
}

export async function loadBlobUrl(id: string): Promise<string> {
  const [mimeType, bytes] = await invoke<[string, number[]]>("load_blob", {
    id,
  });
  const blob = new Blob([new Uint8Array(bytes)], { type: mimeType });
  return URL.createObjectURL(blob);
}

export async function pasteClipboardImage(
  x: number,
  y: number,
): Promise<ObjectaItem> {
  return await invoke<ObjectaItem>("paste_clipboard_image", {
    id: crypto.randomUUID(),
    blobId: crypto.randomUUID(),
    x,
    y,
    now: Date.now(),
  });
}

export async function deleteObject(id: string): Promise<void> {
  await invoke("delete_object", { id });
}

export async function getObjectOcr(id: string): Promise<string> {
  return await invoke<string>("get_object_ocr", { id });
}

export async function searchObjects(query: string): Promise<string[]> {
  return await invoke<string[]>("search_objects", { query });
}

export async function getObjectProperties(
  id: string,
): Promise<Record<string, string>> {
  return await invoke<Record<string, string>>("get_object_properties", { id });
}

export async function setObjectProperty(
  id: string,
  key: string,
  value: string,
): Promise<void> {
  await invoke("set_object_property", { id, key, value });
}

export async function pasteClipboardLink(
  x: number,
  y: number,
): Promise<ObjectaItem | null> {
  return await invoke<ObjectaItem | null>("paste_clipboard_link", {
    id: crypto.randomUUID(),
    x,
    y,
    now: Date.now(),
  });
}

export async function getCurrentFile(): Promise<string> {
  return await invoke<string>("get_current_file");
}

export async function createNewDocumentDialog(): Promise<{
  path: string;
  items: ObjectaItem[];
} | null> {
  const selectedPath = await save({
    title: "Créer un nouveau document Objecta",
    defaultPath: "nouveau-document.objecta",
    filters: [{ name: "Document Objecta", extensions: ["objecta"] }],
  });
  if (!selectedPath) return null;

  const items = await invoke<ObjectaItem[]>("open_document", {
    path: selectedPath,
  });
  return { path: selectedPath, items };
}

export async function openDocumentDialog(): Promise<{
  path: string;
  items: ObjectaItem[];
} | null> {
  const selectedPath = await open({
    title: "Ouvrir un document Objecta",
    multiple: false,
    filters: [{ name: "Document Objecta", extensions: ["objecta"] }],
  });
  if (!selectedPath || typeof selectedPath !== "string") return null;

  const items = await invoke<ObjectaItem[]>("open_document", {
    path: selectedPath,
  });
  return { path: selectedPath, items };
}

export async function saveDocumentAsDialog(): Promise<string | null> {
  const selectedPath = await save({
    title: "Enregistrer le document Objecta sous...",
    defaultPath: "copie-document.objecta",
    filters: [{ name: "Document Objecta", extensions: ["objecta"] }],
  });
  if (!selectedPath) return null;

  await invoke("save_document_as", { path: selectedPath });
  return selectedPath;
}

export interface DocumentRevision {
  id: string;
  label: string;
  created_at: number;
  item_count: number;
}

export async function createRevision(label: string): Promise<DocumentRevision> {
  return await invoke<DocumentRevision>("create_revision", {
    id: crypto.randomUUID(),
    label,
    now: Date.now(),
  });
}

export async function listRevisions(): Promise<DocumentRevision[]> {
  return await invoke<DocumentRevision[]>("list_revisions");
}

export async function restoreRevision(
  revisionId: string,
): Promise<ObjectaItem[]> {
  return await invoke<ObjectaItem[]>("restore_revision", { revisionId });
}

export async function exportReportDialog(
  currentFilePath: string,
): Promise<string | null> {
  const baseName =
    currentFilePath
      .split(/[\\/]/)
      .pop()
      ?.replace(/\.objecta$/i, "") || "rapport-objecta";

  const selectedPath = await save({
    title: "Exporter le rapport Objecta en Markdown",
    defaultPath: `${baseName}-rapport.md`,
    filters: [{ name: "Document Markdown (*.md)", extensions: ["md"] }],
  });
  if (!selectedPath) return null;

  return await invoke<string>("export_markdown_report", {
    targetPath: selectedPath,
  });
}

export async function loadAllProperties(): Promise<
  Record<string, Record<string, string>>
> {
  return await invoke("load_all_properties");
}

export interface ReconstructedInvoice {
  title: string;
  header_text: string;
  table_rows: string[][];
  total_amount: string;
  tva_amount: string;
  date: string;
  reference: string;
}

export interface ReconstructionDiagnostics {
  ocrBlocks: number;
  displayedBlocks: number;
  renderedObjectBlocks: number;
  extractedText: string;
  displayedText: string;
  recoveredLines: string[];
  missingLines: string[];
}

export interface CreatedDocumentReplica {
  items: ObjectaItem[];
  diagnostics: ReconstructionDiagnostics;
}

export async function reconstructInvoiceFromImage(
  id: string,
): Promise<ReconstructedInvoice> {
  return await invoke<ReconstructedInvoice>("reconstruct_invoice_from_image", {
    id,
  });
}

export async function createDocumentReplica(
  sourceImageId: string,
  x: number,
  y: number,
): Promise<CreatedDocumentReplica> {
  return await invoke<CreatedDocumentReplica>("create_document_replica", {
    sourceImageId,
    newId: crypto.randomUUID(),
    x,
    y,
    now: Date.now(),
  });
}
