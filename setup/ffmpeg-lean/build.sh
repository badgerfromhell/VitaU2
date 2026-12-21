#!/usr/bin/env bash
# The setup's lean ffmpeg: only what the movie cook (`src/movie_cook.rs`)
# asks of it, built static for 64-bit Windows from Linux (WSL) with
# llvm-mingw, so the build machine needs no installed cross compiler.
#
# What the cook runs, and so all this ffmpeg holds:
#   video: rawvideo yuv420p from a pipe, scale (lanczos), libx264, raw
#          Annex B H.264 out (the h264 muxer);
#   sound: s16le from a pipe, aresample on soxr, the native AAC encoder,
#          ADTS out;
#   check: the H.264 read back (h264 demuxer, parser, decoder) to
#          framecrc (which wants the rawvideo and pcm_s16le encoders).
# Protocols: file, and pipe and fd (ffmpeg 8 reads `-` through fd).
# No network, devices, hardware, other formats, ffprobe or ffplay.
#
# Sources (each checked: ffmpeg's release signature, llvm-mingw's GitHub
# digest, the others' SHA-256):
#   llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64.tar.xz  github.com/mstorsjo/llvm-mingw
#     a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b
#   ffmpeg-8.1.4.tar.xz  ffmpeg.org/releases
#     8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
#   nasm-2.16.03.tar.xz  nasm.us (built for the host, x264's assembler)
#     1412a1c760bbd05db026b6c0d1657affd6631cd0a63cddb6f73cc6d4aa616148
#   x264-stable.tar.bz2  code.videolan.org/videolan/x264 (X264_BUILD 165)
#     740126cb48549ca4e2f09b4ae13beed592d5b54744044e38f28662fd96d0ba56
#   soxr-0.1.3-Source.tar.xz  sourceforge.net/projects/soxr
#     b111c15fdc8c029989330ff559184198c161100a59312f5dc19ddeb9b5a15889
#
# Usage: build.sh <work dir holding llvm-mingw-*/ and src/{ffmpeg-8.1.4,
#        nasm-2.16.03,x264-stable,soxr-0.1.3-Source}>
# Leaves <work>/prefix/bin/ffmpeg.exe.
#
# ffmpeg keeps its configure line in the program (`ffmpeg -buildconf`) and
# its sources' paths in its asserts, both under the work folder: the build
# goes through the fixed link /tmp/ffmpeg-lean to it, and x264 and soxr map
# the folder's real path to that link, so no account or folder name of the
# build machine ends up in ffmpeg.exe.
set -euo pipefail
R=$(cd "${1:?work dir}" && pwd -P)
N=/tmp/ffmpeg-lean
if [ "$R" != "$N" ]; then
  if [ -e "$N" ] && [ ! -L "$N" ]; then
    echo "$N exists and is not a link: move it away" >&2
    exit 1
  fi
  ln -sfn "$R" "$N"
fi
W=$N
M="-ffile-prefix-map=$R=$N"
J=$(nproc)
T=$(echo "$W"/llvm-mingw-*/bin)
H=$W/host
P=$W/prefix
export PATH="$T:$H/bin:$PATH"
X=x86_64-w64-mingw32
mkdir -p "$H" "$P" "$W/build"

# nasm, for the host: x264's assembly.
if [ ! -x "$H/bin/nasm" ]; then
  rm -rf "$W/build/nasm" && cp -r "$W/src/nasm-2.16.03" "$W/build/nasm"
  (cd "$W/build/nasm" && ./configure --prefix="$H" >/dev/null && make -j"$J" >/dev/null && make install >/dev/null)
fi

# x264: the library only, 8-bit 4:2:0 (the cook's one format).
rm -rf "$W/build/x264" && cp -r "$W/src/x264-stable" "$W/build/x264"
(cd "$W/build/x264" && ./configure --host=$X --cross-prefix=$X- --prefix="$P" \
  --extra-cflags="$M" --enable-static --disable-cli --bit-depth=8 --chroma-format=420 \
  --disable-opencl --disable-avs --disable-swscale --disable-lavf \
  --disable-ffms --disable-gpac --disable-lsmash --enable-strip >/dev/null \
  && make -j"$J" >/dev/null && make install-lib-static >/dev/null)

# soxr: static, no OpenMP (its threads only split the channels).
rm -rf "$W/build/soxr" && mkdir -p "$W/build/soxr"
(cd "$W/build/soxr" && cmake "$W/src/soxr-0.1.3-Source" -DCMAKE_SYSTEM_NAME=Windows \
  -DCMAKE_C_COMPILER=$X-clang -DCMAKE_AR="$T/llvm-ar" -DCMAKE_RANLIB="$T/llvm-ranlib" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS="$M" -DCMAKE_INSTALL_PREFIX="$P" -DBUILD_SHARED_LIBS=OFF \
  -DBUILD_TESTS=OFF -DBUILD_EXAMPLES=OFF -DWITH_OPENMP=OFF -DWITH_LSR_BINDINGS=OFF \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 >/dev/null && make -j"$J" >/dev/null && make install >/dev/null)

# ffmpeg: everything off, then the cook's parts on.
rm -rf "$W/build/ffmpeg" && mkdir -p "$W/build/ffmpeg"
(cd "$W/build/ffmpeg" && PKG_CONFIG_PATH="$P/lib/pkgconfig" "$W/src/ffmpeg-8.1.4/configure" \
  --prefix="$P" --target-os=mingw32 --arch=x86_64 --enable-cross-compile \
  --cross-prefix=$X- --cc=$X-clang --cxx=$X-clang++ --pkg-config=pkg-config \
  --pkg-config-flags=--static --extra-cflags="-I$P/include" \
  --extra-ldflags="-L$P/lib -static" --extra-version=nfsu2-vita-lean \
  --enable-gpl --enable-libx264 --enable-libsoxr --enable-w32threads \
  --disable-everything --disable-autodetect --disable-network --disable-doc \
  --disable-ffplay --disable-ffprobe --disable-avdevice --disable-debug \
  --enable-protocol=file,pipe,fd \
  --enable-demuxer=rawvideo,pcm_s16le,h264 \
  --enable-decoder=rawvideo,pcm_s16le,h264 \
  --enable-parser=h264 \
  --enable-encoder=libx264,aac,rawvideo,pcm_s16le \
  --enable-muxer=h264,adts,framecrc \
  --enable-filter=scale,aresample,format,aformat,null,anull \
  && make -j"$J" >/dev/null && make install >/dev/null)
"$T/llvm-strip" "$P/bin/ffmpeg.exe"
ls -l "$P/bin/ffmpeg.exe"
