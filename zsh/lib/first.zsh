# The first terminal without settings: the wizard of `nosh config --tui` starts
# by itself, once. Whatever happens in it, there is a file of settings after
# it, and no terminal asks again. With NOSH_FIRST=0 none ever does.

_nosh_first() {
  emulate -L zsh
  add-zsh-hook -d precmd _nosh_first
  # There has to be somebody to ask, and room for what is drawn.
  [[ -t 0 && -t 1 && $TERM != dumb && -z $INSIDE_EMACS ]] || return 0
  (( COLUMNS >= 40 && LINES >= 12 )) || return 0
  $_nosh_bin config --first 2>/dev/null
  return 0
}

() {
  emulate -L zsh
  [[ -n $_nosh_bin && -z $ZSH_EXECUTION_STRING ]] || return 0
  [[ ${NOSH_FIRST-} != (0|no|off|false) ]] || return 0
  # The same rules as `nosh_config::path`.
  local home=$HOME/.config
  [[ $XDG_CONFIG_HOME != /* ]] || home=$XDG_CONFIG_HOME
  [[ ! -e $home/nosh/config.toml && ! -L $home/nosh/config.toml ]] || return 0
  autoload -Uz add-zsh-hook
  # Before the first prompt is asked for: it is already the one that is chosen.
  typeset -ga precmd_functions
  precmd_functions=( _nosh_first $precmd_functions )
}
