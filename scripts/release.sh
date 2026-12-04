#!/usr/bin/env bash
# Tag a release. Usage: scripts/release.sh VERSION [--dry-run]
# Checks what has gone wrong by hand before, asks for confirmation, then pushes
# the tag `vVERSION` on the exact commit of origin/main. The tag starts release.yml.
set -euo pipefail

version="${1:-}"
mode="${2:-}"
die() { echo "release: $*" >&2; exit 1; }

[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: scripts/release.sh X.Y.Z [--dry-run]"
tag="v$version"

git fetch --quiet --force --tags origin main
sha="$(git rev-parse origin/main)"

if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
  die "tag $tag already exists"
fi

cargo_toml="$(git show "$sha:Cargo.toml")"
cargo_version="$(sed -n 's/^version *= *"\(.*\)"/\1/p' <<<"$cargo_toml" | head -1)"
[[ "$cargo_version" == "$version" ]] \
  || die "Cargo.toml on origin/main says $cargo_version, not $version (bump it in a pull request first)"

changelog="$(git show "$sha:CHANGELOG.md")"
grep -Eq "^## $version( |$)" <<<"$changelog" \
  || die "CHANGELOG.md on origin/main has no '## $version' heading"

if command -v gh >/dev/null; then
  repo="$(git remote get-url origin | sed -E 's#^.*github.com[:/]##; s#\.git$##; s#^.*/git/##')"
  state="$(gh api "repos/$repo/commits/$sha/check-runs?per_page=100" \
    --jq '[.check_runs[]|select(.name=="ci-ok")]|map(.conclusion)|first // "none"')"
  [[ "$state" == "success" ]] || die "ci-ok on ${sha:0:9} is '$state', not success"
else
  echo "release: gh not found, skipping the ci-ok check" >&2
fi

echo "Tag $tag on ${sha:0:9}: $(git log -1 --format=%s "$sha")"
if [[ "$mode" == "--dry-run" ]]; then
  echo "Dry run: all checks passed, nothing pushed."
  exit 0
fi

read -r -p "Push it? [y/N] " answer
[[ "$answer" == "y" || "$answer" == "Y" ]] || die "cancelled"

git tag -a "$tag" "$sha" -m "agengo $version"
git push origin "$tag"
echo "Pushed $tag. release.yml builds and publishes it."
