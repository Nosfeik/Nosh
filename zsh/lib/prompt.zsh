# The prompt, drawn by the daemon and asked for from `precmd`.
#
# zsh waits for it 5 thousandths of a second at most; after that it draws what
# it knows by itself, and the good one replaces it when it comes. The answer
# has all that is needed until Enter: the right side in every width it can
# have, and what the prompt shrinks to.
#
# Everything the daemon sends to be shown is safe with `prompt_subst` on or
# off: `$`, a backslash and `%` are written so that they are only themselves.

# Loaded again: what was there before goes back first.
(( ! ${_nosh_p_on:-0} )) || _nosh_p_switch 0

typeset -gi _nosh_p_on=0        # nosh is the one that draws
typeset -gi _nosh_p_live=0      # there is a prompt on the screen, before Enter
typeset -gi _nosh_p_id=0        # the last request
typeset -gi _nosh_p_known=0     # what is below came from the daemon
typeset -gi _nosh_p_owed=0      # something better came at a bad moment
typeset -gi _nosh_p_again=0     # what was asked has changed since
typeset -gi _nosh_p_ran=0 _nosh_p_code=0 _nosh_p_took=0
typeset -gF _nosh_p_since=0
typeset -g _nosh_p_left= _nosh_p_past= _nosh_p_below= _nosh_p_air=1 _nosh_p_cursor=
typeset -g _nosh_p_rest= _nosh_p_last= _nosh_p_drawn=
typeset -gi _nosh_p_at=0 _nosh_p_step=1 _nosh_p_rows=1 _nosh_p_indent=1
typeset -ga _nosh_p_right=()    # width, text, width, text...
typeset -g _nosh_p_remote=
typeset -gA _nosh_p_theirs=()   # how things were before nosh
typeset -gi _nosh_p_vi=0 _nosh_p_searching=0
# Ctrl+C: 1 when it is ours, 0 when it can be, -1 when there is a trap of
# yours for it, -2 when that is not known yet.
typeset -gi _nosh_p_int=-2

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

# Asks for the prompt: `new` after a command, `again` for the same one.
_nosh_p_ask() {
  local reason=$1 pictures=1 target=$TARGET
  [[ $TERM == (linux|dumb) ]] && pictures=0
  # `$TARGET` has no port, so that the tools take it; the engagement knows it.
  # What was given to this shell by hand goes first.
  [[ -n $target && $_nosh_engage[shown] == $target:* ]] && target=$_nosh_engage[shown]
  reply=(
    prompt $reason "$PWD" $COLUMNS $_nosh_p_indent $pictures $_nosh_p_code $_nosh_p_took
    $#jobstates $(( EUID == 0 )) "$_nosh_p_remote" "$target" "$NOSH_ENG" "$NOSH_ENG_DIR"
  )
}

# Keeps an answer. Fails when it is the one that is already there.
_nosh_p_take() {
  emulate -L zsh
  local all="${(pj:\0:)@}"
  _nosh_p_known=1
  [[ $all == "$_nosh_p_last" ]] && return 1
  _nosh_p_last=$all
  _nosh_p_left=$1 _nosh_p_at=$2 _nosh_p_past=$3 _nosh_p_below=$4 _nosh_p_air=$5 _nosh_p_cursor=$6
  _nosh_p_right=( "${@[8,-1]}" )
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

# ------------------------------------------------------------ drawing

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

# Draws again what is on the screen.
_nosh_p_repaint() {
  _nosh_p_owed=0
  _nosh_p_fit
  _nosh_p_put
  zle reset-prompt
  zle -R
}

# A list of completions or a search is on the screen: what comes now would
# erase it.
_nosh_p_busy() {
  (( _nosh_p_searching )) && return 0
  # compsys writes this one anew each time it completes, and the next key that
  # does something else leaves its mark in it.
  (( $#_lastcomp && ! $+_lastcomp[nosh] ))
}

# The prompt, sent again because something is known better.
_nosh_on_prompt() {
  emulate -L zsh -o extended_glob
  local id=$1
  shift
  (( id == _nosh_p_id && _nosh_p_on )) || return 0
  _nosh_failures=0
  _nosh_p_take "$@" || return 0
  zle && (( _nosh_p_live )) || return 0
  if _nosh_p_busy; then _nosh_p_owed=1; else _nosh_p_repaint; fi
}

# Asks for the same prompt again: something it says has changed. For the
# settings, the width, and whoever changes `$TARGET` with the line open.
_nosh_prompt_refresh() {
  emulate -L zsh
  # Between the question and the answer: it is asked again.
  _nosh_p_again=1
  (( _nosh_p_on && _nosh_p_live && _nosh_ready )) || return 0
  local REPLY
  local -a reply
  _nosh_p_ask again
  # The same question has the same answer, except for the settings.
  _nosh_send "${reply[@]}" && _nosh_p_id=$REPLY
  return 0
}

# ------------------------------------------------------------ hooks

_nosh_p_preexec() {
  emulate -L zsh
  _nosh_p_ran=1
  _nosh_p_since=$EPOCHREALTIME
  # A trap of yours: Ctrl+C is yours from now on.
  local own='(|*[[:blank:];&|{(])trap[[:blank:]]*INT*'
  [[ $1 == ${~own} ]] && _nosh_p_int=-1
  return 0
}

# `emulate -L` in the function below would take back the traps and the options
# when it ends, so what touches them is out here, in words that every option
# reads the same.
_nosh_p_precmd() {
  local -i _nosh_code=$?
  if (( ${__p9k_instant_prompt_active:-0} && _nosh_p_on )); then
    local _nosh_each
    for _nosh_each in "${(@M)precmd_functions[@]:#_p9k_*}"; do $_nosh_each; done
    prompt_powerlevel9k_teardown 2>/dev/null
  fi
  _nosh_p_prepare $_nosh_code
  if (( ! _nosh_p_on )); then
    (( ! ${+_nosh_p_theirs[p10k]} )) || _nosh_p_give_back
    return 0
  fi
  if [[ "${functions[TRAPWINCH]-}" != *_nosh_p_resize* ]]; then
    (( ${+functions[TRAPWINCH]} )) && functions -c TRAPWINCH _nosh_p_their_winch
    functions[TRAPWINCH]='(( ! ${+functions[_nosh_p_their_winch]} )) || _nosh_p_their_winch "$@"; _nosh_p_resize'
  fi
  # Ctrl+C shrinks the prompt too, unless there is a trap of yours for it.
  # Only while the line is written: Enter takes it away.
  (( _nosh_p_int == -2 )) && _nosh_p_find_traps
  if (( ! _nosh_p_int && ! ${+functions[TRAPINT]} )); then
    functions[TRAPINT]='_nosh_p_interrupt; return $(( 128 + $1 ))'
    _nosh_p_int=1
  fi
  return 0
}

# powerlevel10k again, with its prompt in this very line.
_nosh_p_give_back() {
  _nosh_p_theirs=()
  local _nosh_before=" ${precmd_functions[*]} " _nosh_each
  prompt_powerlevel9k_setup
  # This round of hooks started without the ones it has just added.
  for _nosh_each in "${precmd_functions[@]}"; do
    [[ $_nosh_before == *" $_nosh_each "* ]] || $_nosh_each
  done
}

# Whether there is a trap of yours for Ctrl+C. What `trap` writes goes through
# a file, in the daemon's folder: a subshell has none to tell.
_nosh_p_find_traps() {
  emulate -L zsh
  local traps file=$_nosh_dir/traps.$$
  {
    zmodload -F zsh/files b:zf_mkdir b:zf_rm || return 0
    [[ -d $_nosh_dir ]] || zf_mkdir -m 700 $_nosh_dir
    [[ -O $_nosh_dir ]] && trap >| $file && traps=$(<$file) || return 0
    zf_rm -f $file
  } 2>/dev/null
  [[ $traps == *' INT'* ]] && _nosh_p_int=-1 || _nosh_p_int=0
}

_nosh_p_prepare() {
  local -i code=$1 want=0
  emulate -L zsh -o extended_glob
  _nosh_wants prompt && want=1
  (( want == _nosh_p_on )) || _nosh_p_switch $want
  (( _nosh_p_on )) || return 0

  _nosh_p_code=0 _nosh_p_took=0
  if (( _nosh_p_ran )); then
    _nosh_p_code=$code
    (( _nosh_p_since )) && _nosh_p_took=$(( (EPOCHREALTIME - _nosh_p_since) * 1000 ))
  fi
  _nosh_p_ran=0 _nosh_p_since=0 _nosh_p_owed=0

  # The first time: after everybody else, and above all after the hook that
  # tells the daemon what changed in this shell.
  if [[ $precmd_functions[-1] != (_nosh_p_precmd|_ksi_precmd) ]]; then
    precmd_functions=( ${precmd_functions:#_nosh_p_precmd} _nosh_p_precmd )
  fi

  local -F limit=$(( EPOCHREALTIME + 0.005 ))
  local -a reply ask
  local answered=
  (( _nosh_fd )) || _nosh_open
  (( _nosh_fd && ! _nosh_ready )) && _nosh_p_greet $limit
  if (( _nosh_ready )); then
    local reason
    # Twice when what the engagement had to say came in between.
    for reason in new again; do
      _nosh_p_again=0
      _nosh_p_ask $reason
      ask=( "${reply[@]}" )
      _nosh_call $(( limit - EPOCHREALTIME )) "${ask[@]}" || break
      _nosh_p_take "${reply[@]}"
      answered=1
      (( _nosh_p_again )) || break
    done
    # If it was not in time, it comes later with this number.
    _nosh_p_id=$_nosh_id
  fi
  if [[ -z $answered ]]; then
    # The last one still says the truth if nothing of this has changed.
    [[ -n $_nosh_p_last && $_nosh_p_drawn == "$PWD $COLUMNS 0" ]] && (( ! _nosh_p_code )) ||
      _nosh_p_alone
  fi
  _nosh_p_drawn="$PWD $COLUMNS $_nosh_p_code"
  local BUFFER= PREDISPLAY= POSTDISPLAY=
  _nosh_p_live=1 _nosh_p_step=1
  _nosh_p_fit
  _nosh_p_put
  # What changed while an answer was waited for that was not in time (the target
  # of a terminal that has just opened) is not in it: it is asked for again.
  (( _nosh_p_again )) && _nosh_prompt_refresh
  return 0
}

# The daemon has been called and has not said hello yet.
_nosh_p_greet() {
  emulate -L zsh -o no_multibyte
  local -F left
  local chunk
  while (( _nosh_fd && ! _nosh_ready )); do
    left=$(( $1 - EPOCHREALTIME ))
    (( left > 0 )) || return 0
    sysread -i $_nosh_fd -s 65536 -t $left chunk 2>/dev/null
    case $? in
      0) _nosh_in+=$chunk; _nosh_frames ;;
      4) ;;
      *) _nosh_close; return 0 ;;
    esac
  done
}

_nosh_p_init() {
  emulate -L zsh
  (( _nosh_p_on )) && [[ $CONTEXT == start ]] || return 0
  _nosh_p_live=1 _nosh_p_searching=0
  [[ -n $_nosh_p_cursor ]] && print -rn -- $'\e]12;'$_nosh_p_cursor$'\a'
  (( _nosh_p_vi )) && print -rn -- $'\e[6 q'
  return 0
}

_nosh_p_redraw() {
  emulate -L zsh -o extended_glob
  (( _nosh_p_on && _nosh_p_live )) && [[ $CONTEXT == start ]] || return 0
  local -i back=0
  # Up to zsh 5.9.2, what the daemon says counts as a widget: no key was
  # pressed, and a list that was open still is.
  if [[ $LASTWIDGET != (*(complete|menu|list)*|_nosh_read) ]] && (( $#_lastcomp && ! $+_lastcomp[nosh] )); then
    _lastcomp[nosh]=1
    # The list was over the line below the command.
    [[ -n $_nosh_p_below ]] && back=1
  fi
  (( _nosh_p_owed )) && ! _nosh_p_busy && _nosh_p_owed=0 back=1
  if _nosh_p_fit || (( back )); then
    _nosh_p_put
    zle reset-prompt
  fi
  return 0
}

# Enter: the prompt shrinks, and with it goes the empty line before it.
_nosh_p_finish() {
  (( _nosh_p_int == 1 )) && _nosh_p_no_int
  emulate -L zsh -o extended_glob
  (( _nosh_p_on )) || return 0
  if [[ $CONTEXT == (start|cont) ]]; then
    (( _nosh_p_live )) && _nosh_p_shrink
    # A line that is wrong for zsh ends badly without having run.
    [[ $PREBUFFER$BUFFER == *[^[:space:]]* ]] && _nosh_p_ran=1
    [[ -n $_nosh_p_cursor ]] && print -rn -- $'\e]112\a'
    (( _nosh_p_vi )) && print -rn -- $'\e[0 q'
  fi
  return 0
}

_nosh_p_shrink() {
  local mark= wipe=
  [[ $PROMPT == (#b)('%{'$'\e'\]133\;A[^$'\a']#$'\a%}')* ]] && mark=$match[1]
  [[ -n $_nosh_p_below ]] && wipe=$'%{\e[J%}'
  _nosh_p_live=0
  PROMPT=$mark$wipe$_nosh_p_past
  RPROMPT=
  zle reset-prompt
}

_nosh_p_interrupt() {
  emulate -L zsh -o extended_glob
  zle && (( _nosh_p_on && _nosh_p_live )) || return 0
  _nosh_p_shrink
  zle -R
}

_nosh_p_no_int() {
  _nosh_p_int=0
  [[ "${functions[TRAPINT]-}" == *_nosh_p_interrupt* ]] && unfunction TRAPINT
  return 0
}

# Ctrl+G.
_nosh_p_break() {
  _nosh_p_interrupt
  zle .send-break
}

# The window changed: the lines that go from side to side have another width.
_nosh_p_resize() {
  emulate -L zsh -o extended_glob
  zle && (( _nosh_p_on && _nosh_p_live )) || return 0
  if (( _nosh_p_known )); then
    local -a reply
    _nosh_p_ask again
    _nosh_call 0.02 "${reply[@]}" && _nosh_p_take "${reply[@]}"
    _nosh_p_id=$_nosh_id
  fi
  _nosh_p_repaint
}

# In vi mode, the cursor says it: a bar to write, a block to move.
_nosh_p_keymap() {
  emulate -L zsh
  (( _nosh_p_on && ! $+_ksi_state )) || return 0
  case $KEYMAP in
    vicmd|visual) _nosh_p_vi=1; print -rn -- $'\e[2 q' ;;
    *) (( _nosh_p_vi )) && print -rn -- $'\e[6 q' ;;
  esac
  return 0
}

_nosh_p_search() { _nosh_p_searching=1 }
_nosh_p_search_end() { _nosh_p_searching=0 }

_nosh_p_leave() {
  (( _nosh_p_on )) && [[ -n $_nosh_p_cursor ]] && print -rn -- $'\e]112\a'
  return 0
}

# ------------------------------------------------------------ on and off

# Takes the place of the prompt that was there, and gives it back.
_nosh_p_switch() {
  emulate -L zsh
  _nosh_p_on=$1
  if (( $1 )); then
    # powerlevel10k has a way out of its own: its hooks and widgets rest. With
    # its instant prompt on the screen it has to take that away first, and it
    # does in its first hook.
    if (( $+functions[prompt_powerlevel9k_teardown] )); then
      _nosh_p_theirs[p10k]=1
      (( ${__p9k_instant_prompt_active:-0} )) || prompt_powerlevel9k_teardown 2>/dev/null
    fi
    _nosh_p_theirs[PROMPT]=$PROMPT
    # Two names for one thing, but each only tells what was given to it.
    _nosh_p_theirs[RPROMPT]=${RPROMPT:-$RPS1}
    _nosh_p_theirs[PROMPT2]=$PROMPT2
    _nosh_p_theirs[indent]=${ZLE_RPROMPT_INDENT-unset}
    # Kali's own .zshrc writes an empty line before each prompt.
    if [[ $NEWLINE_BEFORE_PROMPT == yes ]]; then
      _nosh_p_theirs[kali]=1
      NEWLINE_BEFORE_PROMPT=no
    fi
    # zsh-autosuggestions wraps every widget again before each prompt, and that
    # is two thirds of what Enter takes. With this it does it once.
    if (( $+functions[_zsh_autosuggest_start] && ! $+ZSH_AUTOSUGGEST_MANUAL_REBIND )); then
      _nosh_p_theirs[rebind]=1
      typeset -g ZSH_AUTOSUGGEST_MANUAL_REBIND=1
    fi
    _nosh_p_find_indent
    typeset -g ZLE_RPROMPT_INDENT=$_nosh_p_indent
    PROMPT2='   '
  else
    _nosh_p_live=0
    PROMPT=$_nosh_p_theirs[PROMPT]
    RPROMPT=$_nosh_p_theirs[RPROMPT]
    PROMPT2=$_nosh_p_theirs[PROMPT2]
    if [[ $_nosh_p_theirs[indent] == unset ]]; then
      unset ZLE_RPROMPT_INDENT
    else
      ZLE_RPROMPT_INDENT=$_nosh_p_theirs[indent]
    fi
    (( $+_nosh_p_theirs[kali] )) && NEWLINE_BEFORE_PROMPT=yes
    if (( $+_nosh_p_theirs[rebind] )); then
      unset ZSH_AUTOSUGGEST_MANUAL_REBIND
      add-zsh-hook precmd _zsh_autosuggest_start
    fi
  fi
  return 0
}

() {
  emulate -L zsh
  _nosh_p_find_remote

  zle -N _nosh_p_break
  [[ $widgets[send-break] == builtin ]] && zle -N send-break _nosh_p_break
}

_nosh_settings_functions+=( _nosh_prompt_refresh )
_nosh_ready_functions+=( _nosh_prompt_refresh )
add-zsh-hook preexec _nosh_p_preexec
add-zsh-hook precmd _nosh_p_precmd
add-zsh-hook zshexit _nosh_p_leave
add-zle-hook-widget line-init _nosh_p_init
add-zle-hook-widget line-pre-redraw _nosh_p_redraw
add-zle-hook-widget line-finish _nosh_p_finish
add-zle-hook-widget keymap-select _nosh_p_keymap
add-zle-hook-widget isearch-update _nosh_p_search
add-zle-hook-widget isearch-exit _nosh_p_search_end
_nosh_wants prompt && _nosh_p_switch 1
