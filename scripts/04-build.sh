#!/usr/bin/env bash
# Run as user aoo inside WSL. Full native build; produces a ready-to-run install tree.
set -uo pipefail

cd "$HOME/aoo/main"
# shellcheck disable=SC1091
source ./LinuxX86-64Env.Set.sh
cd instsetoo_native
echo "build start: $(date -u +%FT%TZ)"
# "build" is a shell alias in the env file; aliases are not expanded in scripts.
perl "$SOLARENV/bin/build.pl" --all -P4 -- -P2
rc=$?
echo "build end: $(date -u +%FT%TZ) rc=$rc"
exit $rc
