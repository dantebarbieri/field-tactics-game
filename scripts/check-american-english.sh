#!/usr/bin/env bash
# Fails when British spellings creep back in; the repo writes American English.
# Kept for compatibility: the HTML attribute aria-labelledby, the `match_cancelled` wire code,
# the `ft.colours` storage key and the old `?colours=` link parameter.
set -euo pipefail
words='colour|behaviour|favourite|honour|armour|neighbour|centre|cancell(ed|ing)|\bgrey|licence|defence|offence|catalogue|whilst|amongst|towards|labell(ed|ing)|travell(ed|ing)|modelling|[a-z]{2,}(is|ys)(e|es|ed|ing|ation|ations)\b'
# Real American words that the -ise pattern would otherwise catch, plus the compatibility names.
allowed='aria-labelledby|match_cancelled|ft\.colours|get\(.colours.\)|\b[a-z]*(promis|nois|otherwis|rais|exercis|wis|precis|concis|premis|surpris|advis|devis|revis|expertis|enterpris|franchis|compromis|disguis|merchandis|televis|chastis|despis|improvis|incis|supervis|excis|bruis|cruis|prais|pois|repris|treatis|guis|paradis|aris|demis|apprais|compris)(e|es|ed|ing|ation|ations)\b'
hits=$(git grep -n -I -i -E "$words" -- . ':!frontend/vendor' ':!*.lock' ':!*lock.yaml' ':!fixtures' ':!scripts/check-american-english.sh' || true)
bad=$(printf '%s\n' "$hits" | sed -E "s/$allowed//Ig" | grep -i -E "$words" || true)
if [ -n "$bad" ]; then
  echo "British spellings found (use American English):"
  printf '%s\n' "$bad"
  exit 1
fi
echo "American English: ok"