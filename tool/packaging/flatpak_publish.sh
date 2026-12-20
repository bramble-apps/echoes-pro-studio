#!/bin/sh
# The Flatpak for a release: flatpak_publish.sh <tag> <site folder>   (run from the repository's root, in CI)
#
# Takes the program from the release's Linux download, builds the signed Flatpak repository into
# <site folder>/repo (flatpak.sh), with the .flatpakref and .flatpakrepo files people install from,
# and puts the single-file bundle and the .flatpakref on the release. The workflow then publishes the
# folder on GitHub Pages, where installed copies look for updates (`flatpak update`, GNOME Software,
# Discover). Each run makes the repository afresh with only the newest version. Needs GH_TOKEN and
# APT_SIGNING_KEY (the same Bramble Apps key as the apt repository).
set -eu
tag=$1; site=$2
here=$(cd "$(dirname "$0")" && pwd)
ID=io.github.bramble_apps.EchoesProStudio
base=https://bramble-apps.github.io/echoes-pro-studio
work=$(mktemp -d)
gh release download "$tag" -p 'Echoes-Pro-Studio-linux-x86_64.tar.gz' -D "$work"
tar -C "$work" -xzf "$work/Echoes-Pro-Studio-linux-x86_64.tar.gz"
export FLATPAK_GPG_HOME="$work/gnupg"
mkdir -m700 "$FLATPAK_GPG_HOME"
printf '%s\n' "$APT_SIGNING_KEY" | gpg --homedir "$FLATPAK_GPG_HOME" --batch --import
FLATPAK_GPG_KEY=$(gpg --homedir "$FLATPAK_GPG_HOME" --list-secret-keys --with-colons | awk -F: '/^fpr/ {print $10; exit}')
export FLATPAK_GPG_KEY FLATPAK_REPO_URL="$base/repo"
mkdir -p "$site"
"$here/flatpak.sh" "${tag#v}" "$work/echoes-pro-studio/bramble-studio" "$site/repo" "$work/Echoes-Pro-Studio-x86_64.flatpak"
key=$(base64 -w0 "$here/deb/echoes-pro-studio.gpg")
cat > "$site/echoes-pro-studio.flatpakref" <<REF
[Flatpak Ref]
Name=$ID
Branch=stable
Title=Echoes Pro Studio
Url=$base/repo
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
SuggestRemoteName=echoes-pro-studio
Homepage=https://github.com/bramble-apps/echoes-pro-studio
IsRuntime=false
GPGKey=$key
REF
cat > "$site/echoes-pro-studio.flatpakrepo" <<REPO
[Flatpak Repo]
Title=Echoes Pro Studio
Url=$base/repo
Homepage=https://github.com/bramble-apps/echoes-pro-studio
GPGKey=$key
REPO
cat > "$site/index.html" <<HTML
<!doctype html><meta charset="utf-8"><title>Echoes Pro Studio Flatpak</title>
<p>The Flatpak repository for <a href="https://github.com/bramble-apps/echoes-pro-studio">Echoes Pro Studio</a>.</p>
<p>Install: <code>flatpak install --user $base/echoes-pro-studio.flatpakref</code>, or open
<a href="echoes-pro-studio.flatpakref">echoes-pro-studio.flatpakref</a> in your software centre. Updates then come with
<code>flatpak update</code> and your software centre.</p>
HTML
touch "$site/.nojekyll"
cp "$site/echoes-pro-studio.flatpakref" "$work/"
gh release upload "$tag" "$work/Echoes-Pro-Studio-x86_64.flatpak" "$work/echoes-pro-studio.flatpakref" --clobber
rm -rf "$work"
