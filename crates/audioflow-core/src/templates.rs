use crate::platform::sanitize_filename;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct TemplateContext {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub year: String,
    pub track_number: String,
    pub playlist_title: String,
    pub playlist_index: Option<u32>,
    pub format: String,
    pub video_id: String,
}

impl TemplateContext {
    pub fn sample(format: &str) -> Self {
        Self {
            artist: "The Weeknd".into(),
            title: "Blinding Lights".into(),
            album: "After Hours".into(),
            year: "2020".into(),
            track_number: "09".into(),
            playlist_title: "Synthwave Favorites".into(),
            playlist_index: Some(1),
            format: format.to_string(),
            video_id: "4NRXx6U8ABQ".into(),
        }
    }
}

/// Renders tokenized subfolder & filename templates into sanitized OS path components.
pub fn render_target_components(
    subfolder_template: &str,
    filename_template: &str,
    explicit_subfolder: Option<&str>,
    ctx: &TemplateContext,
) -> (Vec<String>, String) {
    let mut folders: Vec<String> = Vec::new();

    if let Some(sub) = explicit_subfolder.filter(|s| !s.trim().is_empty()) {
        for seg in sub.split(['/', '\\']) {
            let trimmed = seg.trim();
            if !trimmed.is_empty() {
                folders.push(sanitize_filename(trimmed));
            }
        }
    } else if !subfolder_template.trim().is_empty() {
        let rendered_sub = substitute_tokens(subfolder_template, ctx);
        for seg in rendered_sub.split(['/', '\\']) {
            let clean = clean_orphan_separators(seg);
            if !clean.is_empty() {
                folders.push(sanitize_filename(&clean));
            }
        }
    }

    let raw_file = if filename_template.trim().is_empty() {
        "{artist} - {title}"
    } else {
        filename_template
    };

    let rendered = substitute_tokens(raw_file, ctx);
    let parts: Vec<&str> = rendered
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    let stem = if parts.len() > 1 {
        for dir_part in &parts[..parts.len() - 1] {
            let clean = clean_orphan_separators(dir_part);
            if !clean.is_empty() {
                folders.push(sanitize_filename(&clean));
            }
        }
        clean_orphan_separators(parts[parts.len() - 1])
    } else {
        clean_orphan_separators(&rendered)
    };

    let safe_stem = if stem.is_empty() {
        sanitize_filename(&ctx.title)
    } else {
        sanitize_filename(&stem)
    };

    (folders, safe_stem)
}

pub fn render_target_path(
    base_dir: &Path,
    subfolder_template: &str,
    filename_template: &str,
    explicit_subfolder: Option<&str>,
    ctx: &TemplateContext,
    ext: &str,
) -> PathBuf {
    let (folders, stem) = render_target_components(
        subfolder_template,
        filename_template,
        explicit_subfolder,
        ctx,
    );
    let mut dir = base_dir.to_path_buf();
    for seg in folders {
        dir = dir.join(seg);
    }
    let clean_ext = ext.trim_start_matches('.').to_ascii_lowercase();
    dir.join(format!("{stem}.{clean_ext}"))
}

fn substitute_tokens(template: &str, ctx: &TemplateContext) -> String {
    let playlist_idx = ctx
        .playlist_index
        .map(|n| format!("{n:02}"))
        .unwrap_or_default();

    let mut out = template.to_string();
    let pairs = [
        ("{artist}", ctx.artist.as_str()),
        ("{title}", ctx.title.as_str()),
        ("{album}", ctx.album.as_str()),
        ("{year}", ctx.year.as_str()),
        ("{track_number}", ctx.track_number.as_str()),
        ("{playlist_title}", ctx.playlist_title.as_str()),
        ("{playlist_index}", playlist_idx.as_str()),
        ("{format}", ctx.format.as_str()),
        ("{video_id}", ctx.video_id.as_str()),
    ];
    for (token, val) in pairs {
        out = out.replace(token, val.trim());
    }
    out
}

fn clean_orphan_separators(input: &str) -> String {
    let collapsed = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = collapsed.trim().to_string();
    loop {
        let next = s
            .trim_start_matches(['-', '_', '·', ' '])
            .trim_end_matches(['-', '_', '·', ' '])
            .replace(" - - ", " - ")
            .trim()
            .to_string();
        if next == s {
            break;
        }
        s = next;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_tokenized_paths_and_collapses_empty_tokens() {
        let ctx = TemplateContext {
            artist: "Daft Punk".into(),
            title: "Instant Crush".into(),
            playlist_title: "Night Drive: Vol 1".into(),
            playlist_index: Some(3),
            format: "flac".into(),
            video_id: "a5uQMwRMHcs".into(),
            ..Default::default()
        };

        let path = render_target_path(
            Path::new("/music"),
            "{playlist_title}",
            "{track_number} - {playlist_index} - {artist} - {title}",
            None,
            &ctx,
            "flac",
        );
        assert_eq!(
            path,
            PathBuf::from("/music/Night Drive_ Vol 1/03 - Daft Punk - Instant Crush.flac")
        );
    }

    #[test]
    fn avoids_artist_duplication_with_explicit_subfolder() {
        let ctx = TemplateContext::sample("mp3");
        let path = render_target_path(
            Path::new("/music"),
            "{playlist_title}",
            "{artist} - {title}",
            Some("My Mix"),
            &ctx,
            "mp3",
        );
        assert_eq!(
            path,
            PathBuf::from("/music/My Mix/The Weeknd - Blinding Lights.mp3")
        );
    }
}
