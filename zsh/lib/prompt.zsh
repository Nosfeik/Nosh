# The prompt, drawn by the daemon and asked for from `precmd`.
#
# zsh waits for it 5 thousandths of a second at most; after that it draws what
# it knows by itself, and the good one replaces it when it comes. The answer
# has all that is needed until Enter: the right side in every width it can
# have, and what the prompt shrinks to.
#
# What it asks for and how it is laid out is in draw.zsh, which the start of
# the shell needs too (nosh.instant.zsh).

# Loaded again: what was there before goes back first.
(( ! ${_nosh_p_on:-0} )) || _nosh_p_switch 0

# With a prompt on the screen already, what it knows is still good.
if (( ${_nosh_i_fresh:-0} )); then
  # And so are its colors, until the terminal says others.
  _nosh_background=${_nosh_background:-$_nosh_i_background}
else
  source ${${(%):-%x}:A:h}/draw.zsh
fi
typeset -gi _nosh_i_fresh=0

typeset -gi _nosh_p_on=0        # nosh is the one that draws
typeset -gi _nosh_p_live=0      # there is a prompt on the screen, before Enter
typeset -gi _nosh_p_id=0        # the last request
typeset -gi _nosh_p_owed=0      # something better came at a bad moment
typeset -gi _nosh_p_again=0     # what was asked has changed since
typeset -gi _nosh_p_answered=0  # the last request that has been answered
typeset -gi _nosh_p_waiting=0   # for the first answer to the last request
typeset -ga _nosh_p_behind=()   # a better one that came right behind it
typeset -gi _nosh_p_ran=0
typeset -gF _nosh_p_since=0
typeset -gA _nosh_p_theirs=()   # how things were before nosh
typeset -gi _nosh_p_vi=0 _nosh_p_searching=0
# Ctrl+C: 1 when it is ours, 0 when it can be, -1 when there is a trap of
# yours for it, -2 when that is not known yet.
typeset -gi _nosh_p_int=-2
typeset -gi _nosh_p_plain=0     # a terminal that knows of nothing
[[ $TERM != (linux|dumb) ]] || _nosh_p_plain=1
typeset -gi _nosh_p_word=0      # the next shell has been left what it needs
# With a prompt on the screen from the start, zsh would write its mark for a line
# that was left without an end after it, and go to the next one. Without the
# option it does not; powerlevel10k turns it on again when it is told that
# .zshrc has ended, and has nothing else to end while this prompt is there.
typeset -g _nosh_p_eol=
if (( ${_nosh_i_on:-0} == 1 )) && [[ -o prompt_sp ]]; then
  _nosh_p_eol=+${PROMPT_EOL_MARK-unset}
  PROMPT_EOL_MARK=
  _nosh_restore+=( no_prompt_sp )
  if (( ${+functions[p10k-instant-prompt-finalize]} && ! ${__p9k_instant_prompt_active:-0} )); then
    functions -c p10k-instant-prompt-finalize _nosh_p_their_end
    functions[p10k-instant-prompt-finalize]=:
  fi
fi

# ------------------------------------------------------------ drawing

# Draws again what is on the screen.
_nosh_p_repaint() {
  _nosh_p_owed=0
  _nosh_p_fit
  _nosh_p_put
  # All at once, in the terminals that can: zsh writes the prompt first and the
  # line after it.
  (( _nosh_p_plain )) || print -rn -- $'\e[?2026h'
  zle reset-prompt
  zle -R
  (( _nosh_p_plain )) || print -rn -- $'\e[?2026l'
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
  if (( _nosh_p_waiting )); then
    _nosh_p_behind=( "$@" )
    return 0
  fi
  local left=$_nosh_p_left
  local -i at=$_nosh_p_at more=$(( id == _nosh_p_answered ))
  _nosh_p_again=0 _nosh_p_answered=$id
  _nosh_p_take "$@" || return 0
  (( _nosh_p_again )) && _nosh_prompt_refresh
  zle && (( _nosh_p_live )) || return 0
  # It is known better by now, but it would push what is already written.
  if (( more && at != _nosh_p_at )) && [[ -n $PREDISPLAY$BUFFER ]]; then
    _nosh_p_next=( "$_nosh_p_left" $_nosh_p_at )
    _nosh_p_left=$left _nosh_p_at=$at
  fi
  if _nosh_p_busy; then _nosh_p_owed=1; else _nosh_p_repaint; fi
}

# Asks and waits for the answer, $1 seconds at most, and keeps it. The daemon can
# know better at once, and then both are read together: the second one comes to
# `_nosh_on_prompt` before the first is here, and it is the good one. The daemon
# will not say it twice.
_nosh_p_call() {
  local limit=$1
  shift
  # The number that the request is about to have.
  _nosh_p_id=$(( _nosh_id + 1 )) _nosh_p_behind=() _nosh_p_waiting=1
  local -i code=0
  _nosh_call $limit "$@" || code=1
  _nosh_p_waiting=0
  (( code )) || _nosh_p_take "${reply[@]}"
  if (( $#_nosh_p_behind )); then
    _nosh_p_take "${_nosh_p_behind[@]}"
    _nosh_p_behind=() code=0
  fi
  (( code )) || _nosh_p_answered=$_nosh_p_id
  return code
}

# Asks for the same prompt again: something it says has changed. For the
# settings, the width, and whoever changes `$TARGET` with the line open.
_nosh_prompt_refresh() {
  emulate -L zsh
  # Between the question and the answer: it is asked again.
  _nosh_p_again=1 _nosh_p_word=0
  (( _nosh_p_on && _nosh_p_live && _nosh_ready )) || return 0
  local REPLY
  local -a reply
  _nosh_p_ask again
  # The same question has the same answer, except for the settings.
  _nosh_send "${reply[@]}" && _nosh_p_id=$REPLY
  return 0
}

# The command that some piece waits for, if the line runs one: at the start of
# it or of any of its parts, also after `sudo` and the like.
_nosh_p_look() {
  local typed=
  local before='sudo|doas|env|command|exec|noglob|nocorrect|time|nice|nohup|watch|proxychains(4|)'
  [[ $BUFFER == (#b)(|*[$'\n'\;\|\&\(\{])[[:blank:]]#((${~before}|-[^[:blank:]]#|[[:IDENT:]]##=[^[:blank:]]#)[[:blank:]]##)#(${~_nosh_p_waits})(|[[:space:]\;\|\&\)]*) ]] &&
    typed=$match[5]
  [[ $typed == "$_nosh_p_typed" ]] && return 0
  _nosh_p_typed=$typed
  _nosh_prompt_refresh
}

# For the first moment of the next shell (nosh.instant.zsh), what it cannot know
# before its .zshrc is read: the background of the terminal, the settings that
# are variables, the PATH, and what the pieces ask for. Without nosh's prompt
# there is no file.
_nosh_p_leave_word() {
  emulate -L zsh
  local file=${XDG_CACHE_HOME:-$HOME/.cache}/nosh/start new= old= each
  _nosh_p_word=1
  (( _nosh_p_known )) || return 0
  for each in "$_nosh_background" "$_nosh_told[variables]" "$PATH" "$_nosh_p_wants"; do
    new+=${(qqqq)each}$'\n'
  done
  {
    [[ -r $file ]] && old=$(<$file)$'\n'
    [[ $old == "$new" ]] || print -rn -- $new >| $file
  } 2>/dev/null
  return 0
}

# Nobody wants nosh's prompt: the next shell does not start with it either.
_nosh_p_no_word() {
  emulate -L zsh
  local file=${XDG_CACHE_HOME:-$HOME/.cache}/nosh/start
  [[ -e $file ]] && zmodload -F zsh/files b:zf_rm 2>/dev/null && zf_rm -f $file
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
  local _nosh_code="$? ${pipestatus[*]}"
  if (( ${__p9k_instant_prompt_active:-0} && _nosh_p_on )); then
    # It takes its prompt away and gives the terminal back when its own first
    # prompt has been drawn, and that will not be: until then what is written
    # goes to a file of its own.
    if (( ${+__p9k_fd_1} && ${+functions[_p9k_clear_instant_prompt]} )); then
      _p9k_clear_instant_prompt
      typeset -gi _nosh_i_typed=1
    fi
    prompt_powerlevel9k_teardown 2>/dev/null
    __p9k_instant_prompt_active=0
  fi
  _nosh_p_prepare "$_nosh_code"
  # The one of the start of the shell goes when this one is ready.
  (( ! ${_nosh_i_on:-0} )) || _nosh_i_end
  if [[ -n $_nosh_p_eol ]]; then
    setopt prompt_sp
    if [[ $_nosh_p_eol == +unset ]]; then unset PROMPT_EOL_MARK; else PROMPT_EOL_MARK=${_nosh_p_eol#+}; fi
    _nosh_p_eol=
    if (( ${+functions[_nosh_p_their_end]} )); then
      functions -c _nosh_p_their_end p10k-instant-prompt-finalize
      unfunction _nosh_p_their_end
    fi
  fi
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
  local -i code=${1%% *} want=0
  emulate -L zsh -o extended_glob
  _nosh_wants prompt && want=1
  (( want == _nosh_p_on )) || _nosh_p_switch $want
  (( _nosh_p_on )) || return 0

  _nosh_p_code=0 _nosh_p_took=0 _nosh_p_did=$_nosh_p_ran _nosh_p_typed=
  _nosh_p_next=() _nosh_p_pipe= _nosh_p_mode=
  if (( _nosh_p_ran )); then
    _nosh_p_code=$code _nosh_p_pipe=${1#* }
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
      # If it is not in time, it comes later with the number it has.
      _nosh_p_call $(( limit - EPOCHREALTIME )) "${ask[@]}" || break
      answered=1
      (( _nosh_p_again )) || break
    done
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
  (( ! ${_nosh_i_typed:-0} )) || _nosh_p_early
  return 0
}

# What was typed while the shell started is on the screen, where the terminal
# wrote it. It is taken all at once, so that nobody sees it written again; from
# the first key that is not a letter on (Enter, an arrow), each one does its own.
_nosh_p_early() {
  local key typed= text
  _nosh_i_typed=0
  # Not `read -t 0`, which waits a hundredth of a second for the last one.
  while (( PENDING )) && read -k key; do typed+=$key; done
  if [[ -n $typed ]]; then
    text=${typed%%[[:cntrl:]]*}
    LBUFFER+=$text
    [[ $text == "$typed" ]] || zle -U -- "${typed[$#text+1,-1]}"
    zle -R
  fi
  # The terminal can show what there is by now (see `_nosh_i_show`).
  print -rn -- $'\e[?2026l'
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
  if (( $#_nosh_p_next )) && [[ -z $PREDISPLAY$BUFFER ]]; then
    _nosh_p_left=$_nosh_p_next[1] _nosh_p_at=$_nosh_p_next[2] _nosh_p_next=()
    back=1
  fi
  [[ -n $_nosh_p_waits ]] && _nosh_p_look
  (( ${_nosh_p_wants[(I)_nosh_p_mode]} )) && _nosh_p_find_mode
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
  (( _nosh_p_word )) || _nosh_p_leave_word
  if [[ -n $_nosh_p_past ]]; then
    PROMPT=$mark$wipe$_nosh_p_past
    RPROMPT=
  elif [[ -n $wipe ]]; then
    # It stays as it is, but for the line under it.
    local air=
    (( _nosh_p_air )) && air=$'\n'
    PROMPT=$mark$air$wipe$_nosh_p_left
  else
    return 0
  fi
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
    # If it was not in time, it comes later with this number.
    _nosh_p_call 0.02 "${reply[@]}"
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

# The same for the piece that says it. Writing is nothing to say.
_nosh_p_find_mode() {
  local mode=
  if [[ $KEYMAP == vicmd ]]; then
    (( REGION_ACTIVE )) && mode=visual || mode=vicmd
  elif [[ $ZLE_STATE == *overwrite* ]]; then
    mode=overwrite
  fi
  [[ $mode == "$_nosh_p_mode" ]] && return 0
  _nosh_p_mode=$mode
  _nosh_prompt_refresh
}

_nosh_p_search() { _nosh_p_searching=1 }
_nosh_p_search_end() { _nosh_p_searching=0 }

# A subshell that ends with `exit` comes here too, and what it writes may be
# what somebody is taking.
_nosh_p_leave() {
  (( _nosh_p_on && ! ZSH_SUBSHELL )) && [[ -n $_nosh_p_cursor ]] && print -rn -- $'\e]112\a'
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
    _nosh_p_no_word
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
if _nosh_wants prompt; then _nosh_p_switch 1; else _nosh_p_no_word; fi
return 0
