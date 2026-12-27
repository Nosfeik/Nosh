# The engagement in this shell: its variables, exported and kept up to date
# with what any other shell sets, and the log of the commands.
#
# For whoever draws or completes with it: `_nosh_engage[target]` and the rest
# of what the daemon says (`Current::pairs` in crates/nosh-engage), `NOSH_ENG`,
# `NOSH_ENG_DIR`, `NOSH_TARGETS`; the functions of `_nosh_engage_functions` are
# called when something of it changes.

typeset -gA _nosh_engage _nosh_engage_theirs
typeset -gaU _nosh_engage_functions
typeset -g _nosh_engage_seen=
typeset -gi _nosh_engage_on=1
typeset -g NOSH_ENG= NOSH_ENG_DIR= NOSH_TARGETS=

# What is in force, in pairs. Only what changed is touched: a TARGET set by
# hand in this shell stays until somebody says another one.
_nosh_engage_apply() {
  emulate -L zsh -o extended_glob
  local -A now=( "$@" )
  _nosh_wants engage && _nosh_engage_on=1 || { _nosh_engage_on=0 now=() }
  local key name value
  for key in ${(k)_nosh_engage[(I)var.*]}; do
    (( $+now[$key] )) && continue
    name=${key#var.}
    [[ ${(P)name} == "$_nosh_engage[$key]" ]] || continue
    if (( $+_nosh_engage_theirs[$name] )); then
      typeset -g -- "$name=$_nosh_engage_theirs[$name]"
    else
      unset $name
    fi
  done
  for key in ${(k)now[(I)var.*]}; do
    name=${key#var.} value=$now[$key]
    [[ $name == [A-Za-z_][A-Za-z0-9_]# ]] || continue
    (( $+_nosh_engage[$key] )) && [[ $value == "$_nosh_engage[$key]" ]] && continue
    (( ! $+_nosh_engage[$key] && ${(P)+name} )) && _nosh_engage_theirs[$name]=${(P)name}
    typeset -gx -- "$name=$value"
  done
  _nosh_engage=( "${(@kv)now}" )
  NOSH_ENG=$now[engagement] NOSH_ENG_DIR=${now[dir]%/} NOSH_TARGETS=$now[targets]
  for name in $_nosh_engage_functions; do $name; done
  (( $+functions[_nosh_prompt_refresh] )) && _nosh_prompt_refresh
  return 0
}

_nosh_on_engage() {
  shift
  (( $# )) && _nosh_engage_apply "$@"
}

# What the daemon has said and nobody has read yet: before a command runs, or
# after one that changed it.
_nosh_engage_take() {
  emulate -L zsh -o no_multibyte
  local chunk
  while (( _nosh_fd )) && sysread -i $_nosh_fd -s 65536 -t 0 chunk 2>/dev/null; do
    _nosh_in+=$chunk
    _nosh_frames
  done
  return 0
}

# Without a daemon to ask, it is in a file of its folder.
_nosh_engage_file() {
  emulate -L zsh
  local text
  [[ -O $_nosh_dir/engage ]] && text=$(<$_nosh_dir/engage) 2>/dev/null
  [[ -n $text && $text != "$_nosh_engage_seen" ]] || return 0
  _nosh_engage_seen=$text
  _nosh_engage_apply "${(@0)text}"
}

# A subshell has our socket too, and what it read would be lost for us.
_nosh_engage_sync() {
  emulate -L zsh
  if (( _nosh_ready && ! ZSH_SUBSHELL )); then _nosh_engage_take; else _nosh_engage_file; fi
}

# `NOSH_ENGAGE=0` typed in the shell is heard at the next prompt.
_nosh_engage_wanted() {
  local -i want=0
  _nosh_wants engage && want=1
  (( want == _nosh_engage_on )) && return 0
  local REPLY
  if (( ! want )); then _nosh_engage_apply; else _nosh_send engage hello; fi
  return 0
}

_nosh_engage_ready() {
  local REPLY each
  _nosh_send engage hello
  # What could not be said before.
  local -a left=( "${(@)_nosh_log_left}" )
  _nosh_log_left=()
  for each in "${(@)left}"; do _nosh_log_send "${(@Q)${(z)each}}"; done
}

# ------------------------------------------------------------ the log

# What is running: engagement, start, shell, folder, target, line. Empty when
# it is not being written down.
typeset -ga _nosh_log_run=()
typeset -ga _nosh_log_left
typeset -g _nosh_log_last=
typeset -g _nosh_log_shell=${${TTY:-?}#/dev/}.$$

# A frame of the log. Without a daemon it waits, in memory, for the next one.
_nosh_log_send() {
  local REPLY
  (( _nosh_ready )) && _nosh_send "$@" && return 0
  (( $#_nosh_log_left < 200 )) && _nosh_log_left+=( "${(j: :)${(@qq)@}}" )
  return 0
}

_nosh_engage_preexec() {
  emulate -L zsh
  local start=$EPOCHREALTIME
  _nosh_log_run=()
  _nosh_engage_sync
  [[ $_nosh_engage[log] == 1 ]] || return 0
  # zsh gives an empty $1 when the line was not saved as it was.
  local line=${1:-${_nosh_history_typed:-$3}}
  # What a blank keeps out of the history stays out of here too.
  [[ -o hist_ignore_space && $line == ' '* ]] && return 0
  [[ -n $_nosh_history_saved ]] && line=$_nosh_history_saved
  [[ $line == (exit|logout|bye)( *|) ]] && return 0
  [[ $line == (nosh|note|eng|target|keep)( *|) ]] || _nosh_log_last=$line
  _nosh_log_run=( "$NOSH_ENG" $start "$_nosh_log_shell" "$PWD" "$TARGET" "$line" )
  _nosh_log_send log-start "${(@)_nosh_log_run}"
}

_nosh_engage_precmd() {
  local code=$? now=$EPOCHREALTIME
  emulate -L zsh
  _nosh_history_typed= _nosh_history_saved=
  _nosh_engage_wanted
  (( $#_nosh_log_run )) || return 0
  _nosh_log_send log-end "${(@)_nosh_log_run}" $(( now - _nosh_log_run[2] )) $code
  _nosh_log_run=()
}

# The terminal was closed with something running: how it ended is not known.
_nosh_engage_exit() {
  emulate -L zsh
  # A subshell that ends with `exit` comes here too: the command goes on.
  (( $#_nosh_log_run && ! ZSH_SUBSHELL )) || return 0
  _nosh_log_send log-end "${(@)_nosh_log_run}" $(( EPOCHREALTIME - _nosh_log_run[2] )) ''
}

# ------------------------------------------------------------ commands

# Runs the binary, and has what it changed before the next command.
_nosh_engage_run() {
  emulate -L zsh
  _nosh_run "$@"
  local -i code=$?
  _nosh_engage_sync
  return code
}

_nosh_cmd_target() { _nosh_engage_run target "$@" }
_nosh_cmd_eng() {
  if [[ $1 == cd && -n $NOSH_ENG_DIR ]]; then
    cd -- $NOSH_ENG_DIR
  else
    _nosh_engage_run eng "$@"
  fi
}

_nosh_cmd_note() { _nosh_engage_run note "$@" }
_nosh_cmd_log() {
  emulate -L zsh
  if [[ $1 != keep ]]; then
    _nosh_engage_run log "$@"
  elif (( $# == 1 )) && [[ -t 0 ]]; then
    # The output of the last one is gone, and nosh runs nothing by itself: the
    # line is left ready, and Enter is yours.
    [[ -n $_nosh_log_last ]] && print -rz -- "nosh log keep $_nosh_log_last"
  else
    NOSH_LOG_RUN=$_nosh_log_run[2]/$_nosh_log_shell _nosh_engage_run log "$@"
  fi
}

# What the completion of `nosh` offers after each one.
_nosh_args_target() {
  local -a orders=( set add rm list clear ) known=( ${(f)NOSH_TARGETS} )
  if (( CURRENT == ${1:-3} )); then
    _wanted commands expl target compadd -a orders
    _wanted hosts expl target compadd -M 'r:|.=* r:|=*' -a known
  else
    _wanted hosts expl target compadd -M 'r:|.=* r:|=*' -a known
  fi
}
_nosh_args_eng() {
  local -i first=${1:-3}
  local -a orders=( new use show rm list close set unset scope dir path cd ) known
  if (( CURRENT == first )); then
    _wanted commands expl engagement compadd -a orders
    return
  fi
  case $words[first] in
    (use|show|rm)
      known=( ${(f)"$(command $_nosh_bin eng list --names 2>/dev/null)"} )
      _wanted engagements expl engagement compadd -a known ;;
    (unset) known=( ${${${(k)_nosh_engage[(I)var.*]}#var.}:#(TARGET|URL|RPORT)} ); _wanted parameters expl variable compadd -a known ;;
    (scope) known=( add out rm ); (( CURRENT == first + 1 )) && _wanted commands expl scope compadd -a known ;;
    (*) _files -/ ;;
  esac
}
_nosh_args_log() {
  local -a orders=( show export mark unmark keep on off path )
  local -a options=( -n --since --until --tool --target --failed --marked --eng -o )
  if [[ $words[3] == keep && CURRENT -gt 3 ]]; then
    shift 3 words; (( CURRENT -= 3 )); _normal
  elif [[ $PREFIX == -* ]]; then
    _wanted options expl option compadd -a options
  elif (( CURRENT == 3 )); then
    _wanted commands expl log compadd -a orders
  else
    _files
  fi
}
_nosh_short_target() { _nosh_args_target 2 }
_nosh_short_eng() { _nosh_args_eng 2 }
_nosh_short_keep() { shift 1 words; (( CURRENT-- )); _normal }

# `target` for `nosh target`, unless there is something else by that name.
for each in target eng note; do
  (( $+commands[$each] || $+aliases[$each] || $+functions[$each] )) ||
    functions[$each]="_nosh_cmd_$each \"\$@\""
done
(( $+commands[keep] || $+aliases[keep] || $+functions[keep] )) || keep() { _nosh_cmd_log keep "$@" }
if (( $+functions[compdef] )); then
  for each in target eng keep; do
    [[ $functions[$each] == *_nosh_cmd_* ]] && compdef _nosh_short_$each $each
  done
fi

_nosh_ready_functions+=( _nosh_engage_ready )
_nosh_settings_functions+=( _nosh_engage_wanted )
add-zsh-hook preexec _nosh_engage_preexec
add-zsh-hook precmd _nosh_engage_precmd
add-zsh-hook zshexit _nosh_engage_exit
