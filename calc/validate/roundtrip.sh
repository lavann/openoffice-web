#!/usr/bin/env bash
# Edits a spreadsheet with the engine, then opens the original and the saved copy in real
# OpenOffice and reports what changed. Usage: roundtrip.sh IN.ods [Sheet.A1=text ...]
set -euo pipefail
calc="${CALC:-/mnt/c/Users/lavann/git/openoffice-web/calc}"
office="$HOME/aoo-bin/opt/openoffice4/program"
bin="$HOME/calc-target/release"
work="$HOME/roundtrip"
mkdir -p "$work"
src="$1"
shift
name="$(basename "$src" .ods)"
cp "$src" "$work/$name-original.ods"
"$bin/edit" "$src" "$work/$name-saved.ods" "$@"

if ! pgrep -f 'soffice.bin.*port=2002' >/dev/null; then
  "$office/soffice" -headless -invisible -norestore -nofirststartwizard \
    '-accept=socket,host=127.0.0.1,port=2002,tcpNoDelay=1;urp;' >/dev/null 2>&1 &
fi
for kind in original saved; do
  "$office/python" "$calc/validate/aoo_dump.py" "$work/$name-$kind.ods" "$work/$name-$kind.json"
done
reference=()
if [ $# -gt 0 ]; then
  # The same edits made by OpenOffice itself, to compare the engine's result against.
  "$office/python" "$calc/validate/aoo_dump.py" "$work/$name-original.ods" "$work/$name-reference.json" "$@"
  reference=("$work/$name-reference.json")
fi
python3 "$calc/validate/compare.py" "$work/$name-original.json" "$work/$name-saved.json" "${reference[@]}"
