//! Ce que Lydite dit à qui ne le connaît pas : l'accueil de `lydite` seul, la liste de `lydite --help`, et la page de
//! chaque commande (`lydite <commande> --help`). Chaque phrase se relit contre le code de sa commande : une aide qui en
//! dit plus que lui est une faute. Les formes d'une commande viennent de [`USAGE`], et de lui seul.

use super::USAGE;

/// Ce que `lydite` seul écrit : douze lignes au plus.
pub(super) const ACCUEIL: &str = "\
Lydite runs coding agents on your repository. You give it a test command, which
it runs itself on their work: only what passed can go into a pull request.

Start here:
  lydite doctor          checks this machine before a launch
  lydite new my-project  writes the first files of a project
  lydite accept --help   says what a profile is: every launch needs one
  lydite launch --help   says how to give work to agents

All the commands: lydite --help. One of them: lydite <command> --help.
A first try with no account, on Linux x86-64 (not WSL):
https://github.com/aoricloud/lydite/blob/main/docs/try-it-yourself.md
";

/// La page d'une commande, sans ses formes, que [`page`] tire de [`USAGE`].
pub(super) struct Page {
    /// Le mot anglais de la commande, celui de l'usage.
    pub(super) nom: &'static str,
    /// Ce qu'elle fait : sa ligne dans `lydite --help`, et la première de sa page.
    pub(super) phrase: &'static str,
    pub(super) detail: &'static str,
    pub(super) exige: &'static str,
    /// Une ligne que Lydite lit telle quelle.
    pub(super) exemple: &'static str,
}

/// Les commandes, dans l'ordre où une personne les rencontre.
pub(super) const PAGES: [Page; 15] = [
    Page {
        nom: "doctor",
        phrase: "Checks this machine before a launch, and says what to fix.",
        detail: "\
It checks git, gh (GitHub's program), Claude Code and its sign-in, Lydite's
folder and, except on Windows, the sandbox program (srt by default). It says
`not ready` without a logged-in gh, even if you will use neither --pr nor
--issue. It gives no agent a task.
With a profile, it also makes the first checks of a launch: the profile is
accepted and, if it requires the sandbox, a trial command runs in the one that
replays your test command. It never tries the one that Claude Code starts for
each agent. Without a profile, it tries no sandbox.
With a profile whose agent is not Claude Code (sorte = commande), it skips
Claude Code and, once the key is set, runs that agent's script once in the
agent's sandbox, to see if the agent is ready: no task, no network, and the
script never gets the key.",
        exige: "nothing. With a profile, run it from your repository.",
        exemple: "lydite doctor claude",
    },
    Page {
        nom: "new",
        phrase: "Writes the first files of a project, for you and your agent.",
        detail: "\
AGENTS.md holds what your agent must know, with brackets for you to fill in;
CLAUDE.md sends to it; STATE.md says where things stand, and DECISIONS.md what
you decided. lydite.project is a card, for a program that shows this project:
nothing runs from it. With --verify, it also writes
.github/workflows/check.yml, which makes GitHub run your test command on every
pull request, on Linux with sh; GitHub reads it only when <folder> is the root
of a repository. --lang fr writes them in French, with ETAT.md for STATE.md and
preuve.yml for check.yml.
If one of these files is already there, it writes nothing; with --keep, it
writes only the missing ones. It never replaces a file.",
        exige: "nothing: no account, no profile, no git repository.",
        exemple: "lydite new my-project --verify \"cargo test\"",
    },
    Page {
        nom: "accept",
        phrase: "Accepts a profile, which says what agents may use, then prints it.",
        detail: "\
A profile is a small file: the models of the agents, what they are lent (web
domains, folders, Claude Code tools), the most each may spend, whether the
sandbox is required, and the time limits. No launch takes a profile that is not
accepted.
claude, the built-in one, needs no file. It requires the sandbox: it does not
launch on Windows or under WSL, even once accepted. On Windows, a profile must
say `mur = demande`, and what agents write then runs with your rights (see
\"Windows\" in the README).
claude also closes your home folder to the agents' commands and to your test
command, except what the work needs. If they need a program installed there,
such as cargo, write a profile of yours: profils/<name>.profil in Lydite's
folder, which `lydite doctor` names. The README shows one for Linux (\"Try it\"):
https://github.com/aoricloud/lydite#try-it
`lydite accept` accepts at once, then prints the profile: read your file first.
When the profile changes, accept it again. Do this yourself: do not leave it to
an agent.",
        exige: "nothing for claude; for another name, its file.",
        exemple: "lydite accept claude",
    },
    Page {
        nom: "profile",
        phrase: "Shows the main settings of an accepted profile.",
        detail: "\
It prints where it comes from (its file, or built-in), its fingerprint, the
model and the one of the retry, the efforts, the sandbox (the wall), where your
test command (the proof) is replayed, the most each agent may spend, and the
time limits. It leaves out the rest, such as the model that splits the work
(opus unless the profile names another), and the web domains, folders and tools
that it lends: your profile file names those; the built-in claude lends none. It
changes nothing.",
        exige: "a profile accepted with `lydite accept`.",
        exemple: "lydite profile claude",
    },
    Page {
        nom: "launch",
        phrase: "Gives work to agents and replays the test command that you give it.",
        detail: "\
To look first, play the example below in your repository, with your own test
command: an agent writes a plan, and Lydite prints it and stops. On Windows and
under WSL, claude, the built-in profile, is refused: see Needs.
An agent is called a hand. A launch runs hands in waves, on your account or key.
Claude Code stops a hand that reaches the profile's `plafond`, $20 by default;
each retry has its own. Another agent (`sorte = commande`) must stop there by
itself, and takes forms 1 and 2 only. --repo names another folder than the
current one.
Each task is done in its own copy of your repository, as of your last commit or,
with --pr, as of the last one of <branch> on GitHub: later changes are not in
it. A task that depends on others starts from their merged work instead.
The forms below, in order:
1. an objective, tried by N hands (1 by default). Nothing is merged: the work
   stays in each copy, under bacs/ in the folder that `lydite doctor` names.
   Without --verify, you only have the hand's word, and the exit code is 1.
2. a plan that you wrote, with its tasks and its proof (your test command).
3. an objective that a hand first splits into a plan. With --dry-run, Lydite
   plays the proof, runs this split, prints the plan and stops. To launch that
   plan, save it as UTF-8 and use form 2: the same line would split again.
4. an open issue on GitHub, split in the same way; refused under
   `mur = demande`, hence on Windows, since someone else may have written it.
A hand that fails is retried once at most, and once more after an API outage.
From 2 to 4, a task that passes is merged into a new branch, lydite/vague-<id>,
unless Lydite then refuses it: a conflict, a proof that fails, a change in a
.claude folder, among others. A task that is not merged is left out, with those
that depend on it. Another hand then reviews the merged tasks that the plan
marks critical (all in form 4); its blocking remarks are corrected at most once.
With --pr, if a task was merged and nothing stops it, such as this review,
Lydite pushes the branch, opens a pull request against <branch> and waits for
its CI, up to 30 minutes. If the CI is red and no task is critical, Lydite may
run one more task to correct it, and pushes again if it passes. Lydite never
merges the pull request. Without --pr, the branch stays local.
--ceiling bounds what the hands of this launch may spend together, and only a
review may use the part of it that --review-reserve keeps. A hand starts only if
its whole `plafond` fits. With a `plafond` of $20, the default, the least is a
ceiling of 40 and a reserve of 20: one hand starts, and a second one only
reviews, unless the first cost nothing. In forms 3 and 4 without --dry-run, the
hand that splits counts too: the least is 60. For less, write a profile with a
lower `plafond`, and accept it. A task, or its retry, that never has room is
refused (7027), and the exit code is 1. This is not an exact limit: a hand can
go past its `plafond`. A subscription counts too, by the equivalent that Claude
Code announces.",
        exige: "\
- a profile accepted with `lydite accept`, and a git repository with a commit;
  - Claude Code, with your sign-in or, if the profile names another provider,
    its key (both under `api_relecteur`); or, on Linux, the agent of a profile
    of the kind `commande`, with its provider's key;
  - on Linux, the sandbox, if the profile requires it, as claude does; WSL is
    not supported yet, and such a profile is refused there;
  - on Windows, where the sandbox does not hold, a profile with `mur = demande`:
    the agents' commands may run outside it and see your provider's key, if any;
    what they write runs with your rights (README, \"Windows\");
  - from 2 to 4, a proof that already passes in a fresh copy of the starting
    commit, and leaves nothing there for git to see, nor in a .claude folder;
  - with --pr or --issue, gh logged in, and a remote `origin` on GitHub; with
    --pr, <branch> there, and a git that pushes without asking you anything.",
        exemple: "lydite launch claude \"Refuse an empty name\" --split --verify \"python3 -B -m unittest\" --dry-run",
    },
    Page {
        nom: "status",
        phrase: "Says where the last wave stands; a launch runs one or more waves.",
        detail: "\
It reads Lydite's journal: the state of each task, the cost and, if there are
any, the branch with its proof, the review, the pull request and its CI.
(observed) means that Lydite saw it itself, (declared) that it was only told,
(inferred) that it deduces it from what is missing. `wall active (observed)` is
what Claude Code answered about its sandbox, not a test of it.
--json prints all the waves in one JSON object, for a program.
Exit code: 0 if green or no wave, 1 if red, running or failed, 2 if the journal
cannot be read or a seal in it is broken, 3 if the launch was interrupted.
--live says what the running launch is doing now, without reading the journal:
the proof on the base, each hand at work or its proof, a merge, the CI. Lydite
writes it in a file as it goes: it is a hint, not a proof. Exit code: 0 if it
says where the launch stands, 1 if no launch is running, or its file is missing
or cannot be read, 2 if it refuses.",
        exige: "nothing. Before the first wave, `status` says `no wave`.",
        exemple: "lydite status",
    },
    Page {
        nom: "wait",
        phrase: "Waits for a running launch to end, then says what came of it.",
        detail: "\
It is for a terminal or a program that did not start the launch. It says the
last wave as `lydite status` does. It has the same exit codes, and also exits 1
if that wave lacks the closing seal that it should have.
If that launch opened no wave, it says so and exits 2, unless the last wave of
the journal was cut short: it then says that one. If no launch is running, it
waits 60 seconds for one to start; if none does, it says that there is nothing
to wait for, and exits 2.",
        exige: "nothing.",
        exemple: "lydite wait",
    },
    Page {
        nom: "stop",
        phrase: "Asks the running launch to start no new task, and to finish.",
        detail: "\
It kills nothing. No new task starts, and a failed one that would have been
retried is not: they are refused, with the code 7024, or 7025 if the API also
refused the key. The hands at work finish, and what passes its proof is merged.
The merged tasks that the plan marks critical are still reviewed and corrected,
unless the API refused the key that the reviewer would use, or the launch has no
room left under its ceiling.
With --pr, the pull request opens with the tasks merged so far, if there are any
and the review does not stop it; a red CI is not retried. With an objective
alone (neither --plan nor --split), nothing is merged, as without a stop: the
work of each hand stays in its copy. The launch can then take hours to end: a
hand may run up to its time limit, which `lydite profile <profile>` shows, and
the proof, the review, a correction and the CI come after. This command does not
wait: `lydite wait` does.
Exit code: 0 once asked, 1 if no launch holds Lydite's folder. A launch takes
that folder after its first checks: just after its start, try again.
The launch itself exits 1 if a task was held back (7024 or 7025), and 2 if a
wave did not open (6043), as when you stop --split before the wave of its plan
opens.",
        exige: "nothing.",
        exemple: "lydite stop",
    },
    Page {
        nom: "plan",
        phrase: "Checks a plan file, which gives a launch its tasks; runs nothing.",
        detail: "\
It reads the file as `lydite launch --plan` does under a `sorte = claude`
profile, and names the first thing that is wrong in it, partly in French. A good
plan may print nothing at all.
It sees neither your repository nor your profile: a path of `fichiers` that does
not exist passes. When two tasks share a path, with no order between them, it
prints a line in French: `b attend a : elles partagent <path>` means that Lydite
makes b wait for a.
--split adds rules that the plan of `launch --split` must follow: each task then
needs `fichiers` and `modele`, among others. It does not say that a file of the
plan is one that no agent of a wave may change, such as AGENTS.md;
`launch --split` does.
`lydite skill` says how to write a plan, and shows one.",
        exige: "a plan file.",
        exemple: "lydite plan plan.txt",
    },
    Page {
        nom: "rehearse",
        phrase: "Plays a plan without agents, on work that is already written.",
        detail: "\
It checks a plan before you pay for it. Work in a separate clone, named with
--repo: an agent of the real launch can read the commits of its own repository,
and could find the answer there. On top of the commit that you are on, make a
new one that holds the finished work. Then go back to the old one, because
Lydite starts from HEAD, and name the new one with --reference. When several
tasks may write one file, each of them needs `fichiers`: make one commit per
task, in the order of the plan with dependencies first, each titled by its
task's id alone, and name the last one.
Lydite gives each task its files from there, then plays what a launch plays
without an agent: the proofs, the checks of the plan, the merges. It opens no
pull request and writes nothing in its journal. At its end, it removes the
copies and the branch that it made; if it is killed, they stay.",
        exige: "\
a profile accepted with `lydite accept`, and the sandbox if it requires it
  (claude does: on Windows or under WSL, see `lydite launch --help`);
  a git repository, that commit, and a plan whose proof already passes in a
  fresh copy of HEAD, and leaves nothing there for git to see, nor in a .claude
  folder. Neither Claude Code nor GitHub.",
        exemple: "lydite rehearse claude --plan plan.txt --reference finished-work",
    },
    Page {
        nom: "lessons",
        phrase: "Checks the lessons of a repository, the rules that agents receive.",
        detail: "\
A lesson is a file, .agents/skills/<name>/SKILL.md, that keeps what a past
mistake taught. Lydite gives up to three of them to each agent that does a task.
This command reads the files on disk; agents get those of the commit that the
launch starts from.
When all are right, it prints at most one line, which names the skills of
.agents/skills that are not lessons; otherwise, it names the first wrong one.",
        exige: "nothing.",
        exemple: "lydite lessons .",
    },
    Page {
        nom: "findings",
        phrase: "Lists a hermes-security report's findings, or prints a plan for one.",
        detail: "\
The report is the JSON file that hermes-security, a plugin of Hermes Agent,
writes with `hermes security-review export`. The list is one JSON object: the
findings that Lydite can take, and those it sets aside, with the reason. With
--plan and --verify, it prints the plan of one finding, for you to save and
give to `lydite launch --plan`, under a profile that requires the sandbox. It
runs nothing.",
        exige: "a report of hermes-security.",
        exemple: "lydite findings report.json",
    },
    Page {
        nom: "remarks",
        phrase: "Checks the file in which a reviewing agent writes its remarks.",
        detail: "\
After a wave, an agent reviews the merged tasks that the plan marks as critical.
It writes its remarks in a file, on which it is told to run this command.
The command prints nothing when the form is right; otherwise, it says what is
wrong. You should not need it yourself.",
        exige: "a remarks file.",
        exemple: "lydite remarks REMARQUES.lydite",
    },
    Page {
        nom: "memory",
        phrase: "Lists the lines of Lydite's journal, or prints one of them.",
        detail: "\
Lydite keeps the record of its waves in this journal, the thread. The list
gives, for each line that it can read, its address, its SHA-256, its type, its
time, whether it was observed or declared (- if neither), and its size. `recall`
prints the line that has the address or the SHA-256 that you give, as it was
written. Neither writes anything.",
        exige: "nothing. Before the first wave, the list is empty.",
        exemple: "lydite memory",
    },
    Page {
        nom: "skill",
        phrase: "Prints the instructions that an agent follows to drive Lydite.",
        detail: "\
They say when to use Lydite, how to write a plan, launch it and follow it, and
how to report what Lydite recorded. They are those of this version: tell your
agent to run `lydite skill` and to follow what it prints.",
        exige: "nothing.",
        exemple: "lydite skill",
    },
];

/// Ce que `lydite --help` écrit : une phrase par commande.
pub(super) fn liste() -> String {
    let commandes: String = PAGES.iter().map(|page| format!("  {:<9} {}\n", page.nom, page.phrase)).collect();
    format!(
        "Usage: lydite <command> [...]\n\n{commandes}\nOne command in detail: lydite <command> --help\n\
         The version of this program: lydite --version\n"
    )
}

/// Ce que `lydite <nom> --help` écrit, `None` si `nom` n'est pas une commande.
pub(super) fn page(nom: &str) -> Option<String> {
    let Page { phrase, detail, exige, exemple, .. } = PAGES.iter().find(|page| page.nom == nom)?;
    let formes: String = formes(nom).map(|forme| format!("  {forme}\n")).collect();
    Some(format!("{phrase}\n\n{detail}\n\nUsage:\n{formes}\nNeeds:\n  {exige}\n\nExample:\n  {exemple}\n"))
}

/// Les formes de la commande `nom`, dans l'ordre de [`USAGE`].
fn formes(nom: &str) -> impl Iterator<Item = &'static str> {
    USAGE.split(" or ").filter(move |forme| forme.split(' ').nth(1) == Some(nom))
}

/// La correction d'une ligne mal écrite qui commence par la commande `nom` : son aide à taper, puis ses formes. `None`
/// si `nom` n'est pas une commande.
pub(super) fn correction(nom: &str) -> Option<String> {
    PAGES.iter().find(|page| page.nom == nom)?;
    let formes: Vec<&str> = formes(nom).collect();
    Some(format!(
        "For help, type `lydite {nom} --help`. Write the command as its usage shows: {}.",
        formes.join(" or ")
    ))
}

/// La correction de `--version` ou de `-V` suivi d'un mot : ce n'est pas une commande, les noms n'aideraient pas.
pub(super) const CORRECTION_DE_VERSION: &str =
    "For help, type `lydite --help`. To print the version, type `lydite --version`, with nothing after it.";

/// La correction d'une ligne qui ne commence pas par une commande : la liste à taper, puis les noms, où une faute de
/// frappe se voit.
pub(super) fn correction_sans_commande() -> String {
    let noms = PAGES.map(|page| page.nom).join(", ");
    format!("For help, type `lydite --help`. The commands are: {noms}.")
}
