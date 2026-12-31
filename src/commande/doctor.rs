//! `lydite doctor [<profil>]` : ce qui manque à quelqu'un qui installe Lydite pour lancer une vague, et pour chaque
//! manque quoi faire. Elle ne lance aucune main et n'écrit rien, hors ce qu'écrivent, puis
//! effacent, l'épreuve du mur de `preparer` et l'essai à blanc d'un conducteur.
//!
//! Chaque contrôle écrit une ligne sur stdout, `<état> <contrôle>: <détail>`, l'état valant `ok`, `missing` ou
//! `skipped` ; une ligne `missing` finit par ` Fix: <ce qu'il faut faire>`. La dernière ligne dit `ready`, ou
//! `not ready: <n> missing`. Le code de sortie vaut 0 si prêt, 1 sinon.
//!
//! Un programme qu'on lance ne montre rien de ce qu'il écrit, hors la première ligne de ses `--version` : `claude auth
//! status` écrit le courriel et l'organisation du compte, `gh auth status` son nom, et seul leur code de sortie
//! compte. Chaque appel est borné à [`DELAI`] : un programme qui ne se termine pas est un manque.
//!
//! Un profil de la sorte `commande`, dont la main n'est pas Claude Code, n'a besoin ni de `claude` ni de sa connexion.
//! `doctor` y dit de plus si son conducteur est accepté, et ce que son essai à blanc a trouvé
//! ([`crate::branchements::muree::a_blanc`]) : `preparer` le joue, dans le mur de la main et nulle part ailleurs.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt::Display;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::branchements::bac::temporaire_de;
use crate::branchements::dossier;
use crate::branchements::github::programme_gh;
use crate::branchements::muree::Essai;
use crate::branchements::natif;
use crate::branchements::processus::{attendre, echeance, tuer_et_attendre};
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::profil::{MurDuRejeu, PROFILS, Profil, integre};
use crate::coeur::texte::en_ligne;
use crate::conduite::mener::preparer_pour_doctor;

/// Le temps qu'a chaque programme pour répondre.
const DELAI: Duration = Duration::from_secs(30);

/// La longueur d'un chemin de socket, que Claude Code ne dépasse pas : 107 octets.
const SOCKET_MAX: usize = 107;

/// Le socket de pont que Claude Code ouvre dans le dossier temporaire d'un bac : `claude-http-` et 16 chiffres
/// hexadécimaux.
const SOCKET: &str = "claude-http-0123456789abcdef.sock";

/// Les versions de Claude Code dont Lydite a lu la sortie sans écart : celles que le README dit essayées.
// raccourci : la version jugée est celle de `LYDITE_CLAUDE` ou du `PATH`, non du `programme` d'un profil ; monter si
// un profil en nomme un
const CLAUDE_ESSAYES: [&str; 3] = ["2.1.312", "2.1.316", "2.1.317"];

/// Les programmes que `doctor` lance, et le temps de chacun.
pub(crate) struct Programmes {
    pub(crate) git: OsString,
    pub(crate) gh: OsString,
    pub(crate) claude: OsString,
    pub(crate) srt: OsString,
    /// Le `bwrap` du mur natif (`LYDITE_BWRAP`), que `doctor` ne lance que pour un profil `mur = natif`.
    pub(crate) bwrap: OsString,
    /// Le chemin de `lydite-reseau` (`LYDITE_RESEAU`, sinon à côté de `lydite`), ou pourquoi il n'y en a pas : `doctor`
    /// ne le regarde que pour un profil `mur = natif` qui permet des domaines, ou de la sorte `commande`.
    pub(crate) reseau: Result<PathBuf, String>,
    pub(crate) delai_git: Duration,
    pub(crate) delai_gh: Duration,
    /// Le délai de `claude --version` et de `claude auth status`.
    pub(crate) delai_claude: Duration,
    pub(crate) delai_srt: Duration,
    pub(crate) delai_bwrap: Duration,
}

/// Ce que `doctor` retient d'un profil que `preparer` a accepté.
pub(crate) struct ProfilVu {
    /// Vrai quand toutes les mains du profil parlent à son fournisseur, si bien qu'aucune n'a besoin d'un compte
    /// Claude ; faux sous `api_relecteur = anthropic`, dont le relecteur parle chez Anthropic sous la connexion Claude
    /// Code de l'humain.
    pub(crate) fournisseur: bool,
    /// Le profil exige le mur, que `preparer` a éprouvé.
    pub(crate) mur: bool,
}

impl ProfilVu {
    /// Ce que `doctor` retient du profil que `preparer` a accepté : `fournisseur` vaut vrai si la main et le relecteur
    /// parlent tous deux à un fournisseur (le profil du relecteur ne le garde pas sous `api_relecteur = anthropic`),
    /// `mur` vaut ce que le profil exige.
    pub(crate) fn de(profil: &Profil) -> ProfilVu {
        ProfilVu {
            fournisseur: profil.fournisseur().is_some() && profil.pour_le_relecteur().fournisseur().is_some(),
            mur: profil.exige(),
        }
    }
}

/// Le profil nommé, tel que `doctor` le regarde.
pub(crate) struct ProfilNomme<'a> {
    pub(crate) nom: &'a str,
    /// Le profil dit `mur = natif` : bubblewrap et `lydite-reseau` à la place de srt. Lu dans le fichier du profil,
    /// que `preparer` l'ait accepté ou non : un profil pas encore accepté (6011, 6012) ou refusé pour une autre
    /// raison n'a pas besoin de srt non plus.
    pub(crate) natif: bool,
    /// Le profil permet des domaines (une ligne `reseau`) : seul un mur natif qui en a besoin cherche `lydite-reseau`.
    pub(crate) domaines: bool,
    /// Ce que `doctor` sait de sa main si elle n'est pas Claude Code (`sorte = commande`) ; `None` pour toute autre.
    pub(crate) commande: Option<&'a SorteCommande>,
    /// Ce que `preparer` en a dit.
    pub(crate) vu: &'a Result<ProfilVu, Refus>,
}

/// Un profil de la sorte `commande`, tel que `doctor` le regarde.
pub(crate) struct SorteCommande {
    /// Le profil lu, pas borné : son `bwrap` part comme son mur le lancera.
    pub(crate) profil: Profil,
    /// Son conducteur est-il celui que l'humain a accepté ? Lu comme le mur, que `preparer` ait accepté le profil ou
    /// non.
    pub(crate) accepte: Result<(), Refus>,
    /// Ce que son essai à blanc a dit, s'il s'est joué jusqu'au bout.
    pub(crate) essai: Option<Essai>,
}

/// Comment un programme a fini.
enum Appel {
    /// Il n'a pas pu partir : le texte de l'erreur.
    NonParti(String),
    /// Il n'a pas fini avant le délai ; la mise à mort, si elle a échoué, s'y dit.
    Depasse(String),
    /// Il est sorti : son code (`None` s'il a été tué) et la première ligne de sa sortie, vide si on ne la lit pas.
    Fini { code: Option<i32>, ligne: String },
}

/// Lance la commande sans coquille, entrée et erreurs vers `Stdio::null()`, et sa sortie aussi sauf si `lire` : sa
/// première ligne, 4096 octets au plus, se lit alors.
fn jouer(mut commande: Command, args: &[&str], delai: Duration, lire: bool) -> Appel {
    commande.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    commande.stdout(if lire { Stdio::piped() } else { Stdio::null() });
    let mut enfant = match commande.spawn() {
        Ok(enfant) => enfant,
        Err(e) => return Appel::NonParti(e.to_string()),
    };
    // La sortie se lit à part : un programme qui en écrit beaucoup ne se bloque pas, et ne retient pas `doctor`.
    let lecteur = enfant.stdout.take().map(|sortie| {
        let (envoi, reception) = mpsc::channel();
        thread::spawn(move || {
            let mut octets = Vec::new();
            let _ = sortie.take(4096).read_to_end(&mut octets);
            let _ = envoi.send(octets);
        });
        reception
    });
    let echeance = echeance(delai);
    match attendre(&mut enfant, echeance) {
        Ok(Some(statut)) => {
            // Le fil lecteur s'attend jusqu'à la même échéance que le programme : sous charge, il peut tarder.
            let reste = echeance.saturating_duration_since(Instant::now());
            let octets = lecteur.and_then(|reception| reception.recv_timeout(reste).ok());
            let octets = octets.unwrap_or_default();
            let ligne = String::from_utf8_lossy(&octets).lines().next().unwrap_or("").trim().to_string();
            Appel::Fini { code: statut.code(), ligne: en_ligne(&ligne) }
        }
        Ok(None) => {
            // Le texte de l'échec est cité tel quel : il peut être en français, la phrase reste en anglais.
            let mort = tuer_et_attendre(&mut enfant)
                .err()
                .map_or_else(String::new, |e| format!(" ; stopping it failed: \"{e}\""));
            Appel::Depasse(mort)
        }
        Err(e) => {
            let _ = tuer_et_attendre(&mut enfant);
            Appel::NonParti(format!("waiting for it failed: {e}"))
        }
    }
}

/// Les lignes de `doctor` et le nombre de manques.
#[derive(Default)]
struct Rapport {
    lignes: Vec<String>,
    manques: usize,
}

impl Rapport {
    fn ok(&mut self, controle: &str, detail: impl Display) {
        self.lignes.push(format!("ok {controle}: {detail}"));
    }

    fn saute(&mut self, controle: &str, detail: impl Display) {
        self.lignes.push(format!("skipped {controle}: {detail}"));
    }

    fn manque(&mut self, controle: &str, detail: impl Display, fix: impl Display) {
        self.manques += 1;
        self.lignes.push(format!("missing {controle}: {detail} Fix: {fix}"));
    }
}

/// Un contrôle qui lance un programme et ne juge que son code de sortie.
struct Controle<'a> {
    nom: &'a str,
    programme: &'a OsStr,
    args: &'a [&'a str],
    /// Le détail de `ok`, ou, sans lui, la première ligne de la sortie du programme.
    ok: Option<&'a str>,
    /// Quoi faire s'il ne part pas.
    absent: &'a str,
    /// Le détail et quoi faire s'il sort avec un code autre que 0 ; sans détail, le code est dit.
    rouge: (Option<&'a str>, &'a str),
}

impl Controle<'_> {
    fn jouer(&self, delai: Duration, rapport: &mut Rapport) {
        self.jouer_par(Ok(Command::new(self.programme)), delai, rapport);
    }

    /// [`Controle::jouer`], le programme lancé par cette commande, ou pourquoi elle ne se forme pas.
    fn jouer_par(&self, par: Result<Command, String>, delai: Duration, rapport: &mut Rapport) {
        let commande = format!("{} {}", self.programme.to_string_lossy(), self.args.join(" "));
        let appel = par.map_or_else(Appel::NonParti, |par| jouer(par, self.args, delai, self.ok.is_none()));
        match appel {
            Appel::Fini { code: Some(0), ligne } => {
                let detail = self
                    .ok
                    .map_or_else(|| if ligne.is_empty() { "no version printed".into() } else { ligne }, str::to_string);
                rapport.ok(self.nom, detail);
            }
            Appel::Fini { code, .. } => {
                let dit =
                    code.map_or_else(|| "was stopped by a signal".into(), |code| format!("exited with code {code}"));
                let detail = self.rouge.0.map_or_else(|| format!("`{commande}` {dit}"), str::to_string);
                rapport.manque(self.nom, detail, self.rouge.1);
            }
            Appel::NonParti(e) => rapport.manque(self.nom, format!("`{commande}` could not start: {e}."), self.absent),
            Appel::Depasse(mort) => {
                let secondes = delai.as_secs();
                let detail = format!("`{commande}` did not answer in {secondes} s{mort}.");
                rapport.manque(self.nom, detail, format!("run `{commande}` yourself to see why."));
            }
        }
    }
}

/// Le dossier de Lydite, et, hors de Windows, que le socket de pont que Claude Code ouvrirait dans un bac y tienne ;
/// ou, pour une main de la sorte `commande`, celui de son filtre réseau.
fn dossier_de_lydite(rapport: &mut Rapport, dossier: &Result<PathBuf, Refus>, windows: bool, commande: bool) {
    let dossier = match dossier {
        Ok(dossier) => dossier,
        Err(refus) => return rapport.manque("state folder", en_ligne(&refus.preuve), en_ligne(&refus.correction)),
    };
    // Le mur d'une main de la sorte `commande` prend le chemin réel de son bac : c'est lui qui se mesure.
    let reel = if commande && !windows { fs::canonicalize(dossier).ok() } else { None };
    let dossier = reel.as_ref().unwrap_or(dossier);
    let longueur = dossier.as_os_str().as_encoded_bytes().len();
    let (socket, total) = if commande {
        ("socket of the network filter of a hand", Some(natif::longueur_du_socket(dossier)))
    } else {
        let socket = temporaire_de(&dossier.join("bacs").join("x")).map(|temporaire| temporaire.join(SOCKET));
        let total = socket.map(|socket| socket.as_os_str().as_encoded_bytes().len());
        ("bridge socket Claude Code opens in a sandbox", total)
    };
    if let Some(total) = total.filter(|total| !windows && *total > SOCKET_MAX) {
        let permis = SOCKET_MAX.saturating_sub(total - longueur);
        let detail = format!(
            "{} is {longueur} bytes long and may not exceed {permis}: the {socket} below it would be {total} bytes, \
             over the {SOCKET_MAX} a socket path holds.",
            dossier.display()
        );
        return rapport.manque("state folder", detail, "set LYDITE_DOSSIER to a shorter absolute path.");
    }
    let neuf = if dossier.exists() { "" } else { " (created at the first launch)" };
    rapport.ok("state folder", format!("{}{neuf}", dossier.display()));
}

/// Le profil nommé dit-il `mur = natif`, d'après son fichier (ou le profil intégré), que `preparer` l'ait accepté ou
/// non ? Un profil qui ne se lit pas ne dit rien du mur : `false`, et son refus se dit à la ligne du profil.
fn lire_natif(nom: &str, dossier: &Result<PathBuf, Refus>) -> bool {
    dossier
        .as_ref()
        .ok()
        .and_then(|dossier| dossier::charger_dans(nom, dossier).ok())
        .is_some_and(|profil| profil.mur_du_rejeu() == MurDuRejeu::Natif)
}

/// Le profil nommé permet-il des domaines (une ligne `reseau`, jamais vide) ? Lu dans son fichier, ou le profil
/// intégré, comme [`lire_natif`] : `charger_dans` a déjà lu le profil sans refus, mais il n'en rend pas la liste. Un
/// texte qui ne se relit pas compte comme des domaines : mieux vaut un contrôle de trop qu'un manque tu.
fn lire_domaines(nom: &str, dossier: &Result<PathBuf, Refus>) -> bool {
    let Ok(dossier) = dossier else { return false };
    let fichier = dossier.join(PROFILS).join(format!("{nom}.profil"));
    let texte = match fs::read_to_string(&fichier) {
        Ok(texte) => texte,
        Err(e) if e.kind() == io::ErrorKind::NotFound => match integre(nom) {
            Some(integre) => integre.to_string(),
            None => return false,
        },
        Err(_) => return true,
    };
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(&texte);
    let ligne_utile = |ligne: &&str| !ligne.trim().is_empty() && !ligne.trim_start().starts_with('#');
    texte.lines().filter(ligne_utile).any(|ligne| ligne.split_once('=').is_some_and(|(cle, _)| cle.trim() == "reseau"))
}

/// Le conducteur du profil nommé, lu dans son fichier comme [`lire_natif`] : `None` pour toute autre sorte, et pour un
/// profil qui ne se lit pas. L'essai à blanc reste à dire.
fn lire_commande(nom: &str, dossier: &Result<PathBuf, Refus>) -> Option<SorteCommande> {
    let mut profil = dossier::charger_dans(nom, dossier.as_ref().ok()?).ok()?;
    profil.commande()?;
    let accepte = profil.garder_le_conducteur(dossier::lire_empreinte, dossier::empreinte_du_fichier);
    Some(SorteCommande { profil, accepte, essai: None })
}

fn commande_vide(_: Option<&SorteCommande>) -> Option<&SorteCommande> {
    None
}

/// Le conducteur d'un profil de la sorte `commande` : accepté ou non, puis ce que son essai à blanc a dit. Il ne s'est
/// pas joué si `preparer` a refusé le profil avant ; s'il a échoué, `vu` est son refus.
fn conducteur(commande: &SorteCommande, vu: &Result<ProfilVu, Refus>, rapport: &mut Rapport) {
    if let Err(refus) = &commande.accepte {
        return rapport.manque("conductor", en_ligne(&refus.preuve), en_ligne(&refus.correction));
    }
    let fichier = commande.profil.conducteur().map_or(Path::new(""), |(_, fichier, _)| fichier).display();
    match (&commande.essai, vu) {
        (Some(essai), _) => {
            rapport
                .ok("conductor", format!("{fichier} accepted; tried in the wall of a hand, without a key: {essai}."));
        }
        (None, Err(refus)) if refus.code == Code::ConducteurNePartPas => {
            let detail = format!("{fichier} is accepted, and does not form its agent in the wall of a hand.");
            rapport.manque("conductor", detail, "see the refusal 6045 below.");
        }
        (None, _) => rapport.ok("conductor", format!("{fichier} accepted; not tried: see the refusal below.")),
    }
}

/// Les contrôles du mur natif, à la place de srt : `bwrap` part, et, si le profil permet des domaines (`domaines`),
/// `lydite-reseau` est un fichier là où Lydite le cherche. Une main de la sorte `commande` y vit elle-même : son
/// `bwrap` part comme ce mur le lancera, et le filtre la mène toujours à son modèle. Chaque manque dit quoi faire.
fn mur_natif_present(programmes: &Programmes, profil: &ProfilNomme, rapport: &mut Rapport) {
    let installer = "install bubblewrap (Linux only; on Debian and Ubuntu, `apt install bubblewrap`) or name its path \
                     in LYDITE_BWRAP.";
    let bwrap = match commande_vide(profil.commande) {
        Some(commande) => natif::bwrap_du_profil(&commande.profil, &programmes.bwrap),
        None => Ok(Command::new(&programmes.bwrap)),
    };
    Controle {
        nom: "bwrap",
        programme: &programmes.bwrap,
        args: &["--version"],
        ok: None,
        absent: installer,
        rouge: (None, installer),
    }
    .jouer_par(bwrap, programmes.delai_bwrap, rapport);
    // Le rejeu ne cherche `lydite-reseau` qu'avec des domaines (`natif::preparer`) : sans eux, il ne manque pas.
    if !profil.domaines {
        let detail = "the profile allows no domain, so the native wall needs no network filter.";
        return rapport.saute("lydite-reseau", detail);
    }
    let construire = "the Linux archive ships it next to `lydite`: put it there, or name its path in LYDITE_RESEAU \
                      (from the source: `cargo build --release --manifest-path reseau/Cargo.toml`).";
    match &programmes.reseau {
        Ok(chemin) if chemin.is_file() => rapport.ok("lydite-reseau", chemin.display()),
        Ok(chemin) => rapport.manque("lydite-reseau", format!("{} is not a file.", chemin.display()), construire),
        Err(_) => {
            let detail = "there is no path to it: LYDITE_RESEAU is not set, and the folder of the Lydite executable is \
                          unknown.";
            rapport.manque("lydite-reseau", detail, construire);
        }
    }
}

/// Joue les contrôles dans l'ordre et rend leurs lignes, dont la dernière est le verdict, avec le code de sortie : 0 si
/// rien ne manque, 1 sinon. `dossier` est ce que rend `dossier::dossier()`, `profil` le profil nommé et ce que
/// `preparer` en a dit. Rien ne lit l'environnement, que `doctor_cmd` lit, hors le `bwrap` d'une main de la sorte
/// `commande`, qui se lance avec les variables de son mur.
pub(crate) fn verifier(
    programmes: &Programmes,
    dossier: &Result<PathBuf, Refus>,
    profil: Option<ProfilNomme>,
    windows: bool,
) -> (Vec<String>, u8) {
    let mut rapport = Rapport::default();
    let installer_git = "install git.";
    Controle {
        nom: "git",
        programme: &programmes.git,
        args: &["--version"],
        ok: None,
        absent: installer_git,
        rouge: (None, installer_git),
    }
    .jouer(programmes.delai_git, &mut rapport);
    Controle {
        nom: "gh",
        programme: &programmes.gh,
        args: &["auth", "status"],
        ok: Some("logged in"),
        absent: "install gh (https://cli.github.com) or name its path in LYDITE_GH.",
        rouge: (Some("not logged in."), "run `gh auth login`."),
    }
    .jouer(programmes.delai_gh, &mut rapport);
    let commande: Option<&SorteCommande> = None;
    let installer_claude = "install Claude Code (https://claude.com/claude-code) or name its path in LYDITE_CLAUDE.";
    if commande.is_some() {
        rapport.saute("claude", "the hands of the kind `commande` are not Claude Code.");
    } else {
        Controle {
            nom: "claude",
            programme: &programmes.claude,
            args: &["--version"],
            ok: None,
            absent: installer_claude,
            rouge: (None, installer_claude),
        }
        .jouer(programmes.delai_claude, &mut rapport);
    }
    // Une autre version que les essayées n'est pas un manque, car elle peut marcher : la ligne reste `ok`, et le dit.
    if let Some(ligne) = rapport.lignes.last_mut().filter(|ligne| ligne.starts_with("ok claude: "))
        && !CLAUDE_ESSAYES.iter().any(|essayee| ligne.split(' ').nth(2) == Some(essayee))
    {
        let essayees = CLAUDE_ESSAYES.join(", ");
        ligne.push_str(&format!(", which is not a version Lydite was checked with ({essayees}): it may break Lydite"));
    }
    let connexion = "run `claude auth login`. A profile whose hands all talk to another provider (`api`, without \
                     `api_relecteur`) needs no Claude account.";
    if commande.is_some() || profil.as_ref().is_some_and(|p| p.vu.as_ref().is_ok_and(|vu| vu.fournisseur)) {
        rapport.saute("claude login", "the profile names another provider, whose hands need no Claude account.");
    } else {
        Controle {
            nom: "claude login",
            programme: &programmes.claude,
            args: &["auth", "status"],
            ok: Some("signed in"),
            absent: connexion,
            rouge: (Some("not signed in."), connexion),
        }
        .jouer(programmes.delai_claude, &mut rapport);
    }
    if let Some(natif) = profil.as_ref().filter(|p| p.natif) {
        mur_natif_present(programmes, natif, &mut rapport);
        let detail = "the profile uses the native wall (`mur = natif`), which runs bubblewrap itself: it needs no srt.";
        rapport.saute("srt", detail);
    } else if windows {
        let detail =
            "srt does not hold under Windows: a profile there asks `mur = demande` (see \"Windows\" in the README).";
        rapport.saute("srt", detail);
    } else {
        let installer = "install it as the \"Try it\" section of the README says, or name its path in LYDITE_SRT.";
        Controle {
            nom: "srt",
            programme: &programmes.srt,
            args: &["--version"],
            ok: None,
            absent: installer,
            rouge: (None, installer),
        }
        .jouer(programmes.delai_srt, &mut rapport);
    }
    dossier_de_lydite(&mut rapport, dossier, windows, commande.is_some());
    if let Some(ProfilNomme { commande: Some(commande), vu, .. }) = &profil {
        let _ = (conducteur, commande, vu);
    }
    match profil {
        None => rapport.saute(
            "profile",
            "name a profile, from your repository, to check it and its wall: lydite doctor <profile>",
        ),
        Some(ProfilNomme { nom, vu: Ok(vu), .. }) => {
            let mur = if vu.mur { ", wall checked" } else { "" };
            rapport.ok("profile", format!("{nom} accepted, ready to launch here{mur}"));
        }
        Some(ProfilNomme { nom, vu: Err(refus), .. }) => {
            rapport.manques += 1;
            rapport.lignes.push(format!("missing profile: {nom}, refusal {}", refus.code.numero()));
            rapport.lignes.extend(refus.to_string().lines().map(|ligne| format!("  {ligne}")));
        }
    }
    let verdict =
        if rapport.manques == 0 { "ready".to_string() } else { format!("not ready: {} missing", rapport.manques) };
    rapport.lignes.push(verdict);
    (rapport.lignes, u8::from(rapport.manques > 0))
}

/// `lydite doctor [<profil>]` : lit l'environnement, joue [`verifier`], écrit ses lignes sur stdout. Le profil nommé se
/// lit comme `lancer` le lit, depuis le dossier courant (`preparer`).
pub(crate) fn doctor_cmd(nom: Option<&str>) -> Result<ExitCode, Refus> {
    let programme = |variable: &str, defaut: &str| env::var_os(variable).unwrap_or_else(|| defaut.into());
    let programmes = Programmes {
        git: "git".into(),
        gh: programme_gh(),
        claude: programme("LYDITE_CLAUDE", "claude"),
        srt: programme("LYDITE_SRT", "srt"),
        bwrap: natif::programme(),
        reseau: natif::reseau(),
        delai_git: DELAI,
        delai_gh: DELAI,
        delai_claude: DELAI,
        delai_srt: DELAI,
        delai_bwrap: DELAI,
    };
    let dossier = dossier::dossier();
    let profil = nom.map(|nom| {
        let (vu, essai) = preparer_pour_doctor(nom);
        let commande = lire_commande(nom, &dossier).map(|commande| SorteCommande { essai, ..commande });
        (nom, lire_natif(nom, &dossier), lire_domaines(nom, &dossier), commande, vu.map(|profil| ProfilVu::de(&profil)))
    });
    let nomme = profil.as_ref().map(|(nom, natif, domaines, commande, vu)| ProfilNomme {
        nom,
        natif: *natif,
        domaines: *domaines,
        commande: commande.as_ref(),
        vu,
    });
    let (lignes, code) = verifier(&programmes, &dossier, nomme, cfg!(windows));
    super::ecrire(&(lignes.join("\n") + "\n"))?;
    Ok(ExitCode::from(code))
}

#[cfg(test)]
mod tests;
