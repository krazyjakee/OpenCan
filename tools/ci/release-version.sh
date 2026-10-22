#!/bin/sh
# Export VERSION and PRERELEASE for a release workflow job. A v* tag must
# match the workspace version (optionally with a pre-release suffix); any
# other run builds <workspace>-dev.g<commit>.
set -eu
workspace=$(awk '/^\[workspace\.package\]/ { inside = 1; next }
  /^\[/ { inside = 0 }
  inside && /^version *=/ { gsub(/^version *= *"|".*$/, ""); print; exit }' Cargo.toml)
[ -n "$workspace" ] || { echo "::error::Cargo.toml has no [workspace.package] version"; exit 1; }
if [ "$GITHUB_REF_TYPE" = tag ]; then
  version=${GITHUB_REF_NAME#v}
else
  version="$workspace-dev.g$(printf %.12s "$GITHUB_SHA")"
fi
case $version in
  "$workspace"|"$workspace"-*) ;;
  *) echo "::error::Tag $GITHUB_REF_NAME does not match workspace version $workspace"; exit 1 ;;
esac
case $version in *-*) prerelease=true ;; *) prerelease=false ;; esac
echo "VERSION=$version" >> "$GITHUB_ENV"
echo "PRERELEASE=$prerelease" >> "$GITHUB_ENV"
echo "Release version $version (prerelease: $prerelease)"
