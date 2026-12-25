//! Background MPRIS media watcher.
//!
//! Polls the user D-Bus session (`busctl`, with a `playerctl` fallback) and
//! sets an atomic flag whenever a *video-capable* player (browser, VLC, mpv, ...)
//! reports `PlaybackStatus = Playing`. Pure-audio players and audio-only
//! sites (music streaming) are ignored so cats only "watch" actual videos.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(2500);

/// MPRIS names of pure-audio players that must never trigger video watching.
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
];

/// MPRIS names of browsers and video-capable players.
const VIDEO_CAPABLE_PLAYERS: &[&str] = &[
    "chromium",
    "chrome",
    "firefox",
    "brave",
    "edge",
    "vivaldi",
    "opera",
    "zen",
    "librewolf",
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

/// URLs (from `xesam:url` metadata) that are audio-only streaming sites.
const AUDIO_ONLY_URLS: &[&str] = &["music.youtube.com", "open.spotify.com", "soundcloud.com"];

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

/// Returns `(player_name_lowercase, metadata_lowercase)` for every player that is currently Playing.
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
            result.push((name.to_ascii_lowercase(), metadata.to_ascii_lowercase()));
        }
    } else if let Some(names) = run("playerctl", &["-l"]) {
        for name in names.lines().map(str::trim).filter(|n| !n.is_empty()) {
            let Some(status) = run("playerctl", &["-p", name, "status"]) else {
                continue;
            };
            if status.trim() != "Playing" {
                continue;
            }
            let url = run("playerctl", &["-p", name, "metadata", "xesam:url"]).unwrap_or_default();
            result.push((name.to_ascii_lowercase(), url.to_ascii_lowercase()));
        }
    }

    result
}

fn is_video_player(name: &str, metadata: &str) -> bool {
    if AUDIO_ONLY_PLAYERS.iter().any(|p| name.contains(p)) {
        return false;
    }
    if !VIDEO_CAPABLE_PLAYERS.iter().any(|p| name.contains(p)) {
        return false;
    }
    !AUDIO_ONLY_URLS.iter().any(|u| metadata.contains(u))
}

/// Spawn the polling thread and return the shared "is watching video" flag.
pub fn start_media_watcher() -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    let thread_flag = Arc::clone(&flag);

    thread::spawn(move || {
        let use_busctl = have("busctl");
        let use_playerctl = !use_busctl && have("playerctl");
        if !use_busctl && !use_playerctl {
            return;
        }
        loop {
            let watching = playing_players(use_busctl)
                .iter()
                .any(|(name, meta)| is_video_player(name, meta));
            thread_flag.store(watching, Ordering::Relaxed);
            thread::sleep(POLL_INTERVAL);
        }
    });

    flag
}
