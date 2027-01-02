//! L'ordonnancement d'une vague : `lancer` mène les tâches d'un plan, chacune par une main dans un bac à elle, et rend
//! l'issue de chacune. Les indépendantes partent ensemble, chacune dans son bac posé sur la base ; une dépendante part
//! de la branche de la vague dès que les siennes y sont assemblées. Des copies (`Plan::copies`, le `--n` de `lancer`)
//! sont un plan sans preuve de vague : rien ne s'y assemble.
//!
//! Un seul fil d'exécution, la vague, note au fil, pose les bacs et assemble. Chaque main joue sa tentative dans un fil
//! d'exécution à elle et rend un seul message, que la vague reçoit dans l'ordre d'arrivée. Trois règles tiennent chaque
//! main, relance comprise, par ses baux (`bail.rs`) : un résultat périmé est refusé, une tâche n'a jamais deux mains
//! actives, une main jamais conclue expire seule. Une main tuée à son délai n'est pas relancée.
//!
//! Une main de tâche qui finit sur `IMPOSSIBLE: <raison>` est classée impossible, sans relance, quand rien ne la
//! contredit (voir [`tenter`]). Si Lydite rejoue sa preuve sur son travail et qu'elle passe (`Echec::Contredite`), la
//! tentative se note rouge et déclarée, son travail n'est jamais pris, et la tâche repart une fois avec cette
//! contradiction en contexte ; si la main écrit la ligne de nouveau, elle est crue sur parole.
//!
//! Une coupure de l'API (`Echec::Coupure`) n'est pas un échec de la main : la tâche repart une fois, après [`PAUSE`],
//! sans que cette tentative compte comme une relance (la relance d'une main rouge lui reste). La pause se passe dans
//! le fil d'exécution de la main qui repart, pas dans la vague, et le bail de cette tentative la couvre. Une seconde
//! coupure de la même tâche la classe, la cause dite (« API outage (<statut>) »). Le fil la note après la fin de
//! la tentative coupée (`main.coupure`).
//!
//! Une main de la sorte `commande` tient la clé de son fournisseur, que Lydite connaît : il la cherche dans ce qu'il
//! noterait ou figerait d'elle, avant de le faire, et dans ce qu'il en jette ([`Vague::sans_la_cle`]). Trouvée, la
//! tâche est refusée sans relance (7023), et de ce que cette tentative a écrit, seul le nom du fichier en cause entre
//! au fil, et rien dans un commit. Il la cherche encore dans ce que disent les preuves rejouées à la fusion, après le
//! gel ([`assemblage`]).
//!
//! Une clé ou une connexion que l'API refuse (`Echec::CleRefusee`, HTTP 401) est la même pour toutes les mains : la
//! tâche est refusée sans relance (7025), et plus aucune main de la vague ne part, relance comprise. Les mains parties
//! finissent, leur travail vert s'assemble, et chaque tâche qui allait partir est refusée de même, avec sa cause, même
//! si un arrêt est aussi demandé.
//!
//! Au plus [`MAINS_A_LA_FOIS`] mains tournent ensemble, copies de `--n` comprises : les tâches prêtes qui restent
//! attendent qu'une main finisse, et partent dans l'ordre du plan. Chaque tâche a son profil, celui de la vague aux
//! modèles de la tâche (`modele` et `relance` du plan, à défaut ceux du profil) et à son effort (`effort` du plan, à
//! défaut ceux du profil), que reçoivent sa main et son `main.lancement`. Avant toute main, un `effort` de tâche que le
//! profil ne permet pas (`efforts_permis`) refuse la vague en 6033, et, sous la sorte `commande`, un modèle de tâche
//! que le profil laisse sans prix (`modeles_a_prix`), en 6010. Une tâche qui a des `fichiers` ne reste prise que
//! si sa main n'a changé que ces chemins (7013), à la fin de sa tentative comme au gel. Un fichier que le plan épingle
//! par `sha256` n'est tenu que si git le garde sous cette empreinte, à la fin de la tentative (elle est rouge sinon)
//! puis au gel (7022) ; la consigne de la main les lui dit.
//!
//! Un arrêt en douceur (`lydite stop`, l'ordre `profils/arret`) se lit à l'ouverture d'une vague, avant chaque départ
//! et avant chaque relance : plus rien ne part (6043, 7024), rien n'est tué, et ce qui est pris s'assemble. La
//! relecture et la correction d'un travail déjà fait partent encore. Une clé refusée se dit avant lui
//! (`Vague::retenir`).
//!
//! Sous un plafond de lancement (`--ceiling`, `seuil.rs`), chaque départ, relance comprise, demande sa place en tête de
//! [`Vague::depart`], la seule porte des mains. Sans place, la tentative attend qu'une autre main de la vague finisse
//! ([`Etat::Suspendue`] pour une relance), puis est refusée (7027) quand plus aucune ne court.
//!
//! Une vague de découpage, de relecture ou de correction porte de plus ses [`Liens`] : le juge de sa main, ce que
//! Kraken pose dans le bac de sa main avant qu'elle parte (le `DIFF.lydite` du relecteur), le découpage dont elle joue
//! le plan, la vague qu'elle corrige, et celle que relit son relecteur.

pub(crate) mod epreuve;

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write, stderr};
use std::iter;
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::{self, Scope};
use std::time::{Duration, Instant};

use crate::branchements::bac::{bac, chemins_sous_claude, poser, reglages_du_bac, retirer_de_force, sans_claude};
use crate::branchements::direct;
use crate::branchements::dossier::{
    Fil, arret_demande, depense_du_jour, ecrire_consigne, lire_quota, retenir_la_vague, tenir,
};
use crate::branchements::git::octets_gardes;
use crate::branchements::git::{Arbre, BORNE_EMPREINTE, Gardee, OctetsGardes, empreinte_gardee, entree_de_l_index};
use crate::branchements::git::{faire, geste, lecons_du_commit, racines};
use crate::branchements::muree::Essai;
use crate::branchements::srt::FinDuRejeu;
use crate::coeur::bail::Baux;
use crate::coeur::cles::{CleVue, masquer, masquer_le_refus, porte_une_trace, traces_de};
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::fil::{Base, Couleur, Evenement, Foi, IssueVague, LancementVague, Verdict};
use crate::coeur::fil::{Heures, Jouee, PreuveVague, SeuilVague};
use crate::coeur::fil::{Role, instant, lot, maintenant, refus_en_clair};
use crate::coeur::lecons::{self, Lecon};
use crate::coeur::plan::{Plan, Rouge, Tache, couvre, dossiers_sans_barre, hors_forme};
use crate::coeur::profil::{Fournisseur, Prix, Profil, empreinte};
use crate::coeur::protocole::{Constat, Jetons, Usage, UsageModele};
use crate::coeur::texte::en_ligne;
use crate::conduite::assemblage::{self, Assemblage, Jouees};
use crate::conduite::decoupage::chemins_de;
use crate::conduite::heures::rejouer_a_l_heure;
use crate::conduite::mener::essayer_le_conducteur;
use crate::conduite::relecture::{DIFF, FICHIER_PREUVE};
use crate::conduite::seuil;
use crate::conduite::tentative::{Echec, IMPOSSIBLE, Juge, Pris, consigne_de, contradiction, declare_rouge, tenter};

/// Ce que devient chaque tâche d'une vague, dans l'ordre du plan : l'id de sa main, `main-<vague>-<k>`, qui nomme aussi
/// son bac, et son issue.
pub(crate) type Issues = Vec<(String, Result<Pris, String>)>;

/// Ce que Kraken pose dans le bac d'une main avant qu'elle parte, une fois le bac fait : le `DIFF.lydite` du relecteur
/// (`relecture.rs`). Un refus retient la main : sa tâche est refusée, sans bail ni départ.
pub(crate) type Preparation<'a> = &'a dyn Fn(&Path) -> Result<(), Refus>;

/// Ce que le plan dit pour un fichier qu'il pose, et le contenu que Lydite en a lu : les octets du fichier de même
/// chemin sous `<fichier du plan>.files/`, tels quels, dont l'empreinte est celle du plan.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Posee {
    /// L'id de la tâche dont une ligne `place` dit ce fichier.
    pub(crate) tache: String,
    /// Le chemin du fichier, tel que le plan l'écrit : relatif à la racine du dépôt, des noms séparés par `/`.
    pub(crate) fichier: String,
    pub(crate) octets: Vec<u8>,
}

/// Ce qu'une vague de découpage, de relecture ou de correction porte de plus qu'une vague à plan ; par défaut, rien.
#[derive(Clone, Copy, Default)]
pub(crate) struct Liens<'a> {
    /// Le contenu des fichiers que le plan pose (`lire_plan`), tel que la ligne de commande l'a lu : rien pour toute
    /// vague que Lydite bâtit (correction, relance, découpage, relecteur), dont le plan ne pose aucun fichier.
    pub(crate) poses: &'a [Posee],
    /// Le juge de ses mains : celui du découpeur ou du relecteur, dont la preuve prêtée est une commande de Kraken
    /// ([`Juge`]). Sa vague, des copies, ne note pas cette commande en `verifier` : Kraken ne la rejoue pas.
    pub(crate) juge: Option<Juge<'a>>,
    /// Le découpage dont elle joue le plan : son `vague.joue` se note à son ouverture, avant tout départ.
    pub(crate) decoupage: Option<&'a str>,
    /// La vague qu'elle corrige : son `vague.correction` se note à son ouverture, avant tout départ.
    pub(crate) corrige: Option<&'a str>,
    /// La vague que relit son relecteur : son `vague.relecteur` se note à son ouverture, avant tout départ.
    pub(crate) relit: Option<&'a str>,
    /// Les heures de la base éprouvée avant une vague qui ne l'éprouve pas elle-même, celle du découpeur : son
    /// `vague.preuve` se note à son ouverture.
    pub(crate) epreuve: Option<&'a Heures>,
    /// Ce qui se pose dans le bac de chacune de ses mains avant sa première tentative ([`Preparation`]).
    pub(crate) preparation: Option<Preparation<'a>>,
    /// Le numéro de l'issue dont elle joue le plan : son `vague.issue` se note à son ouverture, après ses autres notes
    /// d'ouverture et avant tout départ.
    pub(crate) issue: Option<u64>,
    /// L'empreinte (SHA-256, 64 hexadécimaux minuscules) des octets du fichier que `--plan` a donné à cette vague : son
    /// `vague.lancement` la porte ; `None` pour toute autre vague.
    pub(crate) plan: Option<&'a str>,
    /// Vrai pour la vague de relance de la CI, qui a son propre contrôle (« n'a rien changé à la tête poussée ») :
    /// ses mains ne passent pas par `main_qui_change`.
    pub(crate) relance_ci: bool,
    /// Les leçons du commit de base de la vague dont elle est la suite (relecture, correction, relance de la CI) : elle
    /// les reçoit telles quelles et ne lit rien au commit d'où elle part, qu'un travail de mains a pu faire.
    pub(crate) lecons: Option<&'a [Lecon]>,
    /// Vrai pour se passer de l'essai à blanc du conducteur, que toute vague de [`Role::Main`] joue sous la sorte
    /// `commande`. Aucun lancement ne le pose : les essais qui ne le visent pas s'en passent.
    pub(crate) sans_essai: bool,
    /// La pause avant qu'une tâche reparte sur une coupure de l'API ; [`PAUSE`] sans elle. Les tests la mettent à zéro.
    pub(crate) pause: Option<Duration>,
}

/// Ce que rend une vague partie d'une base donnée ([`lancer_sur`]) : ce que rend [`lancer`], et de quoi la pousser.
pub(crate) struct Menee {
    /// L'id de la vague, le lot dont sont faits les ids de ses mains et de ses bacs.
    pub(crate) id: String,
    /// La branche de la vague, `None` pour des copies.
    pub(crate) branche: Option<String>,
    /// La tête de son assemblage quand la vague finit : sa base, ou sa dernière fusion notée ; `None` pour des copies.
    pub(crate) tete: Option<String>,
    /// La vague s'est arrêtée sur le refus 7012.
    pub(crate) arretee: bool,
    /// Le refus 7023 d'une clé qu'une preuve a dite : rien de la vague ne se pousse ; sinon le refus
    /// 7025 de la première main dont l'API a refusé la clé ou la connexion.
    pub(crate) cle_refusee: Option<Refus>,
    pub(crate) issues: Issues,
    /// Les leçons lues une seule fois, au commit de base de la vague ; ses suites les reçoivent par [`Liens::lecons`].
    pub(crate) lecons: Vec<Lecon>,
}

/// Ce qu'une tentative rend, tel que `tenter` le rend : le constat de la main (`None` pour une main brute, qui ne
/// déclare rien), la fin de la sortie de sa preuve (`None` si elle n'a pas tourné), et son verdict ; puis le
/// `main.rouge` que Lydite a constaté à la fin d'une tentative verte de tâche à `red` (`None` sans constat), et les
/// preuves jouées, avec leurs heures, dans l'ordre. Seule la vague note.
type Rendu = (Option<Constat>, Option<String>, Result<Pris, Echec>, Option<Evenement>, Vec<(Jouee, Heures)>);

/// Les mains qui tournent en même temps, au plus, copies de `--n` comprises ; les autres attendent leur tour, dans
/// l'ordre du plan. Une relance garde la place de la tentative qu'elle suit : elle part quand le message de celle-ci
/// est reçu, et ne compte jamais en plus.
// raccourci : quatre mains à la fois pour la mémoire d'un PC, monter vers ce que le nœud sait de sa machine
const MAINS_A_LA_FOIS: usize = 4;

/// Le plus long que la vague attend un message avant de regarder les échéances de ses baux.
const ATTENTE: Duration = Duration::from_millis(50);

/// Ce que le bail d'une main laisse en plus du délai de la main et de celui de sa preuve.
const MARGE: Duration = Duration::from_secs(60);

/// La pause d'une tâche avant qu'elle reparte sur une coupure de l'API (une seule fois par tâche). Elle se passe dans
/// le fil d'exécution de la main qui repart, pas dans la vague, et le bail de cette tentative la couvre.
const PAUSE: Duration = Duration::from_secs(60);

/// La correction du refus 7012, qui arrête la vague.
const ARRET: &str = "The wave stops: no more notes, starts or merges, and its running hands finish. Make the thread \
                     writable, or the settings that the proof names readable, then run again in a fresh wave the \
                     tasks that are not assembled.";

/// La correction du refus 7023.
const CLE_A_REVOQUER: &str = "Revoke this key at your provider, set a new one in that variable, then run the task \
                              again in a fresh wave. The task is refused without a retry: of what this attempt wrote, \
                              nothing is merged, and nothing is noted but the name of that file, if it is in one. Its \
                              sandbox stays on this machine and may hold the key; so may unused git objects of your \
                              repository.";

/// Ce que la correction d'un refus 7023 dit de plus quand une preuve a dit la clé après une fusion, dans le dossier de
/// la vague ou dans le bac d'une tâche qui en est partie.
const RIEN_NE_PART: &str = "No other hand of this wave starts, and nothing of it is pushed: a part of the key may be \
                            in a task merged before.";

/// La même, à la relance d'une CI : la tête dont elle part est déjà en ligne.
const RIEN_DE_PLUS_NE_PART: &str = "No other hand of this wave starts, and nothing more is pushed. The branch that \
                                    this wave starts from is already pushed, and its pull request may hold a part of \
                                    the key.";

/// La correction d'un arrêt demandé, pour une tâche (7024) comme pour une vague (6043).
const APRES_L_ARRET: &str = "The next launch forgets this stop. If tasks were merged, bring them into your base first, \
                             then launch what is left.";

/// La durée du bail de chaque main de la vague : le délai de la main, quatre délais de preuve (la preuve et le rouge,
/// chacun rejoué une fois s'il est tué), et une minute de marge. Une tentative conclut donc avant son échéance, qui ne
/// tombe que sur une main qui n'a rien rendu. Une tâche à plusieurs lignes `red` y ajoute ses rejeux seuls
/// ([`rejeux_du_rouge`]).
// raccourci : toute tâche reçoit le bail du rouge, même sans clé red ; monter (un bail par tâche) si une vague longue
// en souffre
pub(crate) fn duree_du_bail(profil: &Profil) -> Duration {
    profil.delai_main() + 4 * profil.delai_preuve() + MARGE
}

/// Ce que le bail d'une tâche gagne pour les rejeux du rouge, une ligne `red` à la fois : deux délais de preuve (le
/// rejeu, tué, se joue une fois de plus) par ligne, s'il y en a plusieurs ; sous `red : declared`, pour [`ESSAIS_MAX`]
/// lignes, le plus qu'une main peut en écrire. Une ligne seule ne se rejoue pas de plus : le bail de base la couvre.
fn rejeux_du_rouge(profil: &Profil, tache: &Tache) -> Duration {
    let lignes = match &tache.rouge {
        Some(Rouge::Nommes(essais)) if essais.len() > 1 => essais.len(),
        Some(Rouge::Declare) => ESSAIS_MAX,
        _ => 0,
    };
    2 * profil.delai_preuve() * u32::try_from(lignes).unwrap_or(u32::MAX)
}

/// La base d'une vague sans `--pr` : le `HEAD` du dépôt visé, en sha. Un dépôt qui n'est pas un dossier est le refus
/// 6002 ; un dépôt où git ne lit pas de commit, d'où partiraient les bacs, le refus 6003.
pub(crate) fn base_du_depot(depot: &Path) -> Result<String, Refus> {
    if !depot.is_dir() {
        return Err(Refus::new(
            Code::DepotIntrouvable,
            format!("{} is not a folder that exists", depot.display()),
            "Run Lydite from the target repository, or give it with --repo <path>.",
        ));
    }
    let base = faire(geste(depot, &["rev-parse", "--verify", "HEAD"])).map_err(|vu| {
        Refus::new(
            Code::BacImpossible,
            vu,
            "Target a git repository that has at least one commit (--repo <path>), then run again.",
        )
    })?;
    Ok(base.trim().to_string())
}

/// Ce que la base garde à chaque chemin que le plan pose, lu par git depuis la racine du dépôt visé (`racines`, son
/// premier élément : les chemins du plan lui sont relatifs, et le dépôt visé peut en être un sous-dossier), par
/// `empreinte_gardee` sur le commit `base`. Chaque dossier parent du chemin est absent ou un dossier (mode 040000) ;
/// le chemin lui-même est absent ou un fichier ordinaire, que la pose remplace. Un fichier, un lien symbolique ou un
/// sous-dépôt à la place d'un parent, un lien, un dossier, un sous-dépôt ou un fichier trop lourd au chemin, ou une
/// lecture de git qui rate sont le refus 6036, avant tout bac et tout fil ; il nomme le parent ou le chemin.
pub(crate) fn poses_posables(depot: &Path, base: &str, poses: &[Posee]) -> Result<(), Refus> {
    if poses.is_empty() {
        return Ok(());
    }
    let refus = |fichier: &str, vu: String| {
        let preuve = format!("the file `{}` that the plan places: the base commit {base}: {vu}", en_ligne(fichier));
        let correction = "Place no file where the base commit keeps a symbolic link, a submodule or a very large \
                          file, or a file in place of a parent folder (an ordinary file at the path is replaced by \
                          the placed one), or run the plan on another base.";
        Refus::new(Code::FichierPoseRefuse, preuve, correction)
    };
    let (racine, _) = racines(depot).map_err(|vu| {
        let preuve =
            format!("the files that the plan places: git does not say where the repository starts: {}", vu.preuve);
        Refus::new(Code::FichierPoseRefuse, preuve, "Target a git repository, then run again.")
    })?;
    for posee in poses {
        let chemin = posee.fichier.as_str();
        // Les dossiers parents, du plus haut au plus bas : `a`, puis `a/b` pour `a/b/c.txt`.
        for (rang, _) in chemin.match_indices('/') {
            let parent = &chemin[..rang];
            let vu = match empreinte_gardee(&racine, Arbre::Commit(base), parent, BORNE_EMPREINTE) {
                Ok(Gardee::Absent) => continue,
                Ok(Gardee::PasOrdinaire(mode)) if mode == "040000" => continue,
                Ok(Gardee::PasOrdinaire(mode)) => {
                    format!("its parent `{}` is mode {mode}, not a folder", en_ligne(parent))
                }
                Ok(Gardee::Empreinte(_) | Gardee::TropLourd) => {
                    format!("its parent `{}` is a file, not a folder", en_ligne(parent))
                }
                Err(vu) => format!("git does not say what its parent `{}` is: {}", en_ligne(parent), en_ligne(&vu)),
            };
            return Err(refus(chemin, vu));
        }
        let vu = match empreinte_gardee(&racine, Arbre::Commit(base), chemin, BORNE_EMPREINTE) {
            Ok(Gardee::Absent | Gardee::Empreinte(_)) => continue,
            Ok(Gardee::PasOrdinaire(mode)) => format!("it keeps mode {mode} there, which is not an ordinary file"),
            Ok(Gardee::TropLourd) => format!("it keeps a file of more than {BORNE_EMPREINTE} bytes there"),
            Err(vu) => format!("git does not say what it keeps there: {}", en_ligne(&vu)),
        };
        return Err(refus(chemin, vu));
    }
    Ok(())
}

/// Le refus 6024 d'une entrée de `fichiers` qui nomme un dossier de la base `base` sans son `/` final, que les
/// `fichiers` de la même tâche ne nomment pas aussi avec : `src` ne couvre aucun fichier de `src/`, et chaque
/// tentative de la tâche rougirait. Les chemins de la base se lisent par [`chemins_de`], depuis la racine du dépôt ;
/// un nom que la base n'a pas est neuf, et reste permis. Avant tout bac, à côté de [`poses_posables`] ; git ne se
/// lance que si une entrée est écrite sans `/` final.
pub(crate) fn dossiers_ecrits_en_entier(depot: &Path, base: &str, plan: &Plan) -> Result<(), Refus> {
    let mut entrees = plan.taches.iter().flat_map(|tache| tache.fichiers.iter().flatten());
    if entrees.all(|entree| entree.ends_with('/')) {
        return Ok(());
    }
    dossiers_sans_barre(plan, &chemins_de(depot, base)?)
}

/// Pose `octets` au chemin `fichier` du bac, tels quels : d'abord dans le fichier temporaire `temporaire`, hors du
/// bac ; puis `git hash-object -w --no-filters` en fait l'objet de git (sans conversion de fins de ligne ni filtre du
/// dépôt), `update-index --add --cacheinfo` l'inscrit en 100644 et `checkout-index -f` l'écrit : git n'écrit jamais à
/// travers un lien symbolique. Le temporaire est effacé dans tous les cas. Rend ce qui a raté.
fn poser_un_fichier(bac: &Path, temporaire: &Path, fichier: &str, octets: &[u8]) -> Result<(), String> {
    let pose = std::fs::write(temporaire, octets)
        .map_err(|e| format!("its bytes are not written to {}: {e}", temporaire.display()))
        .and_then(|()| {
            let mut hacher = geste(bac, &["hash-object", "-w", "--no-filters"]);
            hacher.arg(temporaire);
            let objet = faire(hacher)?;
            let inscrire = ["update-index", "--add", "--cacheinfo", &format!("100644,{},{fichier}", objet.trim())];
            faire(geste(bac, &inscrire))?;
            faire(geste(bac, &["checkout-index", "-f", "--", fichier])).map(|_| ())
        });
    if let Err(vu) = std::fs::remove_file(temporaire)
        && vu.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("lydite: cannot remove {}: {vu}", temporaire.display());
    }
    pose
}

/// [`lancer_sur`], avec les [`Liens`] de la vague : son `vague.joue` suit son `vague.assemblage` s'il nomme un
/// découpage, et le juge, s'il y en a un, rend le verdict de chaque tentative ([`tenter`]).
pub(crate) fn lancer_avec(
    depot: &Path,
    dossier: &Path,
    profil: &Profil,
    plan: &Plan,
    bail: Duration,
    base: &str,
    liens: Liens<'_>,
) -> Result<Menee, Refus> {
    // Un effort de tâche que le profil ne permet pas : le refus 6033, avant tout le reste, et rien ne part. Puis, sous
    // la sorte `commande`, un modèle de tâche sans prix : le refus 6010.
    efforts_permis(profil, plan)?;
    modeles_a_prix(profil, plan)?;
    // Les leçons du commit de base, lues par git avant toute main : une leçon fausse refuse la vague. Une suite de
    // vague reçoit celles de la vague première, et ne lit pas son commit de départ.
    let lecons = match liens.lecons {
        Some(donnees) => donnees.to_vec(),
        None => {
            // Elles citent des noms de fichiers du dépôt, donc la clé si l'un la porte.
            let cle = profil.cle_a_chercher();
            let (lecons, ordinaires) = lecons_du_commit(depot, base).map_err(|refus| masquer_le_refus(refus, cle))?;
            // Dits une fois par lancement : la vague d'un plan découpé les a déjà lus après le découpeur, qui les a
            // dits.
            if liens.decoupage.is_none()
                && let Some(dits) = lecons::ordinaires_dits(&ordinaires)
            {
                eprintln!("{}", masquer(&dits, cle));
            }
            lecons
        }
    };
    // Le dossier se crée ici, et le lancement le tient pour lui seul (6032) ; ses autres vagues le trouvent tenu.
    tenir(dossier)?;
    direct::commencer(dossier);
    // L'essai à blanc du conducteur : tout ce qui ne lance rien a déjà parlé, le dossier tenu le montre à `wait` et à
    // `stop`, et raté (6045, ou 6028 pour le mur), il n'ouvre aucune vague. Un arrêt demandé pendant qu'il dure se lit
    // juste après.
    // Un lancement n'a qu'une vague de ce rôle, la première : ses suites ont le même profil.
    let role = match (liens.relance_ci, liens.corrige, liens.juge, liens.relit) {
        (true, ..) => Role::Relance,
        (_, Some(_), ..) => Role::Correction,
        (_, _, Some(_), Some(_)) => Role::Relecteur,
        (_, _, Some(_), None) => Role::Decoupeur,
        _ => Role::Main,
    };
    let essai = match profil.commande().filter(|_| role == Role::Main && !liens.sans_essai) {
        Some(_) => Some(essayer_le_conducteur(profil, dossier)?),
        None => None,
    };
    if let Some(essai) = essai.as_ref().filter(|essai| essai.surprend()) {
        eprintln!("lydite: the conductor is tried in the wall of a hand, without a key: {essai}.");
    }
    // Un arrêt demandé (`lydite stop`) ne laisse s'ouvrir que ce qui sert le travail déjà fait : sa relecture et sa
    // correction.
    let arretable = !matches!(role, Role::Relecteur | Role::Correction);
    if arretable && arret_demande(dossier) {
        let preuve = "a stop was asked (lydite stop) before this wave opened";
        return Err(Refus::new(Code::ArretAvantLaVague, preuve, APRES_L_ARRET));
    }
    // Le genre de la vague, comme `status --json` le dit.
    let genre = match role {
        Role::Relance => "ci_retry",
        Role::Correction => "correction",
        Role::Relecteur => "review",
        Role::Decoupeur => "split",
        Role::Main if plan.preuve.is_some() => "plan",
        Role::Main => "copies",
    };
    direct::changer(dossier, |direct| direct.preparer(genre, plan.preuve.is_some()));
    // Une vague par lancement, nommée par son lot : les ids de ses mains et de ses bacs en sont faits.
    let id = lot();
    let assemblage = match &plan.preuve {
        // Une suite part d'un travail déjà payé : un reste de la preuve sur la base ne la refuse pas.
        Some(preuve) if liens.corrige.is_some() || liens.relance_ci => {
            Some(assemblage::ouvrir_une_suite(depot, dossier, profil, &id, base, preuve)?)
        }
        Some(preuve) => Some(assemblage::ouvrir(depot, dossier, profil, &id, base, preuve)?),
        None => None,
    };
    let fil = Fil::seance(dossier, "humain");
    let notes = ouverture(&id, depot, profil, plan, base, assemblage.as_ref(), liens);
    let epreuve = assemblage.as_ref().and_then(Assemblage::epreuve).or(liens.epreuve);
    let notees = notes
        .iter()
        .try_for_each(|note| fil.noter(note))
        .and_then(|()| match liens.issue {
            Some(issue) => fil.noter_issue(&IssueVague { vague: id.clone(), issue }),
            None => Ok(()),
        })
        // Le plafond du lancement, s'il en a un, sur sa première vague seulement.
        .and_then(|()| match seuil::a_noter(dossier) {
            Some(seuil::Seuil { plafond, reserve }) => {
                fil.noter_seuil(&SeuilVague { vague: id.clone(), plafond, reserve })
            }
            None => Ok(()),
        })
        // La base s'est éprouvée avant la première ligne de la vague : ses heures se notent une fois la vague au fil.
        .and_then(|()| match epreuve.cloned() {
            Some(heures) => fil.noter_preuve(&PreuveVague { vague: id.clone(), jouee: Jouee::Base, heures }),
            None => Ok(()),
        })
        .and_then(|()| {
            let version = env!("CARGO_PKG_VERSION").to_string();
            let plan = liens.plan.map(str::to_string);
            let [trouvee, essayee] = essai.map(Essai::versions).unwrap_or_default();
            fil.noter_lancement(&LancementVague { vague: id.clone(), version, plan, trouvee, essayee })
        });
    if notees.is_ok() {
        // Le processus retient sa dernière vague ouverte : sa sortie en note la fin.
        retenir_la_vague(dossier, &id);
    }
    if let Err(erreur) = notees {
        let mut refus = Refus::from(erreur);
        if let Some(Err(echec)) = assemblage.map(Assemblage::retirer) {
            refus.preuve = format!("{}\nthen {echec}", refus.preuve);
        }
        return Err(refus);
    }
    let branche = assemblage.as_ref().map(|assemblage| assemblage.branche().to_string());
    let mut vague = Vague {
        id,
        base: base.into(),
        depot,
        profil,
        plan,
        duree: bail,
        fil,
        assemblage,
        juge: liens.juge,
        lecons,
        corrige: liens.corrige.is_some() || liens.relance_ci,
        role,
        arretable,
        ids_au_direct: plan.preuve.is_some() && liens.decoupage.is_none(),
        preparation: liens.preparation,
        poses: liens.poses,
        baux: Baux::new(),
        rangs: (0..).zip(&plan.taches).map(|(rang, tache)| (tache.id.as_str(), rang)).collect(),
        taches: plan.taches.iter().map(|_| Etat::Attente).collect(),
        pause: liens.pause.unwrap_or(PAUSE),
        coupures: plan.taches.iter().map(|_| 0).collect(),
        precedentes: plan.taches.iter().map(|_| None).collect(),
        en_vol: Vec::new(),
        arret: None,
        cle_refusee: Arc::default(),
        cle_dite: None,
    };
    direct::changer(dossier, |direct| direct.ouvrir(&vague.id));
    let issues = thread::scope(|s| vague.mener(s));
    direct::changer(dossier, |direct| direct.hors_vague(direct::PREPARE));
    let tete = vague.assemblage.as_ref().map(|assemblage| assemblage.tete().to_string());
    let cle_refusee = vague.cle_dite.or_else(|| vague.cle_refusee.get().cloned());
    let arretee = vague.arret.is_some();
    Ok(Menee { id: vague.id, branche, tete, arretee, cle_refusee, issues, lecons: vague.lecons })
}

/// Chaque `effort` de tâche du plan est un effort que le profil permet (`efforts_permis`) ; sinon le refus 6033, qui
/// nomme la première tâche et son effort. Une main de la sorte `commande` n'a pas d'effort, réglage de Claude Code
/// qu'elle ignorerait en silence, et n'a pas la clé `efforts_permis` : son refus, le même 6033, le dit sans parler de
/// cette clé.
fn efforts_permis(profil: &Profil, plan: &Plan) -> Result<(), Refus> {
    for tache in &plan.taches {
        let Some(effort) = tache.effort.as_deref().filter(|effort| !profil.permet_l_effort(effort)) else { continue };
        if let Some(nom) = profil.commande() {
            return Err(Refus::new(
                Code::EffortNonPermis,
                format!(
                    "task {} asks for effort {effort}, and the profile {nom} is of the kind `commande`, whose hands \
                     have no effort",
                    tache.id
                ),
                "Remove the `effort` line from the plan: an effort is a setting of Claude Code.",
            ));
        }
        return Err(Refus::new(
            Code::EffortNonPermis,
            format!("task {} asks for effort {effort}, which the profile's `efforts_permis` does not allow", tache.id),
            "Choose, in the plan, on the `effort` line, an effort that the profile allows, or widen `efforts_permis` \
             in the profile and accept it again: lydite accept <profile>.",
        ));
    }
    Ok(())
}

/// Sous la sorte `commande`, chaque modèle que nomme une tâche du plan (`modele`, `relance`) a son prix au profil,
/// qu'un quota soit posé ou non : sans prix, ni le plafond que la main se tient ni le quota ne compteraient rien. Sinon
/// le refus 6010, celui d'un modèle du profil sans prix, qui nomme la première tâche, sa clé et le modèle. Un modèle
/// que le profil nomme a le sien dès la lecture (`profil::lire`). Un profil Claude Code n'est pas jugé ici : sans
/// `api`, il n'a pas de `prix` à donner ; avec `api`, le quota le juge au départ ([`Vague::sous_le_quota`]).
fn modeles_a_prix(profil: &Profil, plan: &Plan) -> Result<(), Refus> {
    let Some(nom) = profil.commande() else { return Ok(()) };
    for tache in &plan.taches {
        for (cle, modele) in [("modele", &tache.modele), ("relance", &tache.relance)] {
            let Some(modele) = modele.as_deref().filter(|modele| profil.prix(modele).is_none()) else { continue };
            return Err(Refus::new(
                Code::ProfilIncomplet,
                format!(
                    "task {} names the model {modele} (`{cle}`), and the profile {nom} has no price for it in `prix`",
                    tache.id
                ),
                format!(
                    "Add `{modele} <input> <output>`, in dollars per million tokens, to the `prix` line of the \
                     profile {nom}, then accept it: lydite accept {nom}. Or name, in the plan, a model that has a \
                     price there."
                ),
            ));
        }
    }
    Ok(())
}

/// Le quota du jour n'est pas atteint : la dépense estimée du jour UTC ([`depense_du_jour`]) reste sous `quota`. Sinon,
/// ou si le fil ne se lit pas, le refus 6030, ou celui du fil.
fn jour_sous_le_quota(kraken: &Path, quota: u64) -> Result<(), Refus> {
    let jour = &instant(maintenant())[..10];
    let depense = depense_du_jour(kraken, jour)?;
    if depense < quota {
        return Ok(());
    }
    let dollars = |micro_dollars: u64| format!("{}.{:06}", micro_dollars / 1_000_000, micro_dollars % 1_000_000);
    let preuve = format!(
        "the estimated spend of {jour} (UTC), {} $, reaches the day's quota, {} $",
        dollars(depense),
        dollars(quota)
    );
    let correction = "No hand starts before tomorrow (UTC): the running hands finish. Raise the quota in \
                      profils/quota, or remove the file, if the human decides to spend more.";
    Err(Refus::new(Code::Quota, preuve, correction))
}

/// Ce que la vague de `plan` refuserait sous la sorte `commande` avant sa première main, et qui se juge sans rien
/// lancer : un effort (6033), un modèle sans prix (6010), un quota du jour illisible ou déjà atteint (6030). `mener` le
/// demande avant toute forge. Un profil Claude Code n'est pas jugé ici : [`lancer_avec`] le juge à sa place.
pub(crate) fn refuser_d_avance(profil: &Profil, kraken: &Path, plan: &Plan) -> Result<(), Refus> {
    if profil.commande().is_none() {
        return Ok(());
    }
    efforts_permis(profil, plan)?;
    modeles_a_prix(profil, plan)?;
    lire_quota(kraken)?.map_or(Ok(()), |quota| jour_sous_le_quota(kraken, quota))
}

/// Les notes qui ouvrent la vague : `vague.ouverte`, puis, pour un plan, `vague.assemblage`, son `vague.joue` s'il joue
/// le plan d'un découpage, son `vague.correction` s'il corrige une vague, et, par tâche, un `vague.tache` suivi de son
/// `vague.fiche`, avant tout départ. Son `vague.relecteur`, si son relecteur relit une vague, suit l'assemblage d'un
/// plan, ou l'ouverture de copies. Son `vague.rapport`, si son plan a `report`, vient en dernier. Des copies portent
/// dans `verifier` leur preuve commune, sauf celles d'un juge, dont la commande prêtée n'est pas rejouée ; un plan,
/// `null`.
fn ouverture(
    vague: &str,
    depot: &Path,
    profil: &Profil,
    plan: &Plan,
    base: &str,
    assemblage: Option<&Assemblage<'_>>,
    liens: Liens<'_>,
) -> Vec<Evenement> {
    let verifier = match (&plan.preuve, liens.juge) {
        (None, None) => plan.taches.first().and_then(|tache| tache.preuve.clone()),
        _ => None,
    };
    let mut notes = vec![Evenement::Vague {
        vague: vague.into(),
        n: plan.taches.len(),
        depot: depot.to_string_lossy().into_owned(),
        verifier,
        objectif: plan.objectif.clone(),
    }];
    let relit = |relue: &str| Evenement::Relecteur { vague: vague.into(), relue: relue.into() };
    if let (Some(assemblage), Some(preuve)) = (assemblage, &plan.preuve) {
        let branche = assemblage.branche().into();
        notes.push(Evenement::Assemblage { vague: vague.into(), branche, base: base.into(), preuve: preuve.clone() });
        let joue = |decoupage: &str| Evenement::Joue { vague: vague.into(), decoupage: decoupage.into() };
        notes.extend(liens.decoupage.map(joue));
        let corrige = |corrigee: &str| Evenement::Correction { vague: vague.into(), corrige: corrigee.into() };
        notes.extend(liens.corrige.map(corrige));
        notes.extend(liens.relit.map(relit));
        for (main, tache) in (1..).zip(&plan.taches) {
            notes.push(Evenement::Tache {
                vague: vague.into(),
                main,
                id: tache.id.clone(),
                depend: tache.depend.clone(),
                preuve: tache.preuve.clone().unwrap_or_else(|| preuve.clone()),
                objectif: tache.objectif.clone(),
            });
            notes.push(fiche(vague, main, tache, &profil_de(profil, tache)));
        }
    } else {
        notes.extend(liens.relit.map(relit));
    }
    // Un plan né d'un rapport le dit à son tour, après les autres notes d'ouverture et avant tout départ de main.
    if let Some((scan, constat)) = &plan.rapport {
        notes.push(Evenement::Rapport { vague: vague.into(), scan: scan.clone(), constat: constat.clone() });
    }
    notes
}

/// La `vague.fiche` de la tâche `tache`, que joue la main `main` sous `profil`, le profil de la tâche ([`profil_de`]).
fn fiche(vague: &str, main: usize, tache: &Tache, profil: &Profil) -> Evenement {
    let texte = |valeur: Option<&str>| valeur.map(str::to_string);
    Evenement::Fiche {
        vague: vague.into(),
        main,
        modele: texte(profil.modele()),
        relance: texte(profil.relance()),
        effort: texte(profil.effort()),
        effort_relance: texte(profil.effort_relance()),
        fichiers: tache.fichiers.clone(),
        critique: tache.critique,
        rouge: tache.rouge.clone(),
        empreintes: tache.empreintes.iter().map(|(fichier, empreinte)| format!("{fichier} {empreinte}")).collect(),
        proteges: profil.proteges().to_vec(),
    }
}

/// Le profil d'une tâche : celui de la vague aux modèles de la tâche (`Profil::avec_modeles`), puis, si elle donne
/// un `effort`, à cet effort pour ses deux tentatives (`Profil::avec_efforts`), à la place des clés `effort` et
/// `effort_relance` du profil. Sans `effort`, ceux du profil restent, ceux de son rôle compris.
fn profil_de(profil: &Profil, tache: &Tache) -> Profil {
    let profil = profil.avec_modeles(tache.modele.as_deref(), tache.relance.as_deref());
    match tache.effort.as_deref() {
        Some(effort) => profil.avec_efforts(Some(effort), Some(effort)),
        None => profil,
    }
}

/// Joue la main et rend ce qu'elle rend ; une main qui panique rend une fin rouge qui le dit. La panique ne fait pas
/// tomber la vague, et le message de la main arrive quand même.
fn en_message(main: impl FnOnce() -> Rendu) -> Rendu {
    panic::catch_unwind(AssertUnwindSafe(main)).unwrap_or_else(|panique| {
        let quoi = panique
            .downcast_ref::<&str>()
            .map(|quoi| (*quoi).to_string())
            .or_else(|| panique.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "no message".into());
        (None, None, Err(Echec::Erreur(format!("the hand panicked: {quoi}"))), None, Vec::new())
    })
}

/// Le refus dit en clair, le texte que `lydite etat` tire de sa note `vague.refus`.
fn en_clair(refus: &Refus) -> String {
    refus_en_clair(refus.code.numero(), refus.code.regle(), &refus.preuve, &refus.correction)
}

/// Le refus dit comme l'erreur d'une tentative qu'il rougit : son code et sa règle, puis sa preuve, puis sa correction,
/// chacune sur sa ligne. C'est ce que la relance reçoit en contexte. Elle ne commence pas par `refused (`, le début du
/// refus d'une tâche (`en_clair`) : une tâche classée sur cette erreur reste une classée, au fil comme à l'écran. Le
/// juge du découpeur rend ainsi ses refus.
pub(crate) fn en_erreur(refus: &Refus) -> String {
    format!("{} : {}\n{}\n{}", refus.code, refus.code.regle(), refus.preuve, refus.correction)
}

/// Le travail pris d'une tâche qui a des `fichiers` n'est pris que si sa main n'a changé que ces chemins ; sinon sa
/// tentative est rouge (7013), et son erreur dit les chemins en trop et la règle, que la relance reçoit. Un git qui ne
/// dit pas ce que la main a changé la rougit de même (7009) : rien ne prouve alors qu'elle est restée dans ses
/// fichiers. Une tâche sans `fichiers` n'est bornée que par les chemins protégés, du profil (`proteges`) ou
/// d'office : l'un d'eux changé, `fichiers` ou non, rougit la tentative (7018), avant le jugement des
/// `fichiers`.
fn dans_ses_fichiers(bac: &Path, depart: &str, tache: &Tache, proteges: &[String], pris: Pris) -> Result<Pris, String> {
    assemblage::proteges_tenus(bac, depart, &tache.id, proteges).map_err(|refus| en_erreur(&refus))?;
    let Some(fichiers) = &tache.fichiers else { return Ok(pris) };
    assemblage::fichiers_tenus(bac, depart, &tache.id, fichiers, proteges)
        .map(|()| pris)
        .map_err(|refus| en_erreur(&refus))
}

/// Le rouge d'une main qui n'a rien changé que git voie : ce que sa relance reçoit. Il dit que git ignore ce qu'il
/// ignore, pour une main qui n'aurait écrit que dans `dist/`.
const RIEN_VU_PAR_GIT: &str = "the hand changed nothing that git sees (a file that git ignores does not count)";

/// Une main de tâche (de plan, ou de copie sous une preuve) qui n'a changé aucun chemin que git voie depuis `depart`
/// n'a rien fait : sa tentative est rouge, et son erreur le dit, que la relance reçoit. De même un changement qu'une
/// marque de l'index cache à git (7026), qu'elle ait ou non changé autre chose. Un git qui ne dit pas ce
/// qu'elle a changé ne la rougit pas ici : son refus 7009 reste celui d'aujourd'hui. Une copie sans preuve n'est pas
/// jugée ainsi : la main seule a parlé, et sa prise est dite déclarée.
///
/// Elle se juge deux fois : avant la mise en forme et la preuve (`main_qui_change_avant_la_preuve`, que `tenter`
/// reçoit), et après elles, sur ce qui reste dans le bac.
// raccourci : la main joue souvent sa preuve elle-même, et ce qu'elle écrit, si git ne l'ignore pas, compte comme
// changé quand Lydite n'a pas vu d'abord cette preuve n'y rien laisser (6022) : des copies, la preuve propre d'une
// tâche, ou une tâche qui part du travail d'une autre ; monter vers cette preuve jouée une fois sur son départ si un
// vert faux s'en montre
fn main_qui_change(bac: &Path, depart: &str, proteges: &[String]) -> Result<(), String> {
    match assemblage::chemins_changes(bac, depart, proteges) {
        Ok(chemins) if chemins.is_empty() => Err(RIEN_VU_PAR_GIT.to_string()),
        Ok(_) => Ok(()),
        Err(refus) if refus.code == Code::ChangementCache => Err(en_erreur(&refus)),
        // Le refus 7009 vient plus loin, à l'assemblage : ici, la main n'est pas jugée sur ce que git ne dit pas.
        Err(_) => Ok(()),
    }
}

/// Cette `erreur` d'une tentative, suivie du refus de ce qu'une marque de l'index cache à git dans son bac
/// (`rien_de_cache`), s'il y en a un et si elle ne le dit pas déjà. `juge` : la main est le découpeur ou le relecteur.
fn avec_ce_qui_est_cache(bac: &Path, juge: bool, erreur: String) -> String {
    let correction = if juge { assemblage::CACHE_JUGE } else { assemblage::CACHE };
    match assemblage::rien_de_cache(bac, correction) {
        Err(refus) if refus.code == Code::ChangementCache && !erreur.contains(&refus.preuve) => {
            format!("{erreur}\n\n{}", en_erreur(&refus))
        }
        _ => erreur,
    }
}

/// [`main_qui_change`] au premier de ses deux moments, avant la mise en forme et la preuve. D'un bac où git ne voit
/// rien, et dont rien ne lui est caché, l'erreur d'une épingle (`epingles_tenues`) passe d'abord, s'il y en a une :
/// elle en dit la cause, et la tentative rougit de la même erreur qu'après la preuve. Le même ordre que le jugement
/// d'après : l'épingle, puis le changement.
fn main_qui_change_avant_la_preuve(
    bac: &Path,
    depart: &str,
    id: &str,
    epingles: &[assemblage::Epingle<'_>],
    proteges: &[String],
) -> Result<(), String> {
    main_qui_change(bac, depart, proteges).map_err(|vu| match vu.as_str() {
        RIEN_VU_PAR_GIT => assemblage::epingles_tenues(bac, depart, id, epingles, proteges).err().unwrap_or(vu),
        _ => vu,
    })
}

/// Chaque texte que le plan exige (`exact`) paraît, octet pour octet, dans son fichier tel que git le garde : le
/// fichier s'ajoute d'abord à l'index du bac, comme le gel le ferait (`assemblage::ajouter_a_l_index`), puis le texte
/// se cherche dans les octets que l'index garde (`git::octets_gardes`, bornés par `BORNE_EMPREINTE`), jamais dans le
/// fichier du bac. Sinon la tentative est rouge, et son erreur nomme le fichier et le texte, que la relance reçoit. Un
/// fichier absent ne le contient pas. Un fichier du bac que git n'ajoute pas, ou n'en garde pas un fichier ordinaire,
/// ou trop lourd, en dit la cause entre parenthèses après son nom ; un git qui échoue à le lire est une erreur de même.
fn textes_exacts(bac: &Path, tache: &Tache, pris: Pris) -> Result<Pris, String> {
    for (fichier, texte) in &tache.exacts {
        let manque =
            |cause: String| format!("the text that the plan requires is missing from {fichier}{cause}: {texte}");
        if let Err(vu) = assemblage::ajouter_a_l_index(bac, fichier) {
            // Un chemin que le bac n'a pas : git n'a rien à ajouter, et le fichier manque, sans autre cause.
            let cause = if std::fs::symlink_metadata(bac.join(fichier)).is_ok() {
                format!(" (git does not add it: {})", en_ligne(&vu))
            } else {
                String::new()
            };
            return Err(manque(cause));
        }
        let octets = match octets_gardes(bac, Arbre::Index, fichier, BORNE_EMPREINTE) {
            Ok(OctetsGardes::Octets(octets)) => octets,
            Ok(OctetsGardes::Absent) => return Err(manque(String::new())),
            Ok(OctetsGardes::PasOrdinaire(mode)) => {
                return Err(manque(format!(" (it is not an ordinary file for git (mode {mode}))")));
            }
            Ok(OctetsGardes::TropLourd) => {
                return Err(manque(format!(" (git keeps a file of more than {BORNE_EMPREINTE} bytes)")));
            }
            Err(vu) => {
                return Err(format!(
                    "git does not say what it keeps of {fichier}, where the plan requires a text: {}",
                    en_ligne(&vu)
                ));
            }
        };
        let aiguille = texte.as_bytes();
        if !octets.windows(aiguille.len().max(1)).any(|fenetre| fenetre == aiguille) {
            return Err(manque(String::new()));
        }
    }
    Ok(pris)
}

/// Un fichier que la main a changé se lit par morceaux de cette taille, en octets : un gros fichier ne tient pas en
/// mémoire.
const MORCEAU: u64 = 1 << 20;

/// Ce que rend `flux` porte une de ces `traces`, même à cheval sur deux morceaux.
fn flux_porte_une_trace(mut flux: impl Read, traces: &[Vec<u8>]) -> io::Result<bool> {
    let garde = traces.iter().map(Vec::len).max().unwrap_or_default();
    let mut vu = Vec::new();
    while flux.by_ref().take(MORCEAU).read_to_end(&mut vu)? > 0 {
        if porte_une_trace(&vu, traces) {
            return Ok(true);
        }
        vu.drain(..vu.len().saturating_sub(garde));
    }
    Ok(false)
}

/// Où une de ces `traces` paraît dans ce qui a changé dans le bac, parti de `depart`, et que le gel prendrait ou qu'une
/// marque de l'index lui cache ([`assemblage::chemins_lus`]), ou dont un refus dirait le nom
/// ([`chemins_sous_claude`]) : le nom d'un fichier, que le lieu ne redit pas, puis ce que porte un de ces premiers
/// fichiers, que le lieu nomme. `None` si nulle part. De ces premiers, ni ce qui n'est plus là, ni les fichiers que
/// Lydite a posés lui-même (`poses`), ne se cherchent : ôter la clé d'un dépôt est un travail honnête. L'histoire des
/// commits de la main n'est pas lue, et la fusion la prend : le mur ferme donc le git commun en écriture, et un bac
/// dont la tête n'est plus `depart` est une erreur. Un git qui ne dit pas ce qui a changé, ou un fichier qui ne se lit
/// pas, en est une aussi : rien ne montre alors que la clé n'y est pas.
fn trace_dans_le_bac(
    bac: &Path,
    depart: &str,
    proteges: &[String],
    poses: &[&str],
    traces: &[Vec<u8>],
) -> Result<Option<String>, String> {
    let mut changes = assemblage::chemins_lus(bac, depart, proteges).map_err(|refus| en_erreur(&refus))?;
    // Un refus 7006 dirait tous ces noms, même effacés du disque : ils se cherchent avant le tri qui suit.
    let sous_claude = chemins_sous_claude(bac, depart).map_err(|refus| en_erreur(&refus))?;
    changes.retain(|chemin| {
        let absent = |vu: io::Error| matches!(vu.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory);
        // Un nom hors de l'UTF-8 se lit de git avec pertes, et ne se rouvre pas : il n'est pas effacé pour autant.
        let efface =
            !chemin.contains(char::REPLACEMENT_CHARACTER) && fs::symlink_metadata(bac.join(chemin)).is_err_and(absent);
        !efface && !poses.contains(&chemin.as_str())
    });
    if changes.iter().chain(&sous_claude).any(|chemin| porte_une_trace(chemin.as_bytes(), traces)) {
        return Ok(Some("the name of a file changed in its sandbox".to_string()));
    }
    for chemin in changes {
        let ici = bac.join(&chemin);
        let porte = match fs::symlink_metadata(&ici) {
            Ok(vu) if vu.is_file() => fs::File::open(&ici).and_then(|fichier| flux_porte_une_trace(fichier, traces)),
            // D'un lien, git garde la cible, qui ne se suit pas.
            Ok(vu) if vu.is_symlink() => {
                fs::read_link(&ici).map(|cible| porte_une_trace(cible.as_os_str().as_encoded_bytes(), traces))
            }
            // Un dépôt imbriqué : le gel n'en garde que le numéro d'un commit.
            Ok(_) => Ok(false),
            Err(vu) => Err(vu),
        };
        let nom = en_ligne(&chemin);
        if porte.map_err(|vu| format!("the file {nom}, which the hand changed, cannot be read: {vu}"))? {
            return Ok(Some(format!("the file {nom}, changed in its sandbox")));
        }
    }
    // En dernier : ce qu'un refus dirait du bac se cherche même alors.
    let tete = faire(geste(bac, &["rev-parse", "HEAD"]))?;
    if tete.trim() != depart {
        return Err(format!("the sandbox is on the commit {}, and the hand left from {depart}", en_ligne(tete.trim())));
    }
    Ok(None)
}

/// Ce que le constat du rouge d'une tentative prend de sa vague et de son bac.
struct Constatation<'a> {
    profil: &'a Profil,
    /// Le dépôt visé, où se pose le bac du rouge.
    depot: &'a Path,
    /// Le dossier de Lydite, où vivent les bacs.
    dossier: &'a Path,
    /// L'id de la main, `main-<vague>-<k>`, que le nom du bac du rouge reprend.
    main: &'a str,
    tentative: usize,
    /// Le bac de la main, parti de `depart`.
    bac: &'a Path,
    depart: &'a str,
    tache: &'a Tache,
    /// La preuve de la tâche, que le rouge rejoue.
    commande: &'a str,
    /// Le journal de la sortie du rejeu sur la base.
    journal: &'a Path,
}

/// Le plus de lignes `RED:` qu'une main écrit : chacune se rejoue seule, et le bail les compte ([`depart`]).
const ESSAIS_MAX: usize = 10;

/// Les essais d'une tâche à `red`, dans l'ordre, chacun avec ses fichiers (le test, puis ce qu'il lit) : ceux du plan,
/// ou ceux que la main nomme dans sa `reponse` (une ligne `RED:` par essai, voir [`declare_rouge`]). Une ligne `RED:`
/// se lit comme une ligne `red` : ses fichiers se coupent aux blancs, sauf si elle est, entière, un fichier que la
/// main a changé. Sans aucune ligne `RED:`, ou à plus de [`ESSAIS_MAX`], la tentative rougit ; un fichier déclaré qui
/// n'a pas la forme d'un chemin de `fichiers` ([`hors_forme`]), que les `fichiers` de la tâche ne couvrent pas, ou que
/// la main n'a pas changé depuis le départ ([`assemblage::chemins_changes`]), la rougit, en le nommant. De même un
/// essai, le premier fichier de sa ligne, nommé deux fois, ou un fichier deux fois sur sa ligne ; un fichier que
/// plusieurs essais lisent se nomme sur la ligne de chacun, comme au plan.
fn essais_du_test(jeu: &Constatation<'_>, rouge: &Rouge, reponse: &str) -> Result<Vec<Vec<String>>, String> {
    let declares = match rouge {
        Rouge::Nommes(essais) => {
            return Ok(essais.iter().map(|essai| essai.split(' ').map(str::to_string).collect()).collect());
        }
        Rouge::Declare => declare_rouge(reponse),
    };
    if declares.is_empty() {
        return Err("the plan asks red first, and the hand named no test file (`RED: <file>`)".to_string());
    }
    if declares.len() > ESSAIS_MAX {
        return Err(format!(
            "the hand named {} test lines (`RED: <file>`), and {ESSAIS_MAX} is the most",
            declares.len()
        ));
    }
    let changes = assemblage::chemins_changes(jeu.bac, jeu.depart, jeu.profil.proteges()).map_err(|refus| {
        format!("git does not say what the hand changed, to check its test files: {}", refus.preuve)
    })?;
    let mut essais: Vec<Vec<String>> = Vec::new();
    for ligne in declares {
        let fichiers: Vec<&str> = if changes.iter().any(|change| change == ligne) || ligne.is_empty() {
            vec![ligne]
        } else {
            ligne.split_whitespace().collect()
        };
        let mut essai: Vec<String> = Vec::new();
        for fichier in fichiers {
            let nom = en_ligne(fichier);
            if hors_forme(fichier).is_some() {
                return Err(format!(
                    "the test file {nom} that the hand names (`RED: <file>`) is not a file path as `fichiers` writes it"
                ));
            }
            let couvert =
                jeu.tache.fichiers.as_ref().is_none_or(|fichiers| fichiers.iter().any(|e| couvre(e, fichier)));
            if !couvert {
                return Err(format!(
                    "the test file {nom} that the hand names (`RED: <file>`) is outside the `fichiers` of the task"
                ));
            }
            if !changes.iter().any(|change| change == fichier) {
                return Err(format!(
                    "the test file {nom} that the hand names (`RED: <file>`) is not a file that the hand changed"
                ));
            }
            let essai_d_avant =
                |vu: &Vec<String>| vu[0] == fichier || (essai.is_empty() && vu.iter().any(|v| v == fichier));
            if essai.iter().any(|vu| vu == fichier) || essais.iter().any(essai_d_avant) {
                return Err(format!(
                    "the test file {nom} that the hand names (`RED: <file>`) is named twice: name a test on one line \
                     only, and a file that several tests read once on each of their lines"
                ));
            }
            essai.push(fichier.to_string());
        }
        essais.push(essai);
    }
    Ok(essais)
}

/// Un fichier d'essai tel que git le garde dans l'index du bac de la main : son chemin, son mode, son objet et son
/// empreinte.
type Entree = (String, String, String, String);

/// Un rejeu du rouge : la fin de sa sortie, son issue, et sa fin.
type RejeuDuRouge = (Option<String>, Result<(), String>, FinDuRejeu);

/// Ce que dit un rejeu du rouge qui a fini de lui-même, rouge ou vert.
enum Vu {
    /// Rouge : la fin de sa sortie.
    Rouge(String),
    Verte,
}

/// Lit la fin d'un rejeu du rouge fait sur la base plus ces seuls fichiers (`noms`, déjà en clair) : rouge ou verte, ou
/// une erreur, dite en anglais, que la relance reçoit : un rejeu qui n'a pas fini rouge de lui-même (délai, preuve
/// tuée, rejeu impossible), ou que la coquille n'a pas pu lancer (code 126 ou 127), n'est pas le rouge d'un test. Avec
/// `seule`, le rejeu est celui d'une ligne parmi plusieurs : le programme absent peut être l'essai d'une autre, qu'une
/// preuve comme `sh a.sh && sh b.sh` lance aussi.
fn lire_le_rejeu(noms: &str, seule: bool, (verif, rejeu, fin): RejeuDuRouge) -> Result<Vu, String> {
    match fin {
        FinDuRejeu::Rouge => Ok(Vu::Rouge(verif.unwrap_or_default())),
        FinDuRejeu::Verte => Ok(Vu::Verte),
        FinDuRejeu::Introuvable(code) => Err(format!(
            "red first: the proof replayed on the base plus only {noms} ended with code {code}, which a shell gives \
             when it cannot run a program (it is missing, or not executable), and that is not the red of a test. If \
             this program is what the task adds, make the test itself fail, with `|| exit 1` for example{}: {}",
            if seule { "; if it is the test of another line, name both tests on one line" } else { "" },
            rejeu.err().unwrap_or_default()
        )),
        FinDuRejeu::Delai | FinDuRejeu::Tuee(_) | FinDuRejeu::Autre => Err(format!(
            "red first: the proof replayed on the base plus only {noms} did not end red by itself, which is not the \
             red of a test: {}",
            rejeu.err().unwrap_or_default()
        )),
    }
}

/// Ce qu'un test qui passe sur la base dit de lui, que la relance reçoit.
const NE_ROUGIT_PAS: &str = "this test does not fail there (a test in the file of the fix, or in a file that the base \
                             does not compile or collect, cannot fail on the base)";

/// Constate le rouge d'une tentative verte de tâche à `red` : la preuve de la tâche, rejouée sur la base plus les seuls
/// fichiers des essais, finit rouge. Pour chaque fichier : `git add` dans le bac de la main
/// ([`assemblage::ajouter_a_l_index`]), son entrée de l'index (un mode 100644 ou 100755), son empreinte. Puis un bac
/// neuf, `<main>-rouge-<tentative>`, posé détaché sur `depart`, où chaque fichier entre par
/// `git update-index --add --cacheinfo` et `git checkout-index -f` : seuls les octets que git garde du bac de la
/// main. La preuve s'y rejoue ([`rejouer_a_l_heure`], le même mur et le même délai) avec les fichiers de toutes les
/// lignes, et doit rougir : deux essais peuvent rougir seuls et passer ensemble. S'il y a plus d'une ligne, elle se
/// rejoue ensuite avec les fichiers de chacune seule, dans un bac neuf chaque fois, `<main>-rouge-<tentative>-<rang>`,
/// et chacune doit rougir. Chaque bac du rouge se retire de force, que le rejeu ait réussi ou non ; un retrait raté se
/// dit sur la sortie d'erreur et ne change pas le verdict.
///
/// Rend les `<fichier> <empreinte>` de tous les essais et la fin de la sortie du premier rejeu, précédée, à plusieurs
/// lignes, d'une ligne de Lydite : `each test fails alone too: a; b, c`. Toute autre issue est une erreur, dite en
/// anglais, que la relance reçoit : un test qui passe sur la base (`FinDuRejeu::Verte`), les lignes qui passent seules
/// étant toutes nommées, ou un rejeu qui n'a pas fini rouge de lui-même (délai, preuve tuée, rejeu impossible, code 126
/// ou 127), qui n'est pas le rouge d'un test. `heures` reçoit celles de chaque rejeu, dans l'ordre, quelle que soit
/// l'issue ; il reste tel quel si rien ne s'est rejoué. De même `vue`, où un rejeu a montré la clé du fournisseur : la
/// sortie de plusieurs se jette.
// raccourci : un essai qui rougit seul parce qu'un fichier que sa ligne tait lui manque compte comme un rouge, et un
// fichier nommé sur plusieurs lignes qui fait rougir la preuve à lui seul fait rougir chacune, quoi que montre son
// essai ; monter (comparer la sortie rouge à celle du rejeu avec tous les fichiers) si un tel rouge se voit
fn constater_le_rouge(
    jeu: &Constatation<'_>,
    rouge: &Rouge,
    reponse: &str,
    heures: &mut Vec<Heures>,
    vue: &mut CleVue,
) -> Result<(Vec<String>, String), String> {
    let essais = essais_du_test(jeu, rouge, reponse)?;
    // Chaque fichier une fois : plusieurs essais peuvent lire le même.
    let mut tous: Vec<String> = Vec::new();
    for fichier in essais.iter().flatten() {
        if !tous.contains(fichier) {
            tous.push(fichier.clone());
        }
    }
    let mut entrees: Vec<Entree> = Vec::new();
    for fichier in &tous {
        let nom = en_ligne(fichier);
        assemblage::ajouter_a_l_index(jeu.bac, fichier)
            .map_err(|vu| format!("red first: the test file {nom} is not added by git: {}", en_ligne(&vu)))?;
        let entree = entree_de_l_index(jeu.bac, fichier).map_err(|vu| {
            format!("red first: git does not say what it stores of the test file {nom}: {}", en_ligne(&vu))
        })?;
        let Some((mode, objet)) = entree else {
            return Err(format!("red first: git keeps no entry for the test file {nom}"));
        };
        if mode != "100644" && mode != "100755" {
            return Err(format!("red first: the test file {nom} is not an ordinary file for git (mode {mode})"));
        }
        let empreinte = match empreinte_gardee(jeu.bac, Arbre::Index, fichier, BORNE_EMPREINTE) {
            Ok(Gardee::Empreinte(empreinte)) => empreinte,
            Ok(Gardee::TropLourd) => {
                return Err(format!("red first: the test file {nom} is larger than {BORNE_EMPREINTE} bytes"));
            }
            Ok(Gardee::Absent | Gardee::PasOrdinaire(_)) => {
                return Err(format!("red first: git keeps no ordinary file at the test file {nom}"));
            }
            Err(vu) => {
                return Err(format!(
                    "red first: git does not say what it stores of the test file {nom}: {}",
                    en_ligne(&vu)
                ));
            }
        };
        entrees.push((fichier.clone(), mode, objet, empreinte));
    }
    // Les entrées d'un essai, dans l'ordre de ses fichiers, et ses noms en clair.
    let de = |fichiers: &[String]| -> Vec<&Entree> {
        fichiers.iter().filter_map(|fichier| entrees.iter().find(|(vu, ..)| vu == fichier)).collect()
    };
    let nommes = |fichiers: &[String]| fichiers.iter().map(|fichier| en_ligne(fichier)).collect::<Vec<_>>().join(", ");
    let premier = rejouer_le_rouge(jeu, &format!("{}-rouge-{}", jeu.main, jeu.tentative), &de(&tous), heures, vue)?;
    let Vu::Rouge(verif) = lire_le_rejeu(&nommes(&tous), false, premier)? else {
        return Err(format!("red first: the proof passes on the base plus only {}: {NE_ROUGIT_PAS}", nommes(&tous)));
    };
    let mut dites = String::new();
    if essais.len() > 1 {
        // Chaque ligne seule, dans un bac neuf dont le nom porte son rang : celles qui passent sont toutes nommées.
        let mut passent = Vec::new();
        for (rang, essai) in essais.iter().enumerate() {
            let bac = format!("{}-rouge-{}-{}", jeu.main, jeu.tentative, rang + 1);
            let seul = rejouer_le_rouge(jeu, &bac, &de(essai), heures, vue)?;
            if let Vu::Verte = lire_le_rejeu(&nommes(essai), true, seul)? {
                passent.push(format!("only {}", nommes(essai)));
            }
        }
        if !passent.is_empty() {
            return Err(format!(
                "red first: the proof passes on the base plus {}: {NE_ROUGIT_PAS}. Each test must fail there alone: \
                 name what a test reads after it, on the same line, even when another test reads it too",
                passent.join(", or ")
            ));
        }
        let lignes: Vec<String> = essais.iter().map(|essai| nommes(essai)).collect();
        dites = format!("each test fails alone too: {}\n", lignes.join("; "));
    }
    let fichiers = entrees.into_iter().map(|(fichier, _, _, empreinte)| format!("{fichier} {empreinte}"));
    Ok((fichiers.collect(), format!("{dites}{verif}")))
}

/// Un rejeu du rouge : la preuve sur le départ plus ces `entrees` seules, dans un bac neuf du dossier des bacs, de ce
/// `nom`, posé détaché sur `depart`, où chaque fichier entre par `git update-index --add --cacheinfo` et
/// `git checkout-index -f`. Le bac se retire de force dans tous les cas ; un bac qui n'a pas pu se poser n'a rien à
/// retirer. Les heures du rejeu s'ajoutent à `heures`, s'il a pu partir, et la clé vue à `vue`.
fn rejouer_le_rouge(
    jeu: &Constatation<'_>,
    nom: &str,
    entrees: &[&Entree],
    heures: &mut Vec<Heures>,
    vue: &mut CleVue,
) -> Result<RejeuDuRouge, String> {
    let bac_du_rouge = jeu.dossier.join("bacs").join(nom);
    let pose = poser(jeu.depot, &bac_du_rouge, &["--detach"], jeu.depart)
        .map_err(|vu| format!("red first: the sandbox of the red replay is not made: {}", en_ligne(&vu)));
    let jeu_du_rouge = pose.and_then(|()| {
        for (fichier, mode, objet, _) in entrees {
            let nom = en_ligne(fichier);
            let inscrire =
                geste(&bac_du_rouge, &["update-index", "--add", "--cacheinfo", &format!("{mode},{objet},{fichier}")]);
            faire(inscrire).map_err(|vu| {
                format!("red first: the test file {nom} does not enter the red sandbox: {}", en_ligne(&vu))
            })?;
            faire(geste(&bac_du_rouge, &["checkout-index", "-f", "--", fichier])).map_err(|vu| {
                format!("red first: the test file {nom} is not written in the red sandbox: {}", en_ligne(&vu))
            })?;
        }
        Ok(rejouer_a_l_heure(jeu.profil, jeu.commande, &bac_du_rouge, jeu.journal))
    });
    if bac_du_rouge.exists()
        && let Err(vu) = retirer_de_force(jeu.depot, &bac_du_rouge)
    {
        eprintln!("lydite: cannot remove the red sandbox {}: {vu}", bac_du_rouge.display());
    }
    let (datee, rejeu, fin, cle_vue) = jeu_du_rouge?;
    *vue = vue.ou(cle_vue);
    let (verif, les_siennes) = datee.unzip();
    heures.extend(les_siennes);
    Ok((verif, rejeu, fin))
}

/// Le seul message qu'une main envoie à la vague : sa tâche, la tentative de son bail (le jeton que son résultat
/// porte), son bac, le commit d'où il part, et ce qu'elle a rendu, le `main.rouge` constaté compris.
struct Message {
    main: usize,
    tentative: usize,
    bac: PathBuf,
    depart: String,
    rendu: Rendu,
}

/// Où en est une tâche.
enum Etat {
    /// Elle attend ses dépendances.
    Attente,
    /// Sa main court, dans son bac parti de `depart`, jusqu'à l'échéance de son bail.
    Partie { bac: PathBuf, depart: String, echeance: String },
    /// Sa tentative d'avant a fini, et le plafond du lancement n'a pas de place pour la suivante tant que les autres
    /// mains courent : elle attend, sans bail, avec ce que [`Vague::depart`] recevra.
    Suspendue { bac: PathBuf, depart: String, precedente: Option<String>, repartie: bool },
    /// Son issue, que plus rien ne change.
    Finie(Result<Pris, String>),
}

/// Ce que la main reçoit en prompt système et ce que le fil en dit (`main.consigne`) : le fichier des leçons données,
/// s'il y en a, son empreinte, les leçons données (`<nom> <SHA-256 de son SKILL.md>`, une par ligne) et le nom des
/// autres, une par ligne.
struct Gardees {
    fichier: Option<PathBuf>,
    systeme: Option<String>,
    donnees: String,
    ecartees: String,
}

/// Une vague qui tourne : ce qu'elle mène, et où en est chaque tâche.
struct Vague<'a> {
    id: String,
    /// Le sha d'où partent les bacs des indépendantes, et la branche de la vague.
    base: String,
    depot: &'a Path,
    profil: &'a Profil,
    plan: &'a Plan,
    /// La durée du bail de chaque tentative.
    duree: Duration,
    /// La séance de la vague, sur le fil du dossier de Kraken, où vivent aussi les bacs et les journaux des preuves.
    fil: Fil,
    /// L'assemblage d'un plan ; `None` pour des copies.
    assemblage: Option<Assemblage<'a>>,
    /// Le juge de ses mains, celui du découpeur ou du relecteur ([`Liens`]).
    juge: Option<Juge<'a>>,
    /// Les leçons du commit de base, lues au départ de la vague.
    lecons: Vec<Lecon>,
    /// Vrai pour la vague d'une correction (7017) ou d'une relance de la CI, qui ont leur propre contrôle.
    corrige: bool,
    /// Le rôle de ses mains, que dit leur `main.consigne`.
    role: Role,
    /// Vrai si un arrêt demandé retient ses mains : toutes, sauf celles qui relisent ou corrigent un travail déjà fait.
    arretable: bool,
    /// Le direct dit les ids de ses tâches : pas ceux de copies, que `status --json` tait aussi, ni ceux d'un plan
    /// découpé, qu'une main a écrits.
    ids_au_direct: bool,
    /// Ce qui se pose dans le bac de chaque main avant son premier départ ([`Preparation`]).
    preparation: Option<Preparation<'a>>,
    /// Le contenu des fichiers que le plan pose, que chaque tentative pose dans le bac de sa tâche ([`Liens::poses`]).
    poses: &'a [Posee],
    baux: Baux,
    /// Le rang de chaque tâche dans le plan, par son id.
    rangs: HashMap<&'a str, usize>,
    taches: Vec<Etat>,
    /// La pause d'une tâche qui repart sur une coupure de l'API ([`PAUSE`]).
    pause: Duration,
    /// Le nombre de coupures de l'API de chaque tâche : la première repart, la seconde classe la tâche. Une tentative
    /// qui suit une coupure n'est pas une relance.
    coupures: Vec<usize>,
    /// L'erreur de la tentative d'avant que porte la dernière tentative partie de chaque tâche (`None` à la première) :
    /// une tentative qui porte une erreur est une relance.
    precedentes: Vec<Option<String>>,
    /// Les tentatives parties dont le message n'est pas encore arrivé, en (main, tentative).
    en_vol: Vec<(usize, usize)>,
    /// Le refus 7012 qui a arrêté la vague : plus aucune note, ni départ, ni fusion.
    arret: Option<Refus>,
    /// Le refus qui condamne la clé de toutes les mains, le premier venu : le 7025 d'une main dont l'API a refusé la
    /// clé ou la connexion, ou `cle_dite`. Plus aucun départ. Partagé : une main en pause le relit avant de jouer.
    cle_refusee: Arc<OnceLock<Refus>>,
    /// Le premier refus 7023 d'une clé qu'une preuve a dite : un de ses morceaux peut être dans une tâche déjà
    /// fusionnée.
    cle_dite: Option<Refus>,
}

impl<'a> Vague<'a> {
    fn main(&self, k: usize) -> String {
        format!("main-{}-{k}", self.id)
    }

    /// Mène la vague jusqu'au bout : chaque tâche part dès que ses dépendances sont assemblées, ou est sautée ; chaque
    /// message se reçoit dans l'ordre d'arrivée ; un bail échu expire. La vague finit quand plus aucune main n'est en
    /// vol, mains expirées comprises : Kraken ne part pas en laissant tourner une main sans trace.
    // raccourci : un fil d'exécution qui ne rend rien retient la fin de lancer ; monter vers des fils détachés avec le
    // nœud
    fn mener<'s>(&mut self, s: &'s Scope<'s, '_>) -> Issues
    where
        'a: 's,
    {
        let (envoi, reception) = mpsc::channel();
        loop {
            self.partir(s, &envoi);
            if self.en_vol.is_empty() {
                break;
            }
            let premier = reception.recv_timeout(ATTENTE).ok();
            // L'instant d'expiration se prend avant de vider le canal : un résultat arrivé avant lui conclut son bail.
            let maintenant = Instant::now();
            for message in premier.into_iter().chain(iter::from_fn(|| reception.try_recv().ok())) {
                self.recevoir(s, &envoi, message);
            }
            // Arrêtée, la vague ne décide plus rien : elle attend ses mains.
            if self.arret.is_none() {
                for (k, tentative) in self.baux.expirer(maintenant) {
                    self.expirer(k, tentative);
                }
            }
        }
        // Plus rien ne court. Dans une vague qui ne s'est pas arrêtée, une tâche qui attend encore a une dépendance qui
        // ne s'assemblera jamais (un cycle, que `Plan::lire` refuse) : elle est sautée, comme les autres.
        if self.arret.is_none() {
            for k in 1..=self.taches.len() {
                if matches!(self.taches[k - 1], Etat::Attente) {
                    self.sauter(k);
                }
            }
        }
        // Dans une vague arrêtée, une tâche qui n'a pas pu partir porte le refus qui l'a arrêtée.
        let arretee = self.hors_du_fil("");
        let taches = mem::take(&mut self.taches);
        (1..)
            .zip(taches)
            .map(|(k, etat)| {
                let issue = match etat {
                    Etat::Finie(issue) => issue,
                    Etat::Attente | Etat::Partie { .. } => Err(arretee.clone()),
                    // Sa dernière erreur est déjà au fil, et reste dans l'issue.
                    Etat::Suspendue { precedente, repartie, .. } => {
                        Err(self.hors_du_fil(derniere_erreur(precedente.as_deref(), repartie).unwrap_or_default()))
                    }
                };
                (self.main(k), issue)
            })
            .collect()
    }

    /// Fait partir, dans l'ordre du plan, chaque tâche en attente dont toutes les dépendances sont assemblées, tant que
    /// moins de [`MAINS_A_LA_FOIS`] mains sont en vol ; saute sans bac, de proche en proche, celles dont une dépendance
    /// ne sera jamais assemblée. Une vague arrêtée ne fait plus rien partir. Après une clé refusée (7025) ou un arrêt
    /// demandé (7024), chaque tâche en attente est refusée, qu'elle ait été prête ou non : les mains en vol finissent,
    /// et rien ne les suit. Une tentative que le plafond du lancement a fait attendre l'est de même, et passe avant
    /// toute tâche qui n'a rien commencé.
    fn partir<'s>(&mut self, s: &'s Scope<'s, '_>, envoi: &Sender<Message>)
    where
        'a: 's,
    {
        let plan = self.plan;
        for k in 1..=self.taches.len() {
            if self.arret.is_some() {
                return;
            }
            let Etat::Suspendue { precedente, repartie, .. } = &self.taches[k - 1] else { continue };
            let (precedente, repartie) = (precedente.clone(), *repartie);
            if self.retenue() {
                self.retenir(k, derniere_erreur(precedente.as_deref(), repartie));
            } else if self.en_vol.len() < MAINS_A_LA_FOIS {
                self.depart(s, envoi, k, precedente, repartie);
            }
        }
        // Un saut peut en entraîner un autre, plus haut dans le plan : un tour de plus, jusqu'à ce que rien ne change.
        let mut encore = true;
        while encore {
            encore = false;
            for (k, tache) in (1..).zip(&plan.taches) {
                if self.arret.is_some() {
                    return;
                }
                if !matches!(self.taches[k - 1], Etat::Attente) {
                    continue;
                }
                if self.retenue() {
                    self.retenir(k, None);
                } else if tache.depend.iter().any(|id| self.perdue(id)) {
                    self.sauter(k);
                    encore = true;
                } else if self.en_vol.len() < MAINS_A_LA_FOIS && tache.depend.iter().all(|id| self.assemblee(id)) {
                    self.depart(s, envoi, k, None, false);
                }
            }
        }
    }

    /// Plus aucune main de cette vague ne part : l'API a refusé la clé ou la connexion de l'une, qui est celle de
    /// toutes, ou une preuve l'a dite, ou un arrêt est demandé, et il les retient.
    fn retenue(&self) -> bool {
        self.cle_refusee.get().is_some() || (self.arretable && arret_demande(self.fil.dossier()))
    }

    /// Refuse la tâche `k` que [`Vague::retenue`] retient : elle ne part pas, ou, avec `precedente`, l'erreur de sa
    /// dernière tentative, ne repart pas. La clé refusée (7025) ou dite (7023) se dit avant l'arrêt demandé (7024),
    /// quel que soit le premier venu : la personne sait qu'elle a demandé l'arrêt, et c'est la clé qu'elle doit
    /// changer.
    fn retenir(&mut self, k: usize, precedente: Option<&str>) {
        let qui = format!("{} ({})", self.main(k), self.plan.taches[k - 1].id);
        let (code, cause, correction) = match self.cle_dite.as_ref().or_else(|| self.cle_refusee.get()) {
            Some(refus) => (refus.code, refus.preuve.as_str(), refus.correction.as_str()),
            None => (Code::ArretDemande, "a stop was asked (lydite stop)", APRES_L_ARRET),
        };
        let preuve = match precedente {
            None => format!("{qui} does not start: {cause}"),
            Some(erreur) => format!("{qui} is not retried: {cause}; its last attempt: {erreur}"),
        };
        self.refuser(k, Refus::new(code, preuve, correction), None);
    }

    /// La tentative de la tâche `k` n'a pas de place sous le plafond du lancement, `manque` dit pourquoi. Tant qu'une
    /// autre main de la vague court, elle attend : ce que celle-ci rendra peut suffire. Sinon la tâche est refusée
    /// (7027), et rien ne part.
    fn sans_place(&mut self, k: usize, precedente: Option<String>, repartie: bool, manque: &str) {
        if self.en_vol.is_empty() {
            let qui = format!("{} ({})", self.main(k), self.plan.taches[k - 1].id);
            let preuve = match derniere_erreur(precedente.as_deref(), repartie) {
                None => format!("{qui} does not start: {manque}"),
                Some(erreur) => format!("{qui} is not retried: {manque}; its last attempt: {erreur}"),
            };
            let suite = match self.apres_coup() {
                true => "A new launch counts from zero: give it a ceiling, or a reserve, with room for this hand.",
                false => "Then launch what is left, with a ceiling that suits it: a new launch counts from zero.",
            };
            let correction = format!(
                "{} {suite} Under a subscription, these amounts are an equivalent, not a bill.",
                self.du_travail_fait()
            );
            self.refuser(k, Refus::new(Code::PlafondDuLancement, preuve, correction), None);
        } else if let Etat::Partie { bac, depart, .. } = &self.taches[k - 1] {
            let (bac, depart) = (bac.clone(), depart.clone());
            self.taches[k - 1] = Etat::Suspendue { bac, depart, precedente, repartie };
        }
    }

    fn assemblee(&self, id: &str) -> bool {
        self.rangs.get(id).is_some_and(|&rang| matches!(self.taches[rang], Etat::Finie(Ok(_))))
    }

    fn perdue(&self, id: &str) -> bool {
        self.rangs.get(id).is_none_or(|&rang| matches!(self.taches[rang], Etat::Finie(Err(_))))
    }

    /// Fait partir une tentative de la tâche `k`. À la première, son bac se pose : celui d'une indépendante sur la
    /// base, celui d'une dépendante sur la tête de la vague, où les siennes sont assemblées ; puis la préparation de
    /// la vague, s'il y en a une, y pose ce qu'elle doit, et son refus refuse la tâche, sans bail. Puis son bail
    /// s'ouvre et se note (`main.bail`), son début aussi (`main.debut`), son lancement enfin (`main.lancement`, voir
    /// `noter_lancement`), et sa main part dans un fil d'exécution à elle, qui rend un seul message. La main et son
    /// lancement reçoivent le profil de la tâche, celui de la vague à ses modèles et à son effort (`profil_de`).
    /// Une note ratée, ou des réglages du bac illisibles, arrêtent la vague, et la main ne part pas. `precedente` est
    /// l'erreur de la tentative d'avant, que la relance porte en contexte. `repartie` : la tentative repart sur une
    /// coupure de l'API ; sa main attend alors [`PAUSE`] dans son fil d'exécution avant de jouer, et son bail la
    /// couvre. Une main verte dont la tâche a des
    /// `fichiers` rend une tentative rouge si elle a changé un chemin hors d'eux (`dans_ses_fichiers`). Le juge de la
    /// vague, s'il y en a un, rend le verdict de la main (`tenter`).
    ///
    /// Elle est la seule porte des mains, relances comprises : le plafond du lancement s'y regarde d'abord, avant de
    /// rien poser, et sans place, la tentative ne part pas ([`Vague::sans_place`]).
    fn depart<'s>(
        &mut self,
        s: &'s Scope<'s, '_>,
        envoi: &Sender<Message>,
        k: usize,
        precedente: Option<String>,
        repartie: bool,
    ) where
        'a: 's,
    {
        let part = self.profil.plancher();
        if let Err(manque) = seuil::place(self.fil.dossier(), self.role == Role::Relecteur, part) {
            self.sans_place(k, precedente, repartie, &manque);
            return;
        }
        let plan = self.plan;
        let tache = &plan.taches[k - 1];
        let (bac, depart) = match &self.taches[k - 1] {
            Etat::Partie { bac, depart, .. } => (bac.clone(), depart.clone()),
            // D'autres mains ont couru depuis la garde de son `.claude/` ([`Vague::relancer`], [`Vague::repartir`]) :
            // elle se rejoue.
            Etat::Suspendue { bac, depart, .. } => {
                let (bac, depart) = (bac.clone(), depart.clone());
                if let Err(refus) = sans_claude(&bac, &depart) {
                    self.refuser(k, refus, None);
                    return;
                }
                (bac, depart)
            }
            Etat::Attente | Etat::Finie(_) => {
                let depart = match &self.assemblage {
                    Some(assemblage) if !tache.depend.is_empty() => assemblage.tete().to_string(),
                    _ => self.base.clone(),
                };
                match bac(self.depot, self.fil.dossier(), &self.main(k), &depart) {
                    Ok(bac) => {
                        // Ce que Kraken pose dans le bac se pose une fois, avant tout bail : un refus retient la main.
                        if let Some(Err(refus)) = self.preparation.map(|preparer| preparer(&bac)) {
                            self.refuser(k, refus, None);
                            return;
                        }
                        (bac, depart)
                    }
                    Err(refus) => {
                        self.refuser(k, refus, None);
                        return;
                    }
                }
            }
        };
        // Les fichiers que le plan pose se posent avant chaque tentative, la relance comprise (une main d'avant a pu
        // les changer), et avant tout bail : un refus retient la main.
        if let Err(refus) = self.poser_les_fichiers(k, &bac) {
            self.refuser(k, refus, None);
            return;
        }
        let verifier = tache.preuve.as_deref().or(plan.preuve.as_deref());
        let profil = profil_de(self.profil, tache);
        // Les leçons de la main, écrites avant tout bail : une écriture ratée arrête la vague.
        // Puis le texte de sa consigne, calculé une fois et gardé de même.
        let gardees = self.fichier_des_lecons(&profil, tache).and_then(|gardees| {
            let consigne = self.garder_la_consigne(tache, &profil, verifier, precedente.as_deref())?;
            Ok((gardees, consigne))
        });
        let (gardees, consigne) = match gardees {
            Ok(prises) => prises,
            Err(refus) => {
                self.arret.get_or_insert(refus);
                let issue = self.hors_du_fil(precedente.as_deref().unwrap_or_default());
                self.taches[k - 1] = Etat::Finie(Err(issue));
                return;
            }
        };
        // Le quota du jour, avant tout bail : une main refusée ici n'a ni bail ni début ; les mains parties finissent.
        if let Err(refus) = self.sous_le_quota(&profil, &bac, verifier, precedente.is_some()) {
            self.refuser(k, refus, None);
            return;
        }
        // Un second regard, juste avant le bail : l'arrêt a pu être demandé pendant que la main se préparait.
        if self.retenue() {
            self.retenir(k, derniere_erreur(precedente.as_deref(), repartie));
            return;
        }
        let (depuis, ms) = (Instant::now(), maintenant());
        let pause = if repartie { self.pause } else { Duration::ZERO };
        let duree = self.duree + pause + rejeux_du_rouge(&profil, tache);
        let tentative = match self.baux.ouvrir(k, depuis, duree) {
            Ok(tentative) => tentative,
            Err(refus) => {
                self.refuser(k, refus, None);
                return;
            }
        };
        let echeance = instant(ms.saturating_add(duree.as_millis()));
        let bail = Evenement::Bail { vague: self.id.clone(), main: k, tentative, echeance: echeance.clone() };
        let debut = Evenement::Debut { vague: self.id.clone(), main: k, tentative };
        // La consigne se note après le lancement (et le fournisseur), avant que la main parte.
        let note_consigne = Evenement::Consigne {
            vague: self.id.clone(),
            main: k,
            tentative,
            role: self.role,
            consigne: empreinte(&consigne),
            systeme: gardees.systeme.clone(),
            // Une leçon juste peut porter le nom de la clé : son dossier la nomme.
            lecons: masquer(&gardees.donnees, profil.cle_a_chercher()),
            ecartees: masquer(&gardees.ecartees, profil.cle_a_chercher()),
            mesure: profil.mesure().texte(),
        };
        if !(self.noter(&bail)
            && self.noter(&debut)
            && self.noter_lancement(&profil, &bac, k, tentative, verifier, precedente.is_some())
            && self.noter(&note_consigne))
        {
            // La main ne part pas ; son issue garde l'erreur de sa tentative d'avant, s'il y en a une.
            let issue = self.hors_du_fil(precedente.as_deref().unwrap_or_default());
            self.taches[k - 1] = Etat::Finie(Err(issue));
            return;
        }
        self.taches[k - 1] = Etat::Partie { bac: bac.clone(), depart: depart.clone(), echeance };
        self.en_vol.push((k, tentative));
        // Un seul fil d'exécution fait partir les mains : la place vue plus haut est encore là.
        seuil::partir(self.fil.dossier(), part);
        let id = self.ids_au_direct.then_some(tache.id.as_str());
        let etape = if pause.is_zero() { direct::AU_TRAVAIL } else { direct::EN_PAUSE };
        direct::changer(self.fil.dossier(), |direct| direct.partir(self.main(k), id, tentative, etape));
        self.precedentes[k - 1] = precedente.clone();
        let envoi = envoi.clone();
        // Hors du dépôt visé et du bac : la fin de la sortie entre au fil, le fichier s'efface.
        // Tué en pleine vérification, Kraken laisse le fichier : le lancement suivant l'efface (`dossier::tenir`).
        let journal = self.fil.dossier().join(format!("verif-{}-{k}-{tentative}.tmp", self.id));
        let juge = self.juge;
        // Une main de tâche sous une preuve, sans juge : elle doit avoir changé un chemin que git voie, tâche de plan
        // comme copie. Les mains qui jugent ont leur contrôle, une suite le sien ; une copie sans preuve n'a que la
        // parole de sa main.
        let doit_changer = juge.is_none() && !self.corrige && verifier.is_some();
        // Les épingles `sha256` de tout le plan : celles de la tâche, et celles d'une autre dont sa main change le
        // fichier.
        let epingles = assemblage::epingles_du_plan(plan);
        // Le rouge d'abord : une tâche à `red` qui a une preuve, hors d'un juge. Le dossier de Lydite et le dépôt se
        // prennent ici, comme `journal` : le fil d'exécution de la main ne touche pas à la vague.
        let rouge = if juge.is_none() { verifier.zip(tache.rouge.as_ref()) } else { None };
        // La mise en forme du plan, que `tenter` joue avant la preuve d'une main de tâche ; jamais pour un juge. Ce
        // qu'elle change se juge ensuite comme le travail de la main (`dans_ses_fichiers`, `textes_exacts`).
        let forme = if juge.is_none() { plan.forme.as_deref() } else { None };
        let (arretable, cle_refusee) = (self.arretable, Arc::clone(&self.cle_refusee));
        let (depot, dossier, main_id, vague) =
            (self.depot, self.fil.dossier().to_path_buf(), self.main(k), self.id.clone());
        let journal_du_rouge = self.fil.dossier().join(format!("verif-{}-{k}-{tentative}-rouge.tmp", self.id));
        s.spawn(move || {
            // La pause d'une tentative qui repart sur une coupure de l'API se passe ici, hors de la vague.
            let avancer = |etape: &str| direct::changer(&dossier, |direct| direct.avancer(&main_id, etape));
            if !pause.is_zero() {
                thread::sleep(pause);
                // Demandé pendant la pause, l'arrêt retient encore cette main, qui n'a rien commencé ; de même la clé
                // refusée à une autre.
                // raccourci : son début est déjà au fil, et le reçu la compte parmi les mains, au coût inconnu ; monter
                // vers un début noté après la pause si ce compte gêne
                if cle_refusee.get().is_some() || (arretable && arret_demande(&dossier)) {
                    let retenue = "an API outage cut the one before, and this one had not started yet";
                    let rendu = (None, None, Err(Echec::Retenue(retenue.into())), None, Vec::new());
                    let _ = envoi.send(Message { main: k, tentative, bac, depart, rendu });
                    return;
                }
                avancer(direct::AU_TRAVAIL);
            }
            // Hors de la main : une panique n'en efface rien.
            let mut vue = CleVue::default();
            let mut rendu = en_message(|| {
                // Le premier des deux moments où le changement se juge : `tenter` le joue avant la mise en forme et la
                // preuve, pour que ce qu'elles écrivent ne passe pas pour le travail de la main.
                let avant = || main_qui_change_avant_la_preuve(&bac, &depart, &tache.id, &epingles, profil.proteges());
                let (constat, verif, verdict, heures) = tenter(
                    &profil,
                    &bac,
                    &consigne,
                    verifier,
                    precedente.as_deref(),
                    &journal,
                    juge,
                    gardees.fichier.as_deref(),
                    forme,
                    doit_changer.then_some(&avant as &dyn Fn() -> Result<(), String>),
                    &|| avancer(direct::PREUVE),
                    &mut vue,
                );
                let mut preuves = Vec::from_iter(heures.map(|heures| (Jouee::Tache { main: k, tentative }, heures)));
                // Une erreur d'une autre cause dit aussi ce que ce bac cache à git, qu'une preuve arrêtée au milieu y
                // laisse par exemple : la relance en part, et y rougirait sans l'avoir su.
                let verdict = verdict.map_err(|echec| match echec {
                    Echec::Erreur(erreur) => Echec::Erreur(avec_ce_qui_est_cache(&bac, juge.is_some(), erreur)),
                    echec => echec,
                });
                let verdict = verdict.and_then(|pris| {
                    dans_ses_fichiers(&bac, &depart, tache, profil.proteges(), pris).map_err(Echec::Erreur)
                });
                let verdict = verdict.and_then(|pris| textes_exacts(&bac, tache, pris).map_err(Echec::Erreur));
                let verdict = verdict.and_then(|pris| {
                    assemblage::epingles_tenues(&bac, &depart, &tache.id, &epingles, profil.proteges())
                        .map(|()| pris)
                        .map_err(Echec::Erreur)
                });
                // Le second : sur ce qui reste dans le bac, une fois la mise en forme et la preuve passées.
                let verdict = match (doit_changer, verdict) {
                    (true, Ok(pris)) => {
                        main_qui_change(&bac, &depart, profil.proteges()).map(|()| pris).map_err(Echec::Erreur)
                    }
                    (_, verdict) => verdict,
                };
                // Au bout de la chaîne, quand tout le reste est vert : le rouge constaté ; la note est celle de la
                // vague.
                let (verdict, rouge) = match (rouge, verdict) {
                    (Some((commande, demande)), Ok(pris)) => {
                        let jeu = Constatation {
                            profil: &profil,
                            depot,
                            dossier: &dossier,
                            main: &main_id,
                            tentative,
                            bac: &bac,
                            depart: &depart,
                            tache,
                            commande,
                            journal: &journal_du_rouge,
                        };
                        let mut heures = Vec::new();
                        avancer(direct::ROUGE);
                        let constate = constater_le_rouge(&jeu, demande, &pris.sortie, &mut heures, &mut vue);
                        // Une ligne par rejeu : celui de tous les fichiers, puis celui de chaque ligne `red` seule.
                        preuves.extend(
                            heures.into_iter().map(|heures| (Jouee::RougeDAbord { main: k, tentative }, heures)),
                        );
                        match constate {
                            Ok((fichiers, verif)) => {
                                let base = depart.clone();
                                (Ok(pris), Some(Evenement::Rouge { vague, main: k, tentative, base, fichiers, verif }))
                            }
                            Err(erreur) => (Err(Echec::Erreur(erreur)), None),
                        }
                    }
                    (_, verdict) => (verdict, None),
                };
                (constat, verif, verdict, rouge, preuves)
            });
            // Une main de la sorte `commande` rend toujours un constat : sans lui, son fil d'exécution a paniqué, et
            // rien ne dit ce qu'elle a dépensé.
            rendu.0 = rendu.0.or_else(|| profil.commande().map(|_| Constat::default()));
            if let Some(constat) = &mut rendu.0 {
                constat.cle_par_preuve = vue;
            }
            // Avant son message : la vague, qui le reçoit, retire la main du direct.
            avancer(direct::RENDUE);
            // La vague lit le canal jusqu'au dernier message qu'elle attend : celui-ci ne se perd pas.
            let _ = envoi.send(Message { main: k, tentative, bac, depart, rendu });
        });
    }

    /// Ce qu'une main partie dans `bac`, posé sur `depart`, a rendu, une fois la clé de son fournisseur cherchée dans
    /// ce que la vague en noterait ou en figerait ([`traces_de`]) : ce qu'elle dit et qui entrerait au fil (la sortie
    /// de sa preuve, celle de son rouge d'abord, sa réponse ou son erreur, la version qu'elle donne) ; ce qui s'est vu
    /// de la clé ailleurs, dans ce que Lydite jette ou un hôte demandé, pendant que les commandes rejouées pour elle
    /// tournaient (`Constat::cle_par_preuve`), puis elle-même (`Constat::cle`) ; puis son bac ([`trace_dans_le_bac`]),
    /// même si elle arrive trop tard. Trouvée, rien de ce que la main a écrit n'en sort : restent les nombres de son
    /// constat, les heures de ses preuves, et [`Echec::Cle`], qui nomme le lieu et la variable de la clé, jamais la
    /// clé. Un bac qui ne se lit pas rougit une prise. Seule la sorte `commande` est cherchée : ce que rend toute
    /// autre main passe tel quel.
    fn sans_la_cle(&self, bac: &Path, depart: &str, rendu: Rendu) -> Rendu {
        let Some(Fournisseur { cle, variable, .. }) = self.profil.commande().and(self.profil.fournisseur()) else {
            return rendu;
        };
        const PAR_LA_PREUVE: &str = "what its proof or its formatting wrote";
        const PAR_LA_MAIN: &str = "what it wrote";
        let traces = traces_de(cle);
        let (constat, verif, verdict, rouge, preuves) = rendu;
        let du_rouge = match &rouge {
            Some(Evenement::Rouge { verif, .. }) => Some(verif.as_str()),
            _ => None,
        };
        let dits = [
            ("the output of its proof", verif.as_deref()),
            ("the output of its red-first test", du_rouge),
            ("its answer or its error", Some(verdict.as_ref().map_or_else(Echec::texte, |pris| &pris.sortie))),
            ("the version it gives", constat.as_ref().and_then(|constat| constat.version.as_deref())),
        ];
        let porte = |texte: &str| porte_une_trace(texte.as_bytes(), &traces);
        let (par_la_main, par_preuve) =
            constat.as_ref().map(|constat| (constat.cle, constat.cle_par_preuve)).unwrap_or_default();
        let dit = dits.iter().position(|(_, dit)| dit.is_some_and(porte));
        // Les deux premiers lieux sont ceux de ses preuves. Si l'une d'elles a tourné, tout autre lieu l'est aussi, au
        // doute : la recherche s'arrête au premier trouvé, et son bac peut porter la clé quoi que la main ait dit.
        let preuve = par_preuve != CleVue::default() || !preuves.is_empty() || dit.is_some_and(|rang| rang < 2);
        // Ce que Lydite garde d'abord, puis ce que ses preuves ont montré ailleurs, puis elle-même, et son bac.
        let ailleurs = [
            (par_preuve.dite, PAR_LA_PREUVE),
            (par_preuve.hote, "the name of a host that its proof asked for"),
            (par_la_main.dite, PAR_LA_MAIN),
            (par_la_main.hote, "the name of a host that it asked for"),
        ];
        let vu = dit.map(|rang| dits[rang].0).or_else(|| ailleurs.iter().find(|(vue, _)| *vue).map(|(_, lieu)| *lieu));
        let lieu = match vu {
            Some(lieu) => Ok(Some(lieu.to_string())),
            None => {
                let poses: &[&str] = if self.juge.is_some() { &[DIFF, FICHIER_PREUVE] } else { &[] };
                trace_dans_le_bac(bac, depart, self.profil.proteges(), poses, &traces)
            }
        };
        match lieu {
            Ok(None) => (constat, verif, verdict, rouge, preuves),
            Ok(Some(lieu)) => {
                // Dans ce qui se jette, sa forme masquée ne se cherche pas ([`fins_de`](crate::coeur::cles::fins_de)).
                let jete = dit.is_none() && vu.is_some_and(|lieu| [PAR_LA_PREUVE, PAR_LA_MAIN].contains(&lieu));
                let forme = if jete { "" } else { ", whole or masked" };
                // Le lieu peut être un fichier dont le nom porte la clé sous une casse que la recherche ne voit pas.
                let trouvee = format!("the provider's key, which {variable} holds, is in {lieu}{forme}");
                let trouvee = masquer(&trouvee, cle);
                let constat = constat.map(|constat| Constat { version: None, ..constat });
                (constat, None, Err(Echec::Cle { trouvee, preuve }), None, preuves)
            }
            // Ce que git dit peut citer un nom de fichier, donc la clé.
            Err(vu) => {
                let vu = if masquer(&vu, cle) == vu { vu } else { "the sandbox cannot be read".to_string() };
                (constat, verif, verdict.and(Err(Echec::Erreur(vu))), None, preuves)
            }
        }
    }

    /// Reçoit le message d'une main. Son bail se conclut, ou son résultat est périmé ; puis son constat, s'il y en a
    /// un, sa fin et les heures de ses preuves se notent, et la suite dépend d'elle : rouge à la première tentative, la
    /// relance, si rien ne l'interdit ; rouge à la seconde, la tâche classée ; verte, la tâche prise, puis assemblée
    /// pour un plan. Avant tout cela, elle rend sa part du plafond du lancement et compte ce qu'elle a coûté, même si
    /// son résultat est périmé ; puis la clé de son fournisseur s'y cherche ([`Vague::sans_la_cle`]).
    fn recevoir<'s>(&mut self, s: &'s Scope<'s, '_>, envoi: &Sender<Message>, message: Message)
    where
        'a: 's,
    {
        let Message { main: k, tentative, bac, depart, rendu } = message;
        self.en_vol.retain(|&vol| vol != (k, tentative));
        direct::changer(self.fil.dossier(), |direct| direct.recevoir(&self.main(k)));
        seuil::rendre(self.fil.dossier(), self.profil.plancher(), self.cout(k, &rendu));
        let (constat, verif, verdict, rouge, preuves) = self.sans_la_cle(&bac, &depart, rendu);
        let au_plafond = constat.as_ref().is_some_and(|constat| self.au_plafond(k, constat));
        let (couleur, foi, texte) = match &verdict {
            Ok(Pris { sortie, prouve: true }) => (Couleur::Vert, Foi::Constate, sortie.clone()),
            Ok(Pris { sortie, prouve: false }) => (Couleur::Vert, Foi::Declare, sortie.clone()),
            // La raison d'une main qui déclare l'impossible : rouge, et déclarée, car Kraken n'a rien vu.
            // De même celle d'une main que sa preuve verte contredit : sa fin est rouge et déclarée, de même texte.
            Err(echec) => {
                let declare = matches!(echec, Echec::Impossible(_) | Echec::Contredite(_));
                (Couleur::Rouge, if declare { Foi::Declare } else { Foi::Constate }, echec.texte().to_string())
            }
        };
        let vague = self.id.clone();
        // Le jeton : seul se prend un résultat qui porte la tentative du bail ouvert de sa tâche. Un résultat périmé
        // n'est ni pris, ni figé, ni assemblé : il se note, et c'est tout.
        if self.baux.conclure(k, tentative).is_err() {
            // La tâche est déjà refusée, sans un mot de la clé : sa personne ne la révoquerait pas.
            if let Err(Echec::Cle { trouvee, preuve }) = &verdict {
                self.avertir_de_la_cle(k, &format!("whose result came too late: {trouvee}"), *preuve);
            }
            let perimee = Evenement::Perimee { vague, main: k, tentative, couleur, foi, texte: texte.clone(), verif };
            // Une main qui dépasse son bail a dépensé : son usage se note juste avant sa péremption, et compte pour
            // le quota des départs qui suivent.
            let usages = constat.as_ref().map(|constat| self.usages(k, tentative, constat)).unwrap_or_default();
            if !usages.iter().chain(iter::once(&perimee)).all(|note| self.noter(note)) {
                let hors = self.hors_du_fil(&texte);
                if let Etat::Finie(Err(issue)) = &mut self.taches[k - 1] {
                    issue.push('\n');
                    issue.push_str(&hors);
                }
            }
            self.noter_les_preuves(preuves, &mut stderr());
            return;
        }
        // Son constat, quand Kraken a lu quelque chose d'elle, puis son usage, une ligne par modèle, puis sa fin : le
        // constat précède l'usage, et l'usage la fin, au fil.
        let usages = constat.as_ref().map(|constat| self.usages(k, tentative, constat)).unwrap_or_default();
        let cle_refusee = constat.as_ref().is_some_and(|constat| constat.cle_refusee);
        // `main.constat` dit ce que Claude Code a répondu : une main de la sorte `commande` n'en a pas.
        let constat = constat.filter(|_| self.profil.commande().is_none());
        let constat = constat.map(|Constat { version, mur_actif, .. }| Evenement::Constat {
            vague: vague.clone(),
            main: k,
            tentative,
            version,
            mur_actif,
        });
        let fin =
            Evenement::Fin { vague: vague.clone(), main: k, tentative, couleur, foi, texte: texte.clone(), verif };
        // Une coupure de l'API se note après la fin de la tentative coupée.
        let coupure = match &verdict {
            Err(Echec::Coupure(statut, _)) => {
                Some(Evenement::Coupure { vague: vague.clone(), main: k, tentative, statut: *statut })
            }
            _ => None,
        };
        // Le `main.rouge` suit la fin dans la même suite : seule la vague note, et un résultat périmé n'en note pas.
        let notes: Vec<Evenement> =
            constat.into_iter().chain(usages).chain(iter::once(fin)).chain(rouge).chain(coupure).collect();
        if !notes.iter().all(|note| self.noter(note)) {
            // L'issue dit le fil qui ne s'écrit pas, et non quoi faire de la clé.
            if let Err(Echec::Cle { trouvee, preuve }) = &verdict {
                self.avertir_de_la_cle(k, trouvee, *preuve);
            }
            let issue = self.hors_du_fil(&texte);
            self.taches[k - 1] = Etat::Finie(Err(issue));
            return;
        }
        self.noter_les_preuves(preuves, &mut stderr());
        let bac = (bac.as_path(), depart.as_str());
        // Repartir coûterait un second plafond, quoi que son conducteur, ou sa preuve, dise de sa fin, déjà notée.
        let verdict = match verdict {
            Err(Echec::Contredite(raison)) if au_plafond => Err(Echec::Plafond(contradiction(&raison))),
            Err(Echec::Erreur(erreur) | Echec::Coupure(_, erreur)) if au_plafond => Err(Echec::Plafond(erreur)),
            verdict => verdict,
        };
        match verdict {
            // Impossible, déclarée : classée sans relance (l'erreur en contexte la pousserait à plier), rien ne
            // s'assemble.
            Err(Echec::Impossible(raison)) => {
                let impossible = Evenement::Verdict { vague, main: k, verdict: Verdict::Impossible, foi: Foi::Declare };
                let erreur = format!("{IMPOSSIBLE}{raison}");
                let issue = if self.noter(&impossible) { erreur } else { self.hors_du_fil(&erreur) };
                self.taches[k - 1] = Etat::Finie(Err(issue));
            }
            // Une main qui atteint son plafond de dépense, à toute tentative : refusée sans relance (7019), la vague
            // continue pour ses autres tâches.
            Err(Echec::Plafond(erreur)) => {
                let preuve = format!(
                    "{} ({}) reached its spending ceiling, {} dollars: {}",
                    self.main(k),
                    self.plan.taches[k - 1].id,
                    self.profil.plafond(),
                    erreur.lines().next().unwrap_or_default()
                );
                let correction = "The task is refused, and does not run again, because the hand reached its spending \
                                  ceiling: \
                                  raise `plafond` in the profile, accept it (`lydite accept`), then run the task \
                                  again in a fresh wave, or leave it.";
                self.refuser(k, Refus::new(Code::PlafondAtteint, preuve, correction), None);
            }
            // La clé du fournisseur dans ce que la main a laissé, à toute tentative : refusée sans relance (7023), la
            // vague continue pour ses autres tâches, sauf si l'API a aussi refusé cette clé, que son erreur redit, ou
            // si une preuve a pu la dire ([`Vague::cle_trouvee`]).
            Err(Echec::Cle { trouvee, preuve: dite }) => {
                if cle_refusee {
                    let refus = self.refus_de_la_cle(k);
                    self.cle_refusee.get_or_init(|| refus);
                }
                let preuve = format!("{} ({}) : {trouvee}", self.main(k), self.plan.taches[k - 1].id);
                let refus = self.cle_trouvee(k, preuve, dite);
                self.refuser(k, refus, None);
            }
            // La clé ou la connexion refusée par l'API, à toute tentative : refusée sans relance (7025), et plus aucune
            // main ne part. Le texte de l'erreur reste à sa fin : un fournisseur y redit une part de la clé.
            Err(Echec::CleRefusee(_)) => {
                let refus = self.refus_de_la_cle(k);
                self.cle_refusee.get_or_init(|| refus.clone());
                self.refuser(k, refus, None);
            }
            // La première coupure de la tâche repart, après une pause, sans compter comme une relance, avec l'erreur
            // que portait la tentative coupée ; la seconde la classe, la cause dite.
            Err(Echec::Retenue(pourquoi)) => self.retenir(k, Some(&pourquoi)),
            Err(Echec::Coupure(statut, _)) if self.coupures[k - 1] == 0 && self.retenue() => {
                self.retenir(k, Some(&format!("API outage ({statut})")));
            }
            Err(Echec::Coupure(..)) if self.coupures[k - 1] == 0 => {
                self.coupures[k - 1] = 1;
                let precedente = self.precedentes[k - 1].clone();
                self.repartir(s, envoi, k, bac, precedente);
            }
            Err(Echec::Coupure(statut, _)) => {
                let classee = Evenement::Verdict { vague, main: k, verdict: Verdict::Classee, foi: Foi::Constate };
                let cause = format!("API outage ({statut})");
                let issue = if self.noter(&classee) { cause } else { self.hors_du_fil(&cause) };
                self.taches[k - 1] = Etat::Finie(Err(issue));
            }
            // Une relance suit la première tentative de la tâche que ne coupe aucune coupure de l'API.
            Err(Echec::Erreur(erreur)) if tentative - self.coupures[k - 1] == 1 => {
                self.relancer(s, envoi, k, bac, erreur, false);
            }
            Err(Echec::Tuee(erreur)) if tentative - self.coupures[k - 1] == 1 => {
                self.relancer(s, envoi, k, bac, erreur, true);
            }
            // Une main dont la ligne `IMPOSSIBLE` est contredite par sa preuve verte : son travail n'est jamais pris,
            // et elle repart une fois, ce que dit [`contradiction`] en contexte. Si elle réécrit la ligne, elle est
            // crue sur parole (`precedente`), et la tâche est classée impossible.
            Err(Echec::Contredite(raison)) if tentative - self.coupures[k - 1] == 1 => {
                self.relancer(s, envoi, k, bac, contradiction(&raison), false);
            }
            Err(Echec::Contredite(raison)) => {
                let classee = Evenement::Verdict { vague, main: k, verdict: Verdict::Classee, foi: Foi::Constate };
                let erreur = contradiction(&raison);
                let issue = if self.noter(&classee) { erreur } else { self.hors_du_fil(&erreur) };
                self.taches[k - 1] = Etat::Finie(Err(issue));
            }
            Err(Echec::Erreur(erreur) | Echec::Tuee(erreur)) => {
                let classee = Evenement::Verdict { vague, main: k, verdict: Verdict::Classee, foi: Foi::Constate };
                let issue = if self.noter(&classee) { erreur } else { self.hors_du_fil(&erreur) };
                self.taches[k - 1] = Etat::Finie(Err(issue));
            }
            Ok(pris) => {
                let foi = if pris.prouve { Foi::Constate } else { Foi::Declare };
                if self.noter(&Evenement::Verdict { vague, main: k, verdict: Verdict::Prise, foi }) {
                    self.assembler(k, bac, pris);
                } else {
                    let issue = self.hors_du_fil(&pris.sortie);
                    self.taches[k - 1] = Etat::Finie(Err(issue));
                }
            }
        }
    }

    /// Les mains de cette vague relisent ou corrigent un travail déjà fait.
    fn apres_coup(&self) -> bool {
        matches!(self.role, Role::Relecteur | Role::Correction | Role::Relance)
    }

    /// Ce que le refus d'une main qui ne part pas (7025, 7027) dit du travail déjà fait : bon à prendre, sauf une tâche
    /// critique que personne n'a relue, ou un travail que cette main devait relire ou corriger.
    fn du_travail_fait(&self) -> &'static str {
        if self.apres_coup() {
            "This hand was to review or correct work that is already done: do not take that work as it is, look at it \
             yourself first."
        } else if self.plan.taches.iter().any(|tache| tache.critique) {
            "If tasks were merged, bring them into your base first, but look yourself at each critical one that was \
             not reviewed."
        } else {
            "If tasks were merged, bring them into your base first."
        }
    }

    /// Le refus 7025 de la tâche `k`, dont l'API a refusé la clé ou la connexion : il nomme la variable du profil
    /// (`cle`), jamais sa valeur, si sa main parle au fournisseur, et la connexion de Claude Code sinon. Sa preuve, qui
    /// porte l'id de la tâche, ne montre pas la clé : la vague garde ce refus, que la forge et la relecture disent.
    fn refus_de_la_cle(&self, k: usize) -> Refus {
        let variable = self.profil.variable_de_la_cle().filter(|_| self.profil.parle_a_un_fournisseur());
        let (quoi, geste) = match variable {
            Some(variable) => (
                format!("the provider refuses the key that the environment variable {variable} holds"),
                format!("put a key that the provider accepts in {variable} (a key can expire or be revoked)"),
            ),
            None => (
                "the API refuses the login or the key that Claude Code uses".to_string(),
                "sign Claude Code in again (`claude auth login`), or replace the key it uses".to_string(),
            ),
        };
        let preuve = format!("{} ({}): {quoi} (HTTP 401)", self.main(k), self.plan.taches[k - 1].id);
        let fait = self.du_travail_fait();
        let correction = match self.apres_coup() {
            true => format!("{fait} To launch again, {geste}."),
            false => format!(
                "No other hand of the wave starts: {geste}. {fait} Then run again in a fresh wave the tasks that are \
                 not assembled."
            ),
        };
        masquer_le_refus(Refus::new(Code::CleRefusee, preuve, correction), self.profil.cle_a_chercher())
    }

    /// Après une première coupure de l'API : la garde du `.claude/` du bac (7006, ou 7009 si git rate), comme avant une
    /// relance, puis la tentative repart avec `precedente`, l'erreur que portait la tentative coupée, après la pause.
    fn repartir<'s>(
        &mut self,
        s: &'s Scope<'s, '_>,
        envoi: &Sender<Message>,
        k: usize,
        (bac, depart): (&Path, &str),
        precedente: Option<String>,
    ) where
        'a: 's,
    {
        match sans_claude(bac, depart) {
            Ok(()) => self.depart(s, envoi, k, precedente, true),
            Err(refus) => self.refuser(k, refus, None),
        }
    }

    /// Après une première tentative rouge, dans cet ordre : la garde du `.claude/` du bac, parti de `depart`, avant
    /// toute relance dans ce bac (7006, ou 7009 si git rate) ; la main tuée à son délai (7005) ; puis la relance,
    /// l'erreur en contexte.
    fn relancer<'s>(
        &mut self,
        s: &'s Scope<'s, '_>,
        envoi: &Sender<Message>,
        k: usize,
        (bac, depart): (&Path, &str),
        erreur: String,
        tuee: bool,
    ) where
        'a: 's,
    {
        if let Err(refus) = sans_claude(bac, depart) {
            self.refuser(k, refus, None);
        } else if tuee {
            // raccourci : une main tuée à son délai est refusée sans relance ; monter vers une relance quand le nœud
            // prouvera la mort de l'arbre
            let preuve = format!(
                "{} ({}) : {}",
                self.main(k),
                self.plan.taches[k - 1].id,
                erreur.lines().next().unwrap_or_default()
            );
            let correction = "The task is refused without a retry, because its hand's tree may still be running: \
                              raise the hand's timeout in its profile, or give it a smaller task, in a fresh wave.";
            self.refuser(k, Refus::new(Code::MainTuee, preuve, correction), None);
        } else if self.retenue() {
            self.retenir(k, Some(&erreur));
        } else {
            self.depart(s, envoi, k, Some(erreur), false);
        }
    }

    /// Assemble la prise verte de la tâche `k`, dont le bac est parti de `depart`, dans la branche de la vague ; des
    /// copies n'assemblent rien, et leur prise est leur issue. Assemblée, l'issue est la prise ; refusée, son refus,
    /// noté. Une fusion qui ne se note pas est défaite, et arrête la vague (7012).
    fn assembler(&mut self, k: usize, (bac, depart): (&Path, &str), pris: Pris) {
        let plan = self.plan;
        let tache = &plan.taches[k - 1];
        let (vague, fil) = (self.id.as_str(), &self.fil);
        let epingles = assemblage::epingles_du_plan(plan);
        let propres = plan.propres(&[tache]);
        let Some(assemblage) = &mut self.assemblage else {
            self.taches[k - 1] = Etat::Finie(Ok(pris));
            return;
        };
        direct::changer(fil.dossier(), |direct| direct.fusionner(&format!("main-{vague}-{k}")));
        let (jouees, issue) = assemblage.fusionner_et_noter_le_gel(
            bac,
            depart,
            &tache.id,
            tache.fichiers.as_deref(),
            k,
            &epingles,
            &propres,
            |sha| fil.noter(&Evenement::Gel { vague: vague.into(), main: k, sha: sha.into() }),
            |sha, fichiers| {
                fil.noter(&Evenement::Empreintes { vague: vague.into(), main: k, sha: sha.into(), fichiers })
            },
            |sha, verif| {
                fil.noter(&Evenement::Fusion { vague: vague.into(), main: k, sha: sha.into(), verif: verif.into() })
            },
        );
        direct::changer(fil.dossier(), |direct| direct.passer(direct::MAINS));
        let Jouees { verif, heures } = jouees;
        match issue {
            Ok(_) => self.taches[k - 1] = Etat::Finie(Ok(pris)),
            Err(refus) if refus.code == Code::FilInjoignable => {
                self.arret = Some(refus);
                let issue = self.hors_du_fil(&pris.sortie);
                self.taches[k - 1] = Etat::Finie(Err(issue));
            }
            Err(refus) if refus.code == Code::CleTrouvee => {
                let refus = self.condamner_la_cle(refus);
                self.refuser(k, refus, verif);
            }
            Err(refus) => self.refuser(k, refus, verif),
        }
        // Une ligne par preuve rejouée à cette fusion, la preuve de la vague d'abord : de sorte `fusion`, qu'un lecteur
        // d'avant connaît.
        self.noter_les_preuves(heures.into_iter().map(|heures| (Jouee::Fusion { main: k }, heures)), &mut stderr());
    }

    /// La tentative `tentative` de la tâche `k` n'a rien rendu à l'échéance de son bail : elle expire (7004), et sa
    /// tâche est refusée aussitôt, sans relance, car sa main peut tourner encore. Son résultat, s'il vient, est périmé.
    // raccourci : une tâche expirée est refusée sans relance ; monter vers une relance après le retour de sa main si le
    // besoin s'en montre
    fn expirer(&mut self, k: usize, tentative: usize) {
        let Etat::Partie { echeance, .. } = &self.taches[k - 1] else { return };
        let preuve = format!(
            "{} ({}) returned nothing before {echeance}, the deadline of the lease of its attempt {tentative}",
            self.main(k),
            self.plan.taches[k - 1].id
        );
        let correction = "The task is refused without a retry, because its hand may still be running: run it again \
                          in a fresh wave, with a smaller task if the hand was too slow.";
        self.refuser(k, Refus::new(Code::MainExpiree, preuve, correction), None);
    }

    fn sauter(&mut self, k: usize) {
        let plan = self.plan;
        let tache = &plan.taches[k - 1];
        let ids = || tache.depend.iter().map(String::as_str);
        let mut perdues: Vec<&str> = ids().filter(|id| self.perdue(id)).collect();
        if perdues.is_empty() {
            perdues = ids().filter(|id| !self.assemblee(id)).collect();
        }
        let preuve = format!(
            "{} ({}) does not start, and has no sandbox: it depends on {}, which the wave will not assemble",
            self.main(k),
            tache.id,
            perdues.join(", ")
        );
        let correction = "Run it again in a fresh wave, once the tasks it depends on are assembled.";
        self.refuser(k, Refus::new(Code::Sautee, preuve, correction), None);
    }

    /// Le refus 7023 de la tâche `k`, où la clé a été vue comme `vu` le dit. Si une preuve a pu la dire (`preuve`),
    /// dans un bac parti d'une tête où d'autres tâches sont fusionnées, elle condamne la vague
    /// ([`Vague::condamner_la_cle`]) : celui d'une tâche qui dépend d'une autre, d'une correction, ou de la relance
    /// d'une CI. Celui d'une indépendante est parti de la base, et rien des autres n'y est.
    fn cle_trouvee(&mut self, k: usize, vu: String, preuve: bool) -> Refus {
        let refus = Refus::new(Code::CleTrouvee, vu, CLE_A_REVOQUER);
        let de_la_tete = self.corrige || !self.plan.taches[k - 1].depend.is_empty();
        if preuve && de_la_tete { self.condamner_la_cle(refus) } else { refus }
    }

    /// Dit sur stderr le refus 7023 de la tâche `k`, dont l'issue en porte un autre : sa personne ne révoquerait pas la
    /// clé.
    fn avertir_de_la_cle(&mut self, k: usize, vu: &str, preuve: bool) {
        let refus = self.cle_trouvee(k, format!("{}, {vu}", self.main(k)), preuve);
        let refus = masquer_le_refus(refus, self.profil.cle_a_chercher());
        eprintln!("lydite: {}. {}", refus.preuve, refus.correction);
    }

    /// Une preuve a dit la clé, que `refus` (7023) nomme : un de ses morceaux peut être dans une tâche déjà fusionnée.
    /// Plus aucune main de la vague ne part, et rien d'elle ne se poussera. Rend `refus`, dont la correction le dit, et
    /// dont la preuve ne montre plus la clé : la forge et la relecture notent et disent celui que la vague garde.
    fn condamner_la_cle(&mut self, refus: Refus) -> Refus {
        let suite = if self.role == Role::Relance { RIEN_DE_PLUS_NE_PART } else { RIEN_NE_PART };
        let refus = Refus { correction: format!("{} {suite}", refus.correction), ..refus };
        let refus = masquer_le_refus(refus, self.profil.cle_a_chercher());
        self.cle_refusee.get_or_init(|| refus.clone());
        self.cle_dite.get_or_insert_with(|| refus.clone());
        refus
    }

    /// Refuse la tâche `k` : le refus se note au fil (`vague.refus`), avec `verif`, la fin de la sortie de la dernière
    /// preuve que Kraken a jouée pour elle, si elle a tourné (celle de la vague, ou la preuve propre d'une tâche quand
    /// il s'en est rejoué après elle), et l'issue est ce refus en clair. Si la note ne s'écrit pas, l'issue garde ce
    /// refus après celui qui a arrêté la vague.
    fn refuser(&mut self, k: usize, refus: Refus, verif: Option<String>) {
        let cle = self.profil.cle_a_chercher();
        let refus = masquer_le_refus(refus, cle);
        let verif = verif.map(|verif| masquer(&verif, cle));
        let clair = en_clair(&refus);
        let Refus { code, preuve, correction } = refus;
        let regle = code.regle().into();
        let note =
            Evenement::Refus { vague: self.id.clone(), main: k, code: code.numero(), regle, preuve, correction, verif };
        let issue = if self.noter(&note) { clair } else { self.hors_du_fil(&clair) };
        self.taches[k - 1] = Etat::Finie(Err(issue));
    }

    /// Pose dans `bac`, le bac de la tâche `k`, chaque fichier que le plan pose pour elle ([`poser_un_fichier`]), dans
    /// l'ordre du plan ; le temporaire de chacun est dans le dossier de Lydite, hors du bac. Un geste raté est le refus
    /// 7009, qui nomme le fichier : rien ne se pose ailleurs que dans ce bac.
    fn poser_les_fichiers(&self, k: usize, bac: &Path) -> Result<(), Refus> {
        let tache = &self.plan.taches[k - 1];
        for (rang, posee) in self.poses.iter().filter(|posee| posee.tache == tache.id).enumerate() {
            let temporaire = self.fil.dossier().join(format!("pose-{}-{k}-{rang}.tmp", self.id));
            poser_un_fichier(bac, &temporaire, &posee.fichier, &posee.octets).map_err(|vu| {
                let preuve = format!(
                    "{} ({}) : the file {} that the plan places is not placed in its sandbox: {}",
                    self.main(k),
                    tache.id,
                    en_ligne(&posee.fichier),
                    en_ligne(&vu)
                );
                let correction = "The task is refused without a retry, because Lydite could not place a file in its \
                                  sandbox: check that git writes there and that nothing blocks the path, then run it \
                                  again in a fresh wave.";
                Refus::new(Code::GitImpossible, preuve, correction)
            })?;
        }
        Ok(())
    }

    /// Le fichier des leçons de la main de `tache` (`dossier::ecrire_consigne`), s'il y en a : les leçons de la tâche
    /// (`lecons::donnees`) pour une main de tâche, la liste de toutes pour le découpeur et le relecteur (la vague a un
    /// juge). Aucun pour une main nue, ou sans leçon qui lui aille. Une écriture ratée est le refus 7012.
    fn fichier_des_lecons(&self, profil: &Profil, tache: &Tache) -> Result<Gardees, Refus> {
        let mut triees: Vec<&Lecon> = self.lecons.iter().collect();
        triees.sort_by(|a, b| a.nom.cmp(&b.nom));
        let donnees: Vec<&Lecon> = if profil.nue() {
            Vec::new()
        } else if self.juge.is_some() {
            triees.clone()
        } else {
            lecons::donnees(&self.lecons, tache.fichiers.as_deref())
        };
        let ecartees: Vec<&str> =
            triees.iter().filter(|lecon| !donnees.contains(lecon)).map(|lecon| lecon.nom.as_str()).collect();
        // L'empreinte notée est celle du texte donné à la main (`\r\n` ramenés à `\n` à la lecture), non celle des
        // octets du SKILL.md au commit de base quand il est en `\r\n`.
        let donnees_dites: Vec<String> =
            donnees.iter().map(|lecon| format!("{} {}", lecon.nom, empreinte(&lecon.texte))).collect();
        let texte = if profil.nue() {
            String::new()
        } else if self.juge.is_some() {
            lecons::texte_liste(&self.lecons)
        } else {
            let texte = lecons::texte_donne(&donnees);
            // Le réglage `sans-lecture` (clé `mesure`) retire la consigne de lecture, et garde le bloc des leçons.
            match texte.strip_prefix(&format!("{}\n", lecons::CONSIGNE_DE_LECTURE)) {
                Some(bloc) if profil.mesure().sans_lecture => bloc.to_string(),
                _ => texte,
            }
        };
        let (fichier, systeme) = if texte.is_empty() {
            (None, None)
        } else {
            (Some(ecrire_consigne(self.fil.dossier(), &texte, ARRET)?), Some(empreinte(&texte)))
        };
        Ok(Gardees { fichier, systeme, donnees: donnees_dites.join("\n"), ecartees: ecartees.join("\n") })
    }

    /// Le texte exact de la consigne de la tentative `precedente` de la tâche `tache`, calculé une fois, et gardé dans
    /// le dossier de Kraken (`dossier::ecrire_consigne`) : ses octets sont ceux qu'on note et qu'on envoie à la main.
    /// Une écriture ratée est le refus 7012.
    fn garder_la_consigne(
        &self,
        tache: &Tache,
        profil: &Profil,
        verifier: Option<&str>,
        precedente: Option<&str>,
    ) -> Result<String, Refus> {
        let juge = self.juge.is_some();
        let fichiers = tache.fichiers.as_deref();
        // Ses épingles, puis celles des autres tâches que ses `fichiers` couvrent (toutes, sans `fichiers`).
        let mut epingles = tache.empreintes.clone();
        for autre in self.plan.taches.iter().filter(|autre| autre.id != tache.id) {
            for (fichier, empreinte) in &autre.empreintes {
                let couvert = fichiers.is_none_or(|fichiers| fichiers.iter().any(|entree| couvre(entree, fichier)));
                if couvert && !epingles.iter().any(|(deja, _)| deja == fichier) {
                    epingles.push((fichier.clone(), empreinte.clone()));
                }
            }
        }
        let objectif = &tache.objectif;
        let rouge = tache.rouge.as_ref();
        // Les fichiers que Lydite pose dans son bac, dans l'ordre du plan : une ligne de plus, avant les épingles.
        let poses: Vec<String> = tache.poses.iter().map(|(fichier, _)| fichier.clone()).collect();
        let texte = consigne_de(
            profil,
            objectif,
            fichiers,
            &tache.exacts,
            &poses,
            &epingles,
            rouge,
            verifier,
            precedente,
            juge,
            self.plan.forme.as_deref(),
        );
        ecrire_consigne(self.fil.dossier(), &texte, ARRET)?;
        Ok(texte)
    }

    /// Le quota du jour (`profils/quota`, voir `lire_quota`), avant le départ d'une tentative de la tâche `profil` :
    /// sans fichier, rien ne se vérifie. Sinon la main ne part pas si son profil a une `api` sans `prix` pour son
    /// modèle de cette tentative, ni si la dépense estimée du jour UTC (`depense_du_jour`) atteint le quota, ni si le
    /// fichier ou le fil ne se lisent pas : un refus 6030 ou celui du fil. Le forfait et l'inconnu ne comptent pas.
    /// Sous la sorte `commande`, [`modeles_a_prix`] a déjà jugé chaque modèle avant la vague, quota ou non.
    fn sous_le_quota(&self, profil: &Profil, bac: &Path, verifier: Option<&str>, relance: bool) -> Result<(), Refus> {
        let kraken = self.fil.dossier();
        let Some(quota) = lire_quota(kraken)? else { return Ok(()) };
        if let Some(declaration) = profil.demande(bac, verifier, relance).declaration
            && declaration.fournisseur.is_some()
            && profil.prix(&declaration.modele).is_none()
        {
            let preuve = format!(
                "the profile names the provider {}, with no `prix` for the hand's model {}, under a set quota",
                declaration.fournisseur.unwrap_or_default(),
                declaration.modele
            );
            let correction = "Add this model and its prices to the profile's `prix` line, then accept the profile \
                              (lydite accept <profile>); or remove the quota file.";
            return Err(Refus::new(Code::Quota, preuve, correction));
        }
        jour_sous_le_quota(kraken, quota)
    }

    /// Les `main.usage` de la tentative `tentative` de la tâche `k` : voir [`usages_de`], sous le modèle et le profil
    /// de la tâche ; puis son `main.duree`, s'il y en a une ([`duree_de`]). Aucun pour une main brute : elle n'a ni
    /// modèle ni usage.
    fn usages(&self, k: usize, tentative: usize, constat: &Constat) -> Vec<Evenement> {
        let profil = profil_de(self.profil, &self.plan.taches[k - 1]);
        let Some(modele) = self.modele(k, &profil) else { return Vec::new() };
        let mut notes = usages_de(&self.id, k, tentative, modele, &profil, constat);
        notes.extend(duree_de(&self.id, k, tentative, constat));
        notes
    }

    /// Le modèle de la dernière tentative partie de la tâche `k`, sous `profil`, celui de la tâche ; `None` pour une
    /// main brute. Une relance porte l'erreur d'avant ; une tentative qui repart sur une coupure n'en est pas une.
    fn modele<'p>(&self, k: usize, profil: &'p Profil) -> Option<&'p str> {
        if self.precedentes[k - 1].is_some() { profil.relance() } else { profil.modele() }
    }

    /// Les jetons que dit la dernière tentative partie de la tâche `k`, une main de la sorte `commande`, valent son
    /// plafond de dépense, au prix du profil : son conducteur le tient lui-même, et peut ne pas le dire. Claude Code
    /// tient et dit celui des siennes.
    fn au_plafond(&self, k: usize, constat: &Constat) -> bool {
        let profil = profil_de(self.profil, &self.plan.taches[k - 1]);
        let prix = self.modele(k, &profil).and_then(|modele| profil.prix(modele));
        profil.commande().is_some()
            && prix.is_some_and(|prix| estimer(&constat.usage.jetons, &prix) >= profil.plancher())
    }

    /// Ce que la dernière tentative partie de la tâche `k` a coûté au plafond du lancement, d'après ce qu'elle a rendu
    /// ([`cout_de`]).
    fn cout(&self, k: usize, (constat, _, verdict, ..): &Rendu) -> u64 {
        if matches!(verdict, Err(Echec::Retenue(_))) {
            return 0;
        }
        let profil = profil_de(self.profil, &self.plan.taches[k - 1]);
        cout_de(self.modele(k, &profil).unwrap_or_default(), &profil, constat.as_ref())
    }

    /// Note l'événement au fil. Une note ratée arrête la vague, sur le refus 7012, dont la preuve nomme le fil :
    /// ensuite, plus rien ne se note, ce qui protège ce que le fil prouve (le compteur, les jetons et les échéances).
    /// Rend vrai si la note est écrite.
    fn noter(&mut self, evenement: &Evenement) -> bool {
        if self.arret.is_some() {
            return false;
        }
        let Err(erreur) = self.fil.noter(evenement) else { return true };
        self.arret = Some(Refus::new(Code::FilInjoignable, erreur.to_string(), ARRET));
        false
    }

    /// Note les heures de ces preuves (`vague.preuve`), dans l'ordre, après ce qui dit leur issue. Une heure ne prouve
    /// rien : sa note, ratée, se dit sur `erreur` et n'arrête pas la vague, dont l'issue d'aucune tâche ne change ; une
    /// `erreur` qui ne s'écrit pas non plus n'y change rien. Arrêtée, la vague n'en note plus.
    fn noter_les_preuves(&self, preuves: impl IntoIterator<Item = (Jouee, Heures)>, erreur: &mut dyn Write) {
        if self.arret.is_some() {
            return;
        }
        for (jouee, heures) in preuves {
            if let Err(vu) = self.fil.noter_preuve(&PreuveVague { vague: self.id.clone(), jouee, heures }) {
                let _ = writeln!(erreur, "lydite: the times of a proof are not noted: {vu}");
            }
        }
    }

    /// Note le `main.lancement` de la tentative `tentative` de la tâche `k`, dans `bac` : ce que `profil`, celui de la
    /// tâche, déclare pour elle, et les réglages du dépôt que le bac porte à cet instant. Si le profil nomme un
    /// fournisseur, le `main.fournisseur` de la même tentative suit, à chaque tentative et pour chaque main, copies
    /// et mains du découpeur, du relecteur et de la correction comprises. Une main brute (`Profil::faux`) ne déclare
    /// rien : rien n'est noté, et elle peut partir. Des réglages qui ne se lisent pas arrêtent la vague sur le même
    /// refus 7012 qu'une note ratée, car la note ne peut pas s'écrire. Rend vrai si la main peut partir.
    fn noter_lancement(
        &mut self,
        profil: &Profil,
        bac: &Path,
        k: usize,
        tentative: usize,
        verifier: Option<&str>,
        relance: bool,
    ) -> bool {
        let Some(declaration) = profil.demande(bac, verifier, relance).declaration else { return true };
        match reglages_du_bac(bac).map(|reglages| declaration.lancement_selon(&self.id, k, tentative, reglages)) {
            Ok(lancement) => {
                let fournisseur = declaration.fournisseur(&self.id, k, tentative);
                self.noter(&lancement) && fournisseur.iter().all(|note| self.noter(note))
            }
            Err(erreur) => {
                self.arret.get_or_insert_with(|| Refus::new(Code::FilInjoignable, erreur.to_string(), ARRET));
                false
            }
        }
    }

    /// Ce que le fil n'a pas reçu, gardé dans l'issue de sa tâche : le refus qui a arrêté la vague, puis `texte`, la
    /// sortie de sa main ou un refus qui ne s'est pas noté. Rien ne se perd.
    fn hors_du_fil(&self, texte: &str) -> String {
        match (&self.arret, texte) {
            (Some(arret), "") => en_clair(arret),
            (Some(arret), texte) => format!("{}\n{texte}", en_clair(arret)),
            (None, texte) => texte.to_string(),
        }
    }
}

/// Les `main.usage` d'une tentative : une ligne par modèle du détail de l'usage du `constat`, ou, sans détail, une
/// ligne du total sous `modele`, le modèle de la tentative ; aucune si l'usage est vide ([`Usage::est_vide`]). La base
/// de chaque ligne : quand Claude Code dit la sienne `list`, `Forfait` sous l'abonnement (`apiKeySource` `none`) et
/// `Estime` sous une clé d'Anthropic (toute autre source), et sa dépense est celle qu'il annonce ; `Estime` si le
/// profil donne un `prix` à ce modèle, ou, à défaut, au modèle de la tentative (sous un fournisseur, Claude Code
/// appelle aussi des modèles que la main ne nomme pas, que le fournisseur sert et facture), la ligne gardant son propre
/// nom (voir [`estimer`]) ; sinon `Inconnu`, à 0 : jamais le coût de Claude Code quand sa base n'est pas `list`. Un nom
/// de modèle que le fil ne lirait pas (vide, ou avec un blanc ou un caractère hors de l'ASCII) s'écrit `?`.
///
/// Une main de la sorte `commande` n'a qu'une ligne, son total sous `modele` : son conducteur n'appelle que lui, et les
/// noms qu'elle écrit n'entrent pas au fil. Partie, et sans compte lisible ou avec un compte qui se contredit
/// ([`compte_perdu`]), elle vaut au moins son plafond entier ([`Profil::plancher`]), quels que soient les jetons déjà
/// lus, et la ligne le dit (`au_plafond`). Un compte lisible à zéro, qui ne se contredit pas, ne coûte rien, ni une
/// main que son constat dit jamais partie.
fn usages_de(
    vague: &str,
    main: usize,
    tentative: usize,
    modele: &str,
    profil: &Profil,
    constat: &Constat,
) -> Vec<Evenement> {
    let Usage { jetons, micro_dollars, modeles, .. } = &constat.usage;
    let commande = profil.commande().is_some();
    let perdu = compte_perdu(modele, profil, constat);
    if constat.usage.est_vide() && !perdu {
        return Vec::new();
    }
    let total = [UsageModele { modele: modele.into(), jetons: *jetons, micro_dollars: *micro_dollars, base: None }];
    let lignes = if modeles.is_empty() || commande { &total[..] } else { &modeles[..] };
    // Le coût que Claude Code annonce ne vaut que pour une main qui ne parle pas à un fournisseur (le relecteur sous
    // `api_relecteur` compris) : chez un `api`, ce que la main dit de sa clé et de sa base ne compte pas.
    let annoncee = match constat.source_cle.as_deref() {
        Some(source) if !profil.parle_a_un_fournisseur() => {
            Some(if source == "none" { Base::Forfait } else { Base::Estime })
        }
        _ => None,
    };
    lignes
        .iter()
        .map(|ligne| {
            let (base, depense) = if let Some(base) = annoncee.filter(|_| ligne.base.as_deref() == Some("list")) {
                (base, ligne.micro_dollars)
            } else if let Some(prix) = profil.prix(&ligne.modele).or_else(|| profil.prix(modele)) {
                // Jamais les dollars qu'elle annonce : un montant absurde fermerait le quota du jour.
                (Base::Estime, estimer(&ligne.jetons, &prix).max(if perdu { profil.plancher() } else { 0 }))
            } else {
                (Base::Inconnu, 0)
            };
            let valide = !ligne.modele.is_empty() && ligne.modele.bytes().all(|octet| octet.is_ascii_graphic());
            let Jetons { entree, sortie, cache_ecrit, cache_lu, reflexion } = ligne.jetons;
            Evenement::Usage {
                vague: vague.into(),
                main,
                tentative,
                modele: if valide { ligne.modele.clone() } else { "?".into() },
                entree,
                sortie,
                cache_ecrit,
                cache_lu,
                reflexion,
                micro_dollars: depense,
                base,
                au_plafond: perdu,
            }
        })
        .collect()
}

/// Les dollars qu'annonce une main de la sorte `commande`, en micro-dollars : son total, ou la somme de son détail si
/// elle en dit plus. Chaque ligne du détail est arrondie au plus proche : ce que l'arrondi a pu ajouter s'ôte de la
/// somme, une demi-unité pour chacune qui en annonce.
fn dollars_annonces(usage: &Usage) -> u64 {
    let annoncent = usage.modeles.iter().map(|modele| modele.micro_dollars).filter(|dollars| *dollars > 0);
    let (lignes, du_detail) =
        annoncent.fold((0u64, 0u64), |(lignes, somme), dollars| (lignes + 1, somme.saturating_add(dollars)));
    usage.micro_dollars.max(du_detail.saturating_sub(lignes / 2))
}

/// Le compte d'une main de la sorte `commande`, partie, manque : son résultat ne le dit pas ([`Constat::compte`]), ou
/// se contredit, car il annonce plus de dollars que n'en valent ses jetons au prix du profil, ou son plafond atteint
/// quand ils valent moins. L'agent a alors dépensé ce que ses jetons ne disent pas. Faux pour toute autre main.
fn compte_perdu(modele: &str, profil: &Profil, constat: &Constat) -> bool {
    if profil.commande().is_none() || constat.jamais_partie {
        return false;
    }
    let vaut = profil.prix(modele).map_or(0, |prix| estimer(&constat.usage.jetons, &prix));
    !constat.compte || dollars_annonces(&constat.usage) > vaut || (constat.plafond && vaut < profil.plancher())
}

/// Ce qu'une main partie coûte au plafond du lancement, en micro-dollars : ce qu'elle dit avoir dépensé, tel que ses
/// `main.usage` le disent ([`usages_de`]), l'équivalent d'un abonnement compris. Si son compte manque
/// ([`Constat::depense_dite`], ou [`compte_perdu`] sous la sorte `commande`), si une de ses lignes n'a pas de base
/// connue, ou si elle n'a pas de constat (son fil d'exécution a paniqué), rien ne borne ce qui manque : elle vaut sa
/// part entière ([`Profil::plancher`]), ou ce que son constat garde de ce qu'elle a dit, si c'est plus. De même hors
/// d'un fournisseur si Claude Code annonce des jetons et aucun dollar : un montant qui ne se lit pas vaut zéro
/// ([`usage_du_resultat`](crate::coeur::protocole::usage_du_resultat)). Une main dont le programme n'est jamais parti
/// ne coûte rien. Rien d'ici n'entre au fil.
fn cout_de(modele: &str, profil: &Profil, constat: Option<&Constat>) -> u64 {
    let part = profil.plancher();
    let Some(constat) = constat else { return part };
    if constat.jamais_partie {
        return 0;
    }
    let commande = profil.commande().is_some();
    let compte = if commande { !compte_perdu(modele, profil, constat) } else { constat.depense_dite };
    let (mut dit, mut entier) = (0u64, compte);
    for usage in usages_de("", 1, 1, modele, profil, constat) {
        if let Evenement::Usage { micro_dollars, base, entree, sortie, cache_ecrit, cache_lu, .. } = usage {
            dit = dit.saturating_add(micro_dollars);
            // Une ligne sans jeton ne cache aucune dépense : une coupure de l'API en laisse une, au nom d'un modèle
            // qui n'existe pas.
            entier &= base != Base::Inconnu || [entree, sortie, cache_ecrit, cache_lu] == [0; 4];
        }
    }
    // Le total annoncé est aux prix de Claude Code : il ne vaut pas chez un fournisseur, sauf si le compte manque.
    let total = if commande { dollars_annonces(&constat.usage) } else { constat.usage.micro_dollars };
    let ailleurs = profil.parle_a_un_fournisseur();
    entier &= ailleurs || total > 0 || constat.usage.est_a_zero();
    match (entier, ailleurs) {
        (true, true) => dit,
        (true, false) => dit.max(total),
        (false, _) => part.max(dit).max(total),
    }
}

/// Ce que dit de sa dernière tentative une tâche qui allait repartir : son erreur, ou la coupure de l'API ; `None` si
/// elle n'a rien commencé.
fn derniere_erreur(precedente: Option<&str>, repartie: bool) -> Option<&str> {
    if repartie { Some("API outage") } else { precedente }
}

/// Le `main.duree` d'une tentative : la durée et les tours que Claude Code annonce ; aucun s'il ne dit ni l'un ni
/// l'autre.
fn duree_de(vague: &str, main: usize, tentative: usize, constat: &Constat) -> Option<Evenement> {
    let Usage { duree_ms, tours, .. } = constat.usage;
    (duree_ms.is_some() || tours.is_some()).then(|| Evenement::Duree {
        vague: vague.into(),
        main,
        tentative,
        duree_ms,
        tours,
    })
}

/// Le coût de ces jetons, en micro-dollars, au [`Prix`] d'un million de jetons : l'entrée, la sortie, le cache lu et le
/// cache écrit, chacun à son prix ; la réflexion ne se compte pas, la sortie la contient déjà. Arrondi au micro-dollar
/// supérieur (un quota ne se sous-estime pas) ; `u64::MAX` si cela ne tient pas.
fn estimer(jetons: &Jetons, prix: &Prix) -> u64 {
    let terme = |nombre: u64, prix: u64| u128::from(nombre) * u128::from(prix);
    let cout = [
        terme(jetons.entree, prix.entree),
        terme(jetons.sortie, prix.sortie),
        terme(jetons.cache_lu, prix.cache_lu),
        terme(jetons.cache_ecrit, prix.cache_ecrit),
    ]
    .into_iter()
    .fold(0u128, u128::saturating_add);
    u64::try_from(cout.div_ceil(1_000_000)).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
