//! Le rejeu de la preuve d'une main sous le mur natif : `bwrap` lancé par Lydite, sans srt. Même entrée et même sortie
//! que [`crate::branchements::srt::rejouer`] : dossier courant le bac, entrée nulle, sortie et erreurs dans le
//! `journal`, code de sortie rendu, délai, arbre tué au délai.
//!
//! Les règles sont celles du rejeu par srt ([`Profil::listes_du_mur`]) ; [`crate::coeur::natif::arguments`] les
//! traduit en arguments du `bwrap` extérieur, après que ce fichier a lu sur le disque ce qu'elle demande (chemins
//! réels, existence). Dans le bac, la commande part sous un second `bwrap` qui pose le verrou
//! ([`crate::coeur::verrou`]) :
//!
//! ```text
//! <bwrap> <arguments du mur> -- sh -c '<POSE_LE_VERROU>' sh <filtre> <bwrap> <commande>
//!   → exec 9<<filtre> && exec <bwrap> --bind / / --dev-bind /dev /dev --unshare-pid --proc /proc --die-with-parent
//!                                     --seccomp 9 -- sh -c <commande>
//! ```
//!
//! Le fichier du filtre s'écrit dans le dossier temporaire du bac (`verrou-<lot>.bpf`) et se retire quelle que soit la
//! fin. La commande part après que le filtre est ouvert, jamais avant. `TMPDIR` y vaut le dossier temporaire du bac, le
//! seul endroit hors du bac où la preuve écrit, comme sous srt. Ni la commande ni le filtre du réseau ne reçoivent un
//! descripteur que Lydite aurait reçu ouvert ([`lancer`]). Les chemins que le mur a sautés parce qu'ils manquent
//! s'écrivent en tête du journal, une ligne chacun.
//!
//! # Le réseau
//!
//! Sans domaine permis par le profil, le réseau est coupé en entier (`--unshare-net` des arguments du mur) et rien
//! d'autre ne part. Avec des domaines, le bac n'a toujours pas de réseau : il sort par `lydite-reseau`
//! (le dossier `reseau/` de ce dépôt), en deux morceaux.
//!
//! 1. Avant le bac, Lydite crée un dossier neuf en 0700 à côté du temporaire du bac et lance, hors du bac,
//!    `lydite-reseau filtre --socket <dossier>/s --domaines <a,b,c> --journal <Lydite>/reseau.journal`, le dossier
//!    s'appelant `<dix hexadécimaux>.net`. Un chemin de socket de plus de 107 octets est refusé avant de lancer.
//!    Son environnement est vide : il n'en lit rien, et la clé du fournisseur n'a rien à y faire. Son
//!    entrée est un tuyau que Lydite tient ouvert : le filtre s'arrête quand elle se ferme. Lydite attend sa ligne
//!    `ready` jusqu'à une échéance ; un filtre qui meurt avant, ou qui se tait, est un refus : rien n'est lancé,
//!    rien ne reste.
//! 2. Dans le bac, le dossier du socket et `lydite-reseau` sont montés en lecture seule, après les montages du mur,
//!    et la chaîne devient :
//!
//! ```text
//! <bwrap> <arguments du mur> --ro-bind <dossier> <dossier> --ro-bind <lydite-reseau> <lydite-reseau>
//!   -- <lydite-reseau> relais --ecoute 127.0.0.1:3128 --vers <socket> -- sh -c '<POSE_LE_VERROU>' sh …
//! ```
//!
//! Le relais écoute avant de lancer la commande, donc avant le verrou ; la commande, elle, reste sous le verrou, et ne
//! sort que par `127.0.0.1:3128`, où les variables de proxy la mènent. D'un socket Unix, le verrou ne refuse que la
//! création : la commande pourrait sinon changer ce que le chemin du socket désigne, et le relais, hors du verrou, se
//! connecterait à autre chose. Le dossier est donc monté en lecture seule (rien ne s'y crée, ne s'y retire ni ne s'y
//! renomme), et le relais épingle sa cible avant de lancer la commande : il refuse de partir si le dossier est un lien
//! ou si l'entrée n'est pas un socket, ouvre le dossier une fois, et ne se connecte plus que par ce descripteur, jamais
//! par le chemin d'origine. À la fin, quelle qu'elle soit (succès, échec,
//! délai dépassé), Lydite ferme l'entrée du filtre, l'attend jusqu'à une échéance, tue son arbre s'il ne sort pas,
//! puis retire le dossier du socket. Le relais ne transmet pas les signaux : la mise à mort vise l'arbre entier.
//!
//! Le programme se lit dans `LYDITE_RESEAU`, sinon `lydite-reseau` à côté de l'exécutable de Lydite.
//!
//! # Le mur d'une main entière
//!
//! Un profil `sorte = commande` ([`Profil::commande`]) met la main elle-même dans ce mur ([`murer`], par
//! `branchements::muree`) ; la porte de `mener::preparer` n'en laisse encore partir aucune. Sa preuve s'y rejoue, sans
//! l'hôte de son modèle. Le mur y change en ceci, qu'une main Claude Code ne voit pas :
//!
//! - `bwrap` part d'un environnement vide, où ne passent que les variables nommées ([`variables_nommees`]), `TMPDIR` et
//!   celles du relais ; et il se lance par son chemin entier ([`chemin_entier`]), qui se monte dans le mur : le second
//!   `bwrap` s'y retrouve, même rangé sous un dossier que le mur ferme ;
//! - toute la racine se ferme, sauf le système et ce que le profil nomme ([`racine_fermee`]) ; un lien que `lecture`
//!   nomme sous un dossier fermé s'y recrée, vers ce que `lecture` ouvre déjà ;
//! - le verrou refuse de plus le trousseau de clés du noyau et les paires de sockets en datagrammes
//!   ([`filtre_de_la_main`]).
//!
//! Sous Windows, où aucun mur natif ne tient, rien de cela ne se prépare ([`est_entier`]).

use std::cell::{Cell, RefCell};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{self, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::branchements::bac::temporaire_de;
use crate::branchements::claude::temporaire;
use crate::branchements::dossier::effacer_la_sortie;
use crate::branchements::processus::{
    attendre, dossiers_absolus, echeance, lancer, retire_de_la_preuve, sans_session, tuer_et_attendre,
    variables_nommees,
};
use crate::branchements::srt::{FinDuRejeu, Jeu, Rejeu, lire_journal, rejouer_si_tuee};
use crate::coeur::cles::{queue_sans_couper, sans_ces_mots, traces_de};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::nommee;
use crate::coeur::fil::lot;
use crate::coeur::natif::{Disque, Regles, TOUJOURS_REFUSES, arguments, deplier, racine_fermee};
use crate::coeur::profil::Profil;
use crate::coeur::verrou::{Architecture, filtre, filtre_de_la_main};

/// Le `sh` d'une ligne qui ouvre le filtre (`$1`) sur le descripteur 9, puis lance le second `bwrap` (`$2`) qui le lit
/// et joue la commande (`$3`). Les trois arrivent en paramètres : aucun d'eux ne passe par une citation.
// `--dev-bind /dev /dev` : sans lui, le `--bind / /` de ce second bwrap rend `/dev/null` inutilisable (Permission
// denied), fait constaté par la grille du mur natif.
const POSE_LE_VERROU: &str = concat!(
    r#"exec 9<"$1" && exec "$2" --bind / / --dev-bind /dev /dev --unshare-pid --proc /proc --die-with-parent "#,
    r#"--seccomp 9 -- sh -c "$3""#,
);

/// L'adresse que le relais écoute dans le bac, et que les variables de proxy de la commande désignent.
const ECOUTE: &str = "127.0.0.1:3128";

/// Les variables de la commande qui mènent ses clients HTTP au relais.
const VARIABLES_DU_PROXY: [&str; 6] =
    ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY", "all_proxy"];

/// Les variables de la commande qui gardent l'hôte local hors du proxy, et leur valeur.
const VARIABLES_SANS_PROXY: [&str; 2] = ["NO_PROXY", "no_proxy"];
const SANS_PROXY: &str = "localhost,127.0.0.1,::1";

/// La ligne que le filtre écrit sur sa sortie quand il écoute.
const PRET: &str = "ready";

/// Ce qu'un chemin de socket Unix tient d'octets au plus (`sun_path` de 108, moins l'octet nul).
const SOCKET_MAX: usize = 107;

/// Le seul nom que permet le filtre d'un essai à blanc : aucun hôte ne le porte (RFC 2606), et tout autre est refusé.
const PERSONNE: &str = "nobody.invalid";

/// Le temps que le filtre a pour dire `ready`, et pour sortir une fois son entrée fermée, avant que son arbre soit tué.
const ATTENTE_DU_FILTRE: Duration = Duration::from_secs(10);

/// Pour qui n'a pas de filtre : comment en donner un.
const DONNER_LE_FILTRE: &str =
    "set LYDITE_RESEAU to the path of a built lydite-reseau, or put lydite-reseau next to the Lydite executable";

/// Le programme `bwrap` : `LYDITE_BWRAP`, sinon `bwrap`.
pub(crate) fn programme() -> OsString {
    programme_selon(env::var_os("LYDITE_BWRAP"))
}

/// Le programme qu'une valeur de `LYDITE_BWRAP` désigne : une valeur absente ou vide laisse `bwrap`.
fn programme_selon(valeur: Option<OsString>) -> OsString {
    valeur.filter(|valeur| !valeur.is_empty()).unwrap_or_else(|| "bwrap".into())
}

/// Ce profil demande-t-il le mur d'une main entière ? Jamais sous Windows : sa racine n'est pas celle d'un `bwrap`.
fn est_entier(profil: &Profil) -> bool {
    cfg!(unix) && profil.commande().is_some()
}

/// Le `bwrap` du mur d'une main entière : le chemin réel de [`chemin_entier`], cherché dans le `PATH` de Lydite. Son
/// erreur est celle du système, seule, comme celle d'un lancement : le refus nomme déjà le programme.
fn bwrap_entier(programme: &OsStr) -> Result<PathBuf, String> {
    let chemin = chemin_entier(programme, env::var_os("PATH"))?;
    fs::canonicalize(chemin).map_err(|e| e.to_string())
}

/// Le chemin entier de `programme` : lui-même s'il porte un dossier, sinon le premier fichier de ce nom dans les
/// dossiers absolus de `path` ([`dossiers_absolus`]).
fn chemin_entier(programme: &OsStr, path: Option<OsString>) -> Result<PathBuf, String> {
    if Path::new(programme).components().count() > 1 {
        return path::absolute(programme).map_err(|e| format!("{} : {e}", Path::new(programme).display()));
    }
    dossiers_absolus(&path.unwrap_or_default())
        .into_iter()
        .map(|dossier| dossier.join(programme))
        .find(|chemin| chemin.is_file())
        .ok_or_else(|| format!("{} is in no absolute folder of PATH", Path::new(programme).display()))
}

/// Le `bwrap` de ce profil, `programme`, à lancer hors de tout mur. Celui d'une main entière est celui que son mur
/// lancera, cherché et lancé de même : par son chemin entier, avec les seules variables nommées.
pub(crate) fn bwrap_du_profil(profil: &Profil, programme: &OsStr) -> Result<Command, String> {
    if !est_entier(profil) {
        return Ok(Command::new(programme));
    }
    let mut commande = Command::new(bwrap_entier(programme)?);
    variables_nommees(&mut commande, profil.variable_de_la_cle());
    Ok(commande)
}

/// Le `bwrap` de ce profil ([`bwrap_du_profil`]) part-il ([`bwrap_part`]) ?
pub(crate) fn bwrap_du_profil_part(profil: &Profil, programme: &OsStr) -> Result<(), String> {
    bwrap_part(bwrap_du_profil(profil, programme)?)
}

/// Le `bwrap` de cette commande part-il ? Il se lance en `--version`, hors de tout mur, sans rien créer : seul compte
/// qu'il parte, son code de sortie n'est pas jugé. Le texte de l'erreur dit pourquoi il ne part pas. Un `bwrap` qui ne
/// se termine pas avant l'échéance est tué : il est parti.
fn bwrap_part(mut commande: Command) -> Result<(), String> {
    let mut enfant = commande
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if !matches!(attendre(&mut enfant, echeance(ATTENTE_DU_FILTRE)), Ok(Some(_))) {
        let _ = tuer_et_attendre(&mut enfant);
    }
    Ok(())
}

/// Ce qui manque au mur natif quand il ne joue pas `true`, d'après l'erreur de son rejeu ([`manque`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manque {
    /// `lydite-reseau`, le filtre du réseau : introuvable, ou il ne se lance pas.
    Reseau,
    /// Le chemin du socket du filtre est trop long pour un socket Unix : le dossier d'état de Lydite est trop long.
    SocketLong,
    /// `lydite-reseau` part, mais meurt ou se tait avant de dire `ready` : ce qu'il a dit se lit dans l'erreur.
    FiltreMort,
    /// Les espaces d'utilisateur (ou les montages) que le système ferme : `bwrap` part, mais ne monte pas son mur.
    Espaces,
    /// Une autre cause : l'erreur du rejeu la dit.
    Autre,
}

/// Ce que l'erreur d'un rejeu raté dit qui manque au mur natif.
///
/// Le diagnostic se fait d'abord sur ce que le mur écrit lui-même, `vérification « <commande> » impossible : <erreur
/// du mur>`, jamais sur la sortie de la commande, qui peut porter n'importe quel mot : le chemin d'un socket trop
/// long, un filtre qui meurt (ou se tait) avant `ready`, `lydite-reseau` introuvable ou qui ne part pas. Les espaces
/// d'utilisateur, eux, se lisent dans ce que `bwrap` écrit quand le système les ferme (`namespace`, `uid map`, `not
/// permitted`), sa sortie après le statut rouge, et seulement si le mur n'a rien dit de lui-même. Une erreur qui ne
/// commence pas par `impossible :` (`rouge` ou `temps dépassé`, dont seule la sortie se coupe) est toute sortie.
pub(crate) fn manque(erreur: &str) -> Manque {
    let du_mur = erreur.lines().next().is_some_and(|ligne| ligne.contains("» impossible : "));
    let (mur, sortie) = if du_mur { (erreur, "") } else { ("", erreur) };
    manque_selon(mur, sortie)
}

/// [`manque`], d'une erreur du mur d'une main qui n'est pas partie : écrite par Lydite ([`murer`]), ou par ce mur.
pub(crate) fn manque_du_mur(erreur: &str) -> Manque {
    manque_selon(erreur, "")
}

/// [`manque`], d'après ce que le `mur` a écrit lui-même et la `sortie` de ce qu'il a lancé.
fn manque_selon(mur: &str, sortie: &str) -> Manque {
    let (mur, sortie) = (mur.to_lowercase(), sortie.to_lowercase());
    let dit = |texte: &str, mots: &[&str]| mots.iter().any(|mot| texte.contains(mot));
    if dit(&mur, &["network filter socket path"]) {
        Manque::SocketLong
    } else if dit(&mur, &["exited before it said", "did not say ready"]) {
        Manque::FiltreMort
    } else if dit(&mur, &["needs lydite-reseau", "lydite_reseau is not set", "cannot start the network filter"]) {
        Manque::Reseau
    } else if dit(&sortie, &["namespace", "uid map", "gid map", "not permitted"]) {
        Manque::Espaces
    } else {
        Manque::Autre
    }
}

/// Le dossier personnel, où se déplie `~` : `HOME`. Absent ou vide, ou pas absolu, il ne se déplie pas, et le mur ne
/// saurait pas quoi fermer.
pub(crate) fn maison() -> Result<PathBuf, String> {
    maison_selon(env::var_os("HOME"))
}

/// Le dossier personnel qu'une valeur de `HOME` désigne.
fn maison_selon(valeur: Option<OsString>) -> Result<PathBuf, String> {
    let maison = PathBuf::from(valeur.unwrap_or_default());
    if maison.has_root() {
        Ok(maison)
    } else {
        let dit = maison.display();
        Err(format!("HOME ne donne pas de dossier personnel absolu ({dit}) : le mur ne sait pas où ferme `~`"))
    }
}

/// L'architecture du filtre : celle de ce binaire. Une autre n'a pas de filtre.
fn architecture() -> Result<Architecture, String> {
    if cfg!(target_arch = "x86_64") {
        Ok(Architecture::X86_64)
    } else if cfg!(target_arch = "aarch64") {
        Ok(Architecture::Aarch64)
    } else {
        Err("le filtre d'appels système du mur n'existe que pour x86_64 et aarch64".into())
    }
}

/// Le programme `lydite-reseau` : `LYDITE_RESEAU`, sinon `lydite-reseau` à côté de l'exécutable de Lydite. C'est le
/// chemin que ces deux sources donnent, pas encore vu sur le disque : [`preparer`] le lit, et seulement quand le profil
/// permet des domaines. Err si ni l'une ni l'autre ne donne de chemin, et le texte dit les deux façons d'en donner un.
pub(crate) fn reseau() -> Result<PathBuf, String> {
    reseau_selon(env::var_os("LYDITE_RESEAU"), env::current_exe())
}

/// Le programme `lydite-reseau` qu'une valeur de `LYDITE_RESEAU` et l'exécutable de Lydite désignent : une valeur
/// absente ou vide laisse le programme voisin de l'exécutable.
fn reseau_selon(valeur: Option<OsString>, exe: io::Result<PathBuf>) -> Result<PathBuf, String> {
    if let Some(valeur) = valeur.filter(|valeur| !valeur.is_empty()) {
        return Ok(PathBuf::from(valeur));
    }
    let nom = format!("lydite-reseau{}", env::consts::EXE_SUFFIX);
    match exe {
        Ok(exe) => exe.parent().map(|dossier| dossier.join(nom)).ok_or_else(|| {
            format!(
                "LYDITE_RESEAU is not set, and the Lydite executable {} has no folder: {DONNER_LE_FILTRE}",
                exe.display()
            )
        }),
        Err(e) => {
            Err(format!("LYDITE_RESEAU is not set, and the Lydite executable is unknown ({e}): {DONNER_LE_FILTRE}"))
        }
    }
}

/// Ce que le rejeu règle hors du profil : où est `lydite-reseau`, et les deux échéances du filtre (le temps de dire
/// `ready`, puis le temps de sortir une fois son entrée fermée). [`rejouer`] le tire de l'environnement ; un test le
/// donne.
struct Reglage {
    filtre: Result<PathBuf, String>,
    pret: Duration,
    arret: Duration,
}

impl Reglage {
    fn de_l_environnement() -> Reglage {
        Reglage { filtre: reseau(), pret: ATTENTE_DU_FILTRE, arret: ATTENTE_DU_FILTRE }
    }
}

/// Rejoue la commande de vérification dans le bac sous le mur natif, `programme` étant le `bwrap` et `maison` le
/// dossier où `~` se déplie. Rend son `verif` : `None` si elle n'a pas pu partir, sinon la fin de sa sortie (les
/// chemins sautés d'abord, puis la sortie de la commande) ; et Ok si elle réussit avant le délai, sinon Err(erreur),
/// dont le texte est celui du rejeu par srt (`rouge (<statut>)`, `temps dépassé (<s> s)`). Un profil qui n'exige pas
/// le mur ne part pas : rien n'est créé. Une commande blanche non plus. Un profil qui permet des domaines part avec
/// le filtre réseau (voir l'en-tête) ; sans `lydite-reseau`, ou avec un chemin de socket trop long, il ne part pas non
/// plus, et rien n'est créé. Le fichier du filtre d'appels système est retiré dans tous les cas, le filtre réseau
/// arrêté et son dossier retiré, et le journal lu puis effacé.
// raccourci : srt passe par `rejouer_et_finir` ; seuls les tests appellent encore `rejouer` et `rejouer_avec`, qui
// gardent leur signature ; les retirer quand les tests passent par leur voisine
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn rejouer(
    programme: &OsStr,
    maison: &Path,
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
) -> (Option<String>, Result<(), String>) {
    rejouer_et_finir(programme, maison, profil, commande, bac, journal).0
}

/// [`rejouer`], avec les `reglage`s donnés.
#[cfg_attr(not(test), expect(dead_code))] // raccourci : voir `rejouer`
fn rejouer_avec(
    programme: &OsStr,
    maison: &Path,
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
    reglage: &Reglage,
) -> (Option<String>, Result<(), String>) {
    rejouer_et_finir_avec(programme, maison, profil, commande, bac, journal, reglage).0
}

/// [`rejouer`], et la fin du rejeu ([`FinDuRejeu`]) : le même rejeu, rendu avec son type.
pub(crate) fn rejouer_et_finir(
    programme: &OsStr,
    maison: &Path,
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
) -> (Rejeu, FinDuRejeu) {
    rejouer_et_finir_avec(programme, maison, profil, commande, bac, journal, &Reglage::de_l_environnement())
}

/// [`rejouer_et_finir`], avec les `reglage`s donnés.
fn rejouer_et_finir_avec(
    programme: &OsStr,
    maison: &Path,
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
    reglage: &Reglage,
) -> (Rejeu, FinDuRejeu) {
    if commande.trim().is_empty() {
        let erreur = format!("vérification « {commande} » blanche : rien ne se rejoue, rien n'est prouvé");
        return ((None, Err(erreur)), FinDuRejeu::Autre);
    }
    rejouer_si_tuee(|| jouer_sous_le_mur(programme, maison, profil, commande, bac, journal, reglage))
}

/// Un jeu de la preuve sous le mur natif : le mur préparé de nouveau, et le journal repris à neuf. Rend son rejeu, et
/// sa fin ([`FinDuRejeu`]), décidée sur le statut de la commande et sur l'arrêt du filtre réseau, avant tout texte.
fn jouer_sous_le_mur(
    programme: &OsStr,
    maison: &Path,
    profil: &Profil,
    commande: &str,
    bac: &Path,
    journal: &Path,
    reglage: &Reglage,
) -> Jeu {
    let delai = profil.delai_preuve();
    let entier = est_entier(profil).then(|| bwrap_entier(programme)).transpose();
    let (entier, mut mur) = match entier.and_then(|entier| Ok((entier, preparer(maison, profil, bac, reglage)?))) {
        Ok(prets) => prets,
        Err(erreur) => {
            let erreur = format!("vérification « {commande} » impossible : {erreur}");
            return ((None, Err(erreur)), FinDuRejeu::Autre);
        }
    };
    let programme = entier.as_deref().map_or(programme, Path::as_os_str);
    let cle = profil.cle_a_chercher();
    // Le filtre d'une preuve de la sorte `commande` a son journal, à elle seule, le temps d'y chercher la clé.
    let commun = entier.as_ref().and(mur.reseau.as_mut()).map(|reseau| {
        let commun = reseau.journal.clone();
        reseau.journal = journal_du_filtre(journal);
        commun
    });
    let jouee = executer(programme, commande, bac, delai, journal, profil.variable_de_la_cle(), &mur);
    let _ = fs::remove_file(&mur.filtre);
    // Même quand la vérification n'a pas pu partir : le journal que le mur a commencé se lit et s'efface.
    let sortie = lire_journal(journal);
    // Sa fin, la clé de la main jamais coupée en deux : la preuve lit ce que la main a écrit.
    let fin_de_la_sortie = queue_sans_couper(&sortie, cle);
    if commun.is_some_and(|commun| verser(&journal_du_filtre(journal), &commun, cle)) {
        HOTE_DEMANDE.set(true);
    }
    let (issue, arret) = match jouee {
        Ok(jouee) => jouee,
        Err(erreur) => return ((None, Err(erreur)), FinDuRejeu::Autre),
    };
    // La fin se décide sur le statut et sur l'arrêt du filtre, avant tout texte : la tuée et le délai priment sur un
    // filtre qui ne s'arrête pas ; une commande qui a fini d'elle-même ne finit verte ou rouge que s'il s'arrête.
    let fin = match &issue {
        Ok(statut) => FinDuRejeu::de_l_issue(*statut, arret.is_none()),
        Err(_) => FinDuRejeu::Autre,
    };
    let rejeu = match issue {
        Err(erreur) => Err(erreur),
        Ok(Some(statut)) if statut.success() => Ok(()),
        Ok(Some(statut)) => {
            let mut entete = format!("vérification « {commande} » rouge ({statut}) :");
            // Un programme introuvable, ou qui ne se lance pas : ce mur ferme plus de dossiers qu'on n'y pense. Sous
            // l'en-tête : `lydite status` ne montre que la dernière ligne.
            if let Some(ferme) = mur.ferme.as_ref().filter(|_| matches!(statut.code(), Some(126 | 127))) {
                entete = format!("{entete}\n{ferme}");
            }
            Err(format!("{entete}\n{fin_de_la_sortie}"))
        }
        Ok(None) => {
            let entete = format!("vérification « {commande} » : temps dépassé ({} s) :", delai.as_secs_f32());
            Err(format!("{entete}\n{fin_de_la_sortie}"))
        }
    };
    // Un filtre qui ne s'arrête pas n'est jamais tu : même une preuve verte le dit.
    let rejeu = match (rejeu, arret) {
        (rejeu, None) => rejeu,
        (Ok(()), Some(echec)) => Err(format!("vérification « {commande} » : {echec}")),
        (Err(erreur), Some(echec)) => Err(format!("{erreur}\n{echec}")),
    };
    ((Some(fin_de_la_sortie), rejeu), fin)
}

/// Le journal d'un filtre réseau pendant qu'il tourne, à côté de `journal` : son nom finit en `.tmp`, et le lancement
/// suivant l'efface si celui-ci est tué.
pub(super) fn journal_du_filtre(journal: &Path) -> PathBuf {
    journal.with_extension("filtre.tmp")
}

/// Verse à la fin du journal `vers` ce que le filtre réseau a noté dans `journal`, un nom d'hôte qui porte `cle` écrit
/// `[key]` ([`sans_ces_mots`]), puis efface celui-ci. Rend si l'un la portait. Ligne à ligne, car une main peut en
/// écrire beaucoup. Ce qui ne se lit pas arrête la recherche, ce qui ne se verse pas non ; l'un et l'autre se disent
/// sur stderr.
pub(super) fn verser(journal: &Path, vers: &Path, cle: &str) -> bool {
    let traces = traces_de(&cle.to_lowercase());
    let (mut porte, mut rates) = (false, Vec::new());
    match File::open(journal) {
        Err(e) if e.kind() == ErrorKind::NotFound => return false,
        Err(e) => rates.push(e),
        Ok(journal) => {
            let mut lecteur = BufReader::new(journal);
            let mut commun = OpenOptions::new().create(true).append(true).open(vers);
            // Des lignes entières à chaque écriture : deux preuves versent dans le même journal.
            let mut verse = |amas: &mut Vec<u8>, rates: &mut Vec<io::Error>| {
                rates.extend(commun.as_mut().ok().and_then(|commun| commun.write_all(amas).err()));
                amas.clear();
            };
            let (mut ligne, mut amas) = (Vec::new(), Vec::new());
            loop {
                ligne.clear();
                match lecteur.read_until(b'\n', &mut ligne) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(e) => {
                        rates.push(e);
                        break;
                    }
                }
                let masquee = sans_ces_mots(&ligne, &traces);
                porte |= masquee.is_some();
                amas.extend_from_slice(masquee.as_deref().unwrap_or(&ligne));
                if amas.len() >= 1 << 16 {
                    verse(&mut amas, &mut rates);
                }
            }
            verse(&mut amas, &mut rates);
            rates.extend(commun.err());
        }
    }
    if let Some(e) = rates.first() {
        eprintln!("the log of the network filter {} is not all in {}: {e}", journal.display(), vers.display());
    }
    effacer_la_sortie(journal);
    porte
}

thread_local! {
    /// Une commande rejouée par ce fil d'exécution a demandé un hôte dont le nom porte la clé. À part de sa sortie, que
    /// l'appelant peut jeter : une preuve tuée puis rejouée, une mise en forme qui réussit, un rejeu du rouge.
    static HOTE_DEMANDE: Cell<bool> = const { Cell::new(false) };
}

/// Vrai si une commande rejouée par ce fil d'exécution, depuis le dernier appel, a demandé un hôte dont le nom porte la
/// clé. Qui juge une preuve le lit juste après elle ; le fil d'exécution d'une main, une fois, quand elle a fini.
pub(crate) fn hote_demande() -> bool {
    HOTE_DEMANDE.take()
}

/// Ce que le mur d'une main entière a de plus que celui de sa preuve.
pub(super) struct DeLaMain {
    /// Le journal de son filtre réseau, à elle seule.
    pub(super) journal: PathBuf,
    /// La copie de son conducteur, que Lydite tient dans son dossier : le mur ferme ce dossier, et n'y ouvre qu'elle et
    /// le bac.
    pub(super) conducteur: PathBuf,
    /// Elle se joue à blanc : son filtre réseau tourne, et ne laisse passer aucun hôte ([`PERSONNE`]).
    pub(super) a_blanc: bool,
}

/// Le mur d'une main entière, posé, son filtre réseau lancé : il tombe quand elle est finie ([`MurDeLaMain::finir`]).
pub(super) struct MurDeLaMain {
    mur: Mur,
    filtre: Option<Filtre>,
}

/// Pose le mur de la main de `profil` dans `bac`, lance son filtre réseau, et forme la commande qui y joue `commande` :
/// la main n'a plus qu'à partir. Un échec ne laisse ni filtre lancé, ni dossier temporaire ; le journal du filtre
/// reste.
pub(super) fn murer(
    profil: &Profil,
    commande: &str,
    bac: &Path,
    de_la_main: DeLaMain,
) -> Result<(MurDeLaMain, Command), String> {
    if !est_entier(profil) {
        return Err("a hand that is not Claude Code runs only in the native wall, on Linux".into());
    }
    let programme = bwrap_entier(&programme())?;
    let mur = preparer_pour(&maison()?, profil, bac, &Reglage::de_l_environnement(), Some(de_la_main));
    // Un mur qui échoue une fois son dossier temporaire créé le laisserait : personne ne le tient encore.
    let mur = mur.inspect_err(|_| {
        let _ = fs::canonicalize(bac).ok().and_then(|bac| temporaire_de(&bac)).map(fs::remove_dir_all);
    })?;
    let mut mur = MurDeLaMain { mur, filtre: None };
    mur.filtre = mur.mur.reseau.as_ref().map(demarrer_le_filtre).transpose()?;
    let commande = sous_le_mur(programme.as_os_str(), commande, bac, profil.variable_de_la_cle(), &mur.mur);
    Ok((mur, commande))
}

impl MurDeLaMain {
    /// Les chemins que le mur a sautés parce qu'ils manquent, une ligne chacun.
    pub(super) fn notes(&self) -> Vec<String> {
        self.mur.notes.clone()
    }

    /// Ce que le mur ferme, en une ligne pour qui cherche un programme ou un fichier qui y manque.
    pub(super) fn ferme(&self) -> String {
        self.mur.ferme.clone().unwrap_or_default()
    }

    /// Les liens que `lecture` nomme et que le mur recrée en mémoire : leur nom, puis leur chemin réel.
    pub(super) fn liens(&self) -> Vec<(PathBuf, PathBuf)> {
        self.mur.liens.clone()
    }

    /// Range le mur d'une main finie : son filtre réseau s'arrête, et son dossier temporaire s'efface. Rend ce qui n'a
    /// pas marché, dont un filtre mort avant elle, qui l'a laissée sans réseau.
    pub(super) fn finir(mut self) -> Vec<String> {
        let mut dits = Vec::new();
        if let Some(filtre) = &mut self.filtre {
            let mort = filtre.enfant.try_wait().ok().flatten();
            let arret = filtre.arreter().err();
            dits.extend(mort.map(|statut| {
                format!("the network filter stopped before the hand did ({statut}) {}", filtre.erreurs())
            }));
            dits.extend(arret);
        }
        let temporaire = &self.mur.temporaire;
        if let Err(e) = fs::remove_dir_all(temporaire)
            && e.kind() != ErrorKind::NotFound
        {
            dits.push(format!("the temporary folder {} of the hand is not erased: {e}", temporaire.display()));
        }
        dits
    }
}

impl Drop for MurDeLaMain {
    fn drop(&mut self) {
        // Le verrou est dedans. Déjà effacé par [`MurDeLaMain::finir`], sauf d'une main dont le filtre n'est pas parti.
        let _ = fs::remove_dir_all(&self.mur.temporaire);
    }
}

/// Ce que [`preparer`] a posé pour un rejeu, ou pour une main.
struct Mur {
    /// Les arguments du `bwrap` extérieur, sans la commande.
    arguments: Vec<OsString>,
    /// Le fichier du filtre, écrit : à retirer après le rejeu.
    filtre: PathBuf,
    /// Le dossier temporaire du bac, recréé vide.
    temporaire: PathBuf,
    /// Les chemins que le mur a sautés, une ligne chacun, pour le journal.
    notes: Vec<String>,
    /// Le filtre réseau que le profil demande, `None` sans domaine.
    reseau: Option<Reseau>,
    /// Le mur d'une main entière (`sorte = commande`) : ses variables se nomment, sa racine se ferme.
    entier: bool,
    /// Ce que ce mur-là ferme de la racine, en une ligne ; `None` pour tout autre.
    ferme: Option<String>,
    /// Les liens que ce mur-là recrée en mémoire : leur nom, puis leur chemin réel.
    liens: Vec<(PathBuf, PathBuf)>,
}

/// Le filtre réseau d'un rejeu, prévu par [`preparer`] et pas encore lancé : rien de lui n'existe sur le disque.
struct Reseau {
    /// Les domaines que le profil permet.
    domaines: Vec<String>,
    /// `lydite-reseau`, par son chemin réel : le même chemin se monte dans le bac.
    programme: PathBuf,
    /// Le dossier neuf du socket, à côté du temporaire du bac.
    dossier: PathBuf,
    /// Le socket du filtre, dans `dossier`.
    socket: PathBuf,
    /// Le journal du filtre, dans le dossier de Lydite.
    journal: PathBuf,
    /// Le temps qu'a le filtre pour dire `ready`, puis pour sortir une fois son entrée fermée.
    pret: Duration,
    arret: Duration,
}

/// Le filtre réseau, prévu pour un profil qui permet `domaines`, dont le temporaire du bac est `temporaire` : le
/// programme est vu sur le disque et le chemin du socket est mesuré, rien n'est créé.
fn prevoir_le_reseau(
    profil: &Profil,
    temporaire: &Path,
    domaines: Vec<String>,
    reglage: &Reglage,
) -> Result<Reseau, String> {
    let programme = programme_reel(&reglage.filtre)?;
    let Some(lydite) = profil.dossier_de_lydite() else {
        return Err("the profile has no Lydite folder to keep the network filter's log in".into());
    };
    // Un nom court (dix hexadécimaux du lot, comme le temporaire du bac en a douze) : le chemin du socket tient dans
    // 107 octets, et le dossier du bac en prend déjà une bonne part.
    let dossier = dossier_du_socket(temporaire, &hex(&sha256(lot().as_bytes()))[..10]);
    let socket = dossier.join("s");
    socket_assez_court(&socket)?;
    let journal = lydite.join("reseau.journal");
    Ok(Reseau { domaines, programme, dossier, socket, journal, pret: reglage.pret, arret: reglage.arret })
}

/// Le dossier du socket du filtre réseau, de ce `nom`, à côté du dossier `temporaire` d'un bac.
fn dossier_du_socket(temporaire: &Path, nom: &str) -> PathBuf {
    temporaire.with_file_name(format!("{nom}.net"))
}

/// La longueur du chemin de ce socket, en octets, pour un bac du dossier de Lydite `dossier`. Elle ne dépend pas du
/// bac : tous ces noms ont la même.
pub(crate) fn longueur_du_socket(dossier: &Path) -> usize {
    let socket = dossier_du_socket(&dossier.join("bacs").join("x"), "0123456789").join("s");
    socket.as_os_str().len()
}

/// Le chemin réel de `lydite-reseau` : un fichier que le disque tient. Le refus nomme les deux façons de le donner.
fn programme_reel(filtre: &Result<PathBuf, String>) -> Result<PathBuf, String> {
    let chemin = filtre.as_ref().map_err(String::clone)?;
    let manque = |pourquoi: String| {
        format!("the native wall needs lydite-reseau to reach the network, and {pourquoi}: {DONNER_LE_FILTRE}")
    };
    match fs::canonicalize(chemin) {
        Ok(reel) if reel.is_file() => Ok(reel),
        Ok(reel) => Err(manque(format!("{} is not a file", reel.display()))),
        Err(e) => Err(manque(format!("{} cannot be read ({e})", chemin.display()))),
    }
}

/// Un chemin de socket Unix de plus de [`SOCKET_MAX`] octets ne se lie pas : il est refusé avant de lancer.
fn socket_assez_court(socket: &Path) -> Result<(), String> {
    let octets = socket.as_os_str().len();
    if octets > SOCKET_MAX {
        return Err(format!(
            "the network filter socket path {} is {octets} bytes long, and a Unix socket path holds {SOCKET_MAX} at \
             most: use a shorter sandbox folder",
            socket.display()
        ));
    }
    Ok(())
}

/// L'issue d'une vérification partie : son statut, None si elle dépasse le délai, ou l'erreur de son attente.
type Issue = Result<Option<ExitStatus>, String>;

/// Ce que le disque dit d'un chemin, par son chemin réel : absent (introuvable, ou sous un fichier), fichier ou
/// dossier. Toute autre erreur est gardée dans `echec` : un chemin dont on ignore l'état ne se tient pas pour absent,
/// ce que le mur ne fermerait pas.
fn lire_le_disque(chemin: &Path, echec: &RefCell<Option<String>>) -> Disque {
    match fs::canonicalize(chemin) {
        Ok(reel) if reel.is_dir() => Disque::Dossier(reel),
        Ok(reel) => Disque::Fichier(reel),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Disque::Absent,
        Err(e) => {
            echec.borrow_mut().get_or_insert_with(|| nommee(e, format!("chemin {}", chemin.display())).to_string());
            Disque::Absent
        }
    }
}

/// Les entrées de `racine`, fichiers compris, sans les liens : ce qu'un lien désigne est du système, ou se ferme à son
/// propre endroit. Une seule qui ne se lit pas est une erreur : le mur ne la fermerait pas.
fn entrees_de_la_racine(racine: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entrees = Vec::new();
    for entree in fs::read_dir(racine)? {
        let entree = entree?;
        if !entree.file_type()?.is_symlink() {
            entrees.push(entree.path());
        }
    }
    entrees.sort();
    Ok(entrees)
}

/// Le chemin réel de chacun de ces chemins, et le chemin lui-même s'il ne se lit pas. Ils sont absolus, `~/` déjà
/// déplié ([`deplier`]) : écrit tel quel, il se lirait depuis le dossier courant, le dépôt visé, dont le contenu
/// déciderait alors de ce que le mur laisse ouvert.
fn chemins_reels(chemins: Vec<PathBuf>) -> Vec<PathBuf> {
    chemins.into_iter().map(|chemin| fs::canonicalize(&chemin).unwrap_or(chemin)).collect()
}

/// Les arguments du mur pour un rejeu dans `bac`, et son fichier du filtre écrit : le dossier temporaire du bac est
/// recréé vide d'abord, comme sous srt. Rien n'est créé si le profil n'exige pas le mur, ni si le filtre réseau qu'il
/// demande ne se prévoit pas ([`prevoir_le_reseau`]), ni, du filtre d'appels système, si le mur ne se forme pas.
fn preparer(maison: &Path, profil: &Profil, bac: &Path, reglage: &Reglage) -> Result<Mur, String> {
    preparer_pour(maison, profil, bac, reglage, None)
}

/// [`preparer`]. Avec `de_la_main`, le mur est celui de la main elle-même : l'hôte de son modèle s'ajoute aux domaines
/// permis, son filtre réseau a son journal, la copie de son conducteur s'y lit, et le chemin de tout ce que ses
/// règles ouvrent est tenu ([`Regles::tenus`]). Jouée à blanc, elle a ce même mur et ce même filtre, qui ne permet
/// alors aucun hôte. Rien d'autre ne le distingue de celui de sa preuve, qui n'a rien à lire du conducteur.
fn preparer_pour(
    maison: &Path,
    profil: &Profil,
    bac: &Path,
    reglage: &Reglage,
    de_la_main: Option<DeLaMain>,
) -> Result<Mur, String> {
    let entier = est_entier(profil);
    // Le chemin réel, sous une racine fermée : un lien posé dans un dossier fermé n'est plus là pour mener au bac.
    let absolu = if entier { fs::canonicalize(bac) } else { path::absolute(bac) };
    let absolu = absolu.map_err(|e| format!("chemin absolu du bac {} : {e}", bac.display()))?;
    let Some(dossier) = temporaire_de(&absolu) else {
        return Err(format!("le bac {} n'a pas de nom, son dossier temporaire ne se forme pas", bac.display()));
    };
    let Some(listes) = profil.listes_du_mur(&absolu, &dossier)? else {
        return Err("le profil n'exige pas le mur : le mur natif ne se joue que sous un mur exigé".into());
    };
    let mut domaines = listes.domaines.clone();
    match &de_la_main {
        Some(main) if main.a_blanc => domaines = vec![PERSONNE.into()],
        Some(_) => domaines.extend(profil.hote_du_modele().map(String::from)),
        None => {}
    }
    let mut reseau =
        if domaines.is_empty() { None } else { Some(prevoir_le_reseau(profil, &dossier, domaines, reglage)?) };
    let (journal, conducteur) = de_la_main.map(|main| (main.journal, main.conducteur)).unzip();
    if let (Some(reseau), Some(journal)) = (&mut reseau, journal) {
        reseau.journal = journal;
    }
    let architecture = architecture()?;
    if temporaire(bac, true)?.is_none() {
        return Err(format!("le bac {} n'est pas un dossier : le mur n'y monte rien", bac.display()));
    }

    let chemins = |liste: &[String]| liste.iter().map(PathBuf::from).collect::<Vec<_>>();
    let (mut fermes, mut lus, ecrits, refuses) =
        (chemins(&listes.fermes), chemins(&listes.lus), chemins(&listes.ecrits), chemins(&listes.refuses));
    lus.extend(conducteur.clone());
    let mut ferme = None;
    if entier {
        let racine =
            entrees_de_la_racine(Path::new("/")).map_err(|e| format!("the root folder cannot be read: {e}"))?;
        let ouverts = chemins_reels(deplier(&lus, maison)?);
        // La racine d'abord : fermer `/home` après `~/` recouvrirait le dossier personnel lui-même.
        let racine = racine_fermee(&racine, &ouverts);
        let dites = racine.iter().map(|entree| entree.display().to_string()).collect::<Vec<_>>().join(", ");
        ferme = Some(format!("this wall closes {dites}, except what `lecture` opens there"));
        fermes.splice(0..0, racine);
    }
    let regles = Regles {
        maison,
        fermes: &fermes,
        lus: &lus,
        ecrits: &ecrits,
        refuses: &refuses,
        bac: &absolu,
        liens: entier,
        tenus: conducteur.is_some(),
        toujours: &TOUJOURS_REFUSES,
    };
    let echec = RefCell::new(None);
    let natif = arguments(&regles, |chemin| lire_le_disque(chemin, &echec))?;
    if let Some(erreur) = echec.into_inner() {
        return Err(erreur);
    }
    let sautes = natif.sautes.iter().map(|chemin| format!("lu ou écrit par le profil, absent : {}", chemin.display()));
    let fermes_absents =
        natif.fermes_absents.iter().map(|chemin| format!("fermé par le profil, absent : {}", chemin.display()));
    let notes = sautes.chain(fermes_absents).map(|note| format!("mur natif : {note}")).collect();

    let fichier = dossier.join(format!("verrou-{}.bpf", lot()));
    let verrou = if entier { filtre_de_la_main(architecture) } else { filtre(architecture) };
    if let Err(e) = fs::write(&fichier, verrou) {
        let _ = fs::remove_file(&fichier);
        return Err(nommee(e, format!("filtre {}", fichier.display())).to_string());
    }
    Ok(Mur {
        arguments: natif.arguments,
        filtre: fichier,
        temporaire: dossier,
        notes,
        reseau,
        entier,
        ferme,
        liens: natif.liens,
    })
}

/// Le filtre réseau lancé : le processus, son entrée que Lydite tient ouverte, et le dossier de son socket. Il s'arrête
/// par [`Filtre::arreter`], et à défaut, en tombant : aucune sortie de [`executer`] ne le laisse vivant.
struct Filtre {
    enfant: Child,
    /// Son entrée standard : la fermer l'arrête.
    entree: Option<ChildStdin>,
    /// Le lecteur de sa sortie, qui finit quand elle se ferme.
    sortie: Option<JoinHandle<()>>,
    /// Le lecteur de ses erreurs, qui rend ce qu'il a lu (8 Kio au plus).
    erreurs: Option<JoinHandle<String>>,
    /// Le dossier de son socket, à retirer.
    dossier: PathBuf,
    /// Le temps qu'il a pour sortir une fois son entrée fermée.
    arret: Duration,
    /// Il est sorti, tué ou de lui-même : ses lecteurs ne bloquent plus.
    sorti: bool,
}

impl Filtre {
    /// Ferme son entrée, attend qu'il sorte jusqu'à l'échéance, tue son arbre s'il ne sort pas, puis retire le dossier
    /// du socket, même quand il ne s'est pas arrêté. Rend ce qui a échoué. Se rejoue sans dommage.
    fn arreter(&mut self) -> Result<(), String> {
        drop(self.entree.take());
        let sorti = match attendre(&mut self.enfant, echeance(self.arret)) {
            Ok(Some(_)) => Ok(()),
            Ok(None) | Err(_) => tuer_et_attendre(&mut self.enfant),
        };
        self.sorti = sorti.is_ok();
        if self.sorti
            && let Some(lecteur) = self.sortie.take()
        {
            let _ = lecteur.join();
        }
        let retire = match fs::remove_dir_all(&self.dossier) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("cannot remove the network filter folder {}: {e}", self.dossier.display()))
            }
            _ => Ok(()),
        };
        let sorti = sorti.map_err(|e| format!("the network filter does not stop: {e}"));
        match (sorti, retire) {
            (Ok(()), retire) => retire,
            (sorti, Ok(())) => sorti,
            (Err(sorti), Err(retire)) => Err(format!("{sorti}; {retire}")),
        }
    }

    /// Ce que le filtre a écrit sur ses erreurs, une fois sorti ; vide s'il ne l'est pas, ou n'a rien écrit.
    fn erreurs(&mut self) -> String {
        match self.erreurs.take() {
            Some(lecteur) if self.sorti => lecteur.join().unwrap_or_default().trim().to_string(),
            _ => String::new(),
        }
    }
}

impl Drop for Filtre {
    fn drop(&mut self) {
        let _ = self.arreter();
    }
}

/// Crée `dossier`, neuf, en 0700 : lui seul, et ce que le bac y monte, le tient.
#[cfg(unix)]
fn dossier_prive(dossier: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(dossier)
}

/// Sans Unix, il n'y a pas de socket Unix pour le filtre ; le dossier se crée tel quel.
#[cfg(not(unix))]
fn dossier_prive(dossier: &Path) -> io::Result<()> {
    fs::create_dir(dossier)
}

/// Lance le filtre réseau de `reseau`, hors du bac, et attend sa ligne `ready`. Le dossier de son socket est créé neuf
/// avant lui ; si le filtre ne dit pas `ready`, il est arrêté et le dossier retiré, et l'erreur le dit : rien ne
/// reste.
fn demarrer_le_filtre(reseau: &Reseau) -> Result<Filtre, String> {
    let dossier = &reseau.dossier;
    dossier_prive(dossier).map_err(|e| format!("cannot make the network filter folder {}: {e}", dossier.display()))?;
    let lance = lancer_le_filtre(reseau);
    if lance.is_err() {
        let _ = fs::remove_dir_all(dossier);
    }
    lance
}

/// Pourquoi le filtre n'a pas dit `ready` : sa sortie s'est fermée (il est mort), ou l'échéance est tombée.
enum Silence {
    Mort,
    Muet,
}

/// Attend sur `lignes`, les lignes de la sortie du filtre, la ligne `ready`, jusqu'à `delai`.
fn attendre_pret(lignes: &Receiver<String>, delai: Duration) -> Result<(), Silence> {
    let fin = echeance(delai);
    loop {
        match lignes.recv_timeout(fin.saturating_duration_since(Instant::now())) {
            Ok(ligne) if ligne.trim() == PRET => return Ok(()),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return Err(Silence::Muet),
            Err(RecvTimeoutError::Disconnected) => return Err(Silence::Mort),
        }
    }
}

/// Le lancement de [`demarrer_le_filtre`], le dossier du socket étant déjà créé.
fn lancer_le_filtre(reseau: &Reseau) -> Result<Filtre, String> {
    let nom = reseau.programme.display();
    let mut filtre = Command::new(&reseau.programme);
    filtre
        .env_clear()
        .arg("filtre")
        .arg("--socket")
        .arg(&reseau.socket)
        .arg("--domaines")
        .arg(reseau.domaines.join(","))
        .arg("--journal")
        .arg(&reseau.journal)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut enfant = lancer(&mut filtre).map_err(|e| format!("cannot start the network filter {nom}: {e}"))?;
    let (Some(entree), Some(sortie), Some(erreurs)) = (enfant.stdin.take(), enfant.stdout.take(), enfant.stderr.take())
    else {
        let _ = tuer_et_attendre(&mut enfant);
        return Err(format!("cannot reach the pipes of the network filter {nom}"));
    };
    let (envoi, lignes) = mpsc::channel();
    let sortie = thread::spawn(move || {
        // Elle se lit jusqu'à sa fermeture, même quand plus personne n'attend de ligne.
        for ligne in BufReader::new(sortie).lines().map_while(Result::ok) {
            let _ = envoi.send(ligne);
        }
    });
    let erreurs = thread::spawn(move || {
        let mut octets = Vec::new();
        let _ = erreurs.take(8192).read_to_end(&mut octets);
        String::from_utf8_lossy(&octets).into_owned()
    });
    let (dossier, arret) = (reseau.dossier.clone(), reseau.arret);
    let mut filtre = Filtre {
        enfant,
        entree: Some(entree),
        sortie: Some(sortie),
        erreurs: Some(erreurs),
        dossier,
        arret,
        sorti: false,
    };
    let Err(silence) = attendre_pret(&lignes, reseau.pret) else { return Ok(filtre) };
    // Il n'a rien dit de ce qu'on attend : il s'arrête, et ce qu'il a écrit sur ses erreurs en dit la raison.
    let arrete = filtre.arreter();
    let statut = filtre.enfant.try_wait().ok().flatten().map(|statut| format!(" ({statut})")).unwrap_or_default();
    let erreurs = filtre.erreurs();
    let detail = if erreurs.is_empty() { String::new() } else { format!(": {erreurs}") };
    let mut texte = match silence {
        Silence::Mort => format!("the network filter {nom} exited before it said {PRET}{statut}{detail}"),
        Silence::Muet => format!("the network filter {nom} did not say {PRET} within {} s", reseau.pret.as_secs_f32()),
    };
    if let Err(echec) = arrete {
        texte = format!("{texte}; {echec}");
    }
    Err(texte)
}

/// Joue la commande dans le bac sous `mur` ([`jouer_la_commande`]), après avoir lancé le filtre réseau que `mur`
/// demande, et l'arrête après, quelle que soit l'issue : succès, échec, délai dépassé. Rend l'issue de la commande et
/// l'échec de l'arrêt du filtre, s'il y en a un ; Err si rien n'a pu partir, le filtre n'ayant pas dit `ready` compris.
/// Quand c'est la commande qui n'a pas pu partir, l'échec de l'arrêt du filtre s'ajoute à son erreur, sur sa ligne.
fn executer(
    programme: &OsStr,
    commande: &str,
    bac: &Path,
    delai: Duration,
    journal: &Path,
    cle: Option<&str>,
    mur: &Mur,
) -> Result<(Issue, Option<String>), String> {
    let mut filtre = match &mur.reseau {
        Some(reseau) => {
            Some(demarrer_le_filtre(reseau).map_err(|e| format!("vérification « {commande} » impossible : {e}"))?)
        }
        None => None,
    };
    let issue = jouer_la_commande(programme, commande, bac, delai, journal, cle, mur);
    let arret = filtre.as_mut().and_then(|filtre| filtre.arreter().err());
    match (issue, arret) {
        (Ok(issue), arret) => Ok((issue, arret)),
        (Err(erreur), None) => Err(erreur),
        // Comme `rejouer_avec` pour une commande qui a tourné : l'échec de l'arrêt s'ajoute à l'erreur.
        (Err(erreur), Some(echec)) => Err(format!("{erreur}\n{echec}")),
    }
}

/// Joue la commande dans le bac sous `mur` ([`sous_le_mur`]), sa sortie dans `journal`. Err si elle n'a pas pu partir
/// (journal impossible à écrire, programme qui ne part pas), sinon son issue. Au délai, son arbre entier meurt.
fn jouer_la_commande(
    programme: &OsStr,
    commande: &str,
    bac: &Path,
    delai: Duration,
    journal: &Path,
    cle: Option<&str>,
    mur: &Mur,
) -> Result<Issue, String> {
    let echec = |e: io::Error| format!("vérification « {commande} » impossible : {e}");
    // La sortie va dans un fichier, pas dans un tuyau : un petit-enfant qui survit ne bloque pas la lecture.
    let mut fichier = File::create(journal).map_err(|e| echec(nommee(e, format!("journal {}", journal.display()))))?;
    for note in &mur.notes {
        writeln!(fichier, "{note}").map_err(|e| echec(nommee(e, format!("journal {}", journal.display()))))?;
    }
    let mut verification = sous_le_mur(programme, commande, bac, cle, mur);
    verification.stdin(Stdio::null()).stdout(fichier.try_clone().map_err(echec)?).stderr(fichier);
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
    Ok(Ok(statut))
}

/// La commande dans le bac sous `mur`, formée et pas lancée, sans les variables que [`retire_de_la_preuve`] désigne, et
/// sans `cle`, la variable qui tient la clé du fournisseur du profil s'il en nomme un : la clé ne va qu'à la main. Sous
/// le mur d'une main entière, les seules variables nommées passent ([`variables_nommees`]). `TMPDIR` vaut le dossier
/// temporaire du mur. Avec un filtre réseau (`mur.reseau`, déjà lancé), le dossier du socket et `lydite-reseau` se
/// montent dans le bac, le relais part avant le verrou, et les variables de proxy de la commande le désignent. Son
/// entrée et ses sorties restent à donner.
fn sous_le_mur(programme: &OsStr, commande: &str, bac: &Path, cle: Option<&str>, mur: &Mur) -> Command {
    let mut verification = Command::new(programme);
    verification.args(&mur.arguments);
    if let Some(reseau) = &mur.reseau {
        // Après tous les montages du mur : ni la fermeture d'un dossier ni la racine ne les recouvrent. Les dossiers
        // qui y mènent, ceux du `bwrap` compris, ne se tiennent pas ([`Regles::tenus`]) : le relais et le second
        // `bwrap` sont partis avant la commande, et plus rien ne passe ensuite par ces chemins. Le dossier du socket
        // est en lecture seule : rien ne s'y crée, ne s'y retire ni ne s'y renomme.
        verification.arg("--ro-bind").arg(&reseau.dossier).arg(&reseau.dossier);
        verification.arg("--ro-bind").arg(&reseau.programme).arg(&reseau.programme);
    }
    if mur.entier {
        // De même : le mur peut fermer le dossier où `bwrap` est rangé, et le second se lance dedans.
        verification.arg("--ro-bind").arg(programme).arg(programme);
    }
    verification.arg("--");
    if let Some(reseau) = &mur.reseau {
        // Le relais écoute, puis lance ce qui suit : le second `bwrap`, qui pose le verrou, n'est donc pas encore là.
        verification.arg(&reseau.programme).args(["relais", "--ecoute", ECOUTE, "--vers"]).arg(&reseau.socket);
        verification.arg("--");
    }
    verification.args(["sh", "-c", POSE_LE_VERROU, "sh"]);
    verification.arg(&mur.filtre).arg(programme).arg(commande);
    if mur.entier {
        variables_nommees(&mut verification, cle);
    } else {
        if let Some(cle) = cle {
            verification.env_remove(cle);
        }
        sans_session(&mut verification, retire_de_la_preuve);
    }
    if mur.reseau.is_some() {
        let proxy = format!("http://{ECOUTE}");
        for nom in VARIABLES_DU_PROXY {
            verification.env(nom, &proxy);
        }
        for nom in VARIABLES_SANS_PROXY {
            verification.env(nom, SANS_PROXY);
        }
    }
    verification.env("TMPDIR", &mur.temporaire).current_dir(bac);
    verification
}

#[cfg(test)]
mod tests;
