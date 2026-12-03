#!/usr/bin/env bash
# Installs a pinned cargo-deny on a CI runner. Used by `.github/workflows/ci.yml` and
# `.github/workflows/advisories.yml`, so the pin lives in one place.
#
# Pinned by version *and* checksum, as `docs.yml` pins mdbook: a version alone still trusts
# whatever that URL serves later. No third-party action is involved.
#
# To update the pin:
#   1. Pick a release tag at https://github.com/EmbarkStudios/cargo-deny/releases and read its
#      notes for changes to `deny.toml`'s keys or their defaults.
#   2. Read the asset's digest as GitHub publishes it:
#        gh api repos/EmbarkStudios/cargo-deny/releases/tags/<tag> \
#          --jq '.assets[] | select(.name | endswith("x86_64-unknown-linux-musl.tar.gz")) | .digest'
#   3. Change both values below together, and install the same version locally
#      (`cargo install cargo-deny --version <tag> --locked`).
set -euo pipefail

version="0.20.2"
sha256="9f12ed4c49936e09b48bf862b595cde2fe64fcbd9d74dfacac6131ca824c8d5f"

name="cargo-deny-${version}-x86_64-unknown-linux-musl"
asset="${name}.tar.gz"

mkdir -p "$RUNNER_TEMP/bin"
cd "$RUNNER_TEMP"
curl -fsSL -o "$asset" \
  "https://github.com/EmbarkStudios/cargo-deny/releases/download/${version}/${asset}"
echo "${sha256}  ${asset}" | sha256sum --check --strict
tar xzf "$asset" -C "$RUNNER_TEMP/bin" --strip-components=1 "${name}/cargo-deny"
echo "$RUNNER_TEMP/bin" >> "$GITHUB_PATH"
"$RUNNER_TEMP/bin/cargo-deny" --version
