cd "$(dirname "$0")"; mkdir -p png; python3 ds.py >/dev/null || exit 1
r(){ timeout 80 blood-browser screenshot --viewport 1600x$2 $3 -o png/$1.png file://$PWD/$1.html >/dev/null 2>&1; }
for n in 1-colour 2-type 3-icons 4-components 5-blocks 11-your-fonts 12-accents 13-serifs 14-code-and-diagrams; do r $n 860 --full-page & done; wait
for n in 6-note-light 6-note-dark 7-board-light 8-table-dark 9-fonts-settings 10-find-and-tabs; do r $n 960 & done; wait
