//! Le direct d'un lancement : où il en est, réécrit à chaque changement d'étape dans `<dossier>/direct.json`, que
//! `lydite status --live` lit. C'est une indication, pas une preuve : rien, dans Lydite, ne se décide d'après elle, le
//! fil ne la connaît pas, et un direct qui ne s'écrit pas n'arrête ni ne change rien.
//!
//! Seul le lancement qui tient le dossier (`dossier::tenir`) l'écrit : il le commence ([`commencer`]) juste après, y
//! remplace ce qu'un lancement mort a laissé, et le retire à sa sortie ([`finir`]). Un direct qui reste alors que
//! personne ne tient le dossier est donc périmé. `lydite rehearse`, qui ne tient pas le dossier, n'écrit rien
//! ([`changer`] sans [`commencer`]).
//!
//! Le fichier s'écrit d'un coup : un voisin, `direct.json.tmp`, puis un renommage. Il ne porte ni consigne, ni
//! commande, ni chemin, ni clé, ni mot d'une main : l'id d'une tâche que le découpeur a nommée n'y entre pas. Sa forme
//! est dans `docs/live.md`.
// raccourci : un Lydite d'avant le direct, lancé sur un dossier où un lancement mort en a laissé un, ne le remplace
// pas, et `status --live` le montre tant qu'il court ; monter vers un direct lié au verrou si le cas se montre

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::coeur::fil::{instant, maintenant};
use crate::coeur::json::{Json, chaine_visible as texte, document, objet};

/// Le fichier du direct, dans le dossier de Lydite.
pub(crate) const FICHIER: &str = "direct.json";

/// La version de la forme : elle monte si une clé change de nom, de type ou de sens, ou disparaît.
const SCHEMA: u64 = 1;

/// Le plus d'octets qu'un lecteur prend : quatre mains à la fois en font moins de deux mille.
const OCTETS_MAX: u64 = 1 << 20;

/// Combien de fois un renommage ou un retrait se réessaie, et la pause entre deux : sous Windows, un lecteur qui tient
/// le fichier ouvert sans en permettre le retrait les fait rater.
const REESSAIS: u32 = 10;
const PAUSE: Duration = Duration::from_millis(20);

/// Où en est le lancement (`step`).
pub(crate) const PREPARE: &str = "preparing";
pub(crate) const BASE: &str = "base_proof";
pub(crate) const MAINS: &str = "hands";
pub(crate) const FUSION: &str = "merge";
pub(crate) const PUBLIE: &str = "publishing";
pub(crate) const CI: &str = "ci";

/// Où en est une main (`stage`).
pub(crate) const AU_TRAVAIL: &str = "working";
pub(crate) const PREUVE: &str = "proof";
pub(crate) const ROUGE: &str = "red_first";
pub(crate) const EN_PAUSE: &str = "paused";
pub(crate) const RENDUE: &str = "done";

/// Une main partie, dont la vague n'a pas encore reçu le message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MainEnRoute {
    /// `main-<vague>-<k>`.
    pub(crate) nom: String,
    /// L'id de sa tâche dans le plan ; `None` sans plan, ou si le découpeur, une main, l'a écrit.
    pub(crate) id: Option<String>,
    pub(crate) tentative: u64,
    pub(crate) etape: String,
    pub(crate) depuis: String,
}

/// Ce que porte le fichier. Les mots sont du texte : un lecteur laisse passer celui qu'il ne connaît pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Direct {
    /// Quand le lancement a pris le dossier.
    pub(crate) debut: String,
    /// Quand ce fichier s'est écrit.
    pub(crate) ecrit: String,
    pub(crate) pas: String,
    pub(crate) depuis: String,
    /// Le genre de la vague en cours, des mots de `status --json`.
    pub(crate) genre: Option<String>,
    /// L'id de la vague en cours, une fois qu'elle est au fil.
    pub(crate) vague: Option<String>,
    /// La main dont le travail se fusionne.
    pub(crate) main: Option<String>,
    pub(crate) mains: Vec<MainEnRoute>,
}

fn a_present() -> String {
    instant(maintenant())
}

impl Direct {
    fn neuf() -> Direct {
        let depuis = a_present();
        Direct {
            debut: depuis.clone(),
            ecrit: depuis.clone(),
            pas: PREPARE.into(),
            depuis,
            genre: None,
            vague: None,
            main: None,
            mains: Vec::new(),
        }
    }

    /// Le lancement passe à `pas`, à l'instant, dans la même vague.
    pub(crate) fn passer(&mut self, pas: &str) {
        (self.pas, self.depuis, self.main) = (pas.into(), a_present(), None);
    }

    /// Le lancement passe à `pas`, hors de toute vague.
    pub(crate) fn hors_vague(&mut self, pas: &str) {
        self.passer(pas);
        (self.genre, self.vague, self.mains) = (None, None, Vec::new());
    }

    /// Une vague de ce genre se prépare, pas encore au fil : elle joue la preuve sur sa base si elle en a une.
    pub(crate) fn preparer(&mut self, genre: &str, preuve: bool) {
        self.hors_vague(if preuve { BASE } else { PREPARE });
        self.genre = Some(genre.into());
    }

    /// La vague `vague` est au fil : ses mains vont partir.
    pub(crate) fn ouvrir(&mut self, vague: &str) {
        self.passer(MAINS);
        self.vague = Some(vague.into());
    }

    /// Le travail de la main `nom` se fusionne.
    pub(crate) fn fusionner(&mut self, nom: &str) {
        self.passer(FUSION);
        self.main = Some(nom.into());
    }

    /// Une main part.
    pub(crate) fn partir(&mut self, nom: String, id: Option<&str>, tentative: usize, etape: &str) {
        let (id, tentative) = (id.map(str::to_string), tentative as u64);
        self.mains.push(MainEnRoute { nom, id, tentative, etape: etape.into(), depuis: a_present() });
    }

    /// La main `nom` passe à `etape`, à l'instant ; rien si elle n'est pas en route.
    pub(crate) fn avancer(&mut self, nom: &str, etape: &str) {
        if let Some(main) = self.mains.iter_mut().find(|main| main.nom == nom) {
            (main.etape, main.depuis) = (etape.into(), a_present());
        }
    }

    /// La vague a reçu le message de la main `nom`.
    pub(crate) fn recevoir(&mut self, nom: &str) {
        self.mains.retain(|main| main.nom != nom);
    }

    fn en_json(&self) -> String {
        let ou_nul = |mot: &Option<String>| mot.as_deref().map_or_else(|| "null".into(), texte);
        let mains: Vec<String> = self
            .mains
            .iter()
            .map(|main| {
                objet(&[
                    ("name", texte(&main.nom)),
                    ("id", ou_nul(&main.id)),
                    ("attempt", main.tentative.to_string()),
                    ("stage", texte(&main.etape)),
                    ("since", texte(&main.depuis)),
                ])
            })
            .collect();
        objet(&[
            ("schema", SCHEMA.to_string()),
            ("started", texte(&self.debut)),
            ("written", texte(&self.ecrit)),
            ("step", texte(&self.pas)),
            ("since", texte(&self.depuis)),
            ("kind", ou_nul(&self.genre)),
            ("wave", ou_nul(&self.vague)),
            ("merging", ou_nul(&self.main)),
            ("hands", format!("[{}]", mains.join(","))),
        ])
    }

    /// Le contraire de [`Direct::en_json`] : une clé de plus se laisse passer ; une clé qui manque, ou d'un autre type,
    /// est l'erreur, qui la nomme.
    fn de_json(lu: &str) -> Result<Direct, String> {
        let lu = document(lu)?;
        let schema = nombre(&lu, "schema")?;
        if schema != SCHEMA {
            return Err(format!("its schema is {schema}, and this Lydite reads {SCHEMA}"));
        }
        let Json::Liste(mains) = cle(&lu, "hands")? else { return Err("`hands` is not a list".into()) };
        let main = |main: &Json| {
            Ok(MainEnRoute {
                nom: mot(main, "name")?,
                id: mot_ou_nul(main, "id")?,
                tentative: nombre(main, "attempt")?,
                etape: mot(main, "stage")?,
                depuis: mot(main, "since")?,
            })
        };
        Ok(Direct {
            debut: mot(&lu, "started")?,
            ecrit: mot(&lu, "written")?,
            pas: mot(&lu, "step")?,
            depuis: mot(&lu, "since")?,
            genre: mot_ou_nul(&lu, "kind")?,
            vague: mot_ou_nul(&lu, "wave")?,
            main: mot_ou_nul(&lu, "merging")?,
            mains: mains.iter().map(main).collect::<Result<_, String>>()?,
        })
    }
}

/// La valeur de `cle` dans l'objet `lu`.
fn cle<'a>(lu: &'a Json, cle: &str) -> Result<&'a Json, String> {
    match lu {
        Json::Objet(membres) => membres.get(cle).ok_or_else(|| format!("`{cle}` is missing")),
        _ => Err("it is not an object".into()),
    }
}

fn mot(lu: &Json, nom: &str) -> Result<String, String> {
    mot_ou_nul(lu, nom)?.ok_or_else(|| format!("`{nom}` is null"))
}

fn mot_ou_nul(lu: &Json, nom: &str) -> Result<Option<String>, String> {
    match cle(lu, nom)? {
        Json::Texte(mot) => Ok(Some(mot.clone())),
        Json::Nul => Ok(None),
        _ => Err(format!("`{nom}` is not a text")),
    }
}

fn nombre(lu: &Json, nom: &str) -> Result<u64, String> {
    let nombre = if let Json::Nombre(nombre) = cle(lu, nom)? { nombre.parse().ok() } else { None };
    nombre.ok_or_else(|| format!("`{nom}` is not an integer"))
}

/// Le direct d'un dossier que ce processus tient.
struct Tenu {
    dossier: PathBuf,
    direct: Direct,
    /// La dernière écriture a raté : elle s'est dite, et la suivante ne se réessaie pas.
    rate: bool,
}

/// Les directs de ce processus : la vague et chaque main, dans son fil d'exécution, y passent tour à tour.
static TENUS: Mutex<Vec<Tenu>> = Mutex::new(Vec::new());

/// Commence le direct de ce lancement, qui vient de prendre `dossier`, et l'écrit à la place de celui qu'un lancement
/// mort y aurait laissé. Rien s'il est déjà commencé : un lancement prend son dossier à chacune de ses vagues.
pub(crate) fn commencer(dossier: &Path) {
    let mut tenus = TENUS.lock().unwrap_or_else(PoisonError::into_inner);
    if tenus.iter().all(|tenu| tenu.dossier != dossier) {
        let mut tenu = Tenu { dossier: dossier.into(), direct: Direct::neuf(), rate: false };
        ecrire(&mut tenu);
        tenus.push(tenu);
    }
}

/// Change le direct de ce lancement et le réécrit. Rien si ce processus ne l'a pas commencé dans ce dossier.
pub(crate) fn changer(dossier: &Path, changement: impl FnOnce(&mut Direct)) {
    let mut tenus = TENUS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(tenu) = tenus.iter_mut().find(|tenu| tenu.dossier == dossier) {
        changement(&mut tenu.direct);
        ecrire(tenu);
    }
}

/// Retire le direct de ce lancement, qui sort en tenant encore son dossier. Un retrait raté laisse un fichier que
/// `status --live` dira périmé.
pub(crate) fn finir() {
    finir_dans(Path::new(""));
}

/// [`finir`] pour les seuls dossiers sous `racine` (tous sous le chemin vide) : les essais partagent un processus.
pub(crate) fn finir_dans(racine: &Path) {
    let mut tenus = TENUS.lock().unwrap_or_else(PoisonError::into_inner);
    for tenu in tenus.extract_if(.., |tenu| tenu.dossier.starts_with(racine)) {
        let _ = insister(REESSAIS, || fs::remove_file(tenu.dossier.join(FICHIER)));
    }
}

/// Écrit le direct : un fichier voisin, renommé sur l'ancien. Raté, l'ancien se retire ou se vide, car il dirait une
/// étape passée ; l'échec se dit sur stderr, une fois jusqu'à la prochaine écriture réussie, et le lancement continue.
fn ecrire(tenu: &mut Tenu) {
    tenu.direct.ecrit = a_present();
    #[cfg(test)]
    ECRITS.lock().unwrap_or_else(PoisonError::into_inner).push((tenu.dossier.clone(), tenu.direct.clone()));
    let (chemin, voisin) = (tenu.dossier.join(FICHIER), tenu.dossier.join(format!("{FICHIER}.tmp")));
    let reessais = if tenu.rate { 0 } else { REESSAIS };
    let ecrit = fs::write(&voisin, tenu.direct.en_json() + "\n")
        .and_then(|()| insister(reessais, || fs::rename(&voisin, &chemin)));
    if let Err(e) = &ecrit {
        let _ = fs::remove_file(&voisin);
        // Un programme qui le tient ouvert peut empêcher de le retirer et permettre d'y écrire : vidé, il ne ment plus.
        if fs::remove_file(&chemin).is_err_and(|e| e.kind() != io::ErrorKind::NotFound) {
            let _ = fs::write(&chemin, "");
        }
        if !tenu.rate {
            let quoi = "is not written, so `lydite status --live` cannot say where this launch stands";
            eprintln!("lydite: {} {quoi}: {e}", chemin.display());
        }
    }
    tenu.rate = ecrit.is_err();
}

/// Joue `geste`, et encore, au plus `reessais` fois, tant qu'il rate pour une autre cause qu'un fichier absent.
fn insister(reessais: u32, mut geste: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut issue = geste();
    for _ in 0..reessais {
        if !issue.as_ref().is_err_and(|e| e.kind() != io::ErrorKind::NotFound) {
            break;
        }
        thread::sleep(PAUSE);
        issue = geste();
    }
    issue
}

/// Le direct que porte `dossier`, tel qu'il est écrit : `None` sans fichier. L'erreur dit ce qui ne se lit pas. Seule
/// la sonde du dossier (`dossier::sonder`) dit s'il est celui d'un lancement qui court : `tenu`, il se relit au besoin,
/// car Windows peut le refuser un instant pendant qu'il se remplace.
pub(crate) fn lire(dossier: &Path, tenu: bool) -> Result<Option<Direct>, String> {
    let mut lu = lire_une_fois(dossier);
    for _ in 0..if tenu { REESSAIS } else { 0 } {
        if matches!(lu, Ok(Some(_))) {
            break;
        }
        thread::sleep(PAUSE);
        lu = lire_une_fois(dossier);
    }
    lu
}

fn lire_une_fois(dossier: &Path) -> Result<Option<Direct>, String> {
    let mut lu = String::new();
    match fs::File::open(dossier.join(FICHIER)).and_then(|ouvert| ouvert.take(OCTETS_MAX).read_to_string(&mut lu)) {
        Ok(_) => Direct::de_json(&lu).map(Some),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Chaque direct que les essais de ce processus ont écrit, dans l'ordre, avec son dossier.
#[cfg(test)]
static ECRITS: Mutex<Vec<(PathBuf, Direct)>> = Mutex::new(Vec::new());

/// Les directs écrits dans `dossier`, dans l'ordre, pour les essais.
#[cfg(test)]
pub(crate) fn ecrits(dossier: &Path) -> Vec<Direct> {
    let ecrits = ECRITS.lock().unwrap_or_else(PoisonError::into_inner);
    ecrits.iter().filter(|(dans, _)| dans == dossier).map(|(_, direct)| direct.clone()).collect()
}

/// Les étapes du lancement écrites dans `dossier`, chacune une fois tant qu'elle dure : `plan base_proof`, `ci`.
#[cfg(test)]
pub(crate) fn etapes(dossier: &Path) -> Vec<String> {
    let dite = |direct: Direct| match direct.genre {
        Some(genre) => format!("{genre} {}", direct.pas),
        None => direct.pas,
    };
    let mut etapes: Vec<String> = ecrits(dossier).into_iter().map(dite).collect();
    etapes.dedup();
    etapes
}

/// Les étapes de la main `nom` écrites dans `dossier`, de même : `1 working`, `1 proof`.
#[cfg(test)]
pub(crate) fn etapes_de(dossier: &Path, nom: &str) -> Vec<String> {
    let siennes = |direct: Direct| direct.mains.into_iter().find(|main| main.nom == nom);
    let mains = ecrits(dossier).into_iter().filter_map(siennes);
    let mut etapes: Vec<String> = mains.map(|main| format!("{} {}", main.tentative, main.etape)).collect();
    etapes.dedup();
    etapes
}

#[cfg(test)]
mod tests;
