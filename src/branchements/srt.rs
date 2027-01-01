//! Le rejeu de la preuve d'une main, par la coquille, sous srt ou sous le mur natif, et l'épreuve du mur.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io;
use std::path::{self, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use crate::branchements::bac::temporaire_de;
use crate::branchements::claude::temporaire;
use crate::branchements::dossier::effacer_la_sortie;
use crate::branchements::natif::{self, Manque};
use crate::branchements::processus::{
    attendre, coquille, echeance, lancer, retire_de_la_preuve, sans_session, tuer_et_attendre, tuer_les_restes,
};
use crate::coeur::cles::CleVue;
use crate::coeur::erreur::{Code, Refus, entete_et_queue, nommee, queue};
use crate::coeur::fil::lot;
use crate::coeur::profil::{MurDuRejeu, Profil, Srt};

/// Le mur natif tel que l'environnement le donne : le `bwrap` (`LYDITE_BWRAP`) et le dossier personnel (`HOME`) que
/// [`natif::rejouer`] prend. Lu une fois par [`rejouer`] et [`eprouver_le_mur`] ; un test le donne.
struct MurNatif {
    programme: OsString,
    maison: Result<PathBuf, String>,
}

impl MurNatif {
    fn de_l_environnement() -> MurNatif {
        MurNatif { programme: natif::programme(), maison: natif::maison() }
    }
}

/// Rejoue la commande de vérification dans le bac. Rend son `verif` : `None` si elle n'a pas pu partir, sinon la fin de
/// sa sortie, « journal illisible : … » si son journal ne se lit pas ; et Ok si elle réussit avant le délai, sinon
/// Err(erreur). Sa sortie passe par `journal`, un fichier temporaire effacé dans tous les cas. Une commande blanche ne
/// part pas : elle ferait prendre toute main pour prouvée. Le profil choisit le mur : sous `mur = exige`, elle se
/// rejoue par srt ([`sous_le_mur`]) ; sous `mur = natif`, par le mur natif ([`natif::rejouer`]), sans chercher ni
/// lancer srt, et une preuve qui ne s'y rejoue pas est une erreur, jamais une coquille nue. Une preuve qui finit tuée
/// du dehors ([`est_tuee`]) se rejoue une fois ([`rejouer_si_tuee`]), dans les deux murs.
// raccourci : sous un mur demandé, la preuve se rejoue hors du mur, avec les droits de l'humain ; le code que la main
// laisse peut y écrire le fil ou une empreinte ; monter avec le compte séparé du nœud
pub(crate) fn rejouer(
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
) -> (Option<String>, Result<(), String>) {
    rejouer_et_finir(profil, commande, bac, journal).0
}

/// [`rejouer`], avec le mur natif donné.
fn rejouer_avec(
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
    natif: &MurNatif,
) -> (Option<String>, Result<(), String>) {
    rejouer_et_finir_avec(profil, commande, bac, journal, natif).0
}

/// [`rejouer`], avec la fin du rejeu ([`FinDuRejeu`]) et la clé vue ([`Jeu`]) : la même preuve, jouée de la même façon.
pub(crate) fn rejouer_et_finir(profil: &Profil, commande: &str, bac: &Path, journal: &Path) -> Jeu {
    rejouer_et_finir_avec(profil, commande, bac, journal, &MurNatif::de_l_environnement())
}

/// [`rejouer_et_finir`], avec le mur natif donné.
fn rejouer_et_finir_avec(profil: &Profil, commande: &str, bac: &Path, journal: &Path, natif: &MurNatif) -> Jeu {
    if commande.trim().is_empty() {
        let erreur = format!("vérification « {commande} » blanche : rien ne se rejoue, rien n'est prouvé");
        return ((None, Err(erreur)), FinDuRejeu::Autre, CleVue::default());
    }
    if profil.mur_du_rejeu() == MurDuRejeu::Natif {
        return match &natif.maison {
            Ok(maison) => natif::rejouer_et_finir(&natif.programme, maison, profil, commande, bac, journal),
            Err(erreur) => (
                (None, Err(format!("vérification « {commande} » impossible : {erreur}"))),
                FinDuRejeu::Autre,
                CleVue::default(),
            ),
        };
    }
    rejouer_si_tuee(|| jouer_sous_srt(profil, commande, bac, journal))
}

/// Ce que rend un rejeu : son `verif` et son issue.
pub(crate) type Rejeu = (Option<String>, Result<(), String>);

/// Comment un rejeu a fini, décidé sur le statut de la commande lui-même, avant tout texte et toute coupe ([`queue`]) :
/// le texte de l'issue ne se relit jamais pour le savoir.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FinDuRejeu {
    /// La commande a réussi, sous un mur sans défaut.
    Verte,
    /// La commande a fini d'elle-même, d'un statut non nul qui n'est pas une mise à mort ([`est_tuee`]), et, sous le
    /// mur natif, son filtre réseau s'est arrêté sans erreur.
    Rouge,
    /// La commande a fini d'elle-même par le code 126 ou 127 (son code), que rend une coquille quand elle ne peut pas
    /// lancer un programme : il manque, ou il n'est pas exécutable. Un rouge ordinaire, sauf pour le rouge d'abord,
    /// où ce n'est pas le rouge d'un test. Mêmes conditions que `Rouge`.
    // raccourci : sous Windows, `cmd /C` rend 1 pour un programme absent : il y reste un rouge ordinaire ; monter vers
    // le texte « n'est pas reconnu » de cmd si un vert faux s'en montre
    Introuvable(i32),
    /// La commande a fini tuée ([`est_tuee`]) : son statut. Prime sur un filtre réseau qui ne s'arrête pas.
    Tuee(ExitStatus),
    /// Le délai est passé. Prime sur un filtre réseau qui ne s'arrête pas.
    Delai,
    /// Tout ce qui n'est pas une fin de la commande : elle n'a pas pu partir, une commande blanche, l'attente ou la
    /// mise à mort impossibles, un mur qui ne se prépare pas ; et, pour une commande qui a fini d'elle-même (rouge ou
    /// verte), un filtre réseau qui ne s'arrête pas.
    Autre,
}

impl FinDuRejeu {
    /// La fin d'une commande partie, d'après son issue : son statut, `None` au délai. Le défaut du mur, s'il y en a un
    /// (`mur_sans_defaut` faux), ne change que la fin d'une commande qui a fini d'elle-même.
    pub(crate) fn de_l_issue(statut: Option<ExitStatus>, mur_sans_defaut: bool) -> FinDuRejeu {
        match statut {
            None => FinDuRejeu::Delai,
            Some(statut) if est_tuee(&statut) => FinDuRejeu::Tuee(statut),
            Some(_) if !mur_sans_defaut => FinDuRejeu::Autre,
            Some(statut) if statut.success() => FinDuRejeu::Verte,
            Some(statut) => match statut.code() {
                Some(code @ (126 | 127)) => FinDuRejeu::Introuvable(code),
                _ => FinDuRejeu::Rouge,
            },
        }
    }
}

/// Un jeu de la preuve : son rejeu, sa fin, et où la clé du fournisseur s'y est montrée, que son texte se garde ou non.
pub(crate) type Jeu = (Rejeu, FinDuRejeu, CleVue);

/// Vrai si la commande lancée a fini tuée du dehors : du signal 9 (SIGKILL) ou 15 (SIGTERM), ou par le code 137 ou 143,
/// que rend une coquille dont la commande est morte d'un de ces deux signaux. Un autre signal est un plantage, rouge.
/// Sous Windows, aucune fin n'est dite tuée.
pub(crate) fn est_tuee(statut: &ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        matches!(statut.signal(), Some(9 | 15)) || matches!(statut.code(), Some(137 | 143))
    }
    #[cfg(not(unix))]
    {
        let _ = statut;
        false
    }
}

/// Joue la preuve avec `jouer` ; si elle a fini tuée ([`FinDuRejeu::Tuee`]), la joue une seule fois de plus, et l'issue
/// de ce second jeu est celle du rejeu, sa fin aussi (une preuve tuée deux fois finit `Tuee`) : sa première ligne de
/// `verif`, écrite par Lydite, dit `proof killed (<statut du premier jeu>), replayed once`, puis vient la fin de la
/// sortie du second jeu. La ligne s'ajoute après la coupe aux derniers caractères. Si le second jeu ne peut pas partir,
/// `verif` reste absent, et la ligne avec lui. La clé vue l'est par l'un ou l'autre : la sortie du premier se jette.
pub(crate) fn rejouer_si_tuee(mut jouer: impl FnMut() -> Jeu) -> Jeu {
    let (premier, fin, vue) = jouer();
    let FinDuRejeu::Tuee(statut) = fin else {
        return (premier, fin, vue);
    };
    let ((verif, rejeu), fin, seconde) = jouer();
    ((verif.map(|sortie| format!("proof killed ({statut}), replayed once\n{sortie}")), rejeu), fin, vue.ou(seconde))
}

/// Un jeu de la preuve par la coquille, sous srt si le profil exige le mur : le mur préparé de nouveau, son dossier
/// temporaire recréé vide, et le journal repris à neuf.
fn jouer_sous_srt(profil: &Profil, commande: &str, bac: &Path, journal: &Path) -> Jeu {
    let delai = profil.delai_preuve();
    let srt = match sous_le_mur(profil, bac) {
        Ok(srt) => srt,
        Err(erreur) => {
            let erreur = format!("vérification « {commande} » impossible : {erreur}");
            return ((None, Err(erreur)), FinDuRejeu::Autre, CleVue::default());
        }
    };
    let issue = executer(commande, bac, delai, journal, profil.variable_de_la_cle(), srt.as_ref());
    if let Some(srt) = &srt {
        let _ = fs::remove_file(&srt.fichier);
    }
    // Même quand la vérification n'a pas pu partir : la coquille qui ne part pas laisse un journal vide.
    let sortie = lire_journal(journal);
    let issue = match issue {
        Ok(issue) => issue,
        Err(erreur) => return ((None, Err(erreur)), FinDuRejeu::Autre, CleVue::default()),
    };
    // La fin se décide sur le statut, avant tout texte : l'attente ou la mise à mort impossibles ne sont pas une fin.
    let fin = match &issue {
        Ok(statut) => FinDuRejeu::de_l_issue(*statut, true),
        Err(_) => FinDuRejeu::Autre,
    };
    let rejeu = match issue {
        Err(erreur) => Err(erreur),
        Ok(Some(statut)) if statut.success() => Ok(()),
        Ok(Some(statut)) => Err(entete_et_queue(&format!("vérification « {commande} » rouge ({statut}) :"), &sortie)),
        Ok(None) => {
            let entete = format!("vérification « {commande} » : temps dépassé ({} s) :", delai.as_secs_f32());
            Err(entete_et_queue(&entete, &sortie))
        }
    };
    // Aucune clé ne se cherche ici : la sorte `commande`, la seule qui en a une à chercher, exige le mur natif.
    ((Some(queue(&sortie)), rejeu), fin, CleVue::default())
}

/// La correction d'un mur exigé que srt ne tient pas (6028).
const MUR_REFUSE: &str = if cfg!(windows) {
    "Sous Windows, le bac à sable de Claude Code et srt ne tiennent pas, donc un mur exigé n'y tient pas. Pour lancer \
     quand même, en connaissance de cause : écris `mur = demande` dans le profil (pour le profil intégré, un fichier \
     `profils/claude.profil` qui reprend son texte avec `mur = demande`), puis lydite accepter <profil>. Sous un mur \
     demandé, les commandes de la main tournent hors du bac à sable et y voient la clé du fournisseur s'il y en a un, \
     et la preuve se rejoue hors du mur. Puis relance."
} else {
    "La cause la plus probable : srt, ou le programme d'isolation qu'il lance, est installé sous un dossier que le mur \
     ferme (le dossier personnel), et rend 127 ; installe-le hors de ce dossier, ou pose LYDITE_SRT au chemin d'un srt \
     qui y joue `srt --settings <fichier> sh -c true`. Puis relance."
};

/// La correction d'un mur exigé sous WSL (6028) : le mur n'y tient pas encore.
const WSL_REFUSE: &str =
    "Run Lydite on a Linux that is not WSL: another machine, a server or an ordinary virtual machine.";

/// La suite de [`WSL_REFUSE`] ; [`SANS_MAIN`] la remplace pour un profil de la sorte `commande`, qui refuse
/// `mur = demande`.
const REPLI_DEMANDE: &str = "To run here anyway, knowingly, with no wall that holds: write `mur = demande` in the \
     profile (for the built-in profile, a file `profils/claude.profil` that takes its text with `mur = demande`), \
     accept it again with `lydite accept <profile>`, then run again. Under a requested wall, the commands of the hands \
     may run outside the sandbox and see the provider's key if there is one, and the proof is replayed outside the \
     wall.";

/// La suite de toute correction 6028 d'un profil de la sorte `commande` : aucun autre mur ne lui est permis, et un mur
/// qui tient ne ferait pas partir sa main.
const SANS_MAIN: &str = "This version starts no hand of the kind `commande` (6042): with this profile, the wall serves \
                         only `lydite rehearse` and `lydite doctor`.";

/// Ce qui montre que Lydite tourne sous WSL, vu depuis `proc` (`/proc`), `None` ailleurs. Le nom du noyau, dans
/// `sys/kernel/osrelease`, qui contient `microsoft` sans égard à la casse, passe d'abord : `its kernel is <nom>`. Un
/// noyau fait maison ne porte pas ce nom : `self/mountinfo` dit alors ce que WSL2 pose dans toute distribution, une
/// ligne de type `tmpfs` dont le point de montage (le cinquième champ) finit par `/wsl` : `its mount table shows
/// <point>`. Un fichier qui ne se lit pas ne montre rien.
fn sous_wsl(proc: &Path) -> Option<String> {
    // raccourci : tout WSL est refusé, même réglé pour ne plus montrer ces chemins ; on montera quand un vrai essai
    // sous WSL2 aura montré que le mur y tient.
    if let Ok(noyau) = fs::read_to_string(proc.join("sys/kernel/osrelease")) {
        let noyau = noyau.trim();
        if noyau.to_lowercase().contains("microsoft") {
            return Some(format!("its kernel is {noyau}"));
        }
    }
    let montages = fs::read_to_string(proc.join("self/mountinfo")).ok()?;
    montages
        .lines()
        .filter(|ligne| ligne.contains(" - tmpfs "))
        .filter_map(|ligne| ligne.split(' ').nth(4))
        .find(|point| point.ends_with("/wsl"))
        .map(|point| format!("its mount table shows {point}"))
}

/// L'épreuve du mur : sous un mur exigé, avant toute main et avant l'épreuve de la base, `true` se rejoue par srt
/// comme une preuve ([`rejouer`]), dans un dossier neuf du dossier de Kraken, `bacs/mur-<lot>`, retiré ensuite avec son
/// dossier temporaire (journal `verif-<lot>-mur.tmp`, effacé). Si srt ne rend pas 0, ou ne se lance pas, c'est le refus
/// 6028, et rien n'est lancé. Sous un mur demandé, rien ne se joue ni ne se crée. Un dossier qui ne se crée pas est le
/// refus 6006.
///
/// Sous `mur = natif`, `true` se joue dans le mur natif ([`rejouer`]), avec le filtre du réseau si le profil demande
/// des domaines, et srt n'est ni cherché ni lancé. Le refus 6028 nomme ce qui manque ([`refus_natif_suivi`]) : un
/// `bwrap` qui ne part pas est refusé avant que rien soit créé.
///
/// Sous WSL ([`sous_wsl`]), un mur exigé est refusé en 6028 avant tout le reste, srt comme mur natif : rien n'est
/// joué ni créé.
pub(crate) fn eprouver_le_mur(profil: &Profil, dossier: &Path) -> Result<(), Refus> {
    eprouver_le_mur_avec(profil, dossier, &MurNatif::de_l_environnement(), Path::new("/proc"))
}

/// [`eprouver_le_mur`], avec le mur natif et le `/proc` donnés. Juste après la sortie d'un profil qui n'exige pas le
/// mur, et avant tout le reste, un `/proc` qui montre WSL est le refus 6028 : rien n'est joué ni créé.
fn eprouver_le_mur_avec(profil: &Profil, dossier: &Path, natif: &MurNatif, proc: &Path) -> Result<(), Refus> {
    if !profil.exige() {
        return Ok(());
    }
    // La sorte `commande` n'a que `mur = natif` : aucune correction ne lui conseille un autre mur.
    let commande = profil.commande().is_some();
    if let Some(vu) = sous_wsl(proc) {
        let preuve = format!("the wall is required, and it does not hold under WSL yet: {vu}");
        let correction = format!("{WSL_REFUSE} {}", if commande { SANS_MAIN } else { REPLI_DEMANDE });
        return Err(Refus::new(Code::MurRefuse, preuve, correction));
    }
    let refus_natif = if commande { refus_sous_commande } else { refus_du_mur_natif };
    let sous_natif = profil.mur_du_rejeu() == MurDuRejeu::Natif;
    if sous_natif && let Err(e) = natif::bwrap_du_profil_part(profil, &natif.programme) {
        return Err(refus_natif(&natif.programme, &Cause::Bwrap(e)));
    }
    let lot = lot();
    let worktree = dossier.join("bacs").join(format!("mur-{lot}"));
    fs::create_dir_all(&worktree).map_err(|e| nommee(e, format!("création du dossier {}", worktree.display())))?;
    let journal = dossier.join(format!("verif-{lot}-mur.tmp"));
    let (_, rejeu) = rejouer_avec(profil, "true", &worktree, &journal, natif);
    let _ = fs::remove_dir_all(&worktree);
    if let Some(temporaire) = temporaire_de(&worktree) {
        let _ = fs::remove_dir_all(temporaire);
    }
    rejeu.map_err(|erreur| {
        if sous_natif {
            refus_natif(&natif.programme, &Cause::Rejeu(natif::manque(&erreur), erreur))
        } else {
            let preuve = format!("the wall is required, and srt does not play `true`: {erreur}");
            Refus::new(Code::MurRefuse, preuve, MUR_REFUSE)
        }
    })
}

/// Le début de la preuve de tout refus 6028 du mur natif ([`refus_natif_suivi`]).
const PREUVE_DU_MUR_NATIF: &str = "the native wall (`mur = natif`)";

/// Le repli que la correction d'un refus du mur natif propose : srt rejoue l'épreuve et la preuve. [`SANS_MAIN`] le
/// remplace pour un profil de la sorte `commande`, qui refuse `mur = exige`.
const REPLI_SRT: &str = "To use srt instead, write `mur = exige` in the profile, accept it again with `lydite \
                         accept <profile>`, and launch again: the wall check and the replay of your proof then go \
                         through srt.";

/// Pourquoi le mur natif est refusé.
enum Cause {
    /// `bwrap` ne part pas : le texte de l'erreur.
    Bwrap(String),
    /// `true` ne s'est pas joué : ce qui manque d'après son erreur, et l'erreur.
    Rejeu(Manque, String),
}

/// [`refus_natif_suivi`] d'un profil Claude Code, que `mur = exige` rejouerait par srt.
fn refus_du_mur_natif(programme: &OsStr, cause: &Cause) -> Refus {
    refus_natif_suivi(programme, cause, "`true`", REPLI_SRT)
}

/// [`refus_natif_suivi`] d'un profil de la sorte `commande`.
fn refus_sous_commande(programme: &OsStr, cause: &Cause) -> Refus {
    refus_natif_suivi(programme, cause, "`true`", SANS_MAIN)
}

/// Le refus 6028 du mur d'une main entière, qui ne s'est pas formé pour l'essai à blanc de son conducteur, alors que
/// `true` s'est joué dans celui de sa preuve : `erreur` est ce qui a été dit. Le filtre réseau, que ce mur-là a
/// toujours, en est la première cause.
pub(crate) fn refus_du_mur_de_la_main(erreur: String) -> Refus {
    let cause = Cause::Rejeu(natif::manque_du_mur(&erreur), erreur);
    refus_natif_suivi(&natif::programme(), &cause, "the check of the conductor", SANS_MAIN)
}

/// Le refus 6028 d'un mur natif qui ne tient pas, `programme` étant son `bwrap`. Sa preuve commence par
/// [`PREUVE_DU_MUR_NATIF`] et nomme ce qui manque : bubblewrap (`LYDITE_BWRAP`), `lydite-reseau` (`LYDITE_RESEAU`), ou
/// les espaces d'utilisateur que le système ferme ; `joue` est ce qui ne s'y joue pas. Sa correction dit quoi installer
/// ou poser, puis `suite`.
fn refus_natif_suivi(programme: &OsStr, cause: &Cause, joue: &str, suite: &str) -> Refus {
    let programme = programme.to_string_lossy();
    let (preuve, correction) = match cause {
        Cause::Bwrap(e) => (
            format!("needs bubblewrap (LYDITE_BWRAP), and `{programme}` cannot start: {e}"),
            "The native wall runs on Linux and needs bubblewrap: install it (`bwrap`; on Debian and Ubuntu, `apt \
             install bubblewrap`), or set LYDITE_BWRAP to the path of a bubblewrap that runs."
                .to_string(),
        ),
        Cause::Rejeu(Manque::Reseau, erreur) => (
            format!("needs lydite-reseau (LYDITE_RESEAU), its network filter, and does not play {joue}: {erreur}"),
            "Build lydite-reseau (`cargo build --release --manifest-path reseau/Cargo.toml`) and put it next to the \
             `lydite` executable, or set LYDITE_RESEAU to the path of a built lydite-reseau that runs."
                .to_string(),
        ),
        Cause::Rejeu(Manque::SocketLong, erreur) => (
            format!(
                "needs a socket path for lydite-reseau, its network filter, that a Unix socket holds, and the Lydite \
                 state folder is too long for it: {erreur}"
            ),
            "Use a shorter Lydite state folder: set LYDITE_DOSSIER to a shorter absolute path (`lydite doctor` says \
             how long it may be)."
                .to_string(),
        ),
        Cause::Rejeu(Manque::FiltreMort, erreur) => (
            format!("needs lydite-reseau (LYDITE_RESEAU), its network filter, to say ready, and it does not: {erreur}"),
            "lydite-reseau starts, but stops or stays silent before it says ready: read what it said, in the proof \
             above, and fix what it names. LYDITE_RESEAU names the lydite-reseau that runs."
                .to_string(),
        ),
        Cause::Rejeu(Manque::Espaces, erreur) => (
            format!(
                "needs the user namespaces that bubblewrap sets its sandbox up with, and this system closes them, so \
                 {joue} does not play: {erreur}"
            ),
            "Open unprivileged user namespaces on this system (on Debian, `sysctl kernel.unprivileged_userns_clone=1`; \
             on Ubuntu 24.04 and later, `sysctl kernel.apparmor_restrict_unprivileged_userns=0`; in a container, \
             allow them to the container), or run Lydite on a system that has them."
                .to_string(),
        ),
        Cause::Rejeu(Manque::Autre, erreur) => (
            format!("does not play {joue}: {erreur}"),
            format!(
                "Read what the proof says, and fix what it names. LYDITE_BWRAP names the bubblewrap that runs (here \
                 `{programme}`) and LYDITE_RESEAU the lydite-reseau."
            ),
        ),
    };
    Refus::new(Code::MurRefuse, format!("{PREUVE_DU_MUR_NATIF} {preuve}"), format!("{correction} {suite}"))
}

/// La sortie de la vérification, lue dans son journal, qui s'efface ensuite ([`effacer_la_sortie`]). Un journal qui ne
/// se lit pas le dit, « journal illisible : <journal> : <erreur> », et ne rend jamais la chaîne vide.
pub(super) fn lire_journal(journal: &Path) -> String {
    let sortie = fs::read(journal).map_or_else(
        |e| format!("journal illisible : {}", nommee(e, journal.display())),
        |octets| String::from_utf8_lossy(&octets).into_owned(),
    );
    effacer_la_sortie(journal);
    sortie
}

/// L'issue d'une vérification partie : son statut, None si elle dépasse le délai, ou l'erreur de son attente.
type Issue = Result<Option<ExitStatus>, String>;

/// Le rejeu de la preuve dans `bac` sous un mur exigé (voir [`Profil::rejeu`]), son dossier temporaire
/// ([`temporaire_de`]) recréé vide comme pour une main ([`temporaire`]) ; `None` sous un mur demandé, et rien n'est
/// créé.
fn sous_le_mur(profil: &Profil, bac: &Path) -> Result<Option<Srt>, String> {
    if !profil.exige() {
        return Ok(None);
    }
    let absolu = path::absolute(bac).map_err(|e| format!("chemin absolu du bac {} : {e}", bac.display()))?;
    let Some(dossier) = temporaire_de(&absolu) else {
        return Err(format!("le bac {} n'a pas de nom, son dossier temporaire ne se forme pas", bac.display()));
    };
    let srt = profil.rejeu(&absolu, &dossier)?;
    temporaire(bac, true)?;
    Ok(srt)
}

/// Joue la commande dans le bac, sa sortie dans `journal`, sans les variables que [`retire_de_la_preuve`] désigne, et
/// sans `cle`, la variable qui tient la clé du fournisseur du profil s'il en nomme un : la clé ne va qu'à la main.
/// Avec `srt`, elle part en `<srt> --settings <fichier> sh -c <commande>`, son fichier de réglages écrit d'abord ; srt
/// garde le `TMPDIR` de Kraken, et `CLAUDE_CODE_TMPDIR` vaut son dossier temporaire, que srt donne en `TMPDIR` à la
/// preuve ; le code de srt est celui de la preuve. Err si
/// elle n'a pas pu partir (journal ou réglages impossibles à écrire, programme qui ne part pas), sinon son issue. Au
/// délai, son arbre entier meurt.
///
/// Sans srt (sous un mur demandé), une fois la preuve finie, ou tuée à son délai, tout ce qu'elle a laissé en marche
/// dans son bac (un serveur lancé en arrière-plan, qui garderait son port et répondrait à la preuve d'après, jouée sur
/// un autre code) est tué ([`tuer_les_restes`], sous Linux). Si cela ne meurt pas, le rejeu est impossible : l'issue
/// est une erreur qui le dit, jamais un vert. Sous srt et sous le mur natif, l'espace de processus meurt avec la
/// preuve.
// raccourci : sous Windows, un serveur laissé en marche par la preuve survit (`tuer_les_restes` n'y fait rien) ; monter
// vers un Job Object avec le nœud
fn executer(
    commande: &str,
    bac: &Path,
    delai: Duration,
    journal: &Path,
    cle: Option<&str>,
    srt: Option<&Srt>,
) -> Result<Issue, String> {
    let echec = |e: io::Error| format!("vérification « {commande} » impossible : {e}");
    // La sortie va dans un fichier, pas dans un tuyau : un petit-enfant qui survit ne bloque pas la lecture.
    let fichier = File::create(journal).map_err(|e| echec(nommee(e, format!("journal {}", journal.display()))))?;
    let mut verification = match srt {
        None => coquille(commande),
        Some(srt) => {
            fs::write(&srt.fichier, &srt.reglages)
                .map_err(|e| echec(nommee(e, format!("réglages de srt {}", srt.fichier.display()))))?;
            let mut muree = Command::new(&srt.programme);
            muree.arg("--settings").arg(&srt.fichier).args(["sh", "-c", commande]);
            muree
        }
    };
    if let Some(cle) = cle {
        verification.env_remove(cle);
    }
    sans_session(&mut verification, retire_de_la_preuve);
    // Après `sans_session`, qui retire les `CLAUDE*` de Kraken : sans `CLAUDE_CODE_TMPDIR`, srt donne `/tmp/claude` à
    // la preuve. srt garde le `TMPDIR` de Kraken, où il pose ses propres sockets de pont.
    if let Some(srt) = srt {
        verification.env("CLAUDE_CODE_TMPDIR", &srt.temporaire);
    }
    verification.current_dir(bac).stdin(Stdio::null()).stdout(fichier.try_clone().map_err(echec)?).stderr(fichier);
    let mut enfant = lancer(&mut verification).map_err(echec)?;
    let statut = match attendre(&mut enfant, echeance(delai)) {
        Err(e) => return Ok(Err(format!("vérification « {commande} » : attente impossible : {e}"))),
        Ok(statut) => statut,
    };
    if statut.is_none()
        && let Err(e) = tuer_et_attendre(&mut enfant)
    {
        let secondes = delai.as_secs_f32();
        return Ok(Err(format!("vérification « {commande} » : temps dépassé ({secondes} s) ; mise à mort : {e}")));
    }
    // Sans srt, ce que la preuve a laissé en marche (un serveur lancé en arrière-plan) garde son port et parlerait à la
    // preuve d'après : il meurt avec elle. Sous srt, l'espace de processus meurt avec la preuve.
    if srt.is_none()
        && let Err(e) = tuer_les_restes(bac)
    {
        return Ok(Err(format!("vérification « {commande} » : ce qu'elle a laissé en marche ne meurt pas : {e}")));
    }
    Ok(Ok(statut))
}

#[cfg(test)]
mod grille;
#[cfg(test)]
mod tests;
