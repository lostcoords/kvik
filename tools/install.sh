#!/usr/bin/env bash
# Run the installer only after the whole script has arrived.
set -euo pipefail

fail() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

download() {
  curl --proto '=https' --proto-redir '=https' -fsSL -o "$2" "$1" || fail "cannot download $1."
}

install_kvik() {
  [ "$#" -le 1 ] || fail 'usage: install.sh [archive.tar.gz]'
  local channel="${KVIK_CHANNEL:-stable}" bin_dir="${HOME}/.local/bin" os arch name url archive version
  local sum=(sha256sum)
  case "$(uname -m)" in arm64 | aarch64) arch=aarch64 ;; x86_64 | amd64) arch=x86_64 ;; *) fail "no package for $(uname -m)." ;; esac
  case "$(uname -s)" in Darwin) os=apple-darwin ;; Linux) os=unknown-linux-gnu ;; *) fail "no package for $(uname -s)." ;; esac

  mkdir -p "${HOME}/.local"
  staging="$(mktemp -d "${HOME}/.local/.kvik-install.XXXXXX")"
  trap 'rm -rf "${staging}"' EXIT
  if [ "$#" = 1 ]; then
    archive="$1"
  else
    case "${channel}" in
      stable) url=latest/download ;;
      nightly) url=download/nightly ;;
      *) fail 'KVIK_CHANNEL must be stable or nightly.' ;;
    esac
    url="https://github.com/lostcoords/kvik/releases/${url}"
    name="kvik-${arch}-${os}.tar.gz"
    archive="${staging}/${name}"
    download "${url}/SHA256SUMS" "${staging}/SHA256SUMS"
    download "${url}/${name}" "${archive}"
    # Linux has sha256sum; macOS has shasum.
    command -v sha256sum > /dev/null || sum=(shasum -a 256)
    awk -v name="${name}" '$2 == name { print; found = 1 } END { exit !found }' "${staging}/SHA256SUMS" | (cd "${staging}" && "${sum[@]}" -c - > /dev/null) ||
      fail "${name} does not match its checksum in SHA256SUMS."
  fi
  tar -xzf "${archive}" -C "${staging}" || fail 'the download is not a kvik package.'
  version="$("${staging}/kvik" --version)" || fail 'the new kvik binary does not run on this machine.'

  mkdir -p "${bin_dir}"
  mv -f "${staging}/kvik" "${bin_dir}/kvik"
  printf 'Installed %s/kvik (%s)\n' "${bin_dir}" "${version#kvik }"
  case ":${PATH}:" in
    *":${bin_dir}:"*) ;;
    *) printf 'Add ~/.local/bin to PATH in your shell configuration.\n' ;;
  esac
  printf 'Run kvik --help for supported commands.\n'
}

install_kvik "$@"
