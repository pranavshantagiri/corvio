"""Make the demo song: a sung vocal (centre) over chords, bass and drums, and
an .lrc with the exact time of every word.

The voice is Windows text-to-speech turned into singing: each word's spectral
envelope is measured, stretched to its notes, and re-voiced at the melody's
pitch. Needs Windows, numpy and scipy. Run: python demo/make_demo.py"""
import pathlib, subprocess, tempfile, wave
import numpy as np
from scipy.signal import butter, sosfilt, resample_poly

SR, VSR, HOP, NFFT = 44100, 22050, 110, 1024
here = pathlib.Path(__file__).parent
BEAT = 60 / 92
# (word, [(midi note, beats), ...]); "-" is a rest.
VERSE = [
    ([("Sing", [(64, 1)]), ("it", [(67, .5)]), ("back", [(69, 1)]), ("to", [(67, .5)]), ("me", [(64, 2)]), ("-", [(0, 3)])], "C"),
    ([("Slowly", [(62, 1), (64, 1)]), ("line", [(65, 1)]), ("by", [(64, 1)]), ("line", [(62, 2)]), ("-", [(0, 2)])], "F"),
    ([("Every", [(64, .5), (65, .5)]), ("word", [(67, 1)]), ("you", [(69, 1)]), ("learn", [(71, 2)]), ("-", [(0, 3)])], "G"),
    ([("Stays", [(72, 1.5)]), ("inside", [(71, .5), (69, 1)]), ("your", [(67, 1)]), ("mind", [(64, 2)]), ("-", [(0, 2)])], "C"),
]
CHORDS = {"C": [(48, 52, 55), (45, 48, 52)], "F": [(41, 45, 48), (43, 47, 50)], "G": [(43, 47, 50), (43, 47, 53)]}
hz = lambda m: 440 * 2 ** ((np.asarray(m, float) - 69) / 12)


def speak(words):
    """Each word as spoken by Windows, trimmed of silence."""
    d = pathlib.Path(tempfile.mkdtemp())
    ps = "Add-Type -AssemblyName System.Speech;$s=New-Object System.Speech.Synthesis.SpeechSynthesizer;" \
         "$s.SelectVoiceByHints('Female');$s.Rate=-3;" \
         "$f=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(22050,'Sixteen','Mono');"
    for i, w in enumerate(words):
        ps += f"$s.SetOutputToWaveFile('{d / (str(i) + '.wav')}',$f);$s.Speak('{w}');"
    subprocess.run(["powershell", "-NoProfile", "-Command", ps + "$s.Dispose()"], check=True)
    out = {}
    for i, w in enumerate(words):
        with wave.open(str(d / f"{i}.wav")) as f:
            x = np.frombuffer(f.readframes(f.getnframes()), "<i2") / 32768
        loud = np.flatnonzero(np.abs(x) > .012)
        out[w] = x[max(0, loud[0] - 200): loud[-1] + 400]
    return out


def analyse(x):
    """Per frame: smooth spectral envelope, and how voiced it is (0..1)."""
    x = np.pad(x, NFFT // 2)
    win = np.hanning(NFFT)
    env, voiced = [], []
    for s in range(0, len(x) - NFFT, HOP):
        f = x[s:s + NFFT] * win
        logmag = np.log(np.abs(np.fft.rfft(f)) + 1e-5)
        cep = np.fft.irfft(logmag)
        cep[56:-56] = 0                       # keep the vocal tract, drop the pitch
        env.append(np.exp(np.fft.rfft(cep).real))
        ac = np.fft.irfft(np.abs(np.fft.rfft(f, 2 * NFFT)) ** 2)
        lo, hi = VSR // 400, VSR // 110
        voiced.append(np.clip((ac[lo:hi].max() / (ac[0] + 1e-9) - .3) / .25, 0, 1))
    return np.array(env), np.convolve(voiced, np.ones(5) / 5, "same")


def sing(x, notes, rng):
    """Re-voice the spoken word `x` on `notes` [(midi, seconds)]."""
    env, voiced = analyse(x)
    total = sum(d for _, d in notes)
    n = int(total * VSR)
    frames = len(env)
    natural = frames * HOP / VSR
    # Consonants keep their speed; the middle of the word (the vowel) stretches.
    t = np.arange(n) / VSR
    head, tail = .30 * natural, .25 * natural
    if total > natural:
        src = np.interp(t, [0, head, total - tail, total], [0, head, natural - tail, natural])
    else:
        src = t * natural / total
    pos = np.clip(src * VSR / HOP, 0, frames - 1.001)
    i, a = pos.astype(int), pos % 1
    v = voiced[i] * (1 - a) + voiced[np.minimum(i + 1, frames - 1)] * a
    # Pitch: glide between notes, vibrato that grows on held ones.
    midi, at = np.zeros(n), 0.0
    for m, d in notes:
        midi[int(at * VSR):] = m
        at += d
    k = int(.05 * VSR)
    midi = np.convolve(np.pad(midi, k, "edge"), np.hanning(k) / np.hanning(k).sum(), "same")[k:-k]
    midi += np.clip((t - .35) / .5, 0, 1) * .22 * np.sin(2 * np.pi * 5.4 * t)
    f0 = hz(midi)
    phase = 2 * np.pi * np.cumsum(f0) / VSR
    def amp(freq):
        b = np.clip(freq / VSR * NFFT, 0, NFFT / 2 - 1.001)
        j, c = b.astype(int), b % 1
        near = env[i, j] * (1 - c) + env[i, j + 1] * c
        far = env[np.minimum(i + 1, frames - 1), j] * (1 - c) + env[np.minimum(i + 1, frames - 1), j + 1] * c
        return near * (1 - a) + far * a
    out = np.zeros(n)
    for h in range(1, int(VSR / 2 / f0.min())):
        f = f0 * h
        out += np.where(f < 9500, amp(f), 0) * np.sin(phase * h + h * h * .13)
    out *= v
    # Breath and consonants: noise shaped by the same envelope.
    noise = rng.standard_normal(n + NFFT)
    hiss = np.zeros(n + NFFT)
    w = np.hanning(NFFT)
    for s in range(0, n, NFFT // 4):
        q = min(int(pos[s]), frames - 1)
        spec = np.fft.rfft(noise[s:s + NFFT] * w) * env[q]
        hiss[s:s + NFFT] += np.fft.irfft(spec) * w
    out = out + hiss[NFFT // 2: NFFT // 2 + n] * (.9 * (1 - v) + .02)
    fade = np.minimum(1, np.minimum(t / .008, (total - t) / .05))
    return out * np.clip(fade, 0, 1)


def main():
    rng = np.random.default_rng(3)
    spoken = speak(sorted({w for line, _ in VERSE for w, _ in line if w != "-"}))
    lead_in = 4 * BEAT
    total = lead_in + sum(b for line, _ in VERSE for _, ns in line for _, b in ns) * BEAT + 2.5
    N = int(total * SR)
    vocal, left, right = np.zeros(N), np.zeros(N), np.zeros(N)
    def put(buf, at, x, g=1.0):
        s = int(at * SR)
        x = x[: max(0, N - s)]
        buf[s:s + len(x)] += g * x
    def tone(m, dur, harmonics, attack, decay):
        t = np.arange(int(dur * SR)) / SR
        x = sum(a * np.sin(2 * np.pi * hz(m) * (k + 1) * t) for k, a in enumerate(harmonics))
        return x * np.minimum(1, t / attack) * np.exp(-t / decay) * np.minimum(1, (dur - t) / .03)

    stamp = lambda t: "%02d:%05.2f" % (t // 60, t % 60)
    lrc = ["[ti:Line by Line]", "[ar:Corvio Demo]"]
    kick_t = np.arange(int(.22 * SR)) / SR
    kick = np.sin(2 * np.pi * (48 * kick_t + 5 * (1 - np.exp(-kick_t / .03)))) * np.exp(-kick_t / .07)
    at = lead_in
    # Count-in, so the first line has a beat to follow.
    for b in range(4):
        put(left, b * BEAT, kick, .28); put(right, b * BEAT, kick, .28)
    for line, chord in VERSE:
        beats = sum(b for _, ns in line for _, b in ns)
        for b in range(int(beats)):
            t = at + b * BEAT
            c = CHORDS[chord][0 if b < beats / 2 else 1]
            if b % 2 == 0:
                put(left, t, kick, .30); put(right, t, kick, .30)
            # Plucked chords spread left and right, so Quiet mode keeps them.
            for k, m in enumerate(c):
                put(left if k % 2 else right, t + .5 * BEAT * (k % 2), tone(m + 12, BEAT * 1.6, (1, .45, .2, .1), .004, .35), .12)
                put(right if k % 2 else left, t + .5 * BEAT, tone(m + 24, BEAT, (1, .3), .004, .2), .05)
            if b % 2 == 0:
                bass = tone(c[0] - 12, BEAT * 1.9, (1, .5, .2), .008, .6)
                put(left, t, bass, .2); put(right, t, bass, .2)
        row, plain = "[%s]" % stamp(at), []
        for w, ns in line:
            dur = sum(b for _, b in ns) * BEAT
            if w == "-":
                at += dur
                continue
            x = sing(spoken[w], [(m, b * BEAT) for m, b in ns], rng)
            x = resample_poly(x / (np.sqrt(np.mean(x ** 2)) + 1e-9) * .11, 2, 1)
            put(vocal, at, x)
            plain.append("<%s>%s" % (stamp(at), w))
            at += dur
        lrc.append(row + " ".join(plain))
    lrc.append("[%s]" % stamp(at))
    vocal = sosfilt(butter(2, 110, "high", fs=SR, output="sos"), vocal)
    # A little room around the voice, wide so it is not all in the centre.
    for d, g in ((.031, .10), (.057, .08), (.083, .05)):
        s = int(d * SR)
        left[s:] += g * vocal[:-s]; right[s + 400:] += g * vocal[:-s - 400]
    mix = np.stack([left + vocal, right + vocal], 1)
    mix = np.tanh(mix * .9 / np.percentile(np.abs(mix), 99.9))
    mix *= .89 / np.abs(mix).max()
    name = "Corvio Demo - Line by Line"
    with wave.open(str(here / f"{name}.wav"), "wb") as f:
        f.setnchannels(2); f.setsampwidth(2); f.setframerate(SR)
        f.writeframes((mix * 32767).astype("<i2").tobytes())
    (here / f"{name}.lrc").write_text("\n".join(lrc) + "\n", encoding="utf-8")
    return vocal, total


if __name__ == "__main__":
    v, total = main()
    import sys
    if len(sys.argv) > 1:                      # also save the bare vocal, for checking
        with wave.open(sys.argv[1], "wb") as f:
            f.setnchannels(1); f.setsampwidth(2); f.setframerate(SR)
            f.writeframes((v / np.abs(v).max() * 28000).astype("<i2").tobytes())
    print("ok", round(total, 1), "s")
