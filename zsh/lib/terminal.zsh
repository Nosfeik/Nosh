# Whether the terminal is dark or light, asked to the terminal itself: OSC 11
# for its background, and mode 2031 to be told when its theme changes (kitty,
# ghostty, foot, contour...). The answers come as keys, so they are bound to
# widgets: nobody waits for them, and a terminal that does not answer is one
# whose theme is the settings' or nosbar's.

typeset -gi _nosh_terminal_asked=0

# `rgb:1616/1818/1d1d`, up to BEL or ESC \.
_nosh_terminal_background() {
  emulate -L zsh
  local key answer
  # What is left of an answer is already here: a tenth of a second is for ever.
  while read -t 0.1 -k key; do
    [[ $key == $'\a' ]] && break
    if [[ $key == $'\e' ]]; then
      read -t 0.1 -k key
      break
    fi
    answer+=$key
    (( $#answer > 40 )) && break
  done
  [[ $answer == rgb*:* && $answer != "$_nosh_background" ]] || return 0
  _nosh_background=$answer
  local REPLY
  (( _nosh_ready )) && _nosh_send context background $answer
  return 0
}

# The theme changed: which color it is now has to be asked again.
_nosh_terminal_changed() {
  print -rn -- $'\e]11;?\a'
}

# The mode is only on while the line is edited: a program would not know what
# to do with the notices.
_nosh_terminal_init() {
  if (( ! _nosh_terminal_asked )); then
    _nosh_terminal_asked=1
    print -rn -- $'\e]11;?\a'
  fi
  print -rn -- $'\e[?2031h'
}
_nosh_terminal_finish() { print -rn -- $'\e[?2031l' }

# At the start of the shell what is written may be kept for later (nosh.instant.zsh).
if [[ ( -t 1 || ${_nosh_i_on:-0} == 1 ) && $TERM != (linux|dumb|vt*|eterm*) ]]; then
  zle -N _nosh_terminal_background
  zle -N _nosh_terminal_changed
  for each in emacs viins vicmd; do
    bindkey -M $each $'\e]11;' _nosh_terminal_background
    bindkey -M $each $'\e[?997;1n' _nosh_terminal_changed
    bindkey -M $each $'\e[?997;2n' _nosh_terminal_changed
  done
  add-zle-hook-widget line-init _nosh_terminal_init
  add-zle-hook-widget line-finish _nosh_terminal_finish
fi
