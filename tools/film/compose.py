"""Music for the four films, played by the Wright instruments. python tools/film/compose.py <name> <seconds>"""
import json, os, random, subprocess, sys
name, total = sys.argv[1], float(sys.argv[2])
FF = os.environ["MIMIC_FFMPEG"]
os.makedirs(f"out/music/{name}", exist_ok=True); os.chdir(f"out/music/{name}")
rnd = random.Random(name)
P = {  # tempo, chords (root of the bass, keys), sounds
 "story":  (104, [(33,(57,60,64,67)),(29,(57,60,65,69)),(36,(55,60,64,67)),(31,(55,59,62,66))], "Suitcase, vibrato left and right", "Straight into the desk", "Dance floor"),
 "twins":  (112, [(38,(57,60,65,69)),(34,(58,62,65,69)),(36,(55,60,64,70)),(33,(57,61,64,67))], "Straight into the desk", "Slap when it gets loud", "Dry funk"),
 "inside": (84,  [(28,(55,59,64,66)),(24,(55,59,64,67)),(31,(55,59,62,69)),(26,(54,57,62,66))], "Mellow ballad", "Graphite, clear as water", "Under a blanket"),
 "drag":   (118, [(31,(58,62,65,69)),(36,(58,62,64,69)),(29,(57,60,64,67)),(34,(57,60,65,69))], "Stage tines", "Warm and round", "Chopped break"),
}[name]
bpm, chords, keys, bass, kit = P
b = 60 / bpm; bar = 4 * b; end = total - 0.9
K, B, D, M, S = [], [], [], [], []
def note(l, t, k, v, d):
    if t < end: l += [[round(t, 4), "on", k, v], [round(min(t + d, total - .2), 4), "off", k]]
n = 0; t = 0.0
while t < end:
    root, ch = chords[n % 4]
    last = t + bar >= end
    if last:
        for k in ch: note(K, t, k, .62, 3)
        note(B, t, root, .75, 3); note(D, t, 36, .9, .2); break
    for h, v in ((0, .6), (1.5, .45), (2.75, .4)):
        for k in ch: note(K, t + h * b + rnd.random() * .012, k, v + rnd.random() * .06, b * .9)
    if n >= 1:
        for h, o, v in ((0, 0, .8), (.75, 0, .5), (1.5, 12, .6), (2.5, 0, .7), (3.25, 7, .55), (3.5, 12, .6)): note(B, t + h * b, root + o, v, b * .42)
        for h in (0, 1.75, 2.5) if name != "drag" else (0, 1, 2, 3): note(D, t + h * b, 36, .85, .1)
        for h in (1, 3): note(D, t + h * b, 38, .75, .1)
        for i in range(8): note(D, t + i * .5 * b, 46 if i == 7 else 42, .5 if i % 2 == 0 else .32, .08)
    if n >= 2:
        for i in range(8):
            if rnd.random() < .7: note(M, t + (i + (n % 2) * .0) * .5 * b, ch[(i * 3 + n) % 4] + 12 * (1 + (i % 3 == 0)), .35 + rnd.random() * .2, .3)
    t += bar; n += 1
for l in (K, B, D, M): l.sort(key=lambda e: (e[0], e[1] == "on"))
step = [{"plugin": "tinewright", "preset": keys, "out": "k.wav", "events": K}, {"plugin": "lowwright", "preset": bass, "out": "b.wav", "events": B},
        {"plugin": "beatwright", "out": "d.wav", "events": D} if False else {"plugin": "drumwright", "preset": "Dry funk" if name == "twins" else "Tight birch", "out": "d.wav", "events": D},
        {"plugin": "malletwright", "preset": "Music box" if name == "inside" else "Rosewood over tubes", "out": "m.wav", "events": M}]
json.dump({"seconds": total, "steps": [step, [{"plugin": "hallwright", "preset": "Ambience", "input": "m.wav", "out": "mh.wav"}]]}, open("score.json", "w"))
subprocess.run(["wright-score", "play", "score.json"], check=True)
subprocess.run([FF, "-y", "-loglevel", "error", "-i", "k.wav", "-i", "b.wav", "-i", "d.wav", "-i", "mh.wav", "-filter_complex",
  f"[0]volume=.8[a];[1]volume=.8[b];[2]volume=.9[c];[3]volume=.6[d];[a][b][c][d]amix=inputs=4:normalize=0,afade=t=out:st={total-.8}:d=0.8,loudnorm=I=-15:TP=-1.5,aresample=48000[o]", "-map", "[o]", "-t", str(total), "mix.wav"], check=True)
