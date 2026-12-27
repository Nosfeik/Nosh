# `lsd`, `bat` and `LS_COLORS` in nosh's palette, in this shell only: the
# daemon writes their files in nosh's cache and says where they are. Your own
# settings and aliases of those programs are left alone, and with NOSH_TOOLS=0,
# or each one turned off, all is as it was.

# What the daemon said last: `lsd` and `bat` (their folders), `bat-when`,
# `bat-options`, `millions`.
typeset -gA _nosh_tools=()
# The functions and the aliases that are nosh's.
typeset -gA _nosh_tools_functions=() _nosh_tools_aliases=()
# LS_COLORS as nosh left it, and as it was: `set`, `exported` or nothing.
typeset -g _nosh_tools_colors= _nosh_tools_theirs= _nosh_tools_had=
typeset -gi _nosh_tools_asked=0 _nosh_tools_on=0

# Asks again with every change of the settings, the palette or the terminal's
# background: all of them come as `settings`.
_nosh_tools_settings() {
  emulate -L zsh
  if ! _nosh_wants tools; then
    _nosh_tools_off
    return 0
  fi
  local bat=${commands[bat]:-$commands[batcat]}
  local config=${XDG_CONFIG_HOME:-$HOME/.config}
  _nosh_send tools "$HOME" "$config" "${XDG_CACHE_HOME:-$HOME/.cache}" \
    "$commands[lsd]" "$bat" "${BAT_CONFIG_PATH:-${BAT_CONFIG_DIR:-$config/bat}/config}" || return 0
  _nosh_tools_asked=$REPLY _nosh_tools_on=1
}

# NOSH_TOOLS and NOSH are of this shell, and nobody says when they change.
_nosh_tools_precmd() {
  emulate -L zsh
  if _nosh_wants tools; then
    (( _nosh_tools_on || ! _nosh_ready )) || _nosh_tools_settings
  elif (( _nosh_tools_on )); then
    _nosh_tools_off
  fi
}

_nosh_on_tools() {
  emulate -L zsh
  # An answer to what was asked before, which is not how things are now.
  (( $1 == _nosh_tools_asked )) || return 0
  shift
  _nosh_tools=( "$@" )
  _nosh_tools_paint "$_nosh_tools[ls-colors]"
  _nosh_tools_function lsd "$_nosh_tools[lsd]"
  _nosh_tools_function bat "$_nosh_tools[bat]"
  _nosh_tools_function batcat "$_nosh_tools[bat]"
  _nosh_tools_alias "${(@0)_nosh_tools[aliases]}"
}

_nosh_tools_off() {
  emulate -L zsh
  _nosh_tools=() _nosh_tools_asked=0 _nosh_tools_on=0
  _nosh_tools_paint ''
  local each
  for each in lsd bat batcat; do _nosh_tools_function $each ''; done
  _nosh_tools_alias
}

# ------------------------------------------------------------ LS_COLORS

# Puts nosh's, or yours back when there is none. One that you set in the
# meantime is yours too.
_nosh_tools_paint() {
  emulate -L zsh
  local new=$1
  if [[ -z $_nosh_tools_colors || "$LS_COLORS" != "$_nosh_tools_colors" ]]; then
    [[ -n $new ]] || { _nosh_tools_colors=; return 0 }
    _nosh_tools_theirs=$LS_COLORS _nosh_tools_had=
    (( $+LS_COLORS )) && _nosh_tools_had=set
    [[ ${(t)LS_COLORS} == *export* ]] && _nosh_tools_had=exported
  fi
  local old=$LS_COLORS
  if [[ -n $new ]]; then
    export LS_COLORS=$new
  elif [[ $_nosh_tools_had == exported ]]; then
    export LS_COLORS=$_nosh_tools_theirs
  else
    unset LS_COLORS
    [[ -z $_nosh_tools_had ]] || typeset -g LS_COLORS=$_nosh_tools_theirs
  fi
  _nosh_tools_colors=$new
  # The menus of zsh have a copy, made when your .zshrc was read.
  local context
  local -a menu
  for context in ':completion:*' ':completion:*:default'; do
    zstyle -g menu $context list-colors || continue
    [[ "${(j.:.)menu}" == "$old" && -n $old ]] && zstyle $context list-colors "${(s.:.)LS_COLORS}"
  done
  return 0
}

# ------------------------------------------------------------ the programs

# Whether a name is a function of nosh's: yours is never replaced or removed.
_nosh_tools_mine() {
  (( $+functions[$1] )) && [[ "$functions[$1]" == "$_nosh_tools_functions[$1]" ]]
}

_nosh_tools_function() {
  emulate -L zsh
  if [[ -z $2 ]] || (( ! $+commands[$1] )); then
    _nosh_tools_mine $1 && unfunction $1
    _nosh_stand_ins=( ${_nosh_stand_ins:#$1} )
    unset "_nosh_tools_functions[$1]"
    return 0
  fi
  (( $+functions[$1] )) && return 0
  functions[$1]="_nosh_tools_run_${1/batcat/bat} $1 \"\$@\""
  _nosh_tools_functions[$1]=$functions[$1]
  _nosh_stand_ins+=( $1 )
}

# The looks that are not worn for long are removed: one that is gone is asked
# for again, and meanwhile the program is as you have it.
_nosh_tools_gone() {
  (( _nosh_ready )) && _nosh_tools_settings
  return 0
}

# `lsd` finds its colors only in a home, so it has one of its own. git reads
# yours from there.
_nosh_tools_run_lsd() {
  emulate -L zsh
  local home=$_nosh_tools[lsd]
  if [[ ! -d $home ]]; then
    _nosh_tools_gone
    command "$@"
    return
  fi
  HOME=$home XDG_CONFIG_HOME=$home/.config command "$@"
}

_nosh_tools_run_bat() {
  emulate -L zsh
  local themes=$_nosh_tools[bat]
  local -a when
  zmodload -F zsh/stat b:zstat 2>/dev/null && zstat -A when +mtime -- $commands[$1] 2>/dev/null
  # Themes are only for the `bat` that made them, and `bat cache` is about
  # yours.
  if [[ ! -d $themes || $when[1] != $_nosh_tools[bat-when] ]]; then
    _nosh_tools_gone
    command "$@"
    return
  elif [[ $2 == cache ]]; then
    command "$@"
    return
  fi
  local colors=$COLORTERM
  (( $_nosh_tools[millions] )) && colors=truecolor
  # Before yours, so that yours win; BAT_OPTS would leave out your settings.
  BAT_CACHE_PATH=$themes BAT_THEME=nosh COLORTERM=$colors \
    command $1 ${=_nosh_tools[bat-options]} "${@:2}"
}

# ------------------------------------------------------------ aliases

# Takes names and what they do, in pairs: the ones that are wanted now. A name
# you have, as an alias or a function, stays yours.
_nosh_tools_alias() {
  emulate -L zsh
  local -A new
  (( $# > 1 )) && new=( "$@" )
  local each
  for each in ${(k)_nosh_tools_aliases}; do
    [[ "$new[$each]" == "$_nosh_tools_aliases[$each]" ]] && continue
    [[ "$aliases[$each]" == "$_nosh_tools_aliases[$each]" ]] && unalias -- $each
    unset "_nosh_tools_aliases[$each]"
  done
  for each in ${(k)new}; do
    (( $+aliases[$each] || $+functions[$each] )) && continue
    alias -- "$each=$new[$each]"
    _nosh_tools_aliases[$each]=$new[$each]
  done
}

_nosh_settings_functions+=( _nosh_tools_settings )
add-zsh-hook precmd _nosh_tools_precmd
