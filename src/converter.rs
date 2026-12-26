use regex::Regex;
use serde::Deserialize;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::OnceLock;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const DEFAULT_ASS_HEADER: &str = "\
[Script Info]
Title: {TITLE}
ScriptType: v4.00+
WrapStyle: 0
ScaledBorderAndShadow: yes
PlayResX: 1920
PlayResY: 1080
YCbCr Matrix: TV.709

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Tahoma,64,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,-1,0,0,0,100,100,0,0,1,3,1.5,2,60,60,48,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
";

#[derive(Debug, Deserialize)]
struct BiliSubJson {
    #[serde(default)]
    body: Vec<BiliSubItem>,
}

#[derive(Debug, Deserialize)]
struct BiliSubItem {
    #[serde(default)]
    from: f64,
    #[serde(default)]
    to: f64,
    #[serde(default)]
    location: Option<i64>,
    #[serde(default)]
    content: String,
}

fn ass_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{[^}]*\}").unwrap())
}

fn ass_drawing_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{[^}]*\\p[1-9][^}]*\}").unwrap())
}

fn ass_time_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d+):(\d{1,2}):(\d{1,2})[.,](\d{1,3})$").unwrap())
}

fn invalid_filename_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[<>:"/\\|?*\x00-\x1f]"#).unwrap())
}

fn numeric_short_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^(?:e|ep)?\s*\d+(?:\.\d+)?$").unwrap())
}

pub fn format_ass_time(seconds: f64) -> String {
    let total_cs = (seconds.max(0.0) * 100.0).round() as u64;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

pub fn format_srt_time(seconds: f64) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

fn parse_ass_time_to_seconds(ts: &str) -> f64 {
    let Some(caps) = ass_time_re().captures(ts.trim()) else {
        return 0.0;
    };
    let h: f64 = caps[1].parse().unwrap_or(0.0);
    let m: f64 = caps[2].parse().unwrap_or(0.0);
    let s: f64 = caps[3].parse().unwrap_or(0.0);
    let frac = &caps[4];
    let sub: f64 = match frac.len() {
        1 => frac.parse::<f64>().unwrap_or(0.0) / 10.0,
        2 => frac.parse::<f64>().unwrap_or(0.0) / 100.0,
        _ => frac[..3].parse::<f64>().unwrap_or(0.0) / 1000.0,
    };
    h * 3600.0 + m * 60.0 + s + sub
}

pub fn count_ass_dialogues(raw_ass: &str) -> usize {
    raw_ass
        .lines()
        .filter(|line| line.trim_start().starts_with("Dialogue:"))
        .count()
}

pub fn count_srt_cues(raw_srt: &str) -> usize {
    raw_srt.lines().filter(|line| line.contains("-->")).count()
}

pub fn json_to_ass(raw_json: &str, title: &str) -> Result<(String, usize), String> {
    let data: BiliSubJson =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid subtitle JSON: {e}"))?;
    let clean_title = title.replace(['\r', '\n'], " ");
    let mut out = DEFAULT_ASS_HEADER.replace("{TITLE}", &clean_title);
    let mut count = 0usize;

    for item in data.body {
        let content = item.content.trim();
        if content.is_empty() {
            continue;
        }
        let start = format_ass_time(item.from);
        let end = format_ass_time(item.to);
        let escaped = content
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', r"\N");

        let text = if item.location == Some(8) {
            format!(r"{{\an8}}{escaped}")
        } else {
            escaped
        };

        out.push_str(&format!("Dialogue: 0,{start},{end},Default,,0,0,0,,{text}\n"));
        count += 1;
    }

    Ok((out, count))
}

pub fn json_to_srt(raw_json: &str) -> Result<(String, usize), String> {
    let data: BiliSubJson =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid subtitle JSON: {e}"))?;
    let mut blocks = Vec::new();
    let mut idx = 0usize;

    for item in data.body {
        let content = item.content.trim();
        if content.is_empty() {
            continue;
        }
        idx += 1;
        let start = format_srt_time(item.from);
        let end = format_srt_time(item.to);
        let text = content.replace("\r\n", "\n").replace('\r', "\n");
        blocks.push(format!("{idx}\n{start} --> {end}\n{text}\n"));
    }

    Ok((blocks.join("\n"), idx))
}

pub fn ass_to_srt(raw_ass: &str) -> (String, usize) {
    let mut cues: Vec<(f64, f64, usize, String)> = Vec::new();
    let mut in_events = false;
    let mut start_idx = 1usize;
    let mut end_idx = 2usize;
    let mut text_idx = 9usize;
    let mut total_fields = 10usize;

    for (order, raw_line) in raw_ass.lines().enumerate() {
        let stripped = raw_line.trim();
        if stripped.is_empty() {
            continue;
        }

        if stripped.starts_with('[') && stripped.ends_with(']') {
            in_events = stripped.eq_ignore_ascii_case("[events]");
            continue;
        }

        if !in_events {
            continue;
        }

        if stripped.len() >= 7 && stripped[..7].eq_ignore_ascii_case("format:") {
            let cols: Vec<String> = stripped[7..]
                .split(',')
                .map(|c| c.trim().to_ascii_lowercase())
                .collect();
            total_fields = cols.len();
            if let Some(i) = cols.iter().position(|c| c == "start") {
                start_idx = i;
            }
            if let Some(i) = cols.iter().position(|c| c == "end") {
                end_idx = i;
            }
            if let Some(i) = cols.iter().position(|c| c == "text") {
                text_idx = i;
            }
            continue;
        }

        if !stripped.starts_with("Dialogue:") {
            continue;
        }

        let payload = stripped["Dialogue:".len()..].trim_start();
        let parts: Vec<&str> = payload.splitn(total_fields, ',').collect();
        if parts.len() <= start_idx.max(end_idx).max(text_idx) {
            continue;
        }

        let raw_text = parts[text_idx];
        if ass_drawing_re().is_match(raw_text) {
            continue;
        }

        let cleaned = ass_tag_re()
            .replace_all(raw_text, "")
            .replace(r"\N", "\n")
            .replace(r"\n", "\n")
            .replace(r"\h", " ");
        let cleaned = cleaned.trim().to_string();
        if cleaned.is_empty() {
            continue;
        }

        let start_s = parse_ass_time_to_seconds(parts[start_idx]);
        let end_s = parse_ass_time_to_seconds(parts[end_idx]);
        cues.push((start_s, end_s, order, cleaned));
    }

    cues.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    let mut blocks = Vec::with_capacity(cues.len());
    for (i, (start_s, end_s, _, text)) in cues.iter().enumerate() {
        blocks.push(format!(
            "{}\n{} --> {}\n{}\n",
            i + 1,
            format_srt_time(*start_s),
            format_srt_time(*end_s),
            text
        ));
    }

    (blocks.join("\n"), cues.len())
}

pub fn convert_subtitle(
    content: &str,
    source_format: &str,
    target_format: &str,
    title: &str,
) -> Result<(String, usize), String> {
    match (
        source_format.to_ascii_lowercase().as_str(),
        target_format.to_ascii_lowercase().as_str(),
    ) {
        ("ass", "ass") => Ok((content.to_string(), count_ass_dialogues(content))),
        ("json", "ass") => json_to_ass(content, title),
        ("srt", "srt") => Ok((content.to_string(), count_srt_cues(content))),
        ("json", "srt") => json_to_srt(content),
        ("ass", "srt") => Ok(ass_to_srt(content)),
        (src, dst) => Err(format!("Unsupported subtitle conversion: {src} -> {dst}")),
    }
}

pub fn sanitize_filename(name: &str, fallback: &str) -> String {
    let cleaned = invalid_filename_re().replace_all(name, "");
    let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c| c == ' ' || c == '.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn build_episode_filename(index: usize, total: usize, short_title: &str, ext: &str) -> String {
    let width = total.to_string().len().max(2);
    let ext_clean = ext.trim_start_matches('.').to_ascii_lowercase();
    if numeric_short_re().is_match(short_title.trim()) {
        format!("{index:0width$}.{ext_clean}")
    } else {
        let safe_short = sanitize_filename(short_title, &format!("E{index}"));
        format!("{index:0width$} - {safe_short}.{ext_clean}")
    }
}

pub fn build_zip_filename(anime_title: &str, language: &str, fmt: &str) -> String {
    let safe_title = sanitize_filename(anime_title, "Bilibili_Anime");
    let safe_lang = sanitize_filename(language, "sub");
    let safe_fmt = fmt.trim_start_matches('.').to_ascii_lowercase();
    format!("{safe_title} [{safe_lang}-{safe_fmt}].zip")
}

pub fn build_zip_bytes(files: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9));

        for (name, content) in files {
            writer
                .start_file(name, options)
                .map_err(|e| format!("ZIP entry error ({name}): {e}"))?;
            writer
                .write_all(content.as_bytes())
                .map_err(|e| format!("ZIP write error ({name}): {e}"))?;
        }
        writer
            .finish()
            .map_err(|e| format!("ZIP finalize error: {e}"))?;
    }
    Ok(cursor.into_inner())
}

pub fn write_files_to_folder(folder: &Path, files: &[(String, String)]) -> Result<u64, String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("Failed to create folder: {e}"))?;
    let mut total_bytes = 0u64;
    for (name, content) in files {
        let path = folder.join(name);
        let bytes = content.as_bytes();
        std::fs::write(&path, bytes)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
        total_bytes += bytes.len() as u64;
    }
    Ok(total_bytes)
}
