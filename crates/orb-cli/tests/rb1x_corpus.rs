//! The generated ReBirth 1.x songs (`tests/songs/rb1x`, task-388) against the original: `orb
//! render` of each, at the entry's idle blocks, must write the WAV of rbhost's render (the set
//! `rb1x` of `tests/refs/manifest.json`, FLAC references). No external input.

mod common;

use std::process::Command;

use common::root;
use serde_json::Value;
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

#[test]
fn generated_1x_songs_render_as_the_original() {
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root().join("tests/refs/manifest.json")).unwrap())
            .unwrap();
    let entries = manifest["rb1x"].as_object().unwrap();
    // every committed song has a reference
    let songs = std::fs::read_dir(root().join("tests/songs/rb1x/songs")).unwrap();
    assert_eq!(songs.count(), entries.len());

    let tmp = tempfile::tempdir().unwrap();
    let mut differ = Vec::new();
    for (name, e) in entries {
        let song = root().join(e["song"].as_str().unwrap());
        let data = std::fs::read(&song).unwrap();
        assert!(rbs::rb1x::is_1x(&data), "{name}: not a 1.x song");
        assert_eq!(
            hex(&data),
            e["song_sha256"].as_str().unwrap(),
            "{name}: the song changed since its reference was captured"
        );
        let wav = tmp.path().join(format!("{name}.wav"));
        let o = Command::new(env!("CARGO_BIN_EXE_orb"))
            .arg("render")
            .arg(&song)
            .arg("-o")
            .arg(&wav)
            .args(["--idle-blocks", &e["idle_blocks"].to_string()])
            .env_remove("ORB_MOD_DIR")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        if hex(&std::fs::read(&wav).unwrap()) != e["wav_sha256"].as_str().unwrap() {
            differ.push(name.as_str());
        }
    }
    assert!(
        differ.is_empty(),
        "{differ:?} differ from their references; the first difference: orb compare --manifest \
         tests/refs/manifest.json --set rb1x"
    );
}

/// The `parse` song's information is longer than the three fields: each is cut at its length
/// (40, 200 and 100 bytes).
#[test]
fn generated_1x_song_information_is_cut_at_the_field_lengths() {
    let o = Command::new(env!("CARGO_BIN_EXE_orb"))
        .args(["info", "--json"])
        .arg(root().join("tests/songs/rb1x/songs/parse.rbs"))
        .env_remove("ORB_MOD_DIR")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["title"], "T".repeat(40));
    assert_eq!(v["text"], "x".repeat(200));
    assert_eq!(v["web_page"], "w".repeat(100));
}
