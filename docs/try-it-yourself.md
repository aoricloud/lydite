# Try it yourself: a proof that passes, then one that fails

Lydite replays your proof command itself and does not take work that fails it. See both cases on a toy project, on your
machine, with no account, no agent and nothing to pay: `lydite rehearse` takes the work from a commit that you name, in
place of an agent, then judges it as a wave does.

## 1. Install

You need Linux on x86-64 with glibc 2.34 or later, not WSL2. On Debian 13, first the tools:

```bash
sudo apt install git curl nodejs npm bubblewrap socat ripgrep &&
sudo npm install -g @anthropic-ai/sandbox-runtime@0.0.78
```

Then Lydite: paste the [install block of the README](../README.md). It stops if the file is not intact. Without a GitHub
account you check only that, not where the file comes from: the second check, `gh attestation verify`, needs `gh` 2.67
or later, logged in. Last, accept a profile, the file that says what the agents are lent. This one is built in:

```bash
lydite accept claude
```

```text
sorte = claude
modele = sonnet
relance = sonnet
mur = exige
delai_main = 3600
delai_preuve = 300
fingerprint: 7f53bd77a8516da1e12af702da88b79f0caa1807316b0a5352e29b190b5eb3b5
```

`mur = exige` means that the wall is required: Lydite plays your proof in a sandbox, here `srt`, or does not start.

## 2. Make the toy project

A shop basket, and a check that fails until `total.sh` says what the basket costs. Two branches hold the work, one good
and one broken. In the plan, `objectif` is the objective, `preuve` the proof, `tache` a task and `fichiers` the files it
may change.

```bash
mkdir basket && cd basket && git init -q -b main &&
git config user.name You && git config user.email you@example.com &&
# What the project has: a basket (item, quantity, price), and a check that fails until total.sh is right.
printf '%s\n' 'bread 2 3' 'milk 1 2' 'apples 4 1' > basket.txt &&
cat > check.sh <<'EOF' &&
[ -f total.sh ] || { echo "total.sh does not exist"; exit 1; }
said=$(sh total.sh)
[ "$said" = 12 ] || { echo "the basket costs 12, total.sh says $said"; exit 1; }
EOF
git add . && git commit -q -m "A basket and its check" &&
# The good work, on a branch: quantity times price.
git switch -q -c good &&
echo 'while read item n price; do sum=$((sum + n * price)); done < basket.txt; echo $sum' > total.sh &&
git add . && git commit -q -m "Good total" &&
# The broken work, on another branch: it forgets the quantity.
git switch -q -c broken main &&
echo 'while read item n price; do sum=$((sum + price)); done < basket.txt; echo $sum' > total.sh &&
git add . && git commit -q -m "Broken total" &&
# Back to the project before the work, and the plan, next to it.
git switch -q main &&
cat > ../basket.plan <<'EOF'
plan 1
objectif : Print what the basket costs
preuve : test -s basket.txt

tache total
preuve : sh check.sh
fichiers : total.sh
    Write total.sh: it prints what the whole basket costs.
EOF
```

From the project, ask Lydite what is missing:

```bash
lydite doctor claude
```

```text
[…]
ok srt: 0.0.78
ok state folder: /home/you/.local/state/lydite
ok profile: claude accepted, ready to launch here, wall checked
not ready: 3 missing
```

Here `not ready` is expected: `doctor` also counts `gh`, Claude Code and its login, which a wave needs and this page does
not. Only the `git`, `srt` and `profile` lines matter now.

## 3. The proof passes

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

`<id>`, `<commit>` and `<n>` change each time. The proof was red before the work and is green after it.

## 4. The proof fails

```bash
lydite rehearse claude --plan ../basket.plan --reference broken
```

```text
plan ../basket.plan (sha256 ca680c8f09059c7c49a358a68c2b5b0b5b7d448491b55be48b22983da366ed74) · profile claude
rehearsal-<id> · base <commit> · reference <commit>
base: the plan's proof is green (<n> s)
total: its proof is red before the task:
  total.sh does not exist
total: red: vérification « sh check.sh » rouge (exit status: 1) :
the basket costs 12, total.sh says 6
0 of 1 tasks pass
```

One line is still in French: `vérification « sh check.sh » rouge` means "check `sh check.sh`: red". Under it comes what
the check printed. The command ends with exit code 1. For work of your own, commit another `total.sh` on a new branch
from `main`, and name that branch after `--reference`. To remove it all:

```bash
cd .. && rm -rf basket basket.plan
```

## 5. In a whole wave, nothing is pushed

Do not run this part: a wave needs the accounts. These lines come from the real program with two parts replaced: the
agent is a small script that writes the broken `total.sh` and says that its proof is green, and there is no wall.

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

The proof is red, so the agent gets one retry, with the error; red again, its task is set aside. Only `status` shows the
retry. Then refusal 8004, `rien_a_pousser` ("nothing to push"): no branch is pushed and no pull request is opened.

## When your proof fails

- **Read** the lines under `set aside`: they are the end of what your proof printed. `lydite status` keeps only the
  last one, so make your proof end on a line that says what it wanted and what it got.
- **Replay it** where the work is: `~/.local/state/lydite/bacs/main-<id>-1` keeps the files of a task set aside.
- **If the work is wrong**, say in the task what was missed, and launch again: a new wave starts from your commit.
- **If the proof is wrong**, correct it and commit it first. Lydite starts nothing when the plan's proof is already red
  before the work (6022).
- **If it passes in your terminal only**, the cause is often the wall, which closes your home folder and the network: the
  `lecture` and `reseau` lines of the [profile](../README.md#try-it) open what your proof needs.
- **What leaves your machine**, with `--pr`: nothing if no task passed (8004); otherwise a pull request without the red
  tasks. If its CI is red, one retry, unless a task is marked critical; still red, the pull request stays open (8011).

## What was checked

At every pull request, a test plays the commands of this page on Linux and compares the lines they print, but not the
two install commands of part 1, and without the wall. On 26 December 2026 we also played parts 2 to 4 on Debian 13, with
the released 0.5.3 and the wall, under a profile of our own in place of `claude`. The path from the install on is not
checked on a fresh machine yet.
