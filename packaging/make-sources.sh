#!/usr/bin/env bash
# Produce the source tarballs that packaging/skiff.spec expects, into ./rpmbuild-sources (or $1).
#   skiff-<ver>.tar.gz          the repository at HEAD (git archive)
#   skiff-<ver>-vendor.tar.zst  `cargo vendor` output, so the RPM builds offline
#   skiff-<ver>-ui.tar.zst      the built frontend (ui/dist)
# Needs: git, cargo, pnpm, zstd. Commit your changes first: only HEAD is archived.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
VER=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
OUT=$(realpath -m "${1:-rpmbuild-sources}")
mkdir -p "$OUT"

git archive --format=tar.gz --prefix="skiff-$VER/" -o "$OUT/skiff-$VER.tar.gz" HEAD

TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
git archive --prefix=src/ HEAD | tar -x -C "$TMP"
( cd "$TMP/src" && cargo vendor --locked vendor >/dev/null )
tar -C "$TMP/src" --zstd -cf "$OUT/skiff-$VER-vendor.tar.zst" vendor

( cd "$TMP/src/ui" && pnpm install --frozen-lockfile >/dev/null && pnpm build >/dev/null )
tar -C "$TMP/src/ui" --zstd -cf "$OUT/skiff-$VER-ui.tar.zst" dist

ls -lh "$OUT"
echo "Build with: rpmbuild -ba packaging/skiff.spec --define \"_sourcedir $OUT\""
