# Start a project with `lydite new`

`lydite new` writes the first files of a project into a folder, new or not, then says what is left to you. It starts no
agent, opens no connection, creates no repository, and never replaces a file.

```bash
lydite new my-project --verify "cargo test"
```

`--verify` gives the command that proves your project works. The files call it *the check*; Lydite's other pages call it
*your proof*. Leave it out if the project is not code, or if the command does not exist yet: you get the first five
files (four in 0.5.3, which writes no card). The last can come later, with
`lydite new . --keep --verify "<the command>"` from the project folder (add `--lang fr` if your files are in French).

| File | What it holds |
|---|---|
| `AGENTS.md` | what your agent must know: the goal, the check, what the project needs *(not in 0.5.3)*, the limits, what to ask you first |
| `CLAUDE.md` | one line that sends to `AGENTS.md`, for an agent that looks for this name |
| `STATE.md` | what is waiting for you, and where things stand; your agent is asked to rewrite it before it stops |
| `DECISIONS.md` | what you decided, in your own words |
| `lydite.project` | a card, for a program that shows this project *(not in 0.5.3)*: see [the project card](project-card.md) |
| `.github/workflows/check.yml` | with `--verify`: GitHub runs your check on every pull request |

`--lang fr` writes them in French: `ETAT.md` and `preuve.yml` then replace `STATE.md` and `check.yml`.

GitHub reads `check.yml` only at the root of a repository: in a subfolder, it never runs your check. In a project that
already exists, run `lydite new` at the root.

Then go into the folder, open your coding agent there, and tell it: "Read AGENTS.md, then ask me what is left to fill
in." The brackets of `AGENTS.md` wait for your answers.

`AGENTS.md` has a place for the programs, the preparation and the sites your project needs. That list opens nothing:
what Lydite's wall lets through is set in the profile. At the top of `STATE.md`, your agent is asked to keep one
question at most, with what it blocks, its advice and where to answer; the form is at the bottom of that page.
*(Neither is in 0.5.3.)*

`AGENTS.md` also asks your agent to write a procedure that is used again in `.agents/skills/<name>/SKILL.md`, in the
open skills format *(in 0.5.3, in a folder of the kit's own, `skills/` or `savoir-faire/`)*. Write such a file with the
agent you work with: Lydite refuses a change under `.agents/skills/` by an agent that does a task (7018), and gives
these files to none of the agents it launches. It refuses a change to `AGENTS.md`, `CLAUDE.md` or `lydite.project` in
the same way *(not in 0.5.3)*: [the list](../README.md#a-profile) says which names. Do not make a `SKILL.md` a symbolic
link: it refuses the wave (6031).
[Lessons](../README.md#lessons) live in `.agents/skills/` too. Lydite
reads a `SKILL.md` as a lesson when its first line is not `---`, or when one of its lines, even indented or in a code
block, is one to six `#` and then only `What happened`, `How it is checked` or `Falls when`, in capitals or not, with a
final colon or not. If that file is not a well-formed lesson, the wave is refused (6031). Before you launch, run
`lydite lessons .` at the root of the repository: it checks the lessons on your disk, and a wave reads those of the
commit it starts from.

## If one of these files is already there

Lydite then writes nothing, and names the files it found (6041). `ETAT.md` counts as `STATE.md`, `preuve.yml` as
`check.yml`, and the other way round. Run the same command with `--keep`: your files stay as they are, and only the
missing ones are written.

Lydite then looks for three things in yours, and says which ones it did not find: `AGENTS.md` named in `CLAUDE.md`;
`STATE.md` and `DECISIONS.md` named in `AGENTS.md`; your check in `AGENTS.md`, in the GitHub file and in the card *(not
in 0.5.3)*. In `AGENTS.md` and in the GitHub file, it recognizes the check only between backticks, alone on its line, or
at the end of a line after a colon; in the card, only on a `preuve =` line.

Files from an older version stay as they are too, and Lydite does not say which newer parts they lack. To take only a
part of the texts, copy it from [kit/en](../kit/en) or [kit/fr](../kit/fr). If your `AGENTS.md` sends
procedures to `skills/` or `savoir-faire/`, you can leave it so. To move a procedure, make it
`.agents/skills/<name>/SKILL.md`, written as the kit's `AGENTS.md` now says, and change the line of your
`AGENTS.md` that names the old folder. If GitHub already runs your
tests on every pull request, leave `--verify` out, and write your check in `AGENTS.md` yourself.

## The check

One command, on one line, that fails when the work is wrong. GitHub runs it in a fresh copy of the repository, and
Lydite in git worktrees of its own: what git does not track in your folder, such as `.venv` or `node_modules`, is not
there. So the command installs what it needs. Lydite runs it at the root of the repository, even when you launch it from
a subfolder. Except for `lydite new` and `lydite rehearse`, what this part says about Lydite is also true of 0.5.2.

Write it the same way in four places: in `AGENTS.md`, in the card, in the GitHub file, and after `--verify` when you
launch Lydite (with `--plan`, on the `preuve :` line of the plan). `lydite new` writes it in the first three as it
creates them, and shows it as it received it: some shells remove quotes on the way (Windows PowerShell 5.1 does). When
it changes, change all four. (0.5.3 writes no card: one file and one place fewer.) The GitHub file is yours to change:
Lydite publishes nothing under `.github/` (8005).

The *wall* is the sandbox where Lydite runs your check. A *profile* is a small file of yours that says, among other
things, what the wall lets through.

| | The check | In `.gitignore` | To commit too | In the profile |
|---|---|---|---|---|
| Rust | `cargo test` | `/target` | `Cargo.lock` | the `lecture` line of the [example](../README.md#try-it) |
| Python | `python3 -m venv .venv && .venv/bin/pip install -q -r requirements.txt && .venv/bin/python -m pytest -q` | `.venv/`, `__pycache__/` | `requirements.txt`, with pytest in it | `reseau = pypi.org, files.pythonhosted.org` |

On GitHub, we saw both pass, and fail on a wrong test. Behind Lydite's wall, on Debian 13, we run the Rust one, and we
replayed the Python one on a toy project, with no agent (`lydite rehearse`). The wall closes the network, so a Rust
project with dependencies needs `cargo fetch` first, on the machine of the wave. On Debian and Ubuntu, the Python one
may first need `sudo apt install python3-venv`.

**JavaScript** is not in this table: `npm ci && npm test` passed on GitHub, and failed behind the wall on Debian 13,
with `reseau = registry.npmjs.org` in the profile. Debian's own npm (9.2.0) does not send the password that the wall's
network filter asks for, and stops on `E407`. npm 10.9 and 11.20 send it, but we have not replayed them behind the wall.

**Another language?** The GitHub file is a general one. Its machine already has
[many languages](https://github.com/actions/runner-images); if yours is missing, add the step that installs it where the
file says so.

The same command can pass on GitHub and fail in Lydite:

| | On GitHub | In Lydite, behind the wall |
|---|---|---|
| Network | open | closed, except the domains of the profile's `reseau` line |
| Home folder | open: tools can be there | closed: a tool installed there needs its folder in the profile's `lecture` line |
| Time | 6 hours at most | `delai_preuve`: 300 seconds unless you raise it |
| `CI=true` | set: many test tools then stop instead of waiting for changes | Lydite does not set it: write `CI=true` in front of your test command if it waits |

Write it for `sh`, which the GitHub file uses. Lydite uses `bash` behind its default wall (`srt`), and `sh` behind the
native wall or with no wall. On Debian and Ubuntu, `source` and `[[ ]]` fail in `sh`. Join commands with `&&`: after a
`;`, Lydite does not see that the first one failed; after a `|`, GitHub does not see it either. On Windows, Lydite runs
the check with `cmd /C`, where the Python one above fails.

## Before the first wave

A wave is one launch of Lydite. We have not run one yet on a project started this way. Do this first, in this order:

1. **One real test that passes.** No code yet? Create it in the project folder first, and leave the git repository to
   step 3: in Rust, `cargo init --vcs none`. With `--split` or a plan, Lydite starts no agent while your check fails on
   the commit the wave starts from (6022). With no test at all, `cargo test` is green: Lydite starts, and that green
   proves nothing.
2. **A `.gitignore`, before the first commit.** List in it what the check creates (see the table): a file it leaves
   behind would count as a change made by the agent. With `--split` or a plan, Lydite then starts no agent (6022); 0.5.2
   starts them, and can turn the task red (7013). If a key file has to be in the folder,
   such as `.env`, list it too. If the repository is to be public, add `STATE.md`, `DECISIONS.md` and `MEMORY.md`, which
   your agent may create later (in French, `ETAT.md`, `DECISIONS.md` and `MEMOIRE.md`): they hold your words, and once
   committed they stay in git's history.
3. **The project on GitHub, then the GitHub file in a small pull request**, so that you see the check run. This first
   block is for a folder that git does not follow yet. Run it from the folder above, with the project's name in both
   places where `my-project` is written. Everything in the project folder that `.gitignore` does not list goes to
   GitHub. Keep the `&&`: when a line fails, the next ones do not run, and nothing is sent from the wrong folder. Fix
   what failed, then start again from that line.

   ```bash
   cd my-project &&
   git init -b main &&
   git add -A ':!.github' && git commit -m "First files" &&
   gh repo create my-project --private --source=. --push
   ```

   Without the GitHub file, stop here. With it, from the project folder:

   ```bash
   git switch -c check &&
   git add .github && git commit -m "Run the check on every pull request" &&
   git push -u origin check && gh pr create --fill
   ```

   If the project is already on GitHub, run only the second block, with the names of the other new files after
   `git add .github`. If git follows the folder but GitHub does not have it, commit your work without `.github`, then
   write `git branch -M main &&` in place of the second and third lines of the first block.

   If GitHub refuses the push for lack of the `workflow` right, run `gh auth refresh -s workflow` when git uses `gh`'s
   login; with a fine-grained token, give it write access to "Workflows". Merge this pull request before the first wave,
   then run `git switch main && git pull`: with `--pr`, a wave starts from GitHub, not from your disk. Without any check
   on GitHub, Lydite opens its pull request, waits thirty minutes for a verdict, and stops (8008).
4. **`main` protected.** For a private repository, this takes a paid plan: without one, skip this step. In the
   repository's settings, under Branches, add a classic branch protection rule for `main` that requires the status check
   named `check` (`preuve` in French), and tick "Do not allow bypassing the above settings": without it, the rule does
   not hold administrators, and you are one. GitHub then holds a merge while the check is red.
5. **The machine and a profile, then the wave.** [Try it](../README.md#try-it) says what the machine needs, then how to
   write a profile. `lydite doctor` says what is missing, but it does not try the wall: once your profile is accepted,
   `lydite doctor <profile>` does. Then launch, with the same command after `--verify`.

Lydite does not give these files to the agents of a wave: they serve the agent you work with. With `--split`, your
objective is one line, and it goes to the agent that splits the work, not to those that do it: nothing checks that your
limits reach them. To be sure, keep the plan that `--dry-run` prints in a file, write your limits in each of its tasks,
and launch that file with `--plan`: another launch with `--split` would write another plan.

The agent that splits the work is also told to mark critical what `AGENTS.md` or `CLAUDE.md` calls critical, so that it
gets a review, and Lydite does not check that it did. Add to `AGENTS.md` a line that says what is critical in your
project.

`AGENTS.md` sends your agent to `STATE.md`, `DECISIONS.md` and `MEMORY.md` (`ETAT.md`, `DECISIONS.md` and `MEMOIRE.md` in
French), which Lydite does not protect by itself. So that no agent of a wave changes what yours reads there, name those
that exist in the `proteges` line of your profile.

## Your keys

Keep them out of the folder when you can, and forbid your agent to read them, in its own settings. At most, that stops
its reading tool: a script it runs, or a search through the folder, can still read them.
