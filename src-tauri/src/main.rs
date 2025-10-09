#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::{command, AppHandle, Manager};
use imagesize::size;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::io::BufReader;
use exif::{In, Tag, Value};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::thread::sleep;

#[derive(Serialize, Deserialize)]
struct Format {
    name: String,
    width: u32,
    height: u32,
    #[serde(default)]
    dpi: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct FormatsConfig {
    tolerance_px: u32,
    #[serde(default)]
    tolerance_dpi: u32,
    formats: Vec<Format>,
}

#[derive(Serialize)]
struct ImageResult {
    file: String,
    width: u32,
    height: u32,
    dpi: Option<u32>,
    format: String,
    width_cm: Option<f32>,   // Добавлено
    height_cm: Option<f32>,  // Добавлено
}

#[derive(Serialize)]
struct VideoResult {
    file: String,
    width: u32,
    height: u32,
    duration_sec: Option<u32>,
    fps: Option<u32>,
    format: String,
}

fn get_image_dpi(path: &str) -> Option<u32> {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| Some(e.to_string_lossy().to_string().to_lowercase()))?;

    match ext.as_str() {
        // PNG: читаем чанк pHYs (pixels per unit)
        "png" => read_png_dpi(path),
        // JPEG/TIFF/WebP (если JPEG содержит EXIF) – пробуем EXIF
        _ => read_exif_dpi(path),
    }
}

fn read_exif_dpi(path: &str) -> Option<u32> {
    let file = std::fs::File::open(path).ok()?;
    let mut bufreader = BufReader::new(file);
    let exifreader = exif::Reader::new().read_from_container(&mut bufreader).ok()?;

    let xres = exifreader.get_field(Tag::XResolution, In::PRIMARY).and_then(|f| match f.value {
        Value::Rational(ref v) if !v.is_empty() => Some(v[0].to_f64() as f32),
        _ => None,
    });
    let yres = exifreader.get_field(Tag::YResolution, In::PRIMARY).and_then(|f| match f.value {
        Value::Rational(ref v) if !v.is_empty() => Some(v[0].to_f64() as f32),
        _ => None,
    });

    let mut dpi = match (xres, yres) {
        (Some(x), Some(y)) => Some(((x + y) / 2.0)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        _ => None,
    }?;

    // Проверяем единицы измерения: 2 = inch, 3 = cm
    if let Some(unit_field) = exifreader.get_field(Tag::ResolutionUnit, In::PRIMARY) {
        if let Value::Short(ref v) = unit_field.value {
            if let Some(code) = v.get(0) {
                if *code == 3 { // centimeters
                    dpi *= 2.54; // перевод из dpcm в dpi
                }
            }
        }
    }

    Some(dpi.round() as u32)
}

fn read_png_dpi(path: &str) -> Option<u32> {
    let file = std::fs::File::open(path).ok()?;
    let decoder = png::Decoder::new(file);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();

    if let Some(dims) = &info.pixel_dims {
        // Если unit = Meter, xppu = пикселей на метр → dpi = xppu / 39.3701
        if dims.unit == png::Unit::Meter {
            let dpi = (dims.xppu as f32) / 39.3701;
            return Some(dpi.round() as u32);
        }
    }
    None
}

// Функция для расчета размеров в сантиметрах
fn calculate_cm_size(pixels: u32, dpi: u32) -> f32 {
    // 1 дюйм = 2.54 см
    // размер в дюймах = пиксели / DPI
    // размер в см = (пиксели / DPI) * 2.54
    (pixels as f32 / dpi as f32) * 2.54
}

// Базовый DPI по умолчанию, если не удалось получить из файла и нет подходящего формата
const DEFAULT_DPI: u32 = 100;

fn get_formats_path(app: &AppHandle) -> Result<PathBuf, String> {
    // В dev режиме файл находится в src-tauri/assets/
    // В production - в bundle resources
    if cfg!(debug_assertions) {
        // Dev режим
        let exe_dir = std::env::current_exe()
            .map_err(|e| format!("Failed to get exe path: {}", e))?
            .parent()
            .ok_or("Failed to get parent directory")?
            .to_path_buf();
        
        // Поднимаемся на уровень выше (из target/debug)
        let project_root = exe_dir
            .parent()
            .and_then(|p| p.parent())
            .ok_or("Failed to find project root")?;
        
        Ok(project_root.join("assets").join("formats.json"))
    } else {
        // Production режим
        app.path()
            .resolve("assets/formats.json", tauri::path::BaseDirectory::Resource)
            .map_err(|e| format!("Failed to resolve resource path: {}", e))
    }
}

fn get_video_formats_path(app: &AppHandle) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        let exe_dir = std::env::current_exe()
            .map_err(|e| format!("Failed to get exe path: {}", e))?
            .parent()
            .ok_or("Failed to get parent directory")?
            .to_path_buf();
        let project_root = exe_dir
            .parent()
            .and_then(|p| p.parent())
            .ok_or("Failed to find project root")?;
        Ok(project_root.join("assets").join("video_formats.json"))
    } else {
        app.path()
            .resolve("assets/video_formats.json", tauri::path::BaseDirectory::Resource)
            .map_err(|e| format!("Failed to resolve resource path: {}", e))
    }
}

#[command]
fn get_image_formats(app: AppHandle, paths: Vec<String>) -> Result<Vec<ImageResult>, String> {
    println!("Received paths: {:?}", paths);
    
    let formats_path = get_formats_path(&app)?;
    println!("Reading formats from: {:?}", formats_path);
    
    let formats_json = fs::read_to_string(&formats_path)
        .map_err(|e| format!("Failed to read formats.json from {:?}: {}", formats_path, e))?;
    
    let config: FormatsConfig = serde_json::from_str(&formats_json)
        .map_err(|e| format!("Failed to parse JSON: {}", e))?;

    let mut results = Vec::new();
    for path in paths {
        let size_result = size(&path);
        match size_result {
            Ok(size) => {
                let width = size.width as u32;
                let height = size.height as u32;
                let image_dpi = get_image_dpi(&path);

                let mut matched_format = "Неизвестный формат".to_string();
                
                let mut matched_format_dpi: Option<u32> = None;
                let mut best_px_format_dpi: Option<u32> = None; // DPI формата, совпавшего по пикселям
                for format in &config.formats {
                    let width_match = (width >= format.width.saturating_sub(config.tolerance_px)) &&
                                     (width <= format.width + config.tolerance_px);
                    let height_match = (height >= format.height.saturating_sub(config.tolerance_px)) &&
                                       (height <= format.height + config.tolerance_px);
                    // Проверяем DPI если он указан в формате
                    let dpi_match = if let (Some(format_dpi), Some(img_dpi)) = (format.dpi, image_dpi) {
                        let tolerance = if config.tolerance_dpi > 0 { config.tolerance_dpi } else { 5 };
                        (img_dpi >= format_dpi.saturating_sub(tolerance)) &&
                        (img_dpi <= format_dpi + tolerance)
                    } else {
                        true // Если DPI нет в формате или не удалось прочитать - пропускаем проверку
                    };
                    
                    if width_match && height_match {
                        // Запоминаем DPI формата, совпавшего по пикселям, даже если DPI не совпал
                        if best_px_format_dpi.is_none() {
                            best_px_format_dpi = format.dpi;
                        }
                    }

                    if width_match && height_match && dpi_match {
                        matched_format_dpi = format.dpi;
                        matched_format = format.name.clone();
                        break;
                    }
                }

                // Выбираем DPI: изображение → совпавший формат → просто формат по пикселям → значение по умолчанию
                let effective_dpi = image_dpi
                    .or(matched_format_dpi)
                    .or(best_px_format_dpi)
                    .or(Some(DEFAULT_DPI));
                let (width_cm, height_cm) = if let Some(dpi) = effective_dpi {
                    (
                        Some(calculate_cm_size(width, dpi)),
                        Some(calculate_cm_size(height, dpi))
                    )
                } else {
                    (None, None)
                };

                results.push(ImageResult {
                    file: path,
                    width,
                    height,
                    dpi: effective_dpi,
                    format: matched_format,
                    width_cm,
                    height_cm,
                });
            }
            Err(e) => results.push(ImageResult {
                file: path,
                width: 0,
                height: 0,
                dpi: None,
                format: format!("Ошибка анализа: {}", e),
                width_cm: None,
                height_cm: None,
            }),
        }
    }

    Ok(results)
}

#[command]
fn analyze_startup_args(app: AppHandle) -> Result<Vec<ImageResult>, String> {
    // Читаем аргументы командной строки, переданные Windows через "Открыть с помощью"
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Ok(Vec::new());
    }
    get_image_formats(app, args)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![get_image_formats, analyze_startup_args, get_video_formats])
        .setup(|app| {
            println!("Dialog plugin initialized");
            let app_handle = app.handle();
            let _window = app_handle.get_webview_window("main").unwrap();

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[derive(Serialize, Deserialize)]
struct VideoFormatRule {
    group: String,      // PTC / METRO / SM
    name: String,       // BS / SS / LCD ... or resolution alias
    width: u32,
    height: u32,
    duration_sec: u32,  // строго
    max_mb: u32,        // строго
}

#[derive(Serialize, Deserialize)]
struct VideoFormatsConfig {
    formats: Vec<VideoFormatRule>,
}

fn get_file_size_mb(path: &str) -> Option<u32> {
    let meta = std::fs::metadata(path).ok()?;
    Some(((meta.len() as f64) / (1024.0 * 1024.0)).ceil() as u32)
}

fn probe_video_with_ffprobe(path: &str) -> Result<(u32, u32, u32, Option<u32>), String> {
    // Требуется установленный ffprobe в PATH
    println!("[ffprobe] probing: {}", path);
    let ffprobe_cmd = if cfg!(debug_assertions) { "ffprobe" } else { "ffprobe.exe" };
    let mut child = Command::new(ffprobe_cmd)
        .arg("-v").arg("error")
        .arg("-select_streams").arg("v:0")
        .arg("-show_entries").arg("stream=width,height,avg_frame_rate")
        .arg("-show_entries").arg("format=duration,size")
        .arg("-of").arg("json")
        .arg(path) 
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Не удалось запустить ffprobe: {}", e))?;

    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("ffprobe wait error: {}", e))? {
            let output = child.wait_with_output().map_err(|e| format!("ffprobe output error: {}", e))?;
            if !status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                println!("[ffprobe] status: {:?}", status);
                println!("[ffprobe] stderr: {}", stderr);
                println!("[ffprobe] stdout: {}", stdout);
                return Err(format!("ffprobe вернул ошибку: {}", stderr));
            }
            let v: serde_json::Value = serde_json::from_slice(&output.stdout)
                .map_err(|e| format!("Ошибка парсинга ffprobe JSON: {}", e))?;
            let stream = v.get("streams").and_then(|s| s.get(0)).ok_or("Нет видеопотока")?;
            let width = stream.get("width").and_then(|w| w.as_u64()).ok_or("Нет width")? as u32;
            let height = stream.get("height").and_then(|h| h.as_u64()).ok_or("Нет height")? as u32;
            let duration_f = v.get("format").and_then(|f| f.get("duration")).and_then(|d| d.as_str())
                .and_then(|s| s.parse::<f64>().ok())
                .ok_or("Нет duration")?;
            let duration_sec = duration_f.round() as u32;
            let fps_opt = stream.get("avg_frame_rate").and_then(|r| r.as_str()).and_then(|s| {
                if s == "0/0" { return None; }
                let parts: Vec<&str> = s.split('/').collect();
                if parts.len() == 2 {
                    if let (Ok(n), Ok(d)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                        if d != 0.0 { return Some((n / d).round() as u32); }
                    }
                }
                None
            });
            return Ok((width, height, duration_sec, fps_opt));
        }

        if start.elapsed() > Duration::from_secs(8) {
            println!("[ffprobe] timeout, killing process");
            let _ = child.kill();
            return Err(String::from("ffprobe timeout"));
        }
        sleep(Duration::from_millis(100));
    }
}

#[command]
fn get_video_formats(app: AppHandle, paths: Vec<String>) -> Result<Vec<VideoResult>, String> {
    println!("[video] Received paths: {:?}", paths);
    // читаем правила
    let rules_path = get_video_formats_path(&app)?;
    println!("[video] Reading rules from: {:?}", rules_path);
    let json = fs::read_to_string(&rules_path)
        .map_err(|e| format!("Failed to read video_formats.json from {:?}: {}", rules_path, e))?;
    let cfg: VideoFormatsConfig = serde_json::from_str(&json)
        .map_err(|e| format!("Failed to parse video JSON: {}", e))?;

    let mut results: Vec<VideoResult> = Vec::new();
    for path in paths {
        println!("[video] Processing: {}", path);
        // формат файла должен быть MP4
        let ext = Path::new(&path).extension().and_then(|e| Some(e.to_string_lossy().to_lowercase()));
        if ext.as_deref() != Some("mp4") {
            results.push(VideoResult { file: path, width: 0, height: 0, duration_sec: None, fps: None, format: "Ошибка: только MP4".into() });
            continue;
        }

        // читаем mp4 метаданные через ffprobe
        let (width, height, dur_sec, fps_val) = match probe_video_with_ffprobe(&path) {
            Ok(m) => m,
            Err(e) => {
                results.push(VideoResult { file: path, width: 0, height: 0, duration_sec: None, fps: None, format: format!("Ошибка ffprobe: {}", e) });
                continue;
            }
        };
        println!("[video] Meta width={} height={} duration={}s fps={:?}", width, height, dur_sec, fps_val);
        let duration_sec = Some(dur_sec);
        let fps = fps_val;

        let size_mb = get_file_size_mb(&path);

        // сопоставляем с правилами: строгое совпадение px; длительность в диапазоне [7с; rule.duration_sec], лимит по размеру
        let mut matched = "Неизвестный формат".to_string();
        for rule in &cfg.formats {
            if width == rule.width && height == rule.height {
                // длительность: не меньше 7с и не больше rule.duration_sec
                let (dur_min_ok, dur_max_ok) = if let Some(d) = duration_sec { (d >= 7, d <= rule.duration_sec) } else { (false, false) };
                let size_ok = size_mb.map(|m| m <= rule.max_mb).unwrap_or(false);
                if dur_min_ok && dur_max_ok && size_ok {
                    matched = format!("{} {} — OK", rule.group, rule.name);
                } else if !dur_min_ok {
                    matched = format!("{} {} — Ошибка: длительность < 7с", rule.group, rule.name);
                } else if !dur_max_ok {
                    matched = format!("{} {} — Ошибка: длительность > {}с", rule.group, rule.name, rule.duration_sec);
                } else if !size_ok {
                    matched = format!("{} {} — Ошибка: размер > {} МБ", rule.group, rule.name, rule.max_mb);
                }
                break;
            }
        }

        results.push(VideoResult {
            file: path,
            width,
            height,
            duration_sec,
            fps,
            format: matched,
        });
        println!("[video] Result: {}x{} {}s => {}", width, height, duration_sec.unwrap_or(0), results.last().unwrap().format);
    }

    Ok(results)
}