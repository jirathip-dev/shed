use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use shed_core::runner::sync::run_timeout;

use crate::error::CloudError;

const GIT_LIMIT: Duration = Duration::from_mins(2);

const KEPT: &str = "refs/shed-cloud/";
const UNSAVED: &str = "refs/shed-cloud/unsaved";

pub(crate) const VM_MARK: &str = "SHED_VM";

/// The ref that keeps `head` in the local repository until the branch holds it.
#[must_use]
pub fn kept(head: &str) -> String {
    format!("{KEPT}{head}")
}

fn moved() -> CloudError {
    CloudError::Other("the local worktree moved independently".to_owned())
}

/// The root of the git worktree that holds the folder `at`, and `at`'s path inside it (empty at the root).
pub fn locate(at: &Path) -> Result<(PathBuf, String), CloudError> {
    let ask = |what| {
        let mut said = Tree(at).raw(&["rev-parse", what])?;
        said.pop_if(|b| *b == b'\n');
        Ok::<_, CloudError>(PathBuf::from(OsString::from_vec(said)))
    };
    let (root, inside) = (ask("--show-toplevel")?, ask("--show-prefix")?);
    Ok((root, path_str(&inside)?.to_owned()))
}

/// Local git worktree helper for `git` workspace mode (hooks disabled, fsck enabled); its path is the worktree's root, as [`locate`] gives it.
pub struct Tree<'a>(pub &'a Path);

impl Tree<'_> {
    pub(crate) fn git(&self, args: &[&str]) -> Result<String, CloudError> {
        let said = self.raw(args)?;
        Ok(String::from_utf8_lossy(&said).trim().to_owned())
    }

    pub(crate) fn paths(&self, args: &[&str]) -> Result<BTreeSet<PathBuf>, CloudError> {
        let said = self.raw(args)?;
        let names = said.split(|b| *b == 0).filter(|name| !name.is_empty());
        Ok(names
            .map(|name| OsString::from_vec(name.to_vec()).into())
            .collect())
    }

    pub(crate) fn raw(&self, args: &[&str]) -> Result<Vec<u8>, CloudError> {
        let what = format!("git {}", args.first().copied().unwrap_or_default());
        let mut full = vec![
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "fetch.fsckObjects=true",
        ];
        full.extend_from_slice(args);
        let out = run_timeout(
            "git",
            &full,
            Some(self.0),
            &[("GIT_TERMINAL_PROMPT", "0")],
            GIT_LIMIT,
        )
        .map_err(|e| CloudError::CommandFailed {
            command: what.clone(),
            message: e.to_string(),
        })?;
        if !out.status.success() {
            return Err(CloudError::CommandFailed {
                command: what,
                message: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            });
        }
        Ok(out.stdout)
    }

    pub fn head(&self) -> Result<String, CloudError> {
        self.git(&["rev-parse", "HEAD"])
    }

    pub fn branch(&self) -> Result<String, CloudError> {
        let branch = self.git(&["branch", "--show-current"])?;
        if branch.is_empty() {
            return Err(CloudError::Other(
                "the worktree is on a detached HEAD, not a branch".to_owned(),
            ));
        }
        Ok(branch)
    }

    pub fn author(&self) -> Result<(String, String), CloudError> {
        let name = self.git(&["config", "user.name"])?;
        let email = self.git(&["config", "user.email"])?;
        if name.is_empty() || email.is_empty() {
            return Err(CloudError::Other(
                "git user.name and user.email must be set".to_owned(),
            ));
        }
        Ok((name, email))
    }

    pub fn ensure_clean(&self) -> Result<(), CloudError> {
        let changed = self.git(&["status", "--porcelain", "--untracked-files=no"])?;
        if !changed.is_empty() {
            return Err(CloudError::DirtyWorktree);
        }
        Ok(())
    }

    /// The full name of the ref `asked` for, unless it is what `HEAD` brings already.
    pub fn upstream(&self, asked: Option<&str>) -> Result<Option<String>, CloudError> {
        let Some(asked) = asked.filter(|u| !u.is_empty() && *u != "HEAD") else {
            return Ok(None);
        };
        let full = ["rev-parse", "--verify", "-q", "--symbolic-full-name", asked];
        let full = if asked.starts_with('-') {
            String::new()
        } else {
            self.git(&full).unwrap_or_default()
        };
        if !full.starts_with("refs/") {
            let why = format!("upstream {asked} is no branch, tag or other ref of the worktree");
            return Err(CloudError::Other(why));
        }
        let own = format!("refs/heads/{}", self.branch()?);
        Ok(Some(full).filter(|f| *f != own))
    }

    pub fn pack(&self, to: &Path, upstream: Option<&str>) -> Result<(), CloudError> {
        let mut args = vec!["bundle", "create", "-q", path_str(to)?, "HEAD"];
        args.extend(upstream);
        self.git(&args).map(drop)
    }

    /// Whether the branch already holds `commit`.
    #[must_use]
    pub fn has(&self, commit: &str) -> bool {
        self.follows(commit, "HEAD")
    }

    /// Fetches the bundle's `head` into the ref that keeps it, whatever state the worktree is in.
    pub fn keep(&self, from: &Path, head: &str) -> Result<(), CloudError> {
        self.keep_from(from, "HEAD", head)
    }

    pub(crate) fn keep_unsaved(&self, from: &Path, commit: &str) -> Result<(), CloudError> {
        self.keep_from(from, UNSAVED, commit)
    }

    fn keep_from(&self, from: &Path, name: &str, head: &str) -> Result<(), CloudError> {
        let spec = format!("+{name}:{}", kept(head));
        self.git(&[
            "fetch",
            "-q",
            "--no-tags",
            "--no-write-fetch-head",
            path_str(from)?,
            &spec,
        ])?;
        if !self.keeps(head) {
            return Err(CloudError::Other(
                "copied commits do not match the VM's".to_owned(),
            ));
        }
        Ok(())
    }

    /// Whether `head` is kept already.
    #[must_use]
    pub fn keeps(&self, head: &str) -> bool {
        self.git(&["rev-parse", "-q", "--verify", &kept(head)])
            .is_ok_and(|at| at == head)
    }

    /// Waits for the lock that lets one sync at a time move the worktree's branch.
    pub fn alone(&self) -> Result<File, CloudError> {
        let root = File::open(self.0)?;
        root.lock()?;
        Ok(root)
    }

    /// Moves a clean branch that is still at `at` to the kept `head`, which must fast-forward from `base`.
    pub fn forward(&self, at: &str, base: &str, head: &str) -> Result<(), CloudError> {
        self.ensure_at(at)?;
        self.ensure_clean()?;
        if !self.follows(base, head) {
            let why = "VM branch does not fast-forward from the sent commit";
            return Err(CloudError::Other(why.to_owned()));
        }
        self.ensure_free(head)?;
        if self.follows(at, head) {
            let ahead = ["merge", "-q", "--ff-only", "--no-overwrite-ignore", head];
            return self.git(&ahead).map(drop);
        }
        self.ensure_at(at)?;
        self.git(&["reset", "-q", "--keep", head])?;
        let left = self.git(&["rev-parse", "ORIG_HEAD"])?;
        if left != at {
            self.git(&["reset", "-q", "--keep", &left])?;
            return Err(moved());
        }
        Ok(())
    }

    fn ensure_at(&self, at: &str) -> Result<(), CloudError> {
        if self.head()? != at {
            return Err(moved());
        }
        Ok(())
    }

    pub(crate) fn follows(&self, base: &str, head: &str) -> bool {
        self.git(&["merge-base", "--is-ancestor", base, head])
            .is_ok()
    }

    fn ensure_free(&self, head: &str) -> Result<(), CloudError> {
        let changed = |kind| {
            let kind = format!("--diff-filter={kind}");
            let args = [
                "diff",
                "--no-renames",
                "--name-only",
                "-z",
                &kind,
                "HEAD",
                head,
            ];
            self.paths(&args)
        };
        let (added, removed) = (changed("A")?, changed("D")?);
        for path in &added {
            if let Some(taken) = self.taken(path, &removed)? {
                return Err(CloudError::Other(format!(
                    "{} is in the way, a local file git does not track",
                    taken.display()
                )));
            }
        }
        Ok(())
    }

    fn taken(
        &self,
        path: &Path,
        removed: &BTreeSet<PathBuf>,
    ) -> Result<Option<PathBuf>, CloudError> {
        let mut at = PathBuf::new();
        for part in path.components() {
            at.push(part);
            match fs::symlink_metadata(self.0.join(&at)) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
                Ok(m) if m.is_dir() => {}
                Ok(_) if removed.contains(&at) => return Ok(None),
                Ok(_) => return Ok(Some(at)),
            }
        }
        let inside = format!(":(literal){}", path_str(path)?);
        let mut left = self.paths(&["ls-files", "-z", "--others", "--", &inside])?;
        Ok(left.pop_first())
    }

    /// Drops the kept refs whose commits the branch holds.
    pub fn drop_merged(&self) -> Result<(), CloudError> {
        let format = "--format=%(refname)";
        let merged = self.git(&["for-each-ref", "--merged=HEAD", format, KEPT])?;
        for name in merged.lines() {
            self.git(&["update-ref", "-d", name])?;
        }
        Ok(())
    }

    pub fn commits(&self, base: &str) -> Result<usize, CloudError> {
        let range = format!("{base}..HEAD");
        self.git(&["rev-list", "--count", &range])?
            .parse()
            .map_err(|e| CloudError::Other(format!("parsing commit count: {e}")))
    }

    /// Writes `text` to a plain relative `file` inside the worktree, rejecting `..`, absolute paths, and symlink escapes.
    pub fn place(&self, file: &str, text: &str) -> Result<(), CloudError> {
        let path = Path::new(file);
        let plain =
            !file.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return Err(CloudError::UnsafePath(file.to_owned()));
        }
        let mut at: PathBuf = self.0.into();
        for part in path.components() {
            at.push(part);
            if fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(CloudError::UnsafePath(file.to_owned()));
            }
        }
        if let Some(parent) = at.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&at, text)?;
        Ok(())
    }
}

/// Builds the VM pre-flight script verifying zero host credentials exist on the machine.
#[must_use]
pub fn prepare_script(extra_checks: &[&str], forbid_paths: &[String]) -> String {
    let mut script = String::from(
        "set -eu\n\
         refuse() { echo \"this machine has $1\"; exit 1; }\n\
         ! gh auth status >/dev/null 2>&1 || refuse \"a GitHub login\"\n\
         for file in ~/.ssh/id_*; do [ ! -e \"$file\" ] || refuse \"a login file: $file\"; done\n",
    );
    for check in extra_checks {
        writeln!(script, "{check}").ok();
    }
    for rel in forbid_paths {
        let expanded = rel.strip_prefix("~/").unwrap_or(rel);
        let q = quote(expanded);
        writeln!(
            script,
            "[ ! -e \"$HOME/\"{} ] || refuse \"a login file: ~/{}\"",
            q,
            expanded.replace('"', "")
        )
        .ok();
    }
    script
}

/// Builds the remote shell script that unpacks `~/code.bundle` into `~/repo` with zero git remotes; `upstream` keeps the full name [`Tree::upstream`] gave it.
pub fn unpack_script(
    tree: &Tree<'_>,
    base: &str,
    upstream: Option<&str>,
) -> Result<String, CloudError> {
    let (name, email) = tree.author()?;
    let branch = tree.branch()?;
    let mut s = String::from("set -e\ngit init -q ~/repo\ncd ~/repo\n");
    writeln!(
        s,
        "git fetch -q ~/code.bundle HEAD\n\
         git checkout -q -b {} FETCH_HEAD\n\
         [ \"$(git rev-parse HEAD)\" = {} ]",
        quote(&branch),
        quote(base),
    )
    .ok();
    if let Some(up) = upstream {
        let spec = quote(&format!("{up}:{up}"));
        writeln!(s, "git fetch -q ~/code.bundle {spec}").ok();
    }
    writeln!(
        s,
        "rm -f ~/code.bundle\n\
         git config user.name {}\n\
         git config user.email {}",
        quote(&name),
        quote(&email),
    )
    .ok();
    Ok(s)
}

const FREEZE: &str = r#"set -e
set -o pipefail
export LC_ALL=C
exec 2>&1
listed() {
  [ ! -d /proc/self ] || ls -l /proc/[0-9]*/cwd 2>/dev/null || true
  ps axeww -o pid= -o ppid= -o stat= -o command=
}
running() {
  listed | VM="$VM_MARK=$HOME" REPO="$(cd ~/repo 2>/dev/null && pwd -P)" SELF=$$ awk '
    /^l/ {
      if (!match($0, /\/proc\/[0-9]+\/cwd -> /)) next
      split(substr($0, RSTART), part, "/")
      at = substr($0, RSTART + RLENGTH) "/"
      if (ENVIRON["REPO"] != "" && index(at, ENVIRON["REPO"] "/") == 1) inside[part[3]]
      next
    }
    { up[$1] = $2; stat[$1] = $3 }
    index($0 " ", " " ENVIRON["VM"] " ") { agent[$1] }
    END {
      for (pid = ENVIRON["SELF"]; pid in up && !(pid in own); pid = up[pid]) own[pid]
      for (pid in inside) if (pid in up && !(pid in own)) agent[pid]
      do {
        more = 0
        for (pid in up) if (!(pid in agent) && !(pid in own) && up[pid] in agent) { agent[pid]; more = 1 }
      } while (more)
      for (pid in agent) if (stat[pid] !~ /^[TtXZ]/) print pid
    }'
}
freeze() {
  local agent
  for _ in 1 2 3 4 5; do
    agent=$(running) || { echo "the machine's processes could not be listed"; return 1; }
    [ -n "$agent" ] || return 0
    kill -STOP $agent 2>/dev/null || true
    sleep 0.2
  done
  echo "the agent could not be frozen, process" $agent "still runs"
  return 1
}
"#;

const UNSAVED_STEPS: &str = r#"missed=$(freeze) || [ -n "$missed" ]
work=$HOME/.shed-unsaved
tab=$'\t'
line_end=$'\n'
miss() { missed="${missed:+$missed; }$1"; }
plain=(-c core.hooksPath=/dev/null -c core.fsmonitor=false -c core.untrackedCache=false
  -c core.sparseCheckout=false -c core.quotePath=true -c core.ignoreStat=false)
git() { command git "${plain[@]}" "$@"; }
from_here() {
  local optional=
  case $path in ':(optional)'*) optional=':(optional)' path=${path#':(optional)'} ;; esac
  case $path in '' | [/~]* | '%(prefix)/'*) ;; *) path=$PWD/$path ;; esac
  path=$optional$path
}
core_settings() {
  local entry key path
  while IFS= read -r -d '' entry; do
    key=${entry%%"$line_end"*}
    case $key in core.*) ;; *) continue ;; esac
    if [ "$key" != "$entry" ]; then
      path=${entry#*"$line_end"}
      [ "$key" != core.excludesfile ] || from_here
      key="$key=$path"
    fi
    settings+=(-c "$key")
  done
}
exact() {
  local index=$1 top=$2
  shift 2
  GIT_DIR="$work/git" GIT_WORK_TREE="$top" GIT_INDEX_FILE="$work/$index" \
    GIT_OBJECT_DIRECTORY="$own/objects" GIT_ATTR_NOSYSTEM=1 \
    GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null command git "${settings[@]}" "${plain[@]}" \
    -c core.fileMode=true -c core.symlinks=true -c core.attributesFile=/dev/null \
    -c core.autocrlf=false -c core.eol=lf -c core.safecrlf=false "$@"
}
convert() {
  case $1 in
    never) echo '* -text -ident -filter !working-tree-encoding' ;;
    built-in) echo '* -filter' ;;
  esac > "$work/git/info/attributes"
}
changed() { git diff-tree -r --name-only "$1" "$2" | sort; }

staged_tree() {
  local entry file last='' sha stage
  export GIT_INDEX_FILE="$work/staged"
  cp "$own/index" "$work/staged" && git ls-files -s -z > "$work/entries" || return 1
  while IFS= read -r -d '' entry; do
    case $entry in *" 0$tab"*) continue ;; esac
    file=${entry#*"$tab"}
    read -r _ sha stage <<< "${entry%%"$tab"*}"
    [ "$file" = "$last" ] || printf '0 %s\t%s\0' "$sha" "$file" >> "$work/conflicts"
    [ "$stage" != 2 ] || printf '%s\0' "${entry/" 2$tab"/ 0$tab}" >> "$work/conflicts"
    last=$file
  done < "$work/entries"
  if [ -f "$work/conflicts" ]; then
    git update-index -z --index-info < "$work/conflicts" && git ls-files -s -z > "$work/entries" || return 1
  fi
  if [ "$sparse" = true ]; then
    git ls-files -v -z > "$work/flags" || return 1
    while IFS= read -r -d '' entry; do
      case $entry in [Ss]\ *) printf '%s\0' "${entry#* }" >> "$work/skipped" ;; esac
    done < "$work/flags"
  fi
  git write-tree
}
absent() {
  local file
  while IFS= read -r -d '' file; do
    [ -e "$file" ] || [ -L "$file" ] || printf '%s\0' "$file"
  done
}
start_over() {
  [ ! -f "$work/all" ] || rm "$work/all"
  exact all "$PWD" update-index -z --index-info < "$work/entries"
  if [ "$sparse" = true ]; then
    absent < "$work/skipped" | exact all "$PWD" update-index -z --skip-worktree --stdin
  fi
}
take() {
  local failed=
  if [ -n "$no_new" ] || [ ${#shut[@]} != 0 ]; then
    exact all "$PWD" add -u --ignore-errors || failed=1
  fi
  if [ -z "$no_new" ]; then
    exact all "$PWD" add -A --ignore-errors --no-warn-embedded-repo -- . "${shut[@]}" || failed=1
  fi
  [ -z "$failed" ] || echo "git add failed"
}
is_shut() {
  local one
  for one in "${shut[@]}"; do [ "$one" != "$1" ] || return 0; done
  return 1
}
leave_out() {
  local folder=":(top,exclude,literal)${1%/.gitignore}"
  case $1 in
    /*) no_new=1 ;;
    */.gitignore) is_shut "$folder" || shut+=("$folder") ;;
    *) no_new=1 ;;
  esac
}
look_through() {
  local line path why cannot="^warning: unable to access '(.*)': ([^']*)\$"
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    if [[ $line =~ $cannot ]]; then
      path=${BASH_REMATCH[1]} why=${BASH_REMATCH[2]}
      case $path in
        /*) ;;
        .gitattributes | */.gitattributes) continue ;;
        .gitignore | */.gitignore) [ "$why" != "Too many levels of symbolic links" ] || continue ;;
      esac
      leave_out "$path"
      [ "$path" != "$work/git/info/exclude" ] || path=.git/info/exclude
      line="the ignore rules of $path, so new files they may cover are left out: $why"
    else
      case $line in
        "warning: could not open directory '"*) ;;
        "warning: "*) no_new=1 ;;
      esac
    fi
    unread=${unread:-$line}
  done
}
keep_reversible() {
  local tidy
  [ -n "$(exact all "$PWD" ls-files -- ':(glob)**/.gitattributes')" ] || return 0
  cp "$work/all" "$work/tidy"
  convert built-in
  exact tidy "$PWD" add --renormalize --ignore-errors . > /dev/null 2>&1 || true
  tidy=$(exact tidy "$PWD" write-tree)
  if [ "$tidy" != "$tree" ]; then
    mkdir "$work/out"
    git diff-tree -r -z --name-only "$tree" "$tidy" > "$work/names"
    exact tidy "$PWD" checkout-index -q -z --stdin --prefix="$work/out/" < "$work/names" || true
    convert never
    exact reread "$work/out" update-index -z --add --remove --stdin < "$work/names"
    {
      git diff-tree -r --name-only "$staged" "$tree"
      exact reread "$work/out" ls-files -s
      git diff-tree -r "$tree" "$tidy"
    } | awk -F '\t' '
      NF == 1 { new[$1]; next }
      !/^:/ { split($1, had, " "); out[$2] = had[2]; next }
      { split($1, was, " "); if ($2 in new && out[$2] == was[3]) print was[2] " " was[4] "\t" $2 }
    ' | exact all "$PWD" update-index --index-info
    tree=$(exact all "$PWD" write-tree)
  fi
}

cd ~/repo
[ ! -e "$work" ] || rm -rf "$work"
mkdir -p "$work/git/objects" "$work/git/refs" "$work/git/info"
at=$(git show -s --no-show-signature --format='%H%n%T%n%ct' HEAD)
{ read -r head; read -r was; read -r made; } <<< "$at"
own=.git
[ -d .git ] || own=$(git rev-parse --absolute-git-dir)
case $own in /*) ;; *) own=$PWD/$own ;; esac
sparse=
[ ! -e "$own/info/sparse-checkout" ] || sparse=$(command git config --type=bool core.sparseCheckout) || sparse=
settings=()
command git config --list -z > "$work/settings"
core_settings < "$work/settings"
echo 'ref: refs/heads/none' > "$work/git/HEAD"
[ ${#head} = 40 ] ||
  printf '[core]\nrepositoryFormatVersion = 1\n[extensions]\nobjectFormat = sha256\n' > "$work/git/config"
ln -s "$own/info/exclude" "$work/git/info/exclude"
convert never
: > "$work/skipped"
if ! staged=$(staged_tree 2> "$work/why"); then
  miss "staged versions could not be recovered: $(tail -n 1 "$work/why")"
  staged=$was
  rm -f "$work/staged" "$work/staged.lock"
  GIT_INDEX_FILE="$work/staged" git read-tree "$was"
  GIT_INDEX_FILE="$work/staged" git ls-files -s -z > "$work/entries"
  GIT_INDEX_FILE="$work/staged" git ls-files -z > "$work/skipped"
fi

shut=() no_new='' unread=''
while :; do
  rules="$no_new ${#shut[@]}"
  start_over
  take > "$work/said" 2>&1
  look_through < "$work/said"
  [ "$rules" != "$no_new ${#shut[@]}" ] || break
done
[ -z "$unread" ] || miss "not every file could be read: $unread"
tree=$(exact all "$PWD" write-tree)
[ "$tree" = "$staged" ] || keep_reversible
apart=
if [ "$staged" != "$tree" ] && [ "$staged" != "$was" ]; then
  changed "$was" "$staged" > "$work/apart"
  apart=$(changed "$staged" "$tree" | comm -12 "$work/apart" -)
fi
if [ -z "$apart" ] && [ "$tree" = "$was" ]; then
  echo "$head clean $missed"
  exit 0
fi
export GIT_AUTHOR_DATE="$made +0000"
export GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
set -- -p "$head"
if [ -n "$apart" ]; then
  index=$(git commit-tree -p "$head" -m "$MESSAGE (as staged)" "$staged")
  set -- "$@" -p "$index"
fi
commit=$(git commit-tree "$@" -m "$MESSAGE" "$tree")
if [[ " $KEPT " != *" $commit "* ]]; then
  git update-ref "$REF" "$commit"
  git bundle create -q ~/back.bundle "$BASE..$REF"
fi
echo "$head $commit $missed"
"#;

pub(crate) fn freeze_script() -> String {
    format!("VM_MARK={VM_MARK}\n{FREEZE}freeze\n")
}

pub(crate) fn unsaved_script(base: &str, message: &str, kept: &[String]) -> String {
    let (message, base, kept) = (quote(message), quote(base), quote(&kept.join(" ")));
    format!(
        "VM_MARK={VM_MARK} REF={UNSAVED} MESSAGE={message} BASE={base} KEPT={kept}\n{FREEZE}{UNSAVED_STEPS}"
    )
}

pub(crate) struct Look {
    pub head: String,
    pub unsaved: Option<String>,
    pub missed: Option<String>,
}

impl Look {
    pub(crate) fn read(said: &str) -> Option<Self> {
        let mut words = said.lines().last()?.splitn(3, ' ');
        let head = words.next().filter(|w| is_commit(w))?.to_owned();
        let unsaved = match words.next()?.trim_end() {
            "clean" => None,
            commit if is_commit(commit) => Some(commit.to_owned()),
            _ => return None,
        };
        let missed = words.next().unwrap_or_default().trim();
        Some(Self {
            head,
            unsaved,
            missed: (!missed.is_empty()).then(|| missed.to_owned()),
        })
    }
}

pub fn path_str(path: &Path) -> Result<&str, CloudError> {
    path.to_str()
        .ok_or_else(|| CloudError::Other("path is not valid UTF-8".to_owned()))
}

#[must_use]
pub fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[must_use]
pub fn is_commit(word: &str) -> bool {
    word.len() >= 40 && word.bytes().all(|b| b.is_ascii_hexdigit())
}
