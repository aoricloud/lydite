<h1 align="center">
  <a href="https://aoricloud.github.io/lydite/"><img src="docs/assets/wave.svg" width="100%" alt="Lydite, a harness for coding agents, with independent verification. The agents’ word is never the proof. How a wave goes: you give an objective and the command that proves it; the hands work, their commands behind the wall; Lydite replays your proof itself; critical tasks are reviewed; what passed goes into a pull request with its receipt."></a>
</h1>

**Lydite runs coding agents (called *hands*) on your repository, each hand's commands behind a sandbox wall, replays
your proof command itself, and opens a pull request only for what passed, with a receipt.** The agents' word is never
the proof.

- **Only what passed reaches the pull request.** Lydite replays your proof itself, for each task and after every
  merge; a task that stays red (one retry at most) is set aside, not merged.
- **The hands' commands run behind a wall**, a sandbox that limits what they read, write and reach on the network.
  By default, if the wall does not start, no hand starts.
- **Each pull request opens with a receipt**: the hands, their retries, the tasks set aside, the seal of the run's
  journal. After a review, the body can also list what the reviewer says was not replayed (ten lines at most, long
  lines cut).

**See it for yourself first**, on a toy project, with no account, no agent and nothing to pay:
[a proof that passes, then one that fails](https://github.com/aoricloud/lydite/blob/main/docs/try-it-yourself.md).

**Install** on Linux x86-64 with glibc 2.34 or later (not WSL2: do not run Lydite there for now), then check your setup:

```bash
curl -fsSLO https://github.com/aoricloud/lydite/releases/download/v0.5.3/lydite-v0.5.3-linux-x86_64.tar.gz &&
curl -fsSLO https://github.com/aoricloud/lydite/releases/download/v0.5.3/lydite-v0.5.3-linux-x86_64.tar.gz.sha256 &&
sha256sum -c lydite-*.tar.gz.sha256 &&
tar -xzf lydite-*-linux-x86_64.tar.gz &&
mkdir -p ~/.local/bin && install -m 755 lydite-*-linux-x86_64/lydite lydite-*-linux-x86_64/lydite-reseau ~/.local/bin/ &&
export PATH="$HOME/.local/bin:$PATH" &&
lydite doctor
```

It stops at the first line that fails. `sha256sum` checks integrity only: the file is intact. With `gh` logged in,
`gh release download --repo aoricloud/lydite --pattern 'lydite-*-linux-x86_64.tar.gz*' &&` replaces the two `curl` lines,
and, from `gh` 2.67, `gh attestation verify lydite-*-linux-x86_64.tar.gz --repo aoricloud/lydite &&` before `tar` also
checks provenance. The `export` line puts `~/.local/bin` on your `PATH` for this terminal only.

A wave also needs `git`, `gh` logged in, Claude Code signed in (or another provider's key), the wall's `srt` and an
accepted profile: [Try it](#try-it) goes on from there to your first pull request, and `lydite doctor <profile>` says
what is missing. A profile whose hands are not Claude Code needs neither Claude Code nor `srt`, and has
[a list of its own](#without-claude-code-hermes) *(not in 0.5.3)*.

<p>
  <a href="https://aoricloud.github.io/givre-lab/"><img src="https://raw.githubusercontent.com/aoricloud/givre-lab/main/apercus/etape-3-planche.png" alt="Nine simulated snow crystals, from Givre Lab" height="240"></a>
  <a href="https://aoricloud.github.io/mycelium-lab/"><img src="https://raw.githubusercontent.com/aoricloud/mycelium-lab/main/apercus/etape-3-colonie.png" alt="A simulated mycelium colony, from Mycelium Lab" height="240"></a>
</p>

*Two simulators built in large part by Lydite's hands, pull request after pull request:
[Givre Lab](https://github.com/aoricloud/givre-lab) (crystal growth) and
[Mycelium Lab](https://github.com/aoricloud/mycelium-lab). Click an image to run it in your browser.*

Lydite is the foreman that proves. Each hand works in its own git worktree, its commands behind the same wall; the
hand's Claude Code session itself runs on your machine, outside the wall (another agent runs wholly inside Lydite's
native wall: [Without Claude Code](#without-claude-code-hermes)). Lydite replays your proof itself, after every merge,
and returns a pull request with its receipt: what was replayed, what the review could not see replayed, and the seal of
the run's journal. A hand that finds that no honest code can pass your proof says so, and its task is set aside with the
hand's reason, instead of a blind fix. The hands run in Claude Code, on Claude and on DeepSeek, the two we have run; a
provider that speaks Anthropic's API format can stand in for the Claude account, but we have tried no other. A profile
can also give the work to Hermes Agent in place of Claude Code *(not in 0.5.3)*. You launch Lydite from a shell, from
Claude Code or another agent, or from Hermes.

The *wall* of a Claude Code hand is Claude Code's sandbox around its commands: it confines what they can read, write and
reach on the network. `srt` serves the wall check and the replay of your proof. A *wave* is one launch: an objective,
its tasks, one pull request.

Instead of srt, a profile can choose Lydite's own *native wall* (`mur = natif`) for the wall check and the replay of
your proof; the commands of a Claude Code hand stay under its own sandbox. See [Native wall](#native-wall-optional).

> [!NOTE]
> **Status: early.** Lydite builds part of itself and of three public test repositories (the *benches*); we know of no
> one else who has run it yet. It is a Rust program with no crate dependencies. What it prints is mostly in English;
> what is still in French is listed under [Where it stands](#where-it-stands), and the keys of profiles and plans are
> among it (`sorte`, `modele`; a table below translates the words you need). We have run the wall on Linux only. A wave
> runs Claude Code sessions on your own account or provider key. Expect rough edges.

## What a Lydite pull request says

This is the body of [#98](https://github.com/aoricloud/lydite/pull/98), the pull request that added `lydite skill`,
abridged (`[…]`). Lydite wrote it. The task's text and the reviewer's lines are in French: we write our plans in
French, and Lydite still instructs its reviewer mostly in French.

```text
Receipt
[…]
- 2 hands, 0 retries, 0 set aside
- Effort: hand: high; reviewer: high
- Thread sealed at 527750 bytes: sha256 434c57d7[…].
- Proof settings changed: none

Serve the skill that says how to drive Lydite from the binary itself (lydite skill), always at the binary's version

Proof: cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check && python3 […] → green

skill-servie-par-le-binaire: […]                       the first line of the task, as the plan wrote it

Points to justify (found by Lydite without a model):
- `hermes/tests/test_skill.py`: a test of the base changed (4 lines removed)

Review: 2 remarks, 0 blocking.
Reviewed and replayed on commit 464e455677e5504496ebb50ad88a37d879d2d867.
Not replayed (from the review):
[…]                                                    ten lines, in French; they say that nothing replayed shows
                                                       the hand made the new test fail on purpose, and that the
                                                       proof ran on Linux only, never on Windows
```

The receipt counts the hands, their retries and the tasks set aside, and seals the journal of the run (the *thread*).
Four more things to notice. The proof line is your command, run again by Lydite after the hands have finished, not by
them. The points to justify are found by Lydite itself, without a model: here a test of the base lost lines, and the
reviewer was asked to say whether each is justified. The commit line names the exact commit that was replayed (and reviewed, when the plan marked
a task critical): on this repository, the CI check `tete` fails for a pull request whose branch is named `lydite/…`
unless its head's files are those of a commit named as replayed after a review, in its body or in a correction merged
into its branch; a pull request from any other branch passes it unchecked. And the last block is what the review could
**not** see replayed. Lydite prints it.

The body also says more about what was not checked. After a review, `Review scope` says which changes
the reviewer was given: those in the files of the critical tasks (`1 of 2 merged tasks`), or those of all the merged
tasks. When their diff weighed more than 1 MB, the reviewer got it cut, and that line ends with
`(cut at 1 MB: the reviewer did not get the rest)` *(not in 0.5.3)*; **The cut**, below, says when these words can be
missing or wrong. For an issue, it says that the reviewer did not receive its text,
so compare the merged tasks with it; and the last line is `Closes #<n>` only if every task was merged, else
`Part of #<n>`, which leaves the issue open. The receipt has a `Wall:` line when the profile only requested the wall, and a `Took back` line when a hand said `IMPOSSIBLE`, was asked once more
and finished without that word: read its task closely.
And when a hand has corrected a red CI, Lydite reads the CI of the new head, then writes the body again for it.
When it does not, for example because someone else changed the text or the head, or closed the pull request,
or because the CI of the new head gave no verdict in time and may still run (8008) *(not in 0.5.3, which writes the
body again then)*, stderr says why, and the body stays as it was, for the commit before.

As of 11 November 2026, 23:40 UTC, on our own repositories:

| Repository | Pull requests by Lydite with a receipt, merged | Hands | Retries | Tasks set aside |
|---|---|---|---|---|
| [lydite](https://github.com/aoricloud/lydite/pulls?q=is%3Apr+is%3Amerged) (it builds part of itself) | 82 | 240 | 7 | 0 |
| [mycelium-lab](https://github.com/aoricloud/mycelium-lab/pulls?q=is%3Apr+is%3Amerged) | 37 | 159 | 1 | 0 |
| [givre-lab](https://github.com/aoricloud/givre-lab/pulls?q=is%3Apr+is%3Amerged) | 38 | 208 | 7 | 1 |
| [physarum-lab](https://github.com/aoricloud/physarum-lab/pulls?q=is%3Apr+is%3Amerged) | 12 | 83 | 0 | 0 |

These figures are read from the receipts in the pull request bodies. The hands ran on Claude models and on DeepSeek.

## What Lydite refuses to do

Each refusal has a number, says what it saw, and says what to do.

- **Lydite itself never merges a pull request.** It opens the pull request and reads its CI. Merging is your rule. (On
  our three benches, the repository's own workflow asks GitHub to auto-merge a head Lydite replayed, once the CI is
  green on Linux and Windows. On Lydite itself, a pull request is merged by hand.)
- **It never shows a hand's word as proof.** A hand ends its report with a `PREUVE:` line, its own word on its proof. Lydite
  replays your proof itself; without `--verify`, that word is all there is, and the work stays declared. A fact a hand
  only declared is shown as declared, never as observed. When there is a proof to replay, a hand that changed nothing
  that git sees is red, whatever that proof would say (the hand that corrects a review or a red CI is turned down just
  after: 7017, 8011); up to 0.5.2, a launch with `--verify` and no plan called it proved if the proof was green. Some
  files still pass for a change: one that the plan places, and one that the proof writes and git does not ignore, when
  Lydite has not checked first that this proof leaves nothing there: in a launch with no plan, for a task's own proof,
  or for a task that starts from the work of another. Up to 0.5.2, Lydite never checks it.
- **It starts nothing if your proof is already red** on the base commit (6022), when there is a plan, written or split: a
  red proof proves nothing afterwards. Nor if this proof changes or leaves there a file that git sees, changes one that
  it hides from git with `assume-unchanged` or `skip-worktree` *(not in 0.5.3)*, or leaves anything in a
  `.claude/` folder, even an ignored one: it would pass for the work of a hand, or get its task
  refused. With `--verify` and no plan, Lydite does not play the proof first: the work may be to make it green.
- **It starts nothing if the wall does not start** (6028): before any hand, it runs a command under the wall that
  replays your proof (your `srt`, or the native wall under `mur = natif`). That check shows the wall starts, not what
  it closes, and it does not try the sandbox Claude Code starts for each hand: that one is required as each hand
  starts, and a hand that Claude Code reports outside it is stopped before its task. It takes no issue as input
  without the wall (6029): an issue is text from outside.
- **It keeps a hand inside its task**: a change outside the task's list of files (7013), to a protected path, such as
  a lesson (7018), or to a `.claude/` folder (7006) is refused; a hand does not run `git commit` (Lydite commits).
  When the hand, or the proof played in its sandbox, changes or deletes a file that git tracks and hides it from git
  with the mark `assume-unchanged` or `skip-worktree`, the attempt is red (7026) *(not in 0.5.3)*: the refusal names the
  file, and Lydite does not commit the change while the mark hides it. The hand is told to put the file back, or to
  remove the mark when the change is part of its task; its retry starts from the same copy. Under `core.ignoreStat=true`,
  git sets `assume-unchanged` by itself on each file that it updates, so good work can lose an attempt there. In a sparse
  checkout, `git status` or `git add` removes `skip-worktree` by itself from a file that is there: a proof that hides a
  file, then runs one of them, leaves an ordinary change, and it is committed.
- **It does not push a hand to cheat.** A hand that finds a test no honest code can pass says `IMPOSSIBLE: <reason>`;
  Lydite never takes work that comes with that line, and sets the task aside. But if the hand of a task says so at its
  first attempt and has changed something that git sees, and hides no change from git (7026) *(this last condition
  not in 0.5.3)*, Lydite first replays the proof.
  When the proof passes, the two contradict each other: the hand is asked once more, and either finishes
  without that line, which the receipt says, or says it again. A hand that says `not proved:`, for a report, is not
  asked again. The reason is the hand's word, shown as `impossible (declared)` and never checked:
  a task set aside this way does not show that the test is wrong, and a finding that comes back not proved does not show
  that there is no flaw.
- **It does not publish** a change under `.github/`, a path of your machine, a line of your `garde` file, or an added
  line that has the shape of a known key (8005), nor take a pull request whose CI stays silent (8008). One exception: a
  path of a single name, such as `/root`, is published where a name touches it on both sides, as in `src/root.rs` or
  inside a binary file *(not in 0.5.3, which refuses it there too)*. The `garde`
  file, in the state folder, holds one word or name per line (a line that starts with `#` is a comment), matched
  without case: write your private names there. Without it, Lydite checks `.github/`, the paths, the commits it did
  not make and the shape of a key, but no word of yours, so we recommend writing one. The key forms are those of
  "Points to justify", keys and files, below: the same list. Before any push, Lydite looks for them in the lines added
  by the net diff from the base to the head, then by each pushed commit, so a key added and then removed is refused
  too. The refusal names the file (unless its own name has the shape of a key), the line (in the head, or in the
  commit that adds it) and the form, never the key; nothing is pushed, and the wave's branch stays local. A fake key
  in a test, or an example in documentation, that has the shape is refused as well: build it at run time, or push the
  branch yourself.
- **It never opens your Claude login file**, and puts no provider key in a profile or a pull request (see below).

What it does not do for you: a green proof is worth what your proof is worth. Lydite replays it and flags, without a
model, what follows; it refuses nothing for it, except an added line that has the shape of a key (above).

- **"Points to justify", lines removed.** A test file of the base that loses lines (one point, with the count), and
  each removed line, from any file of any extension, that carries an assertion or a tolerance. The line number is the
  one of the base. An assertion is a line that holds `assert` anywhere, without case. A tolerance is a line that holds,
  without case, `epsilon`, `toleran`, `approx`, `abs_diff`, `relative_eq` or `ulps`, or both `.abs()` and `<`, or a
  digit, then `e-`, then a digit; a line that has both is shown as a tolerance. A test file is one with a folder named
  `tests` or `test` in its path, or whose name is `tests.rs`, starts with `test_`, ends with `_test` or `_tests` before
  its extension, or holds `.test.` or `.spec.`, all without case.
- **"Points to justify", lines added.** One point per added line that carries a marker, the line number being the one
  of the head. The markers come from a fixed list per file extension:
  - Rust (`.rs`): a line that starts, blanks removed, with `#[ignore]` or `#[ignore = …]`, or with `#[cfg_attr(` and
    holds `ignore` as a whole word (not right after a letter, a digit or `_`) followed by `)`, `,`, `=` or a blank,
    a string included. `doc = "do not ignore"` (`ignore` followed by `"`) and an `ignore` that ends the line are not
    flagged.
  - Python (`.py`): a line that holds, without case and anywhere (a comment, a string, or a longer name included),
    `pytest.mark.skip` (so `skipif` too), `pytest.mark.xfail`, `pytest.skip(`, `pytest.xfail(`, `unittest.skip` (so
    `skipIf` and `skipUnless`), `expectedFailure` or `skipTest`.
  - JavaScript and TypeScript (`.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`): `describe`, `it`,
    `test`, `context` or `suite` followed at once by `.only` or `.skip` and then `(` or `.`, or `xit(`, `xdescribe(`,
    `xtest(`, each only if the word does not follow a letter, a digit, `_`, `$` or `.` (which leaves out
    `test.describe.only(` and `foo.it.only(`), comments and strings included.
- **"Points to justify", keys and files.** One point per added line that has the shape of a key, in a file of any
  extension, a test file or not, the line number being the one of the head. A line gives one key point at most (the
  first form of the list below that it carries wins), and this point is separate from a marker's. A form counts only
  at a boundary, the start of the line or a character that is not an ASCII letter, a digit or `_`; case counts, and
  one occurrence in the line is enough. The point shows the name of the form, in this order:
  - `Anthropic key`: `sk-ant-` followed by at least 20 ASCII letters, digits, `_` or `-`.
  - `sk- key`: `sk-` followed by at least 30 of those characters.
  - `GitHub token`: `ghp_`, `gho_`, `ghu_`, `ghs_` or `ghr_` followed by at least 30 ASCII letters or digits, or
    `github_pat_` followed by at least 30 ASCII letters, digits or `_`.
  - `AWS access key ID`: `AKIA` or `ASIA` followed by exactly 16 ASCII capital letters or digits, which no ASCII letter
    or digit follows.
  - `Backblaze key`: `K00` followed by at least 20 ASCII letters, digits, `/` or `+`.
  - `crates.io token`: `cio` followed by at least 32 ASCII letters or digits.
  - `PEM private key`: the opening line of a private key in PEM form, that is, the start of a PEM header (five dashes,
    the word `BEGIN`, a space) and, further on the same line, the end of a private-key header (the words
    `PRIVATE` and `KEY` separated by one space, then five dashes). This form has no boundary.

  Then the names of files. When the `+++ ` header of a file names a path of the head whose last name, without case,
  is `.env`, or starts with `.env.` and does not end with `.example`, `.sample` or `.template`, or is exactly `id_rsa`,
  `id_dsa`, `id_ecdsa` or `id_ed25519`, the file is one point, once per path and without a line number, shown as
  `.env` for the first family and as the name for the four others. The point does not copy the line. An added line
  that has the shape of a key is also refused before any push (8005, above). A file point refuses nothing: the push
  and the pull request happen anyway, and when the pull request names a `.env` or SSH key file, that file is already
  in the pushed branch. The pull request names the points of the whole diff; the reviewer's brief names only those of
  the files of the critical tasks.
- **Not seen in the removed lines.** An assertion written without the word `assert` (`expect(…)`, `t.Errorf`,
  `pytest.raises`) is not flagged. A test written inside a code file that loses lines (a `mod tests` in `src/x.rs`) is
  not flagged as a test of the base; only its removed assertions and added markers are seen. The word `assert` or a
  tolerance word in prose (a README) is flagged.
- **Not seen in the markers.** A marker imported alone (`from pytest import mark` then `@mark.skip`,
  `from unittest import skipIf` then `@skipIf`), `pytest.importorskip`, `fit(`, `fdescribe(`, `test.describe.only(`,
  `it.skipIf(`, `this.skip()`, a skip chosen at run time, a Rust marker that does not start its line
  (`#[test] #[ignore]`, a `cfg_attr` written over several lines), a doctest block marked `ignore`, the configuration of
  a test runner. A marker that was moved or re-indented is seen as added.
- **"Proof settings changed".** The diff paths whose last name is exactly one of `Cargo.toml`, `Cargo.lock`,
  `build.rs`, `rustfmt.toml`, `.rustfmt.toml`, `clippy.toml`, `.clippy.toml`, `rust-toolchain`, `rust-toolchain.toml`,
  `Makefile`, `makefile`, `GNUmakefile`, `conftest.py`, `pytest.ini`, `pyproject.toml`, `tox.ini`, `setup.cfg` or
  `package.json`, at any depth; any path under a `.cargo` folder; and any path equal to a word of a proof command of
  the plan (the one of the wave or of a task), the command being cut at blanks and at each of `;` `&` `|` `(` `)` `<`
  `>` `'` `"` and the backtick, with one leading `./` removed.
- **Not seen in the settings.** A path glued to other text in a word (`--option=<path>`, `-c<path>`, `VAR=<path>`), a
  path that holds a blank or one of the cut characters, in a proof command (such a path is named if it ends with a
  name of the list or lies under `.cargo`), a path written from another folder (`cd sub && ./x.sh`), a file that a
  named script launches in turn, a named folder (`pytest tests/`), a path written with `\`, the files that the `forme`
  command reads.
- **Not seen in the keys.** A form outside the list (Slack, Stripe, Google, a JWT, a password, a long value after
  `api_key =`, a PGP private key block whose header does not end with the words of the PEM form followed by five
  dashes); a key cut over two lines or encoded (base64, hexadecimal). The points alone also miss a key in a binary
  file, a key beyond the cut of the diff (see below), and a key added, then removed between the commits of the branch,
  which the net diff no longer shows: the refusal reads the whole diff, binary files as text, and each pushed commit.
  The refusal reads only the lines that git shows as added: a file moved with its lines unchanged adds none when git
  sees the move, and the title, the body, the commit messages and the branch name are not searched for keys. Not seen
  as a file: an `.env` file that is empty, binary or whose mode alone changes (it has no `+++ ` header), and the other
  files that hold secrets (`.envrc`, `credentials.json`, `.pem`, `.key`, `.p12`, `.pfx`). What is meant: a fake key in
  a test, or an example in documentation, that has the shape is flagged and refused, because Lydite does not judge.
- **The cut.** The pull request and the reviewer's brief name twenty points at most, sorted by path then by line, then
  "… and <n> more" in the pull request: an added marker, a key point or a file point can fall into that rest. A diff
  of more than 1000000 bytes is read cut, and its points with it. The pull request does not say so of its points; of
  the diff that the last reviewer got, `Review scope` says it *(not in 0.5.3)*. Lydite weighs that diff again from your
  folder: if its `.gitattributes` differ from those of the reviewed commit, this line can be missing or wrong.
- **What stays out of reach.** The number of tests before and after is not compared; an assertion weakened without a
  line removed (a `return` added before it) is not seen.

It does not judge whether your tests are good.

[docs/refusals.md](https://github.com/aoricloud/lydite/blob/main/docs/refusals.md) lists every refusal code with its
rule.

## How a wave goes

1. You give an objective (or an issue) and **the command that proves the work done**.
2. A hand splits it into tasks; Lydite reads the plan itself. A `PLAN.lydite` that the base commit already holds does not
   count. With `--dry-run` it stops here and shows the plan.
3. Each task goes to a hand in its own git worktree and branch; the hand's commands run behind the wall, with a
   filtered network exit.
   In a sparse checkout, these worktrees still have every file, so that the proof reads what the branch will hold; your
   own checkout and its configuration do not change. Each then costs the disk and the time of a full checkout, and in a
   partial clone git downloads the files that it misses before the first hand, into your repository. When the proof of
   a plan passes only without the files that you left out, the wave stops before any hand (6022) *(all this not in
   0.5.3)*.
4. When a hand says it is done, Lydite replays your proof itself, behind the wall, unless the profile says
   `mur = demande`. Green: the work is merged into the wave's branch, and the proof is replayed after every merge, then
   the own proof of each task merged so far.
   Red: one retry, with the error given to the hand, then the task is set aside. A task is set aside without a retry when its hand declares it impossible
   (unless the proof passes on what it wrote, see above), reaches its spending ceiling or its timeout, or when its merge
   conflicts or turns one of these proofs red.
   When the API refuses the key or the login of a hand (HTTP 401), its task is not retried and no other hand of the
   wave starts *(not in 0.5.3)*; the running ones finish. The refusal (7025) names the environment variable that holds
   your provider's key, never the key itself, or says that it is the login or the key that Claude Code uses. A review
   that would use the same key does not start either, and the wave is not pushed.
5. The tasks a plan marks critical are reviewed by another hand, which gets the diff and the replayed proof, and must
   say what was replayed and what was not. A remarks file that the reviewed commit already holds does not count.
6. Lydite pushes the branch, opens the pull request with its receipt, and reads the CI: the commit statuses, and the
   latest GitHub Actions run of each workflow and event. A skipped run does not hide one that ran. A
   cancelled run does not count when it ended within the six minutes after a later run of its workflow, not a skipped
   one, started: that is what a `concurrency` rule leaves. Any other cancelled run is a failure, unless a later run of the
   same workflow and event replaces it: GitHub also calls cancelled a run stopped at its `timeout-minutes`.
   Lydite cannot tell such a run apart when it ends within those six minutes: then it does not count. Of the runs,
   0.5.2 reads only the latest of each workflow name, skipped or not. A green with no Actions run, or only skipped ones, is
   believed only when the next read says it again. Lydite reads no check run: neither those of another
   application, nor one that a step adds by itself. If the CI is red and no task was marked critical, one hand corrects
   what the CI reported, once; otherwise the pull request stays open and red (8011).

   A push, or the opening of the pull request, that fails is tried twice more, after 10 then 60 seconds, unless git or
   `gh` reports a refusal that Lydite knows time will not change, such as a missing right or a remote branch that moved
   *(not in 0.5.3, which tries once)*. Before it opens again, it reads the branch, and opens only if `gh` says that the
   branch has no pull request. When that is not enough, the last step is yours:

   - after a refused push (8006), fix what the refusal says, then `git push origin lydite/vague-<id>` and open the pull
     request: Lydite keeps no body for it. If the refused push was the one of a corrected red CI, the pull request is
     already open, and the command is
     `git push origin lydite/vague-<retry>:lydite/vague-<id>`, `<retry>` being the id of the wave that corrected it;
   - after a pull request that did not open, or that could not be read back (8007), look whether the branch has one. If
     not, `gh pr create --base <base> --head lydite/vague-<id> --title "<title>" --body-file "<file>"`, with the file that
     the refusal names: it is the body, receipt included *(not in 0.5.3, which keeps no body)*.

Each step of a wave is noted in a journal outside the repository (the *thread*) before Lydite acts, and the journal
is sealed by its SHA-256 before the pull request is written. What a hand does in its own session is not in it.
`lydite status` reads it back and recomputes every seal.

## Try it

**What it takes.** Linux on x86-64 with glibc 2.34 or later (not WSL2 for now), about an hour the first time, and
Claude Code sessions on your own account or provider key: even looking at a plan runs one hand.

| | Why | How |
|---|---|---|
| `git`, and `gh` logged in | the pull request | `gh auth status`. To verify the download you need `gh` 2.67 or later; Debian 13's packaged 2.46 has no `gh attestation` (use the `.sha256` file instead) |
| [Claude Code](https://claude.com/claude-code), signed in | the hands | Lydite reads Claude Code's output in a precise form, checked on 2.1.312, 2.1.316 and 2.1.317, not on later versions: two waves ran on 2.1.325 on 15 November 2026, and two small ones on 2.1.357 on 24 December 2026. Another version may break it. Since 2.1.324, according to its documentation, Claude Code may ask before it runs a sandboxed command, and nobody answers a hand: Lydite tells it not to ask. With 0.5.2, add `"sandbox": {"autoAllowBashIfSandboxed": true}` to `~/.claude/settings.json`; your own sandboxed sessions then follow it too |
| Node and npm; `srt` | the wall | First Node and npm: `sudo apt install nodejs npm` (the command we checked, on Debian 13 only).<br>Then `sudo apt install bubblewrap socat ripgrep`.<br>Then `srt`: `sudo npm install -g @anthropic-ai/sandbox-runtime`. Its versions since 0.0.79 need Node 22.12 or later; with Debian 13's Node 20, install `@anthropic-ai/sandbox-runtime@0.0.78`, the version we run. Only 0.0.80 and later also refuse `AF_VSOCK` sockets, by which a virtual machine talks to its host; `mur = natif` refuses them too, in the replayed proof only. Install it outside your home folder: the wall closes your home, and an `srt` under it fails with 6028 unless a `lecture` line of the profile opens its folder. `LYDITE_SRT` names an `srt` that is not on your `PATH`. On Ubuntu 24.04 and later, see the sandbox runtime's note on AppArmor and user namespaces. With `mur = natif`, Lydite neither looks for nor runs `srt`, but the hands' commands still run in Claude Code's sandbox, which needs bubblewrap and socat according to its [sandboxing page](https://code.claude.com/docs/en/sandboxing): keep the `apt install` above, with which we ran it (Debian 13, Claude Code 2.1.317; see [Native wall](#native-wall-optional)) |
| a target repository | the work | on GitHub, with a branch you may push to, a CI that runs on pull requests, and a proof command that passes today in a fresh clone and leaves nothing there for git to see. None yet? See "No project yet?" below |

**Install.** Download the archive, verify it was built by this repository's GitHub Actions, and put the binary on your
`PATH`:

```bash
gh release download --repo aoricloud/lydite --pattern 'lydite-*-linux-x86_64.tar.gz*' &&
gh attestation verify lydite-*-linux-x86_64.tar.gz --repo aoricloud/lydite &&
tar -xzf lydite-*-linux-x86_64.tar.gz &&
mkdir -p ~/.local/bin && install -m 755 lydite-*-linux-x86_64/lydite lydite-*-linux-x86_64/lydite-reseau ~/.local/bin/
```

It stops at the first line that fails. Use `gh` 2.67 or later, logged in: before 2.67, `gh attestation verify` could pass
with no matching attestation (CVE-2025-25204). With an older `gh`, `sha256sum -c lydite-*.tar.gz.sha256 &&` in its place
checks integrity only; without `gh`, use the block at the top of this page.

Or build it:

```bash
git clone https://github.com/aoricloud/lydite.git && cd lydite
sudo apt install rustup    # Debian 13; rustup installs, at the first `cargo` command, the toolchain that `rust-toolchain.toml` pins
cargo build --release
cargo build --release --manifest-path reseau/Cargo.toml
mkdir -p ~/.local/bin && install -m 755 target/release/lydite reseau/target/release/lydite-reseau ~/.local/bin/
```

The two binaries land in two folders, `target/release/lydite` and `reseau/target/release/lydite-reseau`. The install line copies `lydite-reseau` every time; only the native wall (`mur = natif`) uses it.

**Check your setup.** Run `lydite doctor`: it launches no hand, writes nothing, and says for `git`, `gh`, Claude Code,
`srt` and the state folder whether they are in order, and when your Claude Code is not one of the three versions Lydite
was checked on. Then, from your repository once the profile is accepted, run `lydite doctor <profile>`: it also reads
the profile and plays the wall check, which writes in the state folder. For a profile of the kind `sorte = commande` (a
hand that is not Claude Code), it looks for neither Claude Code nor `srt`, says whether the conductor is the one you
accepted, and, once the key is set, tries it in the wall of the hand, with no task and no host to reach, and without
giving it the key; what this trial writes there (a folder, a copy of the conductor, a log) is erased afterwards *(not in
0.5.3)*. Every `missing` line says what to do. Without a profile, `ready` means the wall was not tried: only the run
with your profile plays it. With a profile, its line ends with `wall checked` only under `mur = exige` or `natif`; under
`mur = demande` (on Windows, say), `ready` says nothing of the wall. `LYDITE_GH`, `LYDITE_CLAUDE` and `LYDITE_SRT` name
a `gh`, `claude` or `srt` that is not on your `PATH`.

**No project yet?** `lydite new my-project --verify "cargo test"` writes the first files of one, and
replaces no file: instructions for the coding agent you work with (`AGENTS.md`, and a `CLAUDE.md` that sends to it;
Lydite does not give them to its hands), a page for where things stand, a page for what you decided, a
[card](https://github.com/aoricloud/lydite/blob/main/docs/project-card.md) for a program that shows the project *(not in
0.5.3)*, and a GitHub check that runs your proof on every pull request. `--lang fr` writes them in French.
[docs/new-project.md](https://github.com/aoricloud/lydite/blob/main/docs/new-project.md) goes from there to the first
wave, with a proof to start from in Rust and in Python.

**A profile** says what the hands are lent. First create the folder: `mkdir -p ~/.local/state/lydite/profils` (under `LYDITE_DOSSIER` if it is set, else under
`$XDG_STATE_HOME/lydite`, else `~/.local/state/lydite`). This is for a profile written by hand only: `lydite accept claude`, the built-in profile, creates it itself. Write `~/.local/state/lydite/profils/first.profil` (the default state
folder; `LYDITE_DOSSIER` or `XDG_STATE_HOME` moves it). This one is for a Rust project:

```text
sorte = claude
modele = sonnet
relance = sonnet
# the hands that split and review use opus unless you say otherwise
decoupeur = sonnet
relecteur = sonnet
mur = exige
# the wall closes your home folder: open only what your proof's tools need to read there
lecture = ~/.cargo/bin, ~/.cargo/registry, ~/.cargo/git, ~/.rustup
delai_main = 3600
delai_preuve = 300
```

The hands that split an objective and review a task check their work with `lydite` itself, behind the wall, which
closes your home folder. Under a required wall (`mur = exige` or `natif`), Lydite lends every hand's commands, and the
replay of your proof, the real file of its own executable (links followed), that
file only and never its folder, so a `lydite` installed under your home folder, as above, runs there with nothing in
`lecture`. Under `mur = demande` nothing more is lent: those checks run outside the sandbox and find it anyway.

In `~/.cargo`, open only `bin`, `registry` and `git`, not the folder itself: `cargo login` keeps your crates.io token
there by default, and the hands' commands and your proof can read what `lecture` opens. Under a required wall, Lydite
keeps that token's file (`credentials.toml`) closed even then, there and in the folder `CARGO_HOME`
names. It sees neither a token stored after the launch nor one written elsewhere, in `config.toml` say. If your build
needs something else there, such as your own `~/.cargo/config.toml`, add that path once you have checked that it holds no
token or password. If you copied the earlier example (`lecture = ~/.cargo, ~/.rustup`), change the line and accept the
profile again. If a crates.io token was there while any hand ran with the earlier line (a `--dry-run` included), revoke
that token on crates.io and create a new one.

The wall opens what `lecture` names read-only: fetch your dependencies (`cargo fetch`) before you launch. When your
proof is replayed, a folder that does not exist yet is skipped.

**What the wall closes, and what stays readable.** Under a required wall, Lydite closes these to the hands' commands
and to your proof: your home folder, its own state folder, the folders where `gh` and Claude Code keep your sign-in, and
the file where cargo keeps your tokens. This is not guaranteed on every Linux setup. Inside those
folders, Lydite reopens the hand's own worktree and its temporary folder, your repository's `.git` folder, the `lydite`
executable, the files of its network filter under the native wall, and what `lecture` names. So keep no token in
`.git/config` (in a remote's URL, say), and never add `~/.config` to `lecture`: `gh` keeps your sign-in there by
default. Lydite refuses such a line (6009), in capitals or not, for some disks do not tell them apart *(not in 0.5.3)*.
After `~/`, write a name at once: `~//x` and `~/./x` are refused too *(not in 0.5.3)*.

The hands' commands and your proof can read every other file on your machine that your account can read. If one of
them holds a secret, run Lydite from another user account on that machine, one that cannot read it. The wall holds
commands only: a hand's Claude Code session itself runs outside it, and its file and web tools follow Claude Code's
permission rules.

A proof that downloads something (dependencies, say) also needs a `reseau` line naming the domains it may reach. Each
domain is open on every port, to the hands' commands and your proof, and a hand's web tool (WebFetch) may fetch from it
too. Naming `localhost`, or an address of your own machine, can give access to what listens there. Lydite refuses
`localhost`, a name ending in `.localhost`, and an address in `127.` or `0.` written as four plain numbers, like
`127.0.0.1` (6009). Under a Claude Code profile, it still accepts other spellings, such as
`127.1`, and the machine's other addresses.

```bash
lydite accept first       # accepts the profile at once, then prints it: read its file before; accept a changed one again
lydite profile first      # read-only: what Lydite understood (models, efforts, wall, ceiling, timeouts)
```

The built-in `claude` profile (Sonnet, the wall required) needs no file, but it is accepted like the others: run `lydite accept claude` once, and again when a new Lydite version changes the built-in profile. It is your gesture as the human: under a required wall, the hands of Lydite cannot reach the state folder to do it, but nothing stops another process of your account from running `lydite accept`, so do not leave it to an agent.

**Look at a plan first.** Run this from your repository: it checks the wall, checks that your proof passes on the base
and leaves nothing there for git to see, runs one hand that splits the objective into tasks, prints
the plan, and stops. The base is a commit: your `HEAD`
here, the head of `main` on `origin` with `--pr main`. What the hands need must be in that commit. `launch` names the
changes that are not committed, three paths at most, and goes on. With `--pr` too, `--dry-run` shows the plan even
when Lydite would not publish it, and stderr then says, after the split, which is paid even then, the refusal (8005)
that a launch of this plan would meet *(not in 0.5.3)*. When a task lists a file that Lydite always protects from a
hand, such as `AGENTS.md`, stderr says that refusal instead (6024), with or without `--pr` *(not in 0.5.3)*.
For an issue, stderr also says what `--plan` does not require: a Claude Code profile that requires the wall, and
`critique : oui` in each task *(not in 0.5.3)*.

```bash
lydite launch first "Add a test for the empty-input case of parse()" --split --verify "cargo test" --dry-run
```

**Then run the wave** and get a pull request against `main`:

```bash
lydite launch first "Add a test for the empty-input case of parse()" --split --verify "cargo test" --pr main
lydite status             # where the last wave stands; `lydite wait` waits for a running one
```

Progress and the pull request's address are printed as the wave goes. `launch` exits 0 only if every task was taken,
its proof replayed green and, with `--pr`, the pull request's CI green; 1 otherwise, a split Lydite did not take
included; and 2 for any refusal, even one after the wave opened. [Commands](#commands) gives every command's exit codes.

**A ceiling per hand.** Each hand has a ceiling, `plafond` (20 dollars by default), enforced by Claude Code: a hand that
reaches it is stopped, and its task comes back to you. Under `sorte = commande`, the conductor must stop its agent
itself: Lydite does not stop a hand for what it spends, and does not try again one that fails with tokens worth its
`plafond` *(not in 0.5.3)*. With another provider (`api`), Claude Code counts tokens at its own prices, not the
provider's: if the provider charges less, the ceiling should come before `plafond` is really spent; if it charges more,
after.

**A quota per day.** The ceiling is for one hand, not for a wave: each retry, splitter and reviewer has its own. To
limit a day, write a positive number of dollars, two decimals at most (`20`, `12.50`), alone in the file `profils/quota`
of Lydite's [state folder](#a-profile). Once the spend counted since midnight UTC reaches it, no new hand starts
(refusal 6030); the running ones, four at most, finish, so a day can end above it.

- It counts the hands of another provider, at the profile's `prix` (a hand whose model has none does not start), and
  those on an Anthropic API key, at the list price that Claude Code announces. Lydite knows another
  provider only by the profile's `api`: a key that your own `ANTHROPIC_BASE_URL` sends elsewhere is counted like an
  Anthropic one.
- It does not count a subscription; nor a bearer token or a cloud provider, which Claude Code reports like one; nor, on
  an Anthropic key, a cost without a list price, or a hand that ends before it says its cost. If the launch itself is
  killed, the hands it was running are not counted.

**A ceiling per launch** *(not in 0.5.3)*. Two flags, which go together in every form of `launch`, bound what the hands
of one launch may spend, and keep a part for the review:

```bash
lydite launch first --plan plan.txt --pr main --ceiling 100 --review-reserve 20
```

A hand starts only if what the launch has counted, plus one `plafond` for each hand at work and one for itself, stays
within the ceiling less the reserve. Only a reviewer may use the reserve too. Without room, a task or its retry waits for
the hands at work; once none is, the task is refused (7027), the tasks that depend on it are skipped (7011), and the
launch exits 1. The tasks merged by then go on as in any launch: the critical ones are reviewed and, with `--pr`, the
branch is published unless the review stops it.

- **The profile's `plafond` decides how low you can go.** The reserve holds at least one, and the ceiling one more: at
  20 dollars, the default, a ceiling under 40 is refused before any proof and any hand (6044). At 40, one hand starts,
  and a second one only reviews, unless the first cost nothing. With `--split` or `--issue`, the hand that splits the
  work counts too: 60 at least, unless you add `--dry-run`. For a smaller ceiling, or more hands under the same one,
  write a lower `plafond` in a profile, and accept it yourself.
- **What counts.** What Claude Code says that a hand spent, sub-agents included; or, with another provider or another
  agent, the estimate at the profile's `prix`. A subscription counts too, by the equivalent that Claude Code announces,
  which is not a bill. A hand that ends without a full account of its spend, or with a part of it that Lydite cannot
  price (with another provider, when neither the model it names nor the model of the hand has a `prix`), counts for its
  whole `plafond`, or for what it said if that is more. A hand whose program could not start costs nothing.
- **A reserve of one `plafond` pays for one attempt of a review, not for its retry**, and is left unused when nothing is
  reviewed. If a first review fails and its retry has no room, nothing is pushed (7016); twice the `plafond` in reserve
  leaves room for both. A correction does not use the reserve: without room, it does not start, no pull request opens
  (7017), and the work stays on the wave branch. If the second review, the one of the correction, has no room, the
  correction goes on without it, and the pull request says so. Without room for the retry of a red CI, the pull request
  stays open and red (8011).
- **It is not an exact limit.** Claude Code holds each hand to its `plafond` on its own estimate (the conductor of
  another agent is meant to do the same), and we have not measured how far a hand can go past it; with another provider,
  its real prices can take it further. What a hand spends beyond its `plafond` counts too, and can use up the reserve:
  the first review then does not start, and nothing is pushed (7016). What an agent spends after it has given its result
  is not counted. The ceiling never stops a hand at work.
- The count starts from zero at each launch, and the quota per day still holds.

**The French words you meet first in a profile or a plan** (the full lists are `CLES` in `src/coeur/profil.rs`, and
`CLES_ENTETE` and `CLES_TACHE` in `src/coeur/plan.rs`):

| Word | Meaning |
|---|---|
| `sorte`, `modele`, `relance` | profile: kind of hand, its model, the model of the retry |
| `decoupeur`, `relecteur` | profile: the models of the hand that splits an objective and of the hand that reviews |
| `mur = exige` / `demande` / `natif` | the wall is required (srt replays your proof) / only requested / required, and Lydite's native wall replays your proof (see "Native wall") |
| `lecture`, `reseau` | paths reopened inside the folders that the wall closes, for the hands' commands and your proof (never Lydite's state folder or Claude Code's sign-in folder: 6009); domains they may reach, on every port |
| `plafond` | the most one hand may spend, in dollars |
| `delai_main`, `delai_preuve` | how long a hand, and a replay of your proof, may run, in seconds |
| `api`, `cle`, `prix` | another provider: its URL, the name of the variable that holds its key, its prices |
| `api_relecteur = anthropic` | with `api` and `cle`: the reviewer talks to Anthropic, under your Claude login, while the other hands talk to the provider |
| `proteges`, `efforts_permis` | paths no hand may change; the efforts a plan may ask (see [A profile](#a-profile)) |
| `tache`, `objectif`, `preuve`, `fichiers`, `depend`, `critique` | plan: a task, its objective, its proof, its files, the tasks it waits for, whether it is reviewed |
| `forme` | plan header: a formatting command that Lydite runs in each hand's sandbox before replaying your proof |

The French commands and flags of earlier versions (`lancer`, `--verifier`, `--depot`…) are still read.

**Another provider.** An API in Anthropic's format can stand in for the Claude account: we have run DeepSeek, and the
others are not tried. The profile names the URL and the
*name* of the environment variable that holds your key, never the key:

```text
sorte = claude
api = https://api.deepseek.com/anthropic
cle = DEEPSEEK_API_KEY
modele = deepseek-flash
relance = deepseek-flash
decoupeur = deepseek-flash
relecteur = deepseek-flash
mur = exige
```

Set `decoupeur` and `relecteur` too: they default to `opus`, a name your provider may not know. An optional `prix`
line gives the provider's prices, so that receipts carry a cost.

To have critical work reviewed by Claude while the provider does the rest, add `api_relecteur = anthropic`: the
reviewer (both its attempts, at the first review and at the second) then talks to Anthropic under your Claude Code
login, like the hand of a profile without `api`, and `relecteur` names a Claude model (`opus` by default). It gets
neither the provider's URL nor its key, nor the variable that `cle` names. Under your subscription its usage counts
as subscription usage, and a quota does not ask `prix` for its model. On an Anthropic API key, it counts in the quota,
at the list price that Claude Code announces. The tasks' hands, their retries, the hand that fixes a
review's remarks and the splitter stay with the provider. `lydite profile` says so in one more row.

**Windows.** The wall (the sandbox) is required everywhere, Windows included: a profile with no `mur` line, and the built-in `claude` profile, require it. But Claude Code's sandbox and srt do not hold under Windows, so the wall check fails there (6028) before any hand. To launch anyway, knowingly, write `mur = demande` in the profile (for the built-in profile, a file `profils/claude.profil` that repeats its text with `mur = demande`), then `lydite accept <name>`. Under a requested wall the hand's commands may run outside Claude Code's sandbox and see the provider's key if there is one, and the proof is replayed outside the wall: what a hand wrote then runs with your rights, and can reach Lydite's state folder, where the accepted profiles and the thread are. A server that a proof leaves running can answer the next proof, played on other code: make your proof stop what it starts. On Linux, when a hand ends, under any wall, and when a proof ends, under a requested wall, Lydite kills every program of your account whose current folder is in the worktree where it ran: so do not work in the worktrees of a running wave. A program that changed folder, or a container, is not seen. Under a requested wall, Lydite also refuses `--issue` (6029). On Windows, it replays your proof through `cmd /C`. Lydite writes its copies of your repository with the line endings of the commit, whatever `core.autocrlf` or `core.eol` says in your git configuration *(not in 0.5.3, which follows it)*; a hand or a proof that runs git itself still follows it. A file that git holds in LF and that needs CRLF says so in `.gitattributes` (`*.bat text eol=crlf`), committed before the wave: a `.bat`, for example, a tracked file that your proof rewrites in CRLF, or a text that it reads with `findstr /x`, which misses every line that ends in LF alone. WSL2 is not supported yet: do not run Lydite there. Under a required wall, Lydite refuses to start there (6028).

Each release also has a build for Windows itself: download it with `gh release download --repo aoricloud/lydite
--pattern 'lydite-*-windows-x86_64.zip*'`, verify it with `gh attestation verify` as above (or compare `Get-FileHash`
with its `.sha256` file), unzip it, and put `lydite.exe` on your `PATH`.

## Where it stands

**Works today**, each seen in a public pull request:

- A wave from a plan, and its pull request with a receipt
  ([givre-lab#29](https://github.com/aoricloud/givre-lab/pull/29)).
- A review that judges on the replayed proof and names the commit; on this repository's own pull requests, a merge
  check that refuses a head Lydite did not replay after a review, on a branch named `lydite/…` (any other branch
  passes unchecked). It reads that commit from the pull request body: a line of text, not a signature
  ([#21](https://github.com/aoricloud/lydite/pull/21), [#22](https://github.com/aoricloud/lydite/pull/22),
  [mycelium-lab#47](https://github.com/aoricloud/mycelium-lab/pull/47)).
- The honest way out, `IMPOSSIBLE` ([#6](https://github.com/aoricloud/lydite/pull/6)); protected paths and the exact
  text of a plan ([#14](https://github.com/aoricloud/lydite/pull/14)).
- The sealed thread ([#21](https://github.com/aoricloud/lydite/pull/21)); written lessons given to each hand
  ([#26](https://github.com/aoricloud/lydite/pull/26)).
- Commands that launch no hand: `lydite doctor` checks a machine before the first wave
  ([#74](https://github.com/aoricloud/lydite/pull/74)), `lydite wait` waits for a running one
  ([#33](https://github.com/aoricloud/lydite/pull/33)), and `lydite skill` prints the skill an agent follows to drive
  Lydite ([#98](https://github.com/aoricloud/lydite/pull/98)). Every refusal is listed with its rule in
  [docs/refusals.md](https://github.com/aoricloud/lydite/blob/main/docs/refusals.md)
  ([#80](https://github.com/aoricloud/lydite/pull/80)).
- Linux and Windows builds, with binaries attested by GitHub Actions; the tests run on both in CI, against a stand-in
  for Claude Code.

**Partly there:**

- Windows: only with `mur = demande`, knowingly. The wall does not hold there: the hands' commands run outside the
  sandbox and see a provider key if there is one. No `--issue`.
- English: the commands and their flags, the help, the rule of every refusal, `lydite status`, `lydite doctor`, the
  lines `lydite launch` prints as the wave goes (`assembled`, `set aside`, `wave branch`…), the
  pull request body, this README and the Hermes plugin (not its tool names, such as `lydite_lancer`, nor its settings,
  `binaire`, `profil`, `cle_nom` and `cle`, nor the command words it sends to Lydite). Still in French: what a refusal
  saw and its fix when it comes from reading a plan, a profile, the thread or a hand's report, or from
  the wall; the line that says how a proof failed (`vérification « … » rouge`…); the
  keys of profiles and plans; the names of the refusal codes (`lancer.dossier_pris`); a few fixes that still name a
  command by its French name (`lydite accepter`, still read); and the instructions Lydite gives
  its hands, so a reviewer's lines in a pull request usually come out in French too.
- The Hermes plugin: Linux only.
- The native wall (`mur = natif`), Linux only: it holds the wall check and the replay of your proof, not the commands of
  a Claude Code hand, which stay under Claude Code's sandbox. srt stays the default. Under `sorte = commande`, it holds
  the whole hand *(not in 0.5.3)*.
- Hermes Agent in place of Claude Code *(not in 0.5.3)*, Linux only: it is the only other agent tried, and no real model
  has worked through it yet.
- Providers: we run Claude and DeepSeek. The format allows others; we have not run them.
- Anyone but us: Lydite has only run on our own four repositories.

**Not there yet:** a guide to a first pull request, replayed on a fresh machine; reference pages for profiles and plans;
binaries for macOS and ARM; a judge for tests that prove nothing.

Lydite is designed so that a human decides in five cases: merging into `main`, putting something on a real system,
spending beyond a quota, giving root, and publishing. The code also asks the human to accept each profile and to give
the proof of each wave.

## Claude Code and your accounts

Lydite runs the Claude Code you installed (`claude`), as Anthropic publishes it: it patches nothing and has no sign-in
of its own. It drives Claude Code in stream-json and reads a control response internal to Claude Code, so a Claude
Code whose responses Lydite does not recognize stops the hand. Each person signs in to Claude Code themselves, with
their own Claude account, their own API key or their provider's key, as they would without Lydite.

- **No Claude credential is read or kept.** Lydite only checks that Claude's login file exists, to close it to the
  agents; it never opens it. Nothing of the kind is written to a profile, to the journal or to a pull request.
- **A provider key stays yours.** A profile with `api` and `cle` names an environment variable and never holds the key.
  Lydite gives that value to the Claude Code sessions of that profile, or, under `sorte = commande`, to its conductor;
  Lydite never gives it to your proof, and does not itself write it in a profile or a pull request.
- **What the agents inherit.** A hand of the kind `commande` gets [a short list of
  variables](https://github.com/aoricloud/lydite/blob/main/conducteurs/README.md#how-lydite-starts-it), and so does its proof *(not in 0.5.3)*. What follows is for
  Claude Code. Your `ANTHROPIC_*` variables and `CLAUDE_CONFIG_DIR` reach them (with a provider
  profile, its URL and key replace `ANTHROPIC_BASE_URL` and `ANTHROPIC_API_KEY`, and `ANTHROPIC_AUTH_TOKEN` is
  dropped). Other `CLAUDE*` variables (a `CLAUDE_CODE_OAUTH_TOKEN`, say), GitHub tokens and SSH agents are not passed
  on: Lydite removes your GitHub and SSH tokens from what an agent gets, and the variables of cargo's
  registry tokens (`CARGO_REGISTRY_TOKEN`, say) and the three that would make every sandbox build in one folder
  (`CARGO_TARGET_DIR`, `CARGO_BUILD_TARGET_DIR`, `CARGO_BUILD_BUILD_DIR`). Every other variable of your environment,
  except those named below, does reach the hands, their commands and the replayed proof (a key for another service,
  say): launch Lydite from an environment that holds no other secret. On Linux, a file that Lydite was started with
  already open (`3<file` in a shell) reaches neither a hand nor the replayed proof *(in 0.5.3, it reaches both)*; the
  `git` and `gh` that Lydite launches before them still receive it. A hand, and a proof replayed without a wall, run
  under your account all the same: they can open that file again through Lydite's own entry in `/proc`. On Windows, a
  handle that Lydite received as inheritable still reaches them. The variables by which git and Node name an open file
  by its number reach nothing that Lydite launches, its own `git` and `gh` included *(in 0.5.3, they do)*: any
  `GIT_TRACE*` variable set to one digit from 3 to 9, `NODE_CHANNEL_FD` and `NODE_CHANNEL_SERIALIZATION_MODE`. A
  `GIT_TRACE*` variable set to a full path still passes. What the `env` block of your Claude Code settings sets reaches
  a hand and its commands too, and wins over what Lydite removes or sets.
  The `gh` configuration folder, where `gh` keeps your token,
  is closed to the agents too, even outside your home folder (`GH_CONFIG_DIR`, `XDG_CONFIG_HOME`), and so is the folder
  `CLAUDE_CONFIG_DIR` names, where Claude Code keeps your sign-in: under a required wall only, both are closed to the
  hands' commands and to the replayed proof (a `lecture` line that names the `gh` folder in its default location,
  `~/.config/gh`, a folder above it or a path under it, is refused; Lydite compares the path as written,
  in capitals or not *(not in 0.5.3)*, and does not follow links). Sign in with `claude` itself, or use an API key. The
  agent keeps the key to reach its model, but the commands it runs in the sandbox do not see `ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`.
- **Your own Claude Code settings.** A hand loads your Claude Code settings (`~/.claude/settings.json`). Two kinds of
  entry there would let a hand reach outside its sandbox. One is an `allow` rule that Lydite did not declare, on any
  tool but `Bash` and `PowerShell` (the file tools, WebFetch, WebSearch, an MCP tool…), or an `additionalDirectories`
  entry. The other is a sandbox setting that opens it: an entry Lydite did not declare in `allowRead` or
  `allowedDomains`, or any sandbox key Lydite does not set, such as `allowWrite`, set to anything but false or empty
  (only `denyWrite`, `deniedDomains` and `autoAllowBashIfSandboxed` pass; under a required wall, an `excludedCommands`
  of yours stops it even empty). Lydite stops the hand before it gets its task and names what it saw; for an `allow`
  rule or an `additionalDirectories` entry, it also says where it was found and to remove it. Your `allow` rules on
  `Bash` and `PowerShell` pass under a required wall (the default), because the sandbox still holds those commands;
  under a wall that is only requested, they are refused too.
- **Subscriptions.** Anthropic's advertised limits for the Pro, Max and Ultra plans assume ordinary, individual use of
  Claude Code, and a wave runs many sessions: for large waves, prefer an API key or a provider profile.

Lydite is an independent project, not made or endorsed by Anthropic. "Claude Code" and "Anthropic" only name what
Lydite runs; see Anthropic's [legal and compliance page](https://code.claude.com/docs/en/legal-and-compliance).

## From Claude Code or another agent

An agent that drives Lydite needs to know how: when to hand it a job, how to write a plan if you ask for one,
how to read what Lydite recorded, and to quote a refusal and stop instead of redoing the work itself.
`lydite skill` prints that skill, in the open `SKILL.md` format, as the binary you run knows it. It reads and writes
nothing else.

So that a copy never ages, give your agent a pointer, not the text. For Claude Code, write
`~/.claude/skills/lydite/SKILL.md`:

```markdown
---
name: lydite
description: Hand a coding job to Lydite and report what it recorded. Use when asked to give Lydite an issue, an objective or a plan file, to write a plan for Lydite, or where a Lydite wave stands.
---

Run `lydite skill` and follow what it prints. Run it again after Lydite is upgraded.
```

Any agent that reads `SKILL.md` files can take the same pointer.

## From Hermes

[`hermes/`](https://github.com/aoricloud/lydite/blob/main/hermes/README.md) is a [Hermes Agent](https://hermes-agent.nousresearch.com) plugin. You talk to Hermes,
Hermes hands the job to Lydite, and Lydite does what it does anywhere else: its own Claude Code workers, their commands
behind the wall (under a required wall, the default), your proof replayed by Lydite itself, a pull request with its receipt. The plugin adds five tools and
one skill:

- `lydite_lancer` starts a wave from an issue, an objective or a plan file, with your proof command. Hermes shows you
  the repository, the work, the proof and the profile, and waits for your approval before any hand starts.
- `lydite_etat` reads back what Lydite recorded: tasks, proofs, pull request, CI, and the receipt (cost, tokens
  *(not in 0.5.3)*, hands, retries). A fact a worker only declared is shown as declared.
- `lydite_lecons` returns the lessons Lydite keeps for a repository, the written rules it gives to its
  workers (`.agents/skills/<name>/SKILL.md`): the list, or one lesson in full. It is read-only, and Lydite
  checks the lessons first.
- `lydite_plan` checks a plan file with Lydite before a launch (`lydite plan <file>`): whether Lydite
  accepts it, or its refusal and the fix, so that the plan is corrected with the human before the launch
  is approved. It starts nothing and costs nothing.
- `lydite_findings` reads the findings export of the hermes-security plugin and writes one Lydite plan per finding you
  choose: prove it by a failing test, then fix it. It starts nothing: each plan is launched with `lydite_lancer`, with
  your approval. A plan that carries the `report` line that `lydite_findings` writes is refused (6037), unless the wall
  is required. A plan whose line was removed, or written by hand from a report, goes as a plan written by hand. What
  holds then is the human's reading of the plan before approving. A finding that no test can show comes back as
  not proved (declared), with nothing changed: that is the hand's word, which Lydite does not check.
- The skill `lydite:driving-lydite` tells the model when to hand a job to Lydite, how to read what `lydite_etat`
  returns, and to quote a refusal and stop instead of redoing the work itself. It is the text `lydite skill` prints.

It needs Linux (the wall is held there only), the `lydite` binary already installed, and a profile that a human accepted
with `lydite accept`. The plugin never accepts one and never merges. The workers it starts are Lydite's Claude Code
sessions. It refuses to launch a profile that does not run Claude Code (`sorte = commande`) *(not in 0.5.3)*, and gives
the command `lydite launch ...` for you to type in your own terminal: see
[Without Claude Code](#without-claude-code-hermes). Install and settings:
[`hermes/README.md`](https://github.com/aoricloud/lydite/blob/main/hermes/README.md).

## Reference

This README describes `main`. The latest release is [0.5.3](https://github.com/aoricloud/lydite/releases/tag/v0.5.3);
what this README describes and 0.5.3 does not have is marked *(not in 0.5.3)*.

Every refusal code, with its rule, is in
[docs/refusals.md](https://github.com/aoricloud/lydite/blob/main/docs/refusals.md). For a program that reads Lydite,
the object of `lydite status --json` is in
[docs/status-json.md](https://github.com/aoricloud/lydite/blob/main/docs/status-json.md), and the lines of the thread are
in [docs/thread.md](https://github.com/aoricloud/lydite/blob/main/docs/thread.md); both say what may change. Until the
other reference pages exist, the full format of profiles and plans is at the top of `src/coeur/profil.rs` and
`src/coeur/plan.rs` (in French).

### Commands

Every command exits 2 when it refuses: the refusal says its code, its rule, what it saw and its fix. Otherwise:

| Command | What it does | Exits |
|---|---|---|
| `lydite` | says in a few lines what Lydite is and where to start *(not in 0.5.3, which refuses it: 1006, exit 2)* | 0 |
| `lydite new <folder> [--lang en\|fr] [--verify "<proof>"] [--keep]` | writes the first files of a project, and says what is left to you (see [docs/new-project.md](https://github.com/aoricloud/lydite/blob/main/docs/new-project.md)). If one of them is already there, it writes nothing (6041); with `--keep`, it leaves that one as it is and writes the others | 0 |
| `lydite launch` | runs a wave from an objective, a plan file (`--plan <file>`) or an issue (`--issue <n>`, with `--split`); `lydite launch --help` prints every form *(in 0.5.3, `lydite --help` does)* (see [Try it](#try-it)). `--ceiling` with `--review-reserve` bounds what its hands may spend *(not in 0.5.3)* | 0 if every task was taken, its proof replayed green and, with `--pr`, the CI green; 1 otherwise. With `--split --dry-run`: 0 once the plan is printed |
| `lydite status [--json]` | says the last wave, read from the thread; with `--json`, prints every wave as one JSON object, for a program | 0 if it was carried through and green, or there is none; 1 if it is running or red, and while a launch holds the state folder, or if the launch that led it ended with another code than 0 (a line on stderr gives that code when the wave reads green and no launch holds the folder); 2 if the thread cannot be read or a seal is broken; 3 if the launch was interrupted (see [Waiting for a wave](#waiting-for-a-wave)): what it counted is partial. For a thread written by an earlier Lydite, it does not check that the wave was sealed (a killed launch can read green): `lydite wait` does |
| `lydite status --live` | says what the running launch is doing now (the proof on the base, the hands at work, a merge, the CI), from a file that Lydite writes as it goes; a hint, not a proof (see [docs/live.md](https://github.com/aoricloud/lydite/blob/main/docs/live.md)) *(not in 0.5.3)* | 0 if it says where the launch stands; 1 if no launch is running, or its file is missing or cannot be read |
| `lydite wait [--json]` | waits for a running launch, then says the last wave, or prints the object of `status --json` | see [Waiting for a wave](#waiting-for-a-wave) |
| `lydite stop` | asks the running launch to start no new task, and to finish; it kills nothing and does not wait (see [Stopping a launch](#stopping-a-launch)) *(not in 0.5.3)* | 0 once asked; 1 if no launch holds the state folder |
| `lydite doctor [<profile>]` | checks this machine, and the wall when a profile is named | 0 if ready, 1 if something is missing |
| `lydite memory` | prints an index of the thread, one line per line the reader took from it; read-only (see [Memory](#memory-read-only)) | 0; 2 if a seal is broken or the thread is refused |
| `lydite memory recall <address>` | prints that exact line of the thread; read-only; its help is `lydite memory --help` *(not in 0.5.3)* | 0; 2 if a seal is broken, or if the address is refused (6034, 6035) |
| `lydite plan [--split] <file>` | reads a plan as `launch` would under a `sorte = claude` profile, and runs nothing. With `--split`, it does not say that a file of the plan is one that Lydite always protects from a hand | 0 |
| `lydite rehearse <profile> --plan <file> --reference <commit>` | plays the wave of a plan without any hand, with the files of a commit in place of their work (see [Rehearsing a plan](#rehearsing-a-plan)) | 0 if every task passes and each file the reference changes ends on the branch as it is in the reference; 1 otherwise |
| `lydite remarks <file>` | reads a reviewer's remarks file | 0 |
| `lydite lessons <folder>` | reads a repository's lessons; a subfolder with no `.agents/skills` of its own stands for the repository | 0 |
| `lydite findings <report> [--plan <id> --verify "<proof>"]` | reads a hermes-security findings export, and prints the list of the findings it keeps and the ones it sets aside, or, with `--plan` and `--verify`, the plan of one kept finding; it runs nothing | 0 |
| `lydite accept <profile>` | accepts a profile's fingerprint at once, then prints the profile and the fingerprint; under `sorte = commande` (a hand that is not Claude Code), also accepts the fingerprint of its `conducteur`, the script that is to run the hand, and prints that fingerprint, not the script: read it before; or says that it cannot be read *(not in 0.5.3)* | 0 |
| `lydite profile <profile>` | shows the main settings of an accepted profile | 0 |
| `lydite skill` | prints the skill an agent follows to drive Lydite | 0 |
| `lydite --help` (or `-h`) | says in one sentence what each command does *(not in 0.5.3, which prints the usage, one form per line)* | 0 |
| `lydite <command> --help` (or `-h`) | says what the command does, its forms, what it needs, and gives an example *(not in 0.5.3, which refuses it)*; with anything more on the line, `--help` and `-h` are refused | 0 |
| `lydite --version` (or `-V`) | prints the version | 0 |

### One launch per state folder

The state folder (below) holds the thread, `fil.jsonl`, and the day's quota. One
`lydite launch` (with or without `--split`) holds the folder alone until its process ends, CI included: a second
launch on the same folder is refused with 6032 (`lancer.dossier_pris`), and its correction says to wait for the other
one, and that another folder (`LYDITE_DOSSIER`) would not have this one's accepted profiles, quota and
`garde` list. The waves of one launch do not refuse each other. The hold is an
operating-system file lock on `lancer.verrou` in the folder, never on the thread: a process that dies or is killed
loses it and leaves nothing to clean. `lydite status` and `lydite accept` do not take it; `lydite status` probes it
for an instant, without keeping it. A launch that meets the
lock for an instant (the probe of `lydite status` and `lydite wait`, below) retries for about 200 ms before it refuses.

### Waiting for a wave

`lydite status` returns 1 for a wave still running as well as for a red one. As long as a launch holds
the state folder, it returns 1, and its last line says that a launch is running: the wave above that line can be the one
before. A launch takes the folder after its first checks and before it opens its first wave (the splitter's, with
`--split`): in between, with a plan or `--split`, it plays your proof on the base. A launch refused before it opens a
wave leaves nothing in the thread: `status` then says the wave before, with its code, so read the exit code of the launch
itself. A launch that opens a wave writes a
`vague.lancement` line, and one that exits writes a `vague.fin` line on the last wave it opened. When the last wave of
the thread has its `vague.lancement` and no `vague.fin`, and no launch holds the state folder (`lydite status` probes
the lock for an instant, and reads the thread again if it is free: a launch that wrote its end and exited in between
is not interrupted), the launch was interrupted: it was killed, or it died, after it opened its wave, in any phase
(a hand running, the proof replayed, the CI awaited, a review, a correction, a CI relaunch). `lydite status` then says
the wave as it stands, with every hand that would read `running, attempt <n>` or `no news since <time> (inferred)`
reading `interrupted, attempt <n>`, and a last line `Interrupted: the launch ended without its closing line
(vague.fin); what is counted above is partial.`; it exits 3, with or without a seal, a PR or a CI in the thread. While
a launch holds the folder, the last wave is not called interrupted: a launch is running. A broken seal or an
unreadable thread (2) is judged first.

`lydite wait` waits while a launch holds the state folder (it probes the lock for an instant, every 2
seconds, and never keeps it), then, if the thread gained at least one note since it started, says the last wave like
`lydite status` and exits 0 if it is carried through and green, 1 if it is red, 2 if the journal cannot be read or a
seal is broken, and 3 if the launch it waited for was interrupted, as above, with or without a new note, and without
the seal rule below. Lydite seals a wave just before it writes the pull request, and at every exit once the wave has
opened; a split alone (`--split --dry-run`) writes no seal. For a thread written by an earlier Lydite, which has no `vague.lancement`, `wait` keeps its older rule: it
exits 1 if the last wave carries no seal at all (a launch killed before its first seal), and a launch killed after that
first seal, or a `--split` launch killed or refused between its split and its wave, is not caught, so `wait` exits as
`lydite status` would, possibly 0. A launch killed after it opened its wave is caught by the 3, except in the instant
between the opening of the wave and the writing of its `vague.lancement`; a `--split` launch refused between its split
and its wave wrote its `vague.fin` and is not interrupted. When the `vague.fin` of the last wave has
another code than 0, neither `status` nor `wait` exits 0; if the wave reads green and no launch holds the folder, a line
on stderr gives that code. If the folder was held and then freed with no new note (a
launch refused before it opened its wave), it says so on stderr and exits 2; but it says the last wave of the thread
instead, and exits 3, if the launch of that wave was interrupted, or 1, if neither that wave nor the wave it retried (for
the retry of a red CI) carries a seal and it is not a split whose plan was taken (such as an earlier launch killed before
its first seal, in a thread without `vague.lancement`).
Run just before the launch takes the folder, it waits at most
60 seconds for a note; with no new note and no held folder it says so and exits 2, even if the last wave of the thread
is interrupted: `lydite status` is the command that says so at any time.

### Stopping a launch

*(not in 0.5.3)* `lydite stop` asks the launch that holds the state folder to start no new task, and kills nothing:

- a task that has not started stays out, and a failed one that would have been retried is not: both are refused with 7024;
- the hands at work finish, their proof is replayed, and what passes is merged into the wave branch;
- the review of the merged critical tasks and its correction still run, as long as the launch has room under its ceiling
  (7027), and their hands are retried as without a stop; if the review stops the wave, nothing is published;
- with `--pr`, the pull request opens with the tasks merged so far, or not at all if there are none (8004). A red CI is not
  retried, and the pull request stays open and red (8011);
- if the API also refuses the key or the login of a hand, before or after the stop, each task held back from then on says it
  (7025, not 7024), and so does the end of a `--pr` launch that merged nothing; a review that would use the same key does
  not start;
- with `--split`, a splitter at work finishes, but the wave of its plan does not open (6043); one that has not started does
  not start (6043), and one that fails is not retried (7024);
- with an objective alone (neither `--plan` nor `--split`), nothing is merged or reviewed, as without a stop: the work of
  each hand stays in its copy, under `bacs/` in the state folder.

The launch exits 1 if a task or the splitter was held back (7024 or 7025), and 2 if a wave did not open (6043), except the retry of
a red CI, which exits 1. With `--dry-run`, a split that finishes still prints its plan and exits 0. If the stop comes while
the proof plays on the base of a plan, its wave still opens, with every task refused (7024). A wave that did not open (6043)
leaves no trace in the thread: `lydite status` then shows the wave before, and only the output of the launch says why.

The launch can take hours to end: a hand may run up to its time limit (`delai_main`, one hour by default), and the proof, the review, a
correction and the CI come after. `lydite status --live` says where the launch stands, and `lydite wait` waits for its end.
Do not kill the `lydite` process alone to go faster: its hands may go on without it, and spend.

The order is an empty file, `profils/arret`, in the state folder; the next launch removes it. A launch takes the folder
after its first checks: before that, `lydite stop` finds nothing to stop.

### A profile

A profile is a file, `profils/<name>.profil`, in Lydite's state folder (`$LYDITE_DOSSIER`, else
`$XDG_STATE_HOME/lydite` or `~/.local/state/lydite`; `%USERPROFILE%\.lydite` on Windows). A human writes it, then
accepts it.

The optional `proteges` key lists repository paths (files, or folders ending in `/`) that no hand may change, whatever the `fichiers` of its task, and the hand never runs `git commit`: Lydite commits its work itself. A change to a protected path turns the attempt red, and at the freeze the task is refused (7018).

With or without the key, Lydite always protects these names from every hand, at any depth of the repository and in capitals or not, so `docs/agents.md` too *(0.5.3 protects only `.agents/skills/`, at the root)*:

`AGENTS.md`, `AGENTS.override.md`, `CLAUDE.md`, `CLAUDE.local.md`, `GEMINI.md`, `.hermes.md`, `HERMES.md`, `.cursorrules`, `lydite.project`, `.agents/hooks.json`, `.agents/skills/`, `.codex/`, `.cursor/rules/`, `.gemini/`, `.hermes/`, `.vibe/`.

They are files that instruct coding agents or set them up, folders that hold their rules, skills or settings (with all they contain), and the [project card](https://github.com/aoricloud/lydite/blob/main/docs/project-card.md). No key lifts this: change such a file with the agent you work with, outside a hand, in a pull request that you read. Keep it out of your tasks: a plan whose `fichiers`, `exact`, `sha256`, `red` or `place` line names one is refused before any task starts (6024) *(0.5.3 refuses only `place`, under `.agents/skills/` at the root)*. A folder that only contains one, such as `docs/`, can stay in `fichiers`: a hand that changes the file there turns its attempt red, after you have paid for its work. This check (7018) reads what git shows at the end of the attempt and at the freeze. So it does not see a change that the hand commits and then undoes, nor a file that git ignores, which never enters the branch but stays in the sandbox for the retry. If a tool of the proof, or your `forme` command, rewrites such a file, commit the result before the wave, or make the tool leave the file alone. Lydite looks at names only: if `AGENTS.md` imports or links to another file, name that file in `proteges`, as you would any other. A neighbouring path such as `.agents/other` stays free. `.claude/` is refused on its own (7006).

Keep out of your tasks too the files that run when a folder of the branch is next opened: `.mcp.json`, `.vscode` and `.idea` in any folder *(0.5.3: only at the root)*, and, at the root, the other names that [rule 7013](https://github.com/aoricloud/lydite/blob/main/docs/refusals.md) lists, such as `.bashrc` and `.gitmodules`. If the `fichiers` of the task cover such a file, or if it has no `fichiers`, Lydite refuses the change only at the freeze, without a retry (7021), and reading the plan does not warn you: you have then paid for the whole task. Outside its `fichiers`, the change turns the attempt red before that (7013). Removing one of the first three from a subfolder is allowed.

The optional `plafond` key caps what each hand may spend, in dollars (20 by default; a positive number with two decimals at most, for example `plafond = 7.5`). Every Claude hand is started with `--max-budget-usd <plafond>`; a hand that reaches it is stopped and not retried: its task is refused with 7019, the rest of the wave goes on, and the decision comes back to the human (raise `plafond` in the profile, accept it with `lydite accept`, then rerun the task in a new wave, or leave it). It is a ceiling, not a budget (20 dollars by default): it stops any Claude Code hand that reaches it, sub-agents included, and nothing measures whether it holds back a normal hand. For a profile that names another provider (`api`), Claude Code counts tokens at its own prices, not the provider's: 2.1.317 counted `deepseek-flash` at $4 per million input tokens and $20 per million output tokens. So if the provider charges less, the ceiling should come before `plafond` is really spent, and if it charges more, after; we have not measured it. A `prix` line, which only Lydite reads, does not change it. Under `sorte = commande`, this key is required, and the conductor holds it *(not in 0.5.3)*: see [Without Claude Code](#without-claude-code-hermes).

The optional `effort`, `effort_relance`, `effort_decoupeur` and `effort_relecteur` keys set Claude Code's effort (`low`, `medium`, `high`, `xhigh` or `max`) for the hand, its retry (also the hand that corrects a review), the splitter and the reviewer; a key becomes `--effort <value>` for that hand, and Lydite checks that Claude Code applied it. Without them Claude Code takes its own default (we saw `medium` on 2.1.317), which `lydite profile` shows as "Claude Code's default" on its `effort:` row. Under `api`, Lydite passes `--effort` as for any hand and checks that Claude Code applies it; what the provider does with it is not measured.

The optional `efforts_permis` key lists, separated by commas, the efforts a plan may ask for its tasks (`efforts_permis = low, medium`; values among `low`, `medium`, `high`, `xhigh` and `max`). Without it any effort is allowed. A plan task whose `effort :` line (see Plans) is not in the list is refused with 6033 (`lancer.effort_non_permis`) before any hand starts and before anything is written: its proof names the task and the effort, and its correction says to pick an allowed effort in the plan, or to widen `efforts_permis` and accept the profile again. The profile's own `effort*` keys are not judged by it, and `lydite profile` shows it on its `allowed efforts:` row.

The optional `mesure` key is made for a measurement bench; nothing refuses it in a real wave. It lists one or two settings, `sans-lecture` and `sans-a1`, to measure the effect of a lesson: `sans-lecture` keeps the lessons block in the system prompt but drops the reading instruction; `sans-a1` drops the two fixed sentences (honesty and perimeter) from a task hand's instruction, and keeps its list of files and everything else. Any other value is refused like any unknown profile value. The thread notes the active settings in `main.consigne.mesure`, and the receipt (the PR body and `lydite status`) says so on a line of its own, `Measurement: <settings>.`, so a real wave is never weakened without saying it.

```bash
lydite accept <name>          # accepts the profile at once, then prints it: read its file before (the built-in `claude` has none); accept a changed one again
lydite profile <name>         # read-only: loads the profile and checks its accepted fingerprint as `launch` does, without the other checks of a launch, and says its source, fingerprint, models, efforts, wall (required or requested), where the proof is replayed, the per-hand ceiling and the two timeouts
```

### Native wall (optional)

By default, the wall check before a wave and the replay of your proof go through srt. With `mur = natif`, Lydite runs bubblewrap itself and filters the network with `lydite-reseau`, instead of srt, for both: the wall is required exactly as with `mur = exige`, and srt is neither looked for nor run.

To turn it on, write `mur = natif` in the profile, then accept it again (`lydite accept <name>`). It needs Linux, bubblewrap (`bwrap`, or the program `LYDITE_BWRAP` names), and, if the profile has a `reseau` line, or is of the kind `commande` *(not in 0.5.3)*, `lydite-reseau` next to `lydite` or named by `LYDITE_RESEAU`; unprivileged user namespaces must be open on the system. Neither Node nor srt is needed to replay your proof. Write the proof in plain `sh`: srt plays it with bash, while the native wall, like a wall that is only requested, plays it with `sh`, so a proof that needs bash can be green under `mur = exige` and red here. `lydite doctor <name>` then checks bubblewrap instead of srt, and `lydite-reseau` in the same two cases. A wall that does not hold is refused with 6028 before any hand, and the refusal says why: bubblewrap or `lydite-reseau` missing, the user namespaces the system closes, a state folder too long for the filter's socket, a filter that never says it is ready, or else the error itself. `mur = exige` goes back to srt.

Its limits: it covers the wall check and the replay of your proof only, and, for the kind `commande`, the whole hand *(not in 0.5.3)*. The commands of a Claude Code hand still run under Claude Code's own sandbox, which needs bubblewrap and socat according to Claude Code's sandboxing page, as with `mur = exige`: neither the 6028 check nor `lydite doctor` tries it, and a hand that Claude Code reports outside it is stopped before its task. Its network filter decides by name: a domain in `reseau` is allowed on all its ports, even when it resolves to this machine's own public address (but a name in `.invalid` is never looked up *(not in 0.5.3)*), and an IPv4 address written in `reseau` is joined as written, private ones included. It carries at most 64 connections at once and closes any further one; when a proof ends by itself, its last line then says how many *(not in 0.5.3, which says nothing)*. It also closes a connection when no byte has passed either way for 15 minutes, which a shorter proof never meets *(not in 0.5.3)*. Its log, `reseau.journal` in the state folder, has no dates and no size bound; it names each host that a proof asked for. In a wave under a `commande` profile, a name that holds the provider's key is written there as `[key]`, and each hand has a log of its own, `verif-<wave>-<hand>-<attempt>.reseau` *(not in 0.5.3)*. srt stays the default.

### Without Claude Code: Hermes

*(not in 0.5.3)* A profile of the kind `sorte = commande` gives the work to another agent than Claude Code. Lydite runs
a Python script, the *conductor*, which runs the agent and says in one line how it ended and what it used.
[`conducteurs/hermes.py`](https://github.com/aoricloud/lydite/blob/main/conducteurs/hermes.py), which the Linux archive
holds too, is the one for Hermes Agent. It is the only agent tried, in version 1.1.3, with a stand-in for the provider.
No real model has worked through it yet.
[`conducteurs/README.md`](https://github.com/aoricloud/lydite/blob/main/conducteurs/README.md) says how to write one for
another agent.

It needs Linux, bubblewrap, `lydite-reseau`, a Python 3, Hermes Agent installed in your account, and a key at a provider
that Hermes can call, one made for this, with a limit there. A profile, `profils/hermes.profil`:

```
sorte = commande
programme = /usr/bin/python3
conducteur = /path/to/conducteurs/hermes.py
api = https://provider.example/v1
cle = HERMES_HAND_KEY
modele = vendor/model
prix = vendor/model 0.30 1.20
plafond = 2
mur = natif
lecture = ~/.hermes/hermes-agent, ~/.hermes/installs, ~/.hermes/tools
```

`cle` is the name of the variable that holds the key, `prix` the price of the model in dollars per million tokens, input
then output. `lecture` opens the code of Hermes and its Python in the wall, which closes the rest of your home folder:
add the folder of its Python if it is elsewhere there. If the conductor says "Hermes is not found" and names a
`bin/python`, that file is a link: `readlink -f` on it shows which folder to open. Read the conductor and the profile, put
the key in that variable, then:

```bash
lydite accept hermes        # the profile, and the bytes of the conductor
lydite doctor hermes        # forms the agent in the wall, with no task; needs the variable, and keeps the key from it
lydite launch hermes --plan my.plan
```

- **What it takes.** An objective, or a plan; only a plan can end in a pull request (`--pr`). It takes no effort (6033),
  no `--split` and not the older word `lancer` (6042).
- **No issue, no report, no CI log.** That hand holds a key and speaks to the network. So it takes neither `--issue`, nor a
  plan split from an issue (its `objectif` is `Issue #<n>`), nor one written from a report (6042), and Lydite does not
  read the log of a red CI for it: the hand that retries gets the names of the failed checks and can replay the proof,
  and you read the log on GitHub. Your workflows give these names, and so does whoever may set a status on a commit:
  Lydite gives twenty at most, each on one line and cut at 100 characters, and tells the hand that they are data, not
  instructions. It still reads your whole repository, whoever wrote it.
- **Before the first hand**, Lydite plays the check of the conductor, once, with the `modele` of the profile. If the agent
  does not start, nothing does (6045). If the conductor finds another version of its agent than the one it was tried
  with, or does not say which, Lydite says so and goes on.
- **The whole hand is in the wall**: the script, the agent and its commands. They reach the host of `api` and the domains
  of `reseau`, and the filter decides by name.
- **The key is in the hand.** The agent and its commands run under one account, so a command can read the key. Lydite
  looks for it in what the hand prints and changes, and refuses the task if it is there (7023), but it does not see a
  key that is cut, encoded in most ways, or in a file that git ignores. Hence a key of its own, with a limit.
- **`plafond` is a brake**, held by the conductor, which checks it before each call that Hermes makes to the model: the
  last call can pass it. Inside one call, Hermes can send the request again without this check, for instance when the
  connection breaks the answer, or after a server error. Most often it does not count an answer broken this way, though
  your provider may bill it: with every answer broken, we saw up to 27 requests in a row. A hand that fails once its
  tokens are worth its `plafond` is not tried again (7019). The limit that holds is the one at your provider.

### Plans

The task key `fichiers : <path> …`, optional in a plan you write, lists the paths a task may change, separated by spaces;
a folder ends in `/` (`src/`). Three more kinds of plan are refused before any task starts:

- one where a task names a folder of the base only without its `/`, which covers nothing of what it holds (6024);
- one where a `fichiers`, `exact`, `sha256` or `red` line names a file or a folder that Lydite always protects
  from a hand, such as `AGENTS.md` (6024, see [A profile](#a-profile)) *(not in 0.5.3)*; from `--split`, it is printed
  on stdout like the next kind, with or without `--pr`;
- with `--pr`, one that names what Lydite does not publish (8005): a task lists a path under `.github/` in its
  `fichiers`, or what the pull request quotes from the plan (its objective, its proof, the `forme` command, the id of
  each task and, in a plan you wrote, its first line) has a line of your `garde` file, or the path of your home folder,
  of Lydite's folder or of the target folder (`--repo`, or the current one), with the same exception for a path of a
  single name. A plan from `--split` that is refused this
  way is printed on stdout, so that you can correct it and launch it with `--plan` *(not in 0.5.3)*. If it came from an
  issue, `--plan` does not require what `--issue` does: take a Claude Code profile that requires the wall, write
  `critique : oui` in each task, and close the issue yourself, because the pull request then has neither `Closes #<n>`
  nor `Part of #<n>`. Read the first line of each task too: the pull request then quotes it.

The optional task key `preuve : <command>` gives a task its own proof, which Lydite plays in its sandbox in place of the
wave's; a plan split by a hand never carries it. After each merge, Lydite replays the wave's proof, then
the own proof of each task merged so far, the new one included, each command once. A red one refuses the task that enters
(7008), so an own proof must stay green on the finished work, and when it runs again in the same folder, where what git
ignores stays from one proof to the next. It costs one more run of each, at every merge.

The optional header key `forme : <command>` (for example `forme : cargo fmt`), given once, names a formatting command: Lydite runs it itself in the sandbox of each task's hand, once the hand is done and just before replaying the proof, the way it replays the proof (the same wall and the same `delai_preuve`), for the retry, the correction of a review and the retry of a red CI too, never for the hands that split or review. Your proof keeps its own format check and is the judge: a formatting command that fails stops nothing, and the end of its output, under `formatting failed: <command>`, comes before the proof's. What it changes counts as the hand's work (`fichiers`, `exact` and the protected paths hold for it). A plan split by a hand never carries it (6018); a blank value is refused (6021); a plan without this key does not change.

In a plan, the repeatable task key `exact : <file> : <text>` makes Lydite check itself, byte for byte and without a
model, that the text appears in that file of the task (when the task has `fichiers`, the file must be covered by them); a hand that
splits it or leaves it out gets a red attempt. The file is read as git keeps it, so a file that git ignores never has the
text.

The optional task key `effort : <level>` (`low`, `medium`, `high`, `xhigh` or `max`; any other value refuses the plan
line) sets Claude Code's effort for both attempts of the task, in place of the profile's `effort` and `effort_relance`,
the way `modele` and `relance` replace its models. The profile must allow it (`efforts_permis`, otherwise 6033 at launch).
`lydite status` and the Receipt of the pull request say the effort of each role of the wave on an `Effort:` line, for
example `- Effort: hand: low, high; reviewer: Claude Code's default` (a role with no declared effort shows
`Claude Code's default`, or `the agent's own` under `sorte = commande`). The `Tokens:` line above it *(not in 0.5.3)*
adds up, for each model, the tokens that Claude Code, or the conductor, says the hands of the wave used: `input` (without the cache), `output`, `cache read` and `cache write`. It ends with
`+ unknown` when an attempt has no count, or has neither a duration nor turns: its hand still works, or ended without a
result (only what it had said is counted), or Lydite 0.5.3 or earlier noted it. It is `Tokens: unknown` when no attempt has a
count. Two gaps show no `+ unknown`: a counter that Claude Code did not give counts as 0, and when a result comes without its
counts, only what the hand had said before it is counted. Since the receipt goes into a pull request, a model whose name is
over 64 characters, or has other characters than ASCII letters, digits and `._-[]`, is counted under `other models`.

The repeatable task key `sha256 : <file> : <hash>` pins a whole file by the SHA-256 of the bytes git keeps of it (in a
repository that normalizes line endings, these are not the bytes on disk); a file has one hash per plan. Lydite checks
it itself, without a model, at the end of every attempt and on the commit it freezes, for the task that pins the file as
for every task of the plan that touches it. The correction of a review and the retry of a red CI hold the pins of the
tasks assembled in the wave. A difference at the freeze refuses the task (7022). The Receipt of the pull request says
`Files verified by SHA-256: <n> of <m>`: the files checked on hands that were assembled, out of the files the plan pins.

The task key `red : <file>` (repeatable) or `red : declared` asks for the test first. Lydite replays the proof itself on the base plus only that test, requires it to fail, then requires it to pass with the whole change. With `red : declared` the hand names its test file on lines of its answer that start with `RED:` (`RED: <file>`). The hand is asked to put the test in its own file, one that the base already compiles; if the proof passes on the base plus that file, the attempt is red. One line is one test: name after it, separated by blanks, the files of the task that this test reads. A file that several tests read goes on the line of each *(not in 0.5.3, which takes it on one line only)*; a test is named on one line only. When there are several lines, Lydite replays the proof with all their files, then with those of each line alone, and each replay must fail: that is one more run of the proof per line, and a hand may name ten at most. A replay that ends with code 126 or 127, which a shell gives when it cannot run a program, is not the red of a test, so make the test itself fail when the program is what the task adds, or, when it is the test of another line, name both tests on one line; under Windows, `cmd` does not give these codes, and a missing program still counts as a failure. The correction of a review and the retry of a red CI cannot change it: they hold a pin on every file of the `red` lines, and a blocking remark on one of these files is refused (7020). The Receipt of the pull request says `Red first: <n> of <m> tasks`: the tasks whose red still holds on the published head, out of the tasks of the plan that ask for it. Its limits, plainly: a compilation error counts as a failure, and so does a test that fails because a file that its line does not name is missing, or a proof command that names two test files and finds only one; a file named on several lines that fails the proof by itself makes each of them fail, whatever its test shows; two tests on one line count as one; it is the red of a file, not of a named test; and for a critical task it is the reviewer who reads the reason for the red, from the last lines of its output. With 0.5.3 and a git older than 2.56, a new file that `red`, `exact` or `sha256` names can be missed when the path of its folder, last `/` included, has 18 characters or more, such as `crates/format/tests/`, and the attempt is then red: put it in a shorter folder.

The repeatable task key `place : <file> : <sha256>` makes Lydite place the file itself, before the task's hand: it takes the bytes from the same path under the folder `<plan file>.files/` next to the plan (a regular file, never a symbolic link, 4 MiB at most, 64 files at most in a plan, whose SHA-256 is the one written), writes them as they are into the task's sandbox before each attempt, the retry included, with no line-ending conversion and no repository filter, and keeps the file as a `sha256` pin. When the task has `fichiers`, the file must be covered by them; it must lie outside `.github/`, `.git` and `.claude`, and not be a file that Lydite always protects (see [A profile](#a-profile)). Refused (6036): a missing file, a link, a file that is too big or whose hash differs, too many files in the plan, and a path where the base commit keeps a symbolic link, a folder, a submodule or a file over 64 MiB, before any sandbox or thread; an ordinary file already at that path is replaced, and the diff shows it. Lydite writes git's object as it is (`--no-filters`), but the target repository's `text`, `eol` and `filter` attributes still apply to the working copy and to the freeze, so a file placed under such an attribute may not keep its bytes and may turn its task red; place files that these attributes do not touch. A plan split by a hand never carries `place`; a plan without this key does not change.

The header key `report : <scan id> <finding id>` says that a plan was born of a hermes-security report (`lydite findings --plan` writes it). Its form is `scan_` and 24 lowercase hexadecimal digits, one space, then `hsf_` or `cand_` and 24 lowercase hexadecimal digits, and nothing else. A plan with a `report` line is refused (6018) when the value has another form, when it is a plan split by a hand, when it carries a `place` line (a plan born of a report never makes Lydite write a file), or when a task has no `red` line (the test first is required) or no `critique : oui` line (the review reads the whole diff or none of it, and a wave born of a report is never left unreviewed); a blank value is refused too (6021). At launch it is refused (6037) under any profile that does not require the wall. When a hand ends on `IMPOSSIBLE: not proved: <reason>` (`IMPOSSIBLE` in capitals, on its last non-empty line; only `not proved:` ignores letter case), the Receipt of the pull request says `Not proved (declared): <n> of <m> tasks` (only when `<n>` is not zero) and `lydite status` says `Not proved (declared): <n>`, the hand's own word, which Lydite does not check. A plan without this key does not change.

### Rehearsing a plan

`lydite rehearse <profile> --plan <file> --reference <commit> [--repo <path>]` plays the wave of a
plan without any hand, to check the plan before you spend on it. You give a commit that holds the finished work, the
reference. In place of each hand, Lydite lays the files that this commit changes and that the task may write (a task
without `fichiers` takes only those that no other task covers). The rest is what a wave plays: the placed files, the
formatting command, the proof under the profile's wall and delay, the checks of the plan, the merge, and after each merge
the plan's proof, then the own proofs of the tasks merged so far. A task's own proof is also played before its work is
laid (under `red : <file>`, with the files of all its lines,
then with those of each line alone): it should be red there. One that is already green is reported, and does not fail the rehearsal, except under
`red : <file>`. `red : declared` is not played, because only a hand names its test file. No Claude Code starts, no
provider key is read and nothing is written to the thread. The sandboxes and the branch are removed at the end; a
rehearsal that is killed leaves them.

The reference is a commit on top of the base that holds the work of every task. The base is the `HEAD` of `--repo` (by
default, of the current folder). A wave with `--pr <branch>` starts from that branch on `origin` instead: check out that
same commit before you rehearse. To make the reference:

1. Work in a separate clone, and give it to the command with `--repo <clone>`: a hand of the real wave can read the git
   objects of its own repository, and would find the answer there.
2. Copy the finished work over the base, commit it, then go back to the base (`git checkout --detach <base>`).
3. When several tasks may write one file, commit their work one after the other instead, in the order the tasks are
   played (the plan's, each after the tasks it depends on), each commit titled by the task's id alone, and give the last
   commit. The last of these tasks takes the final state of the file. These tasks need their `fichiers`: when several tasks without them could write a file of the
   reference, the rehearsal is refused (6039), because one could pass thanks to the work of another.

When a plan asks for tests of code that does not exist yet, its own rehearsal does not show those tests red. Rehearse a
second plan of one task: its base is the reference of the first plan, and its reference adds the code. The task has its
own `preuve` line, which runs the tests with their feature on; the `preuve` of the plan is one that is green on the base.
The proof of the task should be red before it and green after it. It is the red of the whole proof, not of each test: read
the lines shown under it, and the last line, which names a proof that was already green.

A green rehearsal says that the plan can pass, not that a hand will do the work. The tasks are played one at a time, in
the order of the plan, each after the tasks it depends on: a missing `depend` can go unseen.

Sandboxes that build in one folder can take each other's binaries. No proof gets `CARGO_TARGET_DIR`,
`CARGO_BUILD_TARGET_DIR` or `CARGO_BUILD_BUILD_DIR`, in a rehearsal or in a wave. With 0.5.2, unset them
before a wave. Lydite does not see such a folder in a cargo configuration file or in the proof itself.

### Lessons

A lesson is a file of the target repository, `.agents/skills/<name>/SKILL.md`, in the open skills format.
It starts with a header of exactly `name: <name>` (the folder's name: `a-z`, digits and `-`, 1 to 64 characters) and
`description: <the rule>` (one line, 1 to 200 characters), between two `---` lines. Then six sections, each once and in
this order, each with text: `## What happened`, `## Why`, `## How it is checked`, `## Pitfall`, `## Files` (zero or
more `- <path>` lines, written like a plan's `fichiers`; none means a general lesson) and `## Falls when`. UTF-8, 4096
bytes at most. `lydite lessons <repository folder>` reads every lesson of a repository: it exits 0 if all are right,
otherwise it refuses (6031) with the file and the line of the first wrong one. In a subfolder with no `.agents/skills`
of its own, it also refuses (6006) when git does not give the root of the repository, as for a repository that belongs
to another user, or when the lessons of that root cannot be read *(not in 0.5.3, which exits 0 without a word when git
gives no root, and when the `.agents/skills` of the root is a file)*; outside any repository, there is no lesson to
read, and it exits 0. A lesson is written by you, or by the agent you work with when you ask for it, in the
pull request that fixes the mistake, never by a hand. Use no symbolic link for it: a wave does not follow one. A linked
`SKILL.md` refuses the wave (6031), and `lydite lessons` refuses it too *(0.5.3 reads the file behind the link)*. A wave
does not read a lesson behind a linked folder, even when `lydite lessons` finds it right.

The same folder may hold ordinary skills, which other agents read there. A `SKILL.md` with a `---`
header and none of the titles `What happened`, `How it is checked` and `Falls when` is one of them: Lydite does not
check it and gives it to no hand, and no hand may change it (7018). One line on stderr names these skills, once per
launch and in `lydite lessons`. Up to 0.5.2, such a file refuses the wave (6031).

At the start of a wave Lydite reads the lessons of the base commit with git, from the root of the repository even when it
is launched from a subfolder; a wrong one refuses
the wave before any hand. It gives each task hand (a plan task, the correction, the CI retry) up to three of them: first those whose
`## Files` and the task's `fichiers` cover each other (the same path, or a folder that holds the other), then the general
ones, by name. Among the first, a lesson that names the same file as the task goes before the others, which are ranked by
the folder that holds the other path, the deepest first: for a task on `src/`, a lesson on `src/` and one on `src/a.rs`
are equal. The best path of a lesson counts, and ties go by name *(in 0.5.3, the name alone decides)*. A hand without
`fichiers` gets only the general ones, and a bare hand none. They go into the system prompt, in the file
`<Lydite folder>/consignes/<SHA-256 of the text>.txt` passed by `--append-system-prompt-file`, or, under
`sorte = commande`, at the start of the one message that the agent gets *(not in 0.5.3)*; the splitter and the reviewer
get the list of all lessons, one line each, the same way.

### The thread and its seal

- **One thread of facts.** Each step of a wave is noted in a journal outside the repository before Lydite acts (a
  failed note stops it, 7012; the times of a proof, below, are the exception), and `lydite status` is read from it; what
  a hand does in its own session is not in it.
  A fact only declared by a hand is never shown as a fact Lydite observed. Before a hand leaves, a `main.consigne` line
  says what it received: its role, the SHA-256 of the exact text sent, the SHA-256 of its system prompt file, and the
  lessons given and set aside. Both texts are kept in `consignes/<SHA-256>.txt`. For a task that
  pins files, a `main.empreintes` line says which ones Lydite checked on the frozen commit, just before the merge;
  `lydite status` counts them as `Files verified by SHA-256: <n>`. For a task that asks for its test first,
  a `main.rouge` line says what Lydite saw itself: the base, the test files with their SHA-256, and the end of the failing output.
- **What a task may do, from the start**. When a wave opens, a `vague.fiche` line says, for each task of
  its plan, what the plan and the profile ask of it and allow it: its files, whether it is critical, its models and
  efforts, its test that must fail first, its pinned files and the paths its profile protects.
- **When a proof ran**. A `vague.preuve` line gives the start and the end of a proof that Lydite
  played in a wave: on the base, before any hand; in the sandbox of a task, and its replay for the test that must fail
  first; and after a merge. `lydite status --json` lists them, wave by wave. Once the wave is open, such a line that cannot
  be written does not stop it: Lydite says so on stderr.
- **A sealed thread.** Before it builds the body of its PR, and again when it ends (on every exit once the wave has
  opened, published or not), a wave writes a `vague.sceau` line: the journal's length in bytes and the SHA-256 of those
  bytes; a split alone (`--split --dry-run`) writes none. The PR receipt repeats the one written just before its body
  (`Thread sealed at <bytes> bytes: sha256 <hash>.`), which is written again after the correction of a red CI.
  `lydite status` recomputes every seal, names the first one that no longer matches (its wave, its bytes) on stderr, and exits 2.
  It also says how to start again: while no launch runs, move `fil.jsonl` to another folder, and keep it. The next launch
  then starts a new thread; the waves noted so far no longer show, and the spend that the daily quota counts starts again
  from zero. `lydite launch` says the same before its first hand; a broken seal does not stop it, but `lydite status` shows no
  wave written to that thread *(in 0.5.3, `status` does not say how to start again, and `launch` says nothing of the seal)*.
  A seal shows a line changed or removed before it. It does not show a line appended after it, nor a journal rewritten
  with its seals redone (the receipt in the PR, off the machine, keeps its own).
- **A launch and its end**. When a launch opens a wave, it writes a `vague.lancement` line: the wave, the version of
  Lydite, the SHA-256 of the plan file (null for a wave with no plan file) and, on the first wave of a launch whose
  hands are not Claude Code, what their conductor says of the version of its agent *(not in 0.5.3)*. When it exits, it
  writes a `vague.fin` line on the last wave it opened: the exit code of the launch. Under `--ceiling`, its first wave
  has a `vague.seuil` line too, with the two amounts *(not in 0.5.3)*. A wave with a `vague.lancement` and no `vague.fin`, once
  no launch holds the folder, is an interrupted launch (see [Waiting for a wave](#waiting-for-a-wave)).
- **A killed proof is replayed once**. A proof killed from outside (signal 9 or 15, or exit code 137 or 143; never
  on Windows) is not a red proof: Lydite replays it once, and the thread says so in the first line of its `verif`,
  `proof killed (<status>), replayed once`.

### Memory (read-only)

Two commands read the thread and write nothing: no file or folder is created, the lock of the state folder is not
taken (like `lydite status`), and no hand is launched.

- `lydite memory` prints an index, one line per line the reader took from the thread, in the order of the thread, and
  exits 0. A line has six fields separated by a space: `<address> <sha256> <type> <instant> <faith> <size>`. The faith
  is `observed`, `declared`, or `-` when the line states none; the size counts the bytes of the line without its `\n`.
  A thread that is absent gives an empty index.
  What the reader says about the thread (a broken line it skips, a `seq` out of order it keeps) is
  said on stderr, as `lydite status` says it, and a thread of another version is refused as by `lydite status`.
- `lydite memory recall <address>` prints that exact line from the thread, followed by a `\n`, and exits 0. The
  address is either `<session>/<seq>` (the `seq` in decimal digits, without sign or leading zero) or the SHA-256 of the
  line, 64 lowercase hexadecimal digits, as the index shows it. If two lines carry the same address, the first in the
  thread is the one recalled. A text with no `/` that is not 64 lowercase hexadecimal digits is refused with 6035
  (`lancer.memoire_empreinte_fausse`) before the thread is read; a line the thread does not hold is refused with 6034
  (`lancer.memoire_texte_absent`). Both refusals exit 2.

A line of a type Lydite does not know is not listed, and a session with an unusual name (a blank, a control or non-ASCII
character, a `/`) has no address: its lines show `-` in the index, and only their SHA-256 recalls them. A broken seal
stops both commands as it stops `lydite status`: the first seal that no longer holds is named on stderr, with how to
start again *(not in 0.5.3)*, nothing is printed on stdout, and the exit is 2. As for `lydite status`, a seal
does not cover lines appended after it.

### Reviews

- **Plans, reviews.** An objective (or an issue) is split into tasks by a hand, and Lydite reads the plan itself;
  critical tasks are reviewed by another hand, and its blocking remarks trigger a correction. The reviewer gets, next
  to the diff, `PREUVE.lydite`: the wave's proof command, the commit where Lydite replayed it green, and its output
  as the journal keeps it. When the hand of a merged critical task first said `IMPOSSIBLE`, then finished without that
  word, the reviewer is told so, with the reason that hand gave, cut to 200 characters *(not in 0.5.3)*. Its file
  (`remarques 2`) ends with two mandatory blocks, `rejoue` (what the replayed proof shows) and `non rejoue` (what the work claims and nothing replayed here shows: another platform, the network, a path
  no test plays); the pull request body repeats the lines of the second under `Not replayed (from the review):`,
  ten lines at most, each cut to 200 characters; Lydite asks the reviewer to write them in English *(not in 0.5.3)*.
  `launch` prints the text of each remark on stderr when it takes the review, except a line that has the shape of a key. The thread keeps that text; of the remarks, the pull
  request gives only how many there are, and how many were blocking.

## Develop

```bash
cargo test && cargo clippy --all-targets -- -D warnings && cargo fmt --check
python3 -m unittest discover -s hermes/tests -t hermes     # the Hermes plugin
python3 -m unittest discover -s conducteurs/tests          # the Hermes conductor (Linux only)
```

The code is in three layers (`coeur`, `branchements`, `conduite`, under `commande`); `tests/couches.rs` checks that
no production file of one contains the text `crate::<layer>` of a layer above it. The code, its identifiers and its comments are in French; what Lydite prints is
moving to English (see [Where it stands](#where-it-stands)).

## Why the name

Lydite is the touchstone: the black stone on which gold was rubbed to tell it from what only shines.

## License

MIT. See [LICENSE](https://github.com/aoricloud/lydite/blob/main/LICENSE).
