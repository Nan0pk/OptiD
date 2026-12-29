#!/usr/bin/env bash
# Build a package tree only. Never touch the live system or enable a service.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# == 0 ]] || { echo 'Usage: bash tools/stage-system.sh' >&2; exit 2; }
cargo build --workspace --locked --release --target-dir target
mkdir -p dist
out=$(mktemp -d "$PWD/dist/system.XXXXXXXX")
put() { install -Dm"$1" "$2" "$out/usr/$3"; }
for p in optid optid-recover; do put 755 target/release/$p libexec/$p; done
for p in optctl optid-observe optid-losses optid-lever-contracts rushbench; do put 755 target/release/$p bin/$p; done
for p in policy contracts; do put 644 config/optid/$p.toml lib/optid/$p.toml; done
for p in optid-apply optid-recover; do put 644 packaging/systemd/$p.service lib/systemd/system/$p.service; done
put 644 packaging/standalone/optid.service lib/systemd/system/optid.service
put 644 packaging/dbus/io.rushlinux.Optid.xml share/dbus-1/interfaces/io.rushlinux.Optid.xml
put 644 LICENSE share/licenses/optid/LICENSE
put 644 AUTHORS share/doc/optid/AUTHORS
printf '%s\n' "$out"
