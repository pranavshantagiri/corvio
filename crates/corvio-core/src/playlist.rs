//! Reading and writing playlists as M3U files, which other players use too.

use std::path::{Path, PathBuf};

/// The songs of an M3U or M3U8 file. Paths may be relative to the file;
/// web addresses are left out.
pub fn read(file: &Path) -> std::io::Result<Vec<PathBuf>> {
    let bytes = std::fs::read(file)?;
    let dir = file.parent().unwrap_or(Path::new(""));
    Ok(parse(&bytes, dir))
}

fn parse(bytes: &[u8], dir: &Path) -> Vec<PathBuf> {
    // Old files hold the letters of one country's Windows; most often these.
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        Err(_) => bytes.iter().map(|b| *b as char).collect(),
    };
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains("://"))
        .map(|l| {
            let l = l.replace('\\', std::path::MAIN_SEPARATOR_STR);
            dir.join(l)
        })
        .collect()
}

/// `songs`: path, "Artist - Title" and seconds. Paths below the playlist's own
/// folder are written relative to it, so the folder can be moved.
pub fn write(file: &Path, songs: &[(PathBuf, String, f64)]) -> std::io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new(""));
    let mut out = String::from("#EXTM3U\r\n");
    for (path, name, secs) in songs {
        let name = name.replace(['\r', '\n'], " ");
        let path = path.strip_prefix(dir).unwrap_or(path);
        out += &format!("#EXTINF:{:.0},{name}\r\n{}\r\n", secs, path.display());
    }
    // The mark at the start tells old players that this is UTF-8.
    std::fs::write(file, format!("\u{feff}{out}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_lists_can_be_read() {
        let dir = std::env::temp_dir().join(format!("corvio_m3u_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("list.m3u8");
        let songs = [
            dir.join("Été").join("a.mp3"),
            std::env::temp_dir().join("b.mp3"),
        ];
        let with = songs.clone().map(|p| (p, "X - Y\nZ".to_string(), 61.4));
        write(&file, &with).unwrap();
        assert_eq!(read(&file).unwrap(), songs);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("#EXTINF:61,X - Y Z\r\nÉté"), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_what_other_players_write() {
        let got = parse(
            b"#EXTM3U\n#EXTINF:1,x\nsub\\Caf\xe9.mp3\r\n\nhttp://a/b\n",
            Path::new("m"),
        );
        assert_eq!(got, [Path::new("m").join("sub").join("Café.mp3")]);
    }
}
