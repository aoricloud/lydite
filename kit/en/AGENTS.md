# Instructions

At the start of a session, read `STATE.md`, `DECISIONS.md` and, if it exists, `MEMORY.md`: you know nothing of the
previous session. Any bracket left here is waiting for the person's answer. Don't make it up: carry on and note in
`STATE.md` what you assume, or ask for it and write it in here.

## The goal
- What we want, and for whom: [fill in: what will exist at the end, and who will use it]
- It is finished when: [fill in: a fact people can see for themselves, not an impression]
- The check, which must be able to fail: [fill in: an exact command, a total to add up again, or "I read it and say yes"]

## What this project needs
This part only describes: it allows nothing and limits nothing, and nothing here runs by itself. The limits are below
and, when Lydite launches an agent, in its profile. Write in what the folder shows without asking; the rest stays in
brackets until you know: an empty folder doesn't mean "nothing".
- Programs: [fill in: those the work and the check use, with the version if it matters; or "nothing"]
- Preparation: [fill in: what to run once in a new copy of the project, before working in it; or "nothing"]
- Sites: [fill in: those the project downloads from or calls, such as pypi.org and files.pythonhosted.org; or "nothing"]

## Limits
- Do what was asked and what it entails (a corrected figure is corrected everywhere it is used), nothing more: report
  the rest, as the person will only review what they asked for.
- Don't open, display or copy access keys or passwords: once seen, a key is no longer secret.

## Ask first
Ask the person before any of these, unless their request clearly says so: they commit the person, or can't be undone.
- publish, put anything online, send anything in their name, merge into the main version, touch a live system;
- delete what can't be recovered, spend money, open an account;
- change your settings, your permissions or this file, brackets aside: every limit depends on them;
- take from another project or write to it: what is true there may be false here;
- and, in this project: [fill in: for example, altering the original documents, adding a tool; or "nothing more"]

Everything else, do without waiting: their time matters. When in doubt, if it can be undone, do it and say so; if not,
ask. Until they have answered, get the action ready without doing it, say so, and carry on with the rest. For a matter of
taste that a big piece of work depends on, show a sketch; with no answer, choose and say so.

## Finishing
- Before you say "finished", run the check again and give its result: one from before your last change no longer counts.
- Don't change the check to make it pass: it would prove nothing. If the request calls for it, change it and say so.
- In a text, every fact and every figure comes from a source or is marked "not verified": a mistake there doesn't show.
- Start your reply with what changes and what the person has to decide, in plain words: it is often all they read. End
  with what you assumed, skipped or didn't verify: they can't see it on their own.

## What goes where
- Progress: `STATE.md`, not here, rewritten before you stop if it has changed; the next session picks up from it.
- A decision by the person that lasts: `DECISIONS.md`, right away, in their own words. Don't reopen it without a new fact.
- What worked or failed and will matter again: one line in `MEMORY.md`, with the date and how you verified it; what is no
  longer true is removed.
- A procedure that is used again: `.agents/skills/<name>/SKILL.md`, the name made of lowercase letters (no accents),
  digits and hyphens. The file, in UTF-8, starts with four lines: `---`, `name: <name>`,
  `description: "<what it is for, and when to use it>"`, `---`; in the description, no other `"` and no `\`. Then: when,
  how, sign of success. No line that starts with `#`, even indented, may say "What happened", "How it is checked" or
  "Falls when", in capitals or not: Lydite would take the file for one of its lessons, and could refuse to start the
  work. Look in that folder before a similar task.
- A finished, verified result, if git keeps this folder's versions: a commit of its files only, to come back to.
