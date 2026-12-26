use futures::future::join_all;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, COOKIE, ORIGIN, REFERER, USER_AGENT};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::sync::Semaphore;
use url::Url;

const BASE_API: &str = "https://api.bilibili.tv";
const APP_BASE_API: &str = "https://app.biliintl.com";

const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const APP_UA: &str = "Mozilla/5.0 BiliIntl/2.26.0 (Android; Linux arm64-v8a)";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeInfo {
    pub index: usize,
    pub episode_id: String,
    pub short_title: String,
    pub long_title: String,
    pub title_display: String,
    pub is_premium: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageOption {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeasonDetail {
    pub season_id: String,
    pub ep_id: Option<String>,
    pub title: String,
    pub cover_url: String,
    pub play_url: String,
    pub status_text: String,
    pub views: String,
    pub description: String,
    pub episodes: Vec<EpisodeInfo>,
    pub languages: Vec<LanguageOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchItem {
    pub season_id: String,
    pub title: String,
    pub cover_url: String,
    pub play_url: String,
    pub episode_count: Option<usize>,
    pub status_text: String,
    pub views: String,
    pub description: String,
    pub mobile_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserProfile {
    pub is_login: bool,
    pub mid: String,
    pub nickname: String,
    pub avatar: String,
    pub is_vip: bool,
}

#[derive(Debug, Clone)]
pub struct RawSubtitle {
    pub source_format: String,
    pub content: String,
}

#[derive(Debug, Clone)]
struct SubtitleTrack {
    key: String,
    name: String,
    url: String,
}

fn play_url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^/(?:[a-zA-Z]{2}(?:-[a-zA-Z]+)?/)?play/(?P<season_id>\d+)(?:/(?P<ep_id>\d+))?(?:/|$)").unwrap()
    })
}

fn html_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[^>]+>").unwrap())
}

pub fn looks_like_bilibili_url(input: &str) -> bool {
    let s = input.trim().to_ascii_lowercase();
    s.contains("bilibili.tv") || s.contains("b23.tv") || s.contains("bili2233.cn")
}

pub fn parse_bilibili_url(input: &str) -> Result<(String, Option<String>), String> {
    let mut cleaned = input.trim().to_string();
    if cleaned.is_empty() {
        return Err("กรุณาระบุ URL หรือชื่อเรื่องอนิเมะ".to_string());
    }
    if !cleaned.starts_with("http://") && !cleaned.starts_with("https://") {
        cleaned = format!("https://{cleaned}");
    }

    let parsed = Url::parse(&cleaned).map_err(|_| "รูปแบบลิงก์ไม่ถูกต้อง".to_string())?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    if host != "bilibili.tv" && !host.ends_with(".bilibili.tv") {
        return Err("กรุณาใช้ลิงก์จาก bilibili.tv เช่น https://www.bilibili.tv/th/play/2083981".to_string());
    }

    let caps = play_url_re()
        .captures(parsed.path())
        .ok_or_else(|| "ไม่พบ Season ID ในลิงก์ Bilibili".to_string())?;

    let season_id = caps["season_id"].to_string();
    let ep_id = caps.name("ep_id").map(|m| m.as_str().to_string());
    Ok((season_id, ep_id))
}

fn detect_format(sub_url: &str, content: &str) -> String {
    if let Ok(parsed) = Url::parse(sub_url) {
        let p = parsed.path().to_ascii_lowercase();
        if p.ends_with(".ass") || p.ends_with(".ssa") {
            return "ass".to_string();
        }
        if p.ends_with(".json") {
            return "json".to_string();
        }
        if p.ends_with(".srt") {
            return "srt".to_string();
        }
    }
    let trimmed = content.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        "json".to_string()
    } else if trimmed.chars().take(200).collect::<String>().contains("[Script Info]") {
        "ass".to_string()
    } else {
        "srt".to_string()
    }
}

fn clean_html_title(raw: &str) -> String {
    let stripped = html_tag_re().replace_all(raw, "");
    html_escape::decode_html_entities(&stripped).trim().to_string()
}

pub struct BilibiliClient {
    http: Client,
}

impl BilibiliClient {
    pub fn new(sessdata: Option<String>) -> Result<Self, String> {
        let mut default_headers = HeaderMap::new();
        default_headers.insert(USER_AGENT, HeaderValue::from_static(WEB_UA));
        default_headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/plain, */*"));
        default_headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("en-US,en;q=0.9,th;q=0.8"));
        default_headers.insert(ORIGIN, HeaderValue::from_static("https://www.bilibili.tv"));
        default_headers.insert(REFERER, HeaderValue::from_static("https://www.bilibili.tv/"));

        if let Some(token) = sessdata.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            if let Ok(val) = HeaderValue::from_str(&format!("SESSDATA={token}")) {
                default_headers.insert(COOKIE, val);
            }
        }

        let http = Client::builder()
            .default_headers(default_headers)
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        Ok(Self { http })
    }

    pub async fn get_user_profile(&self) -> Result<UserProfile, String> {
        let payload = self
            .get_json(
                &format!("{BASE_API}/intl/gateway/web/v2/user"),
                &[("s_locale", "en_US"), ("platform", "web")],
                Some("https://www.bilibili.tv/"),
                false,
            )
            .await?;

        if payload["code"].as_i64() != Some(0) {
            return Ok(UserProfile {
                is_login: false,
                mid: String::new(),
                nickname: String::new(),
                avatar: String::new(),
                is_vip: false,
            });
        }

        let data = &payload["data"];
        let is_login = data["is_login"].as_bool().unwrap_or(false);
        let mid = data["mid"]
            .as_str()
            .map(|s| s.to_string())
            .or_else(|| data["mid"].as_i64().map(|n| n.to_string()))
            .unwrap_or_default();
        let nickname = data["nickname"].as_str().unwrap_or("").trim().to_string();
        let avatar = data["avatar"].as_str().unwrap_or("").trim().to_string();

        let vip_status = data["vip_info"]["status"].as_i64().unwrap_or(0);
        let vip_type = data["vip_info"]["type"].as_i64().unwrap_or(0);
        let is_vip = vip_status == 1 || vip_type > 0;

        Ok(UserProfile {
            is_login,
            mid,
            nickname,
            avatar,
            is_vip,
        })
    }

    async fn get_json(
        &self,
        url: &str,
        params: &[(&str, &str)],
        referer: Option<&str>,
        as_mobile_app: bool,
    ) -> Result<Value, String> {
        let mut req = self.http.get(url).query(params);
        if let Some(r) = referer {
            req = req.header(REFERER, r);
        }
        if as_mobile_app {
            req = req.header(USER_AGENT, APP_UA);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("เชื่อมต่อ Bilibili API ไม่สำเร็จ: {e}"))?;

        let status = resp.status().as_u16();
        if matches!(status, 403 | 412 | 429) {
            return Err(format!("Bilibili API ปฏิเสธการเชื่อมต่อ (HTTP {status})"));
        }
        if status >= 400 {
            return Err(format!("Bilibili API ตอบกลับผิดพลาด (HTTP {status})"));
        }

        resp.json::<Value>()
            .await
            .map_err(|e| format!("ไม่สามารถอ่านข้อมูล JSON จาก API: {e}"))
    }

    async fn get_text(&self, url: &str, referer: Option<&str>) -> Result<String, String> {
        let mut req = self.http.get(url);
        if let Some(r) = referer {
            req = req.header(REFERER, r);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("ดาวน์โหลดไฟล์ซับไตเติลไม่สำเร็จ: {e}"))?;
        let status = resp.status().as_u16();
        if status >= 400 {
            return Err(format!("ดาวน์โหลดไฟล์ซับไตเติลผิดพลาด (HTTP {status})"));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("อ่านข้อมูลซับไตเติลไม่สำเร็จ: {e}"))?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(text.trim_start_matches('\u{feff}').to_string())
    }

    pub async fn resolve_url(&self, input: &str) -> Result<String, String> {
        let mut cleaned = input.trim().to_string();
        if !cleaned.starts_with("http://") && !cleaned.starts_with("https://") {
            cleaned = format!("https://{cleaned}");
        }
        if let Ok(parsed) = Url::parse(&cleaned) {
            let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
            if host == "b23.tv" || host == "bili2233.cn" {
                let resp = self
                    .http
                    .get(&cleaned)
                    .send()
                    .await
                    .map_err(|e| format!("ไม่สามารถเปิดลิงก์ย่อได้: {e}"))?;
                return Ok(resp.url().to_string());
            }
        }
        Ok(cleaned)
    }

    async fn fetch_episodes(&self, season_id: &str) -> Result<Vec<EpisodeInfo>, String> {
        let referer = format!("https://www.bilibili.tv/en/play/{season_id}");
        let payload = self
            .get_json(
                &format!("{BASE_API}/intl/gateway/web/v2/ogv/play/episodes"),
                &[
                    ("season_id", season_id),
                    ("platform", "web"),
                    ("s_locale", "en_US"),
                ],
                Some(&referer),
                false,
            )
            .await?;

        if payload["code"].as_i64() != Some(0) {
            let msg = payload["message"].as_str().unwrap_or("Unknown error");
            return Err(format!("ไม่พบข้อมูลตอนของอนิเมะนี้ ({msg})"));
        }

        let mut episodes = Vec::new();
        let mut seen = HashSet::new();

        if let Some(sections) = payload["data"]["sections"].as_array() {
            for sec in sections {
                if let Some(eps) = sec["episodes"].as_array() {
                    for item in eps {
                        let ep_id = item["episode_id"]
                            .as_str()
                            .map(|s| s.to_string())
                            .or_else(|| item["episode_id"].as_i64().map(|n| n.to_string()))
                            .unwrap_or_default();
                        if ep_id.is_empty() || !seen.insert(ep_id.clone()) {
                            continue;
                        }
                        let idx = episodes.len() + 1;
                        let short_title = item["short_title_display"]
                            .as_str()
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let short_title = if short_title.is_empty() {
                            format!("E{idx}")
                        } else {
                            short_title
                        };
                        episodes.push(EpisodeInfo {
                            index: idx,
                            episode_id: ep_id,
                            short_title,
                            long_title: item["long_title_display"].as_str().unwrap_or("").trim().to_string(),
                            title_display: item["title_display"].as_str().unwrap_or("").trim().to_string(),
                            is_premium: item["limit"].as_i64().unwrap_or(0) != 0,
                        });
                    }
                }
            }
        }

        if episodes.is_empty() {
            return Err("ไม่พบรายการตอนในซีซันนี้".to_string());
        }

        Ok(episodes)
    }

    async fn fetch_season_meta(&self, season_id: &str) -> (String, String, String, String, String) {
        let referer = format!("https://www.bilibili.tv/en/play/{season_id}");

        // Try season2 first (web, then mobile app host)
        for (base, mobile) in [(BASE_API, false), (APP_BASE_API, true)] {
            let params: Vec<(&str, &str)> = if mobile {
                vec![
                    ("season_id", season_id),
                    ("platform", "android"),
                    ("mobi_app", "bstar_a"),
                    ("s_locale", "en_US"),
                ]
            } else {
                vec![
                    ("season_id", season_id),
                    ("platform", "web"),
                    ("s_locale", "en_US"),
                ]
            };

            if let Ok(payload) = self
                .get_json(
                    &format!("{base}/intl/gateway/v2/ogv/view/app/season2"),
                    &params,
                    Some(&referer),
                    mobile,
                )
                .await
            {
                if payload["code"].as_i64() == Some(0) {
                    let data = &payload["data"];
                    let title = data["title"].as_str().unwrap_or("").trim().to_string();
                    if !title.is_empty() {
                        let cover = data["details"]["vertical_cover"]
                            .as_str()
                            .or_else(|| data["horizon_cover"].as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let status = data["update_desc"].as_str().unwrap_or("").trim().to_string();
                        let views = data["info"]["play_num"].as_str().unwrap_or("").trim().to_string();
                        let desc = data["details"]["desc"]
                            .as_str()
                            .or_else(|| data["desc"].as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        return (title, cover, status, views, desc);
                    }
                }
            }
        }

        // Fallback to v1 season endpoint
        if let Ok(payload) = self
            .get_json(
                &format!("{BASE_API}/intl/gateway/v2/ogv/view/app/season"),
                &[
                    ("season_id", season_id),
                    ("platform", "web"),
                    ("s_locale", "en_US"),
                ],
                Some(&referer),
                false,
            )
            .await
        {
            if payload["code"].as_i64() == Some(0) {
                let res = &payload["result"];
                let title = res["title"].as_str().unwrap_or("").trim().to_string();
                let desc = res["evaluate"].as_str().unwrap_or("").trim().to_string();
                if !title.is_empty() {
                    return (title, String::new(), String::new(), String::new(), desc);
                }
            }
        }

        (
            format!("Bilibili Season {season_id}"),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        )
    }

    async fn fetch_subtitle_tracks(&self, episode_id: &str, referer: &str) -> Result<Vec<SubtitleTrack>, String> {
        let mut tracks = Vec::new();

        // Primary: web/v2/subtitle (native .ass when available)
        if let Ok(payload) = self
            .get_json(
                &format!("{BASE_API}/intl/gateway/web/v2/subtitle"),
                &[
                    ("s_locale", "en_US"),
                    ("platform", "web"),
                    ("episode_id", episode_id),
                    ("spm_id", "bstar-web.pgc-video-detail.0.0"),
                    ("from_spm_id", ""),
                ],
                Some(referer),
                false,
            )
            .await
        {
            if payload["code"].as_i64() == Some(0) {
                if let Some(list) = payload["data"]["subtitles"].as_array() {
                    for sub in list {
                        let url = sub["url"].as_str().unwrap_or("").trim().to_string();
                        let key = sub["lang_key"].as_str().unwrap_or("").trim().to_string();
                        let name = sub["lang"].as_str().unwrap_or(&key).trim().to_string();
                        if !url.is_empty() && !key.is_empty() {
                            tracks.push(SubtitleTrack { key, name, url });
                        }
                    }
                }
            }
        }

        if !tracks.is_empty() {
            return Ok(tracks);
        }

        // Fallback 1: m/subtitle (works for mobile-only titles like K-On!)
        if let Ok(payload) = self
            .get_json(
                &format!("{BASE_API}/intl/gateway/m/subtitle"),
                &[
                    ("ep_id", episode_id),
                    ("platform", "web"),
                    ("s_locale", "en_US"),
                ],
                Some(referer),
                false,
            )
            .await
        {
            if payload["code"].as_i64() == Some(0) {
                if let Some(list) = payload["data"]["subtitles"].as_array() {
                    for sub in list {
                        let url = sub["url"].as_str().unwrap_or("").trim().to_string();
                        let key = sub["key"].as_str().unwrap_or("").trim().to_string();
                        let name = sub["title"].as_str().unwrap_or(&key).trim().to_string();
                        if !url.is_empty() && !key.is_empty() {
                            tracks.push(SubtitleTrack { key, name, url });
                        }
                    }
                }
            }
        }

        if !tracks.is_empty() {
            return Ok(tracks);
        }

        // Fallback 2: app.biliintl.com Android subtitle endpoint
        let payload = self
            .get_json(
                &format!("{APP_BASE_API}/intl/gateway/v2/app/subtitle"),
                &[
                    ("ep_id", episode_id),
                    ("platform", "android"),
                    ("mobi_app", "bstar_a"),
                    ("s_locale", "en_US"),
                ],
                None,
                true,
            )
            .await?;

        if payload["code"].as_i64() == Some(0) {
            if let Some(list) = payload["data"]["subtitles"].as_array() {
                for sub in list {
                    let url = sub["url"].as_str().unwrap_or("").trim().to_string();
                    let key = sub["key"].as_str().unwrap_or("").trim().to_string();
                    let name = sub["title"].as_str().unwrap_or(&key).trim().to_string();
                    if !url.is_empty() && !key.is_empty() {
                        tracks.push(SubtitleTrack { key, name, url });
                    }
                }
            }
        }

        Ok(tracks)
    }

    pub async fn get_season_detail(
        &self,
        season_id: &str,
        ep_id: Option<String>,
        hint_cover: Option<String>,
        hint_desc: Option<String>,
    ) -> Result<SeasonDetail, String> {
        let ((title, cover, status, views, desc), episodes) = tokio::join!(
            self.fetch_season_meta(season_id),
            self.fetch_episodes(season_id)
        );
        let episodes = episodes?;

        let referer = format!("https://www.bilibili.tv/en/play/{season_id}");
        let mut languages: Vec<LanguageOption> = Vec::new();
        let mut seen_langs = HashSet::new();

        for ep in episodes.iter().take(2) {
            if let Ok(tracks) = self.fetch_subtitle_tracks(&ep.episode_id, &referer).await {
                for t in tracks {
                    if seen_langs.insert(t.key.clone()) {
                        languages.push(LanguageOption {
                            key: t.key,
                            name: t.name,
                        });
                    }
                }
                if !languages.is_empty() {
                    break;
                }
            }
        }

        let final_cover = if !cover.is_empty() {
            cover
        } else {
            hint_cover.unwrap_or_default()
        };
        let final_desc = if !desc.is_empty() {
            desc
        } else {
            hint_desc.unwrap_or_default()
        };

        Ok(SeasonDetail {
            season_id: season_id.to_string(),
            ep_id,
            title,
            cover_url: final_cover,
            play_url: format!("https://www.bilibili.tv/th/play/{season_id}"),
            status_text: status,
            views,
            description: final_desc,
            episodes,
            languages,
        })
    }

    pub async fn fetch_episode_subtitle(
        &self,
        season_id: &str,
        episode_id: &str,
        language: &str,
    ) -> Result<Option<RawSubtitle>, String> {
        let referer = format!("https://www.bilibili.tv/en/play/{season_id}");
        let tracks = self.fetch_subtitle_tracks(episode_id, &referer).await?;
        let target = language.trim().to_ascii_lowercase();

        let Some(matched) = tracks.into_iter().find(|t| t.key.to_ascii_lowercase() == target) else {
            return Ok(None);
        };

        let content = self.get_text(&matched.url, Some(&referer)).await?;
        let source_format = detect_format(&matched.url, &content);
        Ok(Some(RawSubtitle {
            source_format,
            content,
        }))
    }

    pub async fn search_anime(&self, keyword: &str, limit: usize) -> Result<Vec<SearchItem>, String> {
        let cleaned = keyword.trim();
        if cleaned.is_empty() {
            return Err("กรุณาพิมพ์ชื่อเรื่องที่ต้องการค้นหา".to_string());
        }
        let ps = limit.clamp(1, 20).to_string();

        let web_url = format!("{BASE_API}/intl/gateway/web/v2/search_v2/anime");
        let web_params = [
            ("s_locale", "en_US"),
            ("platform", "web"),
            ("keyword", cleaned),
            ("pn", "1"),
            ("ps", ps.as_str()),
        ];

        let app_url = format!("{APP_BASE_API}/intl/gateway/v2/app/search/type");
        let app_params = [
            ("s_locale", "en_US"),
            ("c_locale", "en_US"),
            ("platform", "android"),
            ("mobi_app", "bstar_a"),
            ("keyword", cleaned),
            ("type", "7"),
            ("pn", "1"),
            ("ps", ps.as_str()),
        ];

        let (web_res, app_res) = tokio::join!(
            self.get_json(
                &web_url,
                &web_params,
                Some("https://www.bilibili.tv/en/search-result"),
                false,
            ),
            self.get_json(&app_url, &app_params, None, true)
        );

        let mut merged: Vec<SearchItem> = Vec::new();
        let mut seen = HashSet::new();

        if let Ok(payload) = web_res {
            if payload["code"].as_i64() == Some(0) {
                if let Some(items) = payload["data"]["items"].as_array() {
                    for it in items {
                        let season_id = it["season_id"]
                            .as_str()
                            .map(|s| s.to_string())
                            .or_else(|| it["season_id"].as_i64().map(|n| n.to_string()))
                            .unwrap_or_default();
                        let title = clean_html_title(it["title"].as_str().unwrap_or(""));
                        if season_id.is_empty() || title.is_empty() || !seen.insert(season_id.clone()) {
                            continue;
                        }
                        merged.push(SearchItem {
                            play_url: format!("https://www.bilibili.tv/th/play/{season_id}"),
                            season_id,
                            title,
                            cover_url: it["cover"].as_str().unwrap_or("").trim().to_string(),
                            episode_count: None,
                            status_text: it["index_show"].as_str().unwrap_or("").trim().to_string(),
                            views: it["view"].as_str().unwrap_or("").trim().to_string(),
                            description: it["description"].as_str().unwrap_or("").trim().to_string(),
                            mobile_only: false,
                        });
                    }
                }
            }
        }

        if let Ok(payload) = app_res {
            if payload["code"].as_i64() == Some(0) {
                if let Some(items) = payload["data"]["items"].as_array() {
                    for it in items {
                        let season_id = it["season_id"]
                            .as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| it["season_id"].as_str().map(|s| s.to_string()))
                            .or_else(|| it["param"].as_str().map(|s| s.to_string()))
                            .unwrap_or_default();
                        let title = clean_html_title(it["title"].as_str().unwrap_or(""));
                        if season_id.is_empty() || title.is_empty() || !seen.insert(season_id.clone()) {
                            continue;
                        }
                        merged.push(SearchItem {
                            play_url: format!("https://www.bilibili.tv/th/play/{season_id}"),
                            season_id,
                            title,
                            cover_url: it["cover"].as_str().unwrap_or("").trim().to_string(),
                            episode_count: None,
                            status_text: "App Only".to_string(),
                            views: it["statics"]["view"].as_str().unwrap_or("").trim().to_string(),
                            description: it["desc"].as_str().unwrap_or("").trim().to_string(),
                            mobile_only: true,
                        });
                    }
                }
            }
        }

        if merged.is_empty() {
            return Ok(Vec::new());
        }

        // Prioritize closer title matches (e.g. "k-on" puts "K-On!" ahead of "K")
        let kw_lower = cleaned.to_ascii_lowercase();
        merged.sort_by_key(|item| {
            let t = item.title.to_ascii_lowercase();
            if t == kw_lower {
                0
            } else if t.starts_with(&kw_lower) {
                1
            } else if t.contains(&kw_lower) {
                2
            } else {
                3
            }
        });
        merged.truncate(limit);

        // Concurrently enrich episode counts
        let sem = Arc::new(Semaphore::new(6));
        let count_futs = merged.iter().map(|item| {
            let sid = item.season_id.clone();
            let sem = Arc::clone(&sem);
            async move {
                let _permit = sem.acquire_owned().await.ok();
                let count = self.fetch_episodes(&sid).await.ok().map(|v| v.len());
                (sid, count)
            }
        });

        let counts: HashMap<String, Option<usize>> = join_all(count_futs).await.into_iter().collect();
        for item in &mut merged {
            if let Some(c) = counts.get(&item.season_id) {
                item.episode_count = *c;
            }
        }

        Ok(merged)
    }
}
