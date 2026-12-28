# The colors of the line. One request at a time: while one is on its way, the
# line can change as much as it wants, and only the last one is asked for when
# the answer comes. zsh moves the regions that are there along with the text,
# so what was painted stays right in the meantime.

typeset -gi _nosh_hl_on=0 _nosh_hl_busy=0 _nosh_hl_last=0 _nosh_hl_cursor=-1
typeset -gF _nosh_hl_since=0
typeset -g _nosh_hl_text= _nosh_hl_painted=
# An incremental search is on: see `_nosh_hl_search`.
typeset -gi _nosh_hl_searching=0
# It has to be turned on or off as soon as the line can be painted.
typeset -gi _nosh_hl_late=0

_nosh_hl_ask() {
  _nosh_hl_text=$BUFFER
  _nosh_hl_cursor=${1:-$CURSOR}
  local REPLY
  _nosh_send highlight $_nosh_hl_cursor "$BUFFER" "$PREBUFFER" || return 1
  _nosh_hl_busy=$REPLY
  _nosh_hl_last=$REPLY
  _nosh_hl_since=$EPOCHREALTIME
}

# Before each redraw.
_nosh_hl_redraw() {
  emulate -L zsh
  # Nobody there (it leaves when it is not used): this key calls for another,
  # and the line is asked for when it comes.
  (( _nosh_fd )) || _nosh_open
  (( ! _nosh_hl_late )) || _nosh_hl_switch
  (( _nosh_hl_on && ! _nosh_hl_searching )) || return 0
  # Not the lines of `vared` or `select`.
  [[ $CONTEXT == (start|cont) ]] || return 0
  _nosh_hl_over
  if [[ $BUFFER == "$_nosh_hl_text" ]] && (( CURSOR == _nosh_hl_cursor )); then
    (( _nosh_hl_busy )) || _nosh_hl_again_ours
    return 0
  fi
  if [[ -z $BUFFER ]]; then
    region_highlight=( ${region_highlight:#*memo=nosh*} )
    _nosh_hl_text= _nosh_hl_painted= _nosh_hl_cursor=$CURSOR _nosh_hl_last=0
    return 0
  fi
  # Another line altogether (the history): its colors are not these.
  if [[ $BUFFER != "$_nosh_hl_text"* && $_nosh_hl_text != "$BUFFER"* ]] &&
     (( $#BUFFER - $#_nosh_hl_text > 1 || $#_nosh_hl_text - $#BUFFER > 1 )); then
    region_highlight=( ${region_highlight:#*memo=nosh*} )
  fi
  (( _nosh_ready )) || return 0
  if (( _nosh_hl_busy )); then
    # An answer that takes seconds is not coming.
    (( EPOCHREALTIME - _nosh_hl_since > 2 )) && _nosh_close failed
    return 0
  fi
  # More keys are waiting to be read: the line is about to change.
  (( PENDING || KEYS_QUEUED_COUNT )) || _nosh_hl_ask
  return 0
}

# A completion takes the word out of the line and puts it back, and zsh leaves
# the regions that were there out of place and with other colors (seen in 5.9.3,
# without nosh too). The line is the same, so they are the ones of before.
_nosh_hl_again_ours() {
  local -a now=( $region_highlight ) ours
  ours=( ${(M)now:#*memo=nosh} )
  [[ ${(F)ours} == "$_nosh_hl_painted" ]] && return 0
  region_highlight=( ${now:#*memo=nosh*} ${(f)_nosh_hl_painted} )
  _nosh_hl_over
}

# The regions, ready to use, and the variables the daemon wants to know of.
_nosh_on_highlight() {
  emulate -L zsh
  (( $1 == _nosh_hl_busy )) && _nosh_hl_busy=0
  _nosh_failures=0
  (( $1 == _nosh_hl_last && _nosh_hl_on && ! _nosh_hl_searching )) || return 0
  if [[ $BUFFER != "$_nosh_hl_text" ]]; then
    [[ -n $BUFFER ]] && _nosh_hl_ask
    return 0
  fi
  # The window changed its size, and who waited for the prompt has read this
  # too. In a trap the line can be read and not painted: it is asked for again,
  # and the answer comes when the trap is over.
  if [[ ${(t)region_highlight} == *readonly* ]]; then
    _nosh_hl_ask
    return 0
  fi
  # Very often the key changed no color (a plain word grows), and zsh has
  # already drawn it: painting it all again is what costs most.
  _nosh_hl_painted=$2
  local -a now=( $region_highlight ) ours
  ours=( ${(M)now:#*memo=nosh} )
  if [[ ${(F)ours} != "$2" ]]; then
    region_highlight=( ${now:#*memo=nosh*} ${(f)2} )
    _nosh_hl_over
    zle -R
  fi
  if [[ -n $3 ]] && _nosh_vars ${=3}; then
    _nosh_asked=( ${(u)=:-$_nosh_asked $3} )
    _nosh_hl_ask
  elif (( CURSOR != _nosh_hl_cursor )); then
    _nosh_hl_ask
  fi
}

# zsh paints the selection, what was just pasted and the match of a search
# below `region_highlight`: they are put again on top.
_nosh_hl_over() {
  local -a over
  (( REGION_ACTIVE )) && over+=( "region:standout $(( MARK < CURSOR ? MARK : CURSOR )) $(( MARK < CURSOR ? CURSOR : MARK ))" )
  (( YANK_ACTIVE )) && over+=( "paste:standout $YANK_START $YANK_END" )
  (( ISEARCHMATCH_ACTIVE )) && over+=( "isearch:underline $ISEARCHMATCH_START $ISEARCHMATCH_END" )
  (( SUFFIX_ACTIVE )) && over+=( "suffix:bold $SUFFIX_START $SUFFIX_END" )
  if (( ! $#over )); then
    (( _nosh_hl_covered )) && region_highlight=( ${region_highlight:#*memo=nosh-over} )
    typeset -gi _nosh_hl_covered=0
    return 0
  fi
  region_highlight=( ${region_highlight:#*memo=nosh-over} )
  local each kind style
  for each in $over; do
    kind=${each%%:*}
    style=${${(M)zle_highlight:#$kind:*}[-1]#*:}
    : ${style:=${${each#*:}%% *}}
    [[ $style == none ]] || region_highlight+=( "${each#* } $style memo=nosh-over" )
  done
  _nosh_hl_covered=1
}

# While zsh searches the history, `zle -R` would erase the line that says what
# is looked for, and zsh gives no way to write it again. So here the colors are
# waited for, four thousandths of a second at most, and zsh draws them with the
# line it has found: without them if they do not come.
_nosh_hl_search() {
  emulate -L zsh
  _nosh_hl_searching=1
  (( _nosh_hl_on )) && [[ $CONTEXT == (start|cont) ]] || return 0
  if [[ $BUFFER != "$_nosh_hl_text" ]]; then
    local -a reply
    region_highlight=( ${region_highlight:#*memo=nosh*} )
    [[ -n $BUFFER ]] && _nosh_call 0.004 highlight 1000000 "$BUFFER" "$PREBUFFER" &&
      region_highlight+=( ${(f)reply[1]} )
    _nosh_hl_text=$BUFFER
  fi
  _nosh_hl_over
  return 0
}

_nosh_hl_search_end() {
  emulate -L zsh
  _nosh_hl_searching=0
  _nosh_hl_text= _nosh_hl_cursor=-1
}

# Enter: this is how the line stays on the screen, so its last colors are
# waited for, a hundredth of a second at most. The cursor goes far away: what
# was half written is now as wrong as it looks.
_nosh_hl_finish() {
  emulate -L zsh
  (( _nosh_hl_on )) && [[ -n $BUFFER && $CONTEXT == (start|cont) ]] || return 0
  local -a reply
  if _nosh_call 0.01 highlight 1000000 "$BUFFER" "$PREBUFFER"; then
    region_highlight=( ${region_highlight:#*memo=nosh*} ${(f)reply[1]} )
  fi
  return 0
}

_nosh_hl_init() {
  _nosh_hl_text= _nosh_hl_painted= _nosh_hl_cursor=-1 _nosh_hl_last=0
}

# Whether nosh is the one that paints. Once it is, it goes on being while the
# daemon rests; three failures in a row end it.
_nosh_hl_wanted() {
  _nosh_wants highlight && (( _nosh_ready || (_nosh_hl_on && _nosh_failures < 3) ))
}

# The connection is gone. If it left by itself, the next key calls for another
# daemon; if it owed us something, the line is waiting for it now.
_nosh_hl_lost() {
  emulate -L zsh
  local reason=$1
  if (( _nosh_hl_busy )); then
    _nosh_hl_busy=0
    (( ++_nosh_failures ))
    reason=failed
  fi
  _nosh_hl_wanted || { _nosh_hl_switch; return }
  _nosh_hl_text= _nosh_hl_last=0
  [[ $reason == failed ]] && _nosh_open
  return 0
}

# On and off. When it is on, zsh-syntax-highlighting rests; it comes back if
# the daemon goes for good.
_nosh_hl_switch() {
  emulate -L zsh
  # In a trap the line can be read and not painted: with the next key, then.
  _nosh_hl_late=0
  if [[ ${(t)region_highlight} == *readonly* ]]; then
    _nosh_hl_late=1
    return 0
  fi
  local -i want=0
  _nosh_hl_wanted && want=1
  if (( want && $+functions[_zsh_highlight] && ! $+functions[_nosh_hl_theirs] )); then
    functions -c _zsh_highlight _nosh_hl_theirs
    functions[_zsh_highlight]='return 0'
    zle && region_highlight=( ${region_highlight:#*memo=zsh-syntax-highlighting*} )
  elif (( ! want && $+functions[_nosh_hl_theirs] )); then
    functions -c _nosh_hl_theirs _zsh_highlight
    unfunction _nosh_hl_theirs
  fi
  _nosh_hl_on=$want
  _nosh_hl_busy=0
  _nosh_hl_init
  zle || return 0
  if (( want )); then
    [[ -n $BUFFER && $CONTEXT == (start|cont) ]] && (( _nosh_ready )) && _nosh_hl_ask
  else
    region_highlight=( ${region_highlight:#*memo=nosh*} )
    (( $+functions[_zsh_highlight] )) && [[ -n $BUFFER ]] && _zsh_highlight
    zle -R
  fi
  return 0
}

# `NOSH_HIGHLIGHT=0` typed in the shell is heard at the next prompt.
_nosh_hl_precmd() {
  emulate -L zsh
  local -i want=0
  _nosh_hl_wanted && want=1
  (( want == _nosh_hl_on )) || _nosh_hl_switch
}

# The target or the engagement changed while a line is open: whose each host
# is may have changed with it.
_nosh_hl_again() {
  emulate -L zsh
  (( _nosh_hl_on && _nosh_ready )) && zle && [[ -n $BUFFER && $CONTEXT == (start|cont) ]] || return 0
  _nosh_vars_again
  # An answer on its way was worked out with what was before.
  _nosh_hl_text=
  (( _nosh_hl_busy )) || _nosh_hl_ask
  return 0
}

# With a `cdpath`, a folder that is not here may well be there.
_nosh_hl_context() { now[cdpath]="${(pj:\0:)cdpath}" }

typeset -gi _nosh_hl_covered=0
typeset -gaU _nosh_engage_functions
_nosh_engage_functions+=( _nosh_hl_again )
_nosh_context_functions+=( _nosh_hl_context )
_nosh_settings_functions+=( _nosh_hl_switch )
_nosh_lost_functions+=( _nosh_hl_lost )
add-zsh-hook precmd _nosh_hl_precmd
add-zle-hook-widget line-init _nosh_hl_init
add-zle-hook-widget line-pre-redraw _nosh_hl_redraw
add-zle-hook-widget line-finish _nosh_hl_finish
add-zle-hook-widget isearch-update _nosh_hl_search
add-zle-hook-widget isearch-exit _nosh_hl_search_end
