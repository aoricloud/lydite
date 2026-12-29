# The project card: `lydite.project`

A project card is a small text file at the root of a project's folder. It tells a program what to show for this project:
its name, where its repository and its state page are, and the check that proves it. `lydite new` writes it
*(not in 0.5.3)*.

**Nothing runs from it.** `lydite new` writes it, and, when one is already there, looks in it for the check, to tell you
if it is missing. No other command of Lydite reads it: not to launch, rehearse, accept or judge. The proof that counts
is the one of the launch (`--verify`, or the plan), and the limits are those of the profile you accepted.

```text
nom = herbarium
depot = .
etat = STATE.md
# The check, the same as in AGENTS.md: if one changes, so does the other.
preuve = cargo test --locked
profil = first
machine = waves
```

The keys are French words, like those of a [profile](../README.md#try-it), in a project written in English too. Each one
is optional.

| Key | What it says | What `lydite new` writes |
|---|---|---|
| `nom` | the name of the project | the name of the folder |
| `depot` | where the git repository is: `.` when this folder is the repository, otherwise a folder inside this one | `.`, even if there is no repository yet |
| `etat` | the page that says where things stand | `STATE.md`, or `ETAT.md` in French |
| `preuve` | the check: one command, the same as in `AGENTS.md` | the command given to `--verify` |
| `profil` | the name of a Lydite profile, and nothing more: the limits are in the profile | nothing: it does not know |
| `machine` | where the work is meant to run: a hint for people, not a protection | nothing: it does not know |

A key that has no value is not written: `lydite new` leaves it as a comment (`# profil = [fill in: …]`) for you to fill
in and uncomment. So a program never takes an empty value, or a bracket, for an answer.

Write no access key, no password and no path outside the folder in it. If the repository is public, so is the card: for
`machine`, choose a word such as `waves`, not a host name or an address.

## Write one by hand

A project started before the card needs nothing: everything else works without it. To add one, copy the example above
into a file named `lydite.project`, at the root of the project's folder, and change the values. Or run
`lydite new . --keep` there: it writes the files of the kit that are missing, the card included, and leaves yours as
they are. Add `--lang fr` for French, and `--verify "<the command>"` for the check.

When a file moves, or the check changes, correct the card: nothing keeps it up to date.

## If you write a program that reads it

The format is the one of a profile. Read it like this:

1. The file is UTF-8. Accept a byte order mark at the start. Lines end with `\n`; drop a `\r` just before it.
2. Drop the blanks at both ends of a line. Skip the line if it is empty or starts with `#`.
3. Cut the rest at the first `=`, and drop the blanks around the key and the value. The value is everything after that
   `=`: there are no quotes to remove, no escapes, and no comment at the end of a line. `preuve = A=1 make # fast` has
   the value `A=1 make # fast`.
4. Keys are in lowercase. Skip a key you do not know: a later version may add some.
5. Skip a line without `=`, and take an empty value for a missing key. If a key comes twice, take neither value, and say
   so. A profile is stricter: Lydite refuses it for any of these, and for a key it does not know.
6. Any key can be missing, and the card too. Say that it is not given, and do not guess. Without `nom`, the name of the
   folder will do.

Someone else may have written the card, for example in a repository you cloned. So:

- **Never run `preuve`.** Show it as text.
- **Stay in the folder.** `depot` and `etat` are paths from the folder of the card, written with `/`. Refuse an absolute
  path, a drive letter, a `\` and a `..`; if you follow links, check that the end is still inside the folder.
- What they name may not exist, or not yet: say so, and go on.
- `profil` and `machine` are names to show. They grant nothing, and prove nothing about what ran, or where.
- The card is what someone wrote, not what Lydite saw. What a launch really used is in [the thread](thread.md).
