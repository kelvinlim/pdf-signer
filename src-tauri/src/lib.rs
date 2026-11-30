mod stamp;

use std::{fs, io::Write, path::Path};

use serde::{Deserialize, Serialize};
use tauri::{ipc::{InvokeBody, Request, Response}, AppHandle, Manager};

/// Read a file from disk and return its raw bytes to the webview.
#[tauri::command]
fn read_file(path: String) -> Result<Response, String> {
    fs::read(&path)
        .map(Response::new)
        .map_err(|e| format!("Could not read {path}: {e}"))
}

/// Write `bytes` to `dest` via a temp file in the same directory and an atomic
/// rename, so a failure part-way never corrupts an existing file.
fn write_atomically(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = dest.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = dest.file_name().ok_or("Invalid destination path.")?.to_string_lossy();
    let tmp = dir.join(format!(".{name}.pdf-signer.tmp"));

    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        // Overwriting keeps the original file's permissions.
        if let Ok(meta) = fs::metadata(dest) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, dest)
    })();
    result.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not save {}: {e}", dest.display())
    })
}

/// Stamp signatures into `source_path` and write the result to `dest_path`
/// (which may equal `source_path` to overwrite).
#[tauri::command]
fn save_stamped_pdf(
    source_path: String,
    dest_path: String,
    stamps: Vec<stamp::Stamp>,
) -> Result<(), String> {
    let pdf = fs::read(&source_path).map_err(|e| format!("Could not read {source_path}: {e}"))?;
    let stamped = stamp::stamp_pdf(&pdf, &stamps)?;
    write_atomically(Path::new(&dest_path), &stamped)
}

/// Where the last-used signature image is kept between launches.
fn signature_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    Ok(dir.join("signature.img"))
}

/// Where persisted session state (working folder and signature placements) lives.
fn state_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    Ok(dir.join("state.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SavedRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct SavedPlacement {
    page: u32,
    rect: SavedRect,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct AppState {
    #[serde(default)]
    last_working_dir: Option<String>,
    #[serde(default)]
    placements: Vec<SavedPlacement>,
}

fn sanitize_state(mut state: AppState) -> AppState {
    state.last_working_dir = state
        .last_working_dir
        .filter(|dir| !dir.is_empty() && Path::new(dir).is_dir());
    state.placements.retain(|p| {
        p.page >= 1
            && p.rect.x.is_finite()
            && p.rect.y.is_finite()
            && p.rect.width.is_finite()
            && p.rect.height.is_finite()
            && p.rect.width > 0.0
            && p.rect.height > 0.0
    });
    state
}

fn read_app_state(path: &Path) -> Result<AppState, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<AppState>(&bytes)
            .map(sanitize_state)
            .map_err(|e| format!("Could not parse saved state: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppState::default()),
        Err(e) => Err(format!("Could not read saved state: {e}")),
    }
}

fn write_app_state(path: &Path, state: &AppState) -> Result<(), String> {
    let bytes =
        serde_json::to_vec_pretty(state).map_err(|e| format!("Could not serialize state: {e}"))?;
    write_atomically(path, &bytes)
}

#[tauri::command]
fn load_app_state(app: AppHandle) -> Result<AppState, String> {
    read_app_state(&state_path(&app)?)
}

#[tauri::command]
fn save_app_state(app: AppHandle, state: AppState) -> Result<(), String> {
    write_app_state(&state_path(&app)?, &state)
}

/// The remembered signature's bytes, or an empty body if none is stored.
#[tauri::command]
fn load_saved_signature(app: AppHandle) -> Result<Response, String> {
    match fs::read(signature_path(&app)?) {
        Ok(bytes) => Ok(Response::new(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Response::new(Vec::new())),
        Err(e) => Err(format!("Could not read the saved signature: {e}")),
    }
}

/// Remember the signature image sent as the raw request body.
#[tauri::command]
fn store_signature(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected raw signature bytes.".into());
    };
    write_atomically(&signature_path(&app)?, bytes)
}

#[tauri::command]
fn forget_signature(app: AppHandle) -> Result<(), String> {
    match fs::remove_file(signature_path(&app)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Could not remove the saved signature: {e}"))
        }
        _ => Ok(()),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            read_file,
            save_stamped_pdf,
            load_saved_signature,
            store_signature,
            forget_signature,
            load_app_state,
            save_app_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("pdf-signer-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_replaces_file_and_leaves_no_temp() {
        let dir = temp_dir("replace");
        let dest = dir.join("doc.pdf");
        fs::write(&dest, b"old").unwrap();
        write_atomically(&dest, b"new").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"new");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "temp file must be gone");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failed_write_keeps_the_original() {
        let dir = temp_dir("fail");
        let dest = dir.join("doc.pdf");
        fs::write(&dest, b"original").unwrap();
        // A directory squatting on the temp name makes File::create fail.
        fs::create_dir(dir.join(".doc.pdf.pdf-signer.tmp")).unwrap();
        assert!(write_atomically(&dest, b"new").is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"original");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_state_defaults_when_missing() {
        let dir = temp_dir("state-missing");
        let path = dir.join("state.json");
        assert_eq!(read_app_state(&path).unwrap(), AppState::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_state_round_trips_working_dir_and_placements() {
        let dir = temp_dir("state-roundtrip");
        let work_dir = dir.join("docs");
        fs::create_dir_all(&work_dir).unwrap();
        let path = dir.join("state.json");
        let state = AppState {
            last_working_dir: Some(work_dir.to_string_lossy().into_owned()),
            placements: vec![
                SavedPlacement {
                    page: 1,
                    rect: SavedRect { x: 120.5, y: 640.0, width: 150.0, height: 48.0 },
                },
                SavedPlacement {
                    page: 3,
                    rect: SavedRect { x: 40.0, y: 500.0, width: 110.0, height: 36.0 },
                },
            ],
        };
        write_app_state(&path, &state).unwrap();
        assert_eq!(read_app_state(&path).unwrap(), state);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_state_drops_missing_working_dir_and_invalid_placements() {
        let dir = temp_dir("state-sanitize");
        let path = dir.join("state.json");
        let missing = dir.join("does-not-exist");
        let state = AppState {
            last_working_dir: Some(missing.to_string_lossy().into_owned()),
            placements: vec![
                SavedPlacement {
                    page: 0,
                    rect: SavedRect { x: 10.0, y: 10.0, width: 50.0, height: 20.0 },
                },
                SavedPlacement {
                    page: 1,
                    rect: SavedRect { x: 10.0, y: 10.0, width: 0.0, height: 20.0 },
                },
                SavedPlacement {
                    page: 2,
                    rect: SavedRect { x: 25.0, y: 30.0, width: 100.0, height: 40.0 },
                },
            ],
        };
        write_app_state(&path, &state).unwrap();
        assert_eq!(
            read_app_state(&path).unwrap(),
            AppState {
                last_working_dir: None,
                placements: vec![SavedPlacement {
                    page: 2,
                    rect: SavedRect { x: 25.0, y: 30.0, width: 100.0, height: 40.0 },
                }],
            }
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn app_state_rejects_corrupt_json() {
        let dir = temp_dir("state-corrupt");
        let path = dir.join("state.json");
        fs::write(&path, b"{not valid json").unwrap();
        assert!(read_app_state(&path).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
