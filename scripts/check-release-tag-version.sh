#!/usr/bin/env bash
# Fails unless a release tag is vX.Y.Z or vX.Y.Z-rc.N and names the version in tauri.conf.json.
#
# The desktop updater compares the version baked into the binary (tauri.conf.json) with
# latest.json's version (taken from the tag), and Android's versionName comes from the same
# config while its versionCode comes from the tag. A mismatch would ship installers that offer
# themselves as an update forever, or never see the next one.
#
# Usage: scripts/check-release-tag-version.sh <tag> [path/to/tauri.conf.json]

set -euo pipefail

readonly RELEASE_TAG_PATTERN='^v[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?$'
readonly DEFAULT_TAURI_CONFIG_PATH="crates/syllepsis-tauri/tauri.conf.json"

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: check-release-tag-version.sh <tag> [tauri.conf.json]" >&2
  exit 1
fi
pushed_tag_name="$1"
tauri_config_path="${2:-$DEFAULT_TAURI_CONFIG_PATH}"

if [[ ! "$pushed_tag_name" =~ $RELEASE_TAG_PATTERN ]]; then
  echo "::error::Tag '$pushed_tag_name' is not vX.Y.Z or vX.Y.Z-rc.N"
  exit 1
fi
tauri_config_version="$(jq -r '.version' "$tauri_config_path")"
if [[ "v$tauri_config_version" != "$pushed_tag_name" ]]; then
  echo "::error file=$tauri_config_path::Tag '$pushed_tag_name' does not match tauri.conf.json version '$tauri_config_version'"
  exit 1
fi
echo "Tag $pushed_tag_name matches $tauri_config_path"
