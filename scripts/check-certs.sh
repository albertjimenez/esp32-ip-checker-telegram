#!/usr/bin/env bash
# Validate pinned TLS root certificates and warn before they expire.
#
# Usage:
#   scripts/check-certs.sh [--warn-days N] [--live]
#
# Without --live: parses every DER file listed in certs/pins.tsv, verifies its
# SHA-256 fingerprint and subject, and fails if it expires within N days
# (default 90).
#
# With --live: also connects to each pinned host and verifies that the server's
# certificate chain is still trusted by the pinned root.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PINS_FILE="$ROOT/certs/pins.tsv"
WARN_DAYS=90
CHECK_LIVE=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --warn-days)
      WARN_DAYS="${2:?--warn-days needs a value}"
      shift 2
      ;;
    --live)
      CHECK_LIVE=1
      shift
      ;;
    -h|--help)
      sed -n '2,15p' "$0"
      exit 0
      ;;
    *)
      echo "unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if ! [[ "$WARN_DAYS" =~ ^[0-9]+$ ]]; then
  echo "invalid --warn-days value: $WARN_DAYS" >&2
  exit 2
fi

if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required" >&2
  exit 2
fi

failures=0
TMPDIR_CERTS="$(mktemp -d)"
trap 'rm -rf "$TMPDIR_CERTS"' EXIT

fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}

while IFS='|' read -r file expected_fp expected_subject host; do
  case "$file" in
    ''|\#*) continue ;;
  esac

  cert="$ROOT/certs/$file"
  if [ ! -f "$cert" ]; then
    fail "$file: missing"
    continue
  fi

  if ! openssl x509 -inform DER -in "$cert" -noout >/dev/null 2>&1; then
    fail "$file: not a valid DER X.509 certificate"
    continue
  fi

  actual_fp="$(openssl x509 -inform DER -in "$cert" -noout -fingerprint -sha256 2>/dev/null | cut -d= -f2 | tr '[:lower:]' '[:upper:]')"
  if [ "$actual_fp" != "$(printf '%s' "$expected_fp" | tr '[:lower:]' '[:upper:]')" ]; then
    fail "$file: fingerprint mismatch (got $actual_fp, expected $expected_fp)"
  fi

  subject="$(openssl x509 -inform DER -in "$cert" -noout -subject 2>/dev/null)"
  if [[ "$subject" != *"$expected_subject"* ]]; then
    fail "$file: subject mismatch (got '$subject', expected to contain '$expected_subject')"
  fi

  not_after="$(openssl x509 -inform DER -in "$cert" -noout -enddate 2>/dev/null | cut -d= -f2-)"
  if openssl x509 -inform DER -in "$cert" -noout -checkend $((WARN_DAYS * 86400)) >/dev/null 2>&1; then
    echo "OK: $file: $subject; expires $not_after"
  else
    fail "$file: expires $not_after (within ${WARN_DAYS} days; rotate per SECURITY.md)"
  fi

  if [ "$CHECK_LIVE" -eq 1 ] && [ -n "${host:-}" ]; then
    echo "Checking live chain for $host against $file..."
    pinned_pem="$TMPDIR_CERTS/${file}.pem"
    session="$TMPDIR_CERTS/${file}.session"
    openssl x509 -inform DER -in "$cert" -out "$pinned_pem"

    # Some openssl builds exit non-zero after printing the chain when the
    # default trust store cannot verify it; judge success by whether a chain
    # was actually presented and verifies against the pinned root below.
    openssl s_client -connect "${host}:443" -servername "$host" -showcerts \
      </dev/null >"$session" 2>/dev/null || true

    chain_dir="$TMPDIR_CERTS/${file}.chain"
    mkdir -p "$chain_dir"
    awk -v dir="$chain_dir" '
      /-----BEGIN CERTIFICATE-----/ { n++; f = sprintf("%s/cert_%02d.pem", dir, n) }
      f != "" { print > f }
      /-----END CERTIFICATE-----/ { close(f); f = "" }
    ' "$session"

    leaf="$chain_dir/cert_01.pem"
    untrusted="$chain_dir/untrusted.pem"
    : >"$untrusted"
    for extra in "$chain_dir"/cert_*.pem; do
      [ "$extra" = "$leaf" ] && continue
      cat "$extra" >>"$untrusted"
    done

    if [ ! -s "$leaf" ]; then
      fail "$host: could not connect or server did not present a certificate chain"
    elif ! openssl verify -CAfile "$pinned_pem" -untrusted "$untrusted" "$leaf" >/dev/null 2>&1; then
      fail "$host: live chain no longer verifies against pinned $file (rotation needed)"
    else
      echo "OK: $host: live chain verifies against $file"
    fi
  fi
done < "$PINS_FILE"

if [ "$failures" -ne 0 ]; then
  echo "$failures certificate check(s) failed" >&2
  exit 1
fi

echo "All pinned certificate checks passed."
