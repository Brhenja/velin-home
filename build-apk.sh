#!/usr/bin/env bash
# Requiere: ANDROID_HOME, ANDROID_NDK_HOME (r28+), JDK 17+, cargo-ndk, zip
set -euo pipefail
cd "$(dirname "$0")"
BT=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
JAR=$(ls "$ANDROID_HOME"/platforms/*/android.jar | sort -V | tail -1)
export ANDROID_JAR="$JAR" ANDROID_NDK_ROOT="$ANDROID_NDK_HOME"; rm -rf build && mkdir -p build/apk/lib
cargo ndk -t armeabi-v7a --platform 26 -o build/apk/lib build --release
"$BT/aapt2" link -o build/base.apk --manifest android/AndroidManifest.xml -I "$JAR" \
  --min-sdk-version 26 --target-sdk-version 35
mkdir -p build/classes
javac -source 8 -target 8 -classpath "$JAR" -d build/classes java/dev/velin/home/*.java
"$BT/d8" --min-api 26 --lib "$JAR" --output build/apk $(find build/classes -name '*.class')
(cd build/apk && zip -qr ../base.apk lib classes.dex)
"$BT/zipalign" -f -p 4 build/base.apk build/aligned.apk
[ -f debug.keystore ] || keytool -genkeypair -keystore debug.keystore -storepass android \
  -keypass android -alias debug -keyalg RSA -validity 10000 -dname CN=Debug
"$BT/apksigner" sign --ks debug.keystore --ks-pass pass:android --out build/velin-home.apk build/aligned.apk
