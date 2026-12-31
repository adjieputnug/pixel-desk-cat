//! Background MPRIS media watcher distinguishing Video vs Music playback.
//!
//! Polls the user D-Bus session (`busctl`, with a `playerctl` fallback) and
//! updates a shared `MediaState` containing `MediaActivity` (`None`, `Video`,
//! or `Music`) and the currently playing cleaned `title`.
//! Also detects music played on regular YouTube in browsers via MPRIS metadata
//! (`xesam:title`, `xesam:artist`, `xesam:album`, and `xesam:url`).

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum MediaActivity {
    #[default]
    None = 0,
    Video = 1,
    Music = 2,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaState {
    pub activity: MediaActivity,
    pub title: String,
}

/// Dedicated pure-audio music players.
const AUDIO_ONLY_PLAYERS: &[&str] = &[
    "spotify",
    "rhythmbox",
    "audacious",
    "clementine",
    "strawberry",
    "elisa",
    "lollypop",
    "cmus",
    "mpd",
    "amberol",
    "g4music",
    "tidal",
    "deezer",
];

/// Dedicated video players.
const VIDEO_PLAYERS: &[&str] = &[
    "vlc",
    "mpv",
    "haruna",
    "celluloid",
    "totem",
    "smplayer",
    "kodi",
    "clapper",
    "showtime",
    "jellyfin",
    "plex",
    "stremio",
    "freetube",
];

/// Browsers that can play either videos or music (e.g. regular YouTube).
const BROWSER_PLAYERS: &[&str] = &[
    "chromium",
    "chrome",
    "firefox",
    "brave",
    "edge",
    "vivaldi",
    "opera",
    "zen",
    "librewolf",
];

/// Audio-only streaming URLs.
const AUDIO_ONLY_URLS: &[&str] = &[
    "music.youtube.com",
    "open.spotify.com",
    "soundcloud.com",
    "bandcamp.com",
    "tidal.com",
    "deezer.com",
];

/// Keywords in title/artist indicating music (including regular YouTube music uploads).
const MUSIC_KEYWORDS: &[&str] = &[
    "official music video",
    "music video",
    "official audio",
    "official video",
    "lyric",
    "lirik",
    "remix",
    "re-edit",
    "special edit",
    "extended mix",
    "radio edit",
    "club mix",
    "dj mix",
    "mashup",
    "acoustic",
    "unplugged",
    "instrumental",
    "karaoke",
    "cover",
    "feat.",
    "ft.",
    "soundtrack",
    "ost",
    "lofi",
    "lo-fi",
    "beats to",
    "playlist",
    "mixtape",
    "full album",
    "live session",
    "tiny desk",
    "boiler room",
    "vevo",
    " - topic",
];

/// Strong non-music video keywords so `"Topic - Tutorial"` stays Video.
const NON_MUSIC_KEYWORDS: &[&str] = &[
    "tutorial",
    "review",
    "unboxing",
    "gameplay",
    "walkthrough",
    "podcast",
    "episode",
    "vlog",
    "news",
    "trailer",
    "reaction",
    "explained",
    "how to",
    "course",
    "lecture",
    "interview",
    "documentary",
    "highlights",
];

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn have(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success() || !o.stdout.is_empty() || !o.stderr.is_empty())
        .unwrap_or(false)
}

/// Extract the quoted string value following an MPRIS `busctl` key like `"xesam:title" s "..."`.
/// Properly decodes C-style octal UTF-8 escapes (`\345\220\233` -> `君`) emitted by `busctl`.
fn extract_busctl_str(meta: &str, key: &str) -> String {
    let needle = format!("\"{key}\"");
    let Some(pos) = meta.find(&needle) else {
        return String::new();
    };
    let rest = &meta[pos + needle.len()..];
    // Find first quoted value after type marker (`s "..."` or `as 1 "..."`)
    let Some(q1) = rest.find('"') else {
        return String::new();
    };
    let raw = rest[q1 + 1..].as_bytes();
    let mut bytes: Vec<u8> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b == b'"' {
            break;
        }
        if b == b'\\' && i + 1 < raw.len() {
            let next = raw[i + 1];
            match next {
                b'\\' | b'"' | b'\'' => {
                    bytes.push(next);
                    i += 2;
                }
                b'n' => {
                    bytes.push(b'\n');
                    i += 2;
                }
                b'r' => {
                    bytes.push(b'\r');
                    i += 2;
                }
                b't' => {
                    bytes.push(b'\t');
                    i += 2;
                }
                b'0'..=b'7' => {
                    // Decode up to 3 octal digits into a raw byte
                    let mut val: u16 = 0;
                    let mut count = 0;
                    while count < 3 && i + 1 + count < raw.len() {
                        let d = raw[i + 1 + count];
                        if (b'0'..=b'7').contains(&d) {
                            val = val * 8 + (d - b'0') as u16;
                            count += 1;
                        } else {
                            break;
                        }
                    }
                    bytes.push((val & 0xFF) as u8);
                    i += 1 + count;
                }
                b'x' if i + 3 < raw.len() => {
                    let hi = (raw[i + 2] as char).to_digit(16);
                    let lo = (raw[i + 3] as char).to_digit(16);
                    if let (Some(h), Some(l)) = (hi, lo) {
                        bytes.push(((h << 4) | l) as u8);
                        i += 4;
                    } else {
                        bytes.push(next);
                        i += 2;
                    }
                }
                _ => {
                    bytes.push(next);
                    i += 2;
                }
            }
        } else {
            bytes.push(b);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Strip noisy browser/player suffixes and normalize whitespace for bubble display.
pub fn clean_media_title(raw: &str) -> String {
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut trimmed = normalized.as_str();
    for suffix in [
        " - YouTube Music",
        " - YouTube",
        " | YouTube",
        " — YouTube",
    ] {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            trimmed = prefix.trim();
        }
    }
    trimmed.to_string()
}

/// Extract and clean `xesam:title` from MPRIS metadata.
pub fn extract_player_title(metadata: &str) -> String {
    let raw = extract_busctl_str(metadata, "xesam:title");
    clean_media_title(&raw)
}

pub fn classify_player(name: &str, metadata: &str) -> MediaActivity {
    let name_l = name.to_ascii_lowercase();
    let meta_l = metadata.to_ascii_lowercase();

    if AUDIO_ONLY_PLAYERS.iter().any(|p| name_l.contains(p)) {
        return MediaActivity::Music;
    }
    if AUDIO_ONLY_URLS.iter().any(|u| meta_l.contains(u)) {
        return MediaActivity::Music;
    }
    if VIDEO_PLAYERS.iter().any(|p| name_l.contains(p)) {
        return MediaActivity::Video;
    }
    if BROWSER_PLAYERS.iter().any(|p| name_l.contains(p)) {
        let title = extract_busctl_str(metadata, "xesam:title").to_ascii_lowercase();
        let artist = extract_busctl_str(metadata, "xesam:artist").to_ascii_lowercase();
        let album = extract_busctl_str(metadata, "xesam:album").to_ascii_lowercase();
        // Fallback combined haystack if metadata came from playerctl plain lines
        let combined = if title.is_empty() && artist.is_empty() {
            meta_l.clone()
        } else {
            format!("{title} {artist}")
        };

        if !album.trim().is_empty() {
            return MediaActivity::Music;
        }
        if MUSIC_KEYWORDS.iter().any(|kw| combined.contains(kw)) {
            return MediaActivity::Music;
        }
        let has_dash_song_pattern = if title.is_empty() {
            meta_l.contains(" - ")
        } else {
            title.contains(" - ")
        };
        if has_dash_song_pattern && !NON_MUSIC_KEYWORDS.iter().any(|kw| combined.contains(kw)) {
            return MediaActivity::Music;
        }
        return MediaActivity::Video;
    }

    MediaActivity::None
}

fn playing_players(use_busctl: bool) -> Vec<(String, String)> {
    let mut result = Vec::new();

    if use_busctl {
        let Some(list) = run("busctl", &["--user", "list", "--no-legend", "--no-pager"]) else {
            return result;
        };
        for line in list.lines() {
            let Some(name) = line.split_whitespace().next() else {
                continue;
            };
            if !name.starts_with("org.mpris.MediaPlayer2.") {
                continue;
            }
            let Some(status) = run(
                "busctl",
                &[
                    "--user",
                    "get-property",
                    name,
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                    "PlaybackStatus",
                ],
            ) else {
                continue;
            };
            if !status.contains("Playing") {
                continue;
            }
            let metadata = run(
                "busctl",
                &[
                    "--user",
                    "get-property",
                    name,
                    "/org/mpris/MediaPlayer2",
                    "org.mpris.MediaPlayer2.Player",
                    "Metadata",
                ],
            )
            .unwrap_or_default();
            result.push((name.to_string(), metadata));
        }
    } else if let Some(names) = run("playerctl", &["-l"]) {
        for name in names.lines().map(str::trim).filter(|n| !n.is_empty()) {
            let Some(status) = run("playerctl", &["-p", name, "status"]) else {
                continue;
            };
            if status.trim() != "Playing" {
                continue;
            }
            let title = run("playerctl", &["-p", name, "metadata", "xesam:title"]).unwrap_or_default();
            let artist = run("playerctl", &["-p", name, "metadata", "xesam:artist"]).unwrap_or_default();
            let album = run("playerctl", &["-p", name, "metadata", "xesam:album"]).unwrap_or_default();
            let url = run("playerctl", &["-p", name, "metadata", "xesam:url"]).unwrap_or_default();
            let meta = format!(
                "\"xesam:title\" s \"{}\" \"xesam:artist\" as 1 \"{}\" \"xesam:album\" s \"{}\" \"xesam:url\" s \"{}\"",
                title.trim(),
                artist.trim(),
                album.trim(),
                url.trim()
            );
            result.push((name.to_string(), meta));
        }
    }

    result
}

/// Spawn the MPRIS polling thread and return the shared `MediaState`.
pub fn start_media_watcher() -> Arc<Mutex<MediaState>> {
    let state = Arc::new(Mutex::new(MediaState::default()));
    let thread_state = Arc::clone(&state);

    thread::spawn(move || {
        let use_busctl = have("busctl");
        let use_playerctl = !use_busctl && have("playerctl");
        if !use_busctl && !use_playerctl {
            return;
        }
        loop {
            let mut next_state = MediaState::default();
            for (name, meta) in playing_players(use_busctl) {
                let kind = classify_player(&name, &meta);
                if kind == MediaActivity::Music {
                    next_state = MediaState {
                        activity: MediaActivity::Music,
                        title: extract_player_title(&meta),
                    };
                    break;
                }
                if kind == MediaActivity::Video && next_state.activity == MediaActivity::None {
                    next_state = MediaState {
                        activity: MediaActivity::Video,
                        title: extract_player_title(&meta),
                    };
                }
            }
            if let Ok(mut guard) = thread_state.lock() {
                *guard = next_state;
            }
            thread::sleep(POLL_INTERVAL);
        }
    });

    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_regular_youtube_music_edit() {
        let meta = r#"a{sv} 6 "mpris:length" x 382981000 "xesam:album" s "" "xesam:artist" as 1 "Tony Mendes" "xesam:title" s "Chic - I Want Your Love (Shane D Special Edit - Tony Mendes Video Re-Edit)""#;
        assert_eq!(
            classify_player("org.mpris.MediaPlayer2.chromium.instance2", meta),
            MediaActivity::Music
        );
    }

    #[test]
    fn detects_tutorial_as_video() {
        let meta = r#"a{sv} 3 "xesam:album" s "" "xesam:artist" as 1 "CodeChannel" "xesam:title" s "Rust Ownership Tutorial - Complete Guide""#;
        assert_eq!(
            classify_player("org.mpris.MediaPlayer2.chromium.instance2", meta),
            MediaActivity::Video
        );
    }

    #[test]
    fn detects_spotify_and_vlc() {
        assert_eq!(
            classify_player("org.mpris.MediaPlayer2.spotify", ""),
            MediaActivity::Music
        );
        assert_eq!(
            classify_player("org.mpris.MediaPlayer2.vlc", ""),
            MediaActivity::Video
        );
    }

    #[test]
    fn extracts_and_cleans_media_title() {
        let meta = r#"a{sv} 2 "xesam:artist" as 1 "Channel" "xesam:title" s "Lofi   Beats  to Relax - YouTube""#;
        assert_eq!(extract_player_title(meta), "Lofi Beats to Relax");
        assert_eq!(clean_media_title("My   Track - YouTube Music"), "My Track");
    }

    #[test]
    fn decodes_busctl_octal_utf8_japanese_title() {
        let meta = r#"a{sv} 1 "xesam:title" s "\345\220\233\343\201\256\345\211\215\343\201\252\343\202\211 (With You)""#;
        assert_eq!(extract_player_title(meta), "君の前なら (With You)");
    }
}
