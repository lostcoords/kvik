#!/bin/sh
set -e
cd "$(git rev-parse --show-toplevel)"

check() {
  marker=$1
  shift
  git ls-files -z -- "$@" | xargs -0 awk -v marker="$marker" '
    FNR == 1 { kept = 0 }
    {
      line = $0
      sub(/^[ \t]+/, "", line)
      if (index(line, marker) != 1 || substr(line, length(marker) + 1, 1) ~ /[\/!\[]/) { kept = 0; next }
      text = substr(line, length(marker) + 1)
      if (text ~ /^[ \t]*(SAFETY:|External:|@ts-expect-error|biome-ignore)/ || text ~ /https?:\/\//) { kept = 1; next }
      if (kept && text ~ /^[ \t]+[^ \t]/) next
      printf "%s:%d: %s\n", FILENAME, FNR, $0
      failed = 1
    }
    END { exit failed }
  '
}

status=0
check "//" "crates/*.rs" "crates/*.ts" || status=1
check "#" "*.toml" || status=1
if [ "$status" != 0 ]; then
  echo "Remove each plain comment above. Make the code say it: a name, a type, or a test. Keep only SAFETY:, External: (a constraint that we cannot change), a link, or a tool directive." >&2
fi
exit "$status"
