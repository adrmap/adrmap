#!/bin/sh
# Builds the demo site (demo/) once per built-in theme style, as deployed to GitHub Pages by
# .github/workflows/pages.yml:
#
#   <out>/                    the `default` style
#   <out>/themes/             a small page linking every style
#   <out>/themes/<style>/     the other styles
#
# Usage: scripts/build-demo-site.sh <adrmap-binary> <out-dir>
#
# Each style is built from a temporary copy of demo/ with `style = "<style>"` added under
# [theme] (like scripts/theme-screenshots.py); demo/adrmap.toml itself is not changed.
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <adrmap-binary> <out-dir>" >&2
  exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir -p "$2"
out=$(cd "$2" && pwd)
styles="default docs timeline dashboard editorial"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

for style in $styles; do
  project="$tmp/$style"
  cp -R "$root/demo" "$project"
  grep -q '^\[theme\]$' "$project/adrmap.toml" || {
    echo "demo/adrmap.toml needs a [theme] table" >&2
    exit 1
  }
  awk -v style="$style" '{ print } $0 == "[theme]" && !done { print "style = \"" style "\""; done = 1 }' \
    "$project/adrmap.toml" > "$project/adrmap.toml.new"
  mv "$project/adrmap.toml.new" "$project/adrmap.toml"

  if [ "$style" = default ]; then dest="$out"; else dest="$out/themes/$style"; fi
  (cd "$project" && "$bin" build --out "$dest")
done

# The style switcher: a plain page outside the product's templates.
cat > "$out/themes/index.html" <<'HTML'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>adrmap demo – themes</title>
<style>
  :root { color-scheme: light dark; }
  body { font: 16px/1.5 system-ui, sans-serif; max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }
  li { margin: .4rem 0; }
  code { font-size: .95em; }
</style>
</head>
<body>
<h1>adrmap demo – themes</h1>
<p>The same demo project, built once per <code>[theme] style</code>:</p>
<ul>
  <li><a href="../">default</a></li>
  <li><a href="docs/">docs</a></li>
  <li><a href="timeline/">timeline</a></li>
  <li><a href="dashboard/">dashboard</a></li>
  <li><a href="editorial/">editorial</a></li>
</ul>
<p><a href="https://github.com/adrmap/adrmap">adrmap on GitHub</a> ·
  <a href="https://github.com/adrmap/adrmap/blob/main/docs/website.md#themes">Themes documentation</a></p>
</body>
</html>
HTML

echo "Demo site written to $out"
