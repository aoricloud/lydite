//! Kraken : ce que l'humain tape et lit ; l'usage est au README. Pour `lancer`, le code de sortie vaut 0 seulement si
//! chaque main est prise et sa prise constatée (Kraken a rejoué sa vérification), ou si chaque tâche d'une vague à plan
//! est assemblée ; 1 sinon : une prise déclarée (sans vérification, la main seule a dit `PREUVE: vert`) donne 1, comme
//! une main classée, et un refus de la forge pendant la vague aussi. Il vaut 2 pour un refus d'avant la vague, et si
//! le fil ne se lit pas. `lydite etat` y ajoute ses règles : découpage, relecture et CI verte, et le code 0 quand il
//! n'y a aucune vague, rien n'étant alors affirmé. Il vaut 3 pour un lancement interrompu : la dernière vague du fil
//! porte son `vague.lancement` et aucun `vague.fin`, et aucun lancement ne tient plus le dossier (le verrou se sonde un
//! instant) ; ce que le texte compte alors est partiel, et ses mains qui couraient se disent interrompues. Un fil
//! illisible et un sceau rompu (2) se jugent avant ; une dernière vague sans `vague.lancement` (un fil d'avant) se
//! lit comme avant. `lydite lancer` ne rend jamais 3. Deux règles de plus : `lydite status` ne rend jamais 0 tant qu'un
//! lancement tient le dossier (il le sonde avant de lire le fil, et finit son texte par « A launch is running: » ; le
//! lancement n'a peut-être pas encore ouvert sa vague, et le texte est alors celui de la vague d'avant) ; et pour
//! `status` comme pour `wait`, une dernière vague du fil qui a son `vague.fin` sur un code autre que 0 rend 1, même si
//! elle semble menée à bout. Sans `vague.fin` (un fil d'avant), la règle d'avant reste.
//!
//! `lydite attendre` attend la fin du lancement qui tient le dossier, puis, si le fil a au moins une note de plus
//! qu'à son départ, dit la dernière vague comme `lydite etat` et en rend le code : 0 si elle est menée à bout et
//! verte ; 1 si elle est rouge, ou finie sans son sceau de fin (un lancement tué, même sans note de plus) ; 2 si le fil
//! ne se lit pas ou si un sceau est rompu, si le lancement attendu n'a ouvert aucune vague ni fait avancer aucune
//! (aucune note de plus), et si, faute de dossier tenu comme de note neuve en 60 s, il n'y a rien à attendre ; 3 si le
//! lancement attendu est mort sans son `vague.fin`, avec ou sans note de plus, ce qui l'emporte sur le 1 du sceau de
//! fin. Une dernière vague sans sceau mais avec son `vague.fin` n'est pas un lancement tué : `wait` le dit avec le code
//! que le lancement a noté, et rend 1.
//!
//! Un déclaré ne s'affiche jamais comme un fait : il porte toujours son mot (« taken, declared, not proven: main-… »
//! dans `lancer`, « prise déclarée, non prouvée » et « mur exigé (déclaré) » dans `lydite etat`), et ne donne jamais le
//! code 0.
//!
//! Toute sortie en 2 est un refus (`erreur.rs`) : quatre lignes sur stderr, le code et son nom, la règle, la preuve et
//! la correction. `lydite` seul n'en est pas un : il accueille, sur stdout, et rend 0. La ligne de commande se lit par
//! `args_os` : aucun argument ne fait paniquer Kraken.

use std::env;
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use self::ligne::{Commande, options};
use crate::branchements::direct;
use crate::branchements::dossier;
use crate::branchements::git::{self, faire, geste};
use crate::branchements::github;
use crate::coeur::constats::{self, Rapport};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::json;
use crate::coeur::lecons;
use crate::coeur::plan;
use crate::coeur::plan::Plan;
use crate::coeur::profil::Profil;
use crate::coeur::remarques;
use crate::coeur::texte::en_ligne;
use crate::conduite::lancer::epreuve::Epreuve;
use crate::conduite::lancer::{Liens, Posee, base_du_depot, refuser_d_avance};
use crate::conduite::mener::{
    Geste, Lieu, decouper_cmd, exiger_le_mur_du_rapport, mener_sur, preparer, preparer_sans_main,
};
use crate::conduite::publication;
use crate::conduite::relecture;
use crate::conduite::relecture::Origine;
use crate::conduite::seuil::{self, Seuil};

pub(crate) mod doctor;
pub(crate) mod en_direct;
pub(crate) mod etat;
pub(crate) mod ligne;
pub(crate) mod memoire;
pub(crate) mod nouveau;

pub fn principal() -> ExitCode {
    let sortie = executer().unwrap_or_else(|refus| {
        eprintln!("{refus}");
        ExitCode::from(2)
    });
    avec_sa_fin(sortie)
}

/// À la sortie, pour toutes les sorties en un seul endroit : si ce processus a ouvert au moins une vague, il note au
/// fil le `vague.fin` de la dernière, avec le code qu'il rend (0, 1, ou 2 pour un refus). `ExitCode` ne dit pas son
/// nombre : il se compare à `SUCCESS` et à `FAILURE`, et tout autre est le 2 d'un refus. Une commande qui n'ouvre
/// aucune vague ne note rien. Une fin qui ne s'écrit pas se dit sur stderr et fait rendre 1 à la place de 0. Le direct
/// du lancement, s'il en a un, se retire ensuite : il ne vaut que tant que le lancement court.
fn avec_sa_fin(sortie: ExitCode) -> ExitCode {
    let code: u8 = if sortie == ExitCode::SUCCESS {
        0
    } else if sortie == ExitCode::FAILURE {
        1
    } else {
        2
    };
    let notee = dossier::noter_la_fin(code);
    direct::finir();
    match notee {
        Ok(()) => sortie,
        Err(e) => {
            eprintln!("the end of the launch is not written to the thread: {e}");
            if code == 0 { ExitCode::FAILURE } else { sortie }
        }
    }
}

/// Lit la ligne de commande et la joue. Tout refus sort par `Err` : `main` l'écrit sur stderr et sort en 2. Le plan
/// d'un `--plan` se lit dans `preparer`, une fois le mur éprouvé et avant tout bac ([`lire_plan`]) : un refus, et rien
/// n'est parti.
/// `--decouper` passe par `decouper_cmd` ; sinon `mener_sur` mène la vague, sa relecture et sa forge.
fn executer() -> Result<ExitCode, Refus> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let geste = |decoupe: bool| Geste { ancien_mot: args.first().is_some_and(|mot| mot == "lancer"), decoupe };
    let (profil, depot, dossier, plan, pr, decoupe, empreinte, posees) = match options(&args)? {
        Commande::Lancer(o) => {
            let gratuit = |profil: &Profil, dossier: &Path| {
                plafonner(dossier, profil, &o.profil, o.seuil, o.decouper && !o.observer)?;
                let plan = Plan::copies(&o.objectif, o.verifier.as_deref(), o.n);
                refuser_d_avance(profil, dossier, &plan).map(|()| plan)
            };
            let (profil, depot, dossier, plan) = preparer(geste(o.decouper), &o.profil, o.depot.as_deref(), gratuit)?;
            (profil, depot, dossier, plan, None, o.decouper.then_some(o), None, Vec::new())
        }
        Commande::Plan { profil: nom, plan, depot, pr, seuil } => {
            let gratuit = |profil: &Profil, dossier: &Path| {
                plafonner(dossier, profil, &nom, seuil, false)?;
                let (plan, _, empreinte, posees) = lire_plan(&plan, mode_du_plan(profil))?;
                // Comme `--issue` (6029) : avant tout bac et tout fil, un plan de rapport veut le mur exigé.
                exiger_le_mur_du_rapport(&plan, profil, &nom)?;
                refuser_d_avance(profil, dossier, &plan).map(|()| (plan, empreinte, posees))
            };
            let (profil, depot, dossier, (plan, empreinte, posees)) =
                preparer(geste(false), &nom, depot.as_deref(), gratuit)?;
            (profil, depot, dossier, plan, pr, None, Some(empreinte), posees)
        }
        Commande::Epreuve { profil, plan, depot, reference } => {
            return epreuve_cmd(&profil, &plan, depot.as_deref(), &reference);
        }
        Commande::Nouveau(demande) => return nouveau::nouveau_cmd(&demande),
        Commande::Accepter(nom) => return accepter_cmd(&nom),
        Commande::Profil(nom) => return profil_cmd(&nom),
        Commande::Doctor(nom) => return doctor::doctor_cmd(nom.as_deref()),
        Commande::Etat(forme) => return etat_cmd(forme),
        Commande::Arreter => return arreter_cmd(),
        Commande::Direct => return en_direct::direct_cmd(),
        Commande::Attendre(forme) => return attendre_cmd(forme),
        Commande::Memoire => return memoire::memoire_cmd(),
        Commande::Rappel(texte) => return memoire::rappel_cmd(&texte),
        Commande::LirePlan { fichier, decoupe } => return plan_cmd(&fichier, decoupe),
        Commande::LireRemarques { fichier } => return remarques_cmd(&fichier),
        Commande::LireConstats { rapport, plan } => {
            return constats_cmd(
                &rapport,
                plan.as_ref().map(|(identite, preuve)| (identite.as_str(), preuve.as_str())),
            );
        }
        Commande::LireLecons { dossier } => return lecons_cmd(&dossier),
        Commande::Version => return version_cmd(),
        Commande::Skill => return skill_cmd(),
        Commande::Aide(texte) => return ecrire(&texte),
    };
    if let Some(ecart) = non_commites(&depot) {
        eprintln!("{ecart}");
    }
    // Un sceau rompu ne refuse pas le lancement, qui ne tient compte d'aucun : l'exiger ferait mettre le fil de côté,
    // donc repartir de zéro la dépense que le quota compte. Mais ses vagues, payées, ne se verront pas : cela se dit
    // avant.
    if let Ok((_, _, Some(sceau))) = dossier::lire_scelle(&dossier) {
        etat::dire_le_sceau_rompu(&mut std::io::stderr(), &dossier, &sceau);
        eprintln!("a broken seal does not stop a launch, but lydite status shows no wave written to this thread");
    }
    let (gh, personnel) = (github::programme_gh(), env::home_dir());
    let lieu = Lieu {
        profil: &profil,
        depot: &depot,
        dossier: &dossier,
        gh: &gh,
        personnel: personnel.as_deref(),
        ci: github::ATTENTE_DE_LA_CI,
    };
    if let Some(o) = decoupe {
        return decouper_cmd(&lieu, &o);
    }
    // L'empreinte des octets du fichier de `--plan` : la vague du plan la porte à son `vague.lancement`. Le contenu des
    // fichiers que le plan pose arrive tel que `lire_plan` l'a lu, sans rien relire du disque.
    let liens = Liens { plan: empreinte.as_deref(), poses: &posees, ..Liens::default() };
    let Some(base) = pr else {
        return mener_sur(&lieu, &plan, &base_du_depot(&depot)?, liens, None, Origine::Plan);
    };
    let mut proposition = publication::avant_la_vague(&gh, &dossier, &depot, &base)?;
    proposition.proteger(profil.proteges());
    if profil.commande().is_some() {
        proposition.taire_le_journal();
    }
    if let Some(ecart) = proposition.ecart_de_head() {
        eprintln!("{ecart}");
    }
    mener_sur(&lieu, &plan, &proposition.base, liens, Some(&proposition), Origine::Plan)
}

/// Fixe le plafond du lancement, s'il en a un, avant toute preuve et toute main : le refus 6044 sinon
/// ([`seuil::fixer`]). `decoupe` : une main découpe d'abord le travail, puis un plan se joue.
fn plafonner(dossier: &Path, profil: &Profil, nom: &str, seuil: Option<Seuil>, decoupe: bool) -> Result<(), Refus> {
    seuil.map_or(Ok(()), |seuil| seuil::fixer(dossier, profil, nom, seuil, decoupe))
}

/// Ce que l'humain a changé dans le dépôt visé sans le commiter, tel que `git status` le liste, `None` s'il n'y a
/// rien : les bacs partent d'un commit. Un mot, jamais un refus ; un git qui ne le dit pas se dit aussi, et le
/// lancement continue. `--no-optional-locks` : sans lui, `git status` réécrit l'index de la personne et en prend le
/// verrou.
fn non_commites(depot: &Path) -> Option<String> {
    let args = ["--no-optional-locks", "status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=normal"];
    let statut = match faire(geste(depot, &args)) {
        Ok(statut) => statut,
        Err(vu) => return Some(format!("git does not say which changes are not committed: {}", en_ligne(vu.trim()))),
    };
    // Chaque entrée finit par NUL : deux lettres d'état, un blanc, puis le chemin.
    let chemins: Vec<String> = statut.split('\0').filter_map(|entree| entree.get(3..)).map(en_ligne).collect();
    let (nommes, reste) = chemins.split_at(chemins.len().min(3));
    let (sujet, verbe) = if chemins.len() == 1 { ("path", "has") } else { ("paths", "have") };
    let suite = if reste.is_empty() { String::new() } else { format!(" and {} more", reste.len()) };
    (!chemins.is_empty()).then(|| {
        format!(
            "{} {sujet} of the target repository {verbe} changes that are not committed, and the hands start from a \
             commit: {}{suite}",
            chemins.len(),
            nommes.join(", ")
        )
    })
}

/// Le mode où se lit le plan écrit à la main sous ce profil : celui de sa sorte, car un modèle s'y écrit comme son
/// fournisseur le donne. `lydite plan`, qui n'a pas de profil, lit en [`plan::Mode::Main`].
fn mode_du_plan(profil: &crate::coeur::profil::Profil) -> plan::Mode<'static> {
    if profil.commande().is_some() { plan::Mode::Commande } else { plan::Mode::Main }
}

/// `lydite rehearse` : les refus de `launch --plan`, sauf celui de la clé du fournisseur, ceux du conducteur (6011,
/// 6012) et celui du quota du jour (6030), qu'aucune main ne demande ; celui d'un plan né d'un rapport ou découpé d'une
/// issue, sous la sorte `commande` (6042), y est ; puis l'épreuve, dite sur stdout. Le code est 0 si chaque tâche passe
/// et que la branche finit sur la référence, 1 sinon.
fn epreuve_cmd(nom: &str, fichier: &Path, depot: Option<&Path>, reference: &str) -> Result<ExitCode, Refus> {
    let (profil, depot, dossier) = preparer_sans_main(nom, depot)?;
    let (plan, _, empreinte, poses) = lire_plan(fichier, mode_du_plan(&profil))?;
    exiger_le_mur_du_rapport(&plan, &profil, nom)?;
    let base = base_du_depot(&depot)?;
    // Une sortie fermée (`| head`) n'arrête pas l'épreuve, qui doit encore retirer ce qu'elle a posé.
    let mut dire = |ligne: &str| {
        let _ = writeln!(std::io::stdout(), "{ligne}");
    };
    dire(&format!("plan {} (sha256 {empreinte}) · profile {nom}", fichier.display()));
    let (depot, dossier, profil, plan, poses, base) = (&depot, &dossier, &profil, &plan, &poses, &base);
    let passe = Epreuve { depot, dossier, profil, plan, poses, base, reference }.jouer(&mut dire)?;
    Ok(if passe { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Les fichiers qu'un plan pose, au plus.
const POSES_MAX: usize = 64;

/// Un fichier que le plan pose pèse 4 Mio au plus.
const POSE_TAILLE_MAX: u64 = 4 * 1024 * 1024;

/// Le refus 6036 : ce qui est refusé (un fichier que le plan pose, ou le plan) et ce qui a été vu.
fn pose_refusee(sujet: impl std::fmt::Display, vu: impl std::fmt::Display) -> Refus {
    let preuve = format!("{sujet}: {vu}");
    let correction = "Put each file that the plan places, with the bytes whose SHA-256 the plan writes, at the same \
                      path under the folder `<plan file>.files/` next to the plan: a regular file, never a symbolic \
                      link, of 4 MiB at most; a plan places 64 files at most.";
    Refus::new(Code::FichierPoseRefuse, preuve, correction)
}

/// Le contenu des fichiers que le plan pose, dans l'ordre du plan : un plan sans `place` n'en lit aucun, n'ouvre rien.
/// Le dossier est `<fichier du plan>.files`, voisin du plan, et chaque fichier y a son chemin. Aucun lien symbolique
/// n'est suivi (le dossier, ses sous-dossiers, le fichier : `symlink_metadata`), le fichier ne passe pas 4 Mio (lu
/// borné, un octet de plus pour voir qu'il dépasse) et ses octets ont l'empreinte du plan. Le refus est 6036.
fn lire_poses(fichier_du_plan: &Path, plan: &Plan) -> Result<Vec<Posee>, Refus> {
    use std::io::Read;
    let total: usize = plan.taches.iter().map(|tache| tache.poses.len()).sum();
    if total == 0 {
        return Ok(Vec::new());
    }
    if total > POSES_MAX {
        let quoi = format!("it places {total} files, and {POSES_MAX} at most");
        return Err(pose_refusee("the plan", quoi));
    }
    let mut nom = fichier_du_plan.as_os_str().to_os_string();
    nom.push(".files");
    let racine = std::path::PathBuf::from(nom);
    // Le chemin est de la forme que `symlink_metadata` ne suit pas : un dossier ou un fichier ordinaire, sinon dit.
    let verifier = |chemin: &Path, dossier: bool| -> Result<(), String> {
        let ici = chemin.display();
        match std::fs::symlink_metadata(chemin) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!("{ici} is missing")),
            Err(e) => Err(format!("{ici} cannot be read: {e}")),
            Ok(vu) if vu.file_type().is_symlink() => Err(format!("{ici} is a symbolic link, which is not followed")),
            Ok(vu) if dossier && !vu.is_dir() => Err(format!("{ici} is not a folder")),
            Ok(vu) if !dossier && !vu.is_file() => Err(format!("{ici} is not a regular file")),
            Ok(_) => Ok(()),
        }
    };
    let mut posees = Vec::with_capacity(total);
    for tache in &plan.taches {
        for (fichier, empreinte) in &tache.poses {
            let refus = |vu: String| pose_refusee(format!("the file `{fichier}` that the plan places"), vu);
            let mut chemin = racine.clone();
            verifier(&chemin, true).map_err(refus)?;
            let noms: Vec<&str> = fichier.split('/').collect();
            for (rang, nom) in noms.iter().enumerate() {
                chemin.push(nom);
                verifier(&chemin, rang + 1 < noms.len()).map_err(refus)?;
            }
            let mut octets = Vec::new();
            let lu = std::fs::File::open(&chemin)
                .and_then(|ouvert| ouvert.take(POSE_TAILLE_MAX + 1).read_to_end(&mut octets));
            lu.map_err(|e| refus(format!("{} cannot be read: {e}", chemin.display())))?;
            if octets.len() as u64 > POSE_TAILLE_MAX {
                return Err(refus(format!("{} weighs more than 4 MiB", chemin.display())));
            }
            let vue = hex(&sha256(&octets));
            if vue != *empreinte {
                let quoi = format!("the SHA-256 of {} is {vue}, and the plan writes {empreinte}", chemin.display());
                return Err(refus(quoi));
            }
            posees.push(Posee { tache: tache.id.clone(), fichier: fichier.clone(), octets });
        }
    }
    Ok(posees)
}

/// Le plan du fichier, lu dans son mode, et les dépendances que Kraken y ajoute : ses octets, 1 Mo au plus et un de
/// plus pour voir qu'il dépasse (un fichier plus gros ne se lit pas en entier), puis `Plan::lire_en`. Le troisième
/// rendu est l'empreinte de ces octets, SHA-256 en 64 hexadécimaux minuscules : celle que `sha256sum <fichier>` donne.
/// Le quatrième est le contenu des fichiers que le plan pose ([`lire_poses`]), lu après le plan : rien pour un plan
/// sans `place`.
fn lire_plan(fichier: &Path, mode: plan::Mode<'_>) -> Result<(Plan, Vec<plan::Attente>, String, Vec<Posee>), Refus> {
    use std::io::Read;
    let mut octets = Vec::new();
    let borne = plan::TAILLE_MAX as u64 + 1;
    let lu = std::fs::File::open(fichier).and_then(|ouvert| ouvert.take(borne).read_to_end(&mut octets));
    lu.map_err(|e| {
        let preuve = format!("reading the plan {}: {e}", fichier.display());
        let correction = "Give --plan, or lydite plan, the path of a file that Lydite can read (a relative path \
                          starts from the current folder), then run again.";
        Refus::new(Code::EntreeSortie, preuve, correction)
    })?;
    let empreinte = hex(&sha256(&octets));
    let (plan, attentes) = Plan::lire_en(&octets, mode)?;
    let posees = lire_poses(fichier, &plan)?;
    Ok((plan, attentes, empreinte, posees))
}

/// `lydite plan [--decoupe] <fichier>` : lit le plan et écrit sur stdout chaque dépendance que Kraken ajoute. Le mode
/// découpé ne juge ni l'en-tête ni la casse, que seul le rejeu juge, ni un fichier protégé de toute main (6024), que la
/// relecture du plan pris juge (`decouper_cmd`).
fn plan_cmd(fichier: &Path, decoupe: bool) -> Result<ExitCode, Refus> {
    let mode = if decoupe { plan::Mode::Decoupe(None) } else { plan::Mode::Main };
    let (plan, attentes, _, posees) = lire_plan(fichier, mode)?;
    // Permis, et voulu : un plan sans tâche critique n'est pas relu. L'auteur doit le savoir ; rien sur stdout, où le
    // plugin Hermes lit une dépendance par ligne, et rien pour le découpeur.
    if !decoupe && !plan.taches.iter().any(|tache| tache.critique) {
        eprintln!("No task is critical: nothing in this plan is reviewed.");
    }
    // Même règle : sur stderr, pas pour le découpeur, et rien pour un plan qui ne pose aucun fichier. Les fichiers sont
    // déjà lus et leur empreinte vérifiée : `lire_plan` n'a rien rendu sinon.
    if !decoupe && !posees.is_empty() {
        let octets: usize = posees.iter().map(|posee| posee.octets.len()).sum();
        eprintln!("Placed files checked: {} ({octets} bytes).", posees.len());
    }
    ecrire(&attentes.iter().map(|attente| format!("{attente}\n")).collect::<String>())
}

/// `lydite remarques <fichier>` : lit le fichier comme Kraken lira celui du relecteur
/// (`remarques::lire_fichier`, puis la forme 2 que le juge exige), et ne fait rien d'autre : rien sur stdout.
fn remarques_cmd(fichier: &Path) -> Result<ExitCode, Refus> {
    let octets = relecture::lire_borne(fichier).map_err(|e| {
        let preuve = format!("reading the remarks {}: {e}", fichier.display());
        let correction = "Give lydite remarks the path of a file that Lydite can read (a relative path starts \
                          from the current folder), then run again.";
        Refus::new(Code::EntreeSortie, preuve, correction)
    })?;
    remarques::lire_fichier(&octets)?.exiger_la_forme_2().map(|_| ExitCode::SUCCESS)
}

/// Le refus 6038 : le rapport, ou le plan d'un constat, que le lecteur refuse. La preuve est ce que le lecteur a vu.
fn rapport_refuse(preuve: impl Into<String>) -> Refus {
    let correction = "Give lydite findings the report that `hermes security-review export` wrote (a regular file of \
                      4 MiB at most), and, for a plan, the id of a finding that its list keeps with --verify \
                      \"<proof>\", then run again.";
    Refus::new(Code::RapportRefuse, preuve, correction)
}

/// Le refus 6006 d'un rapport qu'on ne lit pas.
fn rapport_illisible(fichier: &Path, e: &std::io::Error) -> Refus {
    let preuve = format!("reading the report {}: {e}", fichier.display());
    let correction = "Give lydite findings the path of a file that Lydite can read (a relative path starts from the \
                      current folder), then run again.";
    Refus::new(Code::EntreeSortie, preuve, correction)
}

/// La pesée du rapport, sans suivre de lien : un fichier ordinaire de [`constats::OCTETS_MAXIMUM`] octets au plus.
/// Rend ce qu'elle a vu, que [`ouvrir_le_rapport`] compare au fichier qu'il ouvre. Un fichier qu'on ne pèse pas est le
/// refus 6006 ; un lien, ce qui n'est pas un fichier ordinaire, et un rapport trop gros sont le refus 6038.
fn peser_le_rapport(fichier: &Path) -> Result<std::fs::Metadata, Refus> {
    let ici = fichier.display();
    let vu = std::fs::symlink_metadata(fichier).map_err(|e| rapport_illisible(fichier, &e))?;
    if vu.file_type().is_symlink() {
        return Err(rapport_refuse(format!("the report {ici} is a symbolic link, which is not followed")));
    }
    if !vu.is_file() {
        return Err(rapport_refuse(format!("the report {ici} is not a regular file")));
    }
    if vu.len() > constats::OCTETS_MAXIMUM as u64 {
        return Err(rapport_refuse(constats::rapport_trop_gros()));
    }
    Ok(vu)
}

/// Le fichier ouvert est-il celui que la pesée a vu ? Sous Unix, le même `dev` et le même `ino`.
// raccourci : hors d'Unix, la pesée et le fichier ouvert ne se comparent que par leur forme et leur taille (l'index de
// fichier de Windows n'est pas stable dans la std) ; monter avec lui quand il le sera
#[cfg(unix)]
fn meme_fichier(vu: &std::fs::Metadata, ouvert: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (vu.dev(), vu.ino()) == (ouvert.dev(), ouvert.ino())
}

#[cfg(not(unix))]
fn meme_fichier(_vu: &std::fs::Metadata, _ouvert: &std::fs::Metadata) -> bool {
    true
}

/// L'ouverture du rapport que `vu` a pesé, et le jugement du fichier ouvert lui-même (`File::metadata`) : `File::open`
/// suit les liens, et le chemin a pu changer depuis la pesée. Le fichier ouvert est un fichier ordinaire, de la taille
/// bornée et, sous Unix, le même que celui de la pesée (`dev` et `ino`) ; sinon le refus 6038, qui dit que le fichier a
/// changé entre la pesée et l'ouverture. Un fichier qu'on n'ouvre pas est le refus 6006.
// raccourci : un tube nommé posé entre la pesée et l'ouverture bloque encore l'ouverture (l'extension coupe à 30 s) ;
// monter avec `O_NOFOLLOW | O_NONBLOCK` quand Lydite aura une façon portable de les poser
fn ouvrir_le_rapport(fichier: &Path, vu: &std::fs::Metadata) -> Result<std::fs::File, Refus> {
    let ouvert = std::fs::File::open(fichier).map_err(|e| rapport_illisible(fichier, &e))?;
    let (ouvert_vu, borne) = (ouvert.metadata().map_err(|e| rapport_illisible(fichier, &e))?, constats::OCTETS_MAXIMUM);
    if !ouvert_vu.is_file() || ouvert_vu.len() > borne as u64 || !meme_fichier(vu, &ouvert_vu) {
        let preuve = format!("the report {} changed between the weighing and the opening", fichier.display());
        return Err(rapport_refuse(preuve));
    }
    Ok(ouvert)
}

/// Les octets du flux, [`constats::OCTETS_MAXIMUM`] au plus et un de plus pour voir qu'il dépasse : le lecteur refuse
/// ce qui a grossi depuis la pesée, et un flux plus long ne se lit pas en entier.
fn octets_bornes(flux: impl std::io::Read) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut octets = Vec::new();
    flux.take(constats::OCTETS_MAXIMUM as u64 + 1).read_to_end(&mut octets)?;
    Ok(octets)
}

/// Les octets du rapport : un fichier ordinaire, jamais un lien suivi, de [`constats::OCTETS_MAXIMUM`] octets au
/// plus, pesé avant d'être ouvert, puis jugé une fois ouvert ([`ouvrir_le_rapport`]), et lu borné. Un fichier qu'on ne
/// lit pas est le refus 6006 ; un lien, ce qui n'est pas un fichier ordinaire, un rapport trop gros et un fichier
/// changé entre la pesée et l'ouverture sont le refus 6038.
fn lire_rapport(fichier: &Path) -> Result<Vec<u8>, Refus> {
    let vu = peser_le_rapport(fichier)?;
    let ouvert = ouvrir_le_rapport(fichier, &vu)?;
    octets_bornes(ouvert).map_err(|e| rapport_illisible(fichier, &e))
}

/// La liste d'un rapport lu, en un objet JSON sur une ligne, dans l'ordre du lecteur : les constats gardés (`id`,
/// `kind`, `state`, `severity`, `title`, `where`) et ceux qu'il écarte (`ref`, `why`). `json::ecrire` n'écrit que des
/// objets plats : chaque chaîne, un titre venu du rapport compris, passe par `json::chaine`.
fn liste_des_constats(rapport: &Rapport) -> String {
    let constats: Vec<String> = rapport
        .constats
        .iter()
        .map(|constat| {
            let lieux: Vec<String> = constat.lieux.iter().map(|lieu| json::chaine(lieu)).collect();
            format!(
                r#"{{"id":{},"kind":{},"state":{},"severity":{},"title":{},"where":[{}]}}"#,
                json::chaine(&constat.id),
                json::chaine(constat.sorte.nom()),
                json::chaine(&constat.etat),
                json::chaine(&constat.gravite),
                json::chaine(&constat.titre),
                lieux.join(",")
            )
        })
        .collect();
    let ecartes: Vec<String> = rapport
        .ecartes
        .iter()
        .map(|ecarte| {
            format!(r#"{{"ref":{},"why":{}}}"#, json::chaine(&ecarte.reference), json::chaine(&ecarte.pourquoi))
        })
        .collect();
    format!(
        r#"{{"scan":{},"findings":[{}],"set_aside":[{}]}}"#,
        json::chaine(&rapport.scan),
        constats.join(","),
        ecartes.join(",")
    )
}

/// Ce que `lydite findings` écrit sur stdout : la liste du rapport et sa fin de ligne, ou, avec l'identité d'un constat
/// et la preuve, le texte de `constats::plan_de`, tel quel. Une identité mal formée, absente du rapport ou écartée est
/// refusée en disant laquelle des trois.
fn texte_des_constats(fichier: &Path, plan: Option<(&str, &str)>) -> Result<String, Refus> {
    let rapport = constats::lire(&lire_rapport(fichier)?).map_err(rapport_refuse)?;
    let Some((identite, preuve)) = plan else {
        return Ok(liste_des_constats(&rapport) + "\n");
    };
    if !["hsf_", "cand_"].iter().any(|prefixe| constats::identite_de_forme(identite, prefixe)) {
        let vu: String = identite.chars().take(80).collect();
        return Err(rapport_refuse(format!(
            "the finding id {vu:?} is not well-formed: it is `hsf_` or `cand_` and 24 lowercase hexadecimal digits"
        )));
    }
    if let Some(constat) = rapport.constats.iter().find(|constat| constat.id == identite) {
        return constats::plan_de(constat, &rapport.scan, preuve).map_err(rapport_refuse);
    }
    Err(rapport_refuse(match rapport.ecartes.iter().find(|ecarte| ecarte.reference == identite) {
        Some(ecarte) => format!("the finding {identite} is set aside by the reader: {}", ecarte.pourquoi),
        None => format!("the finding {identite} is not in the report"),
    }))
}

/// `lydite findings <report> [--plan <id> --verify "<proof>"]` : lit le rapport comme le lecteur le lit et écrit sur
/// stdout sa liste, ou le plan du constat demandé, et rien d'autre.
fn constats_cmd(fichier: &Path, plan: Option<(&str, &str)>) -> Result<ExitCode, Refus> {
    ecrire(&texte_des_constats(fichier, plan)?)
}

/// Écrit `texte` sur stdout : la sortie d'une commande dont c'est tout le rendu ([`memoire::ecrire_d_un_bloc`]). Un
/// tube que plus personne ne lit n'est pas une faute ; une écriture ratée autrement (un disque plein), le refus 6006.
fn ecrire(texte: &str) -> Result<ExitCode, Refus> {
    memoire::ecrire_d_un_bloc(&mut std::io::stdout().lock(), texte.as_bytes())
}

/// `lydite lecons <dossier>` : lit chaque `.agents/skills/*/SKILL.md` du dépôt de ce dossier, dans l'ordre des noms, et
/// n'écrit rien si toutes sont justes, hors une ligne sur stderr qui nomme les savoir-faire ordinaires
/// (`lecons::est_une_lecon`), qu'elle ne juge pas. Sinon, le refus de la première fausse, avec son fichier et sa
/// ligne. Un `SKILL.md` qui est un lien symbolique est refusé aussi, quoi qu'il vise : la vague lit de git le texte du
/// lien, pas sa cible. Un dossier qui existe sans `.agents/skills`, dans un dépôt git dont la racine en a un (un
/// sous-dossier du dépôt), lit les leçons de cette racine : c'est elles que lit un lancement parti de ce sous-dossier.
/// Sinon un dossier sans `.agents/skills`, ou un sous-dossier sans `SKILL.md`, n'a aucune leçon à lire ; un dossier qui
/// n'existe pas est le refus 6006, comme un sous-dossier d'un dépôt (un `.git` est au-dessus de lui) dont git refuse de
/// dire la racine : le dossier d'un autre propriétaire, un dépôt cassé.
fn lecons_cmd(depot: &Path) -> Result<ExitCode, Refus> {
    use std::io::Read;
    let illisible = |chemin: &Path, e: std::io::Error| {
        let preuve = format!("reading the lessons {}: {e}", chemin.display());
        let correction = "Give lydite lessons the folder of a repository whose `.agents/skills` can be read (a \
                          relative path starts from the current folder), then run again.";
        Refus::new(Code::EntreeSortie, preuve, correction)
    };
    let mut skills = depot.join(".agents").join("skills");
    let entrees = match std::fs::read_dir(&skills) {
        Ok(entrees) => entrees,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && depot.is_dir() => {
            skills = match git::racines(depot) {
                Ok((racine, _)) => racine.join(".agents").join("skills"),
                // Le texte de git suit la langue de la personne, et il dit d'un `.git` cassé ce qu'il dit d'un dossier
                // hors de tout dépôt : c'est la présence d'un `.git` qui tranche.
                Err(refus) => {
                    let ici = depot.canonicalize().map_err(|e| illisible(depot, e))?;
                    // Sauf si ce dossier est la racine : on vient de voir qu'elle n'a aucune leçon.
                    if ici.ancestors().find(|lieu| lieu.join(".git").exists()).is_some_and(|racine| racine != ici) {
                        return Err(illisible(&skills, std::io::Error::other(refus.preuve)));
                    }
                    return Ok(ExitCode::SUCCESS);
                }
            };
            match std::fs::read_dir(&skills) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(ExitCode::SUCCESS),
                lues => lues.map_err(|e| illisible(&skills, e))?,
            }
        }
        Err(e) => return Err(illisible(&skills, e)),
    };
    let mut dossiers = Vec::new();
    for entree in entrees {
        let entree = entree.map_err(|e| illisible(&skills, e))?;
        if entree.file_type().map_err(|e| illisible(&entree.path(), e))?.is_dir() {
            dossiers.push(entree.file_name());
        }
    }
    dossiers.sort();
    let mut ordinaires = Vec::new();
    for nom in dossiers {
        let fichier = skills.join(&nom).join("SKILL.md");
        if fichier.is_symlink() {
            let preuve = format!("{} : it is a symbolic link, which a wave does not follow", fichier.display());
            let correction = "Remove the link, or put in its place an ordinary file that holds the lesson or the \
                              skill, then run again.";
            return Err(Refus::new(Code::LeconMalFormee, preuve, correction));
        }
        let mut octets = Vec::new();
        let borne = lecons::LECTURE_MAX as u64;
        match std::fs::File::open(&fichier).and_then(|ouvert| ouvert.take(borne).read_to_end(&mut octets)) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(illisible(&fichier, e)),
        }
        if !lecons::est_une_lecon(&octets) {
            ordinaires.push(nom.to_string_lossy().into_owned());
            continue;
        }
        lecons::lire(&nom.to_string_lossy(), &octets).map_err(|refus| {
            Refus::new(refus.code, format!("{} : {}", fichier.display(), refus.preuve), refus.correction)
        })?;
    }
    // Les savoir-faire ordinaires se disent sur stderr, une fois toutes les leçons lues : le reste est juste.
    if let Some(dits) = lecons::ordinaires_dits(&ordinaires) {
        eprintln!("{dits}");
    }
    Ok(ExitCode::SUCCESS)
}

/// La skill de pilotage, liée au binaire : le fichier du plugin Hermes reste sa seule source, lu à ce chemin.
const SKILL: &str = include_str!("../hermes/skills/driving-lydite/SKILL.md");

/// `lydite skill` : écrit sur stdout la skill de ce binaire, telle quelle. Elle ne lit ni profil, ni dossier de
/// Lydite, ni dépôt, et n'écrit rien d'autre : elle marche partout.
fn skill_cmd() -> Result<ExitCode, Refus> {
    ecrire(SKILL)
}

/// `lydite accepter <nom>` : lit et valide le profil du dossier de Kraken, écrit l'empreinte qu'il accepte, puis dit à
/// l'humain ce qu'il vient d'accepter : le texte du profil et son empreinte, puis celle de son conducteur s'il en a un,
/// ou qu'il ne se lit pas. L'accord du conducteur s'efface d'abord et s'écrit en dernier : si l'un des deux derniers
/// gestes rate, aucun contenu du conducteur n'est accepté ; si l'effacement rate, rien n'a changé.
fn accepter_cmd(nom: &str) -> Result<ExitCode, Refus> {
    let dossier = dossier::dossier()?;
    dossier::oublier_le_conducteur(nom, &dossier)?;
    let (texte, empreinte) = dossier::accepter(nom, &dossier)?;
    let du_conducteur = dossier::accepter_le_conducteur(nom, &dossier)?.map_or_else(String::new, |ligne| ligne + "\n");
    ecrire(&format!("{}\nfingerprint: {empreinte}\n{du_conducteur}", texte.trim_end()))
}

/// `lydite profil <nom>` : charge le profil comme `lancer` (le fichier ou l'intégré, puis l'empreinte acceptée) et
/// écrit sur stdout ce que la main recevra, une rangée par ligne. Rien d'autre n'est lu ni écrit.
fn profil_cmd(nom: &str) -> Result<ExitCode, Refus> {
    let profil = dossier::charger_dans(nom, &dossier::dossier()?)?;
    profil.garder_selon(dossier::lire_empreinte)?;
    ecrire(&(profil.rangees().join("\n") + "\n"))
}

fn etat_cmd(forme: etat::Forme) -> Result<ExitCode, Refus> {
    etat::etat_en(forme, &dossier::dossier()?)
}

/// Ce que `lydite stop` écrit quand un lancement court.
const ARRET_DEMANDE: &str = "\
Stop asked. No new task starts, and no failed one is retried.
Nothing is killed: the hands at work finish. The merged tasks that the plan marks
critical are then reviewed and corrected, unless the API refused the key that the
reviewer would use, or the launch has no room left under its ceiling. If you gave
--pr, what is merged is published, unless the review stops it. The launch can take
hours to end:
`lydite status --live` says where it stands.
";

/// Ce que `lydite stop` écrit quand personne ne tient le dossier.
const NUL_LANCEMENT: &str = "\
No launch holds this state folder: nothing to stop. A launch that has just
started takes it after its first checks: if there is one, try again.
";

/// `lydite stop` : demande au lancement qui tient le dossier de s'arrêter en douceur, et n'attend pas sa fin. Sans
/// lancement, rien ne se pose, et le code est 1.
fn arreter_cmd() -> Result<ExitCode, Refus> {
    let dossier = dossier::dossier()?;
    if !dossier::sonder(&dossier)? {
        return ecrire(NUL_LANCEMENT).map(|_| ExitCode::FAILURE);
    }
    dossier::demander_l_arret(&dossier)?;
    ecrire(ARRET_DEMANDE)
}

/// `lydite attendre` : attend la fin du lancement qui tient le dossier, puis dit la dernière vague comme `etat`.
fn attendre_cmd(forme: etat::Forme) -> Result<ExitCode, Refus> {
    let depart = Instant::now();
    etat::attendre_dans(forme, &dossier::dossier()?, depart, etat::DELAI_D_OUVERTURE, etat::PAUSE_DE_L_ATTENTE)
}

/// `lydite --version` : dit la version du binaire, lue de `CARGO_PKG_VERSION` du `Cargo.toml`, sur stdout.
fn version_cmd() -> Result<ExitCode, Refus> {
    ecrire(concat!("lydite ", env!("CARGO_PKG_VERSION"), "\n"))
}

#[cfg(test)]
mod tests;
