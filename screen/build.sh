#!/usr/bin/env sh
# Rebuilds ../src/board.gfx from Board.hx (needs Haxe 4). The result is kept, so building the mod
# doesn't need Haxe. For a preview: ./build.sh preview.swf -D preview -resource views.txt@views
set -eu
cd "$(dirname "$0")"
out=board.swf
case "${1:-}" in *.swf) out=$1; shift;; esac
haxe -cp . -main Board -swf "$out" -swf-version 10 -D swf-header=1920:1080:60:000000 -D no-swf-compress \
  -D swf-script-timeout=5 --macro 'addGlobalMetadata("flash.Boot", "@:build(BoardBuild.rootFields())", false)' "$@"
[ "$out" = board.swf ] || exit 0
python3 -I swf2gfx.py board.swf ../src/board.gfx
rm board.swf
