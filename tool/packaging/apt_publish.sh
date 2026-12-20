#!/bin/sh
# The apt repository for a release: apt_publish.sh <tag>   (run from the repository's root, in CI)
#
# Takes the program from the release's Linux download (built on Ubuntu 22.04), makes the .deb
# (deb.sh), signs its index (apt_repo.sh) and puts both on the release tagged "apt", replacing the
# last version's (apt_release.sh). Needs GH_TOKEN and APT_SIGNING_KEY.
set -eu
tag=$1
here=$(cd "$(dirname "$0")" && pwd)
# (Debian's order: 0.1.10~alpha comes before 0.1.10)
ver=$(echo "${tag#v}" | sed 's/-/~/')
work=$(mktemp -d)
mkdir -p "$work/repo"
gh release download "$tag" -p 'Echoes-Pro-Studio-linux-x86_64.tar.gz' -D "$work"
tar -C "$work" -xzf "$work/Echoes-Pro-Studio-linux-x86_64.tar.gz"
# (GitHub renames a file with "~" in it: the file's name keeps to letters, digits, dots and dashes)
"$here/deb.sh" "$ver" "$work/echoes-pro-studio/bramble-studio" "$work/repo/echoes-pro-studio_$(echo "$ver" | tr '~' '.')_amd64.deb"
"$here/apt_repo.sh" "$work/repo"
"$here/apt_release.sh" "$work/repo" "Echoes Pro Studio"
rm -rf "$work"
