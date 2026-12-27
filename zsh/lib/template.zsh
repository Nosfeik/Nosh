# Templates: whole command lines with holes. One is put in the line with what
# is known already written (`$TARGET`, the wordlist that is there), and Tab goes
# from hole to hole until they are done.
#
#   nosh tpl nmap udp     the one that has those words, or the list of them
#   Ctrl+X Ctrl+T         the same with the words in the line, from a menu
#
# Another file puts one in the line with `_nosh_tpl_put ID`, from a widget or
# before the next prompt.

# The holes, each one `start end full same label`: where it is, whether it has
# something in it, the number it shares with those that are the same value.
typeset -ga _nosh_holes=()
# The one the cursor is in, and whether what it had goes away with the next key.
typeset -gi _nosh_hole=0 _nosh_hole_fresh=0
typeset -g _nosh_hole_text= _nosh_tpl_next=
typeset -gi _nosh_hole_cursor=0

# ------------------------------------------------------------ choosing

# Puts a template in the line, or in the next one when no line is being typed.
_nosh_tpl_put() {
  emulate -L zsh
  if ! zle; then
    _nosh_tpl_next=$1
    return 0
  fi
  local -a reply
  local REPLY
  _nosh_session_vars
  _nosh_call 1 template fill $1 "$REPLY" || return 1
  local -a holes=( ${(f)reply[2]} )
  zle split-undo
  BUFFER=$reply[1]
  CURSOR=$#BUFFER
  _nosh_holes=()
  _nosh_hole=0
  (( $#holes )) && _nosh_holes_start "${holes[@]}"
  return 0
}

# The templates that have these words, in `reply`: ids, descriptions and
# lines, joined with NUL.
_nosh_tpl_find() {
  emulate -L zsh
  local REPLY
  _nosh_lang
  _nosh_call 1 template find "$*" $REPLY && [[ -n $reply[1] ]]
}

# `nosh tpl WORDS`
_nosh_cmd_tpl() {
  emulate -L zsh
  local -a reply ids notes
  if ! _nosh_tpl_find "$@"; then
    (( _nosh_ready )) || _nosh_run tpl "$@"
    return 1
  fi
  ids=( "${(@0)reply[1]}" )
  # A whole id says it all, whatever other words there are.
  local id=${argv[-1]}
  if (( $# && $+ids[(r)$id] )) && [[ -n ${(M)ids:#$id} ]]; then
    _nosh_tpl_put $id
    return
  fi
  if (( $#ids == 1 )); then
    _nosh_tpl_put $ids[1]
    return
  fi
  notes=( "${(@0)reply[2]}" )
  local -i width=${#${(O@)ids//?/x}[1]} at
  for (( at = 1; at <= $#ids; at++ )); do
    print -r -- "${(r:width:)ids[at]}  $notes[at]"
  done
}

# The words of the line are the search. One found is put there; from several,
# a menu.
_nosh_tpl_widget() {
  emulate -L zsh
  local -a reply ids
  local words=$BUFFER
  local -i cursor=$CURSOR
  _nosh_tpl_find $words || return 1
  ids=( "${(@0)reply[1]}" )
  if (( $#ids > 1 )); then
    typeset -g _nosh_tpl_words=$words
    zle split-undo
    BUFFER= CURSOR=0
    zle _nosh_tpl_menu
    local id=${BUFFER%% *}
    BUFFER=$words CURSOR=$cursor
    ids=( ${(M)ids:#$id} )
    (( $#ids )) || { zle -R -c; return 0 }
  fi
  _nosh_tpl_put $ids[1]
  zle -R -c
}

# Through the same door as any completion, which leaves things ready for a menu.
_nosh_tpl_matches() {
  if (( $+functions[_main_complete] )); then
    local curcontext=nosh-template::nosh:nosh
    _main_complete _nosh_tpl_completer
  else
    _nosh_tpl_completer
  fi
}

_nosh_tpl_completer() {
  local -a reply
  _nosh_tpl_find $_nosh_tpl_words && _nosh_tpl_add
}

# Offers what `_nosh_tpl_find` left in `reply`.
_nosh_tpl_add() {
  local -a ids=( "${(@0)reply[1]}" ) notes=( "${(@0)reply[2]}" ) rows
  local -i at
  for (( at = 1; at <= $#ids; at++ )); do rows+=( "$ids[at]:${notes[at]//:/\\:}" ); done
  if (( $+functions[_describe] )); then
    _describe -V -t templates template rows -V templates -U
  else
    compadd -U -V templates -a ids
  fi
}

# ------------------------------------------------------------ holes

_nosh_holes_start() {
  emulate -L zsh
  _nosh_holes=( "$@" )
  _nosh_hole_text=$BUFFER
  local -i at first=1
  for (( at = $#_nosh_holes; at; at-- )); do
    [[ ${${=_nosh_holes[at]}[3]} == 0 ]] && first=at
  done
  # The keys of now, and three that are ours until the holes are done.
  bindkey -N _nosh_holes main
  bindkey -M _nosh_holes '^I' _nosh_hole_next
  bindkey -M _nosh_holes '^[[Z' _nosh_hole_last
  bindkey -M _nosh_holes '^M' _nosh_hole_accept
  bindkey -M _nosh_holes '^J' _nosh_hole_accept
  zle -K _nosh_holes
  _nosh_hole_go $first
}

_nosh_holes_end() {
  _nosh_holes=()
  _nosh_hole=0
  region_highlight=( ${region_highlight:#*memo=holes} )
  [[ $KEYMAP == _nosh_holes ]] && zle -K main
}

# Into a hole: the next key takes the place of what it has.
_nosh_hole_go() {
  local -a hole=( ${=_nosh_holes[$1]} )
  _nosh_hole=$1
  _nosh_hole_fresh=1
  CURSOR=$hole[2]
  _nosh_hole_cursor=$CURSOR
}

# Changes the text of a hole and moves the ones after it.
_nosh_hole_write() {
  local -i index=$1 full=$3 delta at
  local -a hole=( ${=_nosh_holes[index]} ) other
  local text=$2
  delta=$(( $#text - (hole[2] - hole[1]) ))
  at=CURSOR
  (( at > hole[2] || (at == hole[2] && index != _nosh_hole) )) && (( at += delta ))
  BUFFER="${BUFFER[1,hole[1]]}$text${BUFFER[hole[2]+1,-1]}"
  CURSOR=at
  _nosh_holes[index]="$hole[1] $(( hole[2] + delta )) $full $hole[4] $hole[5]"
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    (( at == index )) && continue
    other=( ${=_nosh_holes[at]} )
    (( other[1] >= hole[2] )) || continue
    _nosh_holes[at]="$(( other[1] + delta )) $(( other[2] + delta )) $other[3] $other[4] $other[5]"
  done
  _nosh_hole_text=$BUFFER
}

# Leaves a hole: an empty one gets its name back, and those that are the same
# value get what was written.
_nosh_hole_leave() {
  (( _nosh_hole )) || return 0
  local -a hole=( ${=_nosh_holes[_nosh_hole]} ) other
  local text=${BUFFER[hole[1]+1,hole[2]]}
  local -i at full=$hole[3]
  if [[ -z $text ]]; then
    text="{$hole[5]}" full=0
    _nosh_hole_write $_nosh_hole $text 0
  fi
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    (( at == _nosh_hole )) && continue
    other=( ${=_nosh_holes[at]} )
    (( other[4] == hole[4] )) && _nosh_hole_write $at $text $full
  done
}

# Completes what the hole has. Fails when there is nothing to add to it.
_nosh_hole_complete() {
  local before=$BUFFER
  _lastcomp[nmatches]=0
  zle expand-or-complete
  # The blank zsh puts after a word is not part of what goes in the hole.
  if [[ $BUFFER != "$before" && $BUFFER[CURSOR] == ' ' ]]; then
    BUFFER="${BUFFER[1,CURSOR-1]}${BUFFER[CURSOR+1,-1]}"
    (( CURSOR-- ))
  fi
  _nosh_holes_redraw
  [[ $BUFFER != "$before" ]] || (( _lastcomp[nmatches] > 1 ))
}

# To the next one that is not the same value as one already done; but first
# what is half written is completed.
_nosh_hole_next() {
  emulate -L zsh
  (( _nosh_hole && ! _nosh_hole_fresh )) && _nosh_hole_complete && return 0
  _nosh_hole_leave
  local -i at before
  if (( _nosh_hole && _nosh_hole_fresh )) && _nosh_hole_only $_nosh_hole; then
    # Nowhere else to go: what can be in it.
    local label=${${=_nosh_holes[_nosh_hole]}[5]}
    _nosh_hole_write $_nosh_hole '' 0
    CURSOR=${${=_nosh_holes[_nosh_hole]}[1]}
    _nosh_hole_complete && return 0
    _nosh_hole_write $_nosh_hole "{$label}" 0
    _nosh_hole_go $_nosh_hole
    return 0
  fi
  local -a hole other
  for (( at = _nosh_hole + 1; at <= $#_nosh_holes; at++ )); do
    hole=( ${=_nosh_holes[at]} )
    for (( before = 1; before < at; before++ )); do
      other=( ${=_nosh_holes[before]} )
      (( other[4] == hole[4] )) && break
    done
    (( before == at )) || continue
    _nosh_hole_go $at
    return 0
  done
  # After the last, any that was left empty; if none was, the end of the line.
  _nosh_hole_empty || { CURSOR=$#BUFFER; _nosh_holes_end }
  return 0
}

# Whether a hole is empty, and the only one that is.
_nosh_hole_only() {
  local -i at
  [[ ${${=_nosh_holes[$1]}[3]} == 0 ]] || return 1
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    (( at != $1 )) && [[ ${${=_nosh_holes[at]}[3]} == 0 ]] && return 1
  done
  return 0
}

_nosh_hole_last() {
  emulate -L zsh
  _nosh_hole_leave
  local -i at=$(( _nosh_hole > 1 ? _nosh_hole - 1 : 1 ))
  if (( ! _nosh_hole )); then
    for (( at = $#_nosh_holes; at > 1; at-- )); do
      (( ${${=_nosh_holes[at]}[2]} <= CURSOR )) && break
    done
  fi
  _nosh_hole_go $at
}

# Goes to the first empty one. Fails when all have something.
_nosh_hole_empty() {
  local -i at
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    [[ ${${=_nosh_holes[at]}[3]} == 0 ]] || continue
    _nosh_hole_go $at
    return 0
  done
  return 1
}

# Enter does not run a line with a hole in it: it goes to the hole.
_nosh_hole_accept() {
  emulate -L zsh
  _nosh_hole_leave
  _nosh_hole_empty && return 0
  _nosh_holes_end
  zle accept-line
}

# Follows what is typed: which hole it falls in, and where the others are now.
_nosh_holes_redraw() {
  emulate -L zsh
  (( $#_nosh_holes )) || return 0
  if [[ $BUFFER == "$_nosh_hole_text" ]]; then
    # Walked away: what the hole has is wanted.
    if (( CURSOR != _nosh_hole_cursor )); then
      _nosh_hole_cursor=$CURSOR
      _nosh_hole_moved
    fi
    _nosh_holes_paint
    return 0
  fi
  local old=$_nosh_hole_text
  local -i at gone added delta=$(( $#BUFFER - $#_nosh_hole_text ))
  # Nearly always something was put before the cursor, or taken around it.
  if (( delta > 0 )) && [[ "${BUFFER[1,CURSOR-delta]}${BUFFER[CURSOR+1,-1]}" == "$old" ]]; then
    at=$(( CURSOR - delta )) gone=0 added=delta
  elif (( delta < 0 )) && [[ "${old[1,CURSOR]}${old[CURSOR-delta+1,-1]}" == "$BUFFER" ]]; then
    at=CURSOR gone=$(( -delta )) added=0
  else
    local -i low=0 high=$(( $#old < $#BUFFER ? $#old : $#BUFFER )) middle
    while (( low < high )); do
      middle=$(( (low + high + 1) / 2 ))
      [[ "${old[1,middle]}" == "${BUFFER[1,middle]}" ]] && low=middle || high=$(( middle - 1 ))
    done
    at=low
    low=0 high=$(( ($#old < $#BUFFER ? $#old : $#BUFFER) - at ))
    while (( low < high )); do
      middle=$(( (low + high + 1) / 2 ))
      [[ "${old[-middle,-1]}" == "${BUFFER[-middle,-1]}" ]] && low=middle || high=$(( middle - 1 ))
    done
    gone=$(( $#old - at - low )) added=$(( $#BUFFER - at - low ))
  fi
  _nosh_holes_edit $at $gone $added
  _nosh_hole_text=$BUFFER
  _nosh_hole_cursor=$CURSOR
  _nosh_holes_paint
}

# `gone` characters at `at` were replaced by `added`.
_nosh_holes_edit() {
  local -i at=$1 gone=$2 added=$3 index
  local -i delta=$(( added - gone )) inside=0
  local -a hole kept
  for (( index = 1; index <= $#_nosh_holes; index++ )); do
    hole=( ${=_nosh_holes[index]} )
    if (( at >= hole[1] && at + gone <= hole[2] && (index == _nosh_hole || (at > hole[1] && at < hole[2])) )); then
      hole[2]=$(( hole[2] + delta ))
      inside=index
    elif (( at + gone <= hole[1] )); then
      hole[1]=$(( hole[1] + delta )) hole[2]=$(( hole[2] + delta ))
    elif (( at < hole[2] )); then
      # Broken: there is no hole there any more.
      _nosh_holes_end
      return
    fi
    kept+=( "$hole" )
  done
  _nosh_holes=( "${kept[@]}" )
  (( inside )) || { _nosh_hole_left; return }
  hole=( ${=_nosh_holes[inside]} )
  if (( hole[3] == 0 || (inside == _nosh_hole && _nosh_hole_fresh) )); then
    # What was there goes: only what was typed stays.
    _nosh_hole_write $inside "${BUFFER[at+1,at+added]}" $(( added > 0 ))
    CURSOR=$(( hole[1] + added ))
  fi
  _nosh_hole=inside _nosh_hole_fresh=0
}

# The cursor went somewhere else: maybe into another hole.
_nosh_hole_moved() {
  local -i at
  local -a hole
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    hole=( ${=_nosh_holes[at]} )
    (( CURSOR >= hole[1] && CURSOR <= hole[2] )) || continue
    (( at == _nosh_hole )) || _nosh_hole_left
    _nosh_hole=at
    _nosh_hole_fresh=$(( hole[3] == 0 ))
    return
  done
  _nosh_hole_left
}

# Out of the hole without a Tab.
_nosh_hole_left() {
  _nosh_hole_leave
  _nosh_hole=0 _nosh_hole_fresh=0
  _nosh_hole_cursor=$CURSOR
}

_nosh_holes_paint() {
  (( $#_nosh_holes )) || return 0
  region_highlight=( ${region_highlight:#*memo=holes} )
  local -i at
  local -a hole
  for (( at = 1; at <= $#_nosh_holes; at++ )); do
    hole=( ${=_nosh_holes[at]} )
    if (( at == _nosh_hole && _nosh_hole_fresh )); then
      region_highlight+=( "$hole[1] $hole[2] standout memo=holes" )
    elif (( ! hole[3] )); then
      region_highlight+=( "$hole[1] $hole[2] $_nosh_hole_style memo=holes" )
    fi
  done
}

_nosh_tpl_init() {
  _nosh_holes=()
  _nosh_hole=0
  [[ -n $_nosh_tpl_next ]] || return 0
  local id=$_nosh_tpl_next
  _nosh_tpl_next=
  _nosh_tpl_put $id
}

() {
  local each
  for each in _nosh_hole_next _nosh_hole_last _nosh_hole_accept; do zle -N $each; done
  zle -N nosh-template _nosh_tpl_widget
  zmodload -i zsh/complist 2>/dev/null && zle -C _nosh_tpl_menu menu-select _nosh_tpl_matches
  for each in emacs viins; do bindkey -M $each '^X^T' nosh-template; done
  add-zle-hook-widget line-init _nosh_tpl_init
  add-zle-hook-widget line-pre-redraw _nosh_holes_redraw
  # The colors of the line come later, and go over ours.
  if (( $+functions[_nosh_hl_over] && ! $+functions[_nosh_hl_over_line] )); then
    functions -c _nosh_hl_over _nosh_hl_over_line
    _nosh_hl_over() { _nosh_hl_over_line "$@"; _nosh_holes_paint }
  fi
}
