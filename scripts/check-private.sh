#!/bin/sh
# Fails if anything private is about to go into the repo.
# Words to block (names, email, account ids) live OUTSIDE the repo, one per line, in
#   ~/.config/marketmonitor/blocklist.txt
# Usage: sh scripts/check-private.sh          (staged changes)
#        sh scripts/check-private.sh --all    (every tracked file)
set -eu
cd "$(git rev-parse --show-toplevel)"
list="${MM_BLOCKLIST:-$HOME/.config/marketmonitor/blocklist.txt}"
if [ "${1:-}" = "--all" ]; then
  files=$(git ls-files)
else
  files=$(git diff --cached --name-only --diff-filter=ACM)
fi
[ -z "$files" ] && { echo "check-private: nothing to check"; exit 0; }
fail=0
# Email addresses other than GitHub noreply and example ones.
if echo "$files" | xargs grep -nIE '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' 2>/dev/null \
   | grep -vE 'noreply|@example\.|@users\.noreply\.github\.com|@tauri-apps|@fontsource|@2x' ; then
  echo "check-private: email address found (above)"; fail=1
fi
# Data files never belong in the repo.
if echo "$files" | grep -nE '\.(db|sqlite|csv|xlsx)$' | grep -v '^crates/mm-sources/tests/fixtures/'; then
  echo "check-private: data file found (above)"; fail=1
fi
if [ -f "$list" ]; then
  while IFS= read -r word; do
    [ -z "$word" ] && continue
    case "$word" in \#*) continue ;; esac
    if echo "$files" | xargs grep -nIiw -- "$word" 2>/dev/null; then
      echo "check-private: blocked word found (above)"; fail=1
    fi
  done < "$list"
else
  echo "check-private: no blocklist at $list (only generic checks ran)"
fi
[ $fail -eq 0 ] && echo "check-private: ok"
exit $fail
