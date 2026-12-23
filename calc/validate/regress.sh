#!/usr/bin/env bash
# Runs every check that uses OpenOffice as the judge and prints one line per case.
# Usage (inside WSL): bash regress.sh [quick]   - "quick" skips the 198,532-formula workbook.
set -uo pipefail
calc="${CALC:-/mnt/c/Users/lavann/git/openoffice-web/calc}"
src="${AOO_SRC:-$HOME/aoo}"
work="$HOME/roundtrip"
bin="$HOME/calc-target/release"
rt() { bash <(tr -d '\r' < "$calc/validate/roundtrip.sh") "$@" 2>&1; }
summary() {
  grep -E 'formatting differences|content changes|stored results|differences from|rror|Traceback' |
    sed -E 's/formatting differences/format/; s/content changes/content/; s/stored results OpenOffice disagrees with/results/; s/differences from OpenOffice making the same edits itself/vs OpenOffice/' |
    tr '\n' ';'
}
case_() { printf '%s [%s]: ' "$(basename "$1")" "$(( $# - 1 )) edits"; rt "$@" | summary; echo; }

echo "== every test file, saved without edits"
total=0; clean=0
while IFS= read -r -d '' f; do
  [ "$(basename "$f")" = complex_19s.ods ] && continue
  total=$((total + 1))
  r=$(rt "$f" | summary)
  if [ "$r" = "format: 0;content: 0;results: 0;" ]; then clean=$((clean + 1)); else echo "  $(basename "$f"): $r"; fi
done < <(find "$src/main" "$src/test" -iname '*.ods' -not -path '*/openssl/*' -not -path '*/solver/*' -print0 | sort -z)
echo "  $clean of $total files with no difference"

echo "== typed edits"
t="$src/test"
case_ "$t/testgui/data/bvt/sort.ods" 'Sheet1.E1=250' 'Sheet1.B1=FALSE' 'Sheet1.B2=0' 'Sheet1.C2=new text' 'Sheet1.G12==SUM(E1:E3)' 'Sheet1.E12=12.5' 'Sheet1.A3=' 'Sheet1.D1=42' 'Sheet1.A4=text over a number' 'Sheet1.B11=1'
case_ "$src/main/odk/examples/java/ToDo/ToDo.ods" 'ToDo.H5=2026-12-25' 'ToDo.I5=46100' 'ToDo.C13=Days needed' 'ToDo.L40=hello' 'ToDo.L41==I5-H5' 'ToDo.A14=First feature' 'ToDo.C14=3'
case_ "$t/odf-validate/fixtures/chart-shapes/chart-shapes.ods" 'Sheet1.A1=10' 'Sheet1.B3==A1*A2'
case_ "$src/main/odk/examples/basic/sheet/adapting_to_euroland.ods" 'Tabelle1.A3=7.5' 'Tabelle1.B4=100' 'Tabelle2.A3=1234' 'Tabelle1.A7==SUM(A3:A5)'
case_ "$t/testgui/data/sc/sample_topN3.ods" 'A.B2=57' 'A.B3=203'
case_ "$t/odf-validate/fixtures/normal-values5b/normal5b.ods" 'Sheet1.B2=10' 'Sheet1.C4==B2+B3' 'Sheet1.A1=corner'

echo "== copy, move, fill and sort"
"$bin/edit" --new "$work/base.ods" Sheet1.A1=5 Sheet1.A2=3 Sheet1.A3=9 Sheet1.A4=1 Sheet1.A5=7 Sheet1.A6=2 \
  Sheet1.B1=pear Sheet1.B2=Apple Sheet1.B3=fig Sheet1.B4=banana Sheet1.B5=Cherry Sheet1.B6=date \
  'Sheet1.C1==A1*2' 'Sheet1.C2==A2*2' 'Sheet1.C3==A3*2' 'Sheet1.C4==A4*2' 'Sheet1.C5==A5*2' 'Sheet1.C6==A6*2' \
  'Sheet1.D1==$A$1+A1' 'Sheet1.D2==$A$1+A2' 'Sheet1.D3==$A3+B$1&""' 'Sheet1.D4==SUM(A1:A4)' 'Sheet1.D5==SUM($A$1:A5)' 'Sheet1.D6==C5+C6' \
  'Sheet1.E1==SUM(A1:A6)' 'Sheet1.E2==A1+A2' 'Sheet1.E3==SUM(A1:A2)' 'Sheet1.E4==A6' \
  Sheet1.F1=10 Sheet1.F2=x Sheet1.F4=-4 Sheet1.F5=TRUE Sheet1.F6=Zebra >/dev/null
b="$work/base.ods"
case_ "$b" '@copy=Sheet1.C1:D2>G1' '@copy=Sheet1.C1>H1:H6' '@copy=Sheet1.D3:D5>J8' '@copy=Sheet1.F5>I1:I3'
case_ "$b" '@move=Sheet1.A1:A2>K1'
case_ "$b" '@move=Sheet1.C1:F6>C10'
case_ "$b" '@sort=Sheet1.A1:D6>B-'
case_ "$b" '@sort=Sheet1.A1:F6>F+' 'Sheet1.D1=0'
case_ "$b" '@sort=Sheet1.A1:F6>F-' 'Sheet1.D1=0'
case_ "$t/testgui/data/bvt/sort.ods" '@sort=Sheet1.A1:E10>A+'
case_ "$t/testgui/data/bvt/sort.ods" '@sort=Sheet1.A1:E10>C-' '@copy=Sheet1.A1:E2>A14' '@move=Sheet1.E1:E10>G1'
case_ "$src/main/odk/examples/basic/sheet/adapting_to_euroland.ods" '@copy=Tabelle1.A3:E5>A9' '@move=Tabelle1.A3:B4>G3' '@sort=Tabelle1.A9:E11>A-'

echo "== insert and delete rows and columns, saved back into the formatted file"
case_ "$b" '@insrows=Sheet1.3>2'
case_ "$b" '@delrows=Sheet1.2>2'
case_ "$b" '@inscols=Sheet1.B>1'
case_ "$b" '@delrows=Sheet1.1>6'
case_ "$b" '@insrows=Sheet1.1>1' '@delcols=Sheet1.C>2' '@inscols=Sheet1.A>3' '@delrows=Sheet1.4>1' 'Sheet1.A1==SUM(D2:D7)'
m="$src/main"
case_ "$t/testgui/data/bvt/sort.ods" '@insrows=Sheet1.3>1'
case_ "$t/testgui/data/bvt/sort.ods" '@inscols=Sheet1.C>1'
case_ "$t/testgui/data/bvt/sort.ods" '@delrows=Sheet1.2>1' '@delcols=Sheet1.B>1' '@insrows=Sheet1.1>2' '@inscols=Sheet1.A>1' 'Sheet1.A1=top left' 'Sheet1.C2=7'
case_ "$m/odk/examples/java/ToDo/ToDo.ods" '@insrows=ToDo.5>1' '@inscols=ToDo.C>1'
case_ "$m/odk/examples/java/ToDo/ToDo.ods" '@insrows=ToDo.14>2' '@delrows=ToDo.3>1' '@delcols=ToDo.E>2' 'ToDo.A20=typed after' '@insrows=ToDo.9>1' '@inscols=ToDo.I>1'
case_ "$m/odk/examples/java/ToDo/ToDo.ods" '@inscols=ToDo.B>2' '@insrows=ToDo.7>2' '@inscols=ToDo.G>3'
case_ "$t/odf-validate/fixtures/normal-values5b/normal5b.ods" '@insrows=Sheet1.1>1' '@inscols=Sheet1.B>2' '@delrows=Sheet1.4>1'
case_ "$t/odf-validate/fixtures/normal-values5b/normal5b.ods" '@delrows=Sheet1.1>12'
case_ "$t/odf-validate/fixtures/normal-values5b/normal5b.ods" '@delcols=Sheet1.A>8' 'Sheet1.A1=kept'
case_ "$t/odf-validate/fixtures/normal-values5b/normal5b.ods" '@inscols=Sheet1.A>2' '@insrows=Sheet1.1>3'
case_ "$t/odf-validate/fixtures/chart-shapes/chart-shapes.ods" '@insrows=Sheet1.2>2' '@inscols=Sheet1.A>1'
case_ "$t/odf-validate/fixtures/chart-shapes/chart-shapes.ods" '@delrows=Sheet1.1>1' '@delcols=Sheet1.A>1' '@insrows=Sheet1.2>1'
case_ "$m/odk/examples/basic/sheet/adapting_to_euroland.ods" '@insrows=Tabelle1.4>1' '@delcols=Tabelle1.B>1' '@insrows=Tabelle2.1>3'
case_ "$t/testgui/data/sc/sample_topN3.ods" '@insrows=A.10>5' '@delrows=A.100>20' '@inscols=A.C>1'
case_ "$t/testgui/data/pvt/plain_11s.ods" '@insrows=Table 1.2>3' '@delcols=Table 1.B>1' '@delrows=Table 2.1>4' '@inscols=Table 3.A>2'
case_ "$t/testgui/data/pvt/plain_11s.ods" '@delcols=Table 1.A>6' '@delrows=Table 2.1>700'
case_ "$t/testgui/data/svt/64K_Chart1.ods" '@insrows=Sheet1.2>3' '@delcols=Sheet1.A>1'
echo "== known difference: the formulas match, but OpenOffice shows a different error for a broken reference"
case_ "$b" '@delcols=Sheet1.A>1'
case_ "$b" '@copy=Sheet1.C2>A9'

if [ "${1:-}" != quick ]; then
  echo "== the 198,532-formula workbook"
  case_ "$t/testgui/data/pvt/complex_19s.ods" 'BinaryArithmeticOperator.A13=7' 'BinaryArithmeticOperator.A16=-3.5'
fi
