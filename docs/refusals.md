# Lydite refusals

A refusal that stops Lydite before any wave exits with code 2, on four lines: `lydite : <code> <name>`, then `rule:`, `seen:` and `fix:`. The same codes name the refusals of a wave, which `lydite status` shows. A code and its name never change; a rule may be reworded. The codes come in four blocks of a thousand:

- 1000, `contrat`: the command line and the thread.
- 6000, `lancer`: everything before a wave opens (the command line, the profile, the repository, Lydite's folder and the plan).
- 7000, `vague`: the hands and the assembly, then the files of each hand, the splitter, the reviewer and the correction that follows its review.
- 8000, `forge`: the pull request and the CI, before and after the wave.

| Code | Name | Rule |
|---|---|---|
| 1001 | `contrat.json_illisible` | A line of the thread is a JSON object in UTF-8 (RFC 8259). |
| 1002 | `contrat.version_differente` | A reader reads `v` before anything else, and reads only the thread version it knows. |
| 1005 | `contrat.commande_inconnue` | The command is a word from Lydite's closed list, which `lydite --help` gives. |
| 1006 | `contrat.commande_mal_formee` | The command line gives a command the arguments of its usage, each flag once, with its value if it takes one. |
| 1009 | `contrat.evenement_mal_forme` | A v2 line carries its whole envelope and flat values; a known type carries all its fields, each in its domain, and no other. |
| 1010 | `contrat.sequence_rompue` | Within a session, `seq` runs 1, 2, 3… in thread order, with no gap and no repeat. |
| 6001 | `lancer.profil_inconnu` | A profile is named among the profiles Lydite knows. |
| 6002 | `lancer.depot_introuvable` | The target repository is a folder that exists. |
| 6003 | `lancer.bac_impossible` | The target repository is a git repository with a commit, from which the task worktrees start; without it, no wave opens. |
| 6004 | `lancer.dossier_relatif` | `LYDITE_DOSSIER`, if set, is an absolute path. |
| 6005 | `lancer.dossier_introuvable` | Without `LYDITE_DOSSIER`, Lydite's folder is taken from `USERPROFILE` on Windows, from `XDG_STATE_HOME` or `HOME` elsewhere, each absolute. |
| 6006 | `lancer.entree_sortie` | A read or a write by Lydite succeeds, or its refusal names its path or its program. |
| 6007 | `lancer.profil_nom_refuse` | A profile name is made of ASCII letters, digits, `_` and `-`. |
| 6008 | `lancer.profil_illisible` | A profile file is read as UTF-8 (BOM and carriage return tolerated); otherwise its refusal names its path. |
| 6009 | `lancer.profil_ligne_refusee` | Each line of the profile is `key = value` for a known key, its value in its domain, each key once; no budget. |
| 6010 | `lancer.profil_incomplet` | A profile says its kind, and gives every key that its kind requires; under the kind `commande`, `prix` has a price for each model that the profile or the plan names. |
| 6011 | `lancer.profil_non_accepte` | A profile, in a file or built in, is launched only once its fingerprint is accepted; under the kind `commande`, the fingerprint of its conductor too. |
| 6012 | `lancer.profil_change` | The launched profile has the accepted fingerprint, and so has its conductor under the kind `commande`; a new fingerprint is accepted again by `lydite accept`. |
| 6013 | `lancer.profil_sans_fichier` | Retired: the built-in profile is accepted like a profile in a file (6011, 6012). |
| 6014 | `lancer.preuve_vide` | `--verify`, if given, carries a command that is not blank. |
| 6015 | `lancer.dossier_sous_le_depot` | Lydite's folder is outside the target repository. |
| 6016 | `lancer.plan_version` | A plan starts with its version, `plan 1`, which Lydite reads before anything else. |
| 6017 | `lancer.plan_encodage` | A plan is UTF-8 text, a leading BOM tolerated; a plan in UTF-16 is rewritten in UTF-8. |
| 6018 | `lancer.plan_ligne` | In column 0, a plan line is empty, `tache <id>` within the limit of 10,000 tasks, or a known key (`objectif`, `preuve`, `report` and `forme` in the header; `depend`, `preuve`, `modele`, `relance`, `effort`, `fichiers`, `critique`, `exact`, `sha256`, `red` and `place` under a task), once only and in its place, before the indented lines; an indented line follows a task. A plan split by a hand carries neither `report` nor `forme`. A plan with `report` has no `place` line, and each of its tasks has a `red` line and `critique : oui`. |
| 6019 | `lancer.plan_identifiant` | A task id is a word of ASCII letters and digits, `-` and `_`, unique in the plan. |
| 6020 | `lancer.plan_dependance` | A task depends only on other tasks of the plan, without a cycle. |
| 6021 | `lancer.plan_blanc` | A plan has an objective, a proof and at least one task; each task has an objective, and a written `report`, `preuve`, `modele`, `relance` or `critique` is not blank (only `depend` may be). |
| 6022 | `lancer.base_rouge` | With a plan, written or split, the wave's proof passes on the base before any hand, so that a green assembly is owed only to the tasks, and, except for the correction of a review or the retry of a red CI, leaves there no change that git sees or that `assume-unchanged` or `skip-worktree` hides from it, nor any in a `.claude/` folder. |
| 6023 | `lancer.dossier_chemin_refuse` | A path that Lydite writes into a permission rule, its folder or a Claude connection folder, is absolute and is written as is: on Windows it starts with a drive letter, and its names carry no parenthesis, no `*`, `?`, `[`, `]`, `{`, `}`, no quote and no backslash. |
| 6024 | `lancer.plan_chemin` | A `fichiers` path is relative to the repository root, written with `/`, without `..`, outside `.git/` and `.claude/`, without a comma; a folder of the base ends with `/`; in a split plan, it has the case that git knows for it in the base. |
| 6025 | `lancer.plan_borne` | A plan weighs 1 MB at most; a split plan has 12 tasks at most, and each has `fichiers` and `modele`, with no `preuve` of its own (all play the wave's); a `fichiers` line has 100 paths at most. |
| 6026 | `lancer.plan_entete` | A split plan carries the header that Lydite asked for: the human's objective and proof, as they are. |
| 6027 | `lancer.fournisseur` | A profile that names a provider gives `api`, an https URL, and `cle`, the name of an environment variable that is set and not empty, never the key itself. |
| 6028 | `lancer.mur_refuse` | Under a required wall, Lydite does not start under WSL, and the wall that replays the proof plays `true` before any hand and before the base check (srt under `mur = exige`, Lydite's native wall under `mur = natif`); otherwise nothing is launched. |
| 6029 | `lancer.issue_sans_mur` | `--issue` only runs under a profile whose wall is required, because the text of an issue comes from someone else: `mur = exige` in the profile, then `lydite accept <profile>`, or an objective typed by hand. |
| 6030 | `lancer.quota` | Under a daily quota that is set (`profils/quota`, in dollars), a hand does not start when the estimated spend of the UTC day reaches it, when the file cannot be read, or when its profile with `api` has no `prix` for its model; spending beyond it is for the human. |
| 6031 | `lancer.lecon_mal_formee` | A lesson is a `.agents/skills/<name>/SKILL.md` of 4096 bytes at most, in UTF-8: a header `name` (the folder) and `description` (one line), then `## What happened`, `## Why`, `## How it is checked`, `## Pitfall`, `## Files` (lines `- <path>`) and `## Falls when`, each once, in order, with text. A `SKILL.md` with a `---` header and none of the titles `What happened`, `How it is checked` and `Falls when` is an ordinary skill: Lydite does not check it and gives it to no hand. |
| 6032 | `lancer.dossier_pris` | A launch holds Lydite's folder for itself until its process ends: a second launch on the same folder is refused, because they would write the same thread and read the same quota. |
| 6033 | `lancer.effort_non_permis` | A plan asks only for an effort that the profile allows (`efforts_permis`). A profile of the kind `commande` allows none. |
| 6034 | `lancer.memoire_texte_absent` | A memory recall names a line that the thread carries, by its address `<session>/<seq>` or by its SHA-256; otherwise nothing is recalled. |
| 6035 | `lancer.memoire_empreinte_fausse` | A memory recall by hash gives 64 lowercase hexadecimal digits; any other text without `/` is refused before the thread is read. |
| 6036 | `lancer.fichier_pose_refuse` | A file that a plan places is a regular file next to the plan, of at most 4 MiB, whose SHA-256 is the one the plan writes. |
| 6037 | `lancer.rapport_sans_mur` | A plan written from a report is launched only under a profile that requires the wall. |
| 6038 | `lancer.rapport_refuse` | A hermes-security report is read strictly, and a plan is written only for a finding it keeps. |
| 6039 | `lancer.reference_refusee` | A rehearsal's reference is a commit that descends from the base, and each file it changes is one a task may write. |
| 6040 | `lancer.compilation_partagee` | Retired: neither a hand nor a replayed proof gets the cargo variables that send every sandbox's build to one folder. |
| 6041 | `lancer.fichier_deja_la` | `lydite new` replaces no file: when one of those it would write is already there, in either language, it writes none; with `--keep`, it writes only the missing ones. |
| 6042 | `lancer.sorte_refusee` | In this version, a profile of the kind `commande` is only read, accepted, shown and checked (`lydite doctor`), and a plan is rehearsed under it unless it was written from a report: no hand of this kind starts, and none splits an objective or works from an issue or a report. |
| 6043 | `lancer.arret_demande` | Once `lydite stop` has asked a launch to stop, it opens no new wave, except to review or correct what its hands have already done. |
| 6044 | `lancer.plafond_trop_bas` | The review reserve of a launch (`--review-reserve`) holds one hand, and its ceiling (`--ceiling`) holds the reserve and one more hand, or two when a hand first splits the work into a plan that is then played, each counted at the profile's `plafond`; otherwise nothing is launched. |
| 6045 | `lancer.conducteur_ne_part_pas` | Under a profile of the kind `commande`, its conductor forms its agent once in the wall of the hand (`--check`), with no task, no key and no host to reach. In this version, only `lydite doctor` plays this trial. When that wall cannot be set up, the refusal is 6028; when it is set up and the profile's `programme` is not in it, or is no program there, or when the trial takes too long, it is this one. |
| 6046 | `lancer.base_dit_la_cle` | Under a profile of the kind `commande`, the wave's proof, played on the base before any hand, does not print the provider's key, nor its masked form in the end of its output, nor ask for a host whose name holds it: the first merge would play it again and be refused (7023), its hand paid. The same holds for the head that a correction or the retry of a red CI starts from. Found, the key is to be revoked, and no hand of that wave starts. |
| 7001 | `vague.bac_impossible` | Each task has its own worktree, which git creates just before its hand; a task without a worktree is refused, and the others go on. |
| 7002 | `vague.main_active` | A task never has two active hands: a hand starts only on a task with no lease, open or expired. |
| 7003 | `vague.resultat_perime` | A result is taken only if it carries the attempt of its task's open lease; any other is stale. |
| 7004 | `vague.main_expiree` | A hand that has returned nothing when its lease runs out expires, and its task is refused without a retry. |
| 7005 | `vague.main_tuee` | A hand that Lydite killed at its deadline is not retried, and its task is refused: killing it does not prove that its whole tree is dead. |
| 7006 | `vague.claude_touche` | A hand touches no `.claude/` folder of its worktree, at any depth, except the state that Claude Code keeps there itself outside git; Lydite checks it before any retry in that worktree, and at the freeze, in what it commits as in the history it brings. A wall stop, an empty read-only ordinary file laid by the sandbox, is not a write by the hand. |
| 7007 | `vague.conflit` | A hand's work merges onto the wave's head without conflict; in conflict, it is refused without a retry. |
| 7008 | `vague.preuve_rouge` | After each merge, the wave's proof passes on the head, and so does the own proof of each task merged there; red, the merge is undone and the task refused without a retry. |
| 7009 | `vague.git_impossible` | The wave's git steps succeed; any other git failure refuses the task without advancing the wave's branch. |
| 7010 | `vague.assemblage_ferme` | The wave's worktree returns to its head after each failure; if it cannot, the assembly closes and nothing is merged into it any more. |
| 7011 | `vague.sautee` | A task starts only if all its dependencies are assembled; otherwise it is skipped, without a worktree. |
| 7012 | `vague.fil_injoignable` | Every step of the wave is noted in the thread before it acts; a failed note stops the starts and the merges. |
| 7013 | `vague.hors_fichiers` | A hand changes only the paths of its task's `fichiers`; any other path turns its attempt red. A file shaped like a wall stop is not counted, whoever laid it: an empty, read-only, untracked ordinary file, absent from the starting commit and under no linked folder, directly under `.claude/`, at the root under one of the names the wall never lets a hand write (`.gitconfig`, `.gitmodules`, `.bashrc`, `.bash_profile`, `.zshrc`, `.zprofile`, `.profile`, `.ripgreprc`, `.mcp.json`, `.vscode`, `.idea`), or at a path the profile protects. |
| 7014 | `vague.bac_touche` | The splitter and the reviewer write only their own file, an ordinary one that the repository does not ignore, at the root of their worktree; nothing else changes there. A file shaped like a wall stop, as rule 7013 describes it, is not counted. |
| 7015 | `vague.remarques_illisibles` | The reviewer's file follows the `remarques 2` format; otherwise its attempt is red. |
| 7016 | `vague.relecture_manquee` | The work of a critical task is pushed only once reviewed; a review that is set aside, and nothing is pushed. |
| 7017 | `vague.bloquantes_restantes` | Blocking remarks are worth a single correction; not assembled, or blocking again at the second review, nothing is pushed. |
| 7018 | `vague.chemin_protege` | A hand changes no path that its profile protects (proteges), nor any file or folder that Lydite always protects, such as `AGENTS.md`, `.agents/skills/` and `lydite.project` (the README has the list), neither by an edit nor by a command. A file shaped like a wall stop, as rule 7013 describes it, is not counted. |
| 7019 | `vague.plafond_atteint` | A hand that reaches its spending cap is stopped and not retried; its task is refused, and what follows is for the human. |
| 7020 | `vague.bloquante_hors_de_portee` | A blocking remark targets a file that the correction cannot touch; the wave stops before any correction and nothing is pushed. |
| 7021 | `vague.ouverture_executable` | A hand adds or changes no file that runs when the branch is next opened (.mcp.json, .vscode, .idea, a shell or git configuration file); the freeze that carries one is refused before the merge. |
| 7022 | `vague.empreinte_differente` | A file that the plan pins by `sha256` has that SHA-256 in the commit Lydite freezes; otherwise the task is refused without a retry, and nothing of it is merged. |
| 7023 | `vague.cle_trouvee` | A hand of the kind `commande` leaves its provider's key neither in what it prints, nor in the output of the proofs of its attempt or of its merge, or of the plan's formatting, nor in the name of a host that it or they ask for, nor in the files that it changed and that git does not ignore, nor in their names. Lydite looks for the last sixteen characters of the key, and, in what it keeps, for its masked form (the first eight, `...`, the last four), each in UTF-8 and in UTF-16, before it notes or merges anything of this attempt, and before it notes the output of a proof replayed after the merge; found, the task is refused without a retry, a merge already made is undone, and the key is to be revoked. When the proof that said it was played after a merge, or for a task whose sandbox starts from what is merged (it depends on another, or it is a correction or the retry of a red CI), or when the key is found anywhere else in such a task once its proof has run, the hands that have not started are held too, and nothing of the wave is pushed: a part of the key may be in a task merged before. A sandbox whose head the hand moved is not taken, so no commit of its own enters the branch. This is a net for an accident, not a barrier: a key that is cut, encoded or written otherwise is not seen, and a value of fewer than twelve characters is not looked for. Only the wall is a barrier. |
| 7024 | `vague.arret_demande` | Once `lydite stop` has asked a launch to stop, no new task starts and no failed one is retried, except those of a review or a correction; the hands at work finish. |
| 7025 | `vague.cle_refusee` | When the API refuses the key or the login of a hand (HTTP 401), its task is refused without a retry and no other hand of the wave starts, because they all use the same one; the running hands finish. |
| 7026 | `vague.changement_cache` | A file that git tracks, changed or deleted in a hand's worktree, is not hidden from git by the mark `assume-unchanged` or `skip-worktree`; hidden, it turns the attempt red, and Lydite does not commit it while the mark hides it. |
| 7027 | `vague.plafond_du_lancement` | Under `--ceiling`, a hand starts only if what the launch has counted, plus the profile's `plafond` for each hand at work and for this one, stays within the ceiling, less the review reserve unless it is a reviewer. Without room, it waits while another hand of its wave is at work, then is not started. |
| 8001 | `forge.distant_illisible` | With `--pr`, the target repository has a remote `origin` whose URL names a host, an owner and a repository. |
| 8002 | `forge.base_inconnue` | The base that `--pr` names is a branch of the remote, which Lydite fetches before the wave. |
| 8003 | `forge.gh_injoignable` | `gh` starts and says it is logged in to the remote's host before the wave. |
| 8004 | `forge.rien_a_pousser` | The wave's branch has at least one more commit than its base; otherwise nothing is pushed. |
| 8005 | `forge.publication_refusee` | Lydite publishes no change under `.github/`, no path of the workstation, no commit it did not make, no word of the user's `garde` file, and no added line that has the shape of a known key; publishing those is for the human. With `--pr`, a plan is refused before any task starts when its `fichiers` list a path under `.github/`, or when what the pull request quotes from it has the path of the home folder, of Lydite's folder or of the target folder, or a word of the `garde` file. A path of a single name, such as `/root`, does not count where a name touches it on both sides. |
| 8006 | `forge.poussee_refusee` | The wave is pushed without force, within its deadline; otherwise Lydite stops there. |
| 8007 | `forge.pr_impossible` | Once the branch is pushed, `gh` opens the PR against the base and reads it back on the pushed sha; otherwise the branch stays pushed, and the human checks whether it has a PR. |
| 8008 | `forge.ci_muette` | The PR's CI gives its verdict within its deadline; a PR without CI is never taken. |
| 8009 | `forge.a_reintegrer` | Lydite retries a red CI only on a PR without conflict whose base has not moved; otherwise the base is to be merged back in. |
| 8010 | `forge.pr_changee` | While Lydite waits for its CI, the PR carries the pushed sha, is not closed, and is not merged on a red CI; otherwise it stops. |
| 8011 | `forge.ci_rouge` | A red CI is worth a single retry, with the error in context; red again, or the retry not assembled, the PR stays open and red. |
| 8012 | `forge.issue_illisible` | The issue that `--issue` names is read by `gh`, exists on the remote `origin` and is open; otherwise nothing is launched. |
| 8013 | `forge.issue_trop_longue` | The issue's title and body are UTF-8 and weigh 64 KiB at most together (65,536 bytes); otherwise nothing is launched. |
