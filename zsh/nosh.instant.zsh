# nosh's prompt from the first moment, before the rest of .zshrc is read.
# Optional: without it nosh is the same, and its prompt comes when .zshrc ends.
#
# One line, as near the top of .zshrc as it can be, and before the one of
# another instant prompt if there is one:
#   [[ -r ~/.local/share/nosh/zsh/nosh.instant.zsh ]] && source ~/.local/share/nosh/zsh/nosh.instant.zsh
#
# What it does: the daemon is asked for the prompt of this folder, and zsh
# draws it by itself if there is no daemon yet. The terminal goes on taking what is
# typed, and shows it where the line will be. When the shell is ready the real
# prompt is written over this one, and the line editor reads what was typed.
#
# - What .zshrc writes is kept and shown over the first prompt.
# - A question (`read`, `vared`, also the ones of compinit) takes this prompt
#   away and is asked as always.
# - What needs the terminal for itself goes before the line: a picture, or an
#   `exec tmux`. If a shell never gets to its prompt, the next ones start
#   without this until .zshrc is changed.
# - The first one on the screen stays: after another instant prompt this does
#   nothing, and one that comes after this finds that it cannot draw.

# An alias must not change what is said below.
'builtin' 'typeset' '-gi' '_nosh_i_aliases=0'
[[ ! -o 'aliases' ]] || _nosh_i_aliases=1
'builtin' 'setopt' 'no_aliases'

# Asks the daemon, and waits for it as many seconds as $2 says. The answer
# comes in `reply`.
_nosh_i_ask() {
  emulate -L zsh -o no_multibyte
  local dir=$1 all= chunk head field each out= REPLY
  local -F limit=$(( EPOCHREALTIME + $2 )) left
  local -a parts
  local -i id length at
  [[ -S $dir/nosh.sock && -O $dir/nosh.sock ]] && zsocket $dir/nosh.sock 2>/dev/null || return 1
  local -i fd=$REPLY
  local -a hello=( hello 0.1.0 1 cwd "$PWD" home "$HOME" path "$_nosh_i_path" multibyte $_nosh_i_multibyte
    depth $_nosh_depth background "$_nosh_i_background" variables "$_nosh_i_variables" )
  _nosh_p_ask new
  for each in hello reply; do
    parts=( "${(@P)each}" )
    head="$parts[1] $(( ++id ))"
    for field in "${(@)parts[2,-1]}"; do head+=" $#field"; done
    out+=$head$'\n'${(j::)parts[2,-1]}
  done
  reply=()
  syswrite -o $fd -- $out 2>/dev/null
  while (( ! $#reply && (left = limit - EPOCHREALTIME) > 0 )); do
    sysread -i $fd -s 65536 -t $left chunk 2>/dev/null || break
    all+=$chunk
    while [[ $all == *$'\n'* ]]; do
      head=${all%%$'\n'*}
      parts=( ${(s: :)head} )
      length=0
      (( $#parts > 2 )) && length=$(( ${(j:+:)parts[3,-1]} ))
      at=$(( $#head + 2 ))
      (( $#all >= at + length - 1 )) || break
      if [[ $parts[1] == prompt ]]; then
        for length in $parts[3,-1]; do
          reply+=( "${all[at,at+length-1]}" )
          (( at += length ))
        done
        break
      fi
      # The daemon of another system, which shares the folder with this one.
      [[ $parts[1] == hello && ${all[at,at+length-1]} == *foreign ]] && limit=0
      all=${all[at+length,-1]}
    done
  done
  exec {fd}<&-
  (( $#reply ))
}

# Draws it and leaves the cursor where the line will be.
_nosh_i_paint() {
  emulate -L zsh -o extended_glob
  local PROMPT= RPROMPT= BUFFER= PREDISPLAY= POSTDISPLAY= out
  _nosh_p_fit
  _nosh_p_put
  out=${(%)PROMPT}
  # The rows it takes and three more are there before it starts, so that Enter
  # does not move the screen and the place to come back to is still the same.
  # A key pressed before this has left its letter in the row: the line editor
  # will have it.
  local -i rows=$(( ${#${out//[^$'\n']}} + 3 ))
  (( rows < LINES )) || rows=$(( LINES - 1 ))
  out=$'\r\e[K'${(pl:$rows::\n:)}$'\e['${rows}$'A\e7'$out
  if [[ -n $RPROMPT ]]; then
    out+=$'\e['$(( COLUMNS - _nosh_p_indent - _nosh_p_right[2 * _nosh_p_step - 1] + 1 ))G${(%)RPROMPT}
    out+=$'\e[0m\e['$(( _nosh_p_at + 1 ))G
  fi
  [[ -n $_nosh_p_cursor ]] && out+=$'\e]12;'$_nosh_p_cursor$'\a'
  syswrite -o 1 -- $out
}

# The terminal is everybody's again. This prompt goes: the next one is written
# over it, or it is erased for what .zshrc wrote or is about to ask.
_nosh_i_show() {
  emulate -L zsh -o no_multibyte
  local text= out= chunk
  (( ! _nosh_i_out )) || exec 1>&$_nosh_i_out 2>&$_nosh_i_err
  if [[ -s $_nosh_i_file ]]; then
    {
      while sysread -s 65536 chunk; do text+=$chunk; done <$_nosh_i_file
      : >| $_nosh_i_file
    } 2>/dev/null
    # The end of a line that has none, but for the one of a question.
    [[ $1 == ask || $text == *$'\n' ]] || text+=$'\n'
  fi
  if (( _nosh_i_on == 1 )); then
    out=$'\e8'
    [[ -n $text$1 ]] && out+=$'\e[J'
    if [[ -z $1 ]]; then
      # The terminals that can show nothing of what comes until it is all there.
      out=$'\e[?2026h'$out
      _nosh_i_typed=1
    elif [[ -n $_nosh_p_cursor ]]; then
      out+=$'\e]112\a'
    fi
  fi
  _nosh_i_on=2
  [[ -z $out$text ]] || syswrite -o 1 -- $out$text
}

_nosh_i_end() {
  emulate -L zsh
  (( _nosh_i_on )) || return 0
  _nosh_i_show $1
  _nosh_i_on=0
  (( ! _nosh_i_out )) || exec {_nosh_i_out}>&- {_nosh_i_err}>&-
  zf_rm -f $_nosh_i_file 2>/dev/null
  precmd_functions=( ${precmd_functions:#_nosh_i_precmd} )
  zshexit_functions=( ${zshexit_functions:#_nosh_i_exit} )
  local each
  for each in read vared; do
    [[ $functions[$each] == *_nosh_i_question* ]] && unfunction $each
  done
  return 0
}

# nosh's prompt ends it when it is about to take its place. This is for a
# .zshrc that did not get to nosh: Ctrl+C, an error, or it is off.
_nosh_i_precmd() { (( ${_nosh_p_on:-0} )) || _nosh_i_end gone }
# A subshell that ends with `exit` comes here too.
_nosh_i_exit() { (( ZSH_SUBSHELL )) || _nosh_i_end gone }

# Something is about to be asked. What it says may be in what was kept.
_nosh_i_question() {
  emulate -L zsh
  (( _nosh_i_on == 1 && ! ZSH_SUBSHELL )) && [[ -t 0 && -z ${(M)@:#-[a-zA-Z]#u*} ]] && _nosh_i_show ask
  return 0
}

() {
  emulate -L zsh -o no_aliases -o extended_glob
  [[ -o interactive && -o zle && -t 0 && -t 1 && -t 2 && $TERM != dumb ]] || return 0
  [[ $NOSH != (0|no|off|false) && $NOSH_PROMPT != (0|no|off|false) ]] || return 0
  # .zshrc read again, the line twice, or another instant prompt on the screen.
  (( ! ${+_nosh_i_on} && ! ${+_nosh_fd} && ! ${__p9k_instant_prompt_active:-0} )) || return 0
  typeset -gi _nosh_i_on=0 _nosh_i_out=0 _nosh_i_err=0 _nosh_i_multibyte=0 _nosh_i_fresh=0 _nosh_i_typed=0

  # What the last shell left: without it nosh has never drawn here.
  local kept=${XDG_CACHE_HOME:-$HOME/.cache}/nosh/start
  [[ -O $kept ]] || return 0
  local -a word=( ${(f)"$(<$kept)"} )
  (( $#word == 4 )) || return 0
  zmodload zsh/net/socket zsh/system zsh/parameter zsh/datetime zsh/terminfo &&
    zmodload -F zsh/files b:zf_mkdir b:zf_mv b:zf_rm || return 0

  # Where what .zshrc writes is kept. One that is left from a shell that is
  # gone, or that is not a shell anymore, never got to its prompt.
  # The same rules as `_nosh_find_dir`.
  local dir=/tmp/nosh-$EUID each
  if [[ -n $NOSH_RUNTIME_DIR ]]; then
    dir=$NOSH_RUNTIME_DIR
  elif [[ -n $XDG_RUNTIME_DIR && -O $XDG_RUNTIME_DIR ]]; then
    dir=$XDG_RUNTIME_DIR/nosh
  fi
  [[ -d $dir ]] || zf_mkdir -m 700 $dir || return 0
  [[ -O $dir && ! -L $dir ]] || return 0
  for each in $dir/start.<->(N); do
    [[ ${:-/proc/${each##*.}/exe}(:A:t) == zsh* ]] || zf_mv -f $each $dir/start.off
  done
  [[ $dir/start.off -nt ${ZDOTDIR:-$HOME}/.zshrc ]] && return 0
  typeset -g _nosh_i_file=$dir/start.$$
  : >| $_nosh_i_file || return 0

  typeset -g _nosh_i_background=${COLORFGBG:-${(Q)word[1]}} _nosh_i_variables=${(Q)word[2]} _nosh_i_path=${(Q)word[3]}
  [[ -o multibyte ]] && local sign=ñ && (( $#sign == 1 )) && _nosh_i_multibyte=1
  # The same rules as nosh.plugin.zsh.
  typeset -g _nosh_depth
  if [[ -n $NOSH_COLORS ]]; then
    _nosh_depth=$NOSH_COLORS
  elif [[ $COLORTERM == (truecolor|24bit) || $TERM == (xterm*|*-direct*) ]]; then
    _nosh_depth=24
  elif (( ${terminfo[colors]:-0} >= 256 )); then
    _nosh_depth=256
  else
    _nosh_depth=${terminfo[colors]:-0}
  fi

  source ${${(%):-%x}:A:h}/lib/draw.zsh
  _nosh_p_find_remote
  _nosh_p_find_indent
  _nosh_p_wants=( ${=${(Q)word[4]}} )
  local -a reply
  () {
    # The engagement in force, which this shell has not been told yet.
    local -A _nosh_engage
    [[ -O $1/engage && $NOSH_ENGAGE != (0|no|off|false) ]] && _nosh_engage=( "${(@0)$(<$1/engage)}" )
    local TARGET=${_nosh_engage[var.TARGET]:-$TARGET} NOSH_ENG=$_nosh_engage[engagement] NOSH_ENG_DIR=${_nosh_engage[dir]%/}
    _nosh_i_ask $1 0.01
  } $dir 2>/dev/null
  if (( $#reply )); then _nosh_p_take "${(@)reply}"; else _nosh_p_alone; fi
  # Nowhere to write.
  if (( _nosh_p_at + 2 > COLUMNS )); then
    zf_rm -f $_nosh_i_file
    return 0
  fi
  _nosh_p_drawn="$PWD $COLUMNS 0"
  # First what takes it away: Ctrl+C can come at any point.
  typeset -ga precmd_functions zshexit_functions
  precmd_functions=( _nosh_i_precmd $precmd_functions )
  zshexit_functions+=( _nosh_i_exit )
  functions[read]='_nosh_i_question "$@"; builtin read "$@"'
  functions[vared]='_nosh_i_question "$@"; builtin vared "$@"'
  _nosh_i_paint
  _nosh_i_on=1 _nosh_i_fresh=1
  exec {_nosh_i_out}>&1 {_nosh_i_err}>&2 1>>$_nosh_i_file 2>&1
}

(( ! _nosh_i_aliases )) || 'builtin' 'setopt' 'aliases'
'builtin' 'unset' '_nosh_i_aliases'
