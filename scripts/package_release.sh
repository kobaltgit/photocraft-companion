#!/usr/bin/env bash
# PhotoCraft Companion - Multiplatform packaging script (Linux & macOS)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
VERSION="2.2.8"
# Compatible with ort = "2.0.0-rc.13" (unlike 1.20.0 in package_release.ps1 which caps at ORT API 20)
ORT_VERSION="${ORT_VERSION:-1.24.4}"
DIST_DIR="${ROOT_DIR}/dist"

cd "${ROOT_DIR}"

echo ">>> Building release binary (photocraft-companion)..."
cargo build --package companion_app --release -j 1

echo ">>> Building plugin registry and .pcpl packages..."
cargo run --package plugin_validator -j 1 -- --validate plugins --build-registry --package-plugins || true

mkdir -p "${DIST_DIR}"
OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"

fetch_ort_library() {
    local rid="$1"
    local lib_name="$2"
    local dest_path="target/release/${lib_name}"

    if [ -f "${dest_path}" ]; then
        echo ">>> Using cached ONNX Runtime library: ${dest_path}"
        return 0
    fi

    echo ">>> Fetching Microsoft.ML.OnnxRuntime ${ORT_VERSION} (${rid})..."
    local nupkg_url="https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/${ORT_VERSION}/microsoft.ml.onnxruntime.${ORT_VERSION}.nupkg"
    local temp_zip="target/ort-${ORT_VERSION}-${rid}.nupkg"
    local entry_path="runtimes/${rid}/native/${lib_name}"

    curl -fsSL -o "${temp_zip}" "${nupkg_url}"
    if command -v unzip >/dev/null 2>&1; then
        unzip -p "${temp_zip}" "${entry_path}" > "${dest_path}"
    else
        tar -xf "${temp_zip}" -C target "${entry_path}"
        cp "target/${entry_path}" "${dest_path}"
        rm -rf target/runtimes
    fi
    rm -f "${temp_zip}"
    chmod 0755 "${dest_path}"
}

if [ "${OS_NAME}" = "Darwin" ]; then
    echo ">>> Packaging for macOS..."
    case "${ARCH_NAME}" in
        x86_64) ORT_RID="osx-x64" ;;
        arm64|aarch64) ORT_RID="osx-arm64" ;;
        *) echo "Unsupported macOS architecture: ${ARCH_NAME}" >&2; exit 1 ;;
    esac

    ORT_LIB="libonnxruntime.dylib"
    fetch_ort_library "${ORT_RID}" "${ORT_LIB}"

    APP_BUNDLE="${DIST_DIR}/PhotoCraft Companion.app"
    rm -rf "${APP_BUNDLE}"
    mkdir -p "${APP_BUNDLE}/Contents/MacOS"
    mkdir -p "${APP_BUNDLE}/Contents/Resources"

    cp target/release/photocraft-companion "${APP_BUNDLE}/Contents/MacOS/"
    chmod +x "${APP_BUNDLE}/Contents/MacOS/photocraft-companion"
    cp "target/release/${ORT_LIB}" "${APP_BUNDLE}/Contents/MacOS/"
    chmod 0755 "${APP_BUNDLE}/Contents/MacOS/${ORT_LIB}"

    cp packaging/macos/Info.plist "${APP_BUNDLE}/Contents/"
    if [ -f assets/icon.icns ]; then
        cp assets/icon.icns "${APP_BUNDLE}/Contents/Resources/"
    fi
    cp -r plugins "${APP_BUNDLE}/Contents/Resources/"
    find "${APP_BUNDLE}/Contents/Resources/plugins" -type f -name '*.onnx' -delete
    if [ -f "${DIST_DIR}/registry.json" ]; then
        cp "${DIST_DIR}/registry.json" "${APP_BUNDLE}/Contents/Resources/" || true
    fi

    echo ">>> Signing macOS app bundle (ad-hoc)..."
    if command -v codesign >/dev/null 2>&1; then
        codesign --force --deep --sign - "${APP_BUNDLE}" || true
    fi

    # Portable tar.gz
    PORTABLE_ARCHIVE="${DIST_DIR}/PhotoCraft-Companion-v${VERSION}-macos-portable.tar.gz"
    tar -czf "${PORTABLE_ARCHIVE}" -C "${DIST_DIR}" "PhotoCraft Companion.app"
    echo ">>> macOS Portable archive created: ${PORTABLE_ARCHIVE}"

    # DMG installer if hdiutil is available
    if command -v hdiutil >/dev/null 2>&1; then
        DMG_STAGING="${DIST_DIR}/dmg_staging"
        rm -rf "${DMG_STAGING}"
        mkdir -p "${DMG_STAGING}"
        cp -r "${APP_BUNDLE}" "${DMG_STAGING}/"
        ln -s /Applications "${DMG_STAGING}/Applications"

        DMG_PATH="${DIST_DIR}/PhotoCraft-Companion-v${VERSION}-macos.dmg"
        hdiutil create -volname "PhotoCraft Companion" -srcfolder "${DMG_STAGING}" -ov -format UDZO "${DMG_PATH}"
        rm -rf "${DMG_STAGING}"
        echo ">>> macOS DMG installer created: ${DMG_PATH}"
    fi

elif [ "${OS_NAME}" = "Linux" ]; then
    echo ">>> Packaging for Linux..."
    case "${ARCH_NAME}" in
        x86_64)
            ORT_RID="linux-x64"
            PORTABLE_ARCH="linux-x86_64"
            DEB_ARCH="amd64"
            ;;
        aarch64|arm64)
            ORT_RID="linux-arm64"
            PORTABLE_ARCH="linux-arm64"
            DEB_ARCH="arm64"
            ;;
        *) echo "Unsupported Linux architecture: ${ARCH_NAME}" >&2; exit 1 ;;
    esac

    ORT_LIB="libonnxruntime.so"
    fetch_ort_library "${ORT_RID}" "${ORT_LIB}"

    PORTABLE_DIR="${DIST_DIR}/photocraft-companion-v${VERSION}-${PORTABLE_ARCH}-portable"
    rm -rf "${PORTABLE_DIR}"
    mkdir -p "${PORTABLE_DIR}"

    cp target/release/photocraft-companion "${PORTABLE_DIR}/"
    cp "target/release/${ORT_LIB}" "${PORTABLE_DIR}/"
    chmod 0755 "${PORTABLE_DIR}/${ORT_LIB}"
    cp -r plugins "${PORTABLE_DIR}/"
    find "${PORTABLE_DIR}/plugins" -type f -name '*.onnx' -delete
    if [ -f "${DIST_DIR}/registry.json" ]; then
        cp "${DIST_DIR}/registry.json" "${PORTABLE_DIR}/" || true
    fi
    cp README.md LICENSE "${PORTABLE_DIR}/"

    PORTABLE_ARCHIVE="${DIST_DIR}/PhotoCraft-Companion-v${VERSION}-${PORTABLE_ARCH}-portable.tar.gz"
    tar -czf "${PORTABLE_ARCHIVE}" -C "${DIST_DIR}" "photocraft-companion-v${VERSION}-${PORTABLE_ARCH}-portable"
    echo ">>> Linux Portable archive created: ${PORTABLE_ARCHIVE}"

    # Simple DEB package layout if dpkg-deb is available
    if command -v dpkg-deb >/dev/null 2>&1; then
        DEB_DIR="${DIST_DIR}/deb_pkg"
        rm -rf "${DEB_DIR}"
        mkdir -p "${DEB_DIR}/DEBIAN"
        mkdir -p "${DEB_DIR}/usr/bin"
        mkdir -p "${DEB_DIR}/usr/share/applications"
        mkdir -p "${DEB_DIR}/usr/share/icons/hicolor/scalable/apps"
        mkdir -p "${DEB_DIR}/usr/share/photocraft-companion/plugins"

        cat <<EOF > "${DEB_DIR}/DEBIAN/control"
Package: photocraft-companion
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: kobaltGIT <kobaltmail@gmail.com>
Depends: libc6 (>= 2.35), libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1, libssl3, libx11-6, libwayland-client0
Description: PhotoCraft Companion - floating toolstrip and AI plugin system
EOF

        cp target/release/photocraft-companion "${DEB_DIR}/usr/bin/"
        chmod 0755 "${DEB_DIR}/usr/bin/photocraft-companion"
        cp "target/release/${ORT_LIB}" "${DEB_DIR}/usr/share/photocraft-companion/"
        cp packaging/linux/photocraft-companion.desktop "${DEB_DIR}/usr/share/applications/"
        cp assets/icon.svg "${DEB_DIR}/usr/share/icons/hicolor/scalable/apps/photocraft-companion.svg"
        if [ -d plugins ]; then
            cp -r plugins/* "${DEB_DIR}/usr/share/photocraft-companion/plugins/" || true
            find "${DEB_DIR}/usr/share/photocraft-companion/plugins" -type f -name '*.onnx' -delete
        fi

        # dpkg-deb requires strict permissions
        chmod -R u=rwX,go=rX "${DEB_DIR}"
        chmod 0755 "${DEB_DIR}/DEBIAN"
        chmod 0644 "${DEB_DIR}/DEBIAN/control"
        chmod 0755 "${DEB_DIR}/usr/share/photocraft-companion/${ORT_LIB}"

        dpkg-deb --build "${DEB_DIR}" "${DIST_DIR}/PhotoCraft-Companion-v${VERSION}-linux-${DEB_ARCH}.deb"
        rm -rf "${DEB_DIR}"
        echo ">>> Linux DEB installer created: ${DIST_DIR}/PhotoCraft-Companion-v${VERSION}-linux-${DEB_ARCH}.deb"
    fi
fi

echo "=== Packaging Complete ==="
ls -lh "${DIST_DIR}"
