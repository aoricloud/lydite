//! L'assemblage d'une vague à plan. Sa branche, `lydite/vague-<v>`, part de la base et seul Kraken l'avance ; son
//! worktree, `<dossier>/bacs/vague-<v>`, détaché, reçoit les prises une à une, dans l'ordre d'arrivée, et y rejoue la
//! preuve de la vague après chacune, puis la preuve propre de chaque tâche déjà entrée, celle de la tâche qui entre
//! comprise : une preuve propre tient sur la tête de la vague, pas seulement dans le bac de sa tâche. Avant chacune, le
//! worktree revient à la fusion, et il y revient après la dernière ; ce que git ignore y reste d'une preuve à l'autre.
//!
//! L'invariant : la branche vaut la base, ou un commit dont les preuves sont vertes et la fusion notée ; elle ne porte
//! jamais l'état de Claude Code. Un retour à la tête raté ferme l'assemblage, pour qu'aucune fusion ne parte d'un état
//! mêlé. Kraken n'écrit dans le dépôt visé que des branches et des worktrees sous `.git`, et aucun `verif-*.tmp` ne
//! reste : les journaux de la preuve vivent dans le dossier de Kraken et s'effacent. Chaque geste git passe par
//! `git::geste`, qui ne joue ni crochet ni moniteur de fichiers du dépôt visé, et ne signe pas ce qu'il commite.
//!
//! Sous un mur exigé seulement, les pilotes de filtre et de fusion que nomment les `.gitattributes` d'un bac ne
//! tournent, hors du mur, que si une configuration les définit : celle du git commun du dépôt visé, que la main
//! n'écrit pas, celle du git-dir que Kraken a lu à la pose du worktree, avant toute main (`bac::poser`), et que
//! chacun de ses gestes porte au lieu de suivre le `.git` du bac, ou la configuration globale de git (celle de
//! l'utilisateur, et celle du système), dont les pilotes tournent aussi. Une main ne peut donc ni définir un pilote
//! ni détourner un geste vers un dépôt dont la configuration en définit un : ce ne sont que ceux que l'humain a posés
//! dans le dépôt visé ou dans la configuration globale de git.
//!
//! Les chemins que le profil protège (`proteges`, 7018) se jugent aux mêmes deux endroits, avant les `fichiers` : à la
//! fin de chaque tentative (`proteges_tenus`), un chemin protégé changé la rougit ; au gel, la tâche est refusée et
//! rien d'elle n'est fusionné, qu'elle ait des `fichiers` ou non. Ce qui commande des agents (`AGENTS.md`, les leçons
//! de `.agents/skills/`..., voir `profil::PROTEGES_D_OFFICE`) est toujours de ces chemins, à toute profondeur, que le
//! profil ait ou non une clé `proteges` : une main n'en change aucun.
//!
//! Avant l'assemblage, `fichiers_tenus` juge ce que la main a changé dans son bac contre les `fichiers` de sa tâche
//! (7013) : la vague le joue à la fin de chaque tentative prise, avant qu'elle ne soit notée, et un chemin de trop la
//! rougit, pour que la relance le reçoive. Le gel est jugé de même, contre les mêmes `fichiers` : un chemin de trop
//! qu'il porte est refusé sans relance, et la fusion n'a pas lieu. Le gel est jugé aussi contre tout dossier `.claude`
//! (7006), que la tâche ait des `fichiers` ou non : `sans_claude` juge le bac avant le gel, et un `.claude` écrit ou
//! commité dans le bac après lui, même ôté avant le gel, entrerait dans la branche sans ce second jugement ; un tel
//! chemin est refusé sans relance, et la fusion n'a pas lieu. Il l'est de même contre les noms de `TOUJOURS_REFUSES`
//! (`.mcp.json`, `.vscode`...), que le mur ne ferme qu'à la racine et s'ils existent déjà : un tel fichier neuf est le
//! refus 7021, à la racine, et dans tout dossier pour ceux de l'éditeur et de l'agent ([`DANS_TOUT_DOSSIER`]).
//! Le découpeur et le relecteur, qui n'écrivent que leur
//! fichier, sont tenus par `seul_change` (7014).
//!
//! Un fichier que le plan épingle par `sha256` se juge de même aux deux endroits, sur ce que git garde et non sur le
//! disque (`git::empreinte_gardee`) : à la fin de chaque tentative (`epingles_tenues`), sur l'index du bac, pour les
//! épingles de la tâche et celles d'une autre tâche dont la main a changé le fichier ; au gel (`epingles_gelees`),
//! sur le commit gelé, pour les épingles de la tâche et celles d'une autre dont le gel a changé le fichier, quels que
//! soient `fichiers` et `proteges`, juste avant la fusion. Au gel, un écart est le refus 7022.
//!
//! La base s'éprouve par la preuve de la vague (6022) à l'ouverture de l'assemblage, et, pour un découpage, avant le
//! découpeur (`eprouver_la_base`), par la même épreuve mise à part (`eprouver`). Verte, la preuve ne doit rien laisser
//! dans sa copie de la base que git voie, ni sous un dossier `.claude`, même ignoré (`reste_de_la_preuve`) : un tel
//! reste paraîtrait dans chaque bac et rougirait une main innocente. Seule une suite de vague, correction ou relance de
//! CI (`ouvrir_une_suite`), part malgré un reste : elle part d'un travail déjà payé.
//!
//! Ce module ne connaît pas les événements du fil : la note d'une fusion lui vient par une fermeture.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::branchements::bac::{
    CLAUDE, butees_du_bac, chemins_sous_claude, exclusions_de_l_etat, poser, sans_claude, temporaire_de,
};
use crate::branchements::git::{
    Arbre, BORNE_EMPREINTE, Gardee, changes_caches, decrire, empreinte_gardee, entree_de_l_index, faire, geste,
    tout_montrer,
};
use crate::coeur::cles::{CleVue, masquer, masquer_le_refus, porte_une_trace, traces_de};
use crate::coeur::erreur::{Code, Refus, nommee};
use crate::coeur::fil::{Heures, lot};
use crate::coeur::natif::TOUJOURS_REFUSES;
use crate::coeur::plan::{Plan, couvre};
use crate::coeur::profil::{Profil, protege_d_office};
use crate::coeur::texte::en_ligne;
use crate::conduite::heures::rejouer_a_l_heure;

/// Les chemins qu'un refus 7013 cite au plus, pour ce que la main a changé comme pour les `fichiers` de sa tâche :
/// au-delà, il dit le nombre des autres. Le refus tient dans l'erreur de la tentative, que le fil note et que la
/// relance lit.
const CITES_MAX: usize = 20;

/// La correction d'un chemin changé hors des `fichiers` de la tâche (7013), que la relance reçoit en contexte.
const HORS_FICHIERS: &str = "Put each of these paths back as in the base, or remove it, in this same sandbox: work is \
                             taken only if it changes only the paths of `fichiers`, a folder (ending in `/`) covering \
                             what it contains. If your proof writes one of them because of your change, make it write \
                             elsewhere; if it would without your change, .gitignore must name it: do it if that file \
                             is yours to change, otherwise say so and stop.";

/// La correction d'un chemin changé hors des `fichiers` de la tâche, vu au gel (7013) : la fusion n'a pas eu lieu, et
/// la tâche est refusée sans relance automatique.
const HORS_FICHIERS_GEL: &str = "The task is refused, and there is no automatic retry; the merge did not happen, and \
                                 the wave branch and the wave's worktree stay at their head. New work that changes \
                                 only the paths of `fichiers`, a folder (ending in `/`) covering what it contains, \
                                 will start again from this head.";

/// La correction d'un chemin protégé changé pendant une tentative (7018), que la relance reçoit en contexte.
const PROTEGE: &str = "Restore these paths as in the base, in this same sandbox, then run your proof again: only the \
                       human opens a path of `proteges`, in the profile, and no hand may change a file that instructs \
                       agents, or `lydite.project`: a person does it with the agent they work with, in a pull request. \
                       If your task asks for it, do the rest and say so at the end; if nothing is left to do, or if a \
                       tool that the work needs writes them by itself, end with `IMPOSSIBLE: <reason>`. Do not change \
                       them by an edit, nor by a command.";

/// La correction d'un chemin protégé que le gel porterait (7018) : la fusion n'a pas eu lieu.
const PROTEGE_GEL: &str = "The task is refused and nothing of it is merged. Restore these paths as in the base, take \
                           them out of the task if it asks for them, then run it again: only the human opens a path of \
                           `proteges`, in the profile, and no hand may change a file that instructs agents, or \
                           `lydite.project`: a person does it with the agent they work with, in a pull request.";

/// La correction d'un changement caché à git par une marque de l'index (7026), que la relance reçoit en contexte.
/// Remettre le fichier vient d'abord, et la marque reste : ôtée, elle laisserait au gel ce que la preuve y écrit
/// ensuite.
pub(crate) const CACHE: &str = "Put each of these files back as git's index has it (`git show :<file>` gives its \
                                content, or `git cat-file --filters :<file>` if .gitattributes converts it), and \
                                leave the mark. Only if the change is part of your task, remove the mark instead: \
                                `git update-index --no-assume-unchanged <file>`, then `git update-index \
                                --no-skip-worktree <file>`; Lydite then commits what the file holds. If git refuses \
                                these commands, say so and stop. Never remove it from a file that your proof writes: \
                                Lydite would commit what the proof puts there. If your proof leaves such a change \
                                when it passes, or hides a file that your task changes, make it write in a file that \
                                .gitignore names and hide nothing, or say so and stop if you cannot. If \
                                `core.ignoreStat` is true in the git configuration, git sets `assume-unchanged` by \
                                itself on each file that it updates: once your work is done, run the first of these \
                                commands on each file that your task changes. A password or a local setting stays \
                                out of the files that git tracks.";

/// La même (7026), pour le découpeur et le relecteur, dont rien ne se commite que leur fichier.
pub(crate) const CACHE_JUGE: &str = "Put each of these files back as git's index has it (`git show :<file>` gives \
                                     its content, or `git cat-file --filters :<file>` if .gitattributes converts \
                                     it), and leave the mark. You write only the file that you are asked for; if a \
                                     proof that you play leaves this change, put the file back after it.";

/// La correction d'un changement caché à git, vu au gel (7026) : la fusion n'a pas eu lieu, et la tâche est refusée
/// sans relance automatique.
const CACHE_GEL: &str = "The task is refused, and there is no automatic retry; nothing of it is frozen or merged, and \
                         the wave branch stays at its head. New work that leaves no change under these marks will \
                         start again from this head.";

/// La correction d'un `.claude` que le gel prendrait (7006), vu après `sans_claude` : la fusion n'a pas eu lieu, et la
/// tâche est refusée sans relance automatique.
const CLAUDE_GELE: &str = "The task is refused, and there is no automatic retry; the merge did not happen, and the \
                           wave branch and the wave's worktree stay at their head. A setting, a hook, a command, a \
                           skill, an agent or a project memory is set by the human, outside the wave; new work that \
                           writes in no .claude folder will start again from this head.";

/// La correction d'un fichier d'ouverture que le gel porterait (7021) : la fusion n'a pas eu lieu, et la tâche est
/// refusée sans relance automatique.
const OUVERTURE_GELEE: &str = "The task is refused, and there is no automatic retry; the merge did not happen, and \
                               the wave branch and the wave's worktree stay at their head. A file that the editor, \
                               the agent or the shell runs when the branch is next opened (.mcp.json, .vscode or \
                               .idea in any folder; at the root, the other names that rule 7013 lists) is set by the \
                               human, outside the wave; new work that adds or changes none of them, and removes none \
                               from the root, will start again from this head.";

/// Ceux de [`TOUJOURS_REFUSES`] que 7021 refuse dans tout dossier : l'éditeur et l'agent les lisent dans celui qu'on
/// ouvre, et dans un dépôt de plusieurs projets, c'est souvent un sous-dossier. Les autres ne valent qu'à la racine :
/// ouvrir un sous-dossier ne joue aucun d'eux, et les refuser fermerait Lydite à un dépôt de réglages, qui les range
/// ainsi (`bash/.bashrc`).
// raccourci : un tel dépôt peut être lié au dossier personnel, et le shell y lit alors ce fichier ; monter (`proteges`
// le nomme déjà) si une personne en mène un avec Lydite
const DANS_TOUT_DOSSIER: [&str; 3] = [".mcp.json", ".vscode", ".idea"];

/// La correction d'un fichier épinglé par `sha256` que le gel ne porte pas sous l'empreinte du plan (7022) : la fusion
/// n'a pas eu lieu, et la tâche est refusée sans relance automatique.
const EMPREINTE_GELEE: &str = "The task is refused, and there is no automatic retry; the merge did not happen, and \
                               nothing of it is merged. Run the task again in a fresh wave. The SHA-256 to pin is \
                               that of the bytes git stores, which in a repository that normalizes line endings are \
                               not those on the disk.";

/// La correction d'un git qui ne dit pas ce que la main a changé (7009).
const SANS_LISTE: &str = "Check that git runs and that the sandbox is a worktree of the target repository: without \
                          knowing what the hand changed, its attempt cannot be taken.";

/// La correction d'un bac du découpeur ou du relecteur qui porte autre chose que son fichier (7014), que la relance
/// reçoit en contexte.
const SEUL: &str = "Write your file, and nothing else, at the root of the sandbox, as an ordinary file that the \
                    target repository does not ignore; put every other path back as in the base, or remove it, and \
                    commit nothing.";

/// La correction d'une base rouge (6022).
const BASE_ROUGE: &str = "Give the wave a proof that passes where Lydite plays it: at the root of a fresh copy of the \
                          base commit, without what is not committed (your changes, .venv, node_modules) or, with \
                          `--pr`, not pushed to that branch. The proof must install what is missing, in folders \
                          that .gitignore names. A required wall closes the network and your home folder: in the \
                          profile, name the domains the proof may reach (`reseau`) and the folders it may read \
                          (`lecture`), raise `delai_preuve` if it is too short, and accept the profile again. \
                          Under `sorte = commande`, that wall also closes the top-level folders that are not the \
                          system's (/opt, /var, /srv and the like), which `lecture` can name, and passes few \
                          environment variables: PATH keeps its absolute folders, and JAVA_HOME or DATABASE_URL, \
                          for example, are not set. To \
                          repair the base, write a plan (`--plan`) whose header proof passes on this base, and give \
                          the repair task its own `preuve`. Then run again.";

/// La correction d'une preuve verte sur la base qui y laisse un changement que git voit, ou qu'une marque de l'index
/// lui cache, ou un chemin sous un dossier `.claude` (6022).
const RESTE_DE_LA_PREUVE: &str = "Make the proof leave nothing for git to see, then run again. Name in .gitignore \
                                  what it creates, and commit once what it changes in a file that git tracks. Never \
                                  commit what it hides from git with `assume-unchanged` or `skip-worktree`, which \
                                  can be a password: make it write that in a file that .gitignore names, or put the \
                                  file back before it ends. Make it write elsewhere what changes at every run, and \
                                  anything it puts in a `.claude/` folder, even one that git ignores. If `git \
                                  status` shows these files as changed in a fresh clone, before any proof, run `git \
                                  add --renormalize .` and commit. If git tracks one of these files, without such a \
                                  mark, and, after the proof, `git diff` shows nothing for it, the proof most likely \
                                  rewrites it with other line endings: set `eol=lf` or `eol=crlf` for it in \
                                  .gitattributes, as the proof writes it, and commit. With `--pr`, push these \
                                  commits too. What a proof writes in a sandbox would pass for the work of its hand, \
                                  or get its task refused.";

/// La correction d'un git qui ne dit pas ce que la preuve de la vague a laissé sur la base (6006) : aucune main n'y est
/// pour rien.
const RESTE_ILLISIBLE: &str = "Check that git runs in the target repository and that the base is a commit of it, then \
                               run again.";

/// Tout dossier `.claude` d'un bac, à toute profondeur et en toute casse, ce qui est sous lui comme l'entrée elle-même,
/// ôtés d'un geste de git : ce que la main y change est à 7006, qui ne fige ni ne relance ce bac.
const SOUS_CLAUDE: [&str; 2] = [":(exclude,icase,glob)**/.claude/**", ":(exclude,icase,glob)**/.claude"];

/// La correction d'une preuve rouge à la fusion (7008) qui est celle de la vague, ou la preuve propre de la tâche qui
/// entre.
const PREUVE_ROUGE: &str = "The task is refused without a retry, and the wave branch did not move. This proof ran in \
                            the wave's folder, which does not get the files that git ignores in the hand's sandbox \
                            (node_modules, .venv), and keeps those of earlier proofs: a proof that needs them must \
                            install them each time. Read the end of its output, then run the task again on the head \
                            of the wave.";

/// La correction d'une preuve propre rouge à la fusion (7008), que porte une autre tâche que celle qui entre.
const PREUVE_PROPRE_ROUGE: &str = "The task is refused without a retry, and the wave branch did not move: its work \
                                   turns red a proof that was green, or that proof does not pass again in the wave's \
                                   folder. If it must undo what that proof checks, remove that proof from the plan, or \
                                   change it so that it stays green with this work. `lydite rehearse` plays these \
                                   proofs without any hand.";

/// La correction de la clé du fournisseur dans la sortie d'une preuve rejouée à la fusion (7023).
const CLE_A_LA_FUSION: &str = "Revoke this key at your provider, set a new one in that variable, then run the task \
                               again in a fresh wave. The task is refused without a retry, the wave branch did not \
                               move, and that output is not noted. The hand's sandbox and its branch \
                               (`lydite/main-...`), like the wave's branch and folder, may hold the key.";

/// La correction de la clé du fournisseur dans la sortie de la preuve jouée sur la base (6046).
const CLE_A_LA_BASE: &str = "No hand started. Revoke this key at your provider, and set a new one in that variable. \
                             Then take the old one out of the base, or keep that proof from saying it, and launch \
                             again: the history of your repository may still hold it.";

/// La même pour une suite de vague, la correction d'une relecture ou la relance d'une CI : des mains ont déjà tourné,
/// et sa base est leur travail.
const CLE_A_LA_SUITE: &str = "Revoke this key at your provider, and set a new one in that variable. The head that this \
                              wave starts from is the work of earlier hands, and may hold the key, whole or in parts: \
                              so may its branch and, if it is pushed, its pull request.";

/// La correction d'un assemblage fermé (7010).
const FERME: &str = "Nothing more is merged in this wave, and its branch stays at its last head: look at the wave's \
                     worktree and its locks (index.lock), then run the unassembled tasks again in a fresh wave.";

/// La correction d'un geste git raté dans la vague (7009).
const RATE: &str = "The wave branch did not advance for this task: check that git runs and that the sandbox and the \
                    wave's worktree are worktrees of the target repository.";

/// L'assemblage ouvert d'une vague : son worktree, sa branche et sa tête, et la preuve qu'il rejoue après chaque
/// fusion.
pub(crate) struct Assemblage<'a> {
    depot: PathBuf,
    /// Le dossier de Kraken, où vivent les journaux de la preuve.
    dossier: PathBuf,
    profil: &'a Profil,
    vague: String,
    preuve: String,
    worktree: PathBuf,
    branche: String,
    /// Le sha de la branche : la base, puis la dernière fusion où la branche a avancé.
    tete: String,
    /// Ce qui a fermé l'assemblage, un retour à la tête raté : plus rien ne s'y fusionne.
    fermeture: Option<String>,
    /// Les heures de l'épreuve de la base, que la vague note en s'ouvrant.
    epreuve: Option<Heures>,
    /// Les preuves propres des tâches entrées, un couple (tâche qui la porte, commande) chacune, sans commande deux
    /// fois : celles que Lydite rejoue après chaque fusion, à la suite de la preuve de la vague. Vide à l'ouverture.
    tenues: Vec<(String, String)>,
}

/// Ce que les preuves d'une fusion ont rendu : la fin de la sortie de la dernière preuve jouée, et les heures de
/// chaque preuve jouée, dans l'ordre, celle de la vague d'abord.
#[derive(Debug, Default)]
pub(crate) struct Jouees {
    /// La fin de la sortie de la dernière preuve jouée ; `None` si elle n'a pas pu partir, si rien n'a été
    /// joué, ou si elle a dit la clé du fournisseur.
    pub(crate) verif: Option<String>,
    /// Les heures de chaque preuve jouée qui a pu partir, dans l'ordre où elles se sont jouées.
    pub(crate) heures: Vec<Heures>,
}

impl Jouees {
    /// Note une preuve qui vient d'être jouée : sa sortie devient la dernière, ses heures s'ajoutent.
    fn noter(&mut self, datee: Option<(String, Heures)>) {
        let (verif, heures) = datee.unzip();
        self.verif = verif;
        self.heures.extend(heures);
    }

    /// Note ses heures seules : sa sortie ne doit pas sortir d'ici.
    fn taire(&mut self, datee: Option<(String, Heures)>) {
        self.noter(datee);
        self.verif = None;
    }
}

/// Ouvre l'assemblage de la vague `vague` sur la base (un sha) : la branche `lydite/vague-<v>` sur elle, puis le
/// worktree `<dossier>/bacs/vague-<v>`, détaché sur elle, où la preuve de la vague se joue (journal
/// `verif-<v>-base.tmp`, effacé ; voir [`eprouver`]). Rouge, le worktree et la branche se retirent, et c'est le refus
/// 6022 : éprouver la base protège l'imputation, car un vert d'assemblage ne se doit alors qu'aux tâches. Un geste git
/// raté avant la preuve est le refus 6006, qui porte la commande et la sortie de git ; ce que ce geste a posé se
/// retire. Rien n'est noté ici : la vague note les heures de l'épreuve ([`Assemblage::epreuve`]).
///
/// Verte, la preuve ne doit rien laisser dans le worktree que git voie, ni sous un dossier `.claude` : sinon le refus
/// 6022 et le même retrait, avant toute main ([`reste_de_la_preuve`]).
pub(crate) fn ouvrir<'a>(
    depot: &Path,
    dossier: &Path,
    profil: &'a Profil,
    vague: &str,
    base: &str,
    preuve: &str,
) -> Result<Assemblage<'a>, Refus> {
    ouvrir_selon(depot, dossier, profil, vague, base, preuve, Reste::Refuse)
}

/// [`ouvrir`] pour une suite de vague, la correction d'une relecture ou la relance d'une CI : un reste de la preuve
/// ne la refuse pas, car elle part d'un travail déjà payé qu'il ne doit pas perdre.
pub(crate) fn ouvrir_une_suite<'a>(
    depot: &Path,
    dossier: &Path,
    profil: &'a Profil,
    vague: &str,
    base: &str,
    preuve: &str,
) -> Result<Assemblage<'a>, Refus> {
    ouvrir_selon(depot, dossier, profil, vague, base, preuve, Reste::Permis)
}

/// Ce que l'épreuve de la base fait d'un reste de la preuve verte, changé ou neuf pour git, ou sous un `.claude`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reste {
    /// Le refus 6022.
    Refuse,
    /// Rien n'est lu : une suite de vague.
    Permis,
}

fn ouvrir_selon<'a>(
    depot: &Path,
    dossier: &Path,
    profil: &'a Profil,
    vague: &str,
    base: &str,
    preuve: &str,
    reste: Reste,
) -> Result<Assemblage<'a>, Refus> {
    let assemblage = Assemblage {
        depot: depot.into(),
        dossier: dossier.into(),
        profil,
        vague: vague.into(),
        preuve: preuve.into(),
        worktree: dossier.join("bacs").join(format!("vague-{vague}")),
        branche: format!("lydite/vague-{vague}"),
        tete: base.into(),
        fermeture: None,
        epreuve: None,
        tenues: Vec::new(),
    };
    let cle = profil.cle_a_chercher();
    let rate = |vu: String| {
        let correction = format!(
            "Check that git runs in the target repository, and that neither the branch {} nor the folder {} exists, \
             then run again.",
            assemblage.branche,
            assemblage.worktree.display()
        );
        masquer_le_refus(Refus::new(Code::EntreeSortie, vu, correction), cle)
    };
    // La branche d'abord : si elle existe déjà, rien n'est posé, et rien de ce qui n'est pas à cette vague ne se
    // retire.
    faire(geste(depot, &["branch", &assemblage.branche, base])).map_err(rate)?;
    if let Err(vu) = poser(depot, &assemblage.worktree, &["--detach"], base) {
        let retrait = assemblage.effacer_branche().err().map_or_else(String::new, |echec| format!("\nthen {echec}"));
        return Err(rate(format!("{vu}{retrait}")));
    }
    let journal = dossier.join(format!("verif-{vague}-base.tmp"));
    match eprouver(profil, preuve, &assemblage.worktree, &journal, base, reste) {
        Ok(epreuve) => Ok(Assemblage { epreuve, ..assemblage }),
        Err(mut refus) => {
            if let Err(echec) = assemblage.retirer() {
                refus.preuve = format!("{}\nthen {echec}", refus.preuve);
            }
            // Aucune tâche n'est à refuser ici : une clé que la base porte, dans un fichier ou dans son nom, se masque.
            Err(masquer_le_refus(refus, cle))
        }
    }
}

/// L'épreuve de la base : la preuve de la vague, jouée dans `worktree`, posé sur `base`, sa sortie par `journal`,
/// effacé. Verte ou rouge, si elle dit la clé du fournisseur ([`dit_la_cle`]), c'est le refus 6046. Rouge, c'est le
/// refus 6022. Verte, et sauf si le `reste` est permis, elle ne doit rien avoir laissé dans
/// `worktree` ([`reste_de_la_preuve`]) : un reste est le refus 6022, un git qui ne le dit pas le refus 6006. Rend ses
/// heures.
fn eprouver(
    profil: &Profil,
    preuve: &str,
    worktree: &Path,
    journal: &Path,
    base: &str,
    reste: Reste,
) -> Result<Option<Heures>, Refus> {
    let (datee, rejeu, _, vue) = rejouer_a_l_heure(profil, preuve, worktree, journal);
    if let Some(demande) = dit_la_cle(profil, datee.as_ref(), &rejeu, vue) {
        let variable = profil.variable_de_la_cle().unwrap_or_default();
        let rouge = rejeu.err().map_or_else(String::new, |erreur| format!("; that proof is also red there: {erreur}"));
        let dit = if demande { "asks for a host whose name holds" } else { "prints" };
        // Comme au 7023 ([`Assemblage::cle_dite`]) : vue dans toute la sortie, c'est elle, et non sa forme masquée.
        let forme = if vue.dite { "" } else { ", whole or masked" };
        let vu = format!(
            "the wave's proof, played on the base {base}, {dit} the provider's key, which {variable} \
             holds{forme}{rouge}"
        );
        let correction = if reste == Reste::Permis { CLE_A_LA_SUITE } else { CLE_A_LA_BASE };
        return Err(Refus::new(Code::BaseDitLaCle, vu, correction));
    }
    rejeu.map_err(|erreur| {
        Refus::new(Code::BaseRouge, format!("the wave's proof, played on the base {base}: {erreur}"), BASE_ROUGE)
    })?;
    if reste == Reste::Refuse {
        let laisse = reste_de_la_preuve(profil, worktree, base)?;
        if !laisse.is_empty() {
            let preuve = format!(
                "the wave's proof is green on the base {base}, but it leaves changed or new files in its copy: {}",
                citer(&laisse)
            );
            return Err(Refus::new(Code::BaseRouge, preuve, RESTE_DE_LA_PREUVE));
        }
    }
    Ok(datee.map(|(_, heures)| heures))
}

/// Si une preuve rejouée a montré la clé du fournisseur : `Some(true)` dans le nom d'un hôte qu'elle a demandé,
/// `Some(false)` dans ce qu'elle a écrit ([`CleVue`]), ou, même masquée ([`traces_de`]), dans ce que Lydite en garde.
/// Seule la sorte `commande` a une clé à chercher.
fn dit_la_cle(
    profil: &Profil,
    datee: Option<&(String, Heures)>,
    rejeu: &Result<(), String>,
    vue: CleVue,
) -> Option<bool> {
    let traces = traces_de(profil.cle_a_chercher());
    let mut dits = datee.map(|(verif, _)| verif).into_iter().chain(rejeu.as_ref().err());
    let dite = vue.dite || dits.any(|dit| porte_une_trace(dit.as_bytes(), &traces));
    (vue.hote || dite).then_some(vue.hote)
}

/// Ce que le refus d'une vague cite d'`echec`, celui de sa suite qui ne s'ouvre pas : son code, sa preuve et, s'il y a
/// une clé à révoquer, sa correction.
pub(crate) fn citer_l_echec(echec: &Refus) -> String {
    let conseil = if echec.code == Code::BaseDitLaCle { format!(". {}", echec.correction) } else { String::new() };
    format!("{}: {}{conseil}", echec.code, echec.preuve)
}

/// Ce que la preuve de la vague a laissé dans `worktree`, posé sur `base` : les chemins changés, ou neufs et que git ne
/// ignore pas, même cachés à git par une marque de l'index ([`chemins_lus`], de `base`), et ceux que `sans_claude`
/// verrait ([`chemins_sous_claude`]), que `chemins_lus` taît : sous un dossier `.claude`, à toute profondeur, même dans
/// un dossier que git ignore (un paquet installé peut porter son `.claude/`). Triés, chacun une fois. Une butée du mur
/// n'est pas un reste. Un git qui ne dit pas ce reste est le refus 6006, dont la correction n'accuse aucune main.
fn reste_de_la_preuve(profil: &Profil, worktree: &Path, base: &str) -> Result<Vec<String>, Refus> {
    let illisible = |refus: Refus| {
        let preuve =
            format!("git does not say what the wave's proof leaves in its copy of the base {base}: {}", refus.preuve);
        Refus::new(Code::EntreeSortie, preuve, RESTE_ILLISIBLE)
    };
    let mut chemins = chemins_lus(worktree, base, profil.proteges()).map_err(illisible)?;
    chemins.extend(chemins_sous_claude(worktree, base).map_err(illisible)?);
    chemins.sort();
    chemins.dedup();
    Ok(chemins)
}

/// Éprouve la base avant le découpeur, par la même épreuve que `ouvrir` ([`eprouver`]) : un worktree détaché sur elle,
/// `<dossier>/bacs/base-<lot>`, où la preuve de la vague se joue (journal `verif-<lot>-base.tmp`, effacé), puis qui se
/// retire de force, avec ce que la preuve y a laissé : il n'est qu'à Kraken. Rouge, c'est le refus 6022, et aucune main
/// ne part. Un dossier de Kraken qui ne se crée pas, un geste git raté, ou un worktree qui ne se retire pas après une
/// épreuve verte, est le refus 6006, qui porte sa commande et la sortie de git. Rien n'est noté ici : rend les heures
/// de l'épreuve, que la vague du découpeur note en s'ouvrant.
// raccourci : la base s'éprouve deux fois, ici puis à l'ouverture de la vague du plan, ce qui coûte une preuve de plus,
// des minutes sur certains dépôts, et non des jetons ; monter vers une épreuve gardée par sha si elle pèse
pub(crate) fn eprouver_la_base(
    depot: &Path,
    dossier: &Path,
    profil: &Profil,
    base: &str,
    preuve: &str,
) -> Result<Option<Heures>, Refus> {
    fs::create_dir_all(dossier).map_err(|e| nommee(e, format!("creating the state folder {}", dossier.display())))?;
    let lot = lot();
    let worktree = dossier.join("bacs").join(format!("base-{lot}"));
    let rate = |vu: String| {
        let correction = format!(
            "Check that git runs in the target repository, and that the folder {} does not exist, then run again.",
            worktree.display()
        );
        masquer_le_refus(Refus::new(Code::EntreeSortie, vu, correction), profil.cle_a_chercher())
    };
    poser(depot, &worktree, &["--detach"], base).map_err(rate)?;
    let journal = dossier.join(format!("verif-{lot}-base.tmp"));
    let epreuve = eprouver(profil, preuve, &worktree, &journal, base, Reste::Refuse);
    let mut retrait = geste(depot, &["worktree", "remove", "--force"]);
    retrait.arg(&worktree);
    let echecs: Vec<String> =
        [faire(retrait).map(drop), effacer_le_temporaire(&worktree)].into_iter().filter_map(Result::err).collect();
    let retrait = if echecs.is_empty() { Ok(()) } else { Err(echecs.join("\n")) };
    match (epreuve, retrait) {
        (Ok(heures), Ok(())) => Ok(heures),
        (Ok(_), Err(echec)) => Err(rate(echec)),
        (Err(refus), Ok(())) => Err(masquer_le_refus(refus, profil.cle_a_chercher())),
        (Err(mut refus), Err(echec)) => {
            refus.preuve = format!("{}\nthen {echec}", refus.preuve);
            Err(masquer_le_refus(refus, profil.cle_a_chercher()))
        }
    }
}

fn effacer_le_temporaire(worktree: &Path) -> Result<(), String> {
    let Some(temporaire) = temporaire_de(worktree).filter(|t| t.exists()) else {
        return Ok(());
    };
    fs::remove_dir_all(&temporaire).map_err(|e| format!("removing {}: {e}", temporaire.display()))
}

impl Assemblage<'_> {
    pub(crate) fn branche(&self) -> &str {
        &self.branche
    }

    /// Le sha de la tête de la branche : la base, puis la dernière fusion où la branche a avancé. Une tâche dépendante
    /// part de là.
    pub(crate) fn tete(&self) -> &str {
        &self.tete
    }

    /// Les heures de l'épreuve de la base, jouée à l'ouverture.
    pub(crate) fn epreuve(&self) -> Option<&Heures> {
        self.epreuve.as_ref()
    }

    /// Assemble la prise de la tâche `id`, numéro `k`, dont le bac est parti de `depart` et dont les `fichiers` bornent
    /// le travail (`None` : rien ne borne). Dans l'ordre :
    ///
    /// 1. `sans_claude` sur le bac (7006), puis `rien_de_cache` (7026) ;
    /// 2. le retour du worktree de la vague à la tête ; raté, l'assemblage se ferme (7010) ;
    /// 3. le gel, dans le bac : tout son travail, hors de l'état de Claude Code, dans un commit `<id>` s'il y en a ;
    /// 4. ce que le gel prend ou porte dans son histoire sous un dossier `.claude`, que la tâche ait des `fichiers` ou
    ///    non (7006) : un chemin vu refuse sans relance, et la fusion n'a pas lieu ;
    /// 5. les chemins changés entre `depart` et le gel, jugés contre les `fichiers` (7013) : un chemin de trop refuse
    ///    sans relance, et la fusion n'a pas lieu ;
    /// 6. `merge --no-ff --no-log` du `HEAD` du bac, et non du nom de sa branche : une main qui a changé de branche est
    ///    assemblée avec ce qu'elle a laissé ; `--no-log` parce que `merge.log` ajouterait la liste des commits
    ///    fusionnés au message. En conflit, c'est le refus 7007, qui nomme les fichiers ;
    /// 7. la preuve de la vague, rejouée dans le worktree (journal `verif-<v>-fusion-<k>.tmp`, effacé) ; rouge, 7008 ;
    ///    puis, verte, chaque preuve propre des tâches déjà entrées (`tenues`), puis celles que la prise apporte
    ///    (`propres`) dont la commande n'y est pas déjà, la première rouge arrêtant : 7008, qui nomme la tâche qui la
    ///    porte et celle qui entre. Avant chacune, et après la dernière, le worktree revient à la fusion. Verte ou
    ///    rouge, une preuve qui dit la clé du fournisseur, dans sa sortie ou dans le nom d'un hôte, est d'abord le
    ///    refus 7023 ([`Assemblage::cle_dite`]) ;
    /// 8. `noter(sha, verif)`, qui note la fusion au fil, avec la sortie de la preuve de la vague ; ratée, 7012 ; puis
    ///    la branche avance par `update-ref` sur son ancienne tête ; raté après la note, 7009, dont le `vague.refus`
    ///    suit la note. Les preuves propres neuves rejoignent alors `tenues`.
    ///
    /// Sur un refus, le worktree revient à la tête, et la branche n'a pas bougé ; si ce retour rate, l'assemblage se
    /// ferme, et c'est le refus 7010, sauf d'un 7023, qui reste le sien. Fermé, il refuse toute prise en 7010. Un autre
    /// échec de git est le refus 7009.
    /// Rend le `verif` de la dernière preuve jouée (`None` si elle n'a pas tourné, ou a dit la clé), et le sha de la
    /// nouvelle tête ou le refus.
    // raccourci : une tâche en conflit (7007) ou à preuve rouge (7008) est refusée sans relance ; monter vers une
    // relance sur la tête de la vague, l'erreur en contexte, si le besoin s'en montre
    // raccourci : la main d'une tâche qui dépend d'une autre n'apprend pas la preuve de celle-ci, et le refus vient
    // donc après son travail ; monter vers un rejeu dans son bac si le refus coûte
    // raccourci : ce que git ignore reste dans ce worktree d'une preuve à l'autre, celle de la vague comprise à la
    // fusion d'après : un dossier que l'une construit peut en verdir une autre sur une tête qui ne l'a pas ; monter
    // vers un worktree à part pour les preuves propres si une CI montre un tel vert
    #[cfg(test)]
    pub(crate) fn fusionner(
        &mut self,
        bac: &Path,
        depart: &str,
        id: &str,
        fichiers: Option<&[String]>,
        k: usize,
        noter: impl FnOnce(&str, &str) -> io::Result<()>,
    ) -> (Option<String>, Result<String, Refus>) {
        let (jouees, issue) =
            self.fusionner_et_noter_le_gel(bac, depart, id, fichiers, k, &[], &[], |_| Ok(()), |_, _| Ok(()), noter);
        (jouees.verif, issue)
    }

    /// `fusionner`, avec `noter_gel(gel)` appelé juste après le gel du bac (étape 3), avant tout jugement du gel et
    /// avant la fusion : le commit gelé est celui sur lequel porte le verdict de la main. Raté, 7012, comme la note
    /// de la fusion. `epingles` sont celles de tout le plan (voir [`epingles_du_plan`]) : celles de la tâche `id` et
    /// celles des autres, que le gel contrôle aussi (étape 5 bis). Tous les jugements passés, et seulement si la tâche
    /// a des épingles, `noter_empreintes(gel, fichiers)` se joue juste avant la fusion, `fichiers` étant un
    /// `<fichier> <empreinte>` par épingle de la tâche ; raté, 7012. `propres` sont les preuves propres que cette prise
    /// apporte, un couple (tâche, commande) chacune ([`Plan::propres`]) : rejouées après la preuve de la vague, avec
    /// celles des tâches déjà entrées. Rend de plus ce que les preuves ont rendu ([`Jouees`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fusionner_et_noter_le_gel(
        &mut self,
        bac: &Path,
        depart: &str,
        id: &str,
        fichiers: Option<&[String]>,
        k: usize,
        epingles: &[Epingle<'_>],
        propres: &[(String, String)],
        noter_gel: impl FnOnce(&str) -> io::Result<()>,
        noter_empreintes: impl FnOnce(&str, Vec<String>) -> io::Result<()>,
        noter: impl FnOnce(&str, &str) -> io::Result<()>,
    ) -> (Jouees, Result<String, Refus>) {
        if let Some(fermeture) = &self.fermeture {
            let preuve =
                format!("the assembly of wave {} is closed, and {id} does not enter it: {fermeture}", self.vague);
            return (Jouees::default(), Err(Refus::new(Code::AssemblageFerme, preuve, FERME)));
        }
        let bac_juge = sans_claude(bac, depart).and_then(|()| rien_de_cache(bac, CACHE_GEL));
        if let Err(refus) = bac_juge.and_then(|()| self.revenir(&format!("before the merge of {id}"))) {
            return (Jouees::default(), Err(masquer_le_refus(refus, self.profil.cle_a_chercher())));
        }
        let (jouees, issue) =
            self.assembler(bac, depart, id, fichiers, k, epingles, propres, noter_gel, noter_empreintes, noter);
        let issue = match issue {
            Ok(sha) => {
                self.tete.clone_from(&sha);
                let neuves: Vec<(String, String)> = self.neuves(propres).into_iter().cloned().collect();
                self.tenues.extend(neuves);
                Ok(sha)
            }
            Err(refus) => {
                // Ce que git en dit peut citer un nom de fichier, donc la clé.
                let refus = masquer_le_refus(refus, self.profil.cle_a_chercher());
                let pourquoi = format!("after refusal {} of {id} ({})", refus.code, refus.preuve);
                match self.revenir(&pourquoi) {
                    Ok(()) => Err(refus),
                    // Une clé à révoquer passe avant un assemblage fermé, que la tâche d'après dira.
                    Err(ferme) if refus.code == Code::CleTrouvee => Err(Refus { preuve: ferme.preuve, ..refus }),
                    Err(ferme) => Err(ferme),
                }
            }
        };
        (jouees, issue)
    }

    /// Les preuves de `propres` dont la commande n'est pas déjà dans `tenues`.
    fn neuves<'p>(&self, propres: &'p [(String, String)]) -> Vec<&'p (String, String)> {
        propres.iter().filter(|(_, commande)| !self.tenues.iter().any(|(_, deja)| deja == commande)).collect()
    }

    /// Le refus 7023 si `preuve`, rejouée après la fusion de `id`, a dit la clé du fournisseur ([`traces_de`]), dans sa
    /// sortie ou son erreur, ou demandé un hôte à son nom ([`dit_la_cle`]) : la main a pu la laisser en morceaux, où
    /// Lydite ne l'a pas vue, et la preuve la rassembler. Seule la sorte `commande` a une clé à chercher.
    fn cle_dite(
        &self,
        preuve: &str,
        id: &str,
        datee: Option<&(String, Heures)>,
        rejeu: &Result<(), String>,
        vue: CleVue,
    ) -> Option<Refus> {
        dit_la_cle(self.profil, datee, rejeu, vue).map(|demande| {
            let variable = self.profil.variable_de_la_cle().unwrap_or_default();
            let lieu = if demande { "the name of a host asked for by" } else { "the output of" };
            // Toute la sortie se cherche, mais sa forme masquée dans ce que Lydite en garde seulement.
            let forme = if vue.dite { "" } else { ", whole or masked" };
            let vu = format!(
                "the provider's key, which {variable} holds, is in {lieu} {preuve}, replayed after the merge of \
                 {id}{forme}"
            );
            Refus::new(Code::CleTrouvee, vu, CLE_A_LA_FUSION)
        })
    }

    /// Les étapes 3 à 8 de `fusionner`, depuis le worktree de la vague revenu à sa tête.
    #[allow(clippy::too_many_arguments)]
    fn assembler(
        &self,
        bac: &Path,
        depart: &str,
        id: &str,
        fichiers: Option<&[String]>,
        k: usize,
        epingles: &[Epingle<'_>],
        propres: &[(String, String)],
        noter_gel: impl FnOnce(&str) -> io::Result<()>,
        noter_empreintes: impl FnOnce(&str, Vec<String>) -> io::Result<()>,
        noter: impl FnOnce(&str, &str) -> io::Result<()>,
    ) -> (Jouees, Result<String, Refus>) {
        let rate = |vu: String| Refus::new(Code::GitImpossible, vu, RATE);
        let proteges = self.profil.proteges();
        let gel = match geler(bac, depart, proteges, id) {
            Ok(gel) => gel,
            Err(vu) => return (Jouees::default(), Err(rate(vu))),
        };
        if let Err(erreur) = noter_gel(&gel) {
            let preuve = format!("the freeze of {id} ({gel}) is not noted: {erreur}");
            let correction = "Nothing is merged and the wave stops: make the thread writable, then run the \
                              unassembled tasks again.";
            return (Jouees::default(), Err(Refus::new(Code::FilInjoignable, preuve, correction)));
        }
        // `sans_claude` a jugé le bac avant le gel : ce qu'un processus resté derrière la main y écrit ou y commite
        // après lui, sous un dossier `.claude`, entrerait dans la branche sans ce second jugement, que la tâche ait des
        // `fichiers` ou non (une vague sans plan reste ouverte à 7013).
        if let Err(refus) = claude_gele(bac, depart, id, &gel).and_then(|()| ouverture_gelee(bac, depart, id, &gel)) {
            return (Jouees::default(), Err(refus));
        }
        // Le gel est ce que la branche recevra : ses chemins sont jugés contre les `fichiers` de la tâche, même si le
        // contrôle de fin de tentative ne les a pas vus.
        // Un chemin protégé l'emporte sur les `fichiers`, et borne aussi une tâche qui n'en a pas.
        let changes = match chemins_geles(bac, depart, &gel) {
            Ok(changes) => changes,
            Err(refus) => return (Jouees::default(), Err(refus)),
        };
        if let Err(refus) = protegees_changees(&changes, id, proteges, PROTEGE_GEL) {
            return (Jouees::default(), Err(refus));
        }
        if let Some(fichiers) = fichiers
            && let Err(refus) = hors_des_fichiers(changes, id, fichiers, HORS_FICHIERS_GEL)
        {
            return (Jouees::default(), Err(refus));
        }
        // Les épingles `sha256` se jugent sur le commit gelé, que la tâche ait des `fichiers` ou non : le dernier
        // jugement du gel, avant la fusion.
        let lues = match epingles_gelees(bac, depart, id, &gel, epingles) {
            Ok(lues) => lues,
            Err(refus) => return (Jouees::default(), Err(refus)),
        };
        if !lues.is_empty()
            && let Err(erreur) = noter_empreintes(&gel, lues)
        {
            let preuve = format!("the pins of {id} ({gel}) are not noted: {erreur}");
            let correction = "Nothing is merged and the wave stops: make the thread writable, then run the \
                              unassembled tasks again.";
            return (Jouees::default(), Err(Refus::new(Code::FilInjoignable, preuve, correction)));
        }
        if let Err(vu) = faire(geste(&self.worktree, &["merge", "-q", "--no-ff", "--no-log", "-m", id, &gel])) {
            let en_conflit = faire(geste(&self.worktree, &["diff", "--name-only", "--diff-filter=U"]));
            let fichiers: Vec<String> = en_conflit.unwrap_or_default().lines().map(str::to_string).collect();
            if fichiers.is_empty() {
                return (Jouees::default(), Err(rate(vu)));
            }
            let preuve = format!("the merge of {id} on head {} is in conflict: {}", self.tete, fichiers.join(", "));
            let correction = "The task is refused without a retry, and the wave branch did not move: run it again on \
                              the head of the wave, or make the tasks that touch these files depend on one another.";
            return (Jouees::default(), Err(Refus::new(Code::Conflit, preuve, correction)));
        }
        let sha = match faire(geste(&self.worktree, &["rev-parse", "HEAD"])) {
            Ok(sha) => sha.trim().to_string(),
            Err(vu) => return (Jouees::default(), Err(rate(vu))),
        };
        let journal = self.dossier.join(format!("verif-{}-fusion-{k}.tmp", self.vague));
        let mut jouees = Jouees::default();
        let (datee, rejeu, _, vue) = rejouer_a_l_heure(self.profil, &self.preuve, &self.worktree, &journal);
        if let Some(refus) = self.cle_dite("the wave's proof", id, datee.as_ref(), &rejeu, vue) {
            jouees.taire(datee);
            return (jouees, Err(refus));
        }
        // La note de la fusion porte la sortie de la preuve de la vague, non celle de la dernière preuve jouée.
        let de_la_vague = datee.as_ref().map_or_else(String::new, |(verif, _)| verif.clone());
        jouees.noter(datee);
        if let Err(erreur) = rejeu {
            let preuve = format!("the wave's proof, replayed after the merge of {id}: {erreur}");
            return (jouees, Err(Refus::new(Code::PreuveRouge, preuve, PREUVE_ROUGE)));
        }
        // Les preuves propres : celles des tâches déjà entrées, puis celles que cette prise apporte, la première rouge
        // arrêtant. Le worktree revient à la fusion avant chacune, et après la dernière : `ranger` le retire sans
        // forcer, et git refuse d'en retirer un qui a changé.
        let a_rejouer: Vec<&(String, String)> = self.tenues.iter().chain(self.neuves(propres)).collect();
        for (qui, commande) in &a_rejouer {
            if let Err(vu) = remettre(&self.worktree, &sha) {
                let vu = format!("before the proof of task {qui}, replayed after the merge of {id}: {vu}");
                return (jouees, Err(rate(vu)));
            }
            let (datee, rejeu, _, vue) = rejouer_a_l_heure(self.profil, commande, &self.worktree, &journal);
            if let Some(refus) = self.cle_dite(&format!("the proof of task {qui}"), id, datee.as_ref(), &rejeu, vue) {
                jouees.taire(datee);
                return (jouees, Err(refus));
            }
            jouees.noter(datee);
            if let Err(erreur) = rejeu {
                let preuve = format!("the proof of task {qui}, replayed after the merge of {id}: {erreur}");
                let correction = if qui == id { PREUVE_ROUGE } else { PREUVE_PROPRE_ROUGE };
                return (jouees, Err(Refus::new(Code::PreuveRouge, preuve, correction)));
            }
        }
        if !a_rejouer.is_empty()
            && let Err(vu) = remettre(&self.worktree, &sha)
        {
            return (jouees, Err(rate(format!("after the proofs replayed after the merge of {id}: {vu}"))));
        }
        if let Err(erreur) = noter(&sha, &de_la_vague) {
            let preuve = format!("the merge of {id} ({sha}) is not noted: {erreur}");
            let correction = "The merge is undone and the wave stops: make the thread writable, then run the \
                              unassembled tasks again.";
            return (jouees, Err(Refus::new(Code::FilInjoignable, preuve, correction)));
        }
        let reference = format!("refs/heads/{}", self.branche);
        if let Err(vu) = faire(geste(&self.depot, &["update-ref", &reference, &sha, &self.tete])) {
            return (jouees, Err(rate(format!("the merge of {id} is noted, but {vu}"))));
        }
        (jouees, Ok(sha))
    }

    /// Ramène le worktree de la vague à la tête de la branche, `pourquoi` disant à quel moment : `reset --hard`, puis
    /// `clean -ffd`. S'il ne le peut, l'assemblage se ferme, et c'est le refus 7010.
    fn revenir(&mut self, pourquoi: &str) -> Result<(), Refus> {
        let Err(vu) = remettre(&self.worktree, &self.tete) else {
            return Ok(());
        };
        let preuve = format!("the wave's worktree does not return to its head {}, {pourquoi}: {vu}", self.tete);
        let preuve = masquer(&preuve, self.profil.cle_a_chercher());
        self.fermeture = Some(preuve.clone());
        Err(Refus::new(Code::AssemblageFerme, preuve, FERME))
    }

    /// Retire le worktree de la vague, son dossier temporaire et sa branche, que `ouvrir` a posés : rien n'en reste
    /// sans trace quand la vague ne s'ouvre pas. Rend ce que git a refusé.
    pub(crate) fn retirer(self) -> Result<(), String> {
        let mut enleve = geste(&self.depot, &["worktree", "remove", "--force"]);
        enleve.arg(&self.worktree);
        let echecs: Vec<String> =
            [faire(enleve).map(drop), effacer_le_temporaire(&self.worktree), self.effacer_branche().map(drop)]
                .into_iter()
                .filter_map(Result::err)
                .collect();
        if echecs.is_empty() { Ok(()) } else { Err(echecs.join("\n")) }
    }

    /// Efface la branche de la vague, si elle est encore à sa tête : Kraken ne retire que ce qu'il a posé.
    fn effacer_branche(&self) -> Result<String, String> {
        faire(geste(&self.depot, &["update-ref", "-d", &format!("refs/heads/{}", self.branche), &self.tete]))
    }
}

/// Ramène `worktree` au commit `tete`, par les deux gestes de [`Assemblage::revenir`] : `reset --hard`, puis `clean
/// -ffd`, qui retire aussi un dépôt git imbriqué (un dossier non suivi avec son `.git`) et laisse ce que git ignore.
/// Ce qu'une preuve y a changé sous une marque de l'index se montre d'abord : `reset --hard` le laisserait, la preuve
/// d'après le lirait, et la branche ne l'a pas. Rend ce que git a refusé.
fn remettre(worktree: &Path, tete: &str) -> Result<(), String> {
    tout_montrer(worktree)?;
    faire(geste(worktree, &["reset", "-q", "--hard", tete]))?;
    faire(geste(worktree, &["clean", "-q", "-ffd"])).map(drop)
}

/// Le gel d'un bac : tout son travail, hors de l'état de Claude Code, dans un commit à Kraken s'il y en a ; sans ces
/// exclusions, `add -A` figerait le worktree d'un sous-agent en dépôt imbriqué (mode 160000). Rend le `HEAD` du bac,
/// que la fusion prend. Les `proteges` et `depart` disent quelles butées du mur à un chemin protégé absent ne sont
/// pas à commiter ([`butees_du_bac`]).
fn geler(bac: &Path, depart: &str, proteges: &[String], titre: &str) -> Result<String, String> {
    let mut ajout = geste(bac, &["add", "-A", "--", "."]);
    ajout.args(exclusions_de_l_etat());
    // Les fichiers qui ont la forme d'une butée du mur : ils ne portent rien, et ne sont pas à commiter. Ceux que git
    // ignore, `add -A` ne les prend pas, et git refuse qu'une exclusion les nomme.
    for chemin in butees_du_bac(bac, depart, proteges) {
        if !ignoree(bac, &chemin)? {
            ajout.arg(format!(":(exclude,literal){chemin}"));
        }
    }
    faire(ajout)?;
    if !faire(geste(bac, &["diff", "--cached", "--name-only"]))?.trim().is_empty() {
        faire(geste(bac, &["commit", "-q", "-m", titre]))?;
    }
    Ok(faire(geste(bac, &["rev-parse", "HEAD"]))?.trim().to_string())
}

/// Vrai si git ignore `chemin` dans le bac (`git check-ignore -q`, sortie 0), faux s'il ne l'ignore pas (sortie 1).
/// Toute autre issue est une erreur, qui dit la commande et la sortie d'erreur de git, jamais sa sortie standard.
fn ignoree(bac: &Path, chemin: &str) -> Result<bool, String> {
    let mut geste = geste(bac, &["check-ignore", "-q", "--", chemin]);
    let sortie = geste.output().map_err(|e| format!("cannot start {}: {e}", decrire(&geste)))?;
    match sortie.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "{} failed ({}): {}",
            decrire(&geste),
            sortie.status,
            String::from_utf8_lossy(&sortie.stderr).trim()
        )),
    }
}

/// Les chemins sous un dossier `.claude` ([`CLAUDE`]) que le gel ferait entrer dans la branche de la vague : ce que
/// `sans_claude` a laissé passer, écrit ou commité dans le bac après lui. Deux gestes, comme `sans_claude` : le diff
/// des arbres entre `depart` et `gel`, qui voit un `.claude` encore là au gel, et le journal de `depart..gel`, qui voit
/// un `.claude` commité puis ôté, que l'arbre ne porte plus mais dont la fusion apporterait le commit. Un nom vu est le
/// refus 7006, qui les nomme, et la fusion n'a pas lieu ; un échec de git est le refus 7009, comme pour
/// [`chemins_geles`] : une liste vide ne vaut « rien sous `.claude` » que si git a réussi.
fn claude_gele(bac: &Path, depart: &str, id: &str, gel: &str) -> Result<(), Refus> {
    let vus = vus_au_gel(bac, depart, gel, &[], &CLAUDE)?;
    if vus.is_empty() {
        return Ok(());
    }
    Err(Refus::new(
        Code::ClaudeTouche,
        format!(
            "the freeze of task {id} would carry, under a .claude folder, paths that the merge would bring into the \
             wave branch: {}",
            citer(&vus)
        ),
        CLAUDE_GELE,
    ))
}

/// Les chemins que le gel ferait entrer dans la branche de la vague sous un nom de [`TOUJOURS_REFUSES`] (`.mcp.json`,
/// `.vscode`, `.idea`, les fichiers de shell et de git de la racine) : ce que l'éditeur, l'agent ou le shell exécute à
/// la prochaine ouverture de la branche. Le mur de la preuve ne ferme que ceux qui existent déjà : un fichier neuf,
/// que `add -A` commite, ne passerait que par ce jugement. Les noms valent à la racine du bac, et ceux de
/// [`DANS_TOUT_DOSSIER`] dans tout dossier, en toute casse, que la tâche ait des `fichiers` ou non et même s'ils les
/// couvrent ; comme [`claude_gele`], il voit l'arbre du gel et l'histoire de `depart..gel`. Un nom vu est le refus
/// 7021, qui les nomme, et la fusion n'a pas lieu ; un échec de git est le refus 7009.
fn ouverture_gelee(bac: &Path, depart: &str, id: &str, gel: &str) -> Result<(), Refus> {
    // Sous `glob`, un motif ne couvre pas ce qui est sous lui : deux par nom, comme pour `CLAUDE`.
    let partout = DANS_TOUT_DOSSIER.iter().flat_map(|nom| ["", "/**"].map(|fin| format!(":(icase,glob)**/{nom}{fin}")));
    let partout: Vec<String> = partout.collect();
    let racine: Vec<String> = TOUJOURS_REFUSES.iter().map(|nom| format!(":(icase,literal){nom}")).collect();
    let mut vus = vus_au_gel(bac, depart, gel, &[], &racine)?;
    // Sous un dossier, ôter ne compte pas : cela n'apporte rien à jouer, et un sous-projet part avec son `.vscode`.
    vus.extend(vus_au_gel(bac, depart, gel, &["--diff-filter=d"], &partout)?);
    vus.sort();
    vus.dedup();
    if vus.is_empty() {
        return Ok(());
    }
    Err(Refus::new(
        Code::OuvertureExecutable,
        format!(
            "the freeze of task {id} would carry a change to paths that run when the branch is next opened, and the \
             merge would bring it into the wave branch: {}",
            citer(&vus)
        ),
        OUVERTURE_GELEE,
    ))
}

/// Les chemins, sous `pathspecs`, que le gel apporte à la branche : le diff des arbres entre `depart` et `gel`, qui
/// voit ce qui est encore là au gel, et le journal de `depart..gel`, qui voit ce qui fut commité puis ôté, que l'arbre
/// ne porte plus mais dont la fusion apporterait le commit. `filtre` est une option des deux, `--diff-filter` ou rien.
/// Triés, chacun une fois ; un échec de git est le refus 7009 : une liste vide ne vaut « rien » que si git a réussi.
fn vus_au_gel(
    bac: &Path,
    depart: &str,
    gel: &str,
    filtre: &[&str],
    pathspecs: &[impl AsRef<str>],
) -> Result<Vec<String>, Refus> {
    let diff = geste(bac, &["diff", "--name-only", "-z", "--no-renames", depart, gel]);
    // `-m` : une fusion dit ses fichiers, que `--name-only` taît sans lui. `--full-history` : git n'élague aucun côté
    // d'une fusion. `--no-show-signature` : le `log.showSignature` du dépôt visé lancerait son `gpg.program` hors du
    // mur. `-z` : les chemins finissent par NUL, comme ceux du diff.
    let plage = format!("{depart}..{gel}");
    let journal =
        geste(bac, &["log", "--full-history", "-m", "-z", "--format=", "--name-only", "--no-show-signature", &plage]);
    let mut vus = Vec::new();
    for mut commande in [diff, journal] {
        commande.args(filtre).arg("--").args(pathspecs.iter().map(AsRef::as_ref));
        let sortie = faire(commande).map_err(|vu| Refus::new(Code::GitImpossible, vu, SANS_LISTE))?;
        vus.extend(sortie.split('\0').filter(|entree| !entree.is_empty()).map(String::from));
    }
    vus.sort();
    vus.dedup();
    Ok(vus)
}

/// Le refus 7009 d'un git qui ne dit pas ce que la main a changé.
fn git_muet(vu: String) -> Refus {
    Refus::new(Code::GitImpossible, vu, SANS_LISTE)
}

/// Rien, dans ce bac, n'est changé ou effacé sous une marque de l'index qui le cache à git ([`changes_caches`]) : sinon
/// le refus 7026, qui nomme ces fichiers, jamais ce qu'ils portent, avec la `correction` de l'endroit qui juge. Ni pris
/// en silence, car la branche n'aurait pas ce que la preuve a lu, ni figé d'office, car ce qu'on cache ainsi peut être
/// un mot de passe local. Un échec de git est le refus 7009.
pub(crate) fn rien_de_cache(bac: &Path, correction: &str) -> Result<(), Refus> {
    let caches = changes_caches(bac, &[]).map_err(git_muet)?;
    if caches.is_empty() {
        return Ok(());
    }
    let preuve = format!(
        "files that git tracks are changed or deleted in the sandbox, and hidden from git by the mark \
         `assume-unchanged` or `skip-worktree`: {}",
        citer(&caches)
    );
    Err(Refus::new(Code::ChangementCache, preuve, correction))
}

/// Les chemins que la main a changés dans son bac depuis `depart`, triés, chacun une fois : ce que le gel et la fusion
/// feraient entrer dans la branche de la vague. Deux gestes de git, tous deux sans détection des renommés, qui se
/// lisent alors comme un effacé et un ajouté : leurs deux noms comptent.
///
/// - `git status --porcelain=v1 -z --untracked-files=all` : le suivi modifié, ajouté ou effacé, dans l'index comme
///   dans l'arbre, et le non suivi que git n'ignore pas. Un fichier ignoré (`target/`) n'y est pas, car le gel ne le
///   prend pas non plus ;
/// - `git diff --name-only -z <depart> HEAD` : ce que les commits de la main ont changé, dont `status` ne dit rien.
///
/// Un changement qu'une marque de l'index leur cache est d'abord le refus 7026 ([`rien_de_cache`]) : ce qui se juge ici
/// est ce que la preuve a lu, et ce que `geler` commitera.
///
/// Rien sous un dossier `.claude` (voir [`SOUS_CLAUDE`]). Ni une butée du mur ([`butees_du_bac`], de `depart` et des
/// `proteges`) : celle à la racine, à un nom de `TOUJOURS_REFUSES`, ou à un chemin de `proteges`, absente de `depart`,
/// que le gel ne commite pas. Elle ne passe que non suivie : commitée ou ajoutée à l'index, elle compte, comme un
/// fichier non vide ou qu'on peut écrire, un lien, un dossier ou un nom hors de ces listes. Un échec de git, qu'il ne
/// parte pas ou qu'il refuse, est le refus 7009 : une liste vide ne vaut « rien changé » que si git a réussi.
pub(crate) fn chemins_changes(bac: &Path, depart: &str, proteges: &[String]) -> Result<Vec<String>, Refus> {
    rien_de_cache(bac, CACHE)?;
    chemins_vus(bac, depart, proteges)
}

/// Les chemins de [`chemins_changes`], et avec eux ceux qu'une marque de l'index cache à git ([`changes_caches`]), sans
/// refus : ce que la preuve lit de changé dans le bac.
pub(crate) fn chemins_lus(bac: &Path, depart: &str, proteges: &[String]) -> Result<Vec<String>, Refus> {
    let mut chemins = changes_caches(bac, &[]).map_err(git_muet)?;
    chemins.extend(chemins_vus(bac, depart, proteges)?);
    chemins.sort();
    chemins.dedup();
    Ok(chemins)
}

/// Les chemins de [`chemins_changes`], sans regarder ce qu'une marque de l'index cache à git.
fn chemins_vus(bac: &Path, depart: &str, proteges: &[String]) -> Result<Vec<String>, Refus> {
    let statut = geste(bac, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--no-renames", "--", "."]);
    let commites = geste(bac, &["diff", "--name-only", "-z", "--no-renames", depart, "HEAD", "--", "."]);
    let butees = butees_du_bac(bac, depart, proteges);
    let mut chemins = Vec::new();
    // Chaque entrée finit par NUL, sans guillemets ; celles de `status` commencent par deux lettres d'état et un blanc.
    for (mut commande, saut) in [(statut, 3), (commites, 0)] {
        commande.args(SOUS_CLAUDE);
        let sortie = faire(commande).map_err(|vu| Refus::new(Code::GitImpossible, vu, SANS_LISTE))?;
        let entrees = sortie.split('\0').filter(|entree| !entree.is_empty());
        // Le non suivi est `?? <chemin>` : seul lui laisse passer une butée.
        let butee =
            |entree: &&str| saut == 3 && entree.strip_prefix("?? ").is_some_and(|nom| butees.iter().any(|b| b == nom));
        chemins
            .extend(entrees.filter(|entree| !butee(entree)).filter_map(|entree| entree.get(saut..)).map(String::from));
    }
    chemins.sort();
    chemins.dedup();
    Ok(chemins)
}

/// Les chemins changés entre le départ du bac, `depart`, et son gel, `gel` : ce que la fusion ferait entrer dans la
/// branche de la vague. Un seul geste de git, sans détection des renommés, qui se lisent alors comme un effacé et un
/// ajouté : leurs deux noms comptent. Rien sous un dossier `.claude` (voir [`SOUS_CLAUDE`]). Un échec de git est le
/// refus 7009, comme pour [`chemins_changes`] : une liste vide ne vaut « rien changé » que si git a réussi.
fn chemins_geles(bac: &Path, depart: &str, gel: &str) -> Result<Vec<String>, Refus> {
    let mut diff = geste(bac, &["diff", "--name-only", "-z", "--no-renames", depart, gel, "--", "."]);
    diff.args(SOUS_CLAUDE);
    let sortie = faire(diff).map_err(|vu| Refus::new(Code::GitImpossible, vu, SANS_LISTE))?;
    let mut chemins: Vec<String> = sortie.split('\0').filter(|entree| !entree.is_empty()).map(String::from).collect();
    chemins.sort();
    chemins.dedup();
    Ok(chemins)
}

/// Le refus 7013 pour les chemins de `changes` que `fichiers` ne couvre pas ([`couvre`]), avec la `correction` de
/// l'endroit qui juge.
fn hors_des_fichiers(changes: Vec<String>, id: &str, fichiers: &[String], correction: &str) -> Result<(), Refus> {
    let hors: Vec<String> =
        changes.into_iter().filter(|chemin| !fichiers.iter().any(|entree| couvre(entree, chemin))).collect();
    if hors.is_empty() {
        return Ok(());
    }
    let preuve = format!("the hand of task {id} changed, outside its files ({}): {}", citer(fichiers), citer(&hors));
    Err(Refus::new(Code::HorsFichiers, preuve, correction))
}

/// Le refus 7018 pour les chemins de `changes` que `proteges` couvre ([`couvre`]), ou protégés d'office
/// ([`protege_d_office`]), avec la `correction` de l'endroit qui juge. Un dossier protégé (`entree/`)
/// couvre aussi son propre chemin sans la barre : un fichier écrit à la place du dossier, que `couvre` ne voit pas, est
/// un changement du chemin protégé, sauf la butée du mur qui n'est pas dans `changes` ([`chemins_changes`]).
fn protegees_changees(changes: &[String], id: &str, proteges: &[String], correction: &str) -> Result<(), Refus> {
    let couvert = |entree: &String, chemin: &String| {
        couvre(entree, chemin) || entree.strip_suffix('/').is_some_and(|dossier| dossier == chemin)
    };
    let protege = |chemin: &&String| protege_d_office(chemin) || proteges.iter().any(|entree| couvert(entree, chemin));
    let touches: Vec<String> = changes.iter().filter(protege).cloned().collect();
    if touches.is_empty() {
        return Ok(());
    }
    let preuve = format!("the hand of task {id} changed protected paths: {}", citer(&touches));
    Err(Refus::new(Code::CheminProtege, preuve, correction))
}

/// La main de la tâche `id` n'a changé aucun chemin que `proteges` couvre ([`couvre`]), ni aucun chemin protégé
/// d'office, vu à la fin d'une tentative, qu'elle ait des `fichiers` ou non, et avant le jugement des `fichiers`. Un
/// chemin protégé changé est le refus 7018 ; git qui ne dit pas ce que la main a changé, le refus 7009.
pub(crate) fn proteges_tenus(bac: &Path, depart: &str, id: &str, proteges: &[String]) -> Result<(), Refus> {
    protegees_changees(&chemins_changes(bac, depart, proteges)?, id, proteges, PROTEGE)
}

/// La main de la tâche `id` n'a changé que des chemins que `fichiers` couvre ([`couvre`]). La comparaison est exacte,
/// octet à octet, comme git rend les chemins : la casse compte sous Windows comme ailleurs, et un écart de casse n'est
/// jamais couvert. Un chemin de trop est le refus 7013, qui cite ces chemins et ceux de `fichiers` ; git qui ne dit pas
/// ce que la main a changé, le refus 7009. Les `proteges` du profil ne servent qu'à ne pas compter la butée du mur à un
/// chemin protégé absent ([`chemins_changes`]).
// raccourci : un descendant détaché de la main peut encore écrire après le gel, dans le bac, sans effet sur la branche
// qui ne reçoit que le gel, ou hors du bac, ce que seul le mur tient ; monter quand le nœud prouvera la mort de l'arbre
// d'une main
pub(crate) fn fichiers_tenus(
    bac: &Path,
    depart: &str,
    id: &str,
    fichiers: &[String],
    proteges: &[String],
) -> Result<(), Refus> {
    hors_des_fichiers(chemins_changes(bac, depart, proteges)?, id, fichiers, HORS_FICHIERS)
}

/// Un fichier que le plan épingle par son SHA-256 : la tâche qui l'épingle, le fichier, et l'empreinte attendue, celle
/// des octets que git garde (`git::empreinte_gardee`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Epingle<'a> {
    pub(crate) tache: &'a str,
    pub(crate) fichier: &'a str,
    pub(crate) empreinte: &'a str,
}

/// Les épingles de tout le plan, dans l'ordre des tâches puis des lignes `sha256`.
pub(crate) fn epingles_du_plan(plan: &Plan) -> Vec<Epingle<'_>> {
    let mut epingles = Vec::new();
    for tache in &plan.taches {
        let (id, pins) = (tache.id.as_str(), &tache.empreintes);
        epingles.extend(pins.iter().map(|(fichier, empreinte)| Epingle { tache: id, fichier, empreinte }));
    }
    epingles
}

/// Ce que git garde de l'épingle dans `arbre`, dit pour une erreur : `None` si c'est l'empreinte attendue, `Some(ce que
/// git garde)` sinon ; un git qui échoue est l'erreur. L'empreinte vue n'est jamais celle d'un fichier du bac.
fn ecart_d_epingle(bac: &Path, arbre: Arbre<'_>, epingle: &Epingle<'_>) -> Result<Option<String>, String> {
    Ok(match empreinte_gardee(bac, arbre, epingle.fichier, BORNE_EMPREINTE)? {
        Gardee::Empreinte(vue) if vue == epingle.empreinte => None,
        Gardee::Empreinte(vue) => Some(format!("git stores the SHA-256 {vue}")),
        Gardee::Absent => Some("git stores no such file".to_string()),
        Gardee::PasOrdinaire(mode) => Some(format!("git stores it as mode {mode}, which is not an ordinary file")),
        Gardee::TropLourd => Some(format!("git stores a file of more than {BORNE_EMPREINTE} bytes")),
    })
}

/// Les épingles que le contrôle d'un bac juge : celles de la tâche `id`, puis celles d'une autre tâche du plan dont le
/// fichier est dans `changes`, sans le fichier d'une épingle de `id` déjà prise. L'appelant n'a `changes` que s'il y a
/// une épingle d'une autre tâche.
fn epingles_a_juger<'a>(epingles: &[Epingle<'a>], id: &str, changes: &[String]) -> Vec<Epingle<'a>> {
    let mut jugees: Vec<Epingle<'a>> = epingles.iter().filter(|e| e.tache == id).copied().collect();
    for autre in epingles.iter().filter(|e| e.tache != id && changes.iter().any(|chemin| chemin == e.fichier)) {
        if !jugees.iter().any(|vue| vue.fichier == autre.fichier) {
            jugees.push(*autre);
        }
    }
    jugees
}

/// Ajoute le `fichier` du bac à son index, comme le gel le ferait : `git add` du chemin à la lettre. Un fichier que
/// l'index a déjà (`entree_de_l_index`) s'ajoute avec `--force` : git met bien à l'index un fichier suivi d'un dossier
/// ignoré, mais sort alors en échec. Un fichier ignoré que git ne suit pas reste une erreur.
/// Un fichier que `skip-worktree` marque encore ne s'ajoute pas : ses appelants
/// ont lu les changements du bac d'abord ([`chemins_changes`]), l'index a donc déjà ce qu'il porte, et `git add`
/// sortirait en échec. Seule fonction qui ajoute un fichier d'épingle ou d'essai à l'index, que `epingles_tenues`,
/// `textes_exacts` et `constater_le_rouge` appellent.
///
/// Elle n'a pas les exclusions de l'état ([`exclusions_de_l_etat`]) que le gel porte : avant sa version 2.56, git saute
/// dans chaque exclusion autant de signes qu'en compte le dossier du fichier (`dir.c`, `match_pathspec_with_flags`, lu
/// de la 2.13 à la 2.55). La plus courte, `**/.claude/mailbox`, en a 18 : pour un dossier de 18 signes ou plus, barre
/// finale comprise, il n'en reste rien ou git lit après la fin du motif, et `git add` oublie le fichier en rendant 0.
/// Deux gardes tiennent lieu d'exclusions : `hors_forme` écarte déjà tout chemin sous un `.claude/`, pour les trois
/// appelants, et `sans_claude` refuse en 7006 celui que l'index porterait. Le gel et `seul_change` gardent les leurs :
/// elles y suivent `.`, que ce défaut ne touche pas.
// raccourci : pas de repli par `git add -u` : il sort en 0 sans rien ajouter d'un fichier `skip-worktree`, et le
// fichier serait pris pour ajouté ; monter si un fichier suivi échappe à `--force`
pub(crate) fn ajouter_a_l_index(bac: &Path, fichier: &str) -> Result<(), String> {
    let suivi = entree_de_l_index(bac, fichier)?.is_some();
    let pose = format!(":(literal){fichier}");
    if faire(geste(bac, &["ls-files", "-v", "--", &pose]))?.starts_with(['S', 's']) {
        return Ok(());
    }
    let ajout = if suivi { geste(bac, &["add", "--force", "--", &pose]) } else { geste(bac, &["add", "--", &pose]) };
    faire(ajout).map(|_| ())
}

/// À la fin d'une tentative de la tâche `id`, les épingles `sha256` du plan tiennent dans l'index du bac : chaque
/// épingle de la tâche, puis chaque épingle d'une autre tâche dont la main a changé le fichier ([`chemins_changes`]).
/// Le fichier s'ajoute d'abord à l'index (`git add`, comme le gel le ferait), puis git dit ce qu'il en garde
/// (`git::empreinte_gardee`). Un fichier que git n'ajoute pas (absent, ignoré, derrière un lien symbolique), qui
/// n'est pas ordinaire, trop lourd ou d'une autre empreinte est une erreur qui nomme le fichier, l'empreinte attendue
/// et ce que git garde, que la relance reçoit ; un git qui échoue est une erreur de même.
pub(crate) fn epingles_tenues(
    bac: &Path,
    depart: &str,
    id: &str,
    epingles: &[Epingle<'_>],
    proteges: &[String],
) -> Result<(), String> {
    let changes = if epingles.iter().any(|e| e.tache != id) {
        chemins_changes(bac, depart, proteges)
            .map_err(|refus| format!("git does not say what the hand changed, to check the pins: {}", refus.preuve))?
    } else {
        Vec::new()
    };
    for epingle in epingles_a_juger(epingles, id, &changes) {
        let fichier = en_ligne(epingle.fichier);
        let qui = if epingle.tache == id { String::new() } else { format!(" (task {})", epingle.tache) };
        ajouter_a_l_index(bac, epingle.fichier).map_err(|vu| {
            format!("the file {fichier} that the plan pins by sha256{qui} is not added by git: {}", en_ligne(&vu))
        })?;
        let ecart = ecart_d_epingle(bac, Arbre::Index, &epingle)
            .map_err(|vu| format!("git does not say what it stores of {fichier}, pinned by sha256{qui}: {vu}"))?;
        if let Some(vu) = ecart {
            return Err(format!(
                "the file {fichier}, that the plan pins by sha256{qui} {}, is not as pinned: {vu}",
                epingle.empreinte
            ));
        }
    }
    Ok(())
}

/// Au gel de la tâche `id`, les épingles `sha256` du plan tiennent dans le commit gelé `gel` : chaque épingle de la
/// tâche, puis chaque épingle d'une autre tâche dont le gel a changé le fichier ([`chemins_geles`]). Rend les épingles
/// de la tâche lues, un `<fichier> <empreinte>` chacune, que le fil note. Un fichier absent du commit, qui n'est pas
/// ordinaire, trop lourd ou d'une autre empreinte est le refus 7022, qui nomme la tâche, le fichier et les deux
/// empreintes (ou ce qui manque), et la fusion n'a pas lieu ; un git qui échoue est le refus 7009.
fn epingles_gelees(
    bac: &Path,
    depart: &str,
    id: &str,
    gel: &str,
    epingles: &[Epingle<'_>],
) -> Result<Vec<String>, Refus> {
    let changes = if epingles.iter().any(|e| e.tache != id) { chemins_geles(bac, depart, gel)? } else { Vec::new() };
    let mut lues = Vec::new();
    for epingle in epingles_a_juger(epingles, id, &changes) {
        let fichier = en_ligne(epingle.fichier);
        let ecart = ecart_d_epingle(bac, Arbre::Commit(gel), &epingle).map_err(|vu| {
            let preuve = format!("{vu}\nthe file {fichier} is pinned by sha256, task {id}");
            Refus::new(Code::GitImpossible, preuve, SANS_LISTE)
        })?;
        if let Some(vu) = ecart {
            let qui = if epingle.tache == id { String::new() } else { format!(" of task {}", epingle.tache) };
            let preuve = format!(
                "the freeze of task {id} ({gel}) carries the file {fichier}, pinned by the plan{qui} under the \
                 SHA-256 {}, but {vu}",
                epingle.empreinte
            );
            return Err(Refus::new(Code::EmpreinteDifferente, preuve, EMPREINTE_GELEE));
        }
        if epingle.tache == id {
            lues.push(format!("{} {}", epingle.fichier, epingle.empreinte));
        }
    }
    Ok(lues)
}

/// Le bac d'une main qui n'écrit que son fichier, le découpeur ou le relecteur, parti de `depart` : `fichier` y est,
/// à sa racine, en fichier ordinaire (ni lien symbolique ni dossier), que le dépôt visé n'ignore pas
/// (`git check-ignore`) ; la main n'a rien commité ; et rien d'autre n'y a changé que lui et les chemins d'`aussi`,
/// suivi (`git diff HEAD`) comme non suivi et non ignoré (`git ls-files --others --exclude-standard`), hors de l'état
/// que Claude Code tient lui-même sous `.claude/` hors de git. Kraken regarde le fichier lui-même, car git ne dit rien
/// d'un fichier ignoré. Les chemins se comparent exactement, comme git les rend. Un écart est le refus 7014, qui cite
/// les chemins en trop, ou 7026 si une marque de l'index le cache à git ([`rien_de_cache`]) ; un git qui ne répond pas,
/// le refus 7009 : rien ne prouve alors que le bac est resté propre.
///
/// Un fichier qui a la forme d'une butée du mur ([`butees_du_bac`], du départ du bac, des `proteges` du profil sous
/// lequel tourne la main) ne compte pas parmi les non-suivis : ordinaire, vide, sans droit d'écriture, absent du
/// départ, à une entrée directe de `.claude/` (n'importe laquelle), à un nom de la racine que le mur interdit toujours
/// d'écrire, ou à un chemin protégé. Kraken ne teste pas d'où il vient ; d'ordinaire, le bac à sable de
/// Claude Code l'a posé et sa session morte ne l'a pas retiré. Les `proteges` sont ceux que la main reçoit : le bac à
/// sable pose aussi une butée à un chemin protégé absent du départ. Tout le reste compte : un fichier non vide ou
/// qu'on peut écrire, un lien, un dossier, un nom hors de ces listes, un chemin suivi ou présent au départ.
pub(crate) fn seul_change(
    bac: &Path,
    depart: &str,
    fichier: &str,
    aussi: &[&str],
    proteges: &[String],
) -> Result<(), Refus> {
    let touche = |preuve: String| Refus::new(Code::BacTouche, preuve, SEUL);
    let rate = |vu: String| Refus::new(Code::GitImpossible, vu, SANS_LISTE);
    match fs::symlink_metadata(bac.join(fichier)) {
        Ok(lu) if lu.is_file() => {}
        Ok(lu) => {
            let quoi = if lu.file_type().is_symlink() { "a symbolic link" } else { "a folder" };
            return Err(touche(format!("{fichier}, at the root of the sandbox, is {quoi}, and not an ordinary file")));
        }
        Err(e) => return Err(touche(format!("{fichier} is not at the root of the sandbox: {e}"))),
    }
    let ignore = geste(bac, &["check-ignore", "-q", "--", fichier])
        .output()
        .map_err(|e| rate(format!("cannot launch git check-ignore -q -- {fichier} in {}: {e}", bac.display())))?;
    match ignore.status.code() {
        Some(1) => {}
        Some(0) => {
            let preuve = format!(
                "the target repository ignores {fichier} (git check-ignore), which is therefore not the sandbox's work"
            );
            return Err(touche(preuve));
        }
        _ => {
            let dit = String::from_utf8_lossy(&ignore.stderr);
            let vu = format!(
                "git check-ignore -q -- {fichier} in {} failed ({}): {}",
                bac.display(),
                ignore.status,
                dit.trim()
            );
            return Err(rate(vu));
        }
    }
    let tete = faire(geste(bac, &["rev-parse", "HEAD"])).map_err(rate)?;
    if tete.trim() != depart {
        return Err(touche(format!(
            "the hand committed in its sandbox: its head is {}, and its start {depart}",
            tete.trim()
        )));
    }
    rien_de_cache(bac, CACHE_JUGE)?;
    let suivi = geste(bac, &["diff", "--name-only", "-z", "--no-renames", "HEAD", "--", "."]);
    let mut non_suivi = geste(bac, &["ls-files", "--others", "--exclude-standard", "-z", "--", "."]);
    non_suivi.args(exclusions_de_l_etat());
    // Les fichiers qui ont la forme d'une butée du mur : seul le non suivi les laisse passer, une butée suivie ou
    // ajoutée à l'index est dans `git diff HEAD` et compte.
    let butees = butees_du_bac(bac, depart, proteges);
    let mut hors = Vec::new();
    for (rang, commande) in [suivi, non_suivi].into_iter().enumerate() {
        let sortie = faire(commande).map_err(rate)?;
        let autres = sortie.split('\0').filter(|chemin| {
            !chemin.is_empty()
                && *chemin != fichier
                && !aussi.contains(chemin)
                && !(rang == 1 && butees.iter().any(|butee| butee == chemin))
        });
        hors.extend(autres.map(String::from));
    }
    if hors.is_empty() {
        return Ok(());
    }
    hors.sort();
    hors.dedup();
    Err(touche(format!("the hand changed in its sandbox, besides {fichier}: {}", citer(&hors))))
}

/// Ces chemins entre guillemets, `CITES_MAX` au plus, puis le nombre des autres. Chacun s'écrit comme un texte de Rust,
/// ses caractères de contrôle échappés : il vient d'une main ou d'un plan, et peut piéger un terminal.
fn citer(chemins: &[String]) -> String {
    let cites = chemins.iter().take(CITES_MAX).map(|chemin| format!("{chemin:?}")).collect::<Vec<_>>().join(", ");
    match chemins.len().checked_sub(CITES_MAX) {
        Some(reste) if reste > 0 => format!("{cites}, and {reste} more"),
        _ => cites,
    }
}

#[cfg(test)]
mod tests;
