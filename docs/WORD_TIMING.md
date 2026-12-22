# Finding when each word is sung, without a trained model

Most synced lyrics say when each line starts, not each word. Corvio finds the words from the recording. It downloads nothing, needs no graphics card and takes a second or two per song.

Every song teaches the finder its own singer.

## Results

Measured on the 79 songs of [JamendoLyrics](https://huggingface.co/datasets/jamendolyrics/jamendolyrics): English, French, German and Spanish, with 18,197 words to place. The start of each line is given. The first word of a line is left out, because its time is nearly given too.

| | First alpha | Now |
|---|---|---|
| Typical error (median) | 0.23 s | **0.07 s** |
| Average error | 0.66 s | **0.27 s** |
| Words within 0.3 s | 58% | **78%** |
| 9 in 10 words are under | 1.29 s | **0.62 s** |
| Words held 1 s or longer, typical error | 0.61 s | **0.10 s** |
| When those words are let go, typical error | 0.56 s | **0.23 s** |
| Typical error with every line time off by up to 0.4 s | | **0.09 s** |

By language, typical error: Spanish 0.05 s, German 0.05 s, French 0.09 s, English 0.13 s.

## How it works

1. **Listen.** 100 times a second, describe the sound with 12 numbers for its colour (mel cepstrum, 120 Hz to 9 kHz) and 12 for how that is changing. Singers are usually in the middle of the stereo picture, so what is also at the sides is taken away first: power = middle - 6 x sides.
2. **Spell.** Turn each word into rough sounds by simple spelling rules for the four languages. Other languages use their letters as they are.
3. **Guess.** Spread the words over each line by syllables, at a normal singing speed.
4. **Learn.** Average what this recording sounds like under each sound, over the whole song. A sound that is rare in the song leans on the average of all vowels or all consonants. Moments when nobody sings are sorted into three kinds, because a guitar, a drum and silence are not alike.
5. **Place.** Find the likeliest way through each whole line, with pauses allowed between words and a small reward for starting where the sound suddenly changes.
6. **Repeat** steps 4 and 5 twelve times.
7. **Start again** from two other singing speeds, and keep the attempt that explains the recording best. A bad first guess can settle into a wrong answer.
8. **Let go.** Follow each word until its sound drops clearly below its own level.

In the terms of the field: a hidden Markov model per line with one diagonal Gaussian per letter-sound, trained from a flat start by Viterbi training on the single song it aligns.

Code: [words.rs](../crates/corvio-core/src/lyrics/words.rs) and [sounds.rs](../crates/corvio-core/src/lyrics/sounds.rs).

## What each part adds

One part changed at a time, on all four languages.

| | Typical error | Average error | Within 0.3 s |
|---|---|---|---|
| **Everything** | 0.07 s | 0.27 s | 78% |
| Without the learned sounds | 0.35 s | 0.79 s | 45% |
| One round of learning instead of twelve | 0.18 s | 0.36 s | 66% |
| One kind of gap instead of three | 0.11 s | 0.39 s | 71% |
| One start instead of three | 0.08 s | 0.29 s | 76% |
| Without the reward for sudden changes | 0.08 s | 0.27 s | 78% |
| Without a sound of its own for each repeated word | 0.07 s | 0.27 s | 78% |

Learning from the song does nearly all the work, then telling kinds of gap apart. The last two parts add almost nothing and could be removed.

What made it worse and was dropped: taking away steady sound before listening (held notes go with it), and giving each word its own sound from the first round (it learns its own mistakes).

## How it compares

Papers average over songs and count every word. That way Corvio is off by 0.27 s on average (0.23 to 0.32, 95% range over songs), with 80% of words within 0.3 s (76 to 83%).

| System | Average error | Within 0.3 s | Trained on | Is told when lines start |
|---|---|---|---|---|
| [Durand, Stoller and Ewert, 2023](https://arxiv.org/abs/2306.07744) | 0.18 s | 94% | 87,785 songs | No |
| Corvio | 0.27 s | 80% | The song itself | Yes |

**The trained system is better, and its task is harder.** The two rows don't measure the same task, so read them as a rough guide only. What Corvio offers is that it needs no training songs, model file or graphics card, and that it works in any language with an alphabet, with less certainty outside the four tested.

## Limits

- Loud, dense band recordings: about a quarter of the songs hold most of the error.
- English is weakest. More rounds do not improve its average error (0.36 s after one, 0.39 s after twelve), though they improve its typical error (0.19 to 0.13 s).
- Mono recordings can't use the stereo trick. How much worse they are was not measured.
- Songs with very few words teach it little.
- The settings were tuned on the French, German and Spanish songs, so those three are not a blind test. English was kept out of tuning, but its results were seen along the way, and one threshold was set after seeing them.
- One benchmark, one set of songs. Nothing here was checked by listeners.

## Earlier work

The parts are not new. As far as a short search shows, using them together on one song with only line times has not been reported, but the search was not thorough.

- [Iskandar, Wang, Kan and Li](https://www.comp.nus.edu.sg/~kanmy/dossier/papers/1568992518.pdf) start from line times and find syllables with dynamic programming, using knowledge of note lengths.
- [Chang and Lee, 2017](https://arxiv.org/abs/1701.06078) learn vowel patterns from the song itself, without a speech recogniser.
- [Brognaux and Drugman, 2015](https://doi.org/10.1109/TASLP.2015.2456421) train a hidden Markov model for speech directly on the recordings to be aligned. This is the closest in method.

## Run it yourself

```
python tools/get_jamendo.py
cargo run -q -p corvio-core --example word_check -- bench/jamendo
```

The songs are about 410 MB and are for measuring only. Add `--old` for the first alpha's guess, `--each` for every song, `--jitter=0.4` to disturb the line times, or a setting such as `rounds=1` for the table above (`sound=0`, `gaps=1`, `starts=1`, `own_rounds=0`, `onset=0 vowel_onset=0`).

On a song of your own, with an `.lrc` file that has word times beside it:

```
cargo run -q -p corvio-core --example word_check -- "song.flac"
```
