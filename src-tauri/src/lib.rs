pub mod commands;
pub mod engine;
pub mod models;
pub mod storage;

use commands::object::{
    create_revision, delete_object, export_markdown_report, get_current_file, get_object_ocr,
    get_object_properties, list_revisions, load_all_properties, load_blob, load_objects,
    open_document, paste_clipboard_image, paste_clipboard_link, reconstruct_invoice_from_image,
    restore_revision, save_blob, save_document_as, save_object, search_objects,
    set_object_property, create_document_replica, AppState,
};

use std::sync::Mutex;
use storage::database::ObjectaDatabase;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {



      tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let desktop_dir = app
                .path()
                .desktop_dir()
                .expect("Impossible de trouver le dossier Bureau");
            let doc_path = desktop_dir.join("mon-document.objecta");

            let db = ObjectaDatabase::open(&doc_path)
                .expect("Impossible d'ouvrir ou de créer le fichier .objecta");

            app.manage(AppState {
                db: Mutex::new(db),
                current_path: Mutex::new(doc_path),
            });
            Ok(())
        })

        .invoke_handler(tauri::generate_handler![
            save_object,
            load_objects,
            save_blob,
            load_blob,
            paste_clipboard_image,
            delete_object,
            get_object_ocr,
            search_objects,
            get_object_properties,
            set_object_property,
            paste_clipboard_link,
            get_current_file,
            open_document,
            save_document_as,
            create_revision,
            list_revisions,
            restore_revision,
            export_markdown_report,
            load_all_properties,
            reconstruct_invoice_from_image,
            create_document_replica 
        ])

        .run(tauri::generate_context!())
        .expect("error while running tauri application");



}
