#!/usr/bin/env bash
# Build Collatus for macOS on this Mac.
#
#   scripts/release-mac.sh             signed + notarized DMG, and App Store .pkg
#   scripts/release-mac.sh --app-store  Mac App Store .pkg only
#   scripts/release-mac.sh --unsigned  unsigned DMG only (for local testing)
#
# Output goes to release/ (not committed):
#   Collatus_<version>_universal.dmg   for direct download (Developer ID, notarized)
#   Collatus_<version>_appstore.pkg    for the Mac App Store — upload with Apple's
#                                      Transporter app (drag the file in, Deliver)
#
# One-time setup for signed builds:
#   - Keychain holds: Developer ID Application, Apple Distribution, and
#     Mac Installer Distribution certificates with their private key
#   - Notary credentials stored as keychain profile "collatus-notary"
#   - signing/*.provisionprofile (Mac App Store Connect profile)
set -euo pipefail
cd "$(dirname "$0")/.."

MODE=${1:---all}
case "$MODE" in
  --all|--app-store|--unsigned) ;;
  *) echo "Usage: $0 [--all|--app-store|--unsigned]" >&2; exit 2 ;;
esac

VERSION=$(node -p "require('./package.json').version")
TARGET=universal-apple-darwin
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$PWD/src-tauri/target/packaging"}
BUNDLE_DIR="$CARGO_TARGET_DIR/$TARGET/release/bundle"
APP="$BUNDLE_DIR/macos/Collatus.app"
OUT=release
NOTARY_PROFILE=collatus-notary
mkdir -p "$OUT"

step() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
fail() { printf '\n\033[1;31mError: %s\033[0m\n' "$*" >&2; exit 1; }

identity() {
  security find-identity -v | grep -m1 -E "$1" | sed -E 's/.*"(.*)"/\1/' || true
}

make_dmg() {  # make_dmg <app> <dmg>
  local staging
  staging=$(mktemp -d)
  cp -R "$1" "$staging/"
  ln -s /Applications "$staging/Applications"
  rm -f "$2"
  hdiutil create -quiet -volname "Collatus" -srcfolder "$staging" -ov -format UDZO "$2"
  rm -rf "$staging"
}

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null

# ── Unsigned (testing) ──────────────────────────────────────────────────
if [[ "$MODE" == --unsigned ]]; then
  step "Building unsigned universal app"
  npm run tauri build -- --target "$TARGET" --bundles app
  DMG="$OUT/Collatus_${VERSION}_universal_unsigned.dmg"
  make_dmg "$APP" "$DMG"
  step "Done: $DMG"
  exit 0
fi

# ── Preflight ───────────────────────────────────────────────────────────
step "Checking signing setup"
MAS_APP=$(identity 'Apple Distribution')
MAS_PKG=$(identity '(Mac Installer Distribution|3rd Party Mac Developer Installer)')
PROFILE=$(ls signing/*.provisionprofile 2>/dev/null | head -1 || true)
[[ -n "$MAS_APP" ]] || fail "No 'Apple Distribution' certificate in your keychain."
[[ -n "$MAS_PKG" ]] || fail "No 'Mac Installer Distribution' certificate in your keychain."
[[ -n "$PROFILE" ]] || fail "No provisioning profile found in signing/."
TEAM_ID=$(sed -E 's/.*\(([A-Z0-9]{10})\)$/\1/' <<<"$MAS_APP")
[[ "$TEAM_ID" =~ ^[A-Z0-9]{10}$ ]] || fail "Cannot determine team from $MAS_APP."
echo "  App Store app: $MAS_APP"
echo "  App Store pkg: $MAS_PKG"
echo "  Team ID:       $TEAM_ID"
echo "  Profile:       $PROFILE"

# ── Direct download: Developer ID, notarized ────────────────────────────
if [[ "$MODE" == --all ]]; then
  DEVID=$(identity 'Developer ID Application')
  [[ -n "$DEVID" ]] || fail "No Developer ID Application certificate in your keychain."
  xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" >/dev/null 2>&1 \
    || fail "Set up the $NOTARY_PROFILE keychain profile for notarization."
  step "Building universal app (Developer ID)"
  APPLE_SIGNING_IDENTITY="$DEVID" npm run tauri build -- --target "$TARGET" --bundles app
  DMG="$OUT/Collatus_${VERSION}_universal.dmg"
  step "Creating, signing and notarizing $DMG (this can take a few minutes)"
  make_dmg "$APP" "$DMG"
  codesign --force --timestamp --sign "$DEVID" "$DMG"
  xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG"
  spctl --assess --type open --context context:primary-signature --verbose "$DMG"
fi

# ── Mac App Store: sandboxed, Apple Distribution ────────────────────────
step "Re-bundling for the Mac App Store"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
security cms -D -i "$PROFILE" > "$WORK/profile.plist"
APP_ID=$(/usr/libexec/PlistBuddy -c 'Print Entitlements:com.apple.application-identifier' "$WORK/profile.plist")
PROFILE_TEAM=$(/usr/libexec/PlistBuddy -c 'Print TeamIdentifier:0' "$WORK/profile.plist")
[[ "$PROFILE_TEAM" == "$TEAM_ID" && "${APP_ID#*.}" == org.erikannotations.collatus ]] \
  || fail "Provisioning profile does not match the distribution team and Collatus bundle ID."
sed -e "s/TEAM_ID/$TEAM_ID/g" -e "s/APP_IDENTIFIER/$APP_ID/g" src-tauri/macos/Entitlements.appstore.plist > "$WORK/Entitlements.plist"
plutil -lint -s "$WORK/Entitlements.plist"
# For subsequent uploads set BUILD_NUMBER to the next App Store build number.
BUILD_NUMBER=${BUILD_NUMBER:-1}
cat > "$WORK/tauri.appstore.conf.json" <<EOF
{
  "bundle": {
    "macOS": {
      "entitlements": "$WORK/Entitlements.plist",
      "bundleVersion": "$BUILD_NUMBER",
      "files": { "embedded.provisionprofile": "$PWD/$PROFILE" }
    }
  }
}
EOF
APPLE_SIGNING_IDENTITY="$MAS_APP" npm run tauri build -- --bundles app --target "$TARGET" \
  --config "$WORK/tauri.appstore.conf.json"
cmp "$PROFILE" "$APP/Contents/embedded.provisionprofile" || fail "Embedded profile differs from the selected profile."
# Tauri can copy the app icon with owner-only permissions.
chmod 644 "$APP/Contents/Resources/icon.icns"
chmod -R a+rX "$APP"
codesign --verify --strict --verbose=2 "$APP"
codesign -d --entitlements - "$APP" 2>/dev/null | grep -q app-sandbox || fail "App Store build is not sandboxed."

PKG="$OUT/Collatus_${VERSION}_appstore.pkg"
productbuild --sign "$MAS_PKG" --component "$APP" /Applications "$WORK/Collatus.pkg"
pkgutil --check-signature "$WORK/Collatus.pkg"
pkgutil --expand-full "$WORK/Collatus.pkg" "$WORK/expanded"
PACKAGED_APP=("$WORK"/expanded/*.pkg/Payload/Collatus.app)
unreadable=$(find "${PACKAGED_APP[0]}" \( -type f ! -perm -0444 -o -type d ! -perm -0555 \) -print)
[[ -z "$unreadable" ]] || fail "Inaccessible paths in installer payload: $unreadable"
codesign --verify --deep --strict "${PACKAGED_APP[0]}"
mv -f "$WORK/Collatus.pkg" "$PKG"

step "Done"
if [[ "$MODE" == --all ]]; then echo "  Direct download: $DMG"; fi
echo "  App Store:       $PKG  (build $BUILD_NUMBER)"
echo
echo "Upload the .pkg with Apple's Transporter app: open it, sign in, drag the .pkg in, click Deliver."
