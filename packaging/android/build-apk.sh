#!/usr/bin/env bash
# Build the Android TV (NVIDIA Shield) APK into dist/, with the Android SDK's own tools
# (no Gradle): the game as a native library for 64- and 32-bit ARM, miniquad's Java
# activity plus the remote / controller bridge (ShieldPad.java), a TV manifest with a
# home-screen banner, signed with the release key.
#
# Needs: the Android SDK (build-tools, platform android-36, NDK), a JDK, cargo-ndk and
# the Rust targets aarch64-linux-android and armv7-linux-androideabi.
#   ANDROID_HOME   default ~/Android/Sdk          JAVA_HOME  default ~/Android/jdk
#   STARHIVE_SIGNING     folder with release.keystore and release.pass (one line: the
#                  password); default ../starhive-android-signing (outside the repo). Made on
#                  the first run if it isn't there: keep it safe, every future update
#                  must be signed with the same key.
#   STARHIVE_ABIS        default "arm64-v8a armeabi-v7a" (add x86_64 for the emulator)
#
# Usage: packaging/android/build-apk.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
APP="$PWD"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r MA MI PA <<<"$VERSION"
CODE=$((MA * 10000 + MI * 100 + PA))
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
export JAVA_HOME=${JAVA_HOME:-$HOME/Android/jdk}
export PATH="$JAVA_HOME/bin:$HOME/.cargo/bin:$PATH"
BT="$SDK/build-tools/$(ls "$SDK/build-tools" | sort -V | tail -1)"
JAR="$SDK/platforms/android-36/android.jar"
export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-$SDK/ndk/$(ls "$SDK/ndk" | sort -V | tail -1)}
SIGN=${STARHIVE_SIGNING:-$APP/../starhive-android-signing}
ABIS=${STARHIVE_ABIS:-arm64-v8a armeabi-v7a}
MQ=$(ls -d "$HOME"/.cargo/registry/src/*/miniquad-$(sed -n '/^name = "miniquad"$/{n;s/version = "\(.*\)"/\1/p}' Cargo.lock) | head -1)
W="$APP/target/apk"
rm -rf "$W" && mkdir -p "$W"/{crate,java,classes,dex,res,apk}

# 1. the game as a shared library (the same source, built as a cdylib)
{
  sed -n '1,/^\[profile\.dev\]/p' Cargo.toml | sed '$d' | sed 's/^\[package\]$/[package]\nautobins = false/'
  printf '[lib]\nname = "starhive"\npath = "%s/src/main.rs"\ncrate-type = ["cdylib"]\n\n' "$APP"
  sed -n '/^\[profile\.dev\]/,$p' Cargo.toml
} > "$W/crate/Cargo.toml"
cp Cargo.lock "$W/crate/"
T=()
for a in $ABIS; do T+=(-t "$a"); done
(cd "$W/crate" && CARGO_TARGET_DIR="$APP/target/android" cargo ndk "${T[@]}" -P 24 -o "$W/apk/lib" build --release --locked)
# (only the game's own library: its dependencies are already linked into it)
find "$W/apk/lib" -name '*.so' ! -name 'libstarhive.so' -delete

# 2. Java: miniquad's activity (with the bridge put in) and the bridge itself
sed -e "s/TARGET_PACKAGE_NAME/io.github.techytj.starhive/" \
    -e 's/LIBRARY_NAME/starhive/' \
    -e "/\/\/% MAIN_ACTIVITY_BODY/r packaging/android/activity-body.java" \
    -e '/\/\/% MAIN_ACTIVITY_ON_CREATE/a\        getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);' \
    "$MQ/java/MainActivity.java" > "$W/java/MainActivity.java"
cp "$MQ/java/QuadNative.java" packaging/android/ShieldPad.java packaging/android/ApkProvider.java "$W/java/"
javac -nowarn -Xlint:-options --release 11 -classpath "$JAR" -d "$W/classes" "$W"/java/*.java
"$BT/d8" --release --min-api 24 --lib "$JAR" --output "$W/dex" $(find "$W/classes" -name '*.class')

# 3. icons and the TV banner (made from the app icon and a gameplay picture)
python3 - "$APP" "$W/res" <<'EOF'
import sys, os
from PIL import Image, ImageDraw, ImageFont
app, res = sys.argv[1], sys.argv[2]
icon = Image.open(f"{app}/packaging/icons/starhive.png").convert("RGBA")
for d, px in [("mdpi", 48), ("hdpi", 72), ("xhdpi", 96), ("xxhdpi", 144), ("xxxhdpi", 192)]:
    os.makedirs(f"{res}/mipmap-{d}", exist_ok=True)
    icon.resize((px, px), Image.LANCZOS).save(f"{res}/mipmap-{d}/ic_launcher.png")
os.makedirs(f"{res}/drawable-xhdpi", exist_ok=True)
Image.open(f"{app}/packaging/android/banner.png").convert("RGB").save(f"{res}/drawable-xhdpi/banner.png")
EOF

# 4. pack, align and sign
sed -e "s/VERSION_CODE/$CODE/" -e "s/VERSION_NAME/$VERSION/" packaging/android/AndroidManifest.xml > "$W/AndroidManifest.xml"
"$BT/aapt2" compile --dir "$W/res" -o "$W/res.zip"
"$BT/aapt2" link -o "$W/base.apk" -I "$JAR" --manifest "$W/AndroidManifest.xml" "$W/res.zip"
cp "$W/dex/classes.dex" "$W/apk/"
(cd "$W/apk" && zip -q -r "$W/base.apk" classes.dex lib)
"$BT/zipalign" -f -p 4 "$W/base.apk" "$W/aligned.apk"
if [ ! -f "$SIGN/release.keystore" ]; then
  mkdir -p "$SIGN" && chmod 700 "$SIGN"
  # a password without look-alike characters (no O/0, I/l/1, S/5, Z/2, B/8, G/6)
  PASS=$(python3 -c "import secrets; print(''.join(secrets.choice('ACDEFHJKLMNPQRTUVWXYacdefhjkmnpqrtuvwxy3479') for _ in range(24)))")
  printf '%s\n' "$PASS" > "$SIGN/release.pass" && chmod 600 "$SIGN/release.pass"
  keytool -genkeypair -keystore "$SIGN/release.keystore" -alias starhive -keyalg RSA -keysize 4096 \
    -validity 36500 -storepass "$PASS" -keypass "$PASS" -dname "CN=STARHIVE, O=TechyTJ" >/dev/null
  echo "NEW SIGNING KEY: $SIGN/release.keystore (password in $SIGN/release.pass: $PASS)"
  echo "Back these up: every future update must be signed with the same key."
fi
mkdir -p dist
OUT="dist/STARHIVE-$VERSION-android-tv.apk"
"$BT/apksigner" sign --ks "$SIGN/release.keystore" --ks-key-alias starhive --ks-pass "file:$SIGN/release.pass" --out "$OUT" "$W/aligned.apk"
"$BT/apksigner" verify "$OUT"
ls -l "$OUT"
