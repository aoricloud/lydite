//! La main Claude Code : son processus, son dialogue en stream-json et son dossier temporaire.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::mem;
use std::path::{self, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use crate::branchements::bac::temporaire_de;
use crate::branchements::git::IDENTITE;
use crate::branchements::processus::{
    SORTIE, attendre, dossiers_absolus, echeance, lancer, retire_de_l_env, sans_session, tuer_et_attendre,
    tuer_les_restes,
};
use crate::coeur::cles::{coupe_hors_de, fins_de, porte_une_trace, queue_sans_couper};
use crate::coeur::json::Json;
use crate::coeur::profil::Environnement;
use crate::coeur::protocole::{self, Attendu, Constat, DEMANDES, Ligne};

/// Le temps qu'ont les quatre réponses de contrôle, puis l'ouverture, chacune, jamais plus que ce qui reste du délai de
/// la main.
// raccourci : 60 s pour l'ouverture, vue en moins de 2 s ; monter dans le profil si une machine lente le demande
const BORNE: Duration = Duration::from_secs(60);

/// Joue la main une fois dans le bac, sous `delai` : Ok(sortie) si elle finit sans erreur, sinon Err(erreur), avec le
/// constat de ce que Kraken a lu d'elle, même sur un écart. Sans `attendu`, la main est brute : sa
/// consigne en texte sur son entrée, sa sortie telle quelle, ses textes d'erreur, aucun constat. Avec, elle parle en
/// stream-json (voir protocole.rs) : ses réponses de contrôle se jugent contre `attendu` avant sa consigne, son
/// ouverture dès qu'elle arrive, et sa sortie est le texte de son résultat. Au délai, sur un écart ou à une borne, son
/// arbre meurt ; une erreur de délai commence par « hand: timed out (N s) ». `kraken` met le dossier de
/// l'exécutable de Kraken en tête de son `PATH` ([`path_de_kraken`]). `fournisseur` est ce que l'environnement de la
/// main reçoit et perd du fournisseur de son profil, s'il en nomme un : l'URL de l'API, sa clé et le nom de la variable
/// qui la tient, ou ce seul nom pour une main qui parle chez Anthropic ; ils ne vont qu'à la main ([`partir`]).
pub(crate) fn jouer(
    argv: &[String],
    bac: &Path,
    consigne: &str,
    delai: Duration,
    attendu: Option<&Attendu>,
    kraken: bool,
    fournisseur: Option<Environnement>,
) -> (Option<Constat>, Result<String, ErreurMain>) {
    let partie = partir(argv, bac, delai, kraken, fournisseur);
    let mut constat = Constat { jamais_partie: partie.is_err(), ..Constat::default() };
    let jeu = partie.map_err(ErreurMain::Autre).and_then(|mut main| match attendu {
        None => main.brute(consigne),
        Some(attendu) => main.dialoguer(attendu, consigne, &mut constat),
    });
    (attendu.map(|_| constat), sans_ses_restes(bac, jeu))
}

/// La main est sortie : ce qu'elle a laissé derrière elle dans son bac meurt. Un échec ne change pas son résultat vert,
/// ni la nature de son erreur.
pub(super) fn sans_ses_restes(bac: &Path, jeu: Result<String, ErreurMain>) -> Result<String, ErreurMain> {
    let (tuee, jeu) = match jeu {
        Ok(sortie) => (false, Ok(sortie)),
        Err(ErreurMain::Tuee(texte)) => (true, Err(texte)),
        Err(ErreurMain::Autre(texte)) => (false, Err(texte)),
    };
    apres_la_mise_a_mort(jeu, tuer_les_restes(bac)).map_err(|texte| match tuee {
        true => ErreurMain::Tuee(texte),
        false => ErreurMain::Autre(texte),
    })
}

/// L'erreur d'une main : son texte, et par son type si Kraken l'a tuée à son délai. Aucune décision ne lit le texte.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ErreurMain {
    /// Kraken a tué l'arbre de la main à son délai : « hand: timed out (N s) », puis la suite.
    Tuee(String),
    /// Toute autre erreur.
    Autre(String),
}

impl ErreurMain {
    /// Le texte de l'erreur, quelle qu'elle soit.
    pub(crate) fn texte(self) -> String {
        match self {
            Self::Tuee(texte) | Self::Autre(texte) => texte,
        }
    }
}

impl From<String> for ErreurMain {
    fn from(texte: String) -> Self {
        Self::Autre(texte)
    }
}

/// Le jeu de la main, une fois ses restes tués : un échec de la mise à mort s'ajoute à une erreur ; une sortie verte
/// reste intacte (l'échec se dit sur stderr), car son texte se lit encore pour sa dernière ligne.
pub(crate) fn apres_la_mise_a_mort(jeu: Result<String, String>, mort: Result<(), String>) -> Result<String, String> {
    match (jeu, mort) {
        (jeu, Ok(())) => jeu,
        (Ok(sortie), Err(e)) => {
            eprintln!("kill of the hand's leftovers: {e}");
            Ok(sortie)
        }
        (Err(erreur), Err(e)) => Err(format!("{erreur}; kill: {e}")),
    }
}

/// D'où vient une ligne de la main.
#[derive(Clone, Copy)]
enum Voie {
    Sortie,
    Erreur,
    /// Aucune : sa clé s'est montrée sur l'une des deux, dans une ligne qui se garde ou non.
    CleVue,
}

/// Ce qu'un fil de lecture rapporte : une ligne de sa voie, `\n` compris, ou `None` à la fin de la voie.
type Lu = (Voie, Option<Vec<u8>>);

/// L'échéance d'une attente est passée.
pub(super) struct Echue;

/// Une main partie : son processus, son entrée, ce que ses fils de lecture rapportent, et la fin de son délai.
pub(super) struct Partie {
    enfant: Child,
    /// Ce qui part sur son entrée : l'entrée se ferme quand il tombe, une fois tout écrit.
    pub(super) entree: Option<Sender<String>>,
    lu: Receiver<Lu>,
    /// Ce qu'elle a écrit sur ses erreurs ; sous une [`Borne`], leur fin.
    erreurs: Vec<u8>,
    sortie_finie: bool,
    erreurs_finies: bool,
    pub(super) fin: Instant,
    delai: Duration,
    /// La clé d'une main murée, vide pour toute autre : aucune erreur ne la coupe en deux ([`Partie::queue`]).
    cle: String,
    /// Le mur d'une main murée s'est formé sans le programme de son conducteur ([`Partie::resultat`]).
    pub(super) sans_programme: bool,
    /// Une main murée a écrit sa clé, sur une ligne que Lydite garde ou non.
    pub(super) cle_vue: bool,
}

/// Lance la main dans le bac, sous `delai` : sa sortie et ses erreurs lues ligne à ligne dans des fils d'exécution, son
/// entrée écrite dans un autre, son dossier temporaire à côté du bac, l'identité de Kraken pour ses commits, sans les
/// variables que [`retire_de_l_env`] désigne, et, avec `kraken`, le `PATH` de [`path_de_kraken`]. Avec
/// `Environnement::Fournisseur`, `(URL de l'API, clé, nom de la variable qui tient la clé)`, elle reçoit
/// `ANTHROPIC_BASE_URL` et `ANTHROPIC_API_KEY`, et perd cette variable et un `ANTHROPIC_AUTH_TOKEN` hérité : le jeton
/// de l'humain ne va pas chez un autre fournisseur, et la clé ne va qu'à la main. L'ordre compte : la variable est
/// retirée avant que `ANTHROPIC_API_KEY` ne soit posée, car le profil peut nommer `ANTHROPIC_API_KEY` elle-même. Avec
/// `Environnement::SansLaCle`, elle parle chez Anthropic sous la connexion de l'humain, et ne perd que la variable
/// nommée. Sans fournisseur, rien de cela ne change.
/// Elle ne pose pas `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB`, car avec elle Claude Code ouvre la session en `default` au
/// lieu de `acceptEdits` et la main ne peut plus éditer. Un argv vide est une erreur, pas une panique.
fn partir(
    argv: &[String],
    bac: &Path,
    delai: Duration,
    kraken: bool,
    fournisseur: Option<Environnement>,
) -> Result<Partie, String> {
    let fin = echeance(delai);
    let Some((programme, args)) = argv.split_first() else {
        return Err("hand: no program to start, the hand's command is empty".into());
    };
    let mut commande = Command::new(programme);
    commande.args(args).current_dir(bac).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Ses commits sont ceux de Kraken : ni le nom ni l'adresse de l'humain.
    commande.envs(IDENTITE);
    match fournisseur {
        Some(Environnement::Fournisseur(fournisseur)) => {
            commande
                .env_remove("ANTHROPIC_AUTH_TOKEN")
                .env_remove(fournisseur.variable)
                .env("ANTHROPIC_BASE_URL", fournisseur.api)
                .env("ANTHROPIC_API_KEY", fournisseur.cle);
        }
        // Chez Anthropic, sous la connexion de l'humain : la clé du fournisseur ne va qu'aux mains qui lui parlent.
        Some(Environnement::SansLaCle(variable)) => {
            commande.env_remove(variable);
        }
        None => {}
    }
    if kraken {
        commande.env("PATH", path_de_kraken()?);
    }
    if let Some(temporaire) = temporaire(bac, false)? {
        let noms: &[&str] = if cfg!(windows) { &["TEMP", "TMP"] } else { &["TMPDIR"] };
        for nom in noms {
            commande.env(nom, &temporaire);
        }
    }
    // raccourci : hors du bac à sable (la preuve prêtée sous un mur demandé, une main sans bac à sable), les commandes
    // voient encore la clé du fournisseur ; monter quand le mur sera exigé partout, ou quand la main passera en mode
    // `default` avec des règles `allow`.
    let enfant =
        lancer(sans_session(&mut commande, retire_de_l_env)).map_err(|e| format!("cannot start {programme}: {e}"))?;
    Ok(ecouter(enfant, fin, delai, None, ""))
}

/// Ce que Lydite garde d'une main dont il ne croit que quelques lignes, quoi qu'elle écrive : sa mémoire n'en dépend
/// pas.
#[derive(Clone, Copy)]
pub(super) struct Borne {
    /// Le plus long d'une ligne, dont la suite se jette, et de la fin de ses erreurs.
    pub(super) octets: usize,
    /// La sorte d'une ligne de sa sortie, `None` d'une ligne que Lydite ne lit pas. Seule la première de chaque sorte
    /// se garde : une main qui en répète une n'en chasse pas une autre, et leur nombre est celui des sortes.
    pub(super) sorte: fn(&[u8]) -> Option<u8>,
}

/// La main partie, écoutée : sa sortie et ses erreurs se lisent ligne à ligne dans des fils d'exécution, son entrée
/// s'écrit dans un autre. Ses trois voies sont des tuyaux, demandés à son lancement. Sans `borne`, tout se garde. `cle`
/// est celle d'une main murée, que rien de ce qui se jette ici ne coupe en deux ; vide pour toute autre.
#[expect(clippy::expect_used, reason = "tuyaux demandés au lancement de l'enfant")]
pub(super) fn ecouter(mut enfant: Child, fin: Instant, delai: Duration, borne: Option<Borne>, cle: &str) -> Partie {
    let (envoi, lu) = mpsc::channel();
    lire_en_fond(enfant.stdout.take().expect("stdout en tuyau"), Voie::Sortie, envoi.clone(), borne, cle);
    lire_en_fond(enfant.stderr.take().expect("stderr en tuyau"), Voie::Erreur, envoi, borne, cle);
    let entree = Some(ecrivain(enfant.stdin.take().expect("stdin en tuyau")));
    let (erreurs, cle) = (Vec::new(), cle.to_string());
    Partie {
        enfant,
        entree,
        lu,
        erreurs,
        sortie_finie: false,
        erreurs_finies: false,
        fin,
        delai,
        cle,
        sans_programme: false,
        cle_vue: false,
    }
}

/// Le dossier temporaire de la main ([`temporaire_de`]), créé par un `create_dir` qui ne crée jamais de parent, une
/// fois vu que le bac est un dossier qui existe. Avec `vider` (sous un mur exigé), il est recréé vide à chaque
/// tentative, la relance comprise : celui d'une tentative d'avant s'efface d'abord. Sans, il reste tel quel s'il est
/// là, pour qu'un fichier tenu sous Windows ne fasse pas échouer une relance. `None` pour un bac absent : la main n'y
/// part pas, son lancement le dit, et rien n'est créé. Un bac sans nom de dossier est une erreur.
pub(crate) fn temporaire(bac: &Path, vider: bool) -> Result<Option<PathBuf>, String> {
    if !bac.is_dir() {
        return Ok(None);
    }
    let absolu =
        path::absolute(bac).map_err(|e| format!("hand: absolute path of the sandbox {}: {e}", bac.display()))?;
    let Some(temporaire) = temporaire_de(&absolu) else {
        return Err(format!("hand: the sandbox {} has no name, its temporary folder cannot be formed", bac.display()));
    };
    // raccourci : seul le rangement d'une vague à --pr efface le dossier temporaire, avec le bac d'une tâche assemblée
    // dont le travail est poussé (bac::retirer) ; tout autre reste avec son bac ; monter quand Kraken rangera aussi les
    // vagues sans --pr
    let impossible = |e: io::Error| format!("hand: cannot make the temporary folder {}: {e}", temporaire.display());
    if temporaire.is_dir() {
        if !vider {
            return Ok(Some(temporaire));
        }
        fs::remove_dir_all(&temporaire).map_err(impossible)?;
    }
    fs::create_dir(&temporaire).map_err(impossible)?;
    Ok(Some(temporaire))
}

/// Le `PATH` d'une main dont la preuve prêtée est une commande de Kraken (voir `Juge`) : le dossier de l'exécutable de
/// Kraken, puis le `PATH` de Kraken tel quel, à l'octet près. C'est le seul droit qu'elle a de plus qu'une autre main.
/// Un exécutable introuvable, ou un dossier qui ne s'écrit pas dans un `PATH` (un `"` sous Windows, un `:` ailleurs),
/// est une erreur : la main ne part pas.
fn path_de_kraken() -> Result<OsString, String> {
    let mut path = dossier_de_lydite_en_tete(Vec::new())?;
    if let Some(ancien) = env::var_os("PATH").filter(|ancien| !ancien.is_empty()) {
        path.push(if cfg!(windows) { ";" } else { ":" });
        path.push(ancien);
    }
    Ok(path)
}

/// Le `PATH` d'une main murée qui juge : le dossier de l'exécutable de Lydite, puis les dossiers absolus de celui de
/// Lydite, les seuls que son mur laisse passer ([`dossiers_absolus`]).
pub(super) fn path_de_lydite() -> Result<OsString, String> {
    dossier_de_lydite_en_tete(dossiers_absolus(&env::var_os("PATH").unwrap_or_default()))
}

/// Un `PATH` dont le dossier de l'exécutable de Lydite est le premier, et `suite` le reste.
fn dossier_de_lydite_en_tete(suite: Vec<PathBuf>) -> Result<OsString, String> {
    let exe = env::current_exe().map_err(|e| format!("hand: Lydite's executable cannot be found: {e}"))?;
    let Some(dossier) = exe.parent() else {
        return Err(format!("hand: Lydite's executable {} has no folder", exe.display()));
    };
    env::join_paths(std::iter::once(dossier.to_path_buf()).chain(suite))
        .map_err(|e| format!("hand: Lydite's folder {} cannot be written in a PATH: {e}", dossier.display()))
}

/// Ce qui écrit sur l'entrée de la main, dans un fil à lui : une écriture qui bloque, devant une main qui ne lit pas,
/// ne retient pas Kraken. L'entrée se ferme quand l'envoi tombe, une fois tout écrit, ou dès qu'une écriture rate.
fn ecrivain(mut entree: ChildStdin) -> Sender<String> {
    let (envoi, recu) = mpsc::channel::<String>();
    thread::spawn(move || {
        for texte in recu {
            // Une main qui meurt sans lire casse le tuyau ; sa sortie le dira.
            if entree.write_all(texte.as_bytes()).is_err() {
                break;
            }
        }
    });
    envoi
}

/// Lit `flux` ligne à ligne dans un fil à lui, chaque ligne envoyée telle quelle, puis la fin de la voie. Sous une
/// `borne`, il trie lui-même, car ce qu'il envoie s'amasse tant que Lydite ne le reçoit pas : les seules lignes utiles
/// de la sortie, et la fin des erreurs d'un seul coup, quand elles finissent, `cle` jamais coupée en deux. Il lit
/// toujours tout : la main ne se bloque pas. Il cherche aussi `cle` dans tout ce qu'il lit, avant d'en jeter.
fn lire_en_fond(flux: impl Read + Send + 'static, voie: Voie, envoi: Sender<Lu>, borne: Option<Borne>, cle: &str) {
    let cle = cle.to_string();
    thread::spawn(move || {
        let mut lecteur = BufReader::new(flux);
        let octets = borne.map_or(usize::MAX, |borne| borne.octets);
        let (mut fin, mut gardees) = (Vec::new(), Vec::new());
        let traces = fins_de(&cle);
        // D'une ligne plus longue que la borne, la fin du bout d'avant : la clé peut être à cheval sur deux bouts.
        let (mut avant, mut vue, mut longue) = (Vec::new(), traces.is_empty(), false);
        loop {
            let mut ligne = Vec::new();
            match lecteur.by_ref().take(octets as u64).read_until(b'\n', &mut ligne) {
                Ok(n) if n > 0 => {}
                // La fin de la voie, ou une lecture ratée.
                _ => break,
            }
            // La suite d'une ligne trop longue n'est pas une ligne : elle ne prend la place d'aucune.
            let suite = mem::replace(&mut longue, !ligne.ends_with(b"\n"));
            if !vue {
                avant.extend_from_slice(&ligne);
                vue = porte_une_trace(&avant, &traces);
                let reste = if longue { traces.iter().map(Vec::len).max().unwrap_or(0) } else { 0 };
                avant.drain(..avant.len().saturating_sub(reste));
                if vue {
                    let _ = envoi.send((Voie::CleVue, None));
                }
            }
            match (borne, voie) {
                (Some(_), Voie::Erreur) => {
                    fin.extend(ligne);
                    // Au double seulement : couper à chaque ligne déplacerait tout le reste à chaque fois.
                    if fin.len() >= 2 * octets {
                        fin.drain(..coupe_hors_de(&fin, fin.len() - octets, &cle));
                    }
                    continue;
                }
                (Some(borne), Voie::Sortie) => match (borne.sorte)(&ligne).filter(|_| !suite || octets > 0) {
                    Some(sorte) if !gardees.contains(&sorte) => gardees.push(sorte),
                    _ => continue,
                },
                _ => {}
            }
            if envoi.send((voie, Some(ligne))).is_err() {
                return;
            }
        }
        if !fin.is_empty() {
            fin.drain(..coupe_hors_de(&fin, fin.len().saturating_sub(octets), &cle));
            let _ = envoi.send((voie, Some(fin)));
        }
        let _ = envoi.send((voie, None));
    });
}

impl Partie {
    /// Attend un rapport des fils de lecture jusqu'à l'échéance et le range : une ligne d'erreur s'amasse, la fin d'une
    /// voie se note. Rend la ligne de sortie qu'il porte, `None` s'il n'en porte pas, `Err(Echue)` si rien n'est venu
    /// avant l'échéance. Passée l'échéance, plus rien ne se lit : une main qui écrit sans cesse n'y échappe pas.
    fn recevoir(&mut self, echeance: Instant) -> Result<Option<Vec<u8>>, Echue> {
        let reste = echeance.saturating_duration_since(Instant::now());
        if reste.is_zero() {
            return Err(Echue);
        }
        match self.lu.recv_timeout(reste) {
            Ok((Voie::Sortie, Some(ligne))) => return Ok(Some(ligne)),
            Ok((Voie::Sortie, None)) => self.sortie_finie = true,
            Ok((Voie::Erreur, Some(ligne))) => self.erreurs.extend(ligne),
            Ok((Voie::Erreur, None)) => self.erreurs_finies = true,
            Ok((Voie::CleVue, _)) => self.cle_vue = true,
            Err(RecvTimeoutError::Timeout) => return Err(Echue),
            // Les deux fils sont partis : rien ne viendra plus.
            Err(RecvTimeoutError::Disconnected) => (self.sortie_finie, self.erreurs_finies) = (true, true),
        }
        Ok(None)
    }

    /// La prochaine ligne de sa sortie avant l'échéance, `None` à la fin de sa sortie.
    pub(super) fn ligne(&mut self, echeance: Instant) -> Result<Option<Vec<u8>>, Echue> {
        while !self.sortie_finie {
            if let Some(ligne) = self.recevoir(echeance)? {
                return Ok(Some(ligne));
            }
        }
        Ok(None)
    }

    /// Lit ses deux voies jusqu'à leur fin, ou jusqu'à l'échéance : ses erreurs s'amassent, le reste de sa sortie se
    /// perd.
    fn vider(&mut self, echeance: Instant) {
        while !(self.sortie_finie && self.erreurs_finies) && self.recevoir(echeance).is_ok() {}
    }

    /// Son statut, attendu jusqu'à la fin de son délai, puis la fin de ses voies, 10 s au plus. Au délai, son arbre
    /// meurt.
    pub(super) fn statut(&mut self) -> Result<ExitStatus, ErreurMain> {
        match attendre(&mut self.enfant, self.fin) {
            Ok(Some(statut)) => {
                self.vider(Instant::now() + SORTIE);
                Ok(statut)
            }
            Ok(None) => Err(self.temps_depasse()),
            Err(e) => Err(format!("cannot wait: {e}").into()),
        }
    }

    /// Tue son arbre, avant tout `wait`, puis attend sa sortie (`MORT`) et la fin de ses voies ([`SORTIE`]), 10 s au
    /// plus chacune. Rend l'échec de la mise à mort, s'il y en a un.
    fn tuer(&mut self) -> Result<(), String> {
        let mort = tuer_et_attendre(&mut self.enfant);
        self.entree = None;
        self.vider(Instant::now() + SORTIE);
        mort
    }

    /// [`Self::tuer`], dit comme la suite d'une erreur : rien, ou « ; kill: <e> ».
    fn tuer_en_texte(&mut self) -> String {
        self.tuer().err().map_or_else(String::new, |e| format!("; kill: {e}"))
    }

    /// Les 4000 derniers caractères de ce qu'elle a dit, et sa clé entière si la coupe tombe dedans : c'est ainsi que
    /// Lydite la reconnaît ensuite, pour la masquer ou refuser la tâche.
    pub(super) fn queue(&self, texte: &str) -> String {
        queue_sans_couper(texte, &self.cle)
    }

    /// L'erreur d'une main tuée au délai : « hand: timed out (N s) », hors de la coupe de `queue`, puis la fin de
    /// ses erreurs et l'échec de sa mise à mort, s'il y en a.
    pub(super) fn temps_depasse(&mut self) -> ErreurMain {
        let mise_a_mort = self.tuer_en_texte();
        let suite = self.avec_erreurs(String::new()) + &mise_a_mort;
        ErreurMain::Tuee(format!("hand: timed out ({} s){}", self.delai.as_secs_f32(), self.queue(&suite)))
    }

    /// Ce qu'elle a écrit sur ses erreurs, sans les blancs autour.
    pub(super) fn erreurs(&self) -> String {
        String::from_utf8_lossy(&self.erreurs).trim().to_string()
    }

    fn avec_erreurs(&self, debut: String) -> String {
        let erreurs = self.erreurs();
        if erreurs.is_empty() { debut } else { format!("{debut}: {erreurs}") }
    }

    /// La main brute : sa consigne en texte sur son entrée, qui se ferme derrière elle, puis toute sa sortie.
    /// Ok(sortie) si elle sort sans erreur, sinon Err(son statut, ses erreurs puis sa sortie).
    fn brute(&mut self, consigne: &str) -> Result<String, ErreurMain> {
        if let Some(entree) = self.entree.take() {
            let _ = entree.send(consigne.into());
        }
        let mut sortie = Vec::new();
        loop {
            match self.ligne(self.fin) {
                Ok(Some(ligne)) => sortie.extend(ligne),
                Ok(None) => break,
                Err(Echue) => return Err(self.temps_depasse()),
            }
        }
        let statut = self.statut()?;
        let texte = String::from_utf8_lossy(&sortie).into_owned();
        if !statut.success() {
            let erreur = String::from_utf8_lossy(&self.erreurs);
            return Err(self.queue(&format!("{statut}; {erreur}{texte}")).into());
        }
        Ok(texte)
    }

    /// La main en stream-json (voir protocole.rs) : ses demandes de contrôle, leurs réponses jugées, sa consigne, son
    /// ouverture jugée dès qu'elle arrive, puis son résultat. Les réponses, puis l'ouverture, ont chacune [`BORNE`] au
    /// plus, jamais plus que ce qui reste du délai. Au moindre écart, son arbre meurt, et sa consigne ne part pas si
    /// elle n'est pas encore partie. `constat` garde ce qui s'est lu d'elle, même sur un écart.
    fn dialoguer(&mut self, attendu: &Attendu, consigne: &str, constat: &mut Constat) -> Result<String, ErreurMain> {
        if let Some(entree) = &self.entree {
            let _ = entree.send(protocole::demandes());
        }
        let mut reponses = BTreeMap::new();
        let mut messages = protocole::Messages::new();
        // Ce qu'on attend a sa borne : les réponses, puis l'ouverture ; plus rien ensuite.
        let mut borne = Some(Instant::now() + BORNE);
        let (mut partie, mut ouverte) = (false, false);
        loop {
            let echeance = borne.map_or(self.fin, |borne| borne.min(self.fin));
            let ligne = match self.ligne(echeance) {
                Ok(Some(ligne)) => ligne,
                Ok(None) => {
                    let statut = self.statut()?;
                    let quoi = if partie { "no result" } else { "exit before its control responses" };
                    return Err(self.queue(&self.avec_erreurs(format!("hand: {quoi} ({statut})"))).into());
                }
                // Le délai tombe avant la borne : c'est l'erreur du délai.
                Err(Echue) if borne.is_some_and(|borne| borne < self.fin) => {
                    let manque = if partie {
                        format!("no opening in {} s", BORNE.as_secs())
                    } else {
                        let ids: Vec<&str> = DEMANDES.into_iter().filter(|id| !reponses.contains_key(*id)).collect();
                        format!("no control response in {} s: {}", BORNE.as_secs(), ids.join(", "))
                    };
                    return Err(format!("hand: {manque}{}", self.tuer_en_texte()).into());
                }
                Err(Echue) => return Err(self.temps_depasse()),
            };
            match protocole::lire_ligne(ligne.strip_suffix(b"\n").unwrap_or(&ligne)) {
                // Avant l'ouverture, une ligne illisible est un écart ; après, seule compte la ligne du résultat.
                Err(ecart) if !ouverte => return Err(format!("{ecart}{}", self.tuer_en_texte()).into()),
                Ok(Ligne::Reponse(id, reponse)) if !partie => {
                    reponses.insert(id, reponse);
                }
                Ok(Ligne::Ouverture(ouverture)) if !ouverte => {
                    let (version, jugement) = protocole::juger_ouverture(attendu, &ouverture);
                    constat.version = version;
                    constat.source_cle = protocole::source_cle(&ouverture);
                    if let Err(ecart) = jugement {
                        return Err(format!("{ecart}{}", self.tuer_en_texte()).into());
                    }
                    ouverte = true;
                    if partie {
                        borne = None;
                    }
                }
                // Une main tuée avant son résultat garde le cumul de ses lignes `assistant`, un usage par message.
                Ok(Ligne::Assistant(assistant)) if ouverte => {
                    protocole::cumuler(&mut constat.usage, &mut messages, &assistant);
                }
                Ok(Ligne::Resultat(resultat)) if ouverte && partie => {
                    return self.rendre(&resultat, constat);
                }
                _ => {}
            }
            if !partie && DEMANDES.iter().all(|id| reponses.contains_key(*id)) {
                let (mur_actif, jugement) = protocole::juger_reponses(attendu, &reponses);
                constat.mur_actif = mur_actif;
                if let Err(ecart) = jugement {
                    return Err(format!("{ecart}{}", self.tuer_en_texte()).into());
                }
                // La consigne part, et l'entrée se ferme derrière elle.
                if let Some(entree) = self.entree.take() {
                    let _ = entree.send(protocole::message(consigne));
                }
                partie = true;
                borne = (!ouverte).then(|| Instant::now() + BORNE);
            }
        }
    }

    /// Ce que dit la ligne `result` de la main, noté dans son `constat`, puis sa fin ([`Self::finir`]).
    pub(super) fn rendre(&mut self, resultat: &Json, constat: &mut Constat) -> Result<String, ErreurMain> {
        // Un `result` sans usage (jetons, dépense ou modèle) garde le cumul des `assistant`, dont il reprend pourtant
        // la durée et les tours.
        let usage = protocole::usage_du_resultat(resultat);
        // À zéro alors que la main a dit des jetons en route, il a perdu son compte, et le cumul gardé à sa place est
        // partiel : ses jetons de sortie sont provisoires.
        let perdu = usage.est_a_zero() && !constat.usage.est_a_zero();
        constat.depense_dite = !perdu && protocole::depense_dite(resultat);
        if !usage.est_vide() || constat.usage.est_vide() {
            constat.usage = usage;
        } else {
            constat.usage.duree_ms = usage.duree_ms;
            constat.usage.tours = usage.tours;
        }
        constat.coupure = protocole::coupure(resultat);
        constat.plafond = protocole::plafond_atteint(resultat);
        constat.compte = protocole::compte_lisible(resultat);
        constat.cle_refusee = protocole::cle_refusee(resultat);
        self.finir(protocole::resultat(resultat)).map_err(ErreurMain::Autre)
    }

    /// La fin d'une main qui a rendu son résultat : 10 s pour sortir, sinon son arbre meurt, et le résultat compte. Une
    /// main qui sort d'elle-même en erreur est rouge. L'échec de la mise à mort, ou une erreur de `attendre` (« cannot
    /// wait: <e> », après quoi l'arbre est tué comme au délai), passe par [`apres_la_mise_a_mort`].
    fn finir(&mut self, resultat: Result<String, String>) -> Result<String, String> {
        let (statut, mort) = match attendre(&mut self.enfant, Instant::now() + SORTIE) {
            Ok(Some(statut)) => (Some(statut), Ok(())),
            Ok(None) => (None, self.tuer()),
            Err(e) => {
                let attente = format!("cannot wait: {e}");
                (None, self.tuer().map_err(|m| format!("{attente}; kill: {m}")).and(Err(attente)))
            }
        };
        self.vider(Instant::now() + SORTIE);
        let jeu = resultat.map_err(|erreur| self.queue(&erreur)).and_then(|sortie| match statut {
            Some(statut) if !statut.success() => {
                Err(self.queue(&self.avec_erreurs(format!("hand: exited with an error ({statut})"))))
            }
            _ => Ok(sortie),
        });
        apres_la_mise_a_mort(jeu, mort)
    }
}

#[cfg(test)]
mod tests;
