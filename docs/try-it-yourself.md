# Try it yourself: a proof that passes, then one that fails

Lydite replays your proof command itself, and does not take work that fails it. See both cases on a toy project, on
your machine, with no account, no agent and nothing to pay. `lydite rehearse` plays a plan with work that is already
written, in a commit you name, in place of an agent's.

## 1. Install

You need Linux on x86-64, not WSL2. On Debian 13, first the tools:

```bash
sudo apt update && sudo apt install git curl nodejs npm bubblewrap socat ripgrep &&
sudo npm install -g @anthropic-ai/sandbox-runtime@0.0.78
```

Then paste the [install block of the README](../README.md), which stops if the file is not intact. Without a GitHub
account, you check only that, not where the file comes from: the other check, `gh attestation verify`, needs `gh` 2.67
or later, logged in.

## 2. Make the toy project

A shop basket, and a check that fails until `total.sh` says what the basket costs. Two branches hold the work, one good
and one broken. In the plan, `objectif` is the objective, `preuve` the proof, `tache` a task, and `fichiers` the files
it may change.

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

Now accept a profile, which says what agents and proofs are lent. The built-in one, `claude`, requires the wall, a
sandbox around each command (here `srt`): the network is closed, and so is your home folder, except what the work needs:
its own copy, the project's `.git` and Lydite itself. Then ask what is missing:

```bash
lydite accept claude
lydite doctor claude
```

```text
[…]
ok srt: 0.0.78
[…]
ok profile: claude accepted, ready to launch here, wall checked
[…]
```

The last line says `not ready` when `gh`, Claude Code or its login is missing: `doctor` counts them, and this page does
not use them. Here only the `git`, `srt` and `profile` lines matter.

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

`<id>`, `<commit>` and `<n>` stand for what changes each time. Now the broken work, whose first lines are alike:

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
check printed. To try your own work, commit another `total.sh` on a new branch from `main`, go back with
`git switch main`, and name your branch after `--reference`. To remove the toy:

```bash
cd .. && rm -rf basket basket.plan
```

## 4. The same failure in a whole wave

This part is to read: a real wave needs the accounts. The lines come from the real program, with stand-ins around it.
The agent is a small script, which writes the broken `total.sh` and says that its proof is green; `gh` is another
script, the GitHub repository a local folder, and there is no wall.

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
Effort: hand: Claude Code's default
```

The proof is red, so a second agent (a *hand*) retries, with the error; red again, the task is set aside. Only `status`
shows the retry. Then refusal 8004, `rien_a_pousser` ("nothing to push"): no branch is pushed, no pull request opened.

## 5. A mistake that is easy to miss

A second example, to read: it also needs Python and Rust. A short Python program rounds amounts, and a Rust one
replaces it. The proof gives both the same 46 inputs and compares the answers. With `round_ties_even()`, all 46 are the
same, and Lydite takes the work. With `round()`, one word away, it does not:

```text
port: red: vérification « cargo build --quiet && python3 -B compare.py » rouge (exit status: 1) :
[…]
'2.5': old '2' (exit 0), new '3' (exit 0)
[…]
the new program gives another answer on 7 of 46 inputs
0 of 1 tasks pass
```

The proof is worth what its inputs are worth: on `1e30`, not among the 46, the version Lydite took is wrong too.

## When your proof fails

- **Read** the lines under `set aside`: the end of what your proof printed. `lydite status` shows only the last one, so
  end your proof on a line that says what it wanted and what it got. If it fails after the merge, the task is `refused`
  instead (7008), and `launch` puts what it printed on one line.
- **Replay it** where the work is: after a wave, `~/.local/state/lydite/bacs/main-<id>-<k>` keeps the files of a task
  set aside, `<k>` being its place in the plan. No wall holds what you run there yourself.
- **If the work is wrong**, say in the task what was missed, and launch again. **If the proof is wrong**, correct it
  first: Lydite starts nothing when the plan's proof is already red before the work (6022).
- **If it passes in your terminal and not in Lydite**, look first at what a fresh copy of your commit lacks (files not
  committed, or ignored; with `--pr`, commits not pushed), then at the wall: in a [profile](../README.md#try-it) of your
  own, `lecture` names what your proof may read in your home folder, and `reseau` the domains it may reach.
- **With `--pr`**, nothing is pushed if no task passed (8004); otherwise the pull request carries only the tasks that
  passed, unless a review, a publishing rule or a failed push stops it. If its CI is red, Lydite has it corrected once
  at most, and not when a task is marked critical or the base has moved; still red, it stays open (8011).

## What was checked

At every pull request, a test plays the commands of parts 2 to 4 on Linux, with stand-ins for `srt`, `gh`, the agent and
the GitHub repository, and compares the lines shown there with those that Lydite prints. On 26 December 2026 we also
played parts 2, 3 and 5 on Debian 13, with the released 0.5.3 and the real wall, under a profile of our own, already
accepted, in place of `claude`. The path from part 1 on is not checked on a fresh machine yet.
