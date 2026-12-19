#!/usr/bin/env bash
# App-specific package assertions retained alongside shared packaging lint.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

bash packaging/linux/apprun-test.sh
bash packaging/linux/nightly-arch-tar-test.sh

# The FreeBSD package layout, with stub binaries standing in for the build; the layout is the real
# one: RFC-0018 rule 1.9 puts jam-cli's man pages and its bash, zsh and fish completions in it.
target="$(mktemp -d)"
trap 'rm -rf "$target"' EXIT
CARGO_TARGET_DIR="$target" bash packaging/freebsd/package.sh --dry-run
listing="$(tar -tzf "$target"/freebsd-package/jam-*-freebsd-x86_64.tar.gz)"
for f in man/man1/jam-cli.1 share/bash-completion/completions/jam-cli \
  share/zsh/site-functions/_jam-cli share/fish/vendor_completions.d/jam-cli.fish; do
  grep -q "/$f$" <<<"$listing" || { echo "error: $f is missing from the FreeBSD package" >&2; exit 1; }
done

# A cross build, as the release workflow does for aarch64 in an x86_64 VM: the binaries come from
# target/<triple>/release and must not be run, the man page example from the host's target/release.
cross="$target/aarch64-unknown-freebsd/release"
mkdir -p "$cross" "$target/release" "$target/fake-bin"
cp -R "$target/freebsd-package/stub-bin/examples" "$target/release/"
for b in jam jam-cli; do
  printf '#!/bin/sh\necho "error: ran the cross-built %s" >&2\nexit 1\n' "$b" >"$cross/$b"
done
cat >"$target/fake-bin/uname" <<'EOF'
#!/bin/sh
case "$1" in -s) echo FreeBSD ;; *) echo amd64 ;; esac
EOF
chmod 755 "$cross"/* "$target/fake-bin/uname"
PATH="$target/fake-bin:$PATH" CARGO_TARGET_DIR="$target" DIST="$target/dist" \
  CARGO_BUILD_TARGET=aarch64-unknown-freebsd bash packaging/freebsd/package.sh --skip-build
tar -xzOf "$target"/dist/jam-*-freebsd-aarch64.tar.gz --wildcards '*/bin/jam-cli' | cmp - "$cross/jam-cli"

python3 - <<'PYEOF'
import yaml
manifests = []
for name in ("com.prism.jam.yml", "com.prism.jam.bundle.yml"):
    with open("packaging/linux/flatpak/" + name) as source:
        manifest = yaml.safe_load(source)
    assert manifest["id"] == "com.prism.jam" and manifest["command"] == "jam", name
    manifests.append(manifest)
for key in ("runtime", "runtime-version", "sdk", "finish-args"):
    assert manifests[0][key] == manifests[1][key], f"Flatpak manifests disagree on {key}"
print("jaM. package identity ok")
PYEOF
