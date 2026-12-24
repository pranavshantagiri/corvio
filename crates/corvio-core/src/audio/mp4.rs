//! How much silence the encoder added to an M4A file. It is noted in the file,
//! but Symphonia does not read it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Seconds to leave out at the start, and seconds of music after that if the
/// file tells.
pub fn silence(path: &Path) -> Option<(f64, Option<f64>)> {
    read(&index(&mut File::open(path).ok()?)?)
}

/// The part of the file that describes the rest.
fn index(f: &mut File) -> Option<Vec<u8>> {
    let mut at = 0u64;
    loop {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0; 16];
        f.read_exact(&mut head[..8]).ok()?;
        let (mut size, mut skip) = (number(&head[..4]), 8);
        if size == 1 {
            f.read_exact(&mut head[8..]).ok()?;
            (size, skip) = (number(&head[8..]), 16);
        }
        if &head[4..8] == b"moov" {
            // Pictures are in here as well.
            let n = size.checked_sub(skip).filter(|n| *n < 1 << 26)?;
            let mut all = Vec::new();
            f.take(n).read_to_end(&mut all).ok()?;
            return Some(all);
        }
        at = at.checked_add(size).filter(|_| size >= skip)?;
    }
}

fn number(x: &[u8]) -> u64 {
    x.iter().fold(0, |n, b| n << 8 | *b as u64)
}

fn boxes(mut x: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = number(x.get(..4)?) as usize;
        let (this, rest) = (x.get(8..size)?, &x[size..]);
        let name = &x[4..8];
        x = rest;
        Some((name, this))
    })
}

/// The box at this path of names.
fn find<'a>(x: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(x, |x, name| {
        boxes(x).find(|b| b.0 == name.as_slice()).map(|b| b.1)
    })
}

/// Ticks per second, from a `mvhd` or `mdhd`.
fn ticks(x: &[u8]) -> Option<f64> {
    let at = if *x.first()? == 1 { 20 } else { 12 };
    let n = number(x.get(at..at + 4)?);
    (n > 0).then_some(n as f64)
}

fn read(moov: &[u8]) -> Option<(f64, Option<f64>)> {
    let sound =
        |t: &&[u8]| find(t, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)) == Some(b"soun");
    let mut tracks = boxes(moov).filter(|b| b.0 == b"trak").map(|b| b.1);
    let track = tracks.find(sound)?;
    let rate = ticks(find(track, &[b"mdia", b"mdhd"])?)?;
    itunes(moov, rate).or_else(|| {
        let all = ticks(find(moov, &[b"mvhd"])?)?;
        let list = find(track, &[b"edts", b"elst"])?;
        let wide = if *list.first()? == 1 { 8 } else { 4 };
        // One that joins several pieces is not about silence.
        if number(list.get(4..8)?) != 1 {
            return None;
        }
        let long = number(list.get(8..8 + wide)?);
        let from = number(list.get(8 + wide..8 + 2 * wide)?);
        let known = (long > 0).then_some(long as f64 / all);
        Some((from as f64 / rate, known))
    })
}

/// iTunes notes it in words: " 00000000 00000840 000001CA 00000000003F31F6".
fn itunes(moov: &[u8], rate: f64) -> Option<(f64, Option<f64>)> {
    let at = moov.windows(8).position(|w| w == b"iTunSMPB")? + 8;
    let text = moov.get(at..(at + 200).min(moov.len()))?;
    // Behind it is the box with the text: its size, "data", 8 bytes.
    let start = text.windows(4).position(|w| w == b"data")? + 12;
    let text = text.get(start..)?;
    let text = text
        .split(|b| !b.is_ascii_hexdigit() && *b != b' ')
        .next()?;
    let mut parts = std::str::from_utf8(text).ok()?.split_whitespace().skip(1);
    let mut next = || u64::from_str_radix(parts.next()?, 16).ok();
    let (lead, _, long) = (next()?, next()?, next()?);
    Some((lead as f64 / rate, (long > 0).then_some(long as f64 / rate)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(name: &[u8; 4], inner: &[&[u8]]) -> Vec<u8> {
        let inner = inner.concat();
        let mut x = (inner.len() as u32 + 8).to_be_bytes().to_vec();
        x.extend(name);
        x.extend(inner);
        x
    }

    fn file(edits: u32, more: &[u8]) -> Vec<u8> {
        let clock = |rate: u32| [&[0; 12][..], &rate.to_be_bytes(), &[0; 4]].concat();
        let edit = [
            [0; 4],
            edits.to_be_bytes(),
            3000u32.to_be_bytes(),
            1024u32.to_be_bytes(),
        ];
        let handler = |k: &[u8; 4]| pack(b"hdlr", &[&[0; 8], k]);
        let movie = pack(b"mvhd", &[&clock(1000)]);
        let video = pack(b"trak", &[&pack(b"mdia", &[&handler(b"vide")])]);
        let media = pack(
            b"mdia",
            &[&pack(b"mdhd", &[&clock(44_100)]), &handler(b"soun")],
        );
        let list = pack(b"edts", &[&pack(b"elst", &[&edit.concat()])]);
        [movie, video, pack(b"trak", &[&list, &media]), more.to_vec()].concat()
    }

    #[test]
    fn the_silence_is_read_from_either_note() {
        assert_eq!(read(&file(1, &[])), Some((1024.0 / 44_100.0, Some(3.0))));
        assert_eq!(read(&file(2, &[])), None);
        let text = b" 00000000 00000840 000001CA 0000000000015888 00000000";
        let data = pack(b"data", &[&[0; 8], text]);
        let note = pack(b"----", &[&pack(b"name", &[&[0; 4], b"iTunSMPB"]), &data]);
        let want = Some((2112.0 / 44_100.0, Some(2.0)));
        assert_eq!(read(&file(1, &note)), want);
        // Damaged or cut short, it is only not known.
        let whole = file(1, &note);
        for n in 0..whole.len() {
            let _ = read(&whole[..n]);
        }
        assert_eq!(read(&[0; 64]), None);
    }
}
