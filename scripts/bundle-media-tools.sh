#!/usr/bin/env bash
# Build the matching pair from one pinned upstream release. Keep the corresponding
# source, license and build recipe with the tools in every portable package.
set -euo pipefail
version=9.1
archive="ffmpeg-$version.tar.xz"
sha=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
mkdir -p "$1/media-tools"
dest=$(cd "$1/media-tools" && pwd)
cp "$0" "$dest/bundle-media-tools.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
curl --fail --location --retry 3 "https://ffmpeg.org/releases/$archive" -o "$archive"
if command -v sha256sum >/dev/null; then
    echo "$sha  $archive" | sha256sum -c -
else
    echo "$sha  $archive" | shasum -a 256 -c -
fi
cp "$archive" "$dest/"
tar -xf "$archive"
cd "ffmpeg-$version"
exe=""
flags=(--disable-autodetect --disable-network --disable-ffplay --disable-doc --disable-debug --disable-shared --enable-static)
if ! command -v nasm >/dev/null; then flags+=(--disable-x86asm); fi
case "$(uname -s)" in
    MINGW*|MSYS*|UCRT*) exe=.exe; flags+=(--target-os=mingw32 --arch=x86_64 --extra-ldflags=-static) ;;
esac
./configure "${flags[@]}"
make -j"${JOBS:-4}" "ffmpeg$exe" "ffprobe$exe"
cp "ffmpeg$exe" "ffprobe$exe" COPYING.LGPLv2.1 LICENSE.md "$dest/"
"$dest/ffmpeg$exe" -version
"$dest/ffprobe$exe" -version
