# The project card: `lydite.project`

A project card is a small text file at the root of a project's folder. It tells a program what to show for this project:
its name, where its repository and its state page are, and the check that proves it (Lydite's other pages say *the
proof*). `lydite new` writes it *(not in 0.5.3)*.

**Nothing runs from it.** The only command of Lydite that knows the card is `lydite new`: it writes it, and with
`--keep` and `--verify` it looks in a card that is already there for this check, to tell you if it is missing. Nothing
in the card changes what the other commands launch, rehearse, accept or judge. The proof that counts is the one given
at launch (`--verify`, or the plan), and the limits are those of the profile you accepted.

```text
nom = herbarium
depot = .
etat = STATE.md
# The check, the same as in AGENTS.md: if one changes, so does the other.
preuve = cargo test --locked
profil = first
machine = waves
```

The keys are French words, like those of a [profile](../README.md#try-it), even when the project is in English. Each one
is optional.

| Key | What it says | What `lydite new` writes |
|---|---|---|
| `nom` | the name of the project | the name of the folder |
| `depot` | where the git repository is: `.` for this folder, otherwise the path of a folder inside it | `.`, without looking for a repository |
| `etat` | the page that says where things stand | `STATE.md`, or `ETAT.md` in French |
| `preuve` | the check: one command, the same as in `AGENTS.md` | the command given to `--verify` |
| `profil` | the name of a Lydite profile, and nothing more: the limits are in the profile | nothing: it does not know |
| `machine` | where the work is meant to run: a hint for people, not a protection | nothing: it does not know |

When `lydite new` has no value for a key, it leaves the line as a comment (`# profil = [fill in: …]`). To fill it in,
replace the bracket and remove the `#`.

Do not write in it an access key, a password, or a path that leads outside the folder. If the repository is public, so
is the card: for `machine`, choose a word such as `waves`, not a host name or an address.

## Write one by hand

A project started before the card needs nothing: everything else works without it. To add one, copy the example above
into a file named `lydite.project`, at the root of the project's folder, and change the values. Or run
`lydite new . --keep` there *(0.5.3 writes no card)*: it writes the files of the kit that are missing, the card
included, and leaves yours as they are. Add `--lang fr` for French, and `--verify "<the command>"` for the check.

When a file moves, or the check changes, correct the card: nothing keeps it up to date.

## If you write a program that reads it

The format is the same as a profile's. Read it like this:

1. The file is UTF-8. If it is not, say that the card cannot be read. Remove a byte order mark at the start. Lines end
   with `\n`; remove a `\r` just before it.
2. Remove the white space at both ends of a line. Skip the line if it is empty or starts with `#`.
3. Cut the rest at the first `=`, and remove the white space around the key and the value. The value is everything after
   that `=`: there are no quotes to remove, no escapes, and no comment at the end of a line. `preuve = A=1 make # fast`
   has the value `A=1 make # fast`, and a value may start with `[`.
4. Keys are in lowercase. Skip a key you do not know: a later version may add some.
5. Skip a line without `=`, and a line whose value is empty. If a key is still there twice, use none of its values, and
   say so.
6. Any key can be missing, and the card too. Say that it is not given, and do not guess. Without `nom`, you can show the
   name of the folder.

A profile is stricter: Lydite refuses one that has an unknown key, a line without `=`, a key twice, or a value that is
empty or starts with `-`.

Someone else may have written the card, for example in a repository you cloned. So:

- **Never run `preuve`.** Show it.
- **Show every value as plain text**, without the control characters and the characters that change the direction of the
  text: they can make a command look like another one.
- **Stay in the folder.** `depot` and `etat` are paths from the folder of the card, written with `/`. If one is absolute,
  has a drive letter or a `\`, or has `..` as one of its parts, do not use it, and say why. Links count: the card, and
  what it names, must really be inside the folder.
- What they name may not exist yet, or at all: say so, and go on.
- `profil` and `machine` are names to show. They grant nothing, and prove nothing about what ran, or where.
- The card is what someone wrote, not what Lydite saw. What Lydite noted of each launch is in [the thread](thread.md).
