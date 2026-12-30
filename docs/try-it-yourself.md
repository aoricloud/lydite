# Try it yourself: a proof that passes, then one that fails

Lydite replays your proof command itself, and does not take work that fails it. See both cases on a toy project, on
your machine, with no account, no agent and nothing to pay. `lydite rehearse` plays a plan with work that is already
written, in a commit you name, in place of an agent's.

## 1. Install

You need Linux on x86-64, not WSL2. We tried this on Debian 13 only; on Ubuntu 24.04 and later, first read the [sandbox
runtime](https://github.com/anthropics/sandbox-runtime)'s note on AppArmor and user namespaces. On Debian 13, the tools:

```bash
sudo apt update && sudo apt install git curl nodejs npm bubblewrap socat ripgrep &&
sudo npm install -g @anthropic-ai/sandbox-runtime@0.0.78
```

The sandbox, `srt`, is pinned (later versions need Node 22) and global (it closes your home folder). Then paste the
first install block of the [README](../README.md), the one with `curl`. It stops if the file is not intact, and does not
check where the file comes from: `gh attestation verify` does, with `gh` 2.67 or later, logged in. The block ends with
`lydite doctor`, which says `not ready` without `gh` and Claude Code: expected here. Stay in this terminal.

## 2. Make the toy project

A shop basket, and a check that fails until `total.sh` says what the basket costs. Two branches hold the work, one good
and one broken. In the plan, `objectif` is the objective, `tache` a task, `fichiers` the files it may change, and
`preuve` a proof. The plan's own proof must already pass before the work; the task's proof must pass after it.

```bash
sh -e <<'TOY' && cd ./basket
mkdir basket; cd ./basket; git init -q -b main
git config user.name You; git config user.email you@example.com; git config commit.gpgsign false

# What the project has: a basket (item, quantity, price), and a check that fails until total.sh is right.
printf '%s\n' 'bread 2 3' 'milk 1 2' 'apples 4 1' > basket.txt
cat > check.sh <<'EOF'
[ -f total.sh ] || { echo "total.sh does not exist"; exit 1; }
said=$(sh total.sh)
[ "$said" = 12 ] || { echo "the basket costs 12, total.sh says $said"; exit 1; }
EOF
git add .; git commit -q -m "A basket and its check"

# The good work, on a branch: quantity times price.
git switch -q -c good
echo 'while read item n price; do sum=$((sum + n * price)); done < basket.txt; echo $sum' > total.sh
git add .; git commit -q -m "Good total"

# The broken work, on another branch: it forgets the quantity.
git switch -q -c broken main
echo 'while read item n price; do sum=$((sum + price)); done < basket.txt; echo $sum' > total.sh
git add .; git commit -q -m "Broken total"

# Back to the project before the work, and the plan, next to it.
git switch -q main
cat > ../basket.plan <<'EOF'
plan 1
objectif : Print what the basket costs
preuve : test -s basket.txt

tache total
preuve : sh check.sh
fichiers : total.sh
    Write total.sh: it prints what the whole basket costs.
EOF
TOY
```

It prints nothing and leaves you in `basket`. Now accept a profile, which says what agents and proofs may use. The
built-in one, `claude`, requires the wall, a sandbox around agents' commands and around proofs (on this page, `srt`
around the proof). It opens no network domain, and closes your home folder except what the work needs: its own copy and
temporary folder, the project's `.git` (read-only) and the `lydite` program. Then ask what is missing:

```bash
lydite accept claude
lydite doctor claude
```

```text
[…]
ok git: git version <version>
[…]
ok srt: 0.0.78
[…]
ok profile: claude accepted, ready to launch here, wall checked
not ready: 3 missing
```

`[…]` is a cut; `<version>`, `<n>`, `<id>` and `<commit>` stand for what can differ on your machine or from one run to
the next. The 3 missing are `gh`, Claude Code and its login, which this page does not use: only the `git`, `srt` and
`profile` lines matter here. With none missing, the last line is `ready`.

## 3. The proof passes, then fails

```bash
lydite rehearse claude --plan ../basket.plan --reference good
```

```text
plan ../basket.plan (sha256 ca680c8f09059c7c49a358a68c2b5b0b5b7d448491b55be48b22983da366ed74) · profile claude
rehearsal-<id> · base <commit> · reference <commit>
base: the plan's proof is green (<n> s)
total: its proof is red before the task:
  total.sh does not exist
total: its proof is green (<n> s)
total: merged, the plan's proof is green and so is 1 other proof (<n> s)
1 of 1 tasks pass
```

Lydite merges on a temporary branch, removed at the end: your `main` does not change. The broken work starts alike:

```bash
lydite rehearse claude --plan ../basket.plan --reference broken
```

```text
[…]
total: red: vérification « sh check.sh » rouge (exit status: 1) :
the basket costs 12, total.sh says 6
0 of 1 tasks pass
```

One line is still in French: `vérification « sh check.sh » rouge` means "check `sh check.sh`: red". Under it is what the
check printed. To try your own work, commit another `total.sh` on a new branch from `main`, run `git switch main`, and
pass that branch to `--reference`. To remove the toy, once, from inside `basket` (Lydite, its archive and `srt` stay):

```bash
cd .. && rm -rf basket basket.plan
```

## 4. The same failure in a whole wave

To read only: a real wave (one launch: agents do the tasks, then one pull request at most) needs the accounts. The lines
come from the real program, with stand-ins around it. The agent (profile `stand-in`) is a script that writes the broken
`total.sh` and says its proof is green; `gh` is a script too, the GitHub repository a local folder; there is no wall.

```text
$ lydite launch stand-in --plan ../basket.plan --pr main
set aside: main-<id>-1 (total)
vérification « sh check.sh » rouge (exit status: 1) :
the basket costs 12, total.sh says 6

wave branch: lydite/vague-<id>
lydite : 8004 forge.rien_a_pousser
  rule: The wave's branch has at least one more commit than its base; otherwise nothing is pushed.
  seen: the wave branch stayed on its base <commit>: no task is assembled in it
  fix: Nothing is pushed or opened: retry the tasks in a new wave.
$ lydite status
Print what the basket costs
branch: lydite/vague-<id> · proof: test -s basket.txt
main-<id>-1 total : set aside: the basket costs 12, total.sh says 6 · wall inactive (observed)
refused (8004): The wave's branch has at least one more commit than its base; otherwise nothing is pushed.
Cost: unknown · 2 hands, 1 retry, 1 set aside · <n> s
Tokens: unknown
Effort: hand: Claude Code's default
```

Lydite 0.5.3 does not print the `Tokens:` line.

An agent is a *hand*, in French `main`: `main-<id>-1` is not the branch. The proof is red, so a second hand retries,
with the error; red again, the task is set aside. `launch` does not show the retry; `status` does. Then refusal 8004,
`rien_a_pousser` ("nothing to push"): no branch is pushed, no pull request opened.

## 5. A mistake of one word

A second example, to read only: its files are not published here. A short Python program rounds amounts, and a Rust one
replaces it. The proof gives both the same 46 inputs and compares the answers. With `round_ties_even()`, all 46 are the
same, and Lydite takes the work. With `round()`, one word away, it does not:

```text
[…]
port: red: vérification « cargo build --quiet && python3 -B compare.py » rouge (exit status: 1) :
[…]
'2.5': old '2' (exit 0), new '3' (exit 0)
[…]
the new program gives another answer on 7 of 46 inputs
0 of 1 tasks pass
```

The proof is worth what its inputs are worth: on `1e30`, not among the 46, the version Lydite took is wrong too.

## When your proof fails

- **Read** the lines under `set aside` (`red:` in a rehearsal): the end of what your proof printed. After a wave,
  `lydite status` shows only the last one, so end your proof on a line that says what it wanted and what it got. If it
  fails after the merge, the task is `refused` instead (7008), and `launch` puts what it printed on one line.
- **Replay it** where the work is: after a wave, `~/.local/state/lydite/bacs/main-<id>-<k>` (the default place) keeps
  the files of a task set aside, `<k>` being its place in the plan. No wall holds what you run there yourself.
- **If the work is wrong**, say in the task what was missed, and launch again. **If the proof is wrong**, correct it
  first: Lydite starts nothing when the plan's proof is already red before the work (6022).
- **If it passes in your terminal and not in Lydite**, look first at what a fresh copy of your commit lacks (files not
  committed, or ignored; with `--pr`, commits not pushed), then at the wall: in a [profile](../README.md#try-it) of your
  own, `lecture` names what your proof may read in your home folder, and `reseau` the domains it may reach.
- **With `--pr`**, nothing is pushed if no task passed (8004, or 7025 *(not in 0.5.3)* when the API refused the key
  or the login of a hand); otherwise the pull request carries only the tasks that
  passed, unless something stops it, such as a review, a publishing rule, a failed push or `gh` failing to open it. If
  its CI is red, Lydite has it corrected once at most, and not when a task is marked critical (8011) or the base has
  moved (8009); still red, it stays open.

## What was checked

At every pull request, a test plays the commands of parts 2 to 4 on Linux, with stand-ins for `srt`, `gh`, the agent and
the GitHub repository, and compares the lines shown there with what Lydite prints. On 27 December 2026 we also ran parts
1 to 3 (with `apt-get -y`) on a Debian 13.7 virtual machine with no Git, Node, `gh` or Claude Code, with the released
0.5.3 and the real wall, and got the lines shown. Part 5 ran the day before, on Debian 13, under our own profile.
