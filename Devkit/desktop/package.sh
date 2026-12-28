#!/usr/bin/env bash
set -euo pipefail
unset CDPATH
cd "$(dirname "$0")"

features=capture
[[ "${LOOM_HOST_CAPTURE:-1}" == 0 ]] && features=desktop
export CARGO_PROFILE_RELEASE_LTO="${CARGO_PROFILE_RELEASE_LTO:-thin}"
out=dist/LoomDesktop
mkdir -p "$(dirname "$out")"
stage=$(mktemp -d "${out}.stage.XXXXXX")
staged="$stage/LoomDesktop"
mkdir -p "$staged"

old_out="$stage/old-LoomDesktop"
old_archive="$stage/old-LoomDesktop.tar.gz"
moved_out=0
moved_archive=0
installed_out=0
installed_archive=0
committed=0

rollback() {
    if (( committed == 0 && (moved_out || moved_archive || installed_out || installed_archive) )); then
        (( installed_out )) && rm -rf "$out"
        (( installed_archive )) && rm -f "$out.tar.gz"
        (( moved_out )) && mv "$old_out" "$out"
        (( moved_archive )) && mv "$old_archive" "$out.tar.gz"
    fi
    rm -rf "$stage"
}
trap rollback EXIT

case "$(uname -s)" in
    Darwin) export LOOM_PORTABLE=1; name=libloom_gpui.dylib; link=(-- -C "link-arg=-Wl,-install_name,@rpath/$name"); swift=() ;;
    Linux) name=libloom_gpui.so; link=(-- -C "link-arg=-Wl,-soname,$name"); swift=(--static-swift-stdlib -Xlinker --no-export-dynamic) ;;
    *) name=loom_gpui.dll; link=(-- -C "link-arg=-MANIFEST:EMBED,ID=2" -C "link-arg=-MANIFESTUAC:NO" -C "link-arg=-MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df'"); swift=() ;;
esac
if [[ "$name" == *.so ]] && pkg-config --atleast-version=1.0 libpipewire-0.3; then
    features+=,pipewire-camera
fi
if [[ "$name" == *.so && "$(getconf GNU_LIBC_VERSION | cut -d. -f2)" -ge 36 ]]; then
    swift+=(-Xswiftc -use-ld=lld -Xlinker -z -Xlinker nostart-stop-gc -Xlinker -z -Xlinker pack-relative-relocs)
fi

build_library() (
    cd ../gpui
    cargo rustc --release --locked --lib --crate-type cdylib --features "$features" \
        --message-format=json-render-diagnostics "$@" ${link[@]+"${link[@]}"} |
        python3 ../desktop/package-library.py "$name"
)

library=$(build_library)
avx2=
if [[ "$(uname -sm)" == "Linux x86_64" && "${LOOM_HOST_AVX2:-1}" != 0 ]]; then
    avx2=$(RUSTFLAGS="${RUSTFLAGS:-} -C target-cpu=x86-64-v3" \
        build_library --target x86_64-unknown-linux-gnu --target-dir "$library/x86-64-v3")
fi
if [[ "$name" == *.dll ]]; then
    library=$(cygpath -m "$library")
    cp "$library/loom_gpui.dll.lib" "$library/loom_gpui.lib"
fi
export LOOM_HOST_LIBRARY="$library"

swift build -c release ${swift[@]+"${swift[@]}"} ${LOOM_SWIFT_FLAGS:-}
products=$(swift build -c release --show-bin-path ${swift[@]+"${swift[@]}"} ${LOOM_SWIFT_FLAGS:-})
[[ "$name" == *.dll ]] && products=$(cygpath -u "$products")

cp "$library/$name" "$staged/"
if [[ -n "$avx2" ]]; then
    mkdir -p "$staged/glibc-hwcaps/x86-64-v3"
    cp "$avx2/$name" "$staged/glibc-hwcaps/x86-64-v3/"
fi
cp -R demo fixtures README.md "$staged/"
cp ../gpui/fonts/license.txt "$staged/IBM-Plex-license.txt"
cp ../gpui/unicode-license.txt "$staged/Unicode-license.txt"
[[ "$name" != *.dll ]] || cp ../gpui/fonts/flags-license.txt "$staged/Flags-license.txt"
[[ "$name" == *.dylib ]] || cp ../gpui/symbols/license.txt "$staged/Phosphor-license.txt"
for bundle in "$products"/Loom_*.bundle "$products"/Loom_*.resources; do
    [[ -e "$bundle" ]] && cp -R "$bundle" "$staged/"
done
[[ -d assets ]] && cp -R assets "$staged/"
[[ "$name" == *.dylib ]] || cp -R zoneinfo "$staged/"

if [[ "$name" == *.dll ]]; then
    cp "$products/LoomDesktop.exe" windows/LoomDesktop.exe.manifest "$staged/"
    runtime=$(dirname "$(cygpath -u "$(where.exe swiftCore.dll | head -1 | tr -d '\r')")")
    cp "$runtime"/*.dll "$staged/"
    for file in vcruntime140.dll vcruntime140_1.dll msvcp140.dll; do
        cp "$(cygpath -u "$SYSTEMROOT")/System32/$file" "$staged/"
    done
    if [[ -n "${FFMPEG_BIN:-}" ]]; then
        media=$(cygpath -u "$FFMPEG_BIN")
        cp "$media/ffmpeg.exe" "$media"/*.dll "$staged/"
        cp "$media/../LICENSE" "$staged/FFmpeg-license.txt"
    fi
else
    cp "$products/LoomDesktop" "$staged/"
    if [[ "$name" == *.so ]] && pkg-config --atleast-version=2.40 webkit2gtk-4.1; then
        (root="$PWD/$staged/webkit" && cd ../webkit && cargo install --path . --locked --no-track --root "$root")
        mv "$staged/webkit/bin/loom-webkit" "$staged/"
        rm -r "$staged/webkit"
    fi
    tar -czf "$stage/LoomDesktop.tar.gz" -C "$stage" LoomDesktop
fi

if [[ -e "$out" ]]; then mv "$out" "$old_out"; moved_out=1; fi
if [[ "$name" != *.dll && -e "$out.tar.gz" ]]; then mv "$out.tar.gz" "$old_archive"; moved_archive=1; fi
mv "$staged" "$out"; installed_out=1
if [[ "$name" != *.dll ]]; then mv "$stage/LoomDesktop.tar.gz" "$out.tar.gz"; installed_archive=1; fi
committed=1
echo "$out"
