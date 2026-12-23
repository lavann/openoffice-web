#!/usr/bin/env bash
# Run as user aoo inside WSL. Shallow clone of Apache OpenOffice trunk onto the Linux file system.
set -euo pipefail

cd "$HOME"
if [ ! -d aoo/.git ]; then
    git clone --depth 1 --branch trunk https://github.com/apache/openoffice.git aoo
fi
cd aoo
echo "source commit: $(git rev-parse HEAD) $(git log -1 --format=%cI)"
echo "size: $(du -sh --exclude=.git . | cut -f1) working tree, $(du -sh .git | cut -f1) .git"
