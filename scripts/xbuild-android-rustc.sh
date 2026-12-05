#!/usr/bin/env bash
# O xbuild 0.2.0 passa o alvo ARM64 ao linker mesmo em builds Android x86_64.
set -euo pipefail
rustc=$1
shift
args=("$@")
for arg in "${args[@]}"; do
    if [[ "$arg" == x86_64-linux-android || "$arg" == --target=x86_64-linux-android ]]; then
        for i in "${!args[@]}"; do
            args[i]=${args[i]/link-arg=--target=aarch64-linux-android/link-arg=--target=x86_64-linux-android}
        done
        break
    fi
done
exec "$rustc" "${args[@]}"
