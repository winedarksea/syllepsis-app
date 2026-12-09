#!/usr/bin/env bash
# Maps a release tag to the Android versionCode. Play rejects any upload whose versionCode does
# not grow, so the encoding must order tags by (major, minor, patch, pre-release).
#
# Encoding: major*1000000 + minor*10000 + patch*100 + rc. Minor and patch each get two decimal
# digits and rc gets two, so the ordering holds only while minor and patch stay below 100 and
# rc stays below RC_FINAL. A final release uses RC_FINAL (99), which outranks every release
# candidate (rc.0 through rc.98) of the same version.
#
# Usage:
#   scripts/android-version-code.sh <tag>      prints the versionCode for vMAJOR.MINOR.PATCH[-rc.N]
#   scripts/android-version-code.sh --self-test

set -euo pipefail

readonly MAJOR_WEIGHT=1000000
readonly MINOR_WEIGHT=10000
readonly PATCH_WEIGHT=100
readonly MINOR_OR_PATCH_LIMIT=100
readonly RC_FINAL=99
readonly RC_LIMIT=$RC_FINAL
# Play's documented maximum versionCode. Above this the upload is rejected outright.
readonly PLAY_MAX_VERSION_CODE=2100000000
readonly TAG_PATTERN='^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-rc\.(0|[1-9][0-9]*))?$'

# Prints the versionCode for $1 on stdout. On a malformed or out-of-range tag, prints the reason
# on stderr and returns 1 so the self-test can exercise rejections without exiting the script.
version_code_for_tag() {
  local tag="$1"
  if ! [[ "$tag" =~ $TAG_PATTERN ]]; then
    echo "android-version-code: '$tag' is not vMAJOR.MINOR.PATCH or vMAJOR.MINOR.PATCH-rc.N" >&2
    return 1
  fi
  local major="${BASH_REMATCH[1]}"
  local minor="${BASH_REMATCH[2]}"
  local patch="${BASH_REMATCH[3]}"
  local rc_number="${BASH_REMATCH[5]:-}"

  if (( minor >= MINOR_OR_PATCH_LIMIT || patch >= MINOR_OR_PATCH_LIMIT )); then
    echo "android-version-code: minor and patch must be below $MINOR_OR_PATCH_LIMIT in '$tag'" >&2
    return 1
  fi

  local rc_component=$RC_FINAL
  if [[ -n "$rc_number" ]]; then
    if (( rc_number >= RC_LIMIT )); then
      echo "android-version-code: rc must be below $RC_LIMIT in '$tag'" >&2
      return 1
    fi
    rc_component=$rc_number
  fi

  local version_code=$(( major * MAJOR_WEIGHT + minor * MINOR_WEIGHT + patch * PATCH_WEIGHT + rc_component ))
  if (( version_code < 1 || version_code > PLAY_MAX_VERSION_CODE )); then
    echo "android-version-code: versionCode $version_code for '$tag' is outside 1..$PLAY_MAX_VERSION_CODE" >&2
    return 1
  fi
  echo "$version_code"
}

# Checks the ordering the release process depends on and the rejection rules. Exits non-zero
# with the failing case so a broken encoding cannot ship a non-increasing versionCode.
run_self_test() {
  local failures=0
  local checks=0
  local previous_tag=""
  local previous_code=""

  for tag in v0.1.0-rc.1 v0.1.0-rc.2 v0.1.0 v0.1.1-rc.1; do
    local code
    code="$(version_code_for_tag "$tag")"
    checks=$((checks + 1))
    if [[ -n "$previous_code" ]] && (( code <= previous_code )); then
      echo "FAIL: $tag ($code) must be greater than $previous_tag ($previous_code)" >&2
      failures=$((failures + 1))
    fi
    previous_tag="$tag"
    previous_code="$code"
  done

  local malformed_tag
  for malformed_tag in v0.1.0-rc.99 v0.1.0-rc.100 0.1.0 v0.1.0-beta.1 v1.2 v01.2.3 v0.100.0 v0.1.100 v0.1.0-rc.1.2; do
    checks=$((checks + 1))
    if version_code_for_tag "$malformed_tag" >/dev/null 2>&1; then
      echo "FAIL: '$malformed_tag' should be rejected" >&2
      failures=$((failures + 1))
    fi
  done

  if (( failures > 0 )); then
    echo "android-version-code self-test: $failures of $checks checks failed" >&2
    return 1
  fi
  echo "android-version-code self-test passed ($checks checks)"
}

main() {
  if [[ $# -ne 1 ]]; then
    echo "usage: android-version-code.sh <vMAJOR.MINOR.PATCH[-rc.N]> | --self-test" >&2
    exit 1
  fi
  if [[ "$1" == "--self-test" ]]; then
    run_self_test
    exit $?
  fi
  version_code_for_tag "$1" || exit 1
}

main "$@"
