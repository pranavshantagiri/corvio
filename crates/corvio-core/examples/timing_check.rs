//! Does the Timing exercise pass the right singers? Made-up singers follow the
//! real word times of the JamendoLyrics songs, and each kind should pass or
//! fail as printed. `cargo run -p corvio-core --example timing_check -- bench/jamendo`
use corvio_core::practice::coach::{score_timing, WordTick};

const SR: u32 = 8000;
/// Seconds before the line, and how late the singer hears the backing.
const LEAD: f64 = 1.0;
const LATE: f64 = 0.12;

struct Dice(u64);
impl Dice {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Roughly a bell curve.
    fn bell(&mut self, width: f64) -> f64 {
        ((0..12).map(|_| self.unit()).sum::<f64>() - 6.0) * width
    }
}

/// Sing `(start, end)` words in seconds. Joined words only dip a little.
fn sing(words: &[(f64, f64)], secs: f64) -> Vec<f32> {
    let mut x = vec![0.0f32; (secs * SR as f64) as usize];
    for (i, x) in x.iter_mut().enumerate() {
        let t = i as f64 / SR as f64;
        let level = words
            .iter()
            .filter(|w| t >= w.0 && t < w.1)
            .map(|w| ((t - w.0) / 0.03).min((w.1 - t) / 0.03).clamp(0.0, 1.0))
            .fold(0.0, f64::max);
        *x = (0.3 * level * (t * 220.0 * std::f64::consts::TAU).sin()) as f32;
    }
    x
}

fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).expect("bench/jamendo");
    let mut files: Vec<_> = std::fs::read_dir(format!("{dir}/annotations/words"))?
        .filter_map(|f| Some(f.ok()?.path()))
        .collect();
    files.sort();
    let mut dice = Dice(7);
    let kinds = [
        ("careful, should pass", 0.03, 0.1),
        ("ordinary, should pass", 0.06, 0.2),
        ("a third joined, should pass", 0.04, 0.35),
        ("sloppy, should mostly fail", 0.18, 0.3),
        ("another line, should fail", 0.03, 0.3),
        ("random words, should fail", 0.0, 0.3),
        ("one long hum, should fail", 0.0, 0.0),
        ("every word clipped", 0.03, 0.0),
        ("half a second late", 0.03, 0.3),
    ];
    let mut got: Vec<Vec<f32>> = vec![Vec::new(); kinds.len()];
    for f in files {
        let mut lines: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
        for l in std::fs::read_to_string(f)?.lines().skip(1) {
            let mut n = l.split(',').map(|x| x.parse::<f64>().unwrap_or(f64::NAN));
            let (a, b, end) = (n.next().unwrap(), n.next().unwrap(), n.next().unwrap());
            lines.last_mut().unwrap().push((a, b));
            if !end.is_nan() {
                lines.push(Vec::new());
            }
        }
        lines.retain(|l| l.len() >= 3 && l[l.len() - 1].1 - l[0].0 < 9.0);
        // Every fifth line of every song is plenty.
        for i in (0..lines.len()).step_by(5) {
            let line = &lines[i];
            let ticks: Vec<WordTick> = line
                .iter()
                .map(|&(start, end)| WordTick {
                    start,
                    end,
                    text: "la".into(),
                    estimated: false,
                    sure: 1.0,
                    note: None,
                })
                .collect();
            let long = line[line.len() - 1].1 - line[0].0;
            let secs = LEAD + long + 1.5;
            for (k, &(_, width, joined)) in kinds.iter().enumerate() {
                let own = match k {
                    4 => &lines[(i + 3) % lines.len()],
                    _ => line,
                };
                let mut sung: Vec<(f64, f64)> = own
                    .iter()
                    .map(|w| {
                        let a = w.0 - own[0].0 + LEAD + LATE + dice.bell(width);
                        (a, a + w.1 - w.0)
                    })
                    .collect();
                match k {
                    5 => {
                        for w in &mut sung {
                            let a = LEAD + dice.unit() * long;
                            *w = (a, a + 0.25);
                        }
                    }
                    6 => sung = vec![(LEAD, LEAD + long)],
                    7 => sung.iter_mut().for_each(|w| w.1 = w.0 + 0.12),
                    8 => sung.iter_mut().for_each(|w| *w = (w.0 + 0.5, w.1 + 0.5)),
                    _ => {}
                }
                for j in 1..sung.len() {
                    if dice.unit() < joined && k != 5 {
                        // No gap at all: the next word is sung on.
                        sung[j - 1].1 = sung[j].0 + 0.07;
                    }
                }
                // "Stays" is s, a gap, and tays: some words sound twice.
                for w in sung.clone() {
                    if k != 6 && w.1 - w.0 > 0.35 && dice.unit() < 0.3 {
                        let gap = w.0 + 0.1 + 0.1 * dice.unit();
                        let own = sung.iter_mut().find(|x| **x == w).unwrap();
                        own.1 = gap;
                        sung.push((gap + 0.09, w.1));
                    }
                }
                let x = sing(&sung, secs);
                got[k].push(score_timing(&ticks, &x, SR, LEAD, 1.0).score);
            }
        }
    }
    for (k, mut g) in kinds.iter().zip(got) {
        g.sort_by(f32::total_cmp);
        let passed = g.iter().filter(|s| **s >= 65.0).count();
        println!(
            "{:28} {:3.0}% pass   middle score {:3.0}   of {}",
            k.0,
            100.0 * passed as f32 / g.len() as f32,
            g[g.len() / 2],
            g.len()
        );
    }
    Ok(())
}
