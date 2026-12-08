use crate::binaries::{BinaryKind, BinaryManager};
use crate::error::{AudioFlowError, Result};
use crate::models::{PlaylistPreview, SearchResultItem};
use crate::platform::configure_command;
use lru::LruCache;
use regex::Regex;
use serde_json::{json, Value};
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::process::Command;
use tracing::{debug, warn};

const DESKTOP_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

#[derive(Clone)]
pub struct SearchEngine {
    http: reqwest::Client,
    binaries: Arc<BinaryManager>,
    cache: Arc<Mutex<LruCache<String, Vec<SearchResultItem>>>>,
}

impl SearchEngine {
    pub fn new(http: reqwest::Client, binaries: Arc<BinaryManager>) -> Self {
        Self {
            http,
            binaries,
            cache: Arc::new(Mutex::new(LruCache::new(NonZeroUsize::new(100).unwrap()))),
        }
    }

    pub async fn search_tracks(
        &self,
        query: &str,
        count: usize,
        search_full_youtube: bool,
        prefer_system_binaries: bool,
    ) -> Result<Vec<SearchResultItem>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(AudioFlowError::InvalidInput(
                "Search query cannot be empty".into(),
            ));
        }

        // Direct YouTube URL / Video ID shortcut via oEmbed.
        let extracted_id = extract_youtube_video_id(trimmed);
        if extracted_id.is_some() || is_youtube_url(trimmed) {
            let direct = self
                .fetch_direct_video_info(extracted_id.as_deref(), trimmed)
                .await;
            return Ok(vec![direct]);
        }

        let cache_key = format!(
            "{}:{count}:{trimmed}",
            if search_full_youtube { "yt" } else { "ytmusic" }
        );
        if let Some(cached) = self
            .cache
            .lock()
            .expect("cache mutex poisoned")
            .get(&cache_key)
            .cloned()
        {
            debug!(%cache_key, "Search cache hit");
            return Ok(cached);
        }

        let results = if !search_full_youtube {
            self.search_music_tiers(trimmed, count, prefer_system_binaries)
                .await
        } else {
            self.search_youtube_tiers(trimmed, count, prefer_system_binaries)
                .await
        };

        if !results.is_empty() {
            self.cache
                .lock()
                .expect("cache mutex poisoned")
                .put(cache_key, results.clone());
            return Ok(results);
        }

        Err(AudioFlowError::Search(format!(
            "No matching tracks found for '{trimmed}'"
        )))
    }

    /// Expands a YouTube / YouTube Music playlist or album URL without downloading media.
    pub async fn expand_playlist(
        &self,
        url: &str,
        prefer_system_binaries: bool,
    ) -> Result<PlaylistPreview> {
        let trimmed = url.trim();
        if !is_youtube_url(trimmed) {
            return Err(AudioFlowError::InvalidInput(
                "Expected a valid YouTube or YouTube Music playlist URL".into(),
            ));
        }

        let Some((yt_dlp, _)) = self
            .binaries
            .resolve(BinaryKind::YtDlp, prefer_system_binaries)
        else {
            return Err(AudioFlowError::BinaryMissing("yt-dlp".into()));
        };

        let mut cmd = Command::new(&yt_dlp);
        cmd.args([
            "--flat-playlist",
            "--dump-single-json",
            "--no-warnings",
            "--ignore-errors",
            trimmed,
        ]);
        configure_command(&mut cmd);

        let output = cmd.output().await?;
        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(AudioFlowError::Search(err_text.trim().to_string()));
        }

        let root: Value = serde_json::from_slice(&output.stdout)?;
        let title = str_at(&root, &["title"]).unwrap_or_else(|| "YouTube Playlist".into());
        let raw_entries = root
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let entries: Vec<SearchResultItem> = raw_entries
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| parse_yt_dlp_entry(entry, "", idx, 100))
            .collect();

        if entries.is_empty() {
            return Err(AudioFlowError::Search(
                "No downloadable entries found in playlist".into(),
            ));
        }

        Ok(PlaylistPreview {
            title,
            source_url: trimmed.to_string(),
            entries,
        })
    }

    async fn search_music_tiers(
        &self,
        query: &str,
        count: usize,
        prefer_system_binaries: bool,
    ) -> Vec<SearchResultItem> {
        match self.search_yt_music_innertube(query, count).await {
            Ok(items) if !items.is_empty() => return items,
            Ok(_) => {}
            Err(err) => warn!(error = %err, "YT Music InnerTube search failed"),
        }

        match self
            .search_with_yt_dlp(query, count, true, prefer_system_binaries)
            .await
        {
            Ok(items) if !items.is_empty() => return items,
            Ok(_) => {}
            Err(err) => warn!(error = %err, "yt-dlp ytmusicsearch fallback failed"),
        }

        self.search_youtube_tiers(query, count, prefer_system_binaries)
            .await
    }

    async fn search_youtube_tiers(
        &self,
        query: &str,
        count: usize,
        prefer_system_binaries: bool,
    ) -> Vec<SearchResultItem> {
        match self.search_yt_innertube(query, count).await {
            Ok(items) if !items.is_empty() => return items,
            Ok(_) => {}
            Err(err) => warn!(error = %err, "YouTube InnerTube search failed"),
        }

        match self.search_lightweight_web(query, count).await {
            Ok(items) if !items.is_empty() => return items,
            Ok(_) => {}
            Err(err) => warn!(error = %err, "YouTube web HTML scrape failed"),
        }

        match self
            .search_with_yt_dlp(query, count, false, prefer_system_binaries)
            .await
        {
            Ok(items) if !items.is_empty() => return items,
            Ok(_) => {}
            Err(err) => warn!(error = %err, "yt-dlp ytsearch fallback failed"),
        }

        Vec::new()
    }

    async fn search_yt_music_innertube(
        &self,
        query: &str,
        count: usize,
    ) -> Result<Vec<SearchResultItem>> {
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": "1.20240101.01.00",
                    "hl": "en",
                    "gl": "US"
                }
            },
            "query": query,
            "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D"
        });

        let root: Value = self
            .http
            .post("https://music.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header("User-Agent", DESKTOP_UA)
            .header("Referer", "https://music.youtube.com/")
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let sections = root
            .pointer("/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut results = Vec::new();
        for section in &sections {
            let Some(contents) = section
                .get("musicShelfRenderer")
                .or_else(|| section.get("musicCardShelfRenderer"))
                .and_then(|s| s.get("contents"))
                .and_then(Value::as_array)
            else {
                continue;
            };

            for item_wrap in contents {
                if results.len() >= count {
                    return Ok(results);
                }
                let Some(item) = item_wrap.get("musicResponsiveListItemRenderer") else {
                    continue;
                };
                if let Some(parsed) = parse_yt_music_item(item, query, results.len()) {
                    results.push(parsed);
                }
            }
        }
        Ok(results)
    }

    async fn search_yt_innertube(
        &self,
        query: &str,
        count: usize,
    ) -> Result<Vec<SearchResultItem>> {
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20240101.01.00"
                }
            },
            "query": query
        });

        let root: Value = self
            .http
            .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header("User-Agent", DESKTOP_UA)
            .json(&body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(parse_yt_web_search_json(&root, query, count))
    }

    async fn search_lightweight_web(
        &self,
        query: &str,
        count: usize,
    ) -> Result<Vec<SearchResultItem>> {
        let encoded = urlencoding::encode(query);
        let html = self
            .http
            .get(format!(
                "https://www.youtube.com/results?search_query={encoded}"
            ))
            .header("User-Agent", DESKTOP_UA)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;

        static INITIAL_DATA_RE: OnceLock<Regex> = OnceLock::new();
        let re = INITIAL_DATA_RE
            .get_or_init(|| Regex::new(r"(?s)var ytInitialData = (\{.*?\});</script>").unwrap());
        let Some(cap) = re.captures(&html) else {
            return Ok(Vec::new());
        };
        let root: Value = serde_json::from_str(&cap[1])?;
        Ok(parse_yt_web_search_json(&root, query, count))
    }

    async fn search_with_yt_dlp(
        &self,
        query: &str,
        count: usize,
        is_music: bool,
        prefer_system_binaries: bool,
    ) -> Result<Vec<SearchResultItem>> {
        let Some((yt_dlp, _)) = self
            .binaries
            .resolve(BinaryKind::YtDlp, prefer_system_binaries)
        else {
            return Err(AudioFlowError::BinaryMissing("yt-dlp".into()));
        };

        let prefix = if is_music {
            "ytmusicsearch"
        } else {
            "ytsearch"
        };
        let search_arg = format!("{prefix}{count}:{query}");

        let mut cmd = Command::new(&yt_dlp);
        cmd.args([
            "--dump-single-json",
            "--flat-playlist",
            "--no-warnings",
            "--ignore-errors",
            "--no-playlist",
            &search_arg,
        ]);
        configure_command(&mut cmd);

        let output = cmd.output().await?;
        if !output.status.success() {
            let err_text = String::from_utf8_lossy(&output.stderr);
            return Err(AudioFlowError::Search(err_text.trim().to_string()));
        }

        let root: Value = serde_json::from_slice(&output.stdout)?;
        let entries = root
            .get("entries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let results = entries
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| parse_yt_dlp_entry(entry, query, idx, 0))
            .collect();
        Ok(results)
    }

    async fn fetch_direct_video_info(
        &self,
        video_id: Option<&str>,
        original_url: &str,
    ) -> SearchResultItem {
        let id = video_id.unwrap_or_default();
        let watch_url = if !id.is_empty() {
            format!("https://www.youtube.com/watch?v={id}")
        } else {
            original_url.to_string()
        };

        let oembed_url = format!(
            "https://www.youtube.com/oembed?url={}&format=json",
            urlencoding::encode(&watch_url)
        );

        if let Ok(resp) = self
            .http
            .get(&oembed_url)
            .header("User-Agent", DESKTOP_UA)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    let title = str_at(&json, &["title"])
                        .unwrap_or_else(|| "YouTube Audio Track".to_string());
                    let channel =
                        str_at(&json, &["author_name"]).unwrap_or_else(|| "YouTube".to_string());
                    let thumbnail_url = str_at(&json, &["thumbnail_url"]).unwrap_or_else(|| {
                        if id.is_empty() {
                            String::new()
                        } else {
                            format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")
                        }
                    });
                    return SearchResultItem {
                        video_id: id.to_string(),
                        title,
                        channel,
                        duration: "Auto".into(),
                        duration_seconds: 0,
                        thumbnail_url,
                        url: watch_url,
                        confidence: 100,
                        duplicate_of_at: None,
                    };
                }
            }
        }

        SearchResultItem {
            video_id: id.to_string(),
            title: if id.is_empty() {
                "Direct Audio Track".into()
            } else {
                format!("YouTube Audio ({id})")
            },
            channel: "YouTube".into(),
            duration: "Auto".into(),
            duration_seconds: 0,
            thumbnail_url: if id.is_empty() {
                String::new()
            } else {
                format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")
            },
            url: watch_url,
            confidence: 100,
            duplicate_of_at: None,
        }
    }
}

fn parse_yt_dlp_entry(
    entry: &Value,
    query: &str,
    rank: usize,
    fixed_confidence: u8,
) -> Option<SearchResultItem> {
    let id = str_at(entry, &["id"]).unwrap_or_default();
    let title = str_at(entry, &["title"]).unwrap_or_else(|| {
        if query.is_empty() {
            format!("Track {}", rank + 1)
        } else {
            query.to_string()
        }
    });
    if id.is_empty() && str_at(entry, &["url"]).is_none() {
        return None;
    }

    let channel = str_at(entry, &["uploader"])
        .or_else(|| str_at(entry, &["channel"]))
        .or_else(|| str_at(entry, &["artist"]))
        .unwrap_or_else(|| "Unknown Artist".to_string());
    let duration_seconds = entry
        .get("duration")
        .and_then(Value::as_f64)
        .map(|d| d.max(0.0) as u32)
        .unwrap_or(0);
    let url = str_at(entry, &["url"])
        .filter(|u| u.starts_with("http"))
        .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}"));
    let thumbnail_url = str_at(entry, &["thumbnail"])
        .or_else(|| {
            entry
                .get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|arr| arr.last())
                .and_then(|t| t.get("url"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
        })
        .unwrap_or_else(|| {
            if id.is_empty() {
                String::new()
            } else {
                format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")
            }
        });

    let confidence = if fixed_confidence > 0 {
        fixed_confidence
    } else {
        calculate_confidence(query, &title, &channel, rank)
    };

    Some(SearchResultItem {
        video_id: id,
        title,
        channel,
        duration: format_duration(duration_seconds),
        duration_seconds,
        thumbnail_url,
        url,
        confidence,
        duplicate_of_at: None,
    })
}

fn parse_yt_music_item(item: &Value, query: &str, rank: usize) -> Option<SearchResultItem> {
    let video_id = str_at(
        item,
        &[
            "overlay",
            "musicItemThumbnailOverlayRenderer",
            "content",
            "musicPlayButtonRenderer",
            "playNavigationEndpoint",
            "watchEndpoint",
            "videoId",
        ],
    )
    .or_else(|| str_at(item, &["navigationEndpoint", "watchEndpoint", "videoId"]))
    .or_else(|| {
        item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
    })
    .filter(|id| !id.is_empty())?;

    let title = item
        .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
        .and_then(Value::as_str)
        .unwrap_or(query)
        .to_string();

    let mut artist = "YouTube Music".to_string();
    let mut duration = "Auto".to_string();
    let mut duration_seconds = 0u32;

    if let Some(runs) = item
        .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")
        .and_then(Value::as_array)
    {
        let texts: Vec<&str> = runs
            .iter()
            .filter_map(|r| r.get("text").and_then(Value::as_str))
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "•")
            .collect();
        if let Some(first) = texts.first() {
            artist = (*first).to_string();
        }
        if let Some(last) = texts.last() {
            if let Some(secs) = parse_duration_str(last) {
                duration = (*last).to_string();
                duration_seconds = secs;
            }
        }
    }

    let thumbnail_url = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"));

    Some(SearchResultItem {
        confidence: calculate_confidence(query, &title, &artist, rank),
        url: format!("https://music.youtube.com/watch?v={video_id}"),
        video_id,
        title,
        channel: artist,
        duration,
        duration_seconds,
        thumbnail_url,
        duplicate_of_at: None,
    })
}

fn parse_yt_web_search_json(root: &Value, query: &str, count: usize) -> Vec<SearchResultItem> {
    let Some(sections) = root
        .pointer(
            "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
        )
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut results = Vec::new();
    for section in sections {
        let Some(items) = section
            .pointer("/itemSectionRenderer/contents")
            .and_then(Value::as_array)
        else {
            continue;
        };

        for entry in items {
            if results.len() >= count {
                return results;
            }
            let Some(video) = entry.get("videoRenderer") else {
                continue;
            };
            let Some(video_id) = str_at(video, &["videoId"]).filter(|s| !s.is_empty()) else {
                continue;
            };

            let title = video
                .pointer("/title/runs/0/text")
                .or_else(|| video.pointer("/title/simpleText"))
                .and_then(Value::as_str)
                .unwrap_or(query)
                .to_string();

            let channel = video
                .pointer("/longBylineText/runs/0/text")
                .or_else(|| video.pointer("/ownerText/runs/0/text"))
                .or_else(|| video.pointer("/shortBylineText/runs/0/text"))
                .and_then(Value::as_str)
                .unwrap_or("YouTube")
                .to_string();

            let duration = video
                .pointer("/lengthText/simpleText")
                .and_then(Value::as_str)
                .unwrap_or("Auto")
                .to_string();
            let duration_seconds = parse_duration_str(&duration).unwrap_or(0);

            results.push(SearchResultItem {
                confidence: calculate_confidence(query, &title, &channel, results.len()),
                thumbnail_url: format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"),
                url: format!("https://www.youtube.com/watch?v={video_id}"),
                video_id,
                title,
                channel,
                duration,
                duration_seconds,
                duplicate_of_at: None,
            });
        }
    }
    results
}

fn str_at(val: &Value, path: &[&str]) -> Option<String> {
    let mut cur = val;
    for key in path {
        cur = cur.get(*key)?;
    }
    cur.as_str().map(ToOwned::to_owned)
}

pub fn extract_youtube_video_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    static ID_RE: OnceLock<Regex> = OnceLock::new();
    let id_re = ID_RE.get_or_init(|| Regex::new(r"^[a-zA-Z0-9_-]{11}$").unwrap());
    if id_re.is_match(trimmed) {
        return Some(trimmed.to_string());
    }

    static URL_RE: OnceLock<Regex> = OnceLock::new();
    let url_re = URL_RE.get_or_init(|| {
        Regex::new(r"(?:https?://)?(?:[a-zA-Z0-9-]+\.)?(?:youtube\.com/(?:watch\?.*v=|shorts/|embed/|v/)|youtu\.be/)([a-zA-Z0-9_-]{11})").unwrap()
    });
    if let Some(cap) = url_re.captures(trimmed) {
        return Some(cap[1].to_string());
    }

    static V_RE: OnceLock<Regex> = OnceLock::new();
    let v_re = V_RE.get_or_init(|| Regex::new(r"v=([a-zA-Z0-9_-]{11})").unwrap());
    v_re.captures(trimmed).map(|c| c[1].to_string())
}

pub fn is_youtube_url(input: &str) -> bool {
    let lower = input.trim().to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && (lower.contains("youtube.com") || lower.contains("youtu.be"))
}

pub fn is_playlist_url(input: &str) -> bool {
    if !is_youtube_url(input) {
        return false;
    }
    let lower = input.trim().to_ascii_lowercase();
    lower.contains("/playlist?")
        || (lower.contains("list=") && extract_youtube_video_id(input).is_none())
}

pub fn calculate_confidence(query: &str, title: &str, channel: &str, rank: usize) -> u8 {
    static WORD_SPLIT: OnceLock<Regex> = OnceLock::new();
    let re = WORD_SPLIT.get_or_init(|| Regex::new(r"[^a-zA-Z0-9]+").unwrap());

    let q_lower = query.to_ascii_lowercase();
    let q_words: Vec<&str> = re.split(&q_lower).filter(|w| !w.is_empty()).collect();
    let title_lower = title.to_ascii_lowercase();
    let channel_lower = channel.to_ascii_lowercase();

    let matched = q_words
        .iter()
        .filter(|w| title_lower.contains(**w) || channel_lower.contains(**w))
        .count();

    let base: i32 = if q_words.is_empty() {
        75
    } else {
        ((matched as f32 / q_words.len() as f32) * 50.0) as i32 + 45
    };
    let penalty = (rank as i32) * 4;
    (base - penalty).clamp(40, 99) as u8
}

pub fn parse_duration_str(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let nums: Vec<u32> = parts
        .iter()
        .map(|p| p.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    match nums.as_slice() {
        [m, s] if *s < 60 => Some(m * 60 + s),
        [h, m, s] if *m < 60 && *s < 60 => Some(h * 3600 + m * 60 + s),
        _ => None,
    }
}

pub fn format_duration(seconds: u32) -> String {
    if seconds == 0 {
        return "--:--".into();
    }
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn derive_artist(title: &str, channel: &str) -> String {
    let trimmed_channel = channel.trim();
    if !trimmed_channel.is_empty() && !trimmed_channel.eq_ignore_ascii_case("YouTube") {
        return trimmed_channel.to_string();
    }
    if let Some((artist, _)) = title.split_once(" - ") {
        let a = artist.trim();
        if !a.is_empty() {
            return a.to_string();
        }
    }
    "Unknown Artist".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_video_ids_across_url_variants() {
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=12s")
                .as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/dQw4w9WgXcQ?si=abc").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_youtube_video_id("dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert!(extract_youtube_video_id("blinding lights weeknd").is_none());
    }

    #[test]
    fn detects_playlist_urls() {
        assert!(is_playlist_url(
            "https://music.youtube.com/playlist?list=OLAK5uy_abc123"
        ));
        assert!(is_playlist_url(
            "https://www.youtube.com/playlist?list=PLxyz123"
        ));
        assert!(!is_playlist_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        ));
    }

    #[test]
    fn parses_and_formats_durations() {
        assert_eq!(parse_duration_str("3:45"), Some(225));
        assert_eq!(parse_duration_str("1:02:03"), Some(3723));
        assert_eq!(parse_duration_str("bad"), None);
        assert_eq!(format_duration(225), "3:45");
        assert_eq!(format_duration(3723), "1:02:03");
    }
}
