#!/bin/sh
# Runs the AsciiDoc language's compatibility toolkit (TCK) against the `json` backend, and prints
# how many of its tests pass, as Markdown. This is a score, not a check: tests that fail are
# listed, but only a toolkit that doesn't run is an error.
#
# The toolkit's "preprocessor" tests always fail: they ask for the lines between the preprocessor
# and the parser, and we have none (see src/bin/asciidocr/tck.rs).
#
# Needs Node.js, and a clone of https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck
#
# usage: scripts/tck-score.sh path/to/asciidoc-tck
set -eu
[ $# -eq 1 ] || { echo "usage: $0 path/to/asciidoc-tck" >&2; exit 1; }
tck=$(cd "$1" && pwd)
cd "$(dirname "$0")/.."
cargo build --quiet --features json
results=$(mktemp)
trap 'rm -f "$results"' EXIT
# (it fails if any test does)
node "$tck/harness/bin/asciidoc-tck.js" cli \
    --adapter-command "$PWD/target/debug/asciidocr -b json -o - -" >"$results" 2>&1 || true

# A suite's name is on a line with a ▶, before its tests, and again with its result after them.
# (The C locale, as others can take those marks for the same one)
LC_ALL=C awk '
    /^ℹ tests/ { exit }
    { depth = match($0, /[^ ]/); mark = $1; name = $0
      sub(/^ *[^ ]+ /, "", name); sub(/ \([0-9.]+ms\).*$/, "", name) }
    mark == "▶" { open[depth] = name; if (depth == 3) { area = name; areas[++count] = name } next }
    mark != "✔" && mark != "✖" { next }
    open[depth] == name { delete open[depth]; next }
    { total[area]++ }
    mark == "✔" { passed[area]++ }
    mark == "✖" && area != "preprocessor" { failed = failed "\n* " area ": " name }
    END {
        if (!count) exit 1
        print "| TCK tests | Passed |\n| --- | --- |"
        for (i = 1; i <= count; i++) {
            note = areas[i] == "preprocessor" ? " (not supported)" : ""
            printf "| %s%s | %d of %d |\n", areas[i], note, passed[areas[i]], total[areas[i]]
        }
        if (failed) print "\nFailed:\n" failed
    }
' "$results" || { cat "$results" >&2; echo "the TCK did not run" >&2; exit 1; }
