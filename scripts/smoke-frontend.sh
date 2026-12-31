#!/usr/bin/env bash
# Checks a running frontend container the way the public proxy uses it: every address in the pages
# starts with /stratego, and every request reaches the container with that prefix removed.
#   bash scripts/smoke-frontend.sh http://127.0.0.1:8090 [command that prints its logs]
# With the command, such as `docker logs frontend`, it also checks that no secret address is logged.
# That needs a container without a backend, so that requests fail.
set -euo pipefail
host=${1:?usage: smoke-frontend.sh http://host:port [log command]}
shift
base=/stratego
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "smoke test: $*" >&2
  exit 1
}

# expect <path> <status> <content type prefix>
expect() {
  local got
  got=$(curl -sS -o "$work/body" -w '%{http_code} %{content_type}' "$host$1")
  case "$got" in
    "$2 $3"*) ;;
    *) fail "$1 answered '$got', expected '$2 $3'" ;;
  esac
}

curl -fsS -o /dev/null --retry 30 --retry-delay 1 --retry-all-errors "$host/healthz"

expect / 200 text/html
cp "$work/body" "$work/index.html"
for path in /online '/online?code=K7QXD' /replay/abababababababababababababababab /party/3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90 /_app; do
  expect "$path" 200 text/html
  cmp -s "$work/body" "$work/index.html" || fail "$path is not the app shell"
done

refs=$(grep -oE '(href|src|import\()="?[^" )]*|import\("[^"]*' "$work/index.html" | sed -E 's/^[^"]*"//' | sort -u)
[ -n "$refs" ] || fail "the app shell refers to no files"
for ref in $refs; do
  case "$ref" in
    "$base"/*) ;;
    *) fail "the app shell refers to $ref, outside $base/" ;;
  esac
  case "$ref" in
    *.js) type=application/javascript ;;
    *.css) type=text/css ;;
    *.webmanifest) type=application/manifest+json ;;
    *) type=image/ ;;
  esac
  expect "${ref#"$base"}" 200 "$type"
done

expect /service-worker.js 200 application/javascript
expect /precache-extra.json 200 application/json
grep -oE '"/[^"]+"' "$work/body" | tr -d '"' >"$work/extra"
while read -r path; do expect "$path" 200 application/; done <"$work/extra"
expect /_app/immutable/missing.js 404 text/html

# Opened directly, without a proxy that removes the prefix.
expect "$base/" 200 text/html
expect "$base/service-worker.js" 200 application/javascript
location=$(curl -sS -o /dev/null -w '%{http_code} ' -D - "$host$base" | tr -d '\r' | sed -n 's/^[Ll]ocation: //p')
[ "$location" = "$base/" ] || fail "$base redirects to '$location'"

headers=$(curl -sSI "$host/")
grep -qi "^content-security-policy:.*frame-src 'none'" <<<"$headers" || fail "the policy allows frames"

if [ $# -gt 0 ]; then
  # Each of these addresses, and the Referer, holds a word that must not be logged.
  ask() {
    curl -sS -o /dev/null -w '%{http_code}\n' -H "Referer: https://games.danteb.com$base/online?code=leak-referer" "$@"
  }
  answers() {
    local got
    got=$(ask "${@:2}")
    [ "$got" = "$1" ] || fail "${*:2} answered $got, expected $1"
  }
  socket=(-H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==')
  answers 200 "$host/online?code=leak-query"
  answers 200 "$host/shared/leak-share?x=leak-query"
  answers 200 "$host$base/shared/leak-share"
  answers 404 "$host/_app/immutable/missing.js?token=leak-query"
  answers 503 "${socket[@]}" "$host/api/rooms/K7QXD/ws?token=leak-query"
  answers 503 "$host/api/shared/leak-share"
  head -c 100000 /dev/zero >"$work/large"
  answers 413 --data-binary "@$work/large" "$host/api/rooms?token=leak-query"
  answers 414 "$host/online?token=leak-query$(head -c 40000 /dev/zero | tr '\0' a)"
  answers 400 -H 'Host: a b' "$host/online?token=leak-query"
  ask -Z --parallel-max 80 "$host/api/rooms/K7QXD/ws?token=leak-query&n=[1-80]" -o /dev/null >"$work/burst"
  grep -q 429 "$work/burst" || fail "80 requests at once were not limited"

  sleep 1
  "$@" >"$work/log" 2>&1
  for line in '/api/rooms/K7QXD/ws" 503' '/api/rooms/K7QXD/ws" 429' '/api/rooms" 413' '/api/shared/..." 503' "$base/shared/...\" 200"; do
    grep -qF "$line" "$work/log" || fail "the log has no line with: $line"
  done
  if grep -m 5 leak- "$work/log" >&2; then fail "the log holds a secret address"; fi
fi
echo "smoke test: ok"
