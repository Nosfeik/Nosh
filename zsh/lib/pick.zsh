# The keys that open a picker (`nosh pick`), and what is done with what was
# chosen. The picker draws itself under the line and gives the screen back; it
# does not need the daemon, only what the line has under the cursor does.
#
#   Ctrl+T  files          Alt+I  wordlists
#   Ctrl+R  history        Alt+O  targets
#   Alt+C   folders        Alt+E  templates
#
# Other keys: `[keys]` in the settings. `fzf-keys = true` (or NOSH_FZF_KEYS=1)
# leaves the first three as they were.

# What each one opens, and its key.
typeset -gA _nosh_pick_keys=(
  files '^T' history '^R' dirs '^[c' wordlists '^[i' targets '^[o' templates '^[e'
)
# The ones that are bound now: what, and the key.
typeset -gA _nosh_pick_bound=()
typeset -gi _nosh_pick_on=0

# ------------------------------------------------------------ opening one

# Runs in a subshell: it can export what it wants.
_nosh_pick_exec() {
  local each value
  for each in $_nosh_keys; do
    each=NOSH_$each
    value="${(j:,:)${(P)each}}"
    unset $each
    [[ -n $value ]] && export $each=$value
  done
  # Said twice so that it is there without the settings of the engagement.
  export NOSH_TARGETS="$NOSH_TARGETS" TARGET="$TARGET"
  export NOSH_BACKGROUND=$_nosh_background NOSH_COLORS=$_nosh_depth NOSH_RUNTIME_DIR=$_nosh_dir
  local REPLY
  _nosh_lang
  export NOSH_LANG=$REPLY
  if [[ $1 == history ]]; then
    fc -rl -t '%s' 1 2>/dev/null | $_nosh_bin pick "$@"
  else
    exec $_nosh_bin pick "$@"
  fi
}

# Opens a picker from a widget. Leaves in `reply` how it was left (`enter`, or
# `folder` for Alt+Enter) and what was chosen.
_nosh_pick_open() {
  emulate -L zsh
  local -i cursor=$CURSOR code
  local out
  # The picker goes under the last row of the line, and nothing gray after it.
  POSTDISPLAY=
  CURSOR=$#BUFFER
  zle -R
  out=$( _nosh_pick_exec "$@" --widget 2>/dev/null )
  code=$?
  CURSOR=cursor
  # It was killed: the mouse is still its own.
  (( code > 128 && code != 130 )) && print -n -- '\e[?1006l\e[?1000l\e[?25h'
  zle reset-prompt
  (( code )) && return code
  reply=( "${(@0)out}" )
  # Keys that were typed after Enter.
  [[ -n $reply[2] ]] && zle -U -- "$reply[2]"
  reply=( "$reply[1]" "${(@)reply[3,-2]}" )
}

# What is under the cursor: list, purpose, start, end, text and whether a
# blank is needed, in `place`.
_nosh_pick_place() {
  local -a reply
  if _nosh_call 0.1 pick-at $CURSOR "$BUFFER" "$PREBUFFER"; then
    place=( "${(@)reply}" )
  else
    place=( '' '' $CURSOR $CURSOR '' 0 )
  fi
}

# The picker could not be opened: the key does what it did before nosh.
_nosh_pick_failed() {
  local -i code=$1
  (( code == 130 )) && return 0
  _nosh_pick_theirs $2
  [[ $2 == templates ]] && (( $+functions[_nosh_tpl_widget] )) && { _nosh_tpl_widget; return }
  [[ -n $REPLY ]] && zle $REPLY
}

# Puts what was chosen in the place of what was under the cursor.
_nosh_pick_put() {
  local text="${(j: :)@}"
  (( place[6] )) && text=" $text"
  local rest="${BUFFER[place[4]+1,-1]}"
  [[ -z $rest ]] && text+=' '
  zle split-undo
  BUFFER="${BUFFER[1,place[3]]}$text$rest"
  CURSOR=$(( place[3] + $#text ))
}

# The way a path is written: from the home when it is there, with the quotes
# it needs. One that starts with a dash would be an option.
_nosh_pick_quote() {
  local each
  reply=()
  for each in "$@"; do
    if [[ $each == $HOME/* ]]; then
      reply+=( "~/${(q-)each#$HOME/}" )
    elif [[ $each == -* ]]; then
      reply+=( "./${(q-)each}" )
    else
      reply+=( "${(q-)each}" )
    fi
  done
}

# Goes to a folder without leaving the line that is being typed.
_nosh_pick_go() {
  local each
  builtin cd -- $1 2>/dev/null || return 1
  for each in ${functions[precmd]:+precmd} $precmd_functions; do $each; done
  zle reset-prompt
}

# ------------------------------------------------------------ widgets

_nosh_pick_paths() {
  emulate -L zsh
  local what=$1
  local -a place reply args
  _nosh_pick_place
  [[ $what == wordlists && $place[1] == wordlists && -n $place[2] ]] && args=( -p $place[2] )
  _nosh_pick_open $what -q "$place[5]" $args || { _nosh_pick_failed $? $what; return }
  if [[ $reply[1] == folder ]]; then
    _nosh_pick_go $reply[2]
    return
  fi
  _nosh_pick_quote "${(@)reply[2,-1]}"
  _nosh_pick_put "${(@)reply}"
}

_nosh_pick_files() { _nosh_pick_paths files }
_nosh_pick_wordlists() { _nosh_pick_paths wordlists }

_nosh_pick_dirs() {
  emulate -L zsh
  local -a reply
  _nosh_pick_open dirs || { _nosh_pick_failed $? dirs; return }
  _nosh_pick_go $reply[2]
}

_nosh_pick_history() {
  emulate -L zsh
  local -a reply
  _nosh_pick_open history -q "$BUFFER" || { _nosh_pick_failed $? history; return }
  zle vi-fetch-history -n $reply[2]
  CURSOR=$#BUFFER
}

# With nothing typed, or with Alt+Enter, the one chosen is the target from now
# on; in a line, it is written there.
_nosh_pick_targets() {
  emulate -L zsh
  local -a place reply
  _nosh_pick_place
  [[ $place[1] == targets || -z $place[1] ]] || place=( '' '' $CURSOR $CURSOR '' 0 )
  _nosh_pick_open targets -q "$place[5]" || { _nosh_pick_failed $? targets; return }
  if [[ $reply[1] == folder || -z ${BUFFER//[[:space:]]/} ]]; then
    if (( $+functions[_nosh_cmd_target] )); then
      _nosh_cmd_target set $reply[2] >/dev/null
    else
      export TARGET=$reply[2]
    fi
    (( $+functions[_nosh_prompt_refresh] )) && _nosh_prompt_refresh
    return 0
  fi
  _nosh_pick_put "${(@q-)reply[2,-1]}"
}

# The words of the line are what is looked for; if they are of only one, it is
# that one.
_nosh_pick_templates() {
  emulate -L zsh
  local -a reply
  if [[ -n $BUFFER ]] && (( $+functions[_nosh_tpl_find] )) && _nosh_tpl_find $BUFFER; then
    local -a ids=( "${(@0)reply[1]}" )
    (( $#ids == 1 )) && { _nosh_tpl_put $ids[1]; return }
  fi
  _nosh_pick_open templates -q "$BUFFER" || { _nosh_pick_failed $? templates; return }
  if (( $+functions[_nosh_tpl_put] )); then
    _nosh_tpl_put $reply[2]
  fi
}

# ------------------------------------------------------------ keys

# Whose a key was: fzf's widget if it is loaded, else what zsh has there. In
# REPLY, empty for nothing.
_nosh_pick_theirs() {
  case $1 in
    files) REPLY=transpose-chars; (( $+widgets[fzf-file-widget] )) && REPLY=fzf-file-widget ;;
    history) REPLY=history-incremental-search-backward; (( $+widgets[fzf-history-widget] )) && REPLY=fzf-history-widget ;;
    dirs) REPLY=capitalize-word; (( $+widgets[fzf-cd-widget] )) && REPLY=fzf-cd-widget ;;
    *) REPLY= ;;
  esac
}

_nosh_pick_bind() {
  emulate -L zsh
  local what key map REPLY
  local -i want=0
  _nosh_wants pick && want=1
  _nosh_pick_on=$want
  for what in ${(k)_nosh_pick_keys}; do
    key=$_nosh_pick_keys[$what]
    (( want )) || key=
    [[ $key == "$_nosh_pick_bound[$what]" ]] && continue
    if [[ -n $_nosh_pick_bound[$what] ]]; then
      _nosh_pick_theirs $what
      for map in emacs viins vicmd; do
        if [[ -n $REPLY && $_nosh_pick_bound[$what] == "$_nosh_pick_usual[$what]" ]]; then
          bindkey -M $map $_nosh_pick_bound[$what] $REPLY
        else
          bindkey -M $map -r $_nosh_pick_bound[$what]
        fi
      done
    fi
    _nosh_pick_bound[$what]=$key
    [[ -n $key ]] || continue
    bindkey -M emacs $key nosh-$what
    # In vi mode, Escape and a letter are two orders: only the ones that fzf
    # takes there too, and those that were asked for.
    [[ $key == '^['? && $key == "$_nosh_pick_usual[$what]" && $what != dirs ]] && continue
    for map in viins vicmd; do bindkey -M $map $key nosh-$what; done
  done
  # Ctrl+X Ctrl+T, of the templates.
  if (( $+functions[_nosh_tpl_widget] )); then
    (( want )) && zle -N nosh-template _nosh_pick_templates || zle -N nosh-template _nosh_tpl_widget
  fi
}

# `NOSH_PICK=0` typed in the shell is heard at the next prompt.
_nosh_pick_precmd() {
  emulate -L zsh
  local -i want=0
  _nosh_wants pick && want=1
  (( want == _nosh_pick_on )) || _nosh_pick_bind
}

# The keys of the settings, in pairs, and whether fzf keeps its own.
_nosh_on_pick() {
  emulate -L zsh
  shift
  local -A told=( "$@" )
  local what
  local -a chosen=( ${=told[chosen]} )
  for what in ${(k)_nosh_pick_keys}; do
    _nosh_pick_keys[$what]=$told[$what]
    if (( told[fzf] )) && [[ $what == (files|history|dirs) && -z ${(M)chosen:#$what} ]]; then
      _nosh_pick_theirs $what
      [[ $REPLY == fzf-* ]] && _nosh_pick_keys[$what]=
    fi
  done
  _nosh_pick_bind
}

_nosh_pick_ask() {
  emulate -L zsh
  local REPLY
  (( _nosh_ready )) && _nosh_send pick
  return 0
}

# ------------------------------------------------------------ what is learned

# Where one goes, for the folders. Not what a subshell does.
_nosh_pick_visit() {
  emulate -L zsh
  local REPLY
  (( _nosh_ready && ! ZSH_SUBSHELL )) && _nosh_wants pick && _nosh_send pick-visit $PWD
  return 0
}

# In which folder each line ran: the daemon keeps a number for each, in memory.
_nosh_pick_ran() {
  emulate -L zsh
  local REPLY
  # What a secret was changed for is how the history has it.
  (( _nosh_ready )) && _nosh_wants pick && _nosh_send pick-ran "${_nosh_history_saved:-$1}"
  return 0
}

# ------------------------------------------------------------ commands

_nosh_cmd_pick() { ( _nosh_pick_exec "$@" ) }
_nosh_args_pick() {
  local expl
  (( CURRENT == 3 )) && _wanted commands expl lista compadd -k _nosh_pick_keys
}

() {
  emulate -L zsh
  local what
  typeset -gA _nosh_pick_usual=( "${(@kv)_nosh_pick_keys}" )
  _nosh_keys+=( FZF_KEYS WORDLISTS LOCATE_ROOTS LOCATE_SKIP )
  for what in ${(k)_nosh_pick_keys}; do zle -N nosh-$what _nosh_pick_$what; done
  if [[ $NOSH_FZF_KEYS == (1|on|yes|true) ]]; then
    for what in files history dirs; do
      _nosh_pick_theirs $what
      [[ $REPLY == fzf-* ]] && _nosh_pick_keys[$what]=
    done
  fi
  _nosh_pick_bind
}
_nosh_ready_functions+=( _nosh_pick_ask )
_nosh_settings_functions+=( _nosh_pick_ask )
add-zsh-hook chpwd _nosh_pick_visit
add-zsh-hook preexec _nosh_pick_ran
add-zsh-hook precmd _nosh_pick_precmd
