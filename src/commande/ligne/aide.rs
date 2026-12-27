//! Ce que Lydite dit à qui ne le connaît pas : l'accueil de `lydite` seul, la liste de `lydite --help`, et la page de
//! chaque commande (`lydite <commande> --help`). Chaque phrase se relit contre le code de sa commande : une aide qui en
//! dit plus que lui est une faute. Les formes d'une commande viennent de [`USAGE`], et de lui seul.

use super::USAGE;

/// Ce que `lydite` seul écrit : douze lignes au plus.
pub(super) const ACCUEIL: &str = "\
Lydite runs coding agents on your repository. You give it a test command, which
it runs itself on their work: only what passed can go into a pull request.

Start here:
  lydite doctor          says what is missing on this machine
  lydite new my-project  writes the first files of a project
  lydite accept --help   says what a profile is: every launch needs one
  lydite launch --help   says how to give work to agents

All the commands: lydite --help. One of them: lydite <command> --help.
A first try with no account, on Linux:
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
pub(super) const PAGES: [Page; 14] = [
    Page {
        nom: "doctor",
        phrase: "Says what this machine lacks to launch agents, and how to fix it.",
        detail: "\
It checks git, gh (GitHub's program), Claude Code and its sign-in, Lydite's
folder and, except on Windows, the sandbox program (srt by default). It starts
no agent. With a profile, it also makes the first checks of a launch: the
profile is accepted and, if it requires the sandbox, a trial command runs in
it. Without a profile, `ready` does not say that the sandbox works.",
        exige: "nothing. With a profile, run it from your repository.",
        exemple: "lydite doctor claude",
    },
    Page {
        nom: "new",
        phrase: "Writes the first files of a project, for you and your agent.",
        detail: "\
AGENTS.md holds what your agent must know, with brackets for you to fill in;
CLAUDE.md sends to it; STATE.md says where things stand, and DECISIONS.md what
you decided. With --verify, it also writes the file that makes GitHub run your
test command on every pull request; GitHub reads it only at the root of a
repository. --lang fr writes them in French, with ETAT.md for STATE.md.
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
domains, folders, tools), the most each may spend, whether the sandbox is
required, and the time limits. No launch takes a profile that is not accepted.
claude, the built-in one, needs no file. It requires the sandbox: it does not
launch on Windows or under WSL, and it closes your home folder to the agents'
commands and to your test command. If they need a tool installed there, such as
cargo, write a profile of yours: profils/<name>.profil in Lydite's folder, which
`lydite doctor` names. The README shows one, under \"Try it\":
https://github.com/aoricloud/lydite#try-it
It is accepted at once, then printed: read your file first. When it changes,
accept it again. Do this yourself: do not leave it to an agent.",
        exige: "nothing for claude; for another name, its file.",
        exemple: "lydite accept claude",
    },
    Page {
        nom: "profile",
        phrase: "Shows the main settings of an accepted profile.",
        detail: "\
It prints its file, its fingerprint, the model and the one of the retry, the
efforts, the sandbox (the wall), where your test command (the proof) is
replayed, the most each agent may spend, and the time limits. It leaves out the
rest, such as the model that splits the work, and the web domains, folders and
tools that it lends: read the file for those. It changes nothing.",
        exige: "a profile accepted with `lydite accept`.",
        exemple: "lydite profile claude",
    },
    Page {
        nom: "launch",
        phrase: "Gives work to agents and replays the test command that you give it.",
        detail: "\
To look first, play the example below: an agent writes a plan, and Lydite prints
it and stops.
An agent is called a hand, and a launch runs its hands in one or more waves.
Each task is done in its own copy of your repository, from your last commit or,
with --pr, from <branch> on GitHub: what is not committed is not there, nor,
with --pr, what is not pushed. --repo names another folder than the current one.
The forms below, in order:
1. an objective, tried by N hands (1 by default). Nothing is merged: the work
   stays in each copy, under bacs/ in Lydite's folder. Without --verify,
   nothing is replayed: you only have the hand's word.
2. a plan that you wrote, with its tasks and its proof (your test command).
3. an objective that a hand first splits into a plan. With --dry-run, Lydite
   plays the proof, runs this split on your account, prints the plan and stops.
4. an open issue of the repository on GitHub, split in the same way. It is
   refused under `mur = demande`, since someone else may have written it.
From 2 to 4, a task that passes is merged into a branch, where the proof is
replayed: it stays there only if the proof passes again. A task that fails is
retried once at most (an API outage does not count), then left out.
With --pr, if a task was merged and nothing stops it, such as a review, Lydite
pushes this branch and opens a pull request against <branch>. It never merges
it. Without --pr, the branch stays in your repository.",
        exige: "\
- a profile accepted with `lydite accept`, and a git repository with a commit;
  - Claude Code, with your sign-in or, if the profile names another provider,
    its key (both under `api_relecteur`);
  - on Linux (not WSL), the sandbox, if the profile requires it;
  - on Windows, where this sandbox does not hold, a profile that says
    `mur = demande`: what agents write then runs with your rights (see
    \"Windows\" in the README);
  - from 2 to 4, a proof that already passes before the work, and leaves nothing
    for git to see;
  - with --pr or --issue, gh logged in, and a remote `origin` on GitHub.",
        exemple: "lydite launch claude \"Refuse an empty name\" --split --verify \"python3 -B -m unittest\" --dry-run",
    },
    Page {
        nom: "status",
        phrase: "Says where the last wave stands; a launch runs one or more waves.",
        detail: "\
It reads Lydite's journal: the state of each task, the cost and, if there are
any, the branch, the proof, the review, the pull request and its CI.
(observed) means that Lydite saw it itself, (declared) that it was only told.
`wall active (observed)` is what Claude Code answered about its sandbox, not a
test of it. --json prints all the waves in one JSON object, for a program.",
        exige: "nothing. Before the first wave, it says `no wave`.",
        exemple: "lydite status",
    },
    Page {
        nom: "wait",
        phrase: "Waits for a running launch to end, then says the last wave.",
        detail: "\
It is for a terminal or a program that did not start the launch, and says the
wave as `lydite status` does. If no launch is running, it waits 60 seconds for
one to start; if none does, it says that there is nothing to wait for, with the
exit code 2.",
        exige: "nothing.",
        exemple: "lydite wait",
    },
    Page {
        nom: "plan",
        phrase: "Checks a plan file, which gives a launch its tasks; runs nothing.",
        detail: "\
It reads the file as `lydite launch --plan` does, and says what is wrong in its
form. It sees neither your repository nor your profile: a path that does not
exist passes. When two tasks share a path, with no order between them, it
prints which one Lydite makes wait for the other. --split reads the file as a
plan that an agent wrote, under stricter rules.
`lydite skill` says how to write a plan, and shows one.",
        exige: "nothing.",
        exemple: "lydite plan plan.txt",
    },
    Page {
        nom: "rehearse",
        phrase: "Plays a plan without agents, on work that is already written.",
        detail: "\
It checks a plan before you pay for it. You name a commit, made on top of your
last one, that holds the finished work. Lydite gives each task its files from
there, then plays what a launch plays without an agent: the proofs, the checks
of the plan, the merges. It opens no pull request, writes nothing in its
journal, and removes the copies and the branch that it made.",
        exige: "\
a profile accepted with `lydite accept`, and the sandbox if it requires it;
  a git repository, a plan and that commit. Neither Claude Code nor GitHub.",
        exemple: "lydite rehearse claude --plan plan.txt --reference finished-work",
    },
    Page {
        nom: "lessons",
        phrase: "Checks the lessons of a repository, the rules that agents receive.",
        detail: "\
A lesson is a file, .agents/skills/<name>/SKILL.md, that keeps what a past
mistake taught. Lydite gives up to three of them to each agent that does a
task. When all are right, it prints at most one line, which names the skills
there that are not lessons; otherwise, it names the first wrong one.",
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
In a wave, an agent reviews the tasks that the plan marks as critical, writes
its remarks in a file, and is told to run this command on it. It prints nothing
when the form is right; otherwise, it says what is wrong. You should not need
it yourself.",
        exige: "nothing.",
        exemple: "lydite remarks REMARQUES.lydite",
    },
    Page {
        nom: "memory",
        phrase: "Lists the lines of Lydite's journal, or prints one of them.",
        detail: "\
Lydite notes each step of a wave in this journal, the thread. The list gives,
for each line, its address, its SHA-256, its type, its time, whether it was
observed or declared (- if neither), and its size. `recall` prints the line
that has the address or the SHA-256 that you give, as it was written. Neither
writes anything.",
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
    let siennes = USAGE.split(" or ").filter(|forme| forme.split(' ').nth(1) == Some(nom));
    let formes: String = siennes.map(|forme| format!("  {forme}\n")).collect();
    Some(format!("{phrase}\n\n{detail}\n\nUsage:\n{formes}\nNeeds:\n  {exige}\n\nExample:\n  {exemple}\n"))
}
