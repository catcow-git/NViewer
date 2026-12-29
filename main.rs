#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use walkdir::WalkDir;
use base64::Engine;
use rayon::prelude::*;

const IMG_EXT: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "bmp"];

fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMG_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

// Identifiant : chemin + taille + date de modification.
// Si la photo change sur le disque, la miniature est regeneree automatiquement.
fn photo_id(path: &str, size: u64, mtime: u64) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    size.hash(&mut h);
    mtime.hash(&mut h);
    format!("{:016x}", h.finish())
}

// Date de prise de vue : balise EXIF DateTimeOriginal (JPEG/TIFF), sinon
// date de modification du fichier. Lue a chaque scan, rien n'est stocke.
fn exif_date_ms(path: &Path) -> Option<i64> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut head = vec![0u8; 256 * 1024];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    let tiff = find_exif_tiff(&head)?;
    exif_datetime_from_tiff(&tiff).as_deref().and_then(exif_ts_to_ms)
}

// Localise les donnees TIFF de l'entete EXIF :
// soit un fichier TIFF direct, soit le segment APP1 "Exif" d'un JPEG.
fn find_exif_tiff(data: &[u8]) -> Option<&[u8]> {
    if data.len() > 8 && (&data[0..2] == b"II" || &data[0..2] == b"MM") {
        return Some(data);
    }
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF { break; }
        let marker = data[i + 1];
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            i += 2;
            continue;
        }
        if marker == 0xDA { break; }  // debut des donnees de l'image
        if marker == 0xFF { i += 1; continue; }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if marker == 0xE1
            && i + 10 <= data.len()
            && &data[i + 4..i + 10] == b"Exif\0\0"
        {
            let start = i + 10;
            let end = (i + 2 + len).min(data.len());
            if start < end { return Some(&data[start..end]); }
        }
        i += 2 + len;
    }
    None
}

// Parcours TIFF : IFD0 -> pointeur vers l'IFD Exif -> balises de date.
fn exif_datetime_from_tiff(t: &[u8]) -> Option<String> {
    if t.len() < 8 { return None; }
    let le = match &t[0..2] { b"II" => true, b"MM" => false, _ => return None };
    let rd16 = |o: usize| -> Option<u16> {
        let b = t.get(o..o.checked_add(2)?)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let rd32 = |o: usize| -> Option<u32> {
        let b = t.get(o..o.checked_add(4)?)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    // Premiere balise ASCII date parmi `tags` dans l'IFD a `ifd_off`
    let find_ascii_date = |ifd_off: usize, tags: &[u16]| -> Option<String> {
        let n = rd16(ifd_off)? as usize;
        for k in 0..n {
            let e = ifd_off + 2 + 12 * k;
            let (tag, typ, count) = (rd16(e)?, rd16(e + 2)?, rd32(e + 4)? as usize);
            if typ == 2 && count > 0 && tags.contains(&tag) { // 2 = ASCII
                let val_off = if count <= 4 { e + 8 } else { rd32(e + 8)? as usize };
                let bytes = t.get(val_off..val_off.checked_add(count)?)?;
                let end = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
                return std::str::from_utf8(&bytes[..end]).ok().map(str::to_string);
            }
        }
        None
    };
    // 0x8769 : pointeur vers l'IFD Exif ; 0x9003 prise de vue, 0x9004 numerisation
    let ifd0 = rd32(4)? as usize;
    let n0 = rd16(ifd0)? as usize;
    let mut exif_ifd = None;
    for k in 0..n0 {
        let e = ifd0 + 2 + 12 * k;
        if rd16(e)? == 0x8769 && rd16(e + 2)? == 4 { // 4 = LONG
            exif_ifd = Some(rd32(e + 8)? as usize);
        }
    }
    if let Some(off) = exif_ifd {
        if let Some(s) = find_ascii_date(off, &[0x9003, 0x9004]) {
            return Some(s);
        }
    }
    find_ascii_date(ifd0, &[0x0132]) // balise DateTime de l'IFD 0
}

// "2024:07:14 18:32:05" -> millisecondes epoch (algorithme days-from-civil)
fn exif_ts_to_ms(s: &str) -> Option<i64> {
    let s = s.trim().replace('-', ":");
    let mut parts = s.split(|c| c == ' ' || c == 'T');
    let date = parts.next()?;
    let time = parts.next().unwrap_or("00:00:00");
    let d: Vec<i64> = date.split(':').filter_map(|x| x.parse().ok()).collect();
    let t: Vec<i64> = time.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() < 3 { return None; }
    let (y, mo, day) = (d[0], d[1], d[2]);
    if y < 1900 || !(1..=12).contains(&mo) || !(1..=31).contains(&day) { return None; }
    let (h, mi, se) = (
        *t.first().unwrap_or(&0).clamp(&0, &23),
        *t.get(1).unwrap_or(&0).clamp(&0, &59),
        *t.get(2).unwrap_or(&0).clamp(&0, &59),
    );
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12; // mars = 0
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 + se) * 1000)
}

#[derive(Serialize)]
struct PhotoEntry {
    id: String,
    root: String,
    path: String,
    folder: String,
    name: String,
    size: u64,
    date: i64, // millisecondes (date de modification du fichier)
}
// Details EXIF complets, lus a la demande (quand une photo est ouverte).
#[derive(Serialize, Default)]
struct PhotoInfo {
    make: Option<String>,       // fabricant de l'appareil
    model: Option<String>,      // modele de l'appareil
    lens: Option<String>,       // modele de l'objectif
    iso: Option<u32>,           // sensibilite ISO
    focal_mm: Option<f64>,      // focale en mm
    fnumber: Option<f64>,       // ouverture (f/x)
    exposure: Option<String>,   // temps d'exposition, ex. "1/250" ou "0.5"
    subject_m: Option<f64>,     // distance de mise au point en metres
    datetime: Option<String>,   // date EXIF brute (formatee cote interface)
}

// Taille en octets d'un type de valeur TIFF.
fn type_size(ty: u16) -> usize {
    match ty {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

// "1/250" si le rapport est entier ou son inverse, sinon valeur decimale.
fn exposure_str(n: u32, d: u32) -> Option<String> {
    if n == 0 || d == 0 { return None; }
    if n == 1 { return Some(format!("1/{d}")); }
    if d % n == 0 { return Some(format!("1/{}", d / n)); }
    Some(format!("{:.1}", n as f64 / d as f64))
}

// Parcours TIFF complet : IFD0 (appareil) -> IFD Exif (prise de vue).
fn exif_details(t: &[u8]) -> PhotoInfo {
    let mut info = PhotoInfo::default();
    if t.len() < 8 { return info; }
    let le = matches!(&t[0..2], b"II");
    let rd16 = |o: usize| -> Option<u16> {
        let b = t.get(o..o.checked_add(2)?)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let rd32 = |o: usize| -> Option<u32> {
        let b = t.get(o..o.checked_add(4)?)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    // Liste des balises d'un IFD : (tag, type, nombre, offset de la valeur)
    let entries = |off: usize| -> Vec<(u16, u16, u32, usize)> {
        let mut v = Vec::new();
        let n = match rd16(off) { Some(x) => x as usize, None => return v };
        for k in 0..n {
            let e = off + 2 + 12 * k;
            let (tag, ty, count) = match (rd16(e), rd16(e + 2), rd32(e + 4)) {
                (Some(a), Some(b), Some(c)) => (a, b, c),
                _ => continue,
            };
            let sz = type_size(ty).saturating_mul(count as usize);
            let vo = if sz <= 4 { e + 8 } else { match rd32(e + 8) { Some(x) => x as usize, None => continue } };
            if vo <= t.len() { v.push((tag, ty, count, vo)); }
        }
        v
    };
    let ascii = |v: (u16, u16, u32, usize)| -> Option<String> {
        let (tag, ty, count, vo) = v;
        if ty != 2 || count == 0 { return None; }
        let b = t.get(vo..vo.checked_add(count as usize)?)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        let s = std::str::from_utf8(&b[..end]).ok()?.trim().to_string();
        if s.is_empty() { None } else { let _ = tag; Some(s) }
    };
    let rational = |v: (u16, u16, u32, usize)| -> Option<(u32, u32)> {
        let (tag, ty, _, vo) = v;
        if ty != 5 { let _ = tag; return None; }
        let a = rd32(vo)?;
        let b = rd32(vo.checked_add(4)?)?;
        Some((a, b))
    };
    // IFD 0 : fabricant, modele, pointeur vers l'IFD Exif
    let ifd0 = match rd32(4) { Some(x) => x as usize, None => return info };
    let mut exif_ifd = None;
    for e in entries(ifd0) {
        match e.0 {
            0x010F => info.make = ascii(e),
            0x0110 => info.model = ascii(e),
            0x8769 => exif_ifd = rd32(e.3).map(|x| x as usize),
            _ => {}
        }
    }
    // IFD Exif : objectif, ISO, focale, ouverture, exposition, distance
    if let Some(off) = exif_ifd {
        for e in entries(off) {
            match e.0 {
                0xA434 => info.lens = ascii(e),
                0x8827 if e.1 == 3 => info.iso = rd16(e.3).map(|x| x as u32), // SHORT
                0x920A => info.focal_mm = rational(e).and_then(|(n, d)| (d != 0).then(|| n as f64 / d as f64)),
                0x829D => info.fnumber = rational(e).and_then(|(n, d)| (d != 0).then(|| n as f64 / d as f64)),
                0x829A => info.exposure = rational(e).and_then(|(n, d)| exposure_str(n, d)),
                0x9206 => info.subject_m = rational(e).and_then(|(n, d)| (d != 0).then(|| n as f64 / d as f64)),
                _ => {}
            }
        }
    }
    info
}

// Details EXIF d'une photo, a la demande (bandeau de details).
#[tauri::command]
fn read_photo_info(path: String) -> Option<PhotoInfo> {
    use std::io::Read;
    let mut f = fs::File::open(&path).ok()?;
    let mut head = vec![0u8; 256 * 1024];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    let tiff = find_exif_tiff(&head)?;
    let mut info = exif_details(&tiff);
    info.datetime = exif_datetime_from_tiff(&tiff);
    Some(info)
}

#[derive(Deserialize)]
struct ThumbReq {
    id: String,
    path: String,
}

#[tauri::command]
fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.to_string_lossy().into_owned())
}

// Analyse recursive d'un dossier racine : AUCUNE copie de photo,
// on retourne uniquement des pointeurs (chemins) et des metadonnees.
// Asynchrone : le scan tourne hors du thread d'interface.
#[tauri::command]
async fn scan_root(root: String) -> Vec<PhotoEntry> {
    match tauri::async_runtime::spawn_blocking(move || scan_root_sync(root)).await {
        Ok(v) => v,
        Err(_) => Vec::new(),
    }
}

fn scan_root_sync(root: String) -> Vec<PhotoEntry> {
    let root_path = PathBuf::from(&root);
    let root_name = root_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.clone());
    let mut out = Vec::new();
    for entry in WalkDir::new(&root_path).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if !is_image(p) {
            continue;
        }
        let md = match fs::metadata(p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let size = md.len();
        let has_exif = matches!(
            p.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
            Some("jpg") | Some("jpeg") | Some("tif") | Some("tiff")
        );
        let date = if has_exif {
            exif_date_ms(p).unwrap_or(mtime as i64)
        } else {
            mtime as i64
        };
        let rel = p.strip_prefix(&root_path).unwrap_or(p);
        let folder = match rel.parent() {
            Some(d) if !d.as_os_str().is_empty() => {
                // Normaliser les separateurs Windows en "/" pour l'arborescence
                format!("{}/{}", root_name, d.to_string_lossy().replace('\\', "/"))
            }
            _ => root_name.clone(),
        };
        out.push(PhotoEntry {
            id: photo_id(&p.to_string_lossy(), size, mtime),
            root: root.clone(),
            path: p.to_string_lossy().into_owned(),
            folder,
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size,
            date,
        });
    }
    out
}

fn data_dir(app: &AppHandle) -> PathBuf {
    app.path().app_data_dir().expect("data dir indisponible")
}

// Miniatures : generees une seule fois, mises en cache sur le disque.
// Les photos originales ne sont jamais copiees ni modifiees.
// Asynchrone + parallele (rayon) : le decodage utilise tous les coeurs
// du processeur et l'interface reste reactive pendant la generation.
#[tauri::command]
async fn ensure_thumbs(
    app: AppHandle,
    entries: Vec<ThumbReq>,
) -> Result<HashMap<String, String>, String> {
    let dir = data_dir(&app).join("thumbs");
    tauri::async_runtime::spawn_blocking(move || ensure_thumbs_sync(dir, entries))
        .await
        .map_err(|e| e.to_string())
}

fn ensure_thumbs_sync(dir: PathBuf, entries: Vec<ThumbReq>) -> HashMap<String, String> {
    let _ = fs::create_dir_all(&dir);
    entries
        .par_iter()
        .filter_map(|e| {
            let cache = dir.join(format!("{}.jpg", e.id));
            let jpg = match fs::read(&cache) {
                Ok(b) => b, // miniature deja en cache
                Err(_) => {
                    let img = image::open(&e.path).ok()?; // format non decodable : pas de miniature
                    let thumb = img.thumbnail(320, 320);
                    let mut buf = Vec::new();
                    thumb
                        .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Jpeg)
                        .ok()?;
                    let _ = fs::write(&cache, &buf);
                    buf
                }
            };
            Some((
                e.id.clone(),
                base64::engine::general_purpose::STANDARD.encode(jpg),
            ))
        })
        .collect()
}

// Lecture d'une photo a la demande, directement depuis son emplacement d'origine.
#[tauri::command]
fn load_image(path: String) -> Result<tauri::ipc::Response, String> {
    let bytes = fs::read(&path).map_err(|e| format!("Lecture impossible : {e}"))?;
    Ok(tauri::ipc::Response::new(bytes))
}

// Reveler le fichier dans l'explorateur (Windows), Finder (macOS) ou gestionnaire (Linux).
#[tauri::command]
fn show_in_folder(path: String) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{path}"))
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").args(["-R", &path]).spawn();
    #[cfg(target_os = "linux")]
    {
        let parent = Path::new(&path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
    }
}

// Le catalogue : un fichier JSON liste les dossiers suivis (pointeurs).
#[tauri::command]
fn get_catalog(app: AppHandle) -> String {
    fs::read_to_string(data_dir(&app).join("catalog.json"))
        .unwrap_or_else(|_| "{\"roots\":[]}".into())
}

#[tauri::command]
fn save_catalog(app: AppHandle, json: String) -> Result<(), String> {
    let dir = data_dir(&app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("catalog.json"), json).map_err(|e| e.to_string())
}

// Cache des resultats de scan, par dossier racine; Le bouton Actualiser relance un scan cible.
#[tauri::command]
fn get_entries_cache(app: AppHandle) -> String {
    fs::read_to_string(data_dir(&app).join("cache.json"))
        .unwrap_or_else(|_| "{\"roots\":{}}".into())
}

#[tauri::command]
fn save_entries_cache(app: AppHandle, json: String) -> Result<(), String> {
    let dir = data_dir(&app);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("cache.json"), json).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            pick_folder,
            scan_root,
            ensure_thumbs,
            load_image,
            show_in_folder,
            get_catalog,
            save_catalog,
			read_photo_info,
            get_entries_cache,
            save_entries_cache
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de l'application");
}