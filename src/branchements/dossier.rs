//! Le dossier de Kraken, où vivent le fil et les bacs, hors de tout dépôt visé. [`dossier`] le lit dans
//! l'environnement, [`dossier_selon`] fait le choix sur des valeurs qu'on lui donne, pour que les tests n'aient pas à
//! toucher à l'environnement.

use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::{Code, Refus, nommee};
use crate::coeur::fil::{
    Base, Evenement, FinVague, IssueVague, LancementLu, LancementVague, Lecture, LigneLue, PreuveVague, SceauLu,
    SceauVague, SeuilVague, ligne_d_issue, ligne_de_fin, ligne_de_lancement, ligne_de_note, ligne_de_preuve,
    ligne_de_sceau, ligne_de_seuil, lire_octets_avec_lancements, lire_octets_avec_lignes, lot, origine_lue,
    premier_sceau_rompu,
};
use crate::coeur::profil::{self, ACCORD_DU_CONDUCTEUR, Profil, empreinte, integre, sans_casse};

/// Le fichier de consigne de ce texte, `<dossier>/consignes/<SHA-256 du texte>.txt`, hors du bac et du dépôt, que les
/// mains lisent par `--append-system-prompt-file`. Écrit d'un coup (un fichier temporaire, renommé), et jamais réécrit
/// s'il existe. Une écriture ratée est le refus 7012 (`correction` dit ce qu'il faut faire).
pub(crate) fn ecrire_consigne(dossier: &Path, texte: &str, correction: &str) -> Result<PathBuf, Refus> {
    let ratee = |e: io::Error, quoi: &Path| {
        Refus::new(Code::FilInjoignable, format!("writing the instruction {}: {e}", quoi.display()), correction)
    };
    let consignes = dossier.join("consignes");
    let chemin = consignes.join(format!("{}.txt", empreinte(texte)));
    if chemin.is_file() {
        return Ok(chemin);
    }
    fs::create_dir_all(&consignes).map_err(|e| ratee(e, &consignes))?;
    let temporaire = consignes.join(format!("{}.{}.tmp", lot(), empreinte(texte)));
    let ecrit = fs::write(&temporaire, texte).and_then(|()| fs::rename(&temporaire, &chemin));
    if let Err(e) = ecrit {
        let _ = fs::remove_file(&temporaire);
        // Un autre lancement a pu l'écrire entre-temps : le fichier est le même, car son nom est son empreinte.
        if !chemin.is_file() {
            return Err(ratee(e, &chemin));
        }
    }
    Ok(chemin)
}

/// Le fichier du verrou d'un lancement, dans le dossier de Kraken, à part du fil : il ne porte rien, seul compte le
/// verrou du système qu'un lancement y tient.
pub(crate) const VERROU: &str = "lancer.verrou";

/// Les dossiers qu'un lancement de ce processus tient, avec le fichier qui porte le verrou : ils ne se lâchent qu'à la
/// fin du processus, quand le système rend le verrou, mort ou tué.
static TENUS: Mutex<Vec<(PathBuf, fs::File)>> = Mutex::new(Vec::new());

/// La dernière vague que ce processus a ouverte, avec son dossier : de quoi noter la fin du lancement à sa sortie
/// ([`noter_la_fin`]). `None` tant qu'il n'a ouvert aucune vague.
static OUVERTE: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

/// Retient `vague`, que ce processus vient d'ouvrir dans `dossier` et dont le `vague.lancement` est noté : la dernière
/// retenue est celle que [`noter_la_fin`] nomme.
pub(crate) fn retenir_la_vague(dossier: &Path, vague: &str) {
    *OUVERTE.lock().unwrap_or_else(PoisonError::into_inner) = Some((dossier.to_path_buf(), vague.into()));
}

/// Note le `vague.fin` de la dernière vague que ce processus a ouverte, avec le code qu'il rend, dans une séance à
/// lui. Sans vague ouverte, rien n'est noté.
pub(crate) fn noter_la_fin(code: u8) -> io::Result<()> {
    let ouverte = OUVERTE.lock().unwrap_or_else(PoisonError::into_inner).clone();
    noter_la_fin_de(ouverte.as_ref().map(|(dossier, vague)| (dossier.as_path(), vague.as_str())), code)
}

/// [`noter_la_fin`] sur la vague et le dossier qu'on lui donne, `ouverte` : `None`, rien n'est noté. Les tests n'ont
/// ainsi pas à toucher l'état du processus.
fn noter_la_fin_de(ouverte: Option<(&Path, &str)>, code: u8) -> io::Result<()> {
    let Some((dossier, vague)) = ouverte else { return Ok(()) };
    Fil::seance(dossier, "humain").noter_fin(&FinVague { vague: vague.into(), code })
}

/// Un lancement (`lydite lancer`) tient le dossier de Kraken pour lui seul jusqu'à la fin de son processus : le fil et
/// le quota du jour ne sont écrits et lus que par lui. Le dossier se crée ici s'il manque, avec le fichier
/// [`VERROU`], dont le verrou est celui du système (`File::try_lock`), que la mort du processus lève sans rien laisser.
/// Les vagues d'un même lancement le redemandent sans se refuser : un dossier déjà tenu par ce processus est tenu. Un
/// autre lancement qui le tient est le refus 6032. L'ordre de s'arrêter qu'un lancement d'avant a laissé s'efface, et
/// la sortie de ses preuves s'il a été tué pendant qu'il en rejouait une.
pub(crate) fn tenir(dossier: &Path) -> Result<(), Refus> {
    tenir_en(dossier, REESSAIS, &mut || std::thread::sleep(PAUSE_DU_REESSAI))
}

/// Combien de fois un lancement réessaie le verrou avant de refuser en 6032, et la pause entre deux essais : la sonde
/// de `lydite attendre` ([`sonder`]) le tient un instant, et ne doit jamais faire refuser un lancement. Un autre
/// lancement qui le tient pour de bon le garde bien plus longtemps que ces 200 ms.
const REESSAIS: u32 = 10;
const PAUSE_DU_REESSAI: std::time::Duration = std::time::Duration::from_millis(20);

/// [`tenir`] avec ses réessais en paramètre : `pause` est appelée entre deux essais, au plus `reessais` fois, pour que
/// les tests n'attendent pas en temps réel.
fn tenir_en(dossier: &Path, reessais: u32, pause: &mut dyn FnMut()) -> Result<(), Refus> {
    let mut tenus = TENUS.lock().unwrap_or_else(PoisonError::into_inner);
    if tenus.iter().any(|(tenu, _)| tenu == dossier) {
        return Ok(());
    }
    fs::create_dir_all(dossier).map_err(|e| nommee(e, format!("creating the state folder {}", dossier.display())))?;
    let chemin = dossier.join(VERROU);
    let fichier = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&chemin)
        .map_err(|e| nommee(e, format!("opening the lock {}", chemin.display())))?;
    let mut restants = reessais;
    loop {
        match fichier.try_lock() {
            Ok(()) => {
                oublier_l_arret(dossier)?;
                effacer_les_sorties_d_avant(dossier);
                tenus.push((dossier.to_path_buf(), fichier));
                return Ok(());
            }
            Err(fs::TryLockError::WouldBlock) if restants > 0 => {
                restants -= 1;
                pause();
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(Refus::new(
                    Code::DossierPris,
                    format!("another launch holds the folder {} (lock {})", dossier.display(), chemin.display()),
                    "Wait for the other launch to finish (lydite wait), then run again. Another folder \
                     (LYDITE_DOSSIER) would not have this one's accepted profiles, quota and `garde` list.",
                ));
            }
            Err(fs::TryLockError::Error(e)) => {
                return Err(nommee(e, format!("lock of the state folder {}", chemin.display())).into());
            }
        }
    }
}

/// L'ordre de s'arrêter en douceur, `<dossier>/profils/arret`, que pose `lydite stop` : un fichier vide, dont seule la
/// présence compte. Il vit à côté du quota, dans le dossier que les réglages d'une main ferment déjà.
fn chemin_de_l_arret(dossier: &Path) -> PathBuf {
    dossier.join(profil::PROFILS).join("arret")
}

/// Pose l'ordre de s'arrêter, pour le lancement qui tient `dossier`. Redemander ne change rien.
// raccourci : un ordre posé entre le moment où un lancement prend le dossier et celui où il efface l'ordre d'avant
// (quelques instructions) se perd, et un ordre posé quand un lancement finit peut tomber sur le suivant ; monter vers
// un ordre qui nomme son lancement si le cas se montre
pub(crate) fn demander_l_arret(dossier: &Path) -> io::Result<()> {
    let chemin = chemin_de_l_arret(dossier);
    let profils = dossier.join(profil::PROFILS);
    fs::create_dir_all(&profils)
        .and_then(|()| fs::write(&chemin, ""))
        .map_err(|e| nommee(e, format!("writing the stop order {}", chemin.display())))
}

/// Un arrêt en douceur est-il demandé au lancement qui tient `dossier` ? Un ordre qu'on ne peut pas voir n'en est pas
/// un.
pub(crate) fn arret_demande(dossier: &Path) -> bool {
    fs::symlink_metadata(chemin_de_l_arret(dossier)).is_ok()
}

/// Efface l'ordre qu'un lancement d'avant a laissé : il n'était pas pour celui qui prend le dossier. Raté, il
/// l'arrêterait sans que personne l'ait demandé : l'erreur nomme le fichier. Sans ordre, rien n'est touché.
fn oublier_l_arret(dossier: &Path) -> io::Result<()> {
    if !arret_demande(dossier) {
        return Ok(());
    }
    let chemin = chemin_de_l_arret(dossier);
    fs::remove_file(&chemin)
        .map_err(|e| nommee(e, format!("removing the stop order {}, left by an earlier launch", chemin.display())))
}

/// Efface `journal`, où une preuve rejouée a écrit tout ce qu'elle dit, ou le filtre réseau chaque hôte demandé, donc
/// la clé d'une main si l'un la porte ; absent, il n'y a rien à effacer. Raté, il se dit sur stderr : seule la personne
/// peut alors l'effacer.
pub(super) fn effacer_la_sortie(journal: &Path) {
    if let Err(e) = fs::remove_file(journal)
        && e.kind() != io::ErrorKind::NotFound
    {
        eprintln!("the log {}, which can hold what a hand or a proof said, is not erased: {e}", journal.display());
    }
}

/// Efface ce que les preuves et les filtres réseau d'un lancement tué ont laissé, `verif-<vague>-….tmp` : le dossier
/// tenu, aucun autre lancement n'en écrit. Restent ceux qui se jouent sans le tenir, et que rien ici ne dit finis : une
/// épreuve de plan (`verif-rehearsal-…`, `verif-main-…`), qui n'a pas de main, donc pas de clé, et l'épreuve d'un mur
/// (`verif-<lot>-mur.…`), qui ne joue que `true`.
fn effacer_les_sorties_d_avant(dossier: &Path) {
    let d_avant = |nom: &str| {
        nom.strip_prefix("verif-").is_some_and(|reste| reste.starts_with(|c: char| c.is_ascii_digit()))
            && nom.ends_with(".tmp")
            && !nom.contains("-mur.")
    };
    for entree in fs::read_dir(dossier).into_iter().flatten().flatten() {
        if entree.file_name().to_str().is_some_and(d_avant) {
            effacer_la_sortie(&entree.path());
        }
    }
}

/// Un lancement tient-il ce dossier ? Le verrou se sonde un instant, en partage, et se lâche aussitôt : il n'est pas
/// gardé, et ne crée ni le dossier ni le fichier. Un dossier sans fichier de verrou n'est tenu par personne. Un
/// lancement qui tombe sur la sonde réessaie ([`tenir`]) avant de refuser.
pub(crate) fn sonder(dossier: &Path) -> Result<bool, Refus> {
    let chemin = dossier.join(VERROU);
    let fichier = match OpenOptions::new().read(true).open(&chemin) {
        Ok(fichier) => fichier,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(false),
        Err(e) => return Err(nommee(e, format!("opening the lock {}", chemin.display())).into()),
    };
    match fichier.try_lock_shared() {
        // `fichier` se ferme en sortant : le système lâche le verrou.
        Ok(()) => Ok(false),
        Err(fs::TryLockError::WouldBlock) => Ok(true),
        Err(fs::TryLockError::Error(e)) => Err(nommee(e, format!("probing the lock {}", chemin.display())).into()),
    }
}

/// Pour les tests d'un seul processus, qui effacent leur dossier : lâche les dossiers tenus sous `racine`, que le
/// processus tiendrait sinon jusqu'à sa fin.
#[cfg(test)]
pub(crate) fn lacher_sous(racine: &Path) {
    TENUS.lock().unwrap_or_else(PoisonError::into_inner).retain(|(tenu, _)| !tenu.starts_with(racine));
}

/// Le dossier de Kraken, qui peut ne pas exister encore. Sans chemin absolu pour le dire, le refus 6004 ou 6005.
pub(crate) fn dossier() -> Result<PathBuf, Refus> {
    let var = env::var_os;
    dossier_selon(var("LYDITE_DOSSIER"), var("USERPROFILE"), var("XDG_STATE_HOME"), var("HOME"), cfg!(windows))
}

/// Le choix du dossier sur les valeurs des variables, dans l'ordre où `dossier` les lit : les tests n'ont pas à
/// toucher l'environnement. `LYDITE_DOSSIER` s'il est posé, sinon `%USERPROFILE%\.lydite` sous Windows,
/// `$XDG_STATE_HOME/lydite` ailleurs, à défaut `$HOME/.local/state/lydite`. Sous Windows, le dossier reste hors
/// d'`AppData` : un programme lancé depuis une app empaquetée (MSIX) qui y crée un dossier neuf peut le voir
/// redirigé dans celui de l'app, invisible ailleurs et effacé avec elle. Seul un chemin absolu vaut (git, lancé dans
/// le dépôt, lirait un chemin relatif depuis le dépôt) : une variable vide ou relative est ignorée, sauf
/// `LYDITE_DOSSIER`, posée exprès : le refus 6004 plutôt qu'un repli en silence. Aucune ne vaut : le refus 6005.
fn dossier_selon(
    kraken_dossier: Option<OsString>,
    userprofile: Option<OsString>,
    xdg_state_home: Option<OsString>,
    home: Option<OsString>,
    windows: bool,
) -> Result<PathBuf, Refus> {
    if let Some(dossier) = kraken_dossier.map(PathBuf::from) {
        if dossier.is_absolute() {
            return Ok(dossier);
        }
        return Err(Refus::new(
            Code::DossierRelatif,
            format!("LYDITE_DOSSIER is \"{}\", which is not an absolute path", dossier.display()),
            "Set LYDITE_DOSSIER to an absolute path, or remove it.",
        ));
    }
    let absolu = |valeur: Option<OsString>| valeur.map(PathBuf::from).filter(|chemin| chemin.is_absolute());
    let dossier = if windows {
        absolu(userprofile).map(|profil| profil.join(".lydite"))
    } else {
        absolu(xdg_state_home)
            .or_else(|| absolu(home).map(|home| home.join(".local").join("state")))
            .map(|etat| etat.join("lydite"))
    };
    dossier.ok_or_else(|| {
        let preuve = if windows {
            "USERPROFILE is not set, or not as an absolute path"
        } else {
            "neither XDG_STATE_HOME nor HOME is set as an absolute path"
        };
        Refus::new(
            Code::DossierIntrouvable,
            preuve,
            "Set LYDITE_DOSSIER to an absolute path: Lydite keeps its thread and its sandboxes there.",
        )
    })
}

/// Le fichier du fil, dans le dossier de Kraken.
pub(crate) const FICHIER: &str = profil::FIL;

/// Une séance du fil d'un dossier de Kraken : son id, son origine et son compteur, que les mains se prêtent.
pub(crate) struct Fil {
    dossier: PathBuf,
    seance: String,
    origine: String,
    /// Le dernier `seq` écrit. Le verrou se tient pendant l'écriture : les numéros suivent l'ordre du fichier.
    seq: Mutex<u64>,
}

impl Fil {
    /// Une séance neuve sur le fil de `kraken`, à l'origine `origine` : son id est un lot, qu'aucune autre séance ne
    /// tire, et sa première note aura le `seq` 1.
    pub(crate) fn seance(kraken: &Path, origine: &str) -> Fil {
        debug_assert!(origine_lue(origine), "une origine que le fil lit : {origine}");
        Fil { dossier: kraken.to_path_buf(), seance: lot(), origine: origine.into(), seq: Mutex::new(0) }
    }

    pub(crate) fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Ajoute l'événement au bout du fil, d'une seule écriture, dans son enveloppe : le `seq` suivant de la séance,
    /// l'instant, et l'origine de la séance, sauf sur une fin ou une périmée déclarée, qui porte celle de sa main. Une
    /// erreur nomme le fil et garde son `kind()`, et la note ratée ne prend pas de numéro. Si le fil finit sur un bout
    /// de ligne sans `\n` (une écriture coupée), la ligne commence par `\n` : elle ne se colle pas au bout.
    // raccourci : sans sync_data, une coupure de courant peut perdre les dernières lignes et en laisser un bout, que
    // la note suivante clôt ; l'ajout d'un bloc ne tient que sur un disque local ; monter quand le fil devra survivre
    // à la machine ou vivre sur un partage.
    pub(crate) fn noter(&self, evenement: &Evenement) -> io::Result<()> {
        // Après une panique, le verrou se reprend : le compteur n'avance qu'après une écriture entière, il reste juste.
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_de_note(&self.seance, *seq + 1, &self.origine, evenement);
        self.ecrire(&mut seq, ligne)
    }

    /// Ajoute l'issue d'une vague au bout du fil, comme [`Fil::noter`] un événement : dans son enveloppe, à l'origine
    /// de la séance.
    pub(crate) fn noter_issue(&self, issue: &IssueVague) -> io::Result<()> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_d_issue(&self.seance, *seq + 1, &self.origine, issue);
        self.ecrire(&mut seq, ligne)
    }

    /// Ajoute le `vague.lancement` d'une vague au bout du fil, comme [`Fil::noter_issue`] : dans son enveloppe, à
    /// l'origine de la séance.
    pub(crate) fn noter_lancement(&self, lancement: &LancementVague) -> io::Result<()> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_de_lancement(&self.seance, *seq + 1, &self.origine, lancement);
        self.ecrire(&mut seq, ligne)
    }

    /// Ajoute le `vague.fin` d'un lancement au bout du fil, comme [`Fil::noter_lancement`].
    pub(crate) fn noter_fin(&self, fin: &FinVague) -> io::Result<()> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_de_fin(&self.seance, *seq + 1, &self.origine, fin);
        self.ecrire(&mut seq, ligne)
    }

    /// Ajoute le `vague.seuil` d'un lancement au bout du fil, comme [`Fil::noter_lancement`].
    pub(crate) fn noter_seuil(&self, seuil: &SeuilVague) -> io::Result<()> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_de_seuil(&self.seance, *seq + 1, &self.origine, seuil);
        self.ecrire(&mut seq, ligne)
    }

    /// Ajoute le `vague.preuve` d'une preuve au bout du fil, comme [`Fil::noter_lancement`].
    pub(crate) fn noter_preuve(&self, preuve: &PreuveVague) -> io::Result<()> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let ligne = ligne_de_preuve(&self.seance, *seq + 1, &self.origine, preuve);
        self.ecrire(&mut seq, ligne)
    }

    /// Scelle le fil pour la vague `vague` : lit le fil tel qu'il est, puis ajoute à son bout le `vague.sceau` de ses
    /// octets et de leur empreinte. D'autres séances peuvent écrire entre la lecture et l'ajout : le sceau couvre ce
    /// qui précède ses `octets`, non ce qui précède sa ligne. Un fil vide ne se scelle pas (`InvalidInput`).
    pub(crate) fn sceller(&self, vague: &str) -> io::Result<SceauVague> {
        let mut seq = self.seq.lock().unwrap_or_else(PoisonError::into_inner);
        let chemin = self.dossier.join(FICHIER);
        let octets = match fs::read(&chemin) {
            Ok(octets) => octets,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(nommee(e, format!("reading the thread {}", chemin.display()))),
        };
        if octets.is_empty() {
            let vide = io::Error::new(io::ErrorKind::InvalidInput, "the thread is empty, and nothing is sealed in it");
            return Err(nommee(vide, format!("seal of the thread {}", chemin.display())));
        }
        let sceau = SceauVague::sur(vague, &octets);
        let ligne = ligne_de_sceau(&self.seance, *seq + 1, &self.origine, &sceau);
        self.ecrire(&mut seq, ligne)?;
        Ok(sceau)
    }

    /// Écrit une ligne, son enveloppe puis son corps, sous le verrou du compteur `seq`, qui n'avance qu'après.
    fn ecrire(&self, seq: &mut u64, ligne: String) -> io::Result<()> {
        let chemin = self.dossier.join(FICHIER);
        ajouter(&chemin, ligne).map_err(|e| nommee(e, format!("note to the thread {}", chemin.display())))?;
        *seq += 1;
        Ok(())
    }
}

/// Ajoute la ligne et son `\n` au bout du fichier, d'une seule écriture, après un `\n` si le fichier finit sur un bout
/// de ligne. Chaque appel ouvre le fichier à lui : des fils d'exécution notent comme des processus.
fn ajouter(chemin: &Path, ligne: String) -> io::Result<()> {
    let mut ligne = ligne + "\n";
    let mut fichier = OpenOptions::new().create(true).read(true).append(true).open(chemin)?;
    if fichier.metadata()?.len() > 0 {
        let mut dernier = [0];
        fichier.seek(SeekFrom::End(-1))?;
        fichier.read_exact(&mut dernier)?;
        if dernier[0] != b'\n' {
            ligne.insert(0, '\n');
        }
    }
    fichier.write_all(ligne.as_bytes())
}

/// Le fil du dossier de Kraken, lu selon la recette de l'en-tête : ses notes de Kraken et ses écarts. Un fil absent est
/// un fil vide. Une ligne d'une autre version arrête la lecture : le refus 1002, qui nomme la ligne et les deux
/// versions. Une E/S ratée est le refus 6006, qui nomme le fil.
// raccourci : tout le fil en mémoire ; monter vers une lecture par morceaux quand il pèsera des centaines de Mo.
pub(crate) fn lire(kraken: &Path) -> Result<Lecture, Refus> {
    lire_tout(kraken).map(|(lecture, _)| lecture)
}

/// Le fil lu une fois : ce que [`lire`] en rend, et ses issues de vague, dans l'ordre du fil, lues comme ses notes :
/// une ligne `vague.issue` mal formée n'en donne pas, et se dit dans les écarts.
pub(crate) fn lire_tout(kraken: &Path) -> Result<(Lecture, Vec<IssueVague>), Refus> {
    lire_scelle(kraken).map(|(lecture, issues, _)| (lecture, issues))
}

/// Le fil lu une fois, comme [`lire_tout`], avec de plus le premier de ses sceaux qui ne tient plus
/// ([`premier_sceau_rompu`]), `None` si tous tiennent ou s'il n'y en a pas.
pub(crate) fn lire_scelle(kraken: &Path) -> Result<(Lecture, Vec<IssueVague>, Option<SceauVague>), Refus> {
    lire_avec_sceaux(kraken).map(|(lecture, issues, _, rompu)| (lecture, issues, rompu))
}

/// Ce que [`lire_avec_sceaux`] rend : les notes et écarts, les issues, tous les sceaux dans l'ordre du fil, et le
/// premier sceau rompu.
pub(crate) type FilScelle = (Lecture, Vec<IssueVague>, Vec<SceauLu>, Option<SceauVague>);

/// Le fil lu une fois, comme [`lire_scelle`], avec de plus tous ses sceaux, dans l'ordre du fil.
pub(crate) fn lire_avec_sceaux(kraken: &Path) -> Result<FilScelle, Refus> {
    lire_avec_lancements(kraken).map(|(scelle, _)| scelle)
}

/// Ce que [`lire_avec_lancements`] rend : ce que [`lire_avec_sceaux`] rend, et les `vague.lancement`, `vague.fin`,
/// `vague.preuve` et `vague.seuil` lus, dans l'ordre du fil.
pub(crate) type FilAvecLancements = (FilScelle, Vec<LancementLu>);

/// Le fil lu une fois, comme [`lire_avec_sceaux`], avec de plus ses lancements, ses fins et ses preuves, dans l'ordre
/// du fil.
pub(crate) fn lire_avec_lancements(kraken: &Path) -> Result<FilAvecLancements, Refus> {
    let chemin = kraken.join(FICHIER);
    // `fs::read` ouvre en partage lecture, écriture et effacement : une note passe pendant la lecture.
    let octets = match fs::read(&chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(((Lecture::default(), Vec::new(), Vec::new(), None), Vec::new()));
        }
        Err(e) => return Err(nommee(e, format!("reading the thread {}", chemin.display())).into()),
    };
    let ((lecture, issues, sceaux), lancements) = lire_octets_avec_lancements(&chemin, &octets)?;
    let rompu = premier_sceau_rompu(&octets, &sceaux).cloned();
    Ok(((lecture, issues, sceaux, rompu), lancements))
}

/// Ce que [`lire_avec_lignes`] rend : ce que [`lire_avec_sceaux`] rend, les [`LigneLue`] du fil dans son ordre, et les
/// octets lus, où chaque ligne se retrouve par son `debut` et sa `fin`.
pub(crate) type FilAvecLignes = (FilScelle, Vec<LigneLue>, Vec<u8>);

/// Le fil lu une fois, comme [`lire_avec_sceaux`], avec de plus ses [`LigneLue`] et les octets lus : la mémoire s'index
/// sur eux. Un fil absent est un fil vide, sans ligne ni octet. Rien n'est écrit, ni créé.
pub(crate) fn lire_avec_lignes(kraken: &Path) -> Result<FilAvecLignes, Refus> {
    let chemin = kraken.join(FICHIER);
    let octets = match fs::read(&chemin) {
        Ok(octets) => octets,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(((Lecture::default(), Vec::new(), Vec::new(), None), Vec::new(), Vec::new()));
        }
        Err(e) => return Err(nommee(e, format!("reading the thread {}", chemin.display())).into()),
    };
    let ((lecture, issues, sceaux), lignes) = lire_octets_avec_lignes(&chemin, &octets)?;
    let rompu = premier_sceau_rompu(&octets, &sceaux).cloned();
    Ok(((lecture, issues, sceaux, rompu), lignes, octets))
}

/// Le nombre de notes du fil, lu comme par [`lire`], et celui des octets lus. Ses sceaux ne sont pas jugés : qui dit
/// une vague les juge en relisant.
pub(crate) fn compter_les_notes(kraken: &Path) -> Result<(usize, u64), Refus> {
    let chemin = kraken.join(FICHIER);
    let octets = match fs::read(&chemin) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        lus => lus.map_err(|e| nommee(e, format!("reading the thread {}", chemin.display())))?,
    };
    let ((lecture, ..), _) = lire_octets_avec_lignes(&chemin, &octets)?;
    Ok((lecture.notes.len(), octets.len() as u64))
}

/// Le nombre d'octets du fil, sans le lire : de quoi savoir s'il a grandi depuis une lecture. `None` s'il ne s'ouvre
/// pas, un fil absent compris : seule une lecture dit alors pourquoi.
pub(crate) fn taille_du_fil(kraken: &Path) -> Option<u64> {
    fs::File::open(kraken.join(FICHIER)).and_then(|fil| fil.metadata()).ok().map(|fil| fil.len())
}

/// Les sceaux du fil de `kraken`, dans l'ordre du fil, pour les essais.
#[cfg(test)]
pub(crate) fn lire_sceaux(kraken: &Path) -> Vec<SceauVague> {
    lire_avec_sceaux(kraken).unwrap().2.into_iter().map(|lu| lu.sceau).collect()
}

/// Le quota du jour du dossier de Kraken, en micro-dollars : le fichier `<dossier>/profils/quota`, que les réglages
/// d'une main ferment comme les profils. Une ligne : un nombre décimal positif de dollars par jour, deux décimales au
/// plus (`5`, `12.50`) ; un BOM de tête et les fins de ligne sont tolérés. Absent, `None` : rien ne se vérifie.
/// Illisible ou mal formé, c'est le refus 6030, qui nomme le fichier.
pub(crate) fn lire_quota(kraken: &Path) -> Result<Option<u64>, Refus> {
    let chemin = kraken.join(profil::PROFILS).join("quota");
    let refus = |preuve: String| {
        let correction = format!(
            "Write one line in {}: a positive number of dollars per day, two decimals at most (12.50); or remove \
             the file to stop bounding the spend.",
            chemin.display()
        );
        Refus::new(Code::Quota, preuve, correction)
    };
    let octets = match fs::read(&chemin) {
        Ok(octets) => octets,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(None),
        Err(e) => return Err(refus(nommee(e, format!("reading the quota {}", chemin.display())).to_string())),
    };
    let texte = String::from_utf8(octets).map_err(|e| {
        refus(format!("{}: invalid UTF-8 after byte {}", chemin.display(), e.utf8_error().valid_up_to()))
    })?;
    match quota_de(&texte) {
        Some(micro_dollars) => Ok(Some(micro_dollars)),
        None => Err(refus(format!("{}: \"{}\" is not a positive number of dollars", chemin.display(), texte.trim()))),
    }
}

/// Les micro-dollars que dit le texte du fichier du quota, `None` s'il est mal formé : zéro, une virgule, un signe, un
/// exposant, trois décimales, plusieurs lignes ou un nombre qui ne tient pas.
fn quota_de(texte: &str) -> Option<u64> {
    let ligne = texte.strip_prefix('\u{feff}').unwrap_or(texte).trim_end_matches(['\r', '\n']).trim();
    let (entier, decimales) = match ligne.split_once('.') {
        Some((entier, decimales)) if !decimales.is_empty() => (entier, decimales),
        Some(_) => return None,
        None => (ligne, ""),
    };
    let chiffres = |texte: &str| texte.bytes().all(|c| c.is_ascii_digit());
    if entier.is_empty() || decimales.len() > 2 || !chiffres(entier) || !chiffres(decimales) {
        return None;
    }
    let centimes =
        entier.parse::<u64>().ok()?.checked_mul(100)?.checked_add(format!("{decimales:0<2}").parse().ok()?)?;
    centimes.checked_mul(10_000).filter(|&micro_dollars| micro_dollars > 0)
}

/// La dépense estimée du jour, en micro-dollars : la somme des `micro_dollars` des `main.usage` de base `estime` du fil
/// du dossier de Kraken dont l'instant tombe le jour `jour`, `AAAA-MM-JJ` en UTC. Le forfait et l'inconnu ne comptent
/// pas. Une lecture du fil qui échoue est son refus, tel quel.
// raccourci : tout le fil se relit à chaque départ ; monter vers un total tenu par le nœud quand le fil pèsera.
pub(crate) fn depense_du_jour(kraken: &Path, jour: &str) -> Result<u64, Refus> {
    let total = lire(kraken)?.notes.iter().fold(0u64, |total, note| match &note.evenement {
        Evenement::Usage { micro_dollars, base: Base::Estime, .. } if note.instant.starts_with(jour) => {
            total.saturating_add(*micro_dollars)
        }
        _ => total,
    });
    Ok(total)
}

/// Le profil `nom` du dossier de Kraken : son fichier, `<dossier>/profils/<nom>.profil`, lu par [`profil::lire`] avec
/// `LYDITE_CLAUDE` ; s'il est absent, le profil intégré du même nom, dont l'empreinte acceptée se garde au même chemin
/// que celle d'un fichier ([`Profil::avec_garde`]) ; sinon le refus 6001. Un nom hors de `[A-Za-z0-9_-]` est le refus
/// 6007, un fichier qui ne se lit pas en UTF-8 le refus 6008. Rien n'est écrit.
pub(crate) fn charger_dans(nom: &str, dossier: &Path) -> Result<Profil, Refus> {
    let chemin = fichier(nom, dossier)?;
    let kraken_claude = env::var("LYDITE_CLAUDE").ok();
    match (lire_fichier(nom, &chemin)?, integre(nom)) {
        (Some(texte), _) => profil::lire(nom, &texte, Some(&chemin), kraken_claude.as_deref()),
        (None, Some(texte)) => profil::lire(nom, texte, None, kraken_claude.as_deref())
            .map(|profil| profil.avec_garde(chemin.with_extension("empreinte"))),
        (None, None) => Err(inconnu(nom, &chemin)),
    }
}

/// `lydite accepter <nom>` : lit et valide le fichier du profil, ou prend le texte du profil intégré s'il n'a pas de
/// fichier, puis écrit son empreinte dans `<dossier>/profils/<nom>.empreinte`, que le dossier `profils` manque ou
/// non. Rend le texte du profil et son empreinte, que l'humain voit. C'est la fin du geste d'écrire le profil, que
/// tout processus du compte peut faire. Refus : le nom (6007), le fichier (6008, 6009, 6010), un profil sans fichier
/// ni profil intégré (6001), l'écriture de l'empreinte (6006).
pub(crate) fn accepter(nom: &str, dossier: &Path) -> Result<(String, String), Refus> {
    let chemin = fichier(nom, dossier)?;
    let texte = match (lire_fichier(nom, &chemin)?, integre(nom)) {
        (Some(texte), _) => {
            profil::lire(nom, &texte, Some(&chemin), None)?;
            texte
        }
        (None, Some(texte)) => texte.to_string(),
        (None, None) => return Err(inconnu(nom, &chemin)),
    };
    let (garde, empreinte) = (chemin.with_extension("empreinte"), empreinte(&texte));
    if let Some(profils) = garde.parent() {
        fs::create_dir_all(profils).map_err(|e| nommee(e, format!("creating the folder {}", profils.display())))?;
    }
    fs::write(&garde, &empreinte).map_err(|e| nommee(e, format!("writing the fingerprint {}", garde.display())))?;
    Ok((texte, empreinte))
}

/// Efface l'accord sur le conducteur d'un profil de la sorte `commande`, avant que [`accepter`] écrive celui du profil
/// : que l'un ou l'autre ne s'écrive pas, et rien ne vaut plus accord sur un script que l'humain n'a pas vu passer.
/// Rien pour tout autre profil. Un accord qui ne s'efface pas est le refus 6006.
pub(crate) fn oublier_le_conducteur(nom: &str, dossier: &Path) -> Result<(), Refus> {
    let Some((_, accord)) = accord_du_conducteur(nom, dossier)? else { return Ok(()) };
    match fs::remove_file(&accord) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            Err(nommee(e, format!("erasing the fingerprint {}", accord.display())).into())
        }
        _ => Ok(()),
    }
}

/// La suite de [`accepter`] sous la sorte `commande`, une fois l'accord d'avant effacé ([`oublier_le_conducteur`]) :
/// le SHA-256 du contenu du conducteur, qui recevra la clé, s'écrit à côté de l'empreinte du profil
/// ([`ACCORD_DU_CONDUCTEUR`]), et la ligne rendue le dit ; `None` pour tout autre profil. Un conducteur qui ne se lit
/// pas n'est pas un refus, car `lydite rehearse` s'en passe : la ligne le dit, et le lancement refuse
/// ([`Profil::garder_le_conducteur`]). Un accord qui ne s'écrit pas est le refus 6006.
pub(crate) fn accepter_le_conducteur(nom: &str, dossier: &Path) -> Result<Option<String>, Refus> {
    let Some((conducteur, accord)) = accord_du_conducteur(nom, dossier)? else { return Ok(None) };
    match empreinte_du_fichier(&conducteur) {
        Ok(vu) => {
            fs::write(&accord, &vu).map_err(|e| nommee(e, format!("writing the fingerprint {}", accord.display())))?;
            Ok(Some(format!("conductor fingerprint: {vu}")))
        }
        Err(vu) => Ok(Some(format!(
            "the conductor {} cannot be read ({vu}): its content is not accepted, and no earlier acceptance of it \
             holds. Accept this profile again once it can be read, before you launch",
            conducteur.display()
        ))),
    }
}

/// Le conducteur du profil `nom` et le fichier de son accord ; `None` pour un profil qui n'en a pas.
fn accord_du_conducteur(nom: &str, dossier: &Path) -> Result<Option<(PathBuf, PathBuf)>, Refus> {
    let profil = charger_dans(nom, dossier)?;
    let Some((_, conducteur, _)) = profil.conducteur() else { return Ok(None) };
    Ok(Some((conducteur.to_path_buf(), fichier(nom, dossier)?.with_extension(ACCORD_DU_CONDUCTEUR))))
}

/// Les octets du fichier `chemin`. Seul un fichier se lit : un tube bloquerait.
pub(crate) fn octets_du_fichier(chemin: &Path) -> Result<Vec<u8>, String> {
    if !fs::metadata(chemin).map_err(|e| e.to_string())?.is_file() {
        return Err("it is not a file".into());
    }
    fs::read(chemin).map_err(|e| e.to_string())
}

/// Le SHA-256 du fichier `chemin`, en 64 hexadécimaux minuscules ([`octets_du_fichier`]).
pub(crate) fn empreinte_du_fichier(chemin: &Path) -> Result<String, String> {
    octets_du_fichier(chemin).map(|octets| hex(&sha256(&octets)))
}

/// L'empreinte qu'a acceptée l'humain, lue dans `garde`, le fichier qu'écrit [`accepter`] ou
/// [`accepter_le_conducteur`], sans les blancs qui l'entourent : la lecture que reçoivent [`Profil::garder_selon`] et
/// [`Profil::garder_le_conducteur`]. `None` si le fichier est absent ; une lecture ratée est le refus 6006, qui le
/// nomme.
pub(crate) fn lire_empreinte(garde: &Path) -> Result<Option<String>, Refus> {
    match fs::read(garde) {
        Ok(octets) => Ok(Some(String::from_utf8_lossy(&octets).trim().to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(nommee(e, format!("reading the fingerprint {}", garde.display())).into()),
    }
}

/// Le dossier de connexion de Claude `dossier` garde un fichier de connexion, `.credentials.json` : seule son existence
/// se regarde, jamais son contenu. Un fichier qu'on ne peut pas dire absent (un refus d'accès, un lien cassé) compte
/// comme là : Kraken ne ferme pas les yeux sur ce qu'il ne voit pas.
pub(crate) fn connexion_presente(dossier: &Path) -> bool {
    let absent = |e: &io::Error| matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory);
    !matches!(fs::symlink_metadata(dossier.join(".credentials.json")), Err(e) if absent(&e))
}

/// Les noms des fichiers où un agent range ses clés : `.env` et `auth.json`.
const FICHIERS_DE_CLES: [&str; 2] = [".env", "auth.json"];

/// Le fichier de clés que ce chemin montre : lui-même s'il en porte le nom (`.env` ou `auth.json`, dans quelque casse
/// que ce soit), sinon celui qui est à sa racine, s'il y en a un. Seule son existence se regarde, jamais son contenu :
/// un tube ou une socket de ce nom en est un, comme un lien cassé, dont la cible peut venir, et une entrée qu'on ne
/// peut pas dire absente (un refus d'accès), ou un dossier qui ne se liste pas. Un dossier de ce nom n'en est pas un
/// (un environnement Python s'appelle souvent `.env`), et plus bas que la racine rien n'est cherché.
// raccourci : un lien d'un autre nom vers un fichier de clés passe, et la clé d'un autre outil ne se voit pas ; monter
// (suivre les liens, chercher plus bas) si une main de la sorte `commande` doit s'en voir fermer d'autres
pub(crate) fn fichier_de_cles(chemin: &Path) -> Option<PathBuf> {
    let absent = |e: &io::Error| matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory);
    let present = |fichier: &Path| !fichier.is_dir() && !matches!(fs::symlink_metadata(fichier), Err(e) if absent(&e));
    let nomme = |fichier: &Path| {
        let nom = fichier.file_name().map(|nom| sans_casse(Path::new(nom)));
        FICHIERS_DE_CLES.iter().any(|cles| nom.as_deref() == Some(&sans_casse(Path::new(cles))))
    };
    if nomme(chemin) && present(chemin) {
        return Some(chemin.to_path_buf());
    }
    // Le nom ordinaire d'abord, qui se voit sans lister, puis toute autre casse.
    if let Some(fichier) = FICHIERS_DE_CLES.iter().map(|nom| chemin.join(nom)).find(|fichier| present(fichier)) {
        return Some(fichier);
    }
    let racine = fs::read_dir(chemin).and_then(|entrees| entrees.map(|vue| Ok(vue?.path())).collect());
    match racine {
        Ok(racine) => Vec::into_iter(racine).find(|fichier| nomme(fichier) && present(fichier)),
        Err(e) => (!absent(&e)).then(|| chemin.join(FICHIERS_DE_CLES[0])),
    }
}

/// Le fichier du profil `nom` : `<dossier>/profils/<nom>.profil`. Un nom hors de `[A-Za-z0-9_-]`, qui sortirait de
/// `profils` ou viserait un autre fichier, est le refus 6007.
fn fichier(nom: &str, dossier: &Path) -> Result<PathBuf, Refus> {
    if nom.is_empty() || !nom.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)) {
        return Err(Refus::new(
            Code::ProfilNomRefuse,
            format!("profile \"{nom}\""),
            "Name the profile with ASCII letters, digits, \"_\" and \"-\": its file is \
             <state folder>/profils/<name>.profil.",
        ));
    }
    Ok(dossier.join(profil::PROFILS).join(format!("{nom}.profil")))
}

/// Le texte du fichier du profil `nom`, `None` s'il est absent. Une lecture ratée, ou des octets qui ne sont pas de
/// l'UTF-8, sont le refus 6008, qui nomme le chemin ; le message d'une erreur d'E/S y passe tel quel.
fn lire_fichier(nom: &str, chemin: &Path) -> Result<Option<String>, Refus> {
    let illisible = |preuve: String| {
        let correction = format!("Make {} readable as UTF-8, then accept it: lydite accept {nom}.", chemin.display());
        Refus::new(Code::ProfilIllisible, preuve, correction)
    };
    match fs::read(chemin) {
        Ok(octets) => String::from_utf8(octets).map(Some).map_err(|e| {
            illisible(format!("{}: invalid UTF-8 after byte {}", chemin.display(), e.utf8_error().valid_up_to()))
        }),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(illisible(nommee(e, format!("reading the profile {}", chemin.display())).to_string())),
    }
}

/// Le refus 6001 d'un profil sans fichier ni profil intégré de ce nom.
fn inconnu(nom: &str, chemin: &Path) -> Refus {
    Refus::new(
        Code::ProfilInconnu,
        format!("unknown profile \"{nom}\": {} is absent, and no built-in profile has this name", chemin.display()),
        format!(
            "Write {} then accept it (lydite accept {nom}), or accept the built-in profile and name it: lydite \
             accept claude.",
            chemin.display()
        ),
    )
}

#[cfg(test)]
mod tests;
