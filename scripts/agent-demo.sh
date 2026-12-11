#!/usr/bin/env bash
# Records docs/images/agent-demo.gif: a real Claude Code session with the adrmap plugin, driven by
# scripts/agent-demo.tape (see the comment there). Run it from anywhere in the repository:
#
#   scripts/agent-demo.sh
#
# Needs vhs (`brew install vhs`), ffmpeg, gifsicle, python3 with Pillow and numpy, Node.js 22.13+
# and Claude Code, signed in. It uses your Claude Code login and a little of your usage.
#
# After vhs, the frames are post-processed in two ways, both to keep account details out of the
# GIF; the session itself (prompts, tool calls, answers) is not touched:
# - The top of the terminal is cropped: Claude Code prints its welcome header there (plan name,
#   login notices) and the conversation scrolls up from below it.
# - A text row in Claude Code's warning yellow (#FFC107) is blanked: the "You've used N% of your
#   weekly limit" notice that Claude Code shows for a few seconds while it works.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
out=target/agent-demo
if [ "${1:-}" != "--reuse" ]; then   # --reuse: post-process the last recording again
  rm -rf "$out"
  mkdir -p "$out"
  vhs scripts/agent-demo.tape
fi
rm -rf "$out/clean"

python3 - "$out" <<'EOF'
import pathlib, sys
import numpy as np
from PIL import Image

out = pathlib.Path(sys.argv[1])
frames = sorted((out / "frames").glob("frame-text-*.png"))
(out / "clean").mkdir()

CROP_TOP = 143  # below the welcome header (FontSize 18, Padding 24)
MARGIN = 6      # around a run of yellow pixel rows, for accents and descenders (rows are 23 px)
PAD = 24
blanked = 0
for n, text in enumerate(frames, 1):
    cursor = text.with_name(text.name.replace("frame-text-", "frame-cursor-"))
    img = Image.alpha_composite(Image.open(text).convert("RGBA"), Image.open(cursor).convert("RGBA"))
    a = np.array(img.convert("RGB"))
    r, g, b = (a[:, :, i].astype(int) for i in range(3))
    yellow = (abs(r - 255) < 24) & (abs(g - 193) < 24) & (b < 48)
    rows = [y for y in np.where(yellow.any(axis=1))[0] if y >= CROP_TOP]
    for y in rows:
        a[max(CROP_TOP, y - MARGIN):y + MARGIN + 1] = 0
    blanked += bool(rows)
    a = a[CROP_TOP:]
    a = np.pad(a, ((PAD, PAD), (PAD, PAD), (0, 0)))
    Image.fromarray(a).save(out / "clean" / f"{n:05d}.png")
print(f"{len(frames)} frames, a usage notice blanked in {blanked}")
EOF

ffmpeg -v error -y -framerate 20 -i "$out/clean/%05d.png" \
  -vf "split[a][b];[a]palettegen=max_colors=64:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
  "$out/agent-demo.gif"
mkdir -p docs/images
gifsicle -O3 --lossy=30 "$out/agent-demo.gif" -o docs/images/agent-demo.gif
ls -lh docs/images/agent-demo.gif
