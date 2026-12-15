#!/bin/sh
# Fetch a pinned research snapshot for one set into research/sets/set-N/.
#
# Downloads the two research sources `lorcana-cli import-set` reads (curl
# only; the CLI itself never touches the network), records the retrieval
# date and the SHA-256 of each file in SOURCE.ron, and prints what it
# wrote. Commit the snapshot so imports are reproducible offline and the
# import's hash check pins the exact bytes (see docs/references.md).
set -eu

if [ "$#" -ne 1 ]; then
    echo "usage: fetch-set-snapshot.sh <set-number>" >&2
    exit 2
fi
set_number="$1"

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
out_dir="$repo_root/research/sets/set-$set_number"
mkdir -p "$out_dir"

cards_url="https://api.lorcast.com/v0/sets/$set_number/cards"
abilities_url="https://lorcanajson.org/files/current/en/sets/setdata.$set_number.json"

curl --fail --silent --show-error --location "$cards_url" -o "$out_dir/cards.json"
curl --fail --silent --show-error --location "$abilities_url" -o "$out_dir/abilities.json"

# macOS ships `shasum`; coreutils-based systems `sha256sum`.
if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
    sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi

cards_hash="$(sha256 "$out_dir/cards.json")"
abilities_hash="$(sha256 "$out_dir/abilities.json")"
fetched="$(date +%F)"

cat > "$out_dir/SOURCE.ron" <<EOF
// Research snapshot for set $set_number, fetched with
// scripts/fetch-set-snapshot.sh on $fetched. Research sources, not
// authorities: current official English card text wins (see
// docs/references.md). import-set refuses a snapshot whose file hashes
// no longer match.
SnapshotSource(
    set: $set_number,
    fetched: "$fetched",
    files: [
        SnapshotFile(
            name: "cards.json",
            url: "$cards_url",
            sha256: "$cards_hash",
        ),
        SnapshotFile(
            name: "abilities.json",
            url: "$abilities_url",
            sha256: "$abilities_hash",
        ),
    ],
)
EOF

echo "wrote $out_dir/cards.json (sha256 $cards_hash)"
echo "wrote $out_dir/abilities.json (sha256 $abilities_hash)"
echo "wrote $out_dir/SOURCE.ron"
