#!/usr/bin/env bash
# Puts the raw films in out/ together with labels and music: tools/film/finish.sh [names...]
cd "$(dirname "$0")/../.."
FF="$MIMIC_FFMPEG"
B="fontfile=crates/app/assets/figtree-semibold.ttf:fontcolor=white"
box="box=1:boxcolor=black@0.55:boxborderw=12"
out() { # name seconds kbit filter inputs...
  n=$1; s=$2; k=$3; f=$4; shift 4
  for p in 1 2; do
    "$FF" -y -loglevel error "$@" -i "out/music/$n/mix.wav" -filter_complex "$f" -map "[v]" $([ $p = 2 ] && echo "-map $AUD:a -c:a aac -b:a 160k") -t "$s" -c:v libx264 -preset slow -b:v "${k}k" -pass $p -passlogfile "out/$n" -pix_fmt yuv420p -r 30 -movflags +faststart $([ $p = 1 ] && echo "-f mp4 out/$n-1.tmp" || echo "media/$FILE")
  done
  rm -f "out/$n-1.tmp" "out/$n"-*.log*
}
for n in "${@:-story twins inside drag}"; do for n in $n; do case $n in
story) FILE=film-1-show-it-once.mp4 AUD=2 out story 24.3 2450 "[0:v]trim=0.7:4.5,setpts=PTS-STARTPTS,fps=30,scale=1920:1080:flags=lanczos,unsharp=5:5:0.6,noise=alls=5:allf=t,setsar=1,drawtext=$B:fontsize=30:text='AI-generated clip. There is no real arm yet.':x=40:y=h-80:$box[a];[1:v]fps=30,setsar=1[b];[a][b]concat=n=2:v=1[v]" -i out/ai/clip.mp4 -i out/story.mp4;;
twins) FILE=film-2-copy-or-understand.mp4 AUD=1 out twins 19.8 3700 "[0:v]drawtext=$B:fontsize=44:text='Copies the hand':x=40:y=36:$box,drawtext=$B:fontsize=44:text='Understands the task':x=1002:y=36:$box,drawtext=$B:fontsize=26:text='Simulated':x=w-tw-36:y=h-62:$box[v]" -i out/twins.mp4;;
inside) FILE=film-3-inside-while-it-works.mp4 AUD=1 out inside 24 3000 "[0:v]drawtext=$B:fontsize=26:text='Simulated. 2,109 parts, own design':x=32:y=h-62:$box[v]" -i out/inside.mp4;;
drag) FILE=film-4-move-the-bin.mp4 AUD=1 out drag 21.5 3300 "[0:v]null[v]" -i out/drag.mp4;;
esac; done; done
bash tools/film/sound.sh ${@:-story twins inside drag}
