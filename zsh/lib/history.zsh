# A password does not reach the history: before zsh saves a line, the daemon
# says what of it is a secret. The line is saved with `$NOSH_SECRET_1` in its
# place, and that variable has the value in this shell, and only in its memory:
# the line can be called back and run again until the shell ends. The numbers
# never repeat, so a line that comes from another terminal finds nothing here.

# The names of the variables.
typeset -ga _nosh_secrets
# The line that is about to run: as typed, and as saved when that is another.
typeset -gH _nosh_history_typed= _nosh_history_saved=

_nosh_history_add() {
  emulate -L zsh
  local line=${1%$'\n'}
  _nosh_history_typed=$line _nosh_history_saved=
  _nosh_wants history || return 0
  [[ $line == *[^[:space:]]* ]] || return 0
  # zsh is not going to save it.
  [[ -o hist_ignore_space && $line == ' '* ]] && return 0
  local -a reply known
  local -i at
  # What was a secret once still is: `echo 'Verano2026!' >> notes`.
  for (( at = 1; at <= $#_nosh_secrets; at++ )); do known+=( "${(P)_nosh_secrets[at]}" ); done
  _nosh_call 0.05 history "$line" "${(@)known}" ||
    _nosh_history_alone "$line" "${(@)known}" || return 0
  case $reply[1] in
    (drop) return 1 ;;
    (mark) ;;
    (*) return 0 ;;
  esac
  local saved=$reply[3] name
  local -i new=$reply[2]
  for (( at = 4; at < $#reply; at += 2 )); do
    _nosh_history_name "$reply[at]"
    saved+=$name$reply[at+1]
  done
  _nosh_history_saved=$saved
  print -rS -- "$saved"
  return 1
}

# The variable of a value, in `name`: the same value, the same one. `new` is
# the number for the next.
_nosh_history_name() {
  for name in $_nosh_secrets; do
    [[ ${(P)name} == "$1" ]] && return 0
  done
  name=NOSH_SECRET_$(( new++ ))
  _nosh_secrets+=( $name )
  # Not exported, and `typeset` and `set` do not show what it holds.
  typeset -gH -- "$name=$1"
}

# No daemon to ask, or one that does not answer: the binary does the same. The
# line goes by its input, where no other process can read it.
_nosh_history_alone() {
  local answer
  answer=$(print -rn -- "${(pj:\0:)@}" | command $_nosh_bin redact 2>/dev/null) || return 1
  [[ -n $answer ]] || return 1
  reply=( "${(@0)answer}" )
}

add-zsh-hook zshaddhistory _nosh_history_add
