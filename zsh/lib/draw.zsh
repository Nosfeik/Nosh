# What the prompt asks the daemon, and how its answer is laid out. Nothing here
# needs the line editor: it is of the prompt that is being edited (prompt.zsh)
# and of the one that is there before there is an editor (nosh.instant.zsh).
#
# Everything the daemon sends to be shown is safe with `prompt_subst` on or
# off: `$`, a backslash and `%` are written so that they are only themselves.

typeset -gi _nosh_p_known=0     # what is below came from the daemon
typeset -gi _nosh_p_did=0 _nosh_p_code=0 _nosh_p_took=0
typeset -g _nosh_p_left= _nosh_p_past= _nosh_p_below= _nosh_p_air=1 _nosh_p_cursor=
typeset -g _nosh_p_rest= _nosh_p_last= _nosh_p_drawn=
typeset -gi _nosh_p_at=0 _nosh_p_step=1 _nosh_p_rows=1 _nosh_p_indent=1
typeset -ga _nosh_p_right=()    # width, text, width, text...
typeset -ga _nosh_p_next=()     # a left side that waits for an empty line
typeset -ga _nosh_p_wants=()    # the variables some piece reads
typeset -g _nosh_p_sign=        # which list of them this is
typeset -g _nosh_p_waits=       # the commands some piece waits for: a|b|c
typeset -g _nosh_p_typed=       # the one of them that the line runs
typeset -g _nosh_p_remote=
typeset -g _nosh_p_pipe=        # the code of each part of the last command
typeset -g _nosh_p_mode=        # the keymap in force, or nothing while writing

# ------------------------------------------------------------ what it says

# Over SSH, who and where. `sudo` drops the variables that say it: root looks
# for the server among the ones that started it.
_nosh_p_find_remote() {
  emulate -L zsh
  local -i far=0 pid=$PPID
  local stat
  if [[ -n $SSH_CONNECTION$SSH_CLIENT$SSH_TTY ]]; then
    far=1
  elif (( ! EUID )) && [[ ! -e /.dockerenv && ! -e /run/.containerenv ]]; then
    while (( pid > 1 )) && stat=$(</proc/$pid/stat); do
      [[ $stat == *'(sshd'* ]] && { far=1; break }
      # After the name, which can have anything: state and parent.
      pid=${${=${stat##*\) }}[2]}
    done 2>/dev/null
  fi
  (( far )) && _nosh_p_remote=${(%):-%n@%m}
}

# How many cells zsh has to leave free at the right: the terminals that do not
# mind a letter in their last column need none.
_nosh_p_find_indent() {
  emulate -L zsh
  # From 5.9.3 on, zsh gives it a 1 when nobody has said anything.
  if (( ${ZLE_RPROMPT_INDENT:-1} != 1 )); then
    _nosh_p_indent=$ZLE_RPROMPT_INDENT
  elif [[ $TERM == (xterm-kitty|xterm-ghostty|foot*|wezterm|alacritty*) || -n $KITTY_WINDOW_ID ||
          $TERM_PROGRAM == (WezTerm|ghostty) ]]; then
    _nosh_p_indent=0
  else
    _nosh_p_indent=1
  fi
}

# What is asked for, in `reply`: `new` after a command, `again` for the same
# prompt. The order is that of `Ask::read` in crates/nosh-prompt/src/service.rs.
#
# One more thing for the daemon to know does not need a field: it is kept in a
# variable of ours that the piece names in its `vars` (`_nosh_p_mode`), or it
# goes at the end with a name of its own (`pipestatus`). Both arrive in
# `Ask::vars`.
_nosh_p_ask() {
  local reason=$1 pictures=1 target=$TARGET
  [[ $TERM == (linux|dumb) ]] && pictures=0
  # `$TARGET` has no port, so that the tools take it; the engagement knows it.
  # What was given to this shell by hand goes first.
  [[ -n $target && $_nosh_engage[shown] == $target:* ]] && target=$_nosh_engage[shown]
  local lang=es each
  [[ $NOSH_LANG == en* ]] && lang=en
  reply=(
    prompt $reason "$PWD" $COLUMNS $_nosh_p_indent $pictures $_nosh_p_code $_nosh_p_took
    $#jobstates $(( EUID == 0 )) "$_nosh_p_remote" "$target" "$NOSH_ENG" "$NOSH_ENG_DIR"
    $lang "$_nosh_p_typed" $_nosh_p_did
  )
  for each in $_nosh_p_wants; do
    [[ -n ${(P)each} ]] && reply+=( "$each=${(P)each}" )
  done
  [[ $_nosh_p_pipe == *' '* ]] && reply+=( "pipestatus=$_nosh_p_pipe" )
  # The right side in one field: taking fields apart is what takes longest.
  reply+=( packed=1 "wants=$_nosh_p_sign" )
  return 0
}

# Keeps an answer. Fails when it is the one that is already there.
_nosh_p_take() {
  emulate -L zsh
  local all="${(pj:\0:)@}"
  _nosh_p_known=1
  [[ $all == "$_nosh_p_last" ]] && return 1
  _nosh_p_last=$all
  _nosh_p_left=$1 _nosh_p_at=$2 _nosh_p_past=$3 _nosh_p_below=$4 _nosh_p_air=$5 _nosh_p_cursor=$6
  if (( $# == 7 )) || [[ $8 == <-> ]]; then
    # A daemon of before the pieces asked for anything: the right side follows.
    _nosh_p_right=( "${@[8,-1]}" )
    set -- "${@[1,7]}" "$_nosh_p_wants" ""
  elif (( $# == 10 )); then
    _nosh_p_right=( "${(@0)10}" )
  else
    _nosh_p_right=( "${@[10,-1]}" )
  fi
  _nosh_p_waits=$9
  _nosh_p_next=()
  # Only `=`: the ones there are.
  if [[ $8 != '=' ]]; then
    local names=$8
    [[ $names == '='* ]] && _nosh_p_sign=${${names%% *}#=} names=${names#* }
    if [[ $names != "$_nosh_p_wants" ]]; then
      # A piece reads a variable that was not told: the same is asked again.
      _nosh_p_wants=( ${=names} )
      _nosh_p_again=1
    fi
  fi
  if [[ $7 != "$_nosh_p_rest" ]]; then
    _nosh_p_rest=$7
    _nosh_p_keep
  fi
  return 0
}

# The prompt of when nobody answers, for the first moment of the next shell.
_nosh_p_keep() {
  emulate -L zsh
  local file=${XDG_CACHE_HOME:-$HOME/.cache}/nosh/prompt
  local new="$_nosh_p_air $_nosh_p_cursor"$'\n'$_nosh_p_rest old=
  {
    [[ -r $file ]] && old=$(<$file)
    [[ $old == "$new" ]] && return 0
    [[ -d ${file:h} ]] || { zmodload -F zsh/files b:zf_mkdir && zf_mkdir -p ${file:h} }
    print -r -- "$new" >| $file
  } 2>/dev/null
  return 0
}

# What zsh can say by itself: the mark, who, the folder and how it ended.
_nosh_p_alone() {
  emulate -L zsh
  local -a rest
  if [[ -z $_nosh_p_rest ]]; then
    local file=${XDG_CACHE_HOME:-$HOME/.cache}/nosh/prompt text=
    [[ -r $file && -O $file ]] && text=$(<$file) 2>/dev/null
    rest=( "${(@f)text}" )
    if (( $#rest == 7 )); then
      _nosh_p_air=${rest[1]%% *} _nosh_p_cursor=${rest[1]#* }
      _nosh_p_rest=${text#*$'\n'}
    elif [[ $TERM == (linux|dumb) || $_nosh_depth == 0 ]]; then
      _nosh_p_rest=$'\n\n%~\n> \n> \n%Bx @%b'
    else
      # The drawings byte by byte, with the cell each one takes: a shell that
      # counts bytes knows no others.
      local mark=$'%1{\xf3\xb1\x99\x9d%} ' folder=$'%1{\xef\x81\xbc%} ' arrow=$'%1{\xe2\x9d\xaf%}'
      _nosh_p_rest="%F{#f75e7d}$mark%f "$'\n'"%F{#f2b036}$mark%f "$'\n'"%F{#60a5fa}$folder%~%f"
      _nosh_p_rest+=$'\n'"%F{#60a5fa}$arrow%f "$'\n'"%F{#dbeafe}$arrow%f "$'\n%F{#f2b036}%B%1{\xc3\x97%} @%b%f'
    fi
  fi
  rest=( "${(@f)_nosh_p_rest}" )
  local -i bad=$(( _nosh_p_code != 0 ))
  local who= folder=${(%):-%~}
  # The drawing of the folder says the same as the daemon's: a house at home,
  # and a lock where one cannot write.
  local drawing=
  if [[ $PWD == "$HOME" ]]; then
    drawing=$'\xef\x80\x95'
  elif [[ ! -w $PWD ]]; then
    drawing=$'\xef\x80\xa3'
  fi
  [[ -n $drawing ]] && rest[3]=${rest[3]/$'\xef\x81\xbc'/$drawing}
  [[ -n $_nosh_p_remote ]] && who="%B${_nosh_p_remote//\%/%%}%b "
  _nosh_p_left="$rest[1+bad]$who$rest[3] $rest[4+bad]"
  # The mark takes three cells, the drawing of the folder two, the end three.
  _nosh_p_at=$(( 8 + $#_nosh_p_remote + ${(m)#folder} ))
  _nosh_p_right=()
  (( bad )) && _nosh_p_right=( $(( 2 + $#_nosh_p_code )) "${rest[6]/@/$_nosh_p_code}" )
  _nosh_p_past=$rest[4] _nosh_p_below= _nosh_p_known=0 _nosh_p_last=
}

# ------------------------------------------------------------ how it is laid out

# The cells of the screen that what is being written takes: those of its first
# line in REPLY, and the rows of all of it in _nosh_p_rows.
_nosh_p_measure() {
  local text=$PREDISPLAY$BUFFER$POSTDISPLAY
  if [[ $text != *[[:cntrl:]]* ]]; then
    # Nearly always.
    REPLY=${(m)#text}
    _nosh_p_rows=$(( (_nosh_p_at + REPLY) / COLUMNS + 1 ))
    return 0
  fi
  local line
  local -i first=1 wide
  _nosh_p_rows=0
  for line in "${(@f)text}"; do
    wide=${(m)#${(V)line}}
    (( first )) && { REPLY=$wide; (( wide += _nosh_p_at, first = 0 )) }
    (( _nosh_p_rows += wide / COLUMNS + 1 ))
  done
}

# How much of the right side fits: `_nosh_p_step` is the pair to show, one more
# than there are for none. What went comes back when there is room to spare,
# so that it does not blink. Fails when nothing changes.
_nosh_p_fit() {
  local REPLY
  local -i now=$_nosh_p_step rows=$_nosh_p_rows all=$(( $#_nosh_p_right / 2 )) step room
  _nosh_p_measure
  if (( all )); then
    room=$(( COLUMNS - _nosh_p_indent - _nosh_p_at - REPLY - 2 ))
    for (( step = 1; step <= all; step++ )); do
      (( _nosh_p_right[2 * step - 1] + (step < now ? 8 : 0) <= room )) && break
    done
    _nosh_p_step=$step
  else
    _nosh_p_step=1
  fi
  (( now != _nosh_p_step )) || { [[ -n $_nosh_p_below ]] && (( rows != _nosh_p_rows )) }
}

# Puts it in PROMPT and RPROMPT. What another put before it to mark where a
# prompt starts (kitty) stays.
_nosh_p_put() {
  local mark= air=
  [[ $PROMPT == (#b)('%{'$'\e'\]133\;A[^$'\a']#$'\a%}')* ]] && mark=$match[1]
  (( _nosh_p_air )) && air=$'\n'
  if [[ -n $_nosh_p_below ]]; then
    # Written first, as many rows down as the command takes, and back up.
    PROMPT="$mark$air%{${(pl:$_nosh_p_rows::\n:)}$_nosh_p_below"$'\r\e['"${_nosh_p_rows}A%}$_nosh_p_left"
  else
    PROMPT=$mark$air$_nosh_p_left
  fi
  RPROMPT=${_nosh_p_right[2 * _nosh_p_step]}
}
