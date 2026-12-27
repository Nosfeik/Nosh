# Completion: a completer for every tool nosh has a spec of, and templates.
#
#   NOSH_COMPLETE=0             zsh's own completions, for everything
#   NOSH_COMPLETE_SKIP=( curl ) and for these; '*' for all those it has one of

typeset -ga _nosh_specs=() _nosh_prefixes=()
typeset -gA _nosh_theirs=()
# What the lists look like when the user has not said it: see `_nosh_look`.
typeset -g _nosh_hole_style=bold
# The variables of the session, for the daemon to offer, and those it is only
# told that are there.
typeset -ga _nosh_session=(
  TARGET RHOST RHOSTS LHOST ATTACKER_IP LPORT DOMAIN URL IFACE INTERFACE
  DC DC_IP DC_HOST DNS RPORT ANDROID_SERIAL PKG NOSH_TARGETS
)
typeset -ga _nosh_session_secret=( PASSWORD NTHASH NT_HASH )

# The session's variables in pairs, joined, in REPLY: `=value`, or nothing for
# a secret.
_nosh_session_vars() {
  emulate -L zsh
  local each
  local -a pairs
  for each in $_nosh_session; do
    [[ -n ${(P)each} ]] && pairs+=( $each "=${(P)each}" )
  done
  # The name of who owns the shell says nothing of the target.
  [[ -n $USER && $USER != "$LOGNAME" && $USER != "$USERNAME" ]] && pairs+=( USER "=$USER" )
  for each in $_nosh_session_secret; do
    [[ -n ${(P)each} ]] && pairs+=( $each '' )
  done
  REPLY="${(pj:\0:)pairs}"
}

# ------------------------------------------------------------ taking over

# The tools and the colors come from the daemon when it is there.
_nosh_specs_ask() {
  emulate -L zsh
  local REPLY
  (( _nosh_ready )) && _nosh_send specs
  return 0
}

_nosh_on_specs() {
  emulate -L zsh
  _nosh_specs=( ${(0)2} )
  _nosh_prefixes=( ${(0)7} )
  _nosh_hole_style=$6
  _nosh_look $3 $4 $5 $8
  _nosh_take
}

# Puts nosh in the place of what completed each tool until now, which is kept:
# it comes back when nosh cannot answer. Without `compinit` there is nothing to
# do yet; if it is run again, this is done again.
_nosh_take() {
  emulate -L zsh
  (( $#_nosh_specs && $+functions[compdef] && $+_comps )) || return 0
  [[ $_comps[$_nosh_specs[1]] == _nosh ]] && return 0
  local each
  for each in $_nosh_specs; do
    [[ -n $_comps[$each] && $_comps[$each] != _nosh ]] && _nosh_theirs[$each]=$_comps[$each]
    _comps[$each]=_nosh
  done
  for each in $_nosh_prefixes; do
    : ${_comps[$each]:=_nosh}
  done
  _comps[nosh]=_nosh_self
}

# Styles only for the lists of nosh, and only those the user has not set: a
# menu to walk through with the arrows (at once, if the list does not fit in the
# screen), and the colors of nosh. They are found
# by the fourth part of the context, `nosh`.
_nosh_look() {
  emulate -L zsh
  local value context=':completion::complete:nmap:nosh:options'
  local -a set
  zstyle -d ':completion:*:*:*:nosh:*' menu
  zstyle -d ':completion:*:*:*:nosh:*' list-colors
  zstyle -d ':completion:*:*:*:nosh:*' list-grouped
  zstyle -d ':completion:*:*:*:nosh:(options|commands)' list-grouped
  zstyle -a $context menu set || zstyle -a ${context%:options}: menu set || zstyle -a ${context%options}default menu set ||
    zstyle ':completion:*:*:*:nosh:*' menu yes=long select=long-list select
  zstyle -a $context list-colors set || zstyle -a ${context%options}default list-colors set ||
    zstyle ':completion:*:*:*:nosh:*' list-colors "=(#b)(*[^ ])( ##-- *)=0=$1=$2" "=-- *=$2" "ma=$3" \
      "di=$4" "ln=$4" "ex=$1" "fi=$1"
  # The names of one flag go together; two hosts with the same note do not.
  if ! zstyle -s $context list-grouped value; then
    zstyle ':completion:*:*:*:nosh:*' list-grouped no
    zstyle ':completion:*:*:*:nosh:(options|commands)' list-grouped yes
  fi
}

# ------------------------------------------------------------ the completer

_nosh_fallback() {
  if (( $+_nosh_theirs[$words[1]] )); then
    eval "$_nosh_theirs[$words[1]]"
  elif (( $+_nosh_theirs[$service] )); then
    eval "$_nosh_theirs[$service]"
  else
    _default
  fi
}

_nosh() {
  local tool=${words[1]:t}
  if ! _nosh_wants complete || (( ! _nosh_ready )) ||
     [[ -n ${(M)NOSH_COMPLETE_SKIP:#$tool} ]] ||
     [[ -n ${(M)NOSH_COMPLETE_SKIP:#\*} && -n $_nosh_theirs[$tool] ]]; then
    _nosh_fallback
    return
  fi

  local REPLY quote=$compstate[quote]
  local -a reply lang
  _nosh_lang; lang=$REPLY
  _nosh_session_vars
  if ! _nosh_call 0.3 complete $lang "$quote" "$PREFIX" \
      "${(pj:\0:)words[1,CURRENT-1]}" "${(pj:\0:)words[CURRENT+1,-1]}" "$REPLY"; then
    _nosh_fallback
    return
  fi
  # Where nosh knows nothing of what goes there, files, as always; and where it
  # has nothing to offer, whoever completed this tool before may.
  if (( $#reply == 1 )) || [[ $+_nosh_theirs[$tool] == 1 && $reply[3] == message ]]; then
    _nosh_fallback
    return
  fi
  local prefix=$PREFIX iprefix=$IPREFIX
  _nosh_add "${reply[@]}" && return
  (( $+_nosh_theirs[$tool] )) && [[ $reply[3] != line ]] || return 1
  PREFIX=$prefix IPREFIX=$iprefix
  _nosh_fallback
}

# Hands an answer of the daemon to zsh: how much of the word stays, and the
# groups.
_nosh_add() {
  local curcontext="${curcontext%:*:*}:${${words[1]:t}//:/-}:nosh"
  local kind tag title detail name
  local -a expl args
  local -i skip=$1 sets=0 loose=0 before=$compstate[nmatches]
  shift
  # For every group: `_description` only gives them to its own.
  zstyle -a ":completion:${curcontext}:default" list-colors expl && _comp_colors+=( "${expl[@]}" )
  # Not `compset -p`: it does nothing when no more is left.
  if (( skip )); then
    IPREFIX+=${PREFIX[1,skip]}
    PREFIX=${PREFIX[skip+1,-1]}
  fi
  while (( $# )); do
    kind=$2 tag=$3 title=$4 detail=$5
    shift 5
    case $kind in
      matches)
        args=()
        while [[ $1 == set ]]; do
          (( ++sets ))
          name=_nosh_set_$sets
          (( $#args )) && args+=( -- )
          local -a ${name} ${name}_v
          set -A $name "${(@0)3}"
          args+=( $name )
          if [[ -n $4 ]]; then
            set -A ${name}_v "${(@0)4}"
            args+=( ${name}_v )
          fi
          # In the order they come: `_describe` only heeds it when it is here.
          args+=( -V $tag )
          if [[ -n $2 ]]; then
            args+=( "${(@0)2}" )
            [[ $2 == -U* ]] && loose=1
          fi
          shift 4
        done
        # `-O`: options, also where no dash was typed yet.
        [[ $tag == options ]] && tag=-O || tag=-t$tag
        _describe -V $tag "$title" "${args[@]}"
        ;;
      files) _wanted files expl "$title" _files ${detail:+-g} $detail ;;
      dirs) _wanted directories expl "$title" _files -/ ;;
      commands) _wanted commands expl "$title" _command_names -e ;;
      message) _message -e $tag "$title" ;;
      line)
        shift $detail words
        (( CURRENT -= detail ))
        _normal
        ;;
    esac
  done
  (( compstate[nmatches] > before )) || return 1
  (( loose )) && _nosh_loose
  return 0
}

# What was typed is not how these begin: it stays until one is chosen.
_nosh_loose() {
  if (( compstate[nmatches] > 1 )) && [[ $compstate[insert] == *unambiguous* ]]; then
    compstate[insert]=
    compstate[list]='list force'
  fi
  return 0
}

# ------------------------------------------------------------ `nosh` itself

_nosh_self() {
  if (( CURRENT == 2 )); then
    local -a orders
    orders=( ${${(k)functions:#^_nosh_cmd_*}#_nosh_cmd_} config locate prompt status restart version )
    _wanted commands expl nosh compadd -a orders
  elif (( $+functions[_nosh_args_$words[2]] )); then
    _nosh_args_$words[2]
  else
    _default
  fi
}

_nosh_args_tpl() {
  local -a reply
  _nosh_tpl_find $words[3,CURRENT-1] $PREFIX || return 1
  _nosh_tpl_add
  _nosh_loose
}

_nosh_complete_precmd() {
  emulate -L zsh
  (( $#_nosh_specs )) && _nosh_take
  return 0
}

_nosh_ready_functions+=( _nosh_specs_ask )
_nosh_settings_functions+=( _nosh_specs_ask )
add-zsh-hook precmd _nosh_complete_precmd
