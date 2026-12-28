# nosh, the zsh side: a connection to the daemon and the hooks of each feature.
#
# Nothing here waits for the daemon while a line is being typed: requests go
# out, answers come in through `zle -F`. If the binary or the daemon is not
# there, the shell stays as it was, without a word.
#
# Loaded once per shell, after everything else in .zshrc:
#   source ~/.local/share/nosh/zsh/nosh.plugin.zsh
#
# Variables, all optional:
#   NOSH              0: nothing of nosh, from the start or from the next prompt
#   NOSH_HIGHLIGHT, NOSH_COMPLETE, NOSH_PICK, NOSH_ENGAGE, NOSH_HISTORY,
#   NOSH_PROMPT, NOSH_TOOLS
#                     0 or 1: each feature, over what the settings file says
#   NOSH_LANG         en: English. Without it, Spanish, whatever the system says
#   NOSH_THEME, NOSH_ACCENT, NOSH_COMMANDS, NOSH_LAYOUT...
#                     a key of ~/.config/nosh/config.toml, for this shell only
#   NOSH_STYLES       associative array: NOSH_STYLES[ip]='accent bold'
#   NOSH_PIECE        another: NOSH_PIECE[time.seconds]=true
#   NOSH_COLORS       24, 256, 16, 8 or 0, when it is not guessed right
#   NOSH_BIN          the binary
#   NOSH_RUNTIME_DIR  the folder of the socket

# The shell as if this file was not here.
[[ "${NOSH-}" != '0' && "${NOSH-}" != 'no' && "${NOSH-}" != 'off' && "${NOSH-}" != 'false' ]] || 'builtin' 'return' '0'

# An alias of ours or yours must not change what the functions below say.
'builtin' 'typeset' '-ga' '_nosh_restore'
_nosh_restore=()
[[ ! -o 'aliases' ]] || _nosh_restore+=('aliases')
[[ ! -o 'sh_glob' ]] || _nosh_restore+=('sh_glob')
[[ ! -o 'no_brace_expand' ]] || _nosh_restore+=('no_brace_expand')
'builtin' 'setopt' 'no_aliases' 'no_sh_glob' 'brace_expand'

typeset -g NOSH_VERSION=0.1.0
typeset -g _nosh_root=${${(%):-%x}:A:h}

# ------------------------------------------------------------ frames

# Sends a request: its kind and its fields. Leaves its number in REPLY.
_nosh_send() {
  emulate -L zsh -o no_multibyte
  (( _nosh_fd )) || return 1
  local head="$1 $(( ++_nosh_id ))" field
  shift
  for field in "$@"; do head+=" $#field"; done
  if ! syswrite -o $_nosh_fd -- "$head"$'\n'"${(j::)@}" 2>/dev/null; then
    _nosh_close failed
    return 1
  fi
  REPLY=$_nosh_id
}

# What `zle -F` calls when the daemon has said something.
_nosh_read() {
  emulate -L zsh -o no_multibyte
  if (( $1 != _nosh_fd )); then
    zle -F $1 2>/dev/null
    return 0
  fi
  local chunk
  if ! sysread -i $_nosh_fd -s 65536 chunk 2>/dev/null; then
    _nosh_close
    return 0
  fi
  _nosh_in+=$chunk
  _nosh_frames
}

# Takes the whole frames out of what has been read and gives each one to
# `_nosh_on_<kind> id field...`.
_nosh_frames() {
  emulate -L zsh -o no_multibyte
  local -i end at length size=$#_nosh_in
  local -a head fields
  local start newline=$'\n'
  while (( size )); do
    # The header is short: no need to look for its end in all of it.
    start=${_nosh_in[1,512]}
    if [[ $start != *$newline* ]]; then
      (( size > 512 )) || return 0
      start=$_nosh_in
      [[ $start == *$newline* ]] || return 0
    fi
    start=${start%%$newline*}
    end=$(( $#start + 1 ))
    head=( ${(s: :)start} )
    at=end+1
    length=0
    (( $#head > 2 )) && length=$(( ${(j:+:)head[3,-1]} ))
    (( size >= end + length )) || return 0
    fields=()
    for length in $head[3,-1]; do
      fields+=( "${_nosh_in[at,at+length-1]}" )
      (( at += length ))
    done
    # While a completion is worked out nothing can be painted: what is not its
    # answer waits until it ends.
    if (( $+compstate && head[2] != _nosh_want )); then
      _nosh_held+=${_nosh_in[1,at-1]}
      head[1]=held
    fi
    # Nearly always there is nothing after it.
    if (( at > size )); then _nosh_in= size=0; else _nosh_in=${_nosh_in[at,-1]} size=$(( size - at + 1 )); fi
    if (( head[2] && head[2] == _nosh_want )); then
      _nosh_want=0
      _nosh_got=( "$head[1]" "${fields[@]}" )
    elif (( $+functions[_nosh_on_$head[1]] )); then
      _nosh_on_$head[1] $head[2] "${fields[@]}"
    fi
  done
}

_nosh_held_now() {
  emulate -L zsh -o no_multibyte
  [[ -n $_nosh_held ]] || return 0
  _nosh_in=$_nosh_held$_nosh_in
  _nosh_held=
  _nosh_frames
}

# Asks and waits, at most the seconds of $1: only for what cannot go on
# without the answer (a completion, the last colors of a line). The fields
# come in `reply`.
_nosh_call() {
  emulate -L zsh -o no_multibyte
  (( _nosh_ready )) || return 1
  local -F limit=$(( EPOCHREALTIME + $1 )) left
  local chunk
  shift
  _nosh_send "$@" || return 1
  _nosh_want=$REPLY
  _nosh_got=()
  while (( _nosh_want )); do
    left=$(( limit - EPOCHREALTIME ))
    if (( left <= 0 )); then
      _nosh_want=0
      return 1
    fi
    sysread -i $_nosh_fd -s 65536 -t $left chunk 2>/dev/null
    case $? in
      0) _nosh_in+=$chunk; _nosh_frames ;;
      4) ;;
      *) _nosh_want=0; _nosh_close; return 1 ;;
    esac
  done
  [[ $_nosh_got[1] != error ]] || return 1
  reply=( "${(@)_nosh_got[2,-1]}" )
}

# ------------------------------------------------------------ connection

# The same rules as `runtime::dir` in crates/nosh-core.
_nosh_find_dir() {
  emulate -L zsh
  if [[ -n $NOSH_RUNTIME_DIR ]]; then
    _nosh_dir=$NOSH_RUNTIME_DIR
  elif [[ -n $XDG_RUNTIME_DIR && -O $XDG_RUNTIME_DIR ]]; then
    _nosh_dir=$XDG_RUNTIME_DIR/nosh
  else
    _nosh_dir=/tmp/nosh-$EUID
  fi
}

# Connects; when nobody listens, has the binary bring the daemon up. After a
# failure the socket can be that of a daemon on its way out, and the binary
# knows how to wait for the next one.
_nosh_open() {
  emulate -L zsh
  (( _nosh_fd || _nosh_starting || _nosh_failures >= 3 )) && return 0
  (( ! _nosh_failures )) && _nosh_connect || _nosh_up
}

_nosh_connect() {
  emulate -L zsh
  local socket=$_nosh_dir/nosh.sock REPLY
  local -a reply
  local -i fd=0
  [[ -S $socket && -O $socket ]] || return 1
  # A high descriptor: the low ones are for `exec 3<>/dev/tcp/...`. zsh says
  # which one is free by opening and closing it.
  {
    exec {fd}</dev/null
    exec {fd}<&-
    zsocket -d $fd $socket || return 1
  } 2>/dev/null
  _nosh_fd=$fd
  _nosh_in=
  zle -F -w $_nosh_fd _nosh_read
  _nosh_context all
  _nosh_send hello $NOSH_VERSION 1 "${reply[@]}"
  # From here on the connection answers for itself.
  return 0
}

# `nosh up` starts the daemon, or replaces one of another version, and writes
# where it listens. Its end is waited for like any other answer.
_nosh_up() {
  emulate -L zsh
  local -i fd
  exec {fd}< <(NOSH_RUNTIME_DIR=$_nosh_dir exec $_nosh_bin up </dev/null 2>/dev/null)
  _nosh_starting=$fd
  zle -F -w $fd _nosh_up_done
}

_nosh_up_done() {
  emulate -L zsh
  local -i fd=$1
  local line
  sysread -i $fd line 2>/dev/null
  zle -F $fd
  _nosh_starting=0
  if [[ -n $line ]]; then
    _nosh_connect
  else
    (( ++_nosh_failures ))
    _nosh_lost
  fi
  # Closed last, here and in `_nosh_close`: if what was opened above took the
  # same number, zsh would not watch it (it is still going through the ones it
  # had when it called us).
  exec {fd}<&-
}

_nosh_on_hello() {
  emulate -L zsh
  # $2 the daemon's version, $3 its protocol, $4 whether its disk is ours
  if [[ $4 == foreign && $_nosh_dir != /tmp/nosh-$EUID ]]; then
    # The host's daemon, seen from a container that shares its folder.
    _nosh_dir=/tmp/nosh-$EUID
    _nosh_ready=1
    _nosh_close
    _nosh_open
    return
  fi
  if [[ $2 != $NOSH_VERSION ]] && (( ! _nosh_renewed )); then
    _nosh_renewed=1 _nosh_ready=1
    _nosh_close
    _nosh_up
    return
  fi
  if [[ $3 != 1 ]]; then
    _nosh_failures=3
    _nosh_close
    return
  fi
  _nosh_ready=1
  local each
  for each in $_nosh_ready_functions; do $each; done
}

# The daemon went, or we leave it. With `failed`, or when it never got to greet
# us, it counts against it: after three in a row nosh is off in this shell.
_nosh_close() {
  emulate -L zsh
  (( _nosh_fd )) || return 0
  local -i fd=$_nosh_fd
  (( _nosh_ready )) || set -- failed
  zle -F $fd 2>/dev/null
  _nosh_fd=0
  _nosh_ready=0
  _nosh_in=
  _nosh_held=
  _nosh_want=0
  _nosh_told=()
  _nosh_asked=()
  _nosh_vars_told=
  [[ $1 == failed ]] && (( ++_nosh_failures ))
  _nosh_lost $1
  exec {fd}>&-
}

_nosh_lost() {
  local each
  for each in $_nosh_lost_functions; do $each $1; done
}

_nosh_on_error() { : }

# What this shell started has the socket too, and can outlive it.
_nosh_leave() {
  # A subshell that ends with `exit` comes here too, with our connection.
  (( _nosh_fd && ! ZSH_SUBSHELL )) && _nosh_send bye
  return 0
}

# ------------------------------------------------------------ settings

typeset -gA _nosh_settings

_nosh_on_settings() {
  emulate -L zsh
  shift
  # Always in pairs.
  _nosh_settings=( "$@" )
  local each
  for each in $_nosh_settings_functions; do $each; done
}

# Whether a feature is wanted: its variable, else the settings file, else $2.
# None is with `NOSH=0`.
_nosh_wants() {
  emulate -L zsh
  [[ $NOSH == (0|no|off|false) ]] && return 1
  local name=NOSH_${(U)1}
  local value=${(P)name:-${_nosh_settings[$1]:-${2:-1}}}
  [[ $value != (0|no|off|false) ]]
}

# ------------------------------------------------------------ `nosh`

# The language of all that nosh says, in REPLY: the same rule as
# `Lang::chosen` in crates/nosh-spec.
_nosh_lang() {
  emulate -L zsh
  [[ $NOSH_LANG == en* ]] && REPLY=en || REPLY=es
}

# The binary, with what this shell has chosen even if it was not exported.
_nosh_run() {
  emulate -L zsh
  local REPLY
  _nosh_lang
  NOSH_LANG=$REPLY NOSH_RUNTIME_DIR=$_nosh_dir NOSH_BACKGROUND=$_nosh_background \
    NOSH_COLORS=$_nosh_depth command $_nosh_bin "$@"
}

# What has to touch this shell is a `_nosh_cmd_<order>` of its file, and the
# rest is the binary's. `_nosh_args_<order>` completes its words.
nosh() {
  emulate -L zsh
  if (( $+functions[_nosh_cmd_$1] )); then
    _nosh_cmd_$1 "${@:2}"
  else
    _nosh_run "$@"
  fi
}

# ------------------------------------------------------------ context

# What the daemon needs to know of this shell, in pairs, in `reply`: all of it
# with `all`, else what changed since it was last told.
_nosh_context() {
  emulate -L zsh
  local -A now
  now[cwd]=$PWD
  now[home]=$HOME
  now[path]=$PATH
  now[aliases]="${(pj:\0:)${(@kv)aliases}}"
  now[galiases]="${(pj:\0:)${(@k)galiases}}"
  now[saliases]="${(pj:\0:)${(@k)saliases}}"
  now[named-dirs]="${(pj:\0:)${(@kv)nameddirs}}"
  now[options]="${(pj:\0:)${(@k)options[(R)on]:*_nosh_options}}"
  now[background]=${_nosh_background:-$COLORFGBG}
  local each name
  local -a set
  for each in $_nosh_keys; do
    name=NOSH_$each
    [[ -n ${(P)name} ]] && set+=( ${${(L)each}//_/-} "${(j:,:)${(P)name}}" )
  done
  for each in ${(k)NOSH_STYLES}; do set+=( styles.$each "$NOSH_STYLES[$each]" ); done
  for each in ${(k)NOSH_PIECE}; do set+=( piece.$each "$NOSH_PIECE[$each]" ); done
  now[variables]="${(pj:\0:)set}"
  now[depth]=$_nosh_depth
  # Counted by their names: `$#functions` writes out every function to count
  # it, and powerlevel10k leaves more than a thousand.
  # Even so they take longer than all the rest: only when the prompt is there.
  local -a names=()
  [[ $1 == (all|functions) ]] && names=( ${(k)functions} )
  if [[ $1 == all ]] || (( $#names && $#names != _nosh_functions )); then
    _nosh_functions=$#names
    names=( ${names:#_*} )
    now[functions]="${(pj:\0:)${(@)names:|_nosh_stand_ins}}"
  fi
  if [[ $1 == all ]]; then
    now[multibyte]=$_nosh_multibyte
    now[builtins]="${(pj:\0:)${(@k)builtins}}"
    _nosh_told=()
  fi
  for each in $_nosh_context_functions; do $each; done
  reply=()
  local key
  for key in ${(k)now}; do
    [[ $+_nosh_told[$key] == 1 && $now[$key] == "$_nosh_told[$key]" ]] && continue
    _nosh_told[$key]=$now[$key]
    reply+=( $key "$now[$key]" )
  done
}

# Tells the daemon about variables: set or not, and the value only of those that
# are a place on disk or one of the session's. Fails when there was nothing to
# tell.
_nosh_vars() {
  emulate -L zsh -o extended_glob
  local name value
  local -a fields
  for name in $@; do
    [[ $name == [A-Za-z_][A-Za-z0-9_]# ]] || continue
    if (( ! ${(P)+name} )); then
      fields+=( $name 0 '' )
      continue
    fi
    value=
    [[ ${(Pt)name} == scalar* ]] && value=${(P)name}
    if [[ $value == [/~]* || $name == (TARGET|RHOST|RHOSTS|LHOST|RPORT|LPORT|DOMAIN|DC|DC_IP|URL|WORDLIST) ]]; then
      fields+=( $name = "$value" )
    else
      fields+=( $name 1 '' )
    fi
  done
  (( $#fields )) && _nosh_send var "${fields[@]}"
}

# The variables the daemon asked for once may have changed since.
_nosh_vars_again() {
  emulate -L zsh
  (( $#_nosh_asked )) || return 0
  local now= name
  for name in $_nosh_asked; do now+="${(P)+name}${(P)name}"$'\0'; done
  [[ $now == "$_nosh_vars_told" ]] && return 0
  _nosh_vars_told=$now
  _nosh_vars $_nosh_asked
}

_nosh_precmd() {
  emulate -L zsh
  if (( ! _nosh_fd )); then
    _nosh_open
    return 0
  fi
  (( _nosh_ready )) || return 0
  local -a reply
  local REPLY
  _nosh_context
  (( $#reply )) && _nosh_send context "${reply[@]}"
  _nosh_vars_again
  return 0
}

# The functions of the last command, once the prompt is on the screen and before
# the first key.
_nosh_context_later() {
  emulate -L zsh
  (( _nosh_ready )) || return 0
  local -a names=( ${(k)functions} ) reply
  (( $#names != _nosh_functions )) || return 0
  local REPLY
  _nosh_context functions
  (( $#reply )) && _nosh_send context "${reply[@]}"
  return 0
}

# ------------------------------------------------------------ start

() {
  # No aliases: the files of the features are read from in here.
  emulate -L zsh -o no_aliases
  [[ -o interactive ]] || return 0
  zmodload zsh/net/socket zsh/system zsh/parameter zsh/datetime zsh/terminfo zsh/zle 2>/dev/null || return 0

  typeset -g _nosh_bin=
  local each
  for each in $NOSH_BIN ${_nosh_root:h}/bin/nosh $commands[nosh]; do
    [[ -x $each && ! -d $each ]] && { _nosh_bin=$each; break }
  done
  [[ -n $_nosh_bin ]] || return 0

  # Loaded again in the same shell: the old connection goes first.
  (( ${_nosh_fd:-0} )) && _nosh_close

  typeset -gi _nosh_fd=0 _nosh_id=0 _nosh_ready=0 _nosh_starting=0 _nosh_failures=0
  typeset -gi _nosh_renewed=0 _nosh_want=0 _nosh_functions=-1 _nosh_multibyte=0
  typeset -g _nosh_in= _nosh_held= _nosh_dir= _nosh_depth= _nosh_vars_told= _nosh_background=
  typeset -gA _nosh_told=()
  typeset -ga _nosh_got=() _nosh_asked=()
  # Functions of the features, called when the daemon is there, when it goes
  # (with `failed` if it was in the middle of something), when the settings arrive, and to add to the context (`now[key]=value`).
  typeset -ga _nosh_ready_functions=() _nosh_lost_functions=()
  typeset -ga _nosh_settings_functions=() _nosh_context_functions=()
  # Functions of ours with the name of a program: for whoever reads the line,
  # it is still the program.
  typeset -ga _nosh_stand_ins=()
  # The keys of the settings file that a variable can change.
  typeset -ga _nosh_keys=( PALETTE THEME ACCENT MINE ERROR COLORS COMMANDS LAYOUT PIECES LEFT RIGHT
    BEFORE BESIDE MARK PAST KEEP SPACING SLOW CHARSET ROWS SIDES FILL JOINT ENDS FRAME GAP SIGN ICONS WORDS
    JOINT_COLOR SIGN_COLOR SIGN_ROOT SECRETS HASHES
    LSD BAT LS_COLORS LIST_COLORS LIST_ICONS LIST_COLUMNS LIST_ORDER LIST_FOLDERS LIST_DATE LIST_SIZE LIST_HEADER
    BAT_NUMBERS BAT_GRID BAT_TITLE BAT_CHANGES BAT_WRAP BAT_PAGING
    ALIAS_LS ALIAS_LL ALIAS_LA ALIAS_LT ALIAS_CAT )
  typeset -ga _nosh_options=( interactivecomments banghist autocd extendedglob )

  # Whether the line editor counts characters or bytes.
  [[ -o multibyte ]] && local sign=ñ && (( $#sign == 1 )) && _nosh_multibyte=1

  # The colors of the terminal. TERM=xterm says eight, and it is what docker
  # sets whatever the terminal is: no xterm of today has so few.
  if [[ -n $NOSH_COLORS ]]; then
    _nosh_depth=$NOSH_COLORS
  elif [[ $COLORTERM == (truecolor|24bit) || $TERM == (xterm*|*-direct*) ]]; then
    _nosh_depth=24
  elif (( ${terminfo[colors]:-0} >= 256 )); then
    _nosh_depth=256
  else
    _nosh_depth=${terminfo[colors]:-0}
  fi

  zle -N _nosh_read
  zle -N _nosh_up_done
  autoload -Uz add-zsh-hook add-zle-hook-widget

  for each in terminal highlight complete template pick engage history prompt tools first; do
    [[ -r $_nosh_root/lib/$each.zsh ]] && source $_nosh_root/lib/$each.zsh
  done

  add-zle-hook-widget line-pre-redraw _nosh_held_now
  add-zsh-hook precmd _nosh_precmd
  add-zle-hook-widget line-init _nosh_context_later
  add-zsh-hook zshexit _nosh_leave
  _nosh_find_dir
}

(( ! $#_nosh_restore )) || 'builtin' 'setopt' $_nosh_restore
'builtin' 'unset' '_nosh_restore'
