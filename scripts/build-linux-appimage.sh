#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
ARCH="${ARCH:-x86_64}"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/dist}"
APPDIR="${APPDIR_WORK:-/tmp/velvet-AppDir}"
APPIMAGE_OUT="$OUT_DIR/Velvet-${VERSION}-${ARCH}.AppImage"

echo "==> Building Velvet ${VERSION} Linux AppImage (${ARCH})"

if [ "${SKIP_CARGO_BUILD:-0}" != "1" ]; then
    cargo build --release -p velvet-native --bin velvet
fi

BIN_PATH="${CARGO_TARGET_DIR:-$ROOT_DIR/target}/release/velvet"
if [ ! -x "$BIN_PATH" ]; then
    echo "ERROR: Compiled binary not found at $BIN_PATH" >&2
    exit 1
fi

rm -rf "$APPDIR"
mkdir -p \
    "$APPDIR/usr/bin" \
    "$APPDIR/usr/lib" \
    "$APPDIR/usr/lib/fallback" \
    "$APPDIR/usr/share/velvet/shaders" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
    "$OUT_DIR"

cp "$BIN_PATH" "$APPDIR/usr/bin/velvet"
chmod 0755 "$APPDIR/usr/bin/velvet"

if [ -d "$ROOT_DIR/assets/shaders" ]; then
    cp -r "$ROOT_DIR/assets/shaders/." "$APPDIR/usr/share/velvet/shaders/"
fi

cp "$ROOT_DIR/crates/velvet-native/assets/icon.png" \
   "$APPDIR/usr/share/icons/hicolor/512x512/apps/io.github.vyrdez.velvet.png"
cp "$ROOT_DIR/crates/velvet-native/assets/icon.png" \
   "$APPDIR/io.github.vyrdez.velvet.png"
ln -sf "io.github.vyrdez.velvet.png" "$APPDIR/.DirIcon"

cp "$ROOT_DIR/packaging/linux/io.github.vyrdez.velvet.desktop" \
   "$APPDIR/usr/share/applications/io.github.vyrdez.velvet.desktop"
cp "$ROOT_DIR/packaging/linux/io.github.vyrdez.velvet.desktop" \
   "$APPDIR/io.github.vyrdez.velvet.desktop"

cp "$ROOT_DIR/packaging/linux/AppRun" "$APPDIR/AppRun"
chmod 0755 "$APPDIR/AppRun"

# Optional yt-dlp bundle if provided
if [ -n "${APPIMAGE_YTDLP_PATH:-}" ] && [ -f "$APPIMAGE_YTDLP_PATH" ]; then
    cp "$APPIMAGE_YTDLP_PATH" "$APPDIR/usr/bin/yt-dlp"
    chmod 0755 "$APPDIR/usr/bin/yt-dlp"
fi

# Locate libmpv.so.2 (or libmpv.so.1) on the build system
LIBMPV_SRC=""
for candidate in \
    /usr/lib/x86_64-linux-gnu/libmpv.so.2 \
    /usr/lib64/libmpv.so.2 \
    /usr/lib/libmpv.so.2 \
    /usr/lib/x86_64-linux-gnu/libmpv.so.1 \
    /usr/lib64/libmpv.so.1 \
    /usr/lib/libmpv.so.1; do
    if [ -e "$candidate" ]; then
        LIBMPV_SRC="$candidate"
        break
    fi
done

if [ -z "$LIBMPV_SRC" ]; then
    LIBMPV_SRC="$(ldconfig -p | awk '/libmpv\.so\.2/ { print $NF; exit }')"
fi

if [ -z "$LIBMPV_SRC" ] || [ ! -e "$LIBMPV_SRC" ]; then
    echo "ERROR: libmpv.so.2 not found on build host (install libmpv-dev / libmpv2)" >&2
    exit 1
fi

echo "==> Bundling libmpv from $LIBMPV_SRC"
LIBMPV_SONAME="$(basename "$LIBMPV_SRC")"
cp -L "$LIBMPV_SRC" "$APPDIR/usr/lib/$LIBMPV_SONAME"

# Bundle non-base-system shared libraries needed by velvet & libmpv
# (Excludes core glibc, GPU/Mesa/GL/EGL/Wayland/X11, GTK/GLib/Pango/Cairo, DBus, Pulse/ALSA/PipeWire,
#  Fontconfig/FreeType, libstdc++/libgcc_s so the AppImage stays portable across Linux distros.)
is_excluded_lib() {
    case "$1" in
        linux-vdso.so*|ld-linux*.so*|libc.so*|libm.so*|libdl.so*|librt.so*|libpthread.so*|libresolv.so*|libutil.so*|libnsl.so*|libcrypt.so*) return 0 ;;
        libgcc_s.so*|libstdc++.so*|libgomp.so*) return 0 ;;
        libGL.so*|libGLX.so*|libGLdispatch.so*|libEGL.so*|libGLESv2.so*|libOpenGL.so*|libdrm.so*|libgbm.so*|libvulkan.so*|libva*.so*|libvdpau.so*) return 0 ;;
        libX11*.so*|libXext.so*|libXrender.so*|libXfixes.so*|libXrandr.so*|libXi.so*|libXcursor.so*|libXinerama.so*|libXdamage.so*|libXcomposite.so*|libXxf86vm.so*|libXss.so*|libXau.so*|libXdmcp.so*|libxcb*.so*|libxshmfence.so*) return 0 ;;
        libwayland-*.so*|libxkbcommon*.so*) return 0 ;;
        libasound.so*|libpulse*.so*|libpipewire-*.so*|libjack.so*|libsndio.so*) return 0 ;;
        libdbus-1.so*|libsystemd.so*|libudev.so*) return 0 ;;
        libgtk-3.so*|libgdk-3.so*|libgdk_pixbuf-2.0.so*|libgio-2.0.so*|libglib-2.0.so*|libgmodule-2.0.so*|libgobject-2.0.so*|libpango*.so*|libcairo*.so*|libatk*.so*|libharfbuzz.so*|libfribidi.so*|libepoxy.so*) return 0 ;;
        libfontconfig.so*|libfreetype.so*|libexpat.so*|libz.so*|libuuid.so*|libmount.so*|libblkid.so*|libselinux.so*|libpcre*.so*|libffi.so*|libgpg-error.so*|libgcrypt.so*|libcap.so*|liblz4.so*|liblzma.so*|libzstd.so*|libbz2.so*) return 0 ;;
        libthai.so*|libdatrie.so*|libgraphite2.so*|libpixman-1.so*|libpng16.so*) return 0 ;;
        *) return 1 ;;
    esac
}

bundle_deps() {
    local target="$1"
    ldd "$target" 2>/dev/null | awk '/=> \// { print $1 " " $3 }' | while read -r soname libpath; do
        if [ -z "$libpath" ] || [ ! -e "$libpath" ]; then
            continue
        fi
        if is_excluded_lib "$soname"; then
            continue
        fi
        if [ ! -e "$APPDIR/usr/lib/$soname" ]; then
            cp -L "$libpath" "$APPDIR/usr/lib/$soname"
        fi
    done
}

bundle_deps "$APPDIR/usr/bin/velvet"
bundle_deps "$APPDIR/usr/lib/$LIBMPV_SONAME"
# Second pass for transitive deps of bundled libs (e.g. libavcodec -> codecs)
for _pass in 1 2; do
    for so in "$APPDIR/usr/lib"/*.so*; do
        [ -f "$so" ] || continue
        bundle_deps "$so"
    done
done

# Optional X11 xkbcommon fallback for minimal Linux distros missing libxkbcommon-x11-0 / libxcb-xkb1
for fallback_so in libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    for dir in /usr/lib/x86_64-linux-gnu /usr/lib64 /usr/lib; do
        if [ -e "$dir/$fallback_so" ]; then
            cp -L "$dir/$fallback_so" "$APPDIR/usr/lib/fallback/$fallback_so"
            break
        fi
    done
done

# Ensure appimagetool is available
APPIMAGETOOL="${APPIMAGETOOL:-}"
if [ -z "$APPIMAGETOOL" ]; then
    if command -v appimagetool >/dev/null 2>&1; then
        APPIMAGETOOL="$(command -v appimagetool)"
    else
        APPIMAGETOOL="/tmp/appimagetool-${ARCH}.AppImage"
        if [ ! -x "$APPIMAGETOOL" ]; then
            echo "==> Downloading appimagetool (${ARCH})..."
            curl -fsSL -o "$APPIMAGETOOL" \
                "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
            chmod 0755 "$APPIMAGETOOL"
        fi
    fi
fi

echo "==> Packaging $APPIMAGE_OUT"
rm -f "$APPIMAGE_OUT" "$APPIMAGE_OUT.sha256"
ARCH="$ARCH" "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$APPIMAGE_OUT"
chmod 0755 "$APPIMAGE_OUT"

(cd "$OUT_DIR" && sha256sum "$(basename "$APPIMAGE_OUT")" > "$(basename "$APPIMAGE_OUT").sha256")
ls -lh "$APPIMAGE_OUT" "$APPIMAGE_OUT.sha256"
cat "$APPIMAGE_OUT.sha256"
