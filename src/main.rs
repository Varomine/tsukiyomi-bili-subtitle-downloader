#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bilibili;
mod config;
mod converter;

use bilibili::{looks_like_bilibili_url, parse_bilibili_url, BilibiliClient, EpisodeInfo};
use config::AppConfig;
use converter::{
    build_episode_filename, build_zip_bytes, build_zip_filename, convert_subtitle,
    sanitize_filename, write_files_to_folder,
};

use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, Theme, WindowBuilder};
use tokio::sync::Semaphore;
use wry::http::{header::CONTENT_TYPE, Response, StatusCode};
use wry::WebViewBuilder;

const INDEX_HTML: &[u8] = include_bytes!("../ui/index.html");
const STYLE_CSS: &[u8] = include_bytes!("../ui/style.css");
const APP_JS: &[u8] = include_bytes!("../ui/app.js");

#[derive(Debug)]
enum UserEvent {
    IpcMessage(String),
    EvalJs(String),
}

#[derive(Debug, Deserialize)]
struct IpcRequest {
    id: String,
    cmd: String,
    #[serde(default)]
    payload: Value,
}

#[derive(Debug, Deserialize)]
struct ExtractPayload {
    season_id: String,
    title: String,
    language: String,
    format: String,      // "ass" | "srt"
    output_mode: String, // "zip" | "folder"
    total_episodes: usize,
    episodes: Vec<EpisodeInfo>,
}

#[derive(Debug, Serialize)]
struct ExtractDone {
    path: String,
    file_count: usize,
    total_lines: usize,
    size_bytes: u64,
    output_mode: String,
}

struct SharedState {
    config: Mutex<AppConfig>,
    client: Mutex<Arc<BilibiliClient>>,
}

impl SharedState {
    fn new() -> Self {
        let cfg = AppConfig::load();
        let sess = if cfg.sessdata.trim().is_empty() {
            None
        } else {
            Some(cfg.sessdata.clone())
        };
        let client = BilibiliClient::new(sess).expect("Failed to initialize HTTP client");
        Self {
            config: Mutex::new(cfg),
            client: Mutex::new(Arc::new(client)),
        }
    }

    fn get_client(&self) -> Arc<BilibiliClient> {
        self.client.lock().unwrap().clone()
    }

    fn update_config(
        &self,
        sessdata: Option<String>,
        default_output_dir: Option<String>,
    ) -> Result<(bool, String), String> {
        let mut new_sess_to_apply: Option<String> = None;

        let (has_sess, saved_dir) = {
            let mut cfg = self.config.lock().unwrap();
            if let Some(s) = sessdata {
                let trimmed = s.trim().to_string();
                cfg.sessdata = trimmed.clone();
                new_sess_to_apply = Some(trimmed);
            }
            if let Some(dir) = default_output_dir {
                cfg.default_output_dir = dir.trim().to_string();
            }
            cfg.save()?;
            (!cfg.sessdata.trim().is_empty(), cfg.default_output_dir.clone())
        };

        if let Some(trimmed) = new_sess_to_apply {
            let new_client = BilibiliClient::new(if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            })?;
            *self.client.lock().unwrap() = Arc::new(new_client);
        }

        Ok((has_sess, saved_dir))
    }

    fn default_output_dir(&self) -> Option<PathBuf> {
        let cfg = self.config.lock().ok()?;
        let s = cfg.default_output_dir.trim();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }

    fn update_last_output_dir(&self, dir: PathBuf) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.last_output_dir = dir.to_string_lossy().to_string();
            let _ = cfg.save();
        }
    }

    fn last_output_dir(&self) -> Option<PathBuf> {
        let cfg = self.config.lock().ok()?;
        let s = cfg.last_output_dir.trim();
        if s.is_empty() {
            dirs::download_dir()
        } else {
            let p = PathBuf::from(s);
            if p.exists() {
                Some(p)
            } else {
                dirs::download_dir()
            }
        }
    }
}

fn push_event(proxy: &EventLoopProxy<UserEvent>, event_name: &str, data: Value) {
    let msg = json!({
        "event": event_name,
        "data": data,
    });
    if let Ok(serialized) = serde_json::to_string(&msg) {
        let js = format!("window.__onRustEvent && window.__onRustEvent({serialized});");
        let _ = proxy.send_event(UserEvent::EvalJs(js));
    }
}

fn send_response(proxy: &EventLoopProxy<UserEvent>, id: &str, ok: bool, data: Value) {
    let msg = json!({
        "id": id,
        "ok": ok,
        "data": data,
    });
    if let Ok(serialized) = serde_json::to_string(&msg) {
        let js = format!("window.__onRustResponse && window.__onRustResponse({serialized});");
        let _ = proxy.send_event(UserEvent::EvalJs(js));
    }
}

async fn handle_ipc(req: IpcRequest, state: Arc<SharedState>, proxy: EventLoopProxy<UserEvent>) {
    let id = req.id.clone();
    let result: Result<Value, String> = match req.cmd.as_str() {
        "init" => {
            let cfg = state.config.lock().unwrap().clone();
            let has_sess = !cfg.sessdata.trim().is_empty();
            let user = if has_sess {
                state.get_client().get_user_profile().await.ok()
            } else {
                None
            };
            Ok(json!({
                "has_sessdata": has_sess,
                "default_output_dir": cfg.default_output_dir,
                "user": user,
                "version": env!("CARGO_PKG_VERSION"),
            }))
        }

        "save_config" => {
            let sess = req
                .payload
                .get("sessdata")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let default_dir = req
                .payload
                .get("default_output_dir")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            match state.update_config(sess, default_dir) {
                Ok((active, dir)) => {
                    let user = if active {
                        state.get_client().get_user_profile().await.ok()
                    } else {
                        None
                    };
                    Ok(json!({
                        "has_sessdata": active,
                        "default_output_dir": dir,
                        "user": user,
                    }))
                }
                Err(e) => Err(e),
            }
        }

        "pick_default_dir" => {
            let start_dir = state.default_output_dir().or_else(|| state.last_output_dir());
            tokio::task::spawn_blocking(move || {
                let mut dlg =
                    rfd::FileDialog::new().set_title("เลือกโฟลเดอร์บันทึกซับไตเติลเริ่มต้น");
                if let Some(dir) = start_dir {
                    if dir.exists() {
                        dlg = dlg.set_directory(dir);
                    }
                }
                dlg.pick_folder()
            })
            .await
            .map_err(|e| format!("Dialog error: {e}"))
            .map(|picked| {
                json!({
                    "path": picked.map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
                })
            })
        }

        "search" => {
            let query = req.payload["query"].as_str().unwrap_or("").trim().to_string();
            if query.is_empty() {
                Err("กรุณาพิมพ์ชื่อเรื่องหรือวางลิงก์ Bilibili".to_string())
            } else {
                let client = state.get_client();
                if looks_like_bilibili_url(&query) {
                    match client.resolve_url(&query).await {
                        Ok(resolved) => match parse_bilibili_url(&resolved) {
                            Ok((season_id, ep_id)) => {
                                match client.get_season_detail(&season_id, ep_id, None, None).await {
                                    Ok(detail) => Ok(json!({
                                        "mode": "direct",
                                        "detail": detail,
                                    })),
                                    Err(e) => Err(e),
                                }
                            }
                            Err(e) => Err(e),
                        },
                        Err(e) => Err(e),
                    }
                } else {
                    match client.search_anime(&query, 15).await {
                        Ok(items) => Ok(json!({
                            "mode": "list",
                            "items": items,
                        })),
                        Err(e) => Err(e),
                    }
                }
            }
        }

        "load_season" => {
            let season_id = req.payload["season_id"].as_str().unwrap_or("").trim().to_string();
            let hint_cover = req.payload["cover_url"]
                .as_str()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());
            let hint_desc = req.payload["description"]
                .as_str()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty());

            if season_id.is_empty() {
                Err("ไม่พบ Season ID".to_string())
            } else {
                let client = state.get_client();
                client
                    .get_season_detail(&season_id, None, hint_cover, hint_desc)
                    .await
                    .map(|detail| json!(detail))
            }
        }

        "extract" => match serde_json::from_value::<ExtractPayload>(req.payload) {
            Err(e) => Err(format!("ข้อมูลคำสั่งไม่ถูกต้อง: {e}")),
            Ok(p) => handle_extract(p, Arc::clone(&state), proxy.clone()).await,
        },

        "open_path" => {
            let path_str = req.payload["path"].as_str().unwrap_or("").trim();
            if path_str.is_empty() {
                Err("ไม่พบตำแหน่งไฟล์".to_string())
            } else {
                open_in_file_manager(&PathBuf::from(path_str));
                Ok(json!({ "opened": true }))
            }
        }

        "open_url" => {
            let target = req.payload["url"].as_str().unwrap_or("").trim();
            if target.starts_with("https://") || target.starts_with("http://") {
                open_external_url(target);
                Ok(json!({ "opened": true }))
            } else {
                Err("Invalid URL".to_string())
            }
        }

        other => Err(format!("Unknown command: {other}")),
    };

    match result {
        Ok(val) => send_response(&proxy, &id, true, val),
        Err(err) => send_response(&proxy, &id, false, json!({ "error": err })),
    }
}

async fn handle_extract(
    payload: ExtractPayload,
    state: Arc<SharedState>,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<Value, String> {
    if payload.episodes.is_empty() {
        return Err("กรุณาเลือกอย่างน้อย 1 ตอน".to_string());
    }

    let is_zip = payload.output_mode != "folder";
    let zip_name = build_zip_filename(&payload.title, &payload.language, &payload.format);
    let safe_folder_name = sanitize_filename(
        &format!("{} [{} - {}]", payload.title, payload.language, payload.format),
        "Bilibili_Subtitles",
    );

    // If a Default Output Path is configured, save there directly without prompting
    let output_path: PathBuf = if let Some(default_root) = state.default_output_dir() {
        std::fs::create_dir_all(&default_root)
            .map_err(|e| format!("ไม่สามารถสร้างโฟลเดอร์เริ่มต้นได้: {e}"))?;
        if is_zip {
            default_root.join(&zip_name)
        } else {
            default_root.join(&safe_folder_name)
        }
    } else {
        let last_dir = state.last_output_dir();
        let target_path: Option<PathBuf> = tokio::task::spawn_blocking(move || {
            if is_zip {
                let mut dlg = rfd::FileDialog::new()
                    .set_title("บันทึกไฟล์ซับไตเติล (.zip)")
                    .set_file_name(&zip_name)
                    .add_filter("ZIP Archive", &["zip"]);
                if let Some(dir) = last_dir {
                    dlg = dlg.set_directory(dir);
                }
                dlg.save_file()
            } else {
                let mut dlg =
                    rfd::FileDialog::new().set_title("เลือกโฟลเดอร์สำหรับเก็บไฟล์ซับไตเติล");
                if let Some(dir) = last_dir {
                    dlg = dlg.set_directory(dir);
                }
                dlg.pick_folder().map(|base| base.join(safe_folder_name))
            }
        })
        .await
        .map_err(|e| format!("Dialog error: {e}"))?;

        let Some(chosen) = target_path else {
            return Ok(json!({ "cancelled": true }));
        };
        if let Some(parent) = chosen.parent() {
            state.update_last_output_dir(parent.to_path_buf());
        }
        chosen
    };

    let client = state.get_client();
    let total = payload.episodes.len();
    let sem = Arc::new(Semaphore::new(5));
    let completed_counter = Arc::new(Mutex::new((0usize, 0usize))); // (done_count, total_lines)

    let season_id = payload.season_id.clone();
    let anime_title = payload.title.clone();
    let language = payload.language.clone();
    let target_fmt = payload.format.clone();
    let total_eps_for_pad = payload.total_episodes.max(total);

    let tasks = payload.episodes.into_iter().map(|ep| {
        let client = Arc::clone(&client);
        let sem = Arc::clone(&sem);
        let proxy = proxy.clone();
        let counter = Arc::clone(&completed_counter);
        let season_id = season_id.clone();
        let anime_title = anime_title.clone();
        let language = language.clone();
        let target_fmt = target_fmt.clone();

        async move {
            let _permit = sem.acquire_owned().await.map_err(|_| "Semaphore closed".to_string())?;
            push_event(
                &proxy,
                "extract_progress",
                json!({
                    "episode_id": ep.episode_id,
                    "state": "fetching",
                }),
            );

            match client
                .fetch_episode_subtitle(&season_id, &ep.episode_id, &language)
                .await
            {
                Ok(Some(raw)) => {
                    let sub_title = format!("{anime_title} - {}", ep.short_title);
                    match convert_subtitle(&raw.content, &raw.source_format, &target_fmt, &sub_title) {
                        Ok((converted, line_count)) => {
                            let filename = build_episode_filename(
                                ep.index,
                                total_eps_for_pad,
                                &ep.short_title,
                                &target_fmt,
                            );
                            let (done_now, lines_now) = {
                                let mut guard = counter.lock().unwrap();
                                guard.0 += 1;
                                guard.1 += line_count;
                                *guard
                            };
                            push_event(
                                &proxy,
                                "extract_progress",
                                json!({
                                    "episode_id": ep.episode_id,
                                    "state": "done",
                                    "lines": line_count,
                                    "completed": done_now,
                                    "total": total,
                                    "total_lines": lines_now,
                                }),
                            );
                            Ok::<Option<(usize, String, String, usize)>, String>(Some((
                                ep.index, filename, converted, line_count,
                            )))
                        }
                        Err(e) => {
                            let (done_now, lines_now) = {
                                let mut guard = counter.lock().unwrap();
                                guard.0 += 1;
                                *guard
                            };
                            push_event(
                                &proxy,
                                "extract_progress",
                                json!({
                                    "episode_id": ep.episode_id,
                                    "state": "error",
                                    "error": e,
                                    "completed": done_now,
                                    "total": total,
                                    "total_lines": lines_now,
                                }),
                            );
                            Ok(None)
                        }
                    }
                }
                Ok(None) => {
                    let (done_now, lines_now) = {
                        let mut guard = counter.lock().unwrap();
                        guard.0 += 1;
                        *guard
                    };
                    push_event(
                        &proxy,
                        "extract_progress",
                        json!({
                            "episode_id": ep.episode_id,
                            "state": "missing",
                            "completed": done_now,
                            "total": total,
                            "total_lines": lines_now,
                        }),
                    );
                    Ok(None)
                }
                Err(e) => {
                    let (done_now, lines_now) = {
                        let mut guard = counter.lock().unwrap();
                        guard.0 += 1;
                        *guard
                    };
                    push_event(
                        &proxy,
                        "extract_progress",
                        json!({
                            "episode_id": ep.episode_id,
                            "state": "error",
                            "error": e,
                            "completed": done_now,
                            "total": total,
                            "total_lines": lines_now,
                        }),
                    );
                    Ok(None)
                }
            }
        }
    });

    let results = join_all(tasks).await;
    let mut collected: Vec<(usize, String, String, usize)> = Vec::new();
    for res in results {
        if let Ok(Some(item)) = res {
            collected.push(item);
        }
    }

    if collected.is_empty() {
        return Err(format!(
            "ไม่พบซับไตเติลภาษา '{}' ในตอนที่เลือกไว้",
            payload.language
        ));
    }

    collected.sort_by_key(|item| item.0);
    let total_lines: usize = collected.iter().map(|i| i.3).sum();
    let files: Vec<(String, String)> = collected
        .into_iter()
        .map(|(_, name, text, _)| (name, text))
        .collect();
    let file_count = files.len();

    let size_bytes = if is_zip {
        let zip_bytes = build_zip_bytes(&files)?;
        let len = zip_bytes.len() as u64;
        std::fs::write(&output_path, zip_bytes)
            .map_err(|e| format!("ไม่สามารถบันทึกไฟล์ ZIP ได้: {e}"))?;
        len
    } else {
        write_files_to_folder(&output_path, &files)?
    };

    Ok(json!(ExtractDone {
        path: output_path.to_string_lossy().to_string(),
        file_count,
        total_lines,
        size_bytes,
        output_mode: payload.output_mode,
    }))
}

async fn run_cli_self_test() -> Result<(), String> {
    let client = BilibiliClient::new(None)?;

    // Test 1: Direct URL extraction on target 2083981
    let (sid, _) = parse_bilibili_url("https://www.bilibili.tv/th/play/2083981")?;
    let detail = client.get_season_detail(&sid, None, None, None).await?;
    println!(
        "[TEST 1] Direct URL: {} | eps={} | langs={:?}",
        detail.title,
        detail.episodes.len(),
        detail.languages.iter().map(|l| &l.key).collect::<Vec<_>>()
    );

    let mut files = Vec::new();
    let mut total_lines = 0usize;
    for ep in &detail.episodes {
        if let Some(raw) = client
            .fetch_episode_subtitle(&detail.season_id, &ep.episode_id, "th")
            .await?
        {
            let (text, cnt) = convert_subtitle(&raw.content, &raw.source_format, "ass", &detail.title)?;
            let name = build_episode_filename(ep.index, detail.episodes.len(), &ep.short_title, "ass");
            files.push((name, text));
            total_lines += cnt;
        }
    }
    let zip_bytes = build_zip_bytes(&files)?;
    println!(
        "[TEST 1] Extracted {} files | {} lines | {:.1} KB | {}",
        files.len(),
        total_lines,
        zip_bytes.len() as f64 / 1024.0,
        build_zip_filename(&detail.title, "th", "ass")
    );

    // Test 2: Mobile-only search for k-on + ep1 subtitle check
    let items = client.search_anime("k-on", 5).await?;
    println!("[TEST 2] Search 'k-on': {} results", items.len());
    for it in &items {
        println!(
            "   - {} | eps={:?} | mobile_only={} | id={}",
            it.title, it.episode_count, it.mobile_only, it.season_id
        );
    }
    if let Some(kon) = items.first() {
        let kon_detail = client
            .get_season_detail(&kon.season_id, None, Some(kon.cover_url.clone()), None)
            .await?;
        let ep1 = &kon_detail.episodes[0];
        let raw = client
            .fetch_episode_subtitle(&kon_detail.season_id, &ep1.episode_id, "th")
            .await?
            .ok_or("K-On! ep1 th subtitle missing")?;
        let (_, cnt) = convert_subtitle(&raw.content, &raw.source_format, "ass", &kon_detail.title)?;
        println!(
            "[TEST 2] K-On! Ep1 th -> ASS converted: {} lines (src={})",
            cnt, raw.source_format
        );
    }

    Ok(())
}

fn open_in_file_manager(path: &PathBuf) {
    #[cfg(target_os = "windows")]
    {
        if path.is_file() {
            let _ = Command::new("explorer.exe")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        } else {
            let _ = Command::new("explorer.exe").arg(path).spawn();
        }
    }
    #[cfg(target_os = "macos")]
    {
        if path.is_file() {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        } else {
            let _ = Command::new("open").arg(path).spawn();
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if path.is_file() {
            path.parent().unwrap_or(path.as_path())
        } else {
            path.as_path()
        };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

fn open_external_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(target_os = "macos")]
fn init_macos_menu() -> Option<muda::Menu> {
    use muda::{Menu, PredefinedMenuItem, Submenu};
    let menu = Menu::new();
    let app_menu = Submenu::new("TSUKIYOMI", true);
    let _ = app_menu.append_items(&[
        &PredefinedMenuItem::about(None, None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(None),
    ]);
    let edit_menu = Submenu::new("Edit", true);
    let _ = edit_menu.append_items(&[
        &PredefinedMenuItem::undo(None),
        &PredefinedMenuItem::redo(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::cut(None),
        &PredefinedMenuItem::copy(None),
        &PredefinedMenuItem::paste(None),
        &PredefinedMenuItem::select_all(None),
    ]);
    let window_menu = Submenu::new("Window", true);
    let _ = window_menu.append_items(&[
        &PredefinedMenuItem::minimize(None),
        &PredefinedMenuItem::close_window(None),
    ]);
    let _ = menu.append_items(&[&app_menu, &edit_menu, &window_menu]);
    menu.init_for_nsapp();
    Some(menu)
}

fn create_app_icon() -> Option<Icon> {
    const SIZE: u32 = 64;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let s = SIZE as f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = (x as f32 + 0.5) / s;
            let fy = (y as f32 + 0.5) / s;

            let bx = (fx - 0.5).abs() - 0.34;
            let by = (fy - 0.5).abs() - 0.34;
            let d_bg =
                (bx.max(0.0).powi(2) + by.max(0.0).powi(2)).sqrt() + bx.max(by).min(0.0) - 0.14;
            let bg_a = (0.5 - d_bg * s).clamp(0.0, 1.0);
            if bg_a <= 0.0 {
                continue;
            }

            let rim = (1.0 - ((d_bg.abs() * s) / 1.15)).clamp(0.0, 1.0) * 0.25;
            let mut r = 14.0 + rim * 70.0;
            let mut g = 15.0 + rim * 72.0;
            let mut b = 18.0 + rim * 82.0;

            let d_moon = ((fx - 0.50).powi(2) + (fy - 0.43).powi(2)).sqrt() - 0.26;
            let moon_a = (0.5 - d_moon * s).clamp(0.0, 1.0);
            if moon_a > 0.0 {
                r = r * (1.0 - moon_a) + 229.0 * moon_a;
                g = g * (1.0 - moon_a) + 77.0 * moon_a;
                b = b * (1.0 - moon_a) + 46.0 * moon_a;
            }

            let bar1_cut_x = (fx - 0.50).abs() - 0.30;
            let bar1_cut_y = (fy - 0.62).abs() - 0.055;
            let cut1_a = (0.5 - bar1_cut_x.max(bar1_cut_y) * s).clamp(0.0, 1.0);
            if cut1_a > 0.0 {
                r = r * (1.0 - cut1_a) + 14.0 * cut1_a;
                g = g * (1.0 - cut1_a) + 15.0 * cut1_a;
                b = b * (1.0 - cut1_a) + 18.0 * cut1_a;
            }

            let b1x = (fx - 0.50).abs() - 0.25;
            let b1y = (fy - 0.62).abs() - 0.028;
            let d_b1 =
                (b1x.max(0.0).powi(2) + b1y.max(0.0).powi(2)).sqrt() + b1x.max(b1y).min(0.0) - 0.014;
            let b1_a = (0.5 - d_b1 * s).clamp(0.0, 1.0);

            let b2x = (fx - 0.50).abs() - 0.16;
            let b2y = (fy - 0.74).abs() - 0.026;
            let d_b2 =
                (b2x.max(0.0).powi(2) + b2y.max(0.0).powi(2)).sqrt() + b2x.max(b2y).min(0.0) - 0.014;
            let b2_a = (0.5 - d_b2 * s).clamp(0.0, 1.0);

            let fg_a = b1_a.max(b2_a);
            if fg_a > 0.0 {
                r = r * (1.0 - fg_a) + 240.0 * fg_a;
                g = g * (1.0 - fg_a) + 242.0 * fg_a;
                b = b * (1.0 - fg_a) + 245.0 * fg_a;
            }

            let idx = ((y * SIZE + x) * 4) as usize;
            rgba[idx] = r.round() as u8;
            rgba[idx + 1] = g.round() as u8;
            rgba[idx + 2] = b.round() as u8;
            rgba[idx + 3] = (bg_a * 255.0).round() as u8;
        }
    }

    Icon::from_rgba(rgba, SIZE, SIZE).ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        let rt = tokio::runtime::Runtime::new().expect("Tokio runtime failed");
        if let Err(e) = rt.block_on(run_cli_self_test()) {
            eprintln!("SELF-TEST FAILED: {e}");
            std::process::exit(1);
        }
        return;
    }

    let rt = Arc::new(tokio::runtime::Runtime::new().expect("Failed to start Tokio runtime"));
    let state = Arc::new(SharedState::new());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut wb = WindowBuilder::new()
        .with_title("TSUKIYOMI")
        .with_inner_size(LogicalSize::new(1120.0, 720.0))
        .with_min_inner_size(LogicalSize::new(880.0, 580.0))
        .with_theme(Some(Theme::Dark));
    if let Some(icon) = create_app_icon() {
        wb = wb.with_window_icon(Some(icon));
    }
    let window = wb
        .build(&event_loop)
        .expect("Failed to create application window");

    #[cfg(target_os = "macos")]
    let _macos_menu = init_macos_menu();

    #[cfg(target_os = "windows")]
    let app_url = "http://tsukiyomi.localhost/";
    #[cfg(not(target_os = "windows"))]
    let app_url = "tsukiyomi://localhost/";

    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new()
        .with_custom_protocol("tsukiyomi".into(), move |_webview_id, request| {
            let path = request.uri().path();
            let (mime, body): (&str, &[u8]) = match path {
                "/" | "/index.html" => ("text/html; charset=utf-8", INDEX_HTML),
                "/style.css" => ("text/css; charset=utf-8", STYLE_CSS),
                "/app.js" => ("application/javascript; charset=utf-8", APP_JS),
                _ => ("text/plain; charset=utf-8", b"Not Found"),
            };

            let status = if matches!(path, "/" | "/index.html" | "/style.css" | "/app.js") {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            };

            Response::builder()
                .status(status)
                .header(CONTENT_TYPE, mime)
                .body(body.to_vec().into())
                .unwrap()
        })
        .with_url(app_url)
        .with_background_color((11, 12, 14, 255))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::IpcMessage(req.body().to_string()));
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&window)
        .expect("Failed to initialize WebView2");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::IpcMessage(raw)) => {
                if let Ok(req) = serde_json::from_str::<IpcRequest>(&raw) {
                    let rt_clone = Arc::clone(&rt);
                    let state_clone = Arc::clone(&state);
                    let proxy_clone = proxy.clone();
                    rt_clone.spawn(async move {
                        handle_ipc(req, state_clone, proxy_clone).await;
                    });
                }
            }
            Event::UserEvent(UserEvent::EvalJs(script)) => {
                let _ = webview.evaluate_script(&script);
            }
            _ => {}
        }
    });
}
