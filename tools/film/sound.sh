#!/usr/bin/env bash
# Mixes the sound of the finished films again and leaves the picture as it is: tools/film/sound.sh [names...]
# FFmpeg's AAC adds spikes with noise substitution and intensity stereo, so both are off. The finished file is
# measured, and the limit goes down until its true peak is at -1 dB or below.
set -e
cd "$(dirname "$0")/../.."
FF="${MIMIC_FFMPEG:-ffmpeg}"
facts() { "$FF" -hide_banner -nostats -i "$1" -map 0:a -af ebur128=peak=true -f null - 2>&1 | awk '/I:/{i=$2} /Peak:/{p=$2} END{print p, i}'; }
for n in ${@:-story twins inside drag}; do
  f=$(ls media/film-*.mp4 | sed -n "$(case $n in story) echo 1;; twins) echo 2;; inside) echo 3;; drag) echo 4;; esac)p")
  for limit in 0.75 0.68 0.62 0.56 0.50 none; do
    [ $limit != none ] || { echo "$n is still too loud"; exit 1; }
    "$FF" -y -loglevel error -i "$f" -i "out/music/$n/mix.wav" -map 0:v -map 1:a -shortest -c:v copy \
      -af "aresample=192000,alimiter=limit=$limit:attack=3:release=80:level=false,aresample=48000" \
      -c:a aac -b:a 160k -aac_pns 0 -aac_is 0 -movflags +faststart "out/$n-sound.mp4"
    read -r p i <<< "$(facts "out/$n-sound.mp4")"
    if awk "BEGIN{exit !($p <= -1)}"; then break; fi
  done
  mv "out/$n-sound.mp4" "$f"
  echo "$f true peak $p dB, loudness $i, limit $limit, $(stat -c %s "$f") bytes, $("$FF" -hide_banner -i "$f" 2>&1 | grep -o "Duration: [0-9:.]*")"
done
