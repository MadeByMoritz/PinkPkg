# SPDX-License-Identifier: LicenseRef-MOL-1.0
# bash completion for pinkpkg: apt's completion plus the PinkStarOS projects
# and the packages of their releases.

_pinkpkg() {
	if ! declare -F _apt >/dev/null 2>&1; then
		# shellcheck source=/dev/null
		. /usr/share/bash-completion/completions/apt 2>/dev/null || true
	fi
	if declare -F _apt >/dev/null 2>&1; then
		_apt "$@"
	fi
	local cur=${COMP_WORDS[COMP_CWORD]} words
	if [ "$COMP_CWORD" -eq 1 ]; then
		mapfile -t -O "${#COMPREPLY[@]}" COMPREPLY < <(compgen -W "catalog" -- "$cur")
		return 0
	fi
	case ${COMP_WORDS[1]} in
	install | reinstall | remove | purge | show | policy | download | source | search)
		words="orbit sputnik sanctuary daybreak zenit pinkpkg moritzedit moritzedit-neo kosmos starsync eclipse"
		words+=" $(sed -n 's/^ *"package": "\([a-z0-9.+-]*\)".*/\1/p' /var/lib/pinkpkg/lists/*.json 2>/dev/null | sort -u | tr '\n' ' ')"
		mapfile -t -O "${#COMPREPLY[@]}" COMPREPLY < <(compgen -W "$words" -- "$cur")
		;;
	esac
	return 0
}
complete -F _pinkpkg pinkpkg
