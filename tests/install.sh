#!/usr/bin/env bash
# Run with bash tests/install.sh. Stop at the asset request, before installation.
set -euo pipefail

uname() {
    if [ "$1" = -s ]; then echo Linux; else echo x86_64; fi
}

curl() {
    case "$2" in
        */version/nightly.txt)
            echo 'VERSION=0.8.0-nightly.123+sha.abcdef
TAG=nightly
X86_64_UNKNOWN_LINUX_GNU_NAME=maa.tar.gz
X86_64_UNKNOWN_LINUX_GNU_SHA256=unused'
            ;;
        -o)
            if [ "$4" = "https://github.com/MaaAssistantArknights/maa-cli/releases/download/nightly/maa.tar.gz" ]; then
                exit 0
            fi
            echo "Unexpected download: $4" >&2
            exit 1
            ;;
        *) echo "Unexpected request: $2" >&2; exit 1 ;;
    esac
}

for channel in nightly alpha; do
    (
        # shellcheck source=install.sh
        source "$(dirname "$0")/../install.sh" --channel "$channel"
    )
done
