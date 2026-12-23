#!/bin/sh
# Bangun APK: inti Rust untuk ponsel dan emulator, lalu aplikasinya. Hasil: dist/Madify-android.apk
# Perlu ANDROID_HOME (SDK 36 dan NDK), JDK 17, dan Rust.
set -e
cd "$(dirname "$0")"
: "${ANDROID_HOME:?isi dengan folder Android SDK}"
ndk=${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -n 1)}
bin=$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)
case "$(uname -s)" in MINGW* | MSYS*) cmd=.cmd ;; *) cmd= ;; esac
out=app/src/main/jniLibs
rm -rf $out
for t in aarch64:arm64-v8a x86_64:x86_64; do
    arch=${t%%:*}
    target=$arch-linux-android
    rustup target add $target
    up=$(echo $target | tr a-z- A-Z_)
    env "CARGO_TARGET_${up}_LINKER=$bin/${arch}-linux-android33-clang$cmd" \
        cargo build --release --locked --manifest-path core/Cargo.toml --target $target --target-dir core/target
    mkdir -p "$out/${t#*:}"
    cp core/target/$target/release/libmadify.so "$out/${t#*:}/"
done
sh ./gradlew --no-daemon -q assembleRelease
mkdir -p ../dist
cp app/build/outputs/apk/release/app-release.apk ../dist/Madify-android.apk
ls -l ../dist/Madify-android.apk
