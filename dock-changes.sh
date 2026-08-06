#!/bin/bash
# cmux Dock control: an IDE-style list of staged / unstaged changes for the git
# worktree of the selected workspace. Enter opens the file diff in cmux's diff
# viewer. Follows workspace selection, like dock-git.sh did for gitui.
#
# Keys: up/down or k/j move, Enter diff (or fold on a section header), e open in
#       the configured IDE, left / right / Tab switch tab, space stage-unstage,
#       x discard, r reload, q quit. Mouse: click selects, double-click opens,
#       one click on a section header folds it, one click on a tab label
#       switches tab.

set -u

ICONS=1                                   # 0 replaces the Nerd Font glyphs by a dot
DBL_MS=400                                # double-click window, matching macOS' default
cmux_bin=${CMUX_BUNDLED_CLI_PATH:-cmux}
# Which editor `e` opens. cmux starts a Dock control with `$shell -lc`: a login
# but non-interactive shell, so zsh reads .zshenv and not .zshrc. $VISUAL and
# $EDITOR are therefore usually empty here, and where they are set they name a
# terminal editor, which has nowhere to render from a detached GUI launch. Hence
# an explicit setting, then this tool's config, then whatever is installed.
ide_conf=${XDG_CONFIG_HOME:-$HOME/.config}/cmux-changes/config
ide_bin=${CMUX_DOCK_IDE:-}
[ -n "$ide_bin" ] || [ ! -r "$ide_conf" ] || ide_bin=$(sed -n 's/^ide=//p' "$ide_conf" | tail -1)
if [ -z "$ide_bin" ]; then
  for _c in cursor code; do
    command -v "$_c" >/dev/null 2>&1 && { ide_bin=$_c; break; }
  done
fi

# A Dock terminal exports its own surface, which lives in no workspace: cmux diff
# would take it as the source surface and fail with "Source surface not found".
# Every call below targets a workspace explicitly instead.
unset CMUX_SURFACE_ID CMUX_WORKSPACE_ID CMUX_TAB_ID CMUX_PANEL_ID

# ---------------------------------------------------------------- theme -------
[ -n "${LANG:-}" ] || export LANG=en_US.UTF-8   # so ${#s} counts characters

E=$'\033'
RS=$E'[0m'
BOLD=$E'[1m'
NOBOLD=$E'[22m'
UL=$E'[4m'
NOUL=$E'[24m'
STRIKE=$E'[9m'
NOSTRIKE=$E'[29m'
DEFBG=$E'[49m'
C_DIM=$E'[38;2;124;131;138m'
C_NAME=$E'[38;2;204;204;204m'
C_SEL=$E'[48;2;38;79;120m'
C_AHEAD=$E'[38;2;115;201;145m'
C_BADGE=$E'[48;2;165;201;216m'$E'[38;2;18;22;28m'

# Helpers set globals instead of echoing: a render touches ~30 rows, and a
# subshell per field made keypresses visibly laggy.
code_color() {
  case $1 in
    M) _ccol=$E'[38;2;226;192;141m' ;;
    A) _ccol=$E'[38;2;115;201;145m' ;;
    D) _ccol=$E'[38;2;241;76;76m' ;;
    R) _ccol=$E'[38;2;79;193;255m' ;;
    U) _ccol=$E'[38;2;115;201;145m' ;;
    C) _ccol=$E'[38;2;228;103;107m' ;;
    *) _ccol=$C_DIM ;;
  esac
}

# bash 3.2 has no \uXXXX in $'', so the Nerd Font glyphs are spelled in UTF-8 bytes.
I_REACT=$'\xee\x9e\xba'; I_TS=$'\xee\x98\xa8'; I_JS=$'\xee\x9e\x81'
I_JSON=$'\xee\x98\x8b'; I_MD=$'\xee\x9c\xbe';  I_RUBY=$'\xee\x9c\xb9'
I_DOCKER=$'\xee\x99\x90'; I_SH=$'\xee\x9e\x95'; I_CSS=$'\xee\x9d\x89'
I_HTML=$'\xee\x9c\xb6'; I_PY=$'\xee\x9c\xbc'; I_YML=$'\xee\x98\x95'
I_GO=$'\xee\x98\xa7'; I_RS=$'\xee\x9e\xa8'; I_SWIFT=$'\xee\x9d\x95'
I_SQL=$'\xee\x9c\x86'; I_GIT=$'\xee\x9c\x82'; I_IMG=$'\xef\x80\xbe'
I_LOCK=$'\xef\x80\xa3'; I_FILE=$'\xee\xa9\xbb'

icon_for() {
  [ "$ICONS" -eq 1 ] || { _icon=$'·'; return; }
  case $1 in
    *.tsx|*.jsx) _icon=$I_REACT ;;
    *.ts|*.mts|*.cts) _icon=$I_TS ;;
    *.js|*.mjs|*.cjs) _icon=$I_JS ;;
    *.json|*.jsonc|*.jbuilder) _icon=$I_JSON ;;
    *.md|*.mdx|*.markdown) _icon=$I_MD ;;
    *.rb|*.gemspec|Gemfile|Rakefile) _icon=$I_RUBY ;;
    Dockerfile|Dockerfile.*|*.dockerfile|docker-compose*.yml) _icon=$I_DOCKER ;;
    *.sh|*.bash|*.zsh) _icon=$I_SH ;;
    *.css|*.scss|*.sass|*.less) _icon=$I_CSS ;;
    *.html|*.erb|*.haml) _icon=$I_HTML ;;
    *.py) _icon=$I_PY ;;
    *.yml|*.yaml) _icon=$I_YML ;;
    *.go) _icon=$I_GO ;;
    *.rs) _icon=$I_RS ;;
    *.swift) _icon=$I_SWIFT ;;
    *.sql) _icon=$I_SQL ;;
    .git*) _icon=$I_GIT ;;
    *.png|*.jpg|*.jpeg|*.gif|*.svg|*.webp|*.ico) _icon=$I_IMG ;;
    *.lock|*-lock.json|*.lockb) _icon=$I_LOCK ;;
    *) _icon=$I_FILE ;;
  esac
}

# ------------------------------------------------------- workspace tracking ---
state=$(mktemp -d "${TMPDIR:-/tmp}/cmux-dock-changes.XXXXXX")
fifo=$state/events
target_file=$state/target
mkfifo "$fifo"
events_pid=
reader_pid=

leave_tui() {
  stty echo 2>/dev/null
  printf '%s' $E'[?1006l'$E'[?1000l'$E'[?25h'$E'[?1049l'
}

cleanup() {
  [ -n "$events_pid" ] && kill "$events_pid" 2>/dev/null
  [ -n "$reader_pid" ] && kill "$reader_pid" 2>/dev/null
  leave_tui
  rm -rf "$state"
}
trap cleanup EXIT
# Signal handlers must exit; returning would resume the loop below.
trap 'exit 143' HUP INT TERM
trap 'winch=1' WINCH

# "<workspace-ref>\t<worktree-root>" of the selected workspace. `cmux identify`
# reports no window for a Dock terminal, so this resolves against the focused
# window: with several cmux windows open, the Dock follows the one you work in.
selected_target() {
  local line dir ref top
  line=$("$cmux_bin" workspace list --json 2>/dev/null \
         | jq -r '.workspaces[] | select(.selected) | "\(.ref)\t\(.current_directory)"' | head -1)
  if [ -z "$line" ]; then
    # Outside cmux: fall back to the directory the script was started in.
    top=$(git -C "$PWD" rev-parse --show-toplevel 2>/dev/null) || return 1
    printf '\t%s\n' "$top"
    return 0
  fi
  ref=${line%%$'\t'*}
  dir=${line#*$'\t'}
  top=$(git -C "$dir" rev-parse --show-toplevel 2>/dev/null) || top=$dir
  printf '%s\t%s\n' "$ref" "$top"
}

selected_target >"$target_file"

"$cmux_bin" events --name workspace.selected --reconnect --no-ack --no-heartbeat >"$fifo" 2>/dev/null &
events_pid=$!

# The event is only a trigger; the query above is the source of truth.
while IFS= read -r _; do
  next=$(selected_target) || continue
  [ "$next" = "$(cat "$target_file" 2>/dev/null)" ] && continue
  printf '%s\n' "$next" >"$target_file"
done <"$fifo" &
reader_pid=$!

# ------------------------------------------------------------------ git -------
scan() {
  n_st=0; n_un=0
  unset st_path st_code un_path un_code
  st_path=(); st_code=(); un_path=(); un_code=()
  branch=$(git -C "$repo" symbolic-ref --short HEAD 2>/dev/null) \
    || branch=$(git -C "$repo" rev-parse --short HEAD 2>/dev/null) \
    || branch='-'
  local entry xy x y p orig
  while IFS= read -r -d '' entry; do
    xy=${entry:0:2}
    p=${entry:3}
    x=${xy:0:1}; y=${xy:1:1}
    # Renames and copies carry the original path as an extra NUL field.
    if [ "$x" = R ] || [ "$x" = C ] || [ "$y" = R ] || [ "$y" = C ]; then
      IFS= read -r -d '' orig || orig=
    fi
    case $xy in
      '??') un_path[$n_un]=$p; un_code[$n_un]=U; n_un=$((n_un+1)); continue ;;
      '!!') continue ;;
      DD|AU|UD|UA|DU|AA|UU) un_path[$n_un]=$p; un_code[$n_un]=C; n_un=$((n_un+1)); continue ;;
    esac
    if [ "$x" != ' ' ]; then st_path[$n_st]=$p; st_code[$n_st]=$x; n_st=$((n_st+1)); fi
    if [ "$y" != ' ' ]; then un_path[$n_un]=$p; un_code[$n_un]=$y; n_un=$((n_un+1)); fi
  done < <(git -C "$repo" status --porcelain -z -uall 2>/dev/null)
  return 0
}

build_rows() {
  n_rows=0
  unset row_kind row_sec row_path row_code
  row_kind=(); row_sec=(); row_path=(); row_code=()
  local i
  if [ $n_st -gt 0 ]; then
    row_kind[$n_rows]=head; row_sec[$n_rows]=S; row_path[$n_rows]=''; row_code[$n_rows]=''
    n_rows=$((n_rows+1))
    if [ $fold_s -eq 0 ]; then
      i=0
      while [ $i -lt $n_st ]; do
        row_kind[$n_rows]=file; row_sec[$n_rows]=S
        row_path[$n_rows]=${st_path[$i]}; row_code[$n_rows]=${st_code[$i]}
        n_rows=$((n_rows+1)); i=$((i+1))
      done
    fi
  fi
  if [ $n_un -gt 0 ]; then
    if [ $n_rows -gt 0 ]; then
      row_kind[$n_rows]=blank; row_sec[$n_rows]=''; row_path[$n_rows]=''; row_code[$n_rows]=''
      n_rows=$((n_rows+1))
    fi
    row_kind[$n_rows]=head; row_sec[$n_rows]=U; row_path[$n_rows]=''; row_code[$n_rows]=''
    n_rows=$((n_rows+1))
    if [ $fold_u -eq 0 ]; then
      i=0
      while [ $i -lt $n_un ]; do
        row_kind[$n_rows]=file; row_sec[$n_rows]=U
        row_path[$n_rows]=${un_path[$i]}; row_code[$n_rows]=${un_code[$i]}
        n_rows=$((n_rows+1)); i=$((i+1))
      done
    fi
  fi
}

# "2 hours ago" is too wide for a Dock column; %ar is compacted to "2h ago".
short_date() {
  case $1 in
    *' seconds ago'|*' second ago') _date='now' ;;
    *' minutes ago'|*' minute ago') _date="${1%% *}m ago" ;;
    *' hours ago'|*' hour ago')     _date="${1%% *}h ago" ;;
    *' days ago'|*' day ago')       _date="${1%% *}d ago" ;;
    *' weeks ago'|*' week ago')     _date="${1%% *}w ago" ;;
    *' months ago'|*' month ago')   _date="${1%% *}mo ago" ;;
    *' years ago'|*' year ago')     _date="${1%% *}y ago" ;;
    *) _date=$1 ;;
  esac
}

# Author initials, coloured from the name — GitLens' own fallback when it has no
# avatar, and the only version of that idea that costs no network and no cache.
who_of() {
  local name=$1 first last c1 c2
  first=${name%% *}; last=${name##* }
  _who=${first:0:1}${last:0:1}
  [ -z "$_who" ] && _who='??'
  [ ${#_who} -eq 1 ] && _who=$_who' '
  c1=0; c2=0
  [ -n "${name:0:1}" ] && printf -v c1 '%d' "'${name:0:1}"
  [ -n "${name:1:1}" ] && printf -v c2 '%d' "'${name:1:1}"
  case $(( (c1 + c2) % 6 )) in
    0) _whoc=$E'[38;2;137;180;250m' ;;
    1) _whoc=$E'[38;2;203;166;247m' ;;
    2) _whoc=$E'[38;2;249;226;175m' ;;
    3) _whoc=$E'[38;2;166;227;161m' ;;
    4) _whoc=$E'[38;2;245;194;231m' ;;
    *) _whoc=$E'[38;2;148;226;213m' ;;
  esac
}

# Branch history, with the commits `git push` would send marked. The ahead/behind
# counts come from the upstream range (GitLens drives its Outgoing node from the
# same one); without a tracking branch, ahead is whatever is on no remote at all.
scan_commits() {
  n_cm=0
  unset cm_sha cm_msg cm_who cm_whoc cm_date cm_new
  cm_sha=(); cm_msg=(); cm_who=(); cm_whoc=(); cm_date=(); cm_new=()
  up_ahead=0; up_behind=0; up_kind=none
  local counts line sha msg an ar unpub n_unpub

  counts=$(git -C "$repo" rev-list --left-right --count '@{upstream}...HEAD' 2>/dev/null)
  if [ -n "$counts" ]; then
    up_kind=tracked
    up_behind=${counts%%	*}
    up_ahead=${counts##*	}
  fi

  # Membership test without associative arrays: one delimited string to match on.
  unpub='|'; n_unpub=0
  while IFS= read -r sha; do
    unpub=$unpub$sha'|'; n_unpub=$((n_unpub + 1))
  done < <(git -C "$repo" rev-list -n 200 HEAD --not --remotes 2>/dev/null)
  [ "$up_kind" = none ] && up_ahead=$n_unpub

  while IFS= read -r line; do
    sha=${line%%$'\x1f'*}; line=${line#*$'\x1f'}
    msg=${line%%$'\x1f'*}; line=${line#*$'\x1f'}
    an=${line%%$'\x1f'*}
    ar=${line##*$'\x1f'}
    cm_sha[$n_cm]=$sha; cm_msg[$n_cm]=$msg
    short_date "$ar"; cm_date[$n_cm]=$_date
    who_of "$an"; cm_who[$n_cm]=$_who; cm_whoc[$n_cm]=$_whoc
    case $unpub in *"|$sha|"*) cm_new[$n_cm]=1 ;; *) cm_new[$n_cm]=0 ;; esac
    n_cm=$((n_cm + 1))
  done < <(git -C "$repo" log -n 100 --format='%H%x1f%s%x1f%an%x1f%ar' HEAD 2>/dev/null)
  return 0
}

# ---------------------------------------------------------------- render ------
pad() {
  _pad=''
  [ "$1" -gt 0 ] && printf -v _pad '%*s' "$1" ''
  return 0
}

# Truncate to N characters, ellipsis at the end.
clip() {
  local s=$1 n=$2
  if [ ${#s} -le "$n" ]; then _clip=$s
  elif [ "$n" -le 1 ]; then _clip=$'…'
  else _clip=${s:0:$((n-1))}$'…'
  fi
}

# A row must not emit a full reset before its end, or the selection background
# would stop at the first one: colors are changed in place, reset only at EOL.
line_head() {
  local sec=$1 sel=$2 title count arrow badge bg free
  if [ "$sec" = S ]; then
    title='Staged Changes'; count=$n_st
    [ $fold_s -eq 0 ] && arrow=$'⌄' || arrow=$'›'
  else
    title='Changes'; count=$n_un
    [ $fold_u -eq 0 ] && arrow=$'⌄' || arrow=$'›'
  fi
  badge=" $count "
  free=$((cols - 3 - ${#title} - ${#badge} - 1))
  pad $free
  bg=''
  [ "$sel" -eq 1 ] && bg=$C_SEL
  _line=$bg' '$arrow' '$BOLD$C_NAME$title$NOBOLD$_pad$C_BADGE$badge$DEFBG$bg' '$RS
}

line_file() {
  local p=$1 code=$2 sel=$3 name dir avail maxdir bg free st
  name=${p##*/}
  if [ "$p" = "$name" ]; then dir=''; else dir=${p%/*}; fi
  avail=$((cols - 4 - 3))                 # left pad + icon, gap + status letter + right pad
  [ $avail -lt 4 ] && avail=4
  clip "$name" $avail; name=$_clip
  maxdir=$((avail - ${#name} - 2))
  if [ $maxdir -lt 5 ]; then dir=''; else clip "$dir" $maxdir; dir=$_clip; fi
  if [ -n "$dir" ]; then free=$((avail - ${#name} - ${#dir} - 2)); else free=$((avail - ${#name})); fi
  pad $free
  st=''
  [ "$code" = D ] && st=$STRIKE
  code_color "$code"
  icon_for "$name"
  bg=''
  [ "$sel" -eq 1 ] && bg=$C_SEL
  _line=$bg'  '$_icon' '$st$C_NAME$name
  [ -n "$dir" ] && _line=$_line'  '$C_DIM$dir
  _line=$_line$NOSTRIKE$_pad' '$_ccol$code' '$RS
}

# Repo, branch, and the upstream state right-aligned. The ahead count lives on
# the Commits tab instead: only what the tabs cannot carry lands here.
line_title() {
  local name state w free bran
  if [ "$up_kind" != tracked ]; then
    state='no upstream'
  elif [ "$up_ahead" -eq 0 ] && [ "$up_behind" -eq 0 ]; then
    state='up to date'
  else
    state=$up_behind$'↓'
  fi
  w=${#state}
  clip "${repo##*/}" $((cols - 2)); name=$_clip
  free=$((cols - 2 - ${#name} - w))
  bran=''
  if [ $free -gt 5 ]; then
    clip "$branch" $((free - 3)); bran=$_clip     # -3 keeps a gap before the state
    free=$((free - 2 - ${#bran}))
  fi
  [ $free -lt 0 ] && free=0
  pad $free
  _line=' '$C_NAME$name
  [ -n "$bran" ] && _line=$_line'  '$C_DIM$bran
  _line=$_line$_pad$C_DIM$state$RS
}

# Also publishes the clickable column range of each label, which moves with the
# counts: the mouse handler has no other way to know where a label ends.
line_tabs() {
  local lf lc
  lf='Changes'; lc='Commits'
  [ $((n_st + n_un)) -gt 0 ] && lf=$lf' '$((n_st + n_un))
  [ "$up_ahead" -gt 0 ] && lc=$lc' '$up_ahead$'↑'
  if [ $((${#lf} + ${#lc} + 5)) -gt $cols ]; then lf='Changes'; lc='Commits'; fi
  tabf_x0=2; tabf_x1=$((1 + ${#lf}))
  tabc_x0=$((tabf_x1 + 4)); tabc_x1=$((tabc_x0 + ${#lc} - 1))
  if [ "$tab" = F ]; then
    _line=' '$BOLD$UL$C_NAME$lf$NOUL$NOBOLD'   '$C_DIM$lc$RS
  else
    _line=' '$C_DIM$lf'   '$BOLD$UL$C_NAME$lc$NOUL$NOBOLD$RS
  fi
}

line_commit() {
  local i=$1 sel=$2 bg mark markc msg date free avail
  # " " + 2-col marker + " " + message + pad + " " + date + " " == cols
  date=${cm_date[$i]}
  avail=$((cols - 6 - ${#date}))
  [ $avail -lt 8 ] && { date=''; avail=$((cols - 6)); }
  clip "${cm_msg[$i]}" $avail; msg=$_clip
  if [ "${cm_new[$i]}" -eq 1 ]; then
    mark=$'↑'' '; markc=$C_AHEAD
  else
    mark=${cm_who[$i]}; markc=${cm_whoc[$i]}
  fi
  free=$((cols - 6 - ${#msg} - ${#date}))
  pad $free
  bg=''
  [ "$sel" -eq 1 ] && bg=$C_SEL
  _line=$bg' '$markc$mark$RS$bg' '$C_NAME$msg$_pad' '$C_DIM$date' '$RS
}

# Title, tab bar, then the active tab's list down to the help bar on the last row.
layout() {
  lview=$((rows - 3))
  [ $lview -lt 1 ] && lview=1
}

render() {
  local out i r sel help last
  out=''

  # Every line is clipped to $cols: an overlong one would wrap and scroll the frame.
  line_title
  out=$out$E'[1;1H'$_line$E'[K'
  line_tabs
  out=$out$E'[2;1H'$_line$E'[K'

  last=$((2 + lview))
  r=3
  if [ "$tab" = F ]; then
    i=$top
    while [ $r -le $last ]; do
      out=$out$E"[${r};1H"
      if [ $n_rows -eq 0 ]; then
        [ $r -eq 4 ] && out=$out"  $C_DIM"'No changes'"$RS"
      elif [ $i -lt $n_rows ]; then
        [ $i -eq $cur ] && sel=1 || sel=0
        _line=''
        case ${row_kind[$i]} in
          head) line_head "${row_sec[$i]}" $sel ;;
          file) line_file "${row_path[$i]}" "${row_code[$i]}" $sel ;;
        esac
        out=$out$_line
      fi
      out=$out$E'[K'
      r=$((r+1)); i=$((i+1))
    done
  else
    i=$ctop
    while [ $r -le $last ]; do
      out=$out$E"[${r};1H"
      if [ $n_cm -eq 0 ]; then
        [ $r -eq 4 ] && out=$out"  $C_DIM"'No commits'"$RS"
      elif [ $i -lt $n_cm ]; then
        [ $i -eq $ccur ] && sel=1 || sel=0
        line_commit $i $sel
        out=$out$_line
      fi
      out=$out$E'[K'
      r=$((r+1)); i=$((i+1))
    done
  fi

  if [ -n "$msg" ]; then
    help=$msg
  elif [ "$tab" = C ]; then
    # Thresholds are the string's own width plus the leading space.
    if [ $cols -ge 47 ]; then
      help=$'↑↓'' move   '$'⏎'' diff   o github   '$'←→'' tabs   q quit'
    else
      help=$'↑↓''  '$'⏎'' diff  o github  '$'←→'' tabs  q'
    fi
  elif [ $cols -ge 67 ]; then
    help=$'↑↓'' move   '$'⏎'' diff   e edit   '$'←→'' tabs   '$'␣'' stage   x discard   q quit'
  elif [ $cols -ge 43 ]; then
    help=$'↑↓''  '$'⏎'' diff  '$'←→'' tabs  '$'␣'' stage  x discard  q'
  else
    help=$'↑↓'' '$'⏎''diff '$'←→''tabs '$'␣''stage x·del q'
  fi
  clip "$help" $((cols - 1))
  out=$out$E"[${rows};1H"$C_DIM' '$_clip$RS$E'[K'
  printf '%s' "$out"
}

# ---------------------------------------------------------------- actions -----
open_diff() {
  local sec=$1 p=$2 code=$3 patch title
  if [ "$sec" = S ]; then
    patch=$(git -C "$repo" diff --cached -- "$p")
    title="${p##*/} (staged)"
  elif [ "$code" = U ]; then
    patch=$(git -C "$repo" diff --no-index -- /dev/null "$p" 2>/dev/null)
    title="${p##*/} (new)"
  else
    patch=$(git -C "$repo" diff -- "$p")
    title=${p##*/}
  fi
  if [ -z "$patch" ]; then msg="no diff to show for ${p##*/}"; return; fi
  send_patch "$title" "$patch"
}

# Hand a patch to cmux's diff viewer. Every call opens its own tab: closing the
# previous one right after opening the new one deadlocks cmux, because the close
# stops a URL scheme task while the diff stream queue is still delivering one
# (manaflow-ai/cmux#9648).
send_patch() {
  local title=$1 patch=$2 args out
  # --no-focus keeps the keyboard in this list, so you can keep arrowing through files.
  args=(- --title "$title" --cwd "$repo" --no-focus)
  [ -n "$ws_ref" ] && args=("${args[@]}" --workspace "$ws_ref")
  out=$(printf '%s\n' "$patch" | "$cmux_bin" diff "${args[@]}" 2>&1)
  if [ $? -ne 0 ]; then
    msg="cmux diff failed: $out"
    return
  fi
  msg="diff: $title"
}

# `git show` prints nothing for a merge commit, and this branch is full of them:
# --first-parent -m diffs against the first parent instead.
open_commit_diff() {
  local i=$1 sha=${cm_sha[$1]} patch title
  patch=$(git -C "$repo" show --first-parent -m --no-color "$sha" 2>/dev/null)
  if [ -z "$patch" ]; then msg="${sha:0:7} has no diff"; return; fi
  clip "${cm_msg[$i]}" 32
  title="${sha:0:7} $_clip"
  send_patch "$title" "$patch"
}

github_url() {
  local sha=$1 url
  url=$(git -C "$repo" remote get-url origin 2>/dev/null) || return 1
  case $url in
    git@github.com:*)        url=https://github.com/${url#git@github.com:} ;;
    ssh://git@github.com/*)  url=https://github.com/${url#ssh://git@github.com/} ;;
    https://github.com/*)    ;;
    *) return 1 ;;
  esac
  _url=${url%.git}/commit/$sha
}

open_commit_url() {
  local sha=${cm_sha[$1]}
  if [ -z "$(git -C "$repo" branch -r --contains "$sha" 2>/dev/null | head -1)" ]; then
    msg="${sha:0:7} not pushed yet"
    return
  fi
  if ! github_url "$sha"; then msg='origin is not a github remote'; return; fi
  if [ -n "$ws_ref" ]; then
    "$cmux_bin" open "$_url" --workspace "$ws_ref" --focus true >/dev/null 2>&1
  else
    "$cmux_bin" open "$_url" --focus true >/dev/null 2>&1
  fi
  msg="github: ${sha:0:7}"
}

# An IDE CLI takes ~170 ms to boot Electron and returns nothing we need, so it
# is detached instead of waited on.
open_in_ide() {
  local p=$1
  if [ -z "$ide_bin" ]; then msg='no IDE found - set CMUX_DOCK_IDE'; return; fi
  if [ ! -e "$repo/$p" ]; then msg="${p##*/} is no longer in the worktree"; return; fi
  ( "$ide_bin" "$repo/$p" >/dev/null 2>&1 & )
  msg="$ide_bin: ${p##*/}"
}

toggle_stage() {
  local sec=$1 p=$2
  if [ "$sec" = S ]; then
    git -C "$repo" restore --staged -- "$p" >/dev/null 2>&1 && msg="unstaged ${p##*/}" \
      || msg="unstage failed for ${p##*/}"
  else
    git -C "$repo" add -- "$p" >/dev/null 2>&1 && msg="staged ${p##*/}" \
      || msg="stage failed for ${p##*/}"
  fi
}

discard() {
  local sec=$1 p=$2 code=$3 ans
  msg="discard ${p##*/}? (y/N)"
  render
  IFS= read -rsn1 ans
  msg=''
  case $ans in y|Y) ;; *) msg='cancelled'; return ;; esac
  if [ "$sec" = S ]; then
    git -C "$repo" restore --staged --worktree -- "$p" >/dev/null 2>&1
  elif [ "$code" = U ]; then
    git -C "$repo" clean -f -q -- "$p" >/dev/null 2>&1
  else
    git -C "$repo" restore -- "$p" >/dev/null 2>&1
  fi
  [ $? -eq 0 ] && msg="discarded ${p##*/}" || msg="discard failed for ${p##*/}"
}

# ------------------------------------------------------------------ nav -------
# Each tab keeps its own cursor and scroll, so switching back lands where you left.
move() {
  local step=$1 i
  if [ "$tab" = F ]; then
    i=$cur
    while :; do
      i=$((i + step))
      [ $i -lt 0 ] && return
      [ $i -ge $n_rows ] && return
      [ "${row_kind[$i]}" = blank ] && continue
      cur=$i
      return
    done
  fi
  i=$((ccur + step))
  [ $i -lt 0 ] && return
  [ $i -ge $n_cm ] && return
  ccur=$i
}

clamp() {
  [ $cur -ge $n_rows ] && cur=$((n_rows - 1))
  [ $cur -lt 0 ] && cur=0
  if [ $n_rows -gt 0 ] && [ "${row_kind[$cur]}" = blank ]; then
    if [ $((cur + 1)) -lt $n_rows ]; then cur=$((cur + 1)); else cur=$((cur - 1)); fi
  fi
  [ $cur -lt $top ] && top=$cur
  [ $cur -ge $((top + lview)) ] && top=$((cur - lview + 1))
  [ $top -lt 0 ] && top=0

  [ $ccur -ge $n_cm ] && ccur=$((n_cm - 1))
  [ $ccur -lt 0 ] && ccur=0
  [ $ccur -lt $ctop ] && ctop=$ccur
  [ $ccur -ge $((ctop + lview)) ] && ctop=$((ccur - lview + 1))
  [ $ctop -gt $((n_cm - lview)) ] && ctop=$((n_cm - lview))
  [ $ctop -lt 0 ] && ctop=0
}

fold_at() {
  local sec=$1
  if [ "$sec" = S ]; then fold_s=$((1 - fold_s)); else fold_u=$((1 - fold_u)); fi
}

# ---------------------------------------------------------------- mouse ------
# SGR reports (mode 1006) come in as ESC [ < b ; x ; y M|m, already past the "<".
read_mouse() {
  local ch buf=''
  while :; do
    ch=''
    IFS= read -rsn1 -t 1 ch || return 1
    case $ch in
      M|m) mouse_final=$ch; break ;;
      *) buf=$buf$ch ;;
    esac
    [ ${#buf} -gt 16 ] && return 1
  done
  mouse_b=${buf%%;*}
  ch=${buf#*;}
  mouse_x=${ch%%;*}
  mouse_y=${ch#*;}
  case $mouse_b$mouse_x$mouse_y in ''|*[!0-9]*) return 1 ;; esac
  return 0
}

# bash 3.2 has no sub-second clock: no $EPOCHREALTIME, no fractional `read -t`,
# and BSD date has no %N. One perl fork costs ~11 ms, which is nothing on a click
# — the rule against subshells is about rendering, where they run 30 times a frame.
now_ms() {
  _now=$(perl -MTime::HiRes -e 'printf "%.0f", Time::HiRes::time()*1000' 2>/dev/null)
  case $_now in ''|*[!0-9]*) _now=0 ;; esac
}

# A click always selects; only a second one on the same row within DBL_MS opens.
# Clearing click_row after a hit stops a third click from opening again.
dbl_click() {
  local hit=$1
  now_ms
  if [ "$hit" = "$click_row" ] && [ $_now -gt 0 ] && [ $((_now - click_ms)) -le $DBL_MS ]; then
    click_row=''
    return 0
  fi
  click_row=$hit; click_ms=$_now
  return 1
}

handle_mouse() {
  local i
  [ "$mouse_final" = M ] || return 0            # act on press, ignore release
  case $mouse_b in
    64) move -1; move -1; move -1; return 0 ;;  # wheel up
    65) move 1; move 1; move 1; return 0 ;;     # wheel down
    0) ;;                                       # left button
    *) return 0 ;;
  esac
  if [ "$mouse_y" -eq 2 ]; then
    if [ "$mouse_x" -ge $tabf_x0 ] && [ "$mouse_x" -le $tabf_x1 ]; then tab=F
    elif [ "$mouse_x" -ge $tabc_x0 ] && [ "$mouse_x" -le $tabc_x1 ]; then tab=C
    fi
    return 0
  fi
  [ "$mouse_y" -lt 3 ] && return 0              # title line
  [ "$mouse_y" -ge "$rows" ] && return 0        # help bar
  if [ "$tab" = C ]; then
    i=$((ctop + mouse_y - 3))
    [ $i -ge $n_cm ] && return 0
    ccur=$i
    dbl_click "C:$i" && open_commit_diff $i
    return 0
  fi
  i=$((top + mouse_y - 3))
  [ $i -ge $n_rows ] && return 0
  [ "${row_kind[$i]}" = blank ] && return 0
  cur=$i
  if [ "${row_kind[$i]}" = head ]; then
    fold_at "${row_sec[$i]}"                # folding is instant and reversible: one click
    click_row=''
    return 0
  fi
  dbl_click "F:$i" && open_diff "${row_sec[$i]}" "${row_path[$i]}" "${row_code[$i]}"
  return 0
}

# ------------------------------------------------------------------ main ------
read_size() {
  local size
  size=$(stty size 2>/dev/null)
  case $size in
    ''|'0 0') rows=${LINES:-24}; cols=${COLUMNS:-80} ;;
    *) rows=${size%% *}; cols=${size##* } ;;
  esac
  [ "$rows" -lt 6 ] && rows=6
  [ "$cols" -lt 24 ] && cols=24
}

# 1000 = report button press/release, 1006 = SGR coordinates (no 223-column cap).
printf '%s' $E'[?1049h'$E'[?25l'$E'[?1000h'$E'[?1006h'
stty -echo 2>/dev/null
tty_in=0
[ -t 0 ] && tty_in=1

cur_target=''
repo=''
ws_ref=''
branch='-'
fold_s=0; fold_u=0
cur=0; top=0
tab=F; ccur=0; ctop=0
msg=''
winch=0
n_st=0; n_un=0; n_rows=0; n_cm=0
up_ahead=0; up_behind=0; up_kind=none
lview=21
tabf_x0=2; tabf_x1=8; tabc_x0=12; tabc_x1=18
click_row=''; click_ms=0
idle=0
need_scan=1
rows=24; cols=80
k=''; c1=''; c2=''
mouse_b=''; mouse_x=''; mouse_y=''; mouse_final=''
_line=''; _pad=''; _clip=''; _icon=''; _ccol=''; _date=''; _who=''; _whoc=''; _url=''; _now=0

while :; do
  # Scanning costs ~100 ms of git, more than the keyboard repeat interval: doing
  # it per keypress made a held arrow key queue up frames and keep scrolling long
  # after release. Moving costs a redraw only; the scan runs on the idle tick and
  # after the keys that change the repo.
  if [ $need_scan -eq 1 ]; then
    next_target=$(cat "$target_file" 2>/dev/null)
    if [ "$next_target" != "$cur_target" ]; then
      cur_target=$next_target
      ws_ref=${cur_target%%$'\t'*}
      repo=${cur_target#*$'\t'}
      fold_s=0; fold_u=0; cur=0; top=0; msg=''
      tab=F; ccur=0; ctop=0; click_row=''
    fi
    read_size
    winch=0

    if [ -z "$repo" ] || ! git -C "$repo" rev-parse --git-dir >/dev/null 2>&1; then
      printf '%s' $E'[2J'$E'[1;1H'"  $C_DIM"'Waiting for a git worktree'"$RS"
      k=''
      IFS= read -rsn1 -t 1 k || { [ $tty_in -eq 1 ] || exit 0; }
      case $k in q|Q) exit 0 ;; esac
      continue
    fi

    scan
    scan_commits
    need_scan=0
  fi
  build_rows                              # cheap, and folding changes the rows
  layout
  clamp
  render

  k=''
  IFS= read -rsn1 -t 1 k
  rc=$?
  # A failed read is a timeout on a terminal (bash 3.2 reports it as 1 there,
  # not as 128+SIGALRM) but end of input when stdin is a pipe or a file.
  if [ $rc -ne 0 ]; then
    [ $tty_in -eq 1 ] || exit 0
    idle=$((idle + 1))
    need_scan=1                           # idle tick, or a resize that cut the read short
    # The event stream is the fast path; this is the safety net if it dies.
    [ $((idle % 10)) -eq 0 ] && selected_target >"$target_file"
    continue
  fi
  msg=''

  key=$k
  if [ "$k" = "$E" ]; then
    c1=''; c2=''
    IFS= read -rsn1 -t 1 c1
    if [ "$c1" = '[' ]; then
      IFS= read -rsn1 -t 1 c2
      case $c2 in
        A) key=UP ;; B) key=DOWN ;; C) key=RIGHT ;; D) key=LEFT ;;
        '<') if read_mouse; then key=MOUSE; else key=ESC; fi ;;
        *) key=ESC ;;
      esac
    else
      key=ESC
    fi
  fi

  case $key in
    MOUSE) handle_mouse ;;
    UP|k) move -1 ;;
    DOWN|j) move 1 ;;
    ''|$'\r')
      if [ "$tab" = C ]; then
        [ $n_cm -gt 0 ] && open_commit_diff $ccur
        continue
      fi
      [ $n_rows -eq 0 ] && continue
      if [ "${row_kind[$cur]}" = head ]; then
        fold_at "${row_sec[$cur]}"
      else
        open_diff "${row_sec[$cur]}" "${row_path[$cur]}" "${row_code[$cur]}"
      fi
      ;;
    o|O)
      [ "$tab" = C ] && [ $n_cm -gt 0 ] && open_commit_url $ccur
      ;;
    e|E)
      [ "$tab" = C ] && continue
      [ $n_rows -eq 0 ] && continue
      [ "${row_kind[$cur]}" = file ] && open_in_ide "${row_path[$cur]}"
      ;;
    LEFT) tab=F ;;
    RIGHT) tab=C ;;
    $'\t') [ "$tab" = F ] && tab=C || tab=F ;;
    ' ')
      [ "$tab" = C ] && continue
      [ $n_rows -eq 0 ] && continue
      [ "${row_kind[$cur]}" = file ] && { toggle_stage "${row_sec[$cur]}" "${row_path[$cur]}"; need_scan=1; }
      ;;
    x|X)
      [ "$tab" = C ] && continue
      [ $n_rows -eq 0 ] && continue
      [ "${row_kind[$cur]}" = file ] && { discard "${row_sec[$cur]}" "${row_path[$cur]}" "${row_code[$cur]}"; need_scan=1; }
      ;;
    g) if [ "$tab" = F ]; then cur=0; else ccur=0; fi ;;
    G) if [ "$tab" = F ]; then cur=$((n_rows - 1)); else ccur=$((n_cm - 1)); fi ;;
    r|R) msg='reloaded'; need_scan=1 ;;
    q|Q|ESC) exit 0 ;;
  esac
done
