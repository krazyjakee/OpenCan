#!/bin/sh
# Install Debian packages on a self-hosted runner, quickly when they are
# already present. Runner containers persist between jobs, so most runs need
# nothing; a job cancelled during apt can leave dpkg interrupted or
# dependencies broken, which is repaired before installing.
# Usage: tools/ci/apt-install.sh package...
set -eu
missing=
for package in "$@"; do
  status=$(dpkg-query -W -f='${Status}' "$package" 2>/dev/null || true)
  [ "$status" = "install ok installed" ] || missing="$missing $package"
done
[ -n "$missing" ] || exit 0
echo "Installing:$missing"
export DEBIAN_FRONTEND=noninteractive
sudo -E dpkg --configure -a
sudo apt-get update
sudo -E apt-get -f install -y
# shellcheck disable=SC2086
sudo -E apt-get install -y $missing
