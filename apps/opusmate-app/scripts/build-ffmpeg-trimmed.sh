#!/usr/bin/env bash
set -euo pipefail

app_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source_dir="$app_root/src-tauri/target/ffmpeg-source"
resource_dir="$app_root/src-tauri/target/ffmpeg-resources"
source_revision="b591b1fc0f69af869a2462963b96ef8aeeb456b6"

if [[ "${MSYSTEM:-}" != "UCRT64" ]]; then
  echo "Ejecuta este script desde MSYS2 UCRT64." >&2
  exit 1
fi

if [[ ! -d "$source_dir/.git" ]]; then
  git clone --depth 1 --branch n8.1.4 https://github.com/FFmpeg/FFmpeg.git "$source_dir"
fi

actual_revision="$(git -C "$source_dir" rev-parse HEAD)"
if [[ "$actual_revision" != "$source_revision" ]]; then
  echo "Fuente de FFmpeg inesperada: $actual_revision" >&2
  exit 1
fi

for dependency in 'opus:1.6.1' 'lame:4.1' 'libmpg123:1.34.1'; do
  package="${dependency%%:*}"
  expected="${dependency##*:}"
  actual="$(pkgconf --modversion "$package")"
  if [[ "$actual" != "$expected" ]]; then
    echo "$package $expected requerido; se encontró $actual." >&2
    exit 1
  fi
done

cd "$source_dir"
if [[ -f config.mak ]]; then
  make distclean
fi

pcm_decoders="$(./configure --list-decoders | tr ' ' '\n' | grep '^pcm_' | paste -sd, -)"
./configure \
  --arch=x86_64 --target-os=mingw32 --enable-cross-compile \
  --cross-prefix=x86_64-w64-mingw32- --nm=nm --ar=ar --ranlib=ranlib --strip=strip --pkg-config=pkgconf \
  --disable-everything --disable-autodetect --disable-debug \
  --disable-ffplay --disable-ffprobe --disable-network \
  --enable-ffmpeg --enable-small --enable-runtime-cpudetect \
  --enable-static --disable-shared --pkg-config-flags=--static \
  --enable-libopus --enable-libmp3lame \
  --enable-decoder=aac,alac,ape,flac,mp3,mp3float,opus,vorbis,wmalossless,wmapro,wmav1,wmav2,"$pcm_decoders" \
  --enable-encoder=aac,flac,libmp3lame,libopus,pcm_f32le,pcm_s16le,pcm_s24le \
  --enable-demuxer=aac,aiff,ape,asf,flac,mp3,mov,ogg,wav \
  --enable-muxer=ipod,mp3,flac,ogg,opus,wav \
  --enable-parser=aac,ape,flac,mpegaudio,opus,vorbis \
  --enable-bsf=aac_adtstoasc \
  --enable-filter=aformat,anull,anullsrc,aresample,asetpts,atrim,loudnorm,volume \
  --enable-indev=lavfi --enable-protocol=file \
  --extra-cflags='-Os -ffunction-sections -fdata-sections' \
  --extra-ldflags='-static -s -Wl,--gc-sections' \
  --extra-libs='-lmpg123 -lshlwapi'

jobs="${OPUSMATE_FFMPEG_JOBS:-$(nproc)}"
make -j"$jobs"

mkdir -p "$resource_dir"
install -m 755 ffmpeg.exe "$resource_dir/ffmpeg.exe"
cp COPYING.LGPLv2.1 "$resource_dir/FFMPEG-LICENSE.txt"
cat >> "$resource_dir/FFMPEG-LICENSE.txt" <<EOF

OpusMate reduced build provenance
FFmpeg 8.1.4 (source commit $source_revision), Windows x64, LGPL 2.1 or later.
Build configuration and required package versions are documented in:
  docs/ffmpeg.md and apps/opusmate-app/scripts/build-ffmpeg-trimmed.sh
Static dependencies: libopus 1.6.1 (BSD-3-Clause), LAME 4.1 (LGPL),
mpg123 1.34.1 (LGPL-2.1-or-later).
EOF

{
  printf '\n\n===== LAME 4.1: LGPL notice =====\n'
  lame --license
  printf '\n===== GNU LGPL version 2.0 text for LAME =====\n'
  cat /ucrt64/share/licenses/binutils/COPYING.LIB
  printf '\n===== libopus 1.6.1: BSD-3-Clause =====\n'
  cat /ucrt64/share/licenses/opus/COPYING
  printf '\n===== mpg123 1.34.1: LGPL-2.1-or-later =====\n'
  cat /ucrt64/share/licenses/mpg123/COPYING
} >> "$resource_dir/FFMPEG-LICENSE.txt"
sed -i 's/[[:space:]]*$//' "$resource_dir/FFMPEG-LICENSE.txt"

size="$(wc -c < "$resource_dir/ffmpeg.exe" | tr -d ' ')"
echo "FFmpeg reducido: $size bytes"
sha256sum "$resource_dir/ffmpeg.exe"
