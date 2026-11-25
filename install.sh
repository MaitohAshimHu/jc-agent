#!/usr/bin/env bash
set -euo pipefail

repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
bin_dir="${1:-$HOME/.local/bin}"
mkdir -p -- "$bin_dir"
bin_dir="$(cd -- "$bin_dir" && pwd)"

cargo build --locked --release --manifest-path "$repo_dir/Cargo.toml" --target-dir "$repo_dir/target"
install -m 0755 -- "$repo_dir/target/release/jc-agent" "$bin_dir/jc-agent"
printf 'Installed %s\n' "$bin_dir/jc-agent"
