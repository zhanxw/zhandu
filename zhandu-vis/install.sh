#!/bin/sh
# Install/upgrade a verified GitHub release without Rust or administrator access.
set -eu
fail() { printf '%s\n' "zhandu-vis installer: $*" >&2; exit 1; }
with_scanner=${ZHANDU_VIS_WITH_SCANNER:-0}
for arg in "$@"; do
    case "$arg" in --with-scanner) with_scanner=1 ;; *) fail "Unknown option: $arg (supported: --with-scanner)" ;; esac
done
case "$with_scanner" in 0|1) ;; *) fail 'ZHANDU_VIS_WITH_SCANNER must be 0 or 1.' ;; esac
for tool in curl tar awk uname mktemp tr; do
    command -v "$tool" >/dev/null 2>&1 || fail "Required command missing: $tool"
done
case "$(uname -s):$(uname -m)" in
    Darwin:arm64|Darwin:aarch64) target=aarch64-apple-darwin ;;
    Darwin:x86_64) target=x86_64-apple-darwin ;;
    Linux:aarch64|Linux:arm64) target=aarch64-unknown-linux-gnu ;;
    Linux:x86_64|Linux:amd64) target=x86_64-unknown-linux-gnu ;;
    *) fail 'Supported: macOS/Linux x86_64 or ARM64. On Windows, use install.ps1.' ;;
esac
if command -v sha256sum >/dev/null 2>&1; then
    checksum() { sha256sum "$1" | awk '{print $1}'; }
elif command -v shasum >/dev/null 2>&1; then
    checksum() { shasum -a 256 "$1" | awk '{print $1}'; }
else
    fail 'sha256sum or shasum is required to verify downloads.'
fi
release_url=https://github.com/zhanxw/zhandu/releases
version=${ZHANDU_VIS_VERSION:-}
version=${version#zhandu-vis-}
if [ -z "$version" ]; then
    page=1
    while [ -z "$version" ]; do
        releases=$(curl --proto '=https' --tlsv1.2 -fsSL "https://api.github.com/repos/zhanxw/zhandu/releases?per_page=100&page=$page")
        # Parse only top-level release fields, ignoring asset objects and body text.
        version=$(printf '%s' "$releases" | awk '
        function token(v) {
            if (depth == 2) {
                if (key == "tag_name") tag=v
                if (key == "draft") draft=v
                if (key == "prerelease") pre=v
                key=""
            }
        }
        {
            for (i=1; i<=length($0); i++) {
                c=substr($0,i,1)
                if (quoted) {
                    if (escaped) { value=value "?"; escaped=0 }
                    else if (c == "\\") escaped=1
                    else if (c == "\"") { quoted=0; string=value; value=""; pending=1 }
                    else value=value c
                    continue
                }
                if (c ~ /[ \t\r\n]/) continue
                if (c == ":") { if (depth==2) key=string; pending=0; continue }
                if (pending) { token(string); pending=0 }
                if (c == "\"") { quoted=1; value=""; continue }
                if (c == "{" || c == "[") { depth++; if(depth==2) {tag="";draft="";pre=""}; continue }
                if (c == "," || c == "}" || c == "]") {
                    if (literal!="") {token(literal);literal=""}
                    if(c=="}" && depth==2 && draft=="false" && pre=="false" && tag ~ /^zhandu-vis-v[0-9]+\.[0-9]+\.[0-9]+$/) {
                        sub(/^zhandu-vis-/,"",tag); print tag; exit
                    }
                    if(c=="}" || c=="]") depth--
                    continue
                }
                literal=literal c
            }
        }')
        [ -n "$version" ] && break
        [ "$(printf '%s' "$releases" | tr -d '[:space:]')" != '[]' ] || fail 'No stable zhandu-vis release found.'
        page=$((page + 1))
        [ "$page" -le 100 ] || fail 'No stable zhandu-vis release found in the first 100 release pages; set ZHANDU_VIS_VERSION explicitly.'
    done
fi
# Only version tags may become download URLs or archive paths.
printf '%s\n' "$version" | LC_ALL=C awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ {ok=1} END {exit !(ok && NR == 1)}' || fail 'Version must have the form v0.1.0.'
archive="zhandu-vis-$version-$target.tar.gz"
folder="zhandu-vis-$version-$target"
work=$(mktemp -d)
staged=
trap 'rm -rf "$work"; if [ -n "$staged" ]; then rm -f "$staged"; fi' EXIT
trap 'exit 1' HUP INT TERM
printf 'Downloading zhandu-vis %s (%s)...\n' "$version" "$target"
curl --proto '=https' --tlsv1.2 -fsSL "$release_url/download/zhandu-vis-$version/$archive" -o "$work/$archive"
curl --proto '=https' --tlsv1.2 -fsSL "$release_url/download/zhandu-vis-$version/SHA256SUMS" -o "$work/SHA256SUMS"
expected=$(awk -v name="$archive" '$2 == name {print $1; found++} END {if (found != 1) exit 1}' "$work/SHA256SUMS") || fail 'Archive is missing from the checksum manifest.'
[ "$(checksum "$work/$archive")" = "$expected" ] || fail 'Checksum mismatch; existing installation was not changed.'
tar -xzf "$work/$archive" -C "$work" "$folder/zhandu-vis"
binary="$work/$folder/zhandu-vis"
chmod 755 "$binary"
actual=$("$binary" --version) || fail 'Binary cannot run on this system. Linux requires glibc 2.35+ (x64) or 2.39+ (ARM64). Existing installation was not changed.'
[ "$actual" = "zhandu-vis ${version#v}" ] || fail 'Downloaded binary has an unexpected version.'
install_dir=${ZHANDU_VIS_INSTALL_DIR:-"$HOME/.local/bin"}
if [ "$with_scanner" = 1 ]; then
    curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/zhanxw/zhandu/main/install.sh -o "$work/install-scanner.sh"
    ZHANDU_INSTALL_DIR="$install_dir" sh "$work/install-scanner.sh"
fi
mkdir -p "$install_dir"
[ ! -d "$install_dir/zhandu-vis" ] || fail "Destination is a directory: $install_dir/zhandu-vis"
staged=$(mktemp "$install_dir/.zhandu-vis-install.XXXXXX")
cp "$binary" "$staged"
chmod 755 "$staged"
# Same-filesystem rename keeps the previous executable intact until replacement.
mv -f "$staged" "$install_dir/zhandu-vis"
staged=
printf 'Installed %s to %s/zhandu-vis\n' "$actual" "$install_dir"
case ":$PATH:" in
    *":$install_dir:"*) ;;
    *) printf 'Add this directory to PATH in your shell configuration: %s\n' "$install_dir"
       printf 'For the default directory, run: export PATH="$HOME/.local/bin:$PATH"\n' ;;
esac
printf 'Run this installer again to upgrade to the latest release.\n'
