#!/usr/bin/env bash
# Verifies an APK or AAB meets Play's 16 KB page-size requirement (enforced for new apps and
# updates since Nov 2025). Two independent things must hold:
#   1. Every native library's ELF LOAD segments are aligned to at least 16 KB, so the loader can
#      map them on 16 KB-page devices. Checked with llvm-readelf on each lib/<abi>/*.so.
#   2. (APK only) Uncompressed .so entries start on a 16 KB boundary inside the zip, so they can
#      be mmapped straight from the APK. Checked with `zipalign -c -P 16`. An AAB is not
#      zip-aligned itself; Play aligns the APKs it generates from it.
#
# Only 64-bit ABIs (arm64-v8a, x86_64) are held to 16 KB: 16 KB-page devices run 64-bit code.
# 32-bit libraries, if any, are listed for information.
#
# Usage: scripts/check-android-16kb-alignment.sh <app.apk|app.aab>
#
# Tool lookup (macOS and Linux):
#   llvm-readelf: $LLVM_READELF, else the NDK at $ANDROID_NDK_HOME / $NDK_HOME / $ANDROID_NDK_ROOT
#                 (or the newest $ANDROID_HOME/ndk/*), else PATH.
#   zipalign:     $ZIPALIGN, else the newest $ANDROID_HOME/build-tools/*, else PATH.

set -euo pipefail

readonly REQUIRED_LOAD_SEGMENT_ALIGNMENT=$((0x4000))
readonly ABIS_REQUIRING_16KB=" arm64-v8a x86_64 "
readonly ZIPALIGN_PAGE_SIZE_KB=16
# Standard 4-byte alignment for all other (non-.so) entries, as zipalign expects.
readonly ZIPALIGN_DEFAULT_ALIGNMENT=4

fail() {
  echo "check-android-16kb-alignment: $*" >&2
  exit 1
}

android_sdk_root() {
  local sdk_root="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
  if [[ -z "$sdk_root" && -d "$HOME/Library/Android/sdk" ]]; then
    sdk_root="$HOME/Library/Android/sdk"
  fi
  echo "$sdk_root"
}

# Newest subdirectory of $1 by version sort, or nothing.
newest_versioned_subdirectory() {
  local parent_directory="$1"
  [[ -d "$parent_directory" ]] || return 0
  find "$parent_directory" -mindepth 1 -maxdepth 1 -type d -print | sort -V | tail -n 1
}

find_llvm_readelf() {
  if [[ -n "${LLVM_READELF:-}" ]]; then
    echo "$LLVM_READELF"
    return
  fi
  local ndk_root="${ANDROID_NDK_HOME:-${NDK_HOME:-${ANDROID_NDK_ROOT:-}}}"
  if [[ -z "$ndk_root" ]]; then
    ndk_root="$(newest_versioned_subdirectory "$(android_sdk_root)/ndk")"
  fi
  if [[ -n "$ndk_root" ]]; then
    local candidate
    for candidate in "$ndk_root"/toolchains/llvm/prebuilt/*/bin/llvm-readelf; do
      if [[ -x "$candidate" ]]; then
        echo "$candidate"
        return
      fi
    done
  fi
  command -v llvm-readelf || fail "llvm-readelf not found (set ANDROID_NDK_HOME or LLVM_READELF)"
}

find_zipalign() {
  if [[ -n "${ZIPALIGN:-}" ]]; then
    echo "$ZIPALIGN"
    return
  fi
  local build_tools_directory
  build_tools_directory="$(newest_versioned_subdirectory "$(android_sdk_root)/build-tools")"
  if [[ -n "$build_tools_directory" && -x "$build_tools_directory/zipalign" ]]; then
    echo "$build_tools_directory/zipalign"
    return
  fi
  command -v zipalign || fail "zipalign not found (set ANDROID_HOME or ZIPALIGN)"
}

# Prints the smallest LOAD segment alignment of ELF file $2 (as a decimal number), using readelf $1.
minimum_load_segment_alignment() {
  local readelf_binary="$1"
  local shared_library_path="$2"
  # Align is the last column; the flags column can contain a space ("R E"), so count from the end.
  "$readelf_binary" -lW "$shared_library_path" | awk '
    $1 == "LOAD" {
      alignment = strtonum_portable($NF)
      if (minimum == "" || alignment < minimum) minimum = alignment
    }
    END { if (minimum == "") exit 1; print minimum }
    function strtonum_portable(hex_text,    digits, value, index_position, digit) {
      digits = "0123456789abcdef"
      hex_text = tolower(hex_text)
      sub(/^0x/, "", hex_text)
      value = 0
      for (index_position = 1; index_position <= length(hex_text); index_position++) {
        digit = index(digits, substr(hex_text, index_position, 1)) - 1
        if (digit < 0) exit 2
        value = value * 16 + digit
      }
      return value
    }'
}

check_elf_load_alignment() {
  local archive_path="$1"
  local readelf_binary="$2"
  local extraction_directory="$3"

  # `*` in unzip patterns crosses `/`, so this matches lib/<abi>/x.so (APK) and
  # base/lib/<abi>/x.so (AAB). Exit 11 means no entry matched.
  local unzip_status=0
  unzip -qq -o "$archive_path" '*lib/*.so' -d "$extraction_directory" || unzip_status=$?
  if (( unzip_status == 11 )); then
    fail "$archive_path contains no native libraries under lib/"
  elif (( unzip_status != 0 )); then
    fail "unzip failed on $archive_path (exit $unzip_status)"
  fi

  local failure_count=0
  local library_count=0
  printf '%-14s %-44s %-10s %s\n' "ABI" "LIBRARY" "MIN ALIGN" "RESULT"
  local shared_library_path
  while IFS= read -r shared_library_path; do
    local abi_name library_name minimum_alignment result_label
    abi_name="$(basename "$(dirname "$shared_library_path")")"
    library_name="$(basename "$shared_library_path")"
    library_count=$((library_count + 1))
    if ! minimum_alignment="$(minimum_load_segment_alignment "$readelf_binary" "$shared_library_path")"; then
      printf '%-14s %-44s %-10s %s\n' "$abi_name" "$library_name" "?" "FAIL (no LOAD segments read)"
      failure_count=$((failure_count + 1))
      continue
    fi
    if [[ "$ABIS_REQUIRING_16KB" != *" $abi_name "* ]]; then
      result_label="info (32-bit, not required)"
    elif (( minimum_alignment >= REQUIRED_LOAD_SEGMENT_ALIGNMENT )); then
      result_label="ok"
    else
      result_label="FAIL (< 0x4000)"
      failure_count=$((failure_count + 1))
    fi
    printf '%-14s %-44s 0x%-8x %s\n' "$abi_name" "$library_name" "$minimum_alignment" "$result_label"
  done < <(find "$extraction_directory" -type f -name '*.so' -path '*/lib/*' | sort)

  if (( failure_count > 0 )); then
    echo "ELF LOAD alignment: $failure_count of $library_count libraries fail the 16 KB requirement" >&2
    return 1
  fi
  echo "ELF LOAD alignment: all $library_count libraries pass"
}

check_apk_zip_alignment() {
  local archive_path="$1"
  local zipalign_binary="$2"
  local zipalign_log_path="$3"
  # -v lists every entry (thousands for this app); keep the log and print only what matters.
  if "$zipalign_binary" -c -P "$ZIPALIGN_PAGE_SIZE_KB" -v "$ZIPALIGN_DEFAULT_ALIGNMENT" "$archive_path" >"$zipalign_log_path" 2>&1; then
    echo "zipalign -c -P $ZIPALIGN_PAGE_SIZE_KB: $(tail -n 1 "$zipalign_log_path")"
    return 0
  fi
  echo "zipalign -c -P $ZIPALIGN_PAGE_SIZE_KB failed on $archive_path:" >&2
  grep -i 'BAD' "$zipalign_log_path" >&2 || true
  tail -n 1 "$zipalign_log_path" >&2
  return 1
}

main() {
  [[ $# -eq 1 ]] || fail "usage: check-android-16kb-alignment.sh <app.apk|app.aab>"
  local archive_path="$1"
  [[ -f "$archive_path" ]] || fail "no such file: $archive_path"

  local readelf_binary
  readelf_binary="$(find_llvm_readelf)"
  # Global (not local) so the EXIT trap, which runs after main returns, can still see it.
  work_directory="$(mktemp -d "${TMPDIR:-/tmp}/check-16kb.XXXXXX")"
  trap 'rm -rf "$work_directory"' EXIT

  echo "Checking $archive_path"
  echo "llvm-readelf: $readelf_binary"
  local overall_status=0
  check_elf_load_alignment "$archive_path" "$readelf_binary" "$work_directory/extracted" || overall_status=1

  case "$archive_path" in
    *.apk)
      local zipalign_binary
      zipalign_binary="$(find_zipalign)"
      echo "zipalign: $zipalign_binary"
      check_apk_zip_alignment "$archive_path" "$zipalign_binary" "$work_directory/zipalign.log" || overall_status=1
      ;;
    *.aab) echo "zipalign: skipped for AAB (Play aligns the APKs it generates)" ;;
    *) fail "expected an .apk or .aab file: $archive_path" ;;
  esac

  if (( overall_status != 0 )); then
    echo "16 KB alignment check FAILED for $archive_path" >&2
    exit 1
  fi
  echo "16 KB alignment check passed for $archive_path"
}

main "$@"
