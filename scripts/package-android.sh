#!/usr/bin/env bash
# X_PEM aceita a chave e o certificado do APK. Sem ela, o xbuild assina para teste.
set -euo pipefail
raiz=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
versao=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$raiz/Cargo.toml" | head -n 1)
if [[ ! "$versao" =~ ^(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$ ]]; then
    printf 'Versão inválida para o APK: %s\n' "$versao" >&2
    exit 1
fi
codigo=$(( BASH_REMATCH[1] * 1000000 + BASH_REMATCH[2] * 1000 + BASH_REMATCH[3] ))
manifesto="$raiz/mobile/manifest.yaml"
if (( codigo <= 0 || codigo > 2100000000 )) ||
    ! grep -Fxq "    version_name: \"$versao\"" "$manifesto" ||
    ! grep -Fxq "    version_code: $codigo" "$manifesto"; then
    printf 'Ajuste version_name para %s e version_code para %s em mobile/manifest.yaml.\n' "$versao" "$codigo" >&2
    exit 1
fi

mkdir -p "$raiz/dist"
cd "$raiz/mobile"
export RUSTC_WRAPPER="$raiz/scripts/xbuild-android-rustc.sh"

if (( $# == 0 )); then
    set -- arm64 x86_64
fi
for abi in "$@"; do
    case "$abi" in
        arm64) arch=arm64; target=aarch64-linux-android ;;
        x86_64) arch=x64; target=x86_64-linux-android ;;
        *) printf 'Arquitetura inválida: %s\n' "$abi" >&2; exit 1 ;;
    esac
    rustup target add "$target"
    destino="$raiz/mobile/target/apks/$abi"
    x build --release --platform android --arch "$arch" --format apk --target-dir "$destino"
    cp "$destino/x/release/android/flounder-mobile.apk" "$raiz/dist/Flounder-$versao-$abi.apk"
done
