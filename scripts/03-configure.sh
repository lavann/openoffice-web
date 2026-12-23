#!/usr/bin/env bash
# Run as user aoo inside WSL. Lean native configuration: the baseline for the browser target.
# Java stays on here: --without-java configures (with patch 0001) but ridljar and jvmfwk still fail.
set -euo pipefail

# Apply local patches that are not already applied.
for p in /mnt/c/Users/lavann/git/openoffice-web/patches/*.patch; do
    if git -C "$HOME/aoo" apply --check "$p" 2>/dev/null; then
        git -C "$HOME/aoo" apply "$p"
    fi
done

cd "$HOME/aoo/main"
autoconf
./configure \
    --with-dmake-url=https://github.com/jimjag/dmake/archive/v4.13.2/dmake-4.13.2.tar.gz \
    --disable-epm \
    --with-package-format=installed \
    --disable-odk \
    --disable-gconf \
    --disable-unit-tests \
    --disable-bundled-dictionaries \
    --disable-online-update \
    --with-lang=en-US
./bootstrap
ls -1 ./*.Set.sh
