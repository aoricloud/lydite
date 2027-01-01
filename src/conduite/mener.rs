//! La conduite de la vague : ce que `lancer` lit avant de partir, la vague, sa relecture et sa forge.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{self, Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::branchements::dossier;
use crate::branchements::git;
use crate::branchements::github;
use crate::branchements::muree::{self, Echec, Essai};
use crate::branchements::srt;
use crate::coeur::erreur::{Code, Refus, nommee};
use crate::coeur::fil::{Evenement, SceauVague};
use crate::coeur::lecons::Lecon;
use crate::coeur::plan::{Mode, Plan};
use crate::coeur::profil::Profil;
use crate::coeur::texte;
use crate::conduite::decoupage;
use crate::conduite::decoupage::Decoupage;
use crate::conduite::lancer::{Liens, Menee, base_du_depot, dossiers_ecrits_en_entier, duree_du_bail};
use crate::conduite::lancer::{lancer_avec, poses_posables};
use crate::conduite::publication;
use crate::conduite::publication::Proposition;
use crate::conduite::relecture::{Origine, Prise, Relue, Seconde, relire, relire_issue};
use crate::conduite::seuil::Seuil;
use crate::conduite::tentative::Pris;

/// Ce que `lancer` demande.
#[derive(Debug, PartialEq)]
pub(crate) struct Options {
    pub(crate) profil: String,
    pub(crate) objectif: String,
    pub(crate) n: usize,
    pub(crate) verifier: Option<String>,
    pub(crate) depot: Option<PathBuf>,
    /// `--decouper` : une main découpe l'objectif en un plan, que la vague joue.
    pub(crate) decouper: bool,
    /// `--observer`, avec `--decouper` : le plan se montre sans que rien se construise.
    pub(crate) observer: bool,
    /// `--pr`, avec `--decouper` : la branche du distant, base de la PR de la vague.
    pub(crate) pr: Option<String>,
    /// `--issue <n>`, avec `--decouper` : l'issue du distant `origin` que la main découpe, à la place d'un objectif
    /// tapé (`objectif` est alors vide).
    pub(crate) issue: Option<u64>,
    /// `--ceiling` et `--review-reserve`, ensemble : le plafond du lancement (`seuil.rs`).
    pub(crate) seuil: Option<Seuil>,
}

/// Ce qu'une vague de `lancer` tient de `preparer` et de son environnement : le profil, le dépôt visé, le dossier de
/// Kraken, et, pour sa forge, `gh`, le dossier personnel que la règle de publication cherche, et la lecture de sa CI.
pub(crate) struct Lieu<'a> {
    pub(crate) profil: &'a Profil,
    pub(crate) depot: &'a Path,
    pub(crate) dossier: &'a Path,
    pub(crate) gh: &'a OsStr,
    pub(crate) personnel: Option<&'a Path>,
    pub(crate) ci: (Duration, Duration),
}

/// Ce que `lancer` lit avant de partir : le dossier de Kraken, le dépôt visé (le dossier courant par défaut) et le
/// profil, rendus bornés et prêts à lancer. Tout refus sort avant tout bac et tout fil, le premier qui s'applique, dans
/// cet ordre :
///
/// 1. le dossier : `LYDITE_DOSSIER` relatif (6004), ou aucun dossier à tirer de l'environnement (6005) ;
/// 2. le dépôt : son chemin absolu (6006), un dossier qui existe (6002), avant tout geste git ;
/// 3. git : il connaît le dépôt (6003, sa sortie en preuve) et se lance (6006) ;
/// 4. le dossier est hors du dépôt visé (6015) ;
/// 5. le profil : son nom (6007), son fichier (6008, 6009, 6010) ou le profil intégré du même nom, sinon inconnu
///    (6001) ;
/// 6. son empreinte est celle qu'a acceptée `lydite accepter`, le profil intégré comme un fichier (6011, 6012) ;
/// 7. le dossier et les dossiers de connexion de Claude (`CLAUDE_CONFIG_DIR` s'il est posé, puis le `.claude` du
///    dossier personnel), et le dossier de configuration de gh s'il est hors du défaut (`GH_CONFIG_DIR`, sinon
///    `XDG_CONFIG_HOME`), s'écrivent dans une règle de permission (6023), et aucune `lecture` ne recouvre l'un d'eux
///    (6009) ; juste après, les fichiers où cargo garde ses jetons (`credentials.toml` et l'ancien `credentials`,
///    dans le `.cargo` du dossier personnel et dans le dossier que nomme `CARGO_HOME`, ceux qui existent :
///    `jetons_de_cargo`) se ferment aux commandes de la main et de la preuve, même sous une `lecture` qui rouvre
///    leur dossier. Un chemin qui ne se ferme pas est le refus 6023, et une `lecture` qui nomme l'un de ces fichiers,
///    le refus 6009 (`Profil::fermer_les_jetons`) ;
///    sous la sorte `commande`, une `lecture` qui montre un fichier où un agent range ses clés (`.env`, `auth.json`,
///    à la racine de ce qu'elle nomme : `dossier::fichier_de_cles`) est de même le refus 6009
///    (`Profil::sans_fichier_de_cles`), pour un lancement comme pour une épreuve ;
/// 8. sous la sorte `commande`, ce que le lancement demande et que cette sorte ne fait pas est le refus 6042, avant sa
///    clé et avant tout mur ([`Geste`]) ;
/// 9. si le profil nomme un fournisseur, la variable d'environnement que `cle` nomme est posée et non vide (6027) : sa
///    valeur est la clé de ses mains, et n'est lue qu'ici ; puis, sous la sorte `commande`, le conducteur, qui la
///    recevra, est celui que l'humain a accepté (6011, 6012 : `Profil::garder_le_conducteur`) ;
/// 10. sous un mur exigé, avant toute main et avant l'épreuve de la base (6028, voir `srt::eprouver_le_mur`) :
///     srt (`LYDITE_SRT` s'il est posé, lu ici) joue `true` sous des réglages de rejeu ;
/// 11. les refus du plan et de sa dépense que `gratuit` juge, qui ne lancent rien ;
/// 12. un profil de la sorte `commande` (`Profil::commande`) est le refus 6042 : tout ce qui garde un profil Claude
///     Code l'a gardé avant, et aucune main de cette sorte ne part dans cette version ;
/// 13. son conducteur forme son agent à blanc, dans le mur de sa main (6045, ou 6028 si ce mur-là ne se forme pas,
///     voir `muree::a_blanc`) : pour `lydite doctor` seulement, tant que l'étape 12 arrête tout lancement
///     avant.
///
/// Le profil se lit après le dépôt : il vit dans le dossier de Kraken, qu'on sait alors hors du dépôt visé.
///
/// L'exécutable de Lydite se résout ici, une fois : `env::current_exe()`, puis `fs::canonicalize`, le fichier réel au
/// bout des liens. Le profil le garde, et sous un mur exigé ses commandes le lisent, lui seul (voir
/// `Profil::avec_lydite`) : un `lydite` installé sous le dossier personnel, fermé, se lancerait sinon pas, et les
/// preuves prêtées qui l'appellent par son nom échoueraient. S'il ne se résout pas, rien n'est prêté de plus, et ce
/// n'est pas un refus.
pub(crate) fn preparer<T>(
    geste: Geste,
    profil: &str,
    depot: Option<&Path>,
    gratuit: impl FnOnce(&Profil, &Path) -> Result<T, Refus>,
) -> Result<(Profil, PathBuf, PathBuf, T), Refus> {
    preparer_pour(Usage::Lancer(geste), profil, depot, &mut None, gratuit)
}

/// [`preparer`] pour l'épreuve d'un plan, qui ne lance aucune main : les étapes 8, 9 et 11 à 13 en moins, la clé du
/// fournisseur ne se lit pas, son absence n'est pas un refus, le conducteur ne se regarde pas, et un profil de la sorte
/// `commande` reste ouvert.
pub(crate) fn preparer_sans_main(profil: &str, depot: Option<&Path>) -> Result<(Profil, PathBuf, PathBuf), Refus> {
    let (profil, depot, dossier, ()) = preparer_pour(Usage::Eprouver, profil, depot, &mut None, |_, _| Ok(()))?;
    Ok((profil, depot, dossier))
}

/// [`preparer`] pour `lydite doctor`, depuis le dossier courant, avec ce que l'essai à blanc du conducteur a dit s'il
/// s'est bien joué, même quand un refus suit.
pub(crate) fn preparer_pour_doctor(profil: &str) -> (Result<Profil, Refus>, Option<Essai>) {
    let mut essai = None;
    let prepare = preparer_pour(Usage::Doctor, profil, None, &mut essai, |_, _| Ok(()));
    (prepare.map(|(profil, ..)| profil), essai)
}

/// Ce qu'un lancement demande, et qu'une main de la sorte `commande` ne fait pas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Geste {
    /// La ligne dit `lancer`, et non `launch` : c'est ce que tapent les greffons déjà installés, écrits quand toute
    /// main était Claude Code. Cette sorte ne part que par le mot neuf, que tape la personne.
    pub(crate) ancien_mot: bool,
    /// `--split`, donc `--issue` aussi : la main tient la clé de son fournisseur et parle au réseau, et le texte d'un
    /// tiers n'a rien à y faire.
    pub(crate) decoupe: bool,
}

impl Geste {
    /// Le refus 6042 de ce geste sous le profil `nom`, de la sorte `commande`.
    fn permis_a_la_commande(self, nom: &str) -> Result<(), Refus> {
        let refus = |vu: &str, correction: String| {
            let preuve = format!("the profile {nom} is of the kind `commande`, and {vu}");
            Err(porte_fermee(Refus::new(Code::SorteRefusee, preuve, correction)))
        };
        if self.decoupe {
            let correction = "This kind of hand takes no --split, hence no --issue. Describe the work in a plan file \
                              and launch it with --plan <file>, or use a profile whose hands are Claude Code.";
            return refus("only a Claude Code hand splits an objective", correction.into());
        }
        if self.ancien_mot {
            let vu = "its hands start only by the word `launch`, where this line says `lancer`";
            return refus(vu, format!("Type it in a terminal: lydite launch {nom}, then the rest of the same line."));
        }
        Ok(())
    }
}

/// Ce refus, dont la correction dit de plus que la suivre ne ferait pas partir une main : elle vient avant la porte.
// S'efface avec elle, le jour où une main de cette sorte part.
fn porte_fermee(refus: Refus) -> Refus {
    let correction = format!("{} This version still starts no hand of the kind `commande` (6042).", refus.correction);
    Refus { correction, ..refus }
}

/// Pour qui [`preparer_pour`] prépare.
#[derive(Clone, Copy, PartialEq)]
enum Usage {
    Lancer(Geste),
    Eprouver,
    Doctor,
}

/// Les étapes de [`preparer`] : la huitième pour un lancement seulement, la neuvième et les deux dernières pour lui et
/// pour `doctor`. `gratuit` est la onzième, dont il rend ce qu'elle a lu ; `essai` reçoit ce que dit la treizième.
fn preparer_pour<T>(
    usage: Usage,
    profil: &str,
    depot: Option<&Path>,
    essai: &mut Option<Essai>,
    gratuit: impl FnOnce(&Profil, &Path) -> Result<T, Refus>,
) -> Result<(Profil, PathBuf, PathBuf, T), Refus> {
    let mains = usage != Usage::Eprouver;
    let config = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let gh = dossier_de_gh(|nom| env::var_os(nom));
    let lydite = env::current_exe().and_then(fs::canonicalize).ok();
    let personnel = env::home_dir();
    let (mut profil, depot, dossier) = preparer_dans(
        profil,
        depot,
        dossier::dossier()?,
        config.as_deref(),
        gh.as_deref(),
        personnel.as_deref(),
        lydite,
    )?;
    profil.fermer_les_jetons(jetons_de_cargo(env::var_os("CARGO_HOME"), personnel.as_deref()), personnel.as_deref())?;
    profil.sans_fichier_de_cles(personnel.as_deref(), dossier::fichier_de_cles)?;
    if let (Usage::Lancer(geste), Some(nom)) = (usage, profil.commande()) {
        geste.permis_a_la_commande(nom)?;
    }
    if mains {
        profil.fournir(|variable| env::var_os(variable))?;
        profil.garder_le_conducteur(dossier::lire_empreinte, dossier::empreinte_du_fichier)?;
    }
    if let Some(srt) = env::var_os("LYDITE_SRT") {
        profil.avec_srt(srt);
    }
    srt::eprouver_le_mur(&profil, &dossier)?;
    let lu = gratuit(&profil, &dossier).map_err(|refus| match profil.commande() {
        Some(_) => porte_fermee(refus),
        None => refus,
    })?;
    // raccourci : aucune main d'un profil de la sorte `commande` ne part dans cette version ; la porte s'ouvrira quand
    // le mur, la clé et les comptes de Lydite tiendront aussi cette sorte, et `tests/porte.rs` s'effacera alors : de ce
    // bloc, il ne restera que l'essai à blanc, pour un lancement comme pour `doctor`, avant toute main.
    // L'accord du conducteur ne se lit qu'ici, une fois par lancement : `muree` doit le recomparer avant chaque main,
    // et lancer les octets comparés, jamais le fichier, qui peut changer pendant qu'elle tourne
    if let Some(nom) = profil.commande().filter(|_| mains) {
        let preuve =
            format!("the profile {nom} is of the kind `commande`, and this version starts no hand of this kind");
        let correction = format!(
            "Launch under a profile of the kind `claude`. With this one, `lydite profile {nom}` shows its main \
             settings, and `lydite rehearse {nom} --plan <file> --reference <commit>` plays a plan without a hand."
        );
        let porte = Refus::new(Code::SorteRefusee, preuve, correction);
        if usage == Usage::Doctor {
            *essai = Some(essayer_le_conducteur(&profil, &dossier)?);
        }
        return Err(porte);
    }
    Ok((profil, depot, dossier, lu))
}

/// Joue à blanc le conducteur de `profil` ([`muree::a_blanc`]). Un mur qui ne se forme pas est le refus 6028 ; un
/// conducteur qui ne forme pas son agent, ou dont le programme n'est pas dans ce mur, le refus 6045.
fn essayer_le_conducteur(profil: &Profil, dossier: &Path) -> Result<Essai, Refus> {
    muree::a_blanc(profil, dossier).map_err(|echec| match echec {
        Echec::Mur(erreur) => srt::refus_du_mur_de_la_main(erreur),
        Echec::Conducteur(erreur) => {
            let nom = profil.commande().unwrap_or_default();
            let conducteur = profil.conducteur().map_or(Path::new(""), |(_, conducteur, _)| conducteur).display();
            let preuve =
                format!("the conductor {conducteur} does not form its agent in the wall of the hand: {erreur}");
            let correction = format!(
                "Read what it says. A `programme` that is not on this machine is to be installed, or its line \
                 corrected. A folder that the agent needs and that this wall closes is opened by `lecture`: name it \
                 there. A profile or a conductor that changed is accepted again: lydite accept {nom}. A conductor \
                 answers `--check` with one `result` line, as conducteurs/hermes.py does, from a request with \
                 neither `cle` nor `consigne`. Then: lydite doctor {nom}"
            );
            Refus::new(Code::ConducteurNePartPas, preuve, correction)
        }
    })
}

/// Le dossier de configuration de gh tel que gh le résout sous Linux, `lire` cherchant une variable d'environnement par
/// son nom : `GH_CONFIG_DIR` s'il est posé et non vide, sinon `$XDG_CONFIG_HOME/gh` si `XDG_CONFIG_HOME` est posé et
/// non vide, sinon `None` : le défaut, `~/.config/gh`, est sous le dossier personnel, déjà fermé aux mains.
fn dossier_de_gh(lire: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let posee = |nom: &str| lire(nom).filter(|valeur| !valeur.is_empty()).map(PathBuf::from);
    posee("GH_CONFIG_DIR").or_else(|| posee("XDG_CONFIG_HOME").map(|xdg| xdg.join("gh")))
}

/// Les fichiers où cargo garde ses jetons de crates.io (`cargo login`), ceux qui existent et sont des fichiers, chacun
/// une fois, dans cet ordre : `credentials.toml` puis l'ancien `credentials`, dans le `.cargo` du dossier personnel,
/// puis les deux mêmes dans le dossier que nomme `CARGO_HOME` (`cargo_home`), s'il est posé et non vide, rendu absolu.
/// Seule leur existence se regarde : ils ne s'ouvrent jamais.
// raccourci : ne se voient pas un jeton écrit dans le `config.toml` de cargo, un jeton rangé après le départ de la
// vague, ni ceux d'autres outils (npm, pip) ; monter (les chercher aussi) si une main doit s'en voir fermer d'autres
fn jetons_de_cargo(cargo_home: Option<OsString>, personnel: Option<&Path>) -> Vec<PathBuf> {
    let d_office = personnel.map(|personnel| personnel.join(".cargo"));
    let nomme = cargo_home.filter(|dossier| !dossier.is_empty()).and_then(|dossier| path::absolute(dossier).ok());
    let mut jetons: Vec<PathBuf> = Vec::new();
    for dossier in d_office.into_iter().chain(nomme) {
        for nom in ["credentials.toml", "credentials"] {
            let fichier = dossier.join(nom);
            if fichier.is_file() && !jetons.contains(&fichier) {
                jetons.push(fichier);
            }
        }
    }
    jetons
}

/// `preparer` à partir du dossier de Kraken, de `CLAUDE_CONFIG_DIR` (`config`), du dossier de configuration de gh
/// (`gh`, voir [`dossier_de_gh`]), du dossier personnel (`personnel`) et du fichier réel de l'exécutable de Lydite
/// (`lydite`, `None` s'il ne s'est pas résolu), lus une fois par `preparer` : les tests n'ont pas à toucher
/// l'environnement de l'humain.
fn preparer_dans(
    nom: &str,
    depot: Option<&Path>,
    dossier: PathBuf,
    config: Option<&Path>,
    gh: Option<&Path>,
    personnel: Option<&Path>,
    lydite: Option<PathBuf>,
) -> Result<(Profil, PathBuf, PathBuf), Refus> {
    let depot = match depot {
        Some(depot) => path::absolute(depot).map_err(|e| nommee(e, format!("chemin absolu de {}", depot.display())))?,
        None => env::current_dir().map_err(|e| nommee(e, "lecture du dossier courant"))?,
    };
    let (racine, git_commun) = git::racines(&depot)?;
    git::hors_du_depot(&racine, &dossier)?;
    let mut profil = dossier::charger_dans(nom, &dossier)?;
    profil.garder_selon(dossier::lire_empreinte)?;
    profil.borner_selon(&dossier, &git_commun, config, gh, personnel, dossier::connexion_presente)?;
    if let Some(lydite) = lydite {
        profil.avec_lydite(lydite);
    }
    Ok((profil, depot, dossier))
}

/// Les ids des vagues ouvertes (`vague.ouverte`) au fil du dossier ; un fil illisible n'en montre aucune.
fn ouvertes_au_fil(dossier: &Path) -> Vec<String> {
    let notes = dossier::lire(dossier).map(|lecture| lecture.notes).unwrap_or_default();
    notes
        .into_iter()
        .filter_map(|note| match note.evenement {
            Evenement::Vague { vague, .. } => Some(vague),
            _ => None,
        })
        .collect()
}

/// Scelle la vague ouverte au fil depuis l'appel de `lancer_avec` (absente de `connues`, les ouvertes d'avant) : un
/// refus qui vient après son ouverture la laisse ouverte. Aucune vague neuve, aucun sceau (`None`).
// raccourci : la vague à sceller se trouve par différence des `vague.ouverte` du fil. Un lancement refusé en 6032
// (`dossier::tenir`) ne tenait pas le dossier : la vague neuve est celle d'un autre lancement, il ne scelle rien
// (`sceller_apres_refus`). Reste une
// vague ouverte par ce lancement même que `connues` ne distingue pas ; monter vers l'id que `lancer_avec` rend,
// même sur un refus, si une seconde vague d'un même lancement pouvait s'ouvrir sans l'être par `lancer_la_vague`.
fn sceller_la_neuve(dossier: &Path, connues: &[String]) -> Option<std::io::Result<SceauVague>> {
    let neuve = ouvertes_au_fil(dossier).into_iter().find(|id| !connues.contains(id))?;
    Some(dossier::Fil::seance(dossier, "humain").sceller(&neuve))
}

/// Le sceau d'un refus venu de `lancer_avec` : aucun sur 6032, dont le dossier est tenu par un autre lancement et
/// dont la vague ouverte au fil n'est pas la nôtre ; sinon celui de `sceller_la_neuve`.
fn sceller_apres_refus(dossier: &Path, connues: &[String], refus: &Refus) -> Option<std::io::Result<SceauVague>> {
    if refus.code == Code::DossierPris {
        return None;
    }
    sceller_la_neuve(dossier, connues)
}

/// Les liens de la vague qui relance une CI rouge : son drapeau `relance_ci`, et les leçons de la vague première.
fn liens_de_la_relance(lecons: &[Lecon]) -> Liens<'_> {
    Liens { relance_ci: true, lecons: Some(lecons), ..Liens::default() }
}

/// Avant tout bac et tout fil, deux refus d'un plan que la vague ne mènerait jamais bien : avec `proposition` (`--pr`),
/// le 8005 de ce que la PR reprendrait du plan ([`Proposition::plan_publiable`] : un chemin du poste ou une ligne de la
/// garde dans ses textes, une entrée de `fichiers` sous `.github/`), puis, après le 6036 des fichiers posés, le 6024
/// d'un dossier de la base écrit sans son `/` final ([`dossiers_ecrits_en_entier`]), que le rejeu d'un découpage a déjà
/// jugé pour un plan découpé. Au 8005, aucune tâche n'est lancée (après `--split`, le découpeur a tourné).
///
/// La vague du plan, partie de `base` avec ses liens de découpage, de relecture et de correction, dite comme toute
/// vague (`dire`) ; puis la relecture du travail de ses tâches critiques (`relecture::relire`), dite sur stderr : une
/// relecture classée (7016), ou une correction qui ne s'assemble pas ou dont la seconde relecture a des bloquantes
/// (7017), s'écrit comme refus, rien ne se pousse, et le code est 1. Corrigée, la vague finit à la tête de la
/// correction, d'où part la forge, et sa seconde relecture prise se dit sur stderr. Puis, avec `proposition`,
/// sa forge jusqu'à sa PR (`publication.rs`), qui rend le code, et dont une CI rouge se relance par une vague de plus,
/// sans lien, dite de même. Sans forge, le code est 0 si chaque tâche est prise et sa prise constatée, 1 sinon. Sur
/// chacune de ses sorties une fois la vague partie, publiée ou non, elle note au fil le sceau de fin (`vague.sceau`) ;
/// un sceau qui ne s'écrit pas fait un code 1. Le sceau montre une ligne changée ou retirée avant lui, non une ligne
/// ajoutée après lui ni un fil réécrit avec des sceaux refaits. Une
/// vague née d'une issue (`origine`) se relit par `relecture::relire_issue`, et celle d'un plan à `report` aussi : elle
/// note de plus son `vague.rapport` à l'ouverture (`lancer::ouverture`).
pub(crate) fn mener_sur(
    lieu: &Lieu<'_>,
    plan: &Plan,
    base: &str,
    liens: Liens<'_>,
    proposition: Option<&Proposition<'_>>,
    origine: Origine,
) -> Result<ExitCode, Refus> {
    // Avec `--pr`, ce que la PR reprendrait du plan ne revient pas à l'humain, jugé avant tout bac et tout fil (8005) :
    // d'abord, car `.github` écrit sans sa barre y serait refusé, et ses textes se jugent avant les `fichiers`. Une
    // vague découpée ne porte à la PR que les ids de ses tâches : leur première ligne ne s'y juge pas. Un refus ici
    // veut dire qu'aucune tâche n'est lancée, non que rien n'a tourné : le découpeur a pu le faire.
    if let Some(proposition) = proposition {
        proposition.plan_publiable(plan, liens.decoupage.is_some(), lieu.personnel)?;
    }
    // La base est connue : ce qu'elle garde à chaque chemin que le plan pose se juge avant tout bac et tout fil (6036).
    poses_posables(lieu.depot, base, liens.poses)?;
    // Un dossier de la base écrit sans sa barre dans `fichiers` (6024) : celui d'un plan découpé l'a été à son rejeu,
    // où le découpeur pouvait encore se reprendre.
    if liens.decoupage.is_none() {
        dossiers_ecrits_en_entier(lieu.depot, base, plan)?;
    }
    // Un plan à `report` se mène sous l'origine d'une issue, quelle que soit celle qu'on donne : son texte vient d'un
    // autre outil. Sous `report`, la relecture lit le diff en entier ou pas du tout (`relire_issue`), et chaque tâche
    // est critique (`Plan::lire` l'exige), donc relue : une vague née d'un rapport ne part jamais sans relecture.
    let origine = if plan.rapport.is_some() { Origine::Issue } else { origine };
    let bail = duree_du_bail(lieu.profil);
    let lancer_la_vague = |plan: &Plan, base: &str, liens: Liens<'_>| -> Result<Menee, Refus> {
        let menee = lancer_avec(lieu.depot, lieu.dossier, lieu.profil, plan, bail, base, liens)?;
        dire(plan, menee.branche.as_deref(), &menee.issues);
        Ok(menee)
    };
    let connues = ouvertes_au_fil(lieu.dossier);
    let mut menee = match lancer_la_vague(plan, base, liens) {
        Ok(menee) => menee,
        Err(refus) => {
            if let Some(Err(e)) = sceller_apres_refus(lieu.dossier, &connues, &refus) {
                eprintln!("the closing seal is not written to the thread: {e}");
            }
            return Err(refus);
        }
    };
    // À chacune de ses sorties, publiée ou non, la vague scelle le fil ; un sceau qui ne s'écrit pas fait échouer.
    let id = menee.id.clone();
    let finir = |code: ExitCode| match dossier::Fil::seance(lieu.dossier, "humain").sceller(&id) {
        Ok(_) => code,
        Err(e) => {
            eprintln!("the closing seal is not written to the thread: {e}");
            ExitCode::FAILURE
        }
    };
    let relire = if origine == Origine::Issue { relire_issue } else { relire };
    let corrigee = match relire(lieu.depot, lieu.dossier, lieu.profil, plan, &menee, base, bail) {
        Relue::Aucune => None,
        Relue::Prise(Prise { main, n, bloquantes, correction, seconde }) => {
            eprintln!("review taken: {main} · {n} remarks, {bloquantes} blocking");
            if let Some(corrigee) = &correction {
                let main = corrigee.issues.first().map_or("", |(main, _)| main.as_str());
                let tete = corrigee.tete.as_deref().unwrap_or_default();
                eprintln!("correction assembled: {main} · the wave ends at {tete}");
            }
            if let Some(Seconde { main, n }) = &seconde {
                eprintln!("second review taken: {main} · {n} remarks, none blocking");
            }
            correction
        }
        Relue::Dehors(refus) => {
            eprintln!("{refus}");
            return Ok(finir(ExitCode::FAILURE));
        }
    };
    if let Some(tete) = corrigee.as_ref().and_then(|corrigee| corrigee.tete.clone()) {
        menee.tete = Some(tete);
    }
    let Some(proposition) = proposition else {
        let code = if toutes_constatees(&menee.issues) { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        return Ok(finir(code));
    };
    let lecons = menee.lecons.clone();
    let relancer = |plan: &Plan, base: &str| lancer_la_vague(plan, base, liens_de_la_relance(&lecons));
    let code = proposition.apres_la_vague(plan, &menee, corrigee.as_ref(), &relancer, lieu.personnel, lieu.ci);
    Ok(finir(code))
}

/// `lancer --decouper`, après `preparer` : sous un profil de la sorte `commande`, dont la main tient la clé de son
/// fournisseur et parle au réseau, le texte d'un tiers n'a rien à y faire : un objectif (`--split`) comme une issue
/// (`--issue`), qui passe par ce geste, est le refus 6042, tout premier, avant tout dépôt et tout bac, bien que
/// `preparer` l'ait déjà refusé ([`Geste`]). Sinon, avec
/// `--issue`, avant tout bac, un profil dont le mur n'est pas exigé est le
/// refus 6029, puis l'issue se lit sur le distant `origin` du dépôt visé (`github::lire_issue`). Avec `--pr`, la forge
/// lit ensuite ce qu'il lui faut et la base est la tête distante, sinon le `HEAD` du dépôt visé ; avec `--pr` encore,
/// l'objectif et la preuve que la PR portera se jugent avant le découpeur (8005, [`Proposition::entete_publiable`]),
/// sauf avec `--observer`, qui ne publie rien ; puis le découpage (`decoupage::decouper`, ou
/// `decoupage::decouper_issue`), qui éprouve la base (6022) avant son découpeur. Dehors, la ligne de sa main va sur
/// stderr, aucune vague ne part, et le code est 1. Pris, le découpage se dit sur stderr ; avec `--observer`, le plan va
/// sur stdout, et le code est 0 (2 s'il ne s'écrit pas pour une autre cause qu'un tube fermé), sans vague ; avec `--pr`
/// encore, stderr dit le refus que ce plan aurait par `--plan` (8005, [`Proposition::plan_publiable`]), et
/// avec ou sans `--pr`, à sa place, celui d'un fichier protégé de toute main (6024). Sans `--observer`, le refus du
/// plan découpé arrête tout, et le plan, payé, va d'abord sur stdout : il se corrige, puis se relance par `--plan`.
/// Sinon la vague du plan part de la même base, liée à son découpage (et à son issue, `vague.issue`), et `mener_sur` la
/// mène comme celle d'un `--plan`, avec `--pr` jusqu'à sa PR, dont le corps nomme l'issue (`Closes #<n>`, ou `Part of
/// #<n>` si une tâche est dehors).
pub(crate) fn decouper_cmd(lieu: &Lieu<'_>, o: &Options) -> Result<ExitCode, Refus> {
    if let Some(nom) = lieu.profil.commande() {
        Geste { ancien_mot: false, decoupe: true }.permis_a_la_commande(nom)?;
    }
    let issue = match o.issue {
        Some(numero) => Some(lire_l_issue(lieu, &o.profil, numero)?),
        None => None,
    };
    let mut proposition = match &o.pr {
        Some(branche) => Some(publication::avant_la_vague(lieu.gh, lieu.dossier, lieu.depot, branche)?),
        None => None,
    };
    if let Some(ecart) = proposition.as_ref().and_then(Proposition::ecart_de_head) {
        eprintln!("{ecart}");
    }
    if let (Some(proposition), Some(issue)) = (proposition.as_mut(), &issue) {
        proposition.fermer_l_issue(issue.numero);
    }
    if let Some(proposition) = proposition.as_mut() {
        proposition.proteger(lieu.profil.proteges());
    }
    // `options` ne lit pas `--decouper` sans `--verifier`.
    let preuve = o.verifier.as_deref().unwrap_or_default();
    // Avec `--pr`, l'objectif et la preuve que la PR portera se jugent avant le découpeur (8005) ; le plan entier se
    // juge après lui. `--observer` ne publie rien : son plan se montre, avec le refus à venir.
    if let Some(proposition) = proposition.as_ref().filter(|_| !o.observer) {
        let objectif = issue.as_ref().map_or_else(|| o.objectif.clone(), |lue| format!("Issue #{}", lue.numero));
        proposition.entete_publiable(&objectif, preuve, lieu.personnel)?;
    }
    let base = match &proposition {
        Some(proposition) => proposition.base.clone(),
        None => base_du_depot(lieu.depot)?,
    };
    let bail = duree_du_bail(lieu.profil);
    let (depot, dossier, profil) = (lieu.depot, lieu.dossier, lieu.profil);
    let Decoupage { main, issue: sortie } = match &issue {
        Some(lue) => {
            let source = decoupage::Issue { numero: lue.numero, titre: &lue.titre, corps: &lue.corps };
            decoupage::decouper_issue(depot, dossier, profil, &source, preuve, &base, bail, o.pr.is_some())?
        }
        None => decoupage::decouper(depot, dossier, profil, &o.objectif, preuve, &base, bail, o.pr.is_some())?,
    };
    let decoupe = match sortie {
        Ok(decoupe) => decoupe,
        Err(dehors) => {
            eprintln!("{}\nthe split is not taken: no wave starts", annonce(&main, &Err(dehors)));
            return Ok(ExitCode::FAILURE);
        }
    };
    eprintln!("split taken: {main} · {} tasks", decoupe.plan.taches.len());
    // Le découpeur est payé : un plan que la PR ne publierait pas (8005) va sur stdout, au lieu de rester dans le seul
    // fil, et son refus sur stderr. Montré par `--observer`, il ne repart que par `--plan`, et se juge comme lui : sa
    // PR citerait la première ligne de chaque tâche.
    let juger = |vue: &Proposition| vue.plan_publiable(&decoupe.plan, !o.observer, lieu.personnel).err();
    // Un plan qui nomme un fichier protégé de toute main se rend de même, avec ou sans `--pr` : c'est le refus que
    // `--plan` en ferait (6024). Sa consigne dit au découpeur de n'en nommer un que si l'objectif le demande : sans ce
    // refus, la tâche se paierait pour rien.
    let protege = Plan::lire_en(decoupe.texte.as_bytes(), Mode::Main).err();
    let avec_pr = if protege.is_none() { "with --pr, " } else { "" };
    let refus = protege.or_else(|| proposition.as_ref().and_then(juger));
    if o.observer || refus.is_some() {
        // Le plan est tout le rendu : un tube que plus personne ne lit n'est pas une faute, un disque plein en est une.
        // Un découpeur peut écrire en CRLF : montré, le `\r` de chaque fin de ligne casserait le plan qu'on relance.
        let plan = texte::en_lignes_du_plan(&decoupe.texte.trim_end().replace("\r\n", "\n"));
        let ecrit = match writeln!(io::stdout(), "{plan}") {
            Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(Refus::from(nommee(e, "writing the plan"))),
            _ => Ok(ExitCode::SUCCESS),
        };
        // Le plan d'une issue naît d'un texte écrit par un autre : `--plan` n'exige ni le mur ni la relecture, et le
        // plan montré ne porte pas la `critique` que `--issue` donne à ses tâches.
        let garde = if issue.is_some() {
            ", under a Claude Code profile that requires the wall, with `critique : oui` in each of its tasks"
        } else {
            ""
        };
        if o.observer {
            if let Some(refus) = &refus {
                eprintln!("{avec_pr}Lydite would refuse this plan:\n{refus}");
            }
            if issue.is_some() {
                eprintln!("launch this plan with --plan{garde}");
            }
            return ecrit;
        }
        let Some(refus) = refus else { return ecrit };
        match ecrit {
            Ok(_) => eprintln!("the plan is on stdout: correct it, then launch it with --plan{garde}"),
            Err(rate) => eprintln!("{rate}"),
        }
        return Err(refus);
    }
    let numero = issue.as_ref().map(|issue| issue.numero);
    let liens = Liens { decoupage: Some(&decoupe.vague), issue: numero, ..Liens::default() };
    let origine = if numero.is_some() { Origine::Issue } else { Origine::Plan };
    mener_sur(lieu, &decoupe.plan, &base, liens, proposition.as_ref(), origine)
}

/// L'issue `numero` que `--issue` nomme, lue avant tout bac : sous un profil dont le mur n'est pas exigé, le refus
/// 6029, car son texte vient d'un autre ; puis sa lecture sur le distant `origin` du dépôt visé
/// (`github::lire_issue` : 8001, 8012, 8013).
fn lire_l_issue(lieu: &Lieu<'_>, nom: &str, numero: u64) -> Result<github::Issue, Refus> {
    if !lieu.profil.exige() {
        return Err(Refus::new(
            Code::IssueSansMur,
            format!("le profil {nom} n'exige pas le mur, et --issue {numero} ferait découper le texte d'un autre"),
            format!(
                "Écris `mur = exige` dans le profil {nom}, puis lydite accepter {nom}, ou tape toi-même l'objectif \
                 à la place de --issue, puis relance."
            ),
        ));
    }
    github::lire_issue(lieu.gh, lieu.dossier, lieu.depot, numero)
}

/// Le refus 6037, avant tout bac et tout fil : un plan à `report` ne part que sous un profil qui exige le mur (`mur =
/// exige` comme `mur = natif`, [`Profil::exige`]), car son texte vient d'un rapport qu'un autre outil a écrit du
/// contenu du dépôt. Sous un profil de la sorte `commande`, dont la main tient la clé d'un fournisseur et parle au
/// réseau, un plan à `report` est le refus 6042 avant qu'on regarde le mur, que cette sorte exige toujours. Un plan
/// sans `report` n'est pas jugé ici. `nom` est celui du profil, pour la preuve et la correction du refus 6037.
pub(crate) fn exiger_le_mur_du_rapport(plan: &Plan, profil: &Profil, nom: &str) -> Result<(), Refus> {
    if plan.rapport.is_none() {
        return Ok(());
    }
    if let Some(commande) = profil.commande() {
        return Err(Refus::new(
            Code::SorteRefusee,
            format!(
                "the profile {commande} is of the kind `commande`, and this plan was written from a report, whose \
                 text comes from another tool"
            ),
            "Play this plan under a profile of the kind `claude` that requires the wall.",
        ));
    }
    if profil.exige() {
        return Ok(());
    }
    Err(Refus::new(
        Code::RapportSansMur,
        format!(
            "the profile {nom} does not require the wall, and this plan was written from a report, whose text \
             comes from another tool"
        ),
        format!(
            "Write `mur = exige` or `mur = natif` in the profile {nom}, then accept it again (`lydite accept {nom}`)."
        ),
    ))
}

/// Ce que `lancer` dit de sa vague : sur stdout, chaque sortie prise ; sur stderr, une ligne par tâche, puis la
/// branche de la vague d'un plan.
fn dire(plan: &Plan, branche: Option<&str>, mains: &[(String, Result<Pris, String>)]) {
    for ((id, issue), tache) in mains.iter().zip(&plan.taches) {
        if let Ok(Pris { sortie, .. }) = issue {
            println!("{}", texte::en_lignes(sortie));
        }
        eprintln!("{}", if branche.is_some() { annonce_tache(id, &tache.id, issue) } else { annonce(id, issue) });
    }
    if let Some(branche) = branche {
        eprintln!("wave branch: {branche}");
    }
}

/// Ce que `lancer` écrit sur stderr pour une main : « taken: <id> » si sa prise est constatée, « taken, declared, not
/// proven: <id> » si elle n'est que déclarée, « refused: <id> » et son refus en clair si son issue commence par
/// `refused (`, le début qu'écrit `refus_en_clair`, « set aside: <id> » et son erreur sinon.
// raccourci : le même qu'`annonce_tache` : une erreur de main coupée à ses 4000 derniers caractères peut commencer
// ainsi, et sa main s'afficher refusée ; le code reste 1, et le fil la dit classée ; monter avec lui
pub(crate) fn annonce(id: &str, issue: &Result<Pris, String>) -> String {
    match issue {
        Ok(Pris { prouve: true, .. }) => format!("taken: {id}"),
        Ok(Pris { prouve: false, .. }) => format!("taken, declared, not proven: {id}"),
        Err(refus) if refus.starts_with("refused (") => format!("refused: {id}\n{}", texte::en_lignes(refus)),
        Err(erreur) => format!("set aside: {id}\n{}", texte::en_lignes(erreur)),
    }
}

/// Ce que `lancer --plan` écrit sur stderr pour une tâche : « assembled: <main> (<id>) » si sa prise est dans la
/// branche de la vague ; « refused: <main> (<id>) » et son refus en clair ; « set aside: <main> (<id>) » et sa dernière
/// erreur. Une issue `Err` qui commence par `refused (`, le début qu'écrit `refus_en_clair`, est une refusée, et toute
/// autre une classée.
// raccourci : une erreur de main coupée à ses 4000 derniers caractères peut commencer ainsi, et sa tâche s'afficher
// refusée ; le code reste 1, et le fil la dit classée ; monter vers une issue qui dit son cas si le besoin s'en montre
fn annonce_tache(main: &str, id: &str, issue: &Result<Pris, String>) -> String {
    match issue {
        Ok(_) => format!("assembled: {main} ({id})"),
        Err(refus) if refus.starts_with("refused (") => {
            format!("refused: {main} ({id})\n{}", texte::en_lignes(refus))
        }
        Err(erreur) => format!("set aside: {main} ({id})\n{}", texte::en_lignes(erreur)),
    }
}

pub(crate) fn toutes_constatees(mains: &[(String, Result<Pris, String>)]) -> bool {
    mains.iter().all(|(_, issue)| matches!(issue, Ok(Pris { prouve: true, .. })))
}

#[cfg(test)]
mod tests;
