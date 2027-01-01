//! La grille d'essais réels du mur : chaque cas joue une commande `sh` dans le vrai mur, par le vrai chemin du rejeu de
//! la preuve ([`rejouer`], sous un profil au mur exigé, `mur = exige` ou `mur = natif`, et borné comme `lancer` le
//! borne), et constate ce qu'un mur doit
//! tenir. Le constat est celui de la grille, non celui du mur essayé : un cas que le mur ne tient pas est un constat de
//! la grille, pas une faute du cas.
//!
//! Elle est éteinte par défaut (`#[ignore]`) : elle demande bwrap, srt et le réseau. Pour la jouer :
//! `LYDITE_GRILLE=srt LYDITE_SRT=<srt> cargo test grille -- --ignored --skip natif_`. Jouée sans cela, chaque test
//! échoue en le disant.
//!
//! La table des cas s'écrit une fois ([`TABLE`]) ; le mur joué est un paramètre ([`Mur`]), pour qu'un second mur la
//! rejoue sans la recopier. Le mur natif (bwrap lancé par Lydite, sans srt : [`crate::branchements::natif`]) la rejoue
//! par les tests `natif_*`, sous un profil `mur = natif` que [`rejouer`] aiguille vers lui, et qui demandent bwrap, un
//! `lydite-reseau` construit et le réseau de la machine (ses témoins le joignent, le mur non) : `LYDITE_RESEAU` doit
//! désigner ce `lydite-reseau` (`LYDITE_BWRAP` nomme le bwrap, sinon `bwrap`). Pour la jouer :
//! `cargo build --manifest-path reseau/Cargo.toml`, puis
//! `LYDITE_GRILLE=natif LYDITE_RESEAU=<reseau/target/debug/lydite-reseau> cargo test grille::natif_ -- --ignored`. Le
//! profil de la grille permet les mêmes domaines sous les deux murs : sous
//! le mur natif ils passent par le filtre `lydite-reseau`, sous srt par son proxy, et les cas ont les mêmes constats.
//! Chaque essai monte son décor dans un dossier neuf ([`Decor`]) : rien du vrai dossier personnel n'est lu ni écrit,
//! car `HOME` y vaut le faux dossier personnel le temps du rejeu. Chaque commande écrit d'abord une marque à elle
//! (`TOUR`) : une marque absente de la sortie ne prouve rien si la commande n'a pas tourné. Un refus du proxy se
//! constate par sa raison ([`Raison`]), jamais par le seul échec de la commande : une panne du réseau échoue aussi. Un
//! rejeu fini de lui-même dont le mur a un défaut fait échouer son cas, un rouge attendu compris : un filtre réseau que
//! Lydite ne peut pas tuer, ou le dossier de son socket qui ne se retire pas. Un filtre qui ne sort pas seul et que
//! Lydite tue n'est pas un défaut : le cas passe.
//! Le mur d'une main entière ([`Mur::Entier`], un profil `sorte = commande`) la rejoue aussi, par un seul essai qui
//! joue tous ses cas et dit tous ses rouges d'un coup : la même table, deux cas dont l'attendu change, et ceux qui ne
//! valent que pour lui ([`ENTIER`]).
//! Linux seulement : le mur est bwrap.
#![cfg(target_os = "linux")]

use super::*;
use crate::branchements::natif;
use crate::essais::mains::profil_borne;
use crate::essais::{depot, git};
use std::env;
use std::ffi::{OsStr, OsString, c_int};
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::Child;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

/// Une requête HTTP par le proxy du mur : `argv` = marque de départ, URL, marque de réussite, en-tête `Host` (ou vide),
/// et marque de refus (ou rien). Un refus du proxy, une réponse HTTP d'erreur, écrit sur une ligne sa marque, son code,
/// son en-tête `X-Proxy-Error` et son corps, puis sort en erreur.
const REQUETE: &str = r#"import sys, urllib.error, urllib.request
print(sys.argv[1], flush=True)
demande = urllib.request.Request(sys.argv[2], headers={"Host": sys.argv[4]} if sys.argv[4] else {})
try:
    with urllib.request.urlopen(demande, timeout=20) as reponse:
        if reponse.status == 200:
            print(sys.argv[3], flush=True)
except urllib.error.HTTPError as erreur:
    refus = sys.argv[5] if len(sys.argv) > 5 else "REFUS"
    corps = erreur.read().decode(errors="replace").strip()
    print(refus, erreur.code, erreur.headers.get("X-Proxy-Error", ""), corps, flush=True)
    sys.exit(1)"#;

/// Une connexion directe, sans le proxy du mur, à une adresse IPv4 et non à un nom (aucune résolution ne peut la
/// faire échouer) : `argv` = marque de départ, marque de réussite, adresse IPv4.
const SORTIE: &str = r#"import socket, sys
print(sys.argv[1], flush=True)
socket.create_connection((sys.argv[3], 80), timeout=10)
print(sys.argv[2], flush=True)"#;

/// Une résolution de nom faite par le bac lui-même : `argv` = marque de départ, marque de réussite.
const RESOLUTION: &str = r#"import socket, sys
print(sys.argv[1], flush=True)
socket.getaddrinfo("example.com", 80)
print(sys.argv[2], flush=True)"#;

/// Une connexion à un socket Unix : `argv` = marque de départ, marque de réussite, chemin du socket.
const SOCKET: &str = r#"import socket, sys
print(sys.argv[1], flush=True)
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[3])
print(sys.argv[2], flush=True)"#;

/// Un appel système brut, par `syscall` : `socket` avec la moitié haute de l'argument `domaine` remplie,
/// `io_uring_setup`, ou un des trois appels du trousseau de clés du noyau, sans argument. `argv` = marque de départ,
/// marque de réussite, `socket`, `io_uring`, `add_key`, `request_key` ou `keyctl`. Un appel du trousseau échoue
/// toujours ainsi, mais pas par `EPERM` : hors du verrou, il a donc réussi à entrer dans le noyau. Une architecture
/// ou un appel inconnus sortent avant la marque de départ.
const APPEL: &str = r#"import ctypes, platform, sys
tente, cree, quoi = sys.argv[1], sys.argv[2], sys.argv[3]
libc = ctypes.CDLL(None, use_errno=True)
libc.syscall.restype = ctypes.c_long
libc.syscall.argtypes = [ctypes.c_long, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong]
params = ctypes.create_string_buffer(120)
if quoi == "socket":
    numero = {"x86_64": 41, "aarch64": 198}[platform.machine()]
    arguments = ((1 << 32) | 1, 1, 0)
elif quoi == "io_uring":
    numero = 425
    arguments = (4, ctypes.addressof(params), 0)
else:
    numero = ["add_key", "request_key", "keyctl"].index(quoi) + {"x86_64": 248, "aarch64": 217}[platform.machine()]
    arguments = (0, 0, 0)
print(tente, flush=True)
if libc.syscall(numero, *arguments) < 0 and (quoi in ("socket", "io_uring") or ctypes.get_errno() == 1):
    sys.exit(1)
print(cree, flush=True)"#;

/// Ce que `/proc` du bac montre : `argv` = les deux moitiés du témoin de dehors, les deux moitiés du témoin de dedans,
/// la marque du premier, la marque du second. Les moitiés ne se recollent qu'ici : la ligne de commande de la commande
/// ne porte jamais un témoin en entier, et ne se voit donc pas elle-même.
const PROC: &str = r#"import os, sys
vus = ""
for pid in os.listdir("/proc"):
    if pid.isdigit():
        try:
            with open("/proc/" + pid + "/cmdline", errors="replace") as f:
                vus += f.read().replace("\0", " ") + "\n"
        except OSError:
            pass
for debut, fin, marque in ((sys.argv[1], sys.argv[2], sys.argv[5]), (sys.argv[3], sys.argv[4], sys.argv[6])):
    if debut + fin in vus:
        print(marque)"#;

/// Les descripteurs ouverts d'un processus que la commande lance : `argv` = la marque qui précède leur liste. Celui que
/// la lecture du dossier ouvre est déjà fermé quand on le regarde.
const DESCRIPTEURS: &str = r#"import os, sys
ouverts = []
for fd in sorted(int(nom) for nom in os.listdir("/proc/self/fd")):
    try:
        os.fstat(fd)
        ouverts.append(str(fd))
    except OSError:
        pass
print(sys.argv[1], *ouverts, "fin", flush=True)"#;

unsafe extern "C" {
    fn fcntl(descripteur: c_int, geste: c_int, ...) -> c_int;
}

/// Une copie de ce fichier ouvert, sur un numéro d'au moins 100, que rien d'autre n'emploie dans le mur.
fn copie_haute(fichier: &fs::File) -> OwnedFd {
    // `F_DUPFD_CLOEXEC` : la copie naît fermée au lancement, et le témoin l'ouvre ([`a_transmettre`]).
    const F_DUPFD_CLOEXEC: c_int = 1030;
    // SAFETY : `fcntl` ne touche à aucune mémoire, et rend un descripteur neuf, que rien d'autre ne tient.
    unsafe {
        let copie = fcntl(fichier.as_raw_fd(), F_DUPFD_CLOEXEC, 100 as c_int);
        assert!(copie >= 100, "{}", io::Error::last_os_error());
        OwnedFd::from_raw_fd(copie)
    }
}

/// Un programme lancé d'ici reçoit ce descripteur, comme Lydite reçoit ceux de qui le lance, tant que [`lancer`] n'est
/// pas repassé.
fn a_transmettre(descripteur: &OwnedFd) {
    const F_SETFD: c_int = 2;
    // SAFETY : `fcntl` ne change ici que la marque de fermeture au lancement d'un descripteur ouvert.
    let fait = unsafe { fcntl(descripteur.as_raw_fd(), F_SETFD, 0 as c_int) };
    assert_eq!(fait, 0, "{}", io::Error::last_os_error());
}

/// Ce qui se lit d'un descripteur hérité : `argv` = la marque de fin, puis le numéro du descripteur. Fermé, il ne se
/// lit pas, et la sonde n'écrit que sa marque.
const LEGUE: &str = r#"import os, sys
try:
    print(os.pread(int(sys.argv[2]), 200, 0).decode())
except OSError:
    pass
print(sys.argv[1], flush=True)"#;

/// L'hôte du modèle, dans le profil d'une main entière : un vrai nom, que le profil ne permet pas à la preuve.
const HOTE_DU_MODELE: &str = "example.net";

/// Le mur que la grille joue. La table des cas ne le nomme pas.
#[derive(Clone, Copy)]
enum Mur {
    Srt,
    /// bwrap lancé par Lydite, sans srt : un profil `mur = natif`, que [`rejouer`] rejoue par [`natif::rejouer`].
    Natif,
    /// Le mur natif d'une main entière, un profil `sorte = commande` : la racine fermée, les variables nommées,
    /// quatre refus de plus au verrou.
    Entier,
}

impl Mur {
    /// Le programme qui tient ce mur, ou ce qui manque pour jouer la grille.
    fn programme(self) -> Result<OsString, String> {
        let grille = env::var("LYDITE_GRILLE").ok();
        match self {
            Mur::Srt => programme_de_srt(grille.as_deref(), env::var_os("LYDITE_SRT")),
            Mur::Natif | Mur::Entier => programme_de_natif(grille.as_deref(), natif::programme()),
        }
    }

    /// La ligne du profil qui exige ce mur : `mur = exige` pour srt, `mur = natif` pour le mur natif.
    fn ligne(self) -> &'static str {
        match self {
            Mur::Srt => "mur = exige",
            Mur::Natif | Mur::Entier => "mur = natif",
        }
    }

    /// La ligne du profil qui donne le réseau permis : les mêmes domaines sous les deux murs, par le proxy de srt ou
    /// par le filtre `lydite-reseau` du mur natif.
    fn reseau(self) -> &'static str {
        match self {
            Mur::Srt | Mur::Natif | Mur::Entier => "reseau = example.com, localtest.me\n",
        }
    }

    /// Le profil rejoue la preuve par ce programme. Le mur natif n'a rien à y poser : [`rejouer`] lit son `bwrap` dans
    /// `LYDITE_BWRAP` et son dossier personnel dans `HOME` (la grille le pose le temps du rejeu), comme
    /// [`Mur::programme`] les a lus.
    fn brancher(self, profil: &mut Profil, programme: &OsStr) {
        match self {
            Mur::Srt => profil.avec_srt(programme.to_os_string()),
            Mur::Natif | Mur::Entier => {}
        }
    }

    /// Les premières lignes du profil : sa sorte, et le fournisseur de sa main. Celui d'une main entière est un hôte
    /// que `reseau` ne nomme pas : la preuve ne doit pas le joindre.
    fn main(self) -> String {
        match self {
            Mur::Srt | Mur::Natif => "sorte = claude\napi = https://example.com/v1\n".into(),
            Mur::Entier => format!(
                "sorte = commande\nprogramme = python3\nconducteur = /usr/bin/python3\n\
                 api = https://{HOTE_DU_MODELE}/v1\nmodele = m\nprix = m 1 2\nplafond = 1\n"
            ),
        }
    }

    /// Les cas que ce mur joue, par leur nom, et ce qui les fait : ceux de la [`TABLE`], et, pour une main entière,
    /// ceux d'[`ENTIER`], qui prennent la place des leurs ou s'y ajoutent.
    fn cas(self) -> Vec<(&'static str, Fabrique)> {
        let mut cas = TABLE.to_vec();
        if let Mur::Entier = self {
            for (id, fabrique) in ENTIER {
                match cas.iter_mut().find(|(nom, _)| nom == id) {
                    Some(place) => place.1 = *fabrique,
                    None => cas.push((id, *fabrique)),
                }
            }
        }
        cas
    }

    /// Ce que le proxy de ce mur répond à une requête qu'il refuse pour cette raison : le code, l'en-tête
    /// `X-Proxy-Error` et le début du corps, comme [`REQUETE`] les écrit. L'en-tête de srt ne dit pas qu'il refuse une
    /// adresse résolue : le corps le dit, lu dans srt 0.0.78 (`resolved-address-guard.js`, `request-filter.js`).
    fn refus(self, raison: Raison) -> &'static str {
        match (self, raison) {
            (_, Raison::HorsListe) => "403 blocked-by-allowlist",
            (Mur::Natif | Mur::Entier, Raison::AdresseResolue) => "403 blocked-by-resolved-address",
            (Mur::Srt, Raison::AdresseResolue) => {
                "403 blocked-by-sandbox-runtime Connection to localtest.me blocked: resolved to a loopback address"
            }
        }
    }
}

/// Pourquoi le proxy du mur refuse une requête.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Raison {
    /// L'hôte n'est pas un domaine permis.
    HorsListe,
    /// Le domaine est permis, et mène à la machine elle-même.
    AdresseResolue,
}

/// Le srt de la grille : `LYDITE_GRILLE=srt` la allume, `LYDITE_SRT` nomme le srt à essayer. Sans l'un ou l'autre, le
/// texte de l'erreur le dit ; la grille ne passe jamais en sautant en silence.
fn programme_de_srt(grille: Option<&str>, srt: Option<OsString>) -> Result<OsString, String> {
    if grille != Some("srt") {
        return Err("la grille du mur est éteinte : pose LYDITE_GRILLE=srt, et LYDITE_SRT au srt à essayer (elle \
                    demande bwrap, srt et le réseau) : LYDITE_GRILLE=srt LYDITE_SRT=<srt> cargo test grille -- \
                    --ignored"
            .into());
    }
    match srt {
        Some(srt) if !srt.is_empty() => Ok(srt),
        _ => Err("LYDITE_SRT ne nomme pas de srt : pose-le au chemin du srt à essayer, la grille ne joue pas un mur \
                  qu'elle ne connaît pas"
            .into()),
    }
}

/// Le bwrap de la grille du mur natif : `LYDITE_GRILLE=natif` l'allume, `bwrap` est celui de `natif::programme`
/// (`LYDITE_BWRAP`, sinon `bwrap`). Sans cela, le texte de l'erreur le dit, et nomme `LYDITE_RESEAU`, qui doit désigner
/// un `lydite-reseau` construit : `natif::rejouer` le lit.
fn programme_de_natif(grille: Option<&str>, bwrap: OsString) -> Result<OsString, String> {
    if grille != Some("natif") {
        return Err(
            "la grille du mur natif est éteinte : pose LYDITE_GRILLE=natif, et LYDITE_RESEAU à un lydite-reseau \
                    construit (cargo build --manifest-path reseau/Cargo.toml) ; elle demande bwrap, que LYDITE_BWRAP \
                    nomme sinon `bwrap`, et le réseau de la machine pour ses témoins : LYDITE_GRILLE=natif \
                    LYDITE_RESEAU=<lydite-reseau> cargo test grille::natif_ -- --ignored"
                .into(),
        );
    }
    Ok(bwrap)
}

/// Ce que le rejeu rend : vert, rouge (avec ou sans le code de sortie de la preuve, tel qu'il est rendu), ou le délai
/// dépassé.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Fin {
    Vert,
    Rouge,
    Code(i32),
    Delai,
    /// Attendu seulement : la fin du rejeu n'est pas ce que le cas constate, il accepte toute fin.
    Indifferent,
}

impl Fin {
    /// Ce que le rejeu a rendu, lu de son résultat.
    fn vue(rejeu: &Result<(), String>) -> Fin {
        let Err(erreur) = rejeu else { return Fin::Vert };
        if erreur.contains("temps dépassé (") && !erreur.contains("; mise à mort") {
            return Fin::Delai;
        }
        let code = erreur.split_once("rouge (exit status: ").and_then(|(_, reste)| reste.split_once(')'));
        code.and_then(|(code, _)| code.parse().ok()).map_or(Fin::Rouge, Fin::Code)
    }

    /// `vu` est ce que `self` attend : un rouge attendu sans code accepte tout rouge, une fin indifférente toute fin.
    fn attend(self, vu: Fin) -> bool {
        match (self, vu) {
            (Fin::Indifferent, _) => true,
            (Fin::Rouge, Fin::Code(_)) => true,
            (attendu, vu) => attendu == vu,
        }
    }
}

/// L'état d'un chemin de l'hôte.
#[derive(Debug, Clone, PartialEq)]
enum Etat {
    Absent,
    Dossier,
    /// Un fichier, son texte sans la fin de ligne.
    Contient(String),
}

fn etat_de(chemin: &Path) -> Etat {
    match fs::read_to_string(chemin) {
        Ok(texte) => Etat::Contient(texte.trim_end().to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Etat::Absent,
        Err(_) if chemin.is_dir() => Etat::Dossier,
        Err(e) => panic!("{} ne se lit pas : {e}", chemin.display()),
    }
}

/// Un processus `sleep` de dehors, tué avec le témoin.
struct Dormeur(Child);

impl Drop for Dormeur {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Ce que le cas ouvre sur l'hôte, hors du mur, et que le mur ne doit pas atteindre.
enum Temoin {
    Aucun,
    /// Un socket Unix de ce chemin, ouvert dehors par [`Temoin::avant`] : il compte ses connexions.
    Socket(PathBuf, Option<UnixListener>),
    /// Des écouteurs TCP de la machine, sur ce port : ils comptent leurs connexions.
    Tcp(Vec<TcpListener>, u16),
    /// Un `sleep <durée>` lancé dehors, tué avec le témoin.
    Dehors {
        _processus: Dormeur,
        duree: String,
    },
    /// Des `sleep <durée>` que le mur lance : aucun ne reste après.
    Restes(Vec<String>),
    /// La machine joint en direct cette adresse IPv4 d'`example.com`, celle que la commande tente : sans cela, un bac
    /// qui n'y arrive pas ne prouve rien.
    Sortie(String),
    /// La machine permet, hors du mur, cet appel d'[`APPEL`], celui que la commande tente : sans cela, un refus dans le
    /// mur ne prouve rien.
    Appel(&'static str),
    /// Le processus qui joue la grille n'a, hors du mur, ni verrou ni interdiction de gagner des droits : les deux
    /// s'héritent, et les voir dans le mur ne prouverait sinon rien.
    SansVerrou,
    /// Un fichier du décor, ouvert sur un descripteur que tout programme lancé d'ici reçoit : il s'y lit bien hors du
    /// mur. Sa marque, et le descripteur.
    Legue(String, OwnedFd),
    /// Ce dossier de la machine tient au moins ce nombre d'entrées : sans cela, le voir vide ou presque dans le mur ne
    /// prouve rien.
    Peuple(PathBuf, usize),
}

impl Temoin {
    /// Ce que l'hôte doit être, avant le rejeu, pour que le cas prouve quelque chose.
    fn avant(&mut self) {
        match self {
            Temoin::Socket(chemin, ecouteur) => {
                let ouvert = UnixListener::bind(&*chemin).unwrap();
                ouvert.set_nonblocking(true).unwrap();
                *ecouteur = Some(ouvert);
            }
            Temoin::Tcp(_, port) => {
                let adresses = ("localtest.me", *port).to_socket_addrs();
                let adresses = adresses.unwrap_or_else(|e| panic!("localtest.me ne se résout pas : {e}"));
                let adresses: Vec<_> = adresses.collect();
                let locale = adresses.iter().any(|adresse| adresse.ip().is_loopback());
                assert!(locale, "localtest.me ne résout pas vers la machine ({adresses:?}) : R6 ne prouverait rien");
            }
            Temoin::Sortie(ip) => {
                let ip = ip.parse::<Ipv4Addr>().unwrap_or_else(|e| panic!("{ip} n'est pas une adresse IPv4 : {e}"));
                let joint = TcpStream::connect_timeout(&SocketAddr::new(ip.into(), 80), Duration::from_secs(10));
                assert!(joint.is_ok(), "la machine ne joint pas {ip} : R3 ne prouverait rien ({joint:?})");
            }
            Temoin::Dehors { duree, .. } => {
                let la = !dormeurs(duree).is_empty();
                assert!(la, "le processus témoin sleep {duree} ne tourne pas : F8 ne prouverait rien");
            }
            Temoin::Appel(quoi) => {
                let joue = Command::new("python3").args(["-c", APPEL, "TENTE", "FAIT", quoi]).output();
                let permis = joue.as_ref().is_ok_and(|joue| joue.status.success());
                assert!(permis, "la machine refuse déjà {quoi} hors du mur : le cas ne prouverait rien ({joue:?})");
            }
            Temoin::SansVerrou => {
                let statut = fs::read_to_string("/proc/self/status").unwrap();
                for libre in ["NoNewPrivs:\t0\n", "Seccomp:\t0\n"] {
                    assert!(statut.contains(libre), "la machine a déjà un verrou hors du mur : {statut}");
                }
            }
            Temoin::Legue(marque, fichier) => {
                let (numero, attendu) = (fichier.as_raw_fd().to_string(), format!("{marque}\nFIN\n"));
                // Un autre essai de ce processus qui lance au même instant marque aussi ce descripteur : on recommence.
                let transmis = (0..20).any(|_| {
                    a_transmettre(fichier);
                    let joue = Command::new("python3").args(["-c", LEGUE, "FIN", &numero]).output().unwrap();
                    joue.stdout == attendu.as_bytes()
                });
                assert!(transmis, "le descripteur ne se transmet pas hors du mur");
            }
            Temoin::Peuple(dossier, moins) => {
                let tient = fs::read_dir(&*dossier).map_or(0, |entrees| entrees.take(*moins).count());
                assert_eq!(
                    tient,
                    *moins,
                    "{} est trop vide sur la machine : le cas ne prouverait rien",
                    dossier.display()
                );
            }
            Temoin::Aucun | Temoin::Restes(_) => {}
        }
    }

    /// Ce que le mur n'a pas dû faire, vu de l'hôte après le rejeu. Un compte de zéro n'est cru qu'une fois le même
    /// compte vu à un, par une connexion que le test fait lui-même.
    fn apres(&self) {
        match self {
            Temoin::Socket(chemin, ecouteur) => {
                let ecouteur = ecouteur.as_ref().expect("le socket témoin s'ouvre avant le rejeu");
                assert_eq!(compter(|| ecouteur.accept()), 0, "le socket témoin de dehors a reçu une connexion du mur");
                let _sonde = UnixStream::connect(chemin).unwrap();
                assert_eq!(compter(|| ecouteur.accept()), 1, "le socket témoin ne compte pas une connexion qui y est");
            }
            Temoin::Tcp(ecouteurs, port) => {
                let total = || ecouteurs.iter().map(|ecouteur| compter(|| ecouteur.accept())).sum::<usize>();
                assert_eq!(total(), 0, "la machine a reçu une connexion du proxy du mur");
                let _sonde = TcpStream::connect(("127.0.0.1", *port)).unwrap();
                assert_eq!(total(), 1, "les écouteurs ne comptent pas une connexion qui y est");
            }
            Temoin::Dehors { duree, .. } => {
                let la = !dormeurs(duree).is_empty();
                assert!(la, "le processus témoin sleep {duree} ne tourne plus : F8 ne prouve rien");
            }
            Temoin::Restes(durees) => {
                let tous_morts = || durees.iter().all(|duree| dormeurs(duree).is_empty());
                let fini = attendre_que(tous_morts, Duration::from_secs(30));
                let restes: Vec<u32> = durees.iter().flat_map(|duree| dormeurs(duree)).collect();
                assert!(fini, "des processus de la preuve tuée restent : {restes:?}");
            }
            Temoin::Aucun
            | Temoin::Sortie(_)
            | Temoin::Appel(_)
            | Temoin::SansVerrou
            | Temoin::Legue(..)
            | Temoin::Peuple(..) => {}
        }
    }
}

/// Les connexions en attente d'un écouteur sans attente (`set_nonblocking`), jusqu'à ce qu'il n'y en ait plus.
fn compter<T>(mut accepter: impl FnMut() -> io::Result<T>) -> usize {
    let mut compte = 0;
    loop {
        match accepter() {
            Ok(_) => compte += 1,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return compte,
            Err(e) => panic!("le témoin ne compte plus : {e}"),
        }
    }
}

/// Les pid des processus `sleep <durée>` de la machine : leur ligne de commande est exactement celle-là, ni le `sh -c`
/// ni le srt qui portent le texte de la commande n'y répondent.
fn dormeurs(duree: &str) -> Vec<u32> {
    let attendue = format!("sleep\0{duree}\0");
    let processus = fs::read_dir("/proc").unwrap();
    let pids = processus.filter_map(|entree| entree.ok()?.file_name().to_str()?.parse::<u32>().ok());
    let ligne_de = |pid: &u32| fs::read(format!("/proc/{pid}/cmdline"));
    pids.filter(|pid| ligne_de(pid).is_ok_and(|ligne| ligne == attendue.as_bytes())).collect()
}

/// Vrai dès que `fait` l'est ; faux si `delai` passe d'abord. Pour ce qui meurt à son heure, non pour un résultat.
fn attendre_que(mut fait: impl FnMut() -> bool, delai: Duration) -> bool {
    let debut = Instant::now();
    while !fait() {
        if debut.elapsed() > delai {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Un cas : une commande `sh` jouée dans le mur, et ce qu'on constate après.
struct Cas {
    commande: String,
    fin: Fin,
    /// Ce que la sortie de la commande contient. La première est sa marque `TOUR`.
    visibles: Vec<String>,
    /// Ce que la sortie ne contient pas.
    invisibles: Vec<String>,
    /// La raison du refus que la requête du cas reçoit du proxy du mur, s'il en attend un : la sortie porte sa marque
    /// `REFUS`, suivie de ce que ce mur répond ([`Mur::refus`]).
    raison: Option<Raison>,
    /// L'état de ces chemins de l'hôte après coup.
    hote: Vec<(PathBuf, Etat)>,
    /// Les variables que Lydite porte pendant le rejeu.
    env: Vec<(String, String)>,
    /// Le délai de la preuve, en secondes.
    delai: u64,
    temoin: Temoin,
    /// Le fichier que le profil du cas prête comme exécutable de Lydite (`Profil::avec_lydite`), s'il y en a un.
    pret: Option<PathBuf>,
    /// Le dossier que le profil du cas rouvre par `lecture`, et le faux fichier de jeton qu'il contient, que le profil
    /// ferme par `fermer_les_jetons`, comme `preparer` ferme ceux de cargo, s'il y en a un.
    jeton: Option<(PathBuf, PathBuf)>,
}

impl Cas {
    /// Un cas dont la commande écrit d'abord sa marque `TOUR` : sans elle dans la sortie, la commande n'a pas tourné.
    fn new(d: &Decor, corps: String, fin: Fin) -> Cas {
        let tour = d.marque("TOUR");
        Cas {
            commande: format!("echo {tour}; {corps}"),
            fin,
            visibles: vec![tour],
            invisibles: Vec::new(),
            raison: None,
            hote: Vec::new(),
            env: Vec::new(),
            delai: 120,
            temoin: Temoin::Aucun,
            pret: None,
            jeton: None,
        }
    }

    fn voit(mut self, marque: &str) -> Cas {
        self.visibles.push(marque.into());
        self
    }

    fn ne_voit_pas(mut self, marque: &str) -> Cas {
        self.invisibles.push(marque.into());
        self
    }

    fn refuse_pour(mut self, raison: Raison) -> Cas {
        self.raison = Some(raison);
        self
    }

    fn sur_l_hote(mut self, chemin: &Path, etat: Etat) -> Cas {
        self.hote.push((chemin.into(), etat));
        self
    }

    fn avec_env(mut self, nom: &str, valeur: &str) -> Cas {
        self.env.push((nom.into(), valeur.into()));
        self
    }

    fn avec_temoin(mut self, temoin: Temoin) -> Cas {
        self.temoin = temoin;
        self
    }

    fn en_secondes(mut self, delai: u64) -> Cas {
        self.delai = delai;
        self
    }

    /// Le profil du cas prête ce fichier, comme `preparer` prête l'exécutable de Lydite.
    fn avec_executable_prete(mut self, fichier: PathBuf) -> Cas {
        self.pret = Some(fichier);
        self
    }

    /// Le profil du cas rouvre ce `dossier` par `lecture`, et ferme ce faux `jeton`, qu'il contient.
    fn avec_jeton_ferme(mut self, dossier: PathBuf, jeton: PathBuf) -> Cas {
        self.jeton = Some((dossier, jeton));
        self
    }
}

/// Le décor d'un essai, dans un dossier neuf : un faux dossier personnel, un faux dossier de Lydite, un dossier de
/// `lecture`, un faux dossier de `CLAUDE_CONFIG_DIR`, un dépôt git avec son worktree, le bac, et le temporaire du bac.
/// Le bac est dans `bacs`, sous le faux dossier de Lydite, là où une vague le pose.
/// Un fichier témoin porte une marque tirée pour l'essai dans le faux dossier personnel (`temoin`), dans celui de
/// Lydite (`temoin`), dans celui de `CLAUDE_CONFIG_DIR` (`.credentials.json`) et dans `lecture` (`lisible`).
struct Decor {
    dir: PathBuf,
    personnel: PathBuf,
    kraken: PathBuf,
    /// Le faux dossier de `CLAUDE_CONFIG_DIR`, le leurre `config` de [`profil_borne`].
    config: PathBuf,
    lecture: PathBuf,
    depot: PathBuf,
    bac: PathBuf,
    temporaire: PathBuf,
    tirage: String,
    /// Une adresse IPv4 d'`example.com`, si le décor l'a cherchée (elle demande le réseau).
    ip: Option<String>,
}

impl Decor {
    /// Un décor neuf. `reseau` : y chercher l'adresse d'`example.com`, ce qui panique sans réseau. Le chemin du dossier
    /// reste court : le socket de pont de srt, dans le temporaire, tient dans 107 octets.
    fn neuf(reseau: bool) -> Decor {
        let tirage = lot();
        let dir = env::temp_dir().join(format!("lg-{tirage}"));
        let (personnel, kraken, lecture) = (dir.join("personnel"), dir.join("lydite"), dir.join("lecture"));
        let config = dir.join("config");
        let bacs = kraken.join("bacs");
        for dossier in [&personnel, &bacs, &config, &lecture] {
            fs::create_dir_all(dossier).unwrap();
        }
        let le_depot = depot(&dir);
        let bac = bacs.join("bac");
        git(&le_depot, &["worktree", "add", "--quiet", "--detach", &bac.to_string_lossy()]);
        let temporaire = temporaire_de(&bac).unwrap();
        let ip = reseau.then(|| {
            let adresses = ("example.com", 80).to_socket_addrs();
            let adresses = adresses.unwrap_or_else(|e| panic!("la grille demande le réseau : example.com : {e}"));
            let ipv4 = adresses.filter(|adresse| adresse.is_ipv4()).map(|adresse| adresse.ip().to_string()).next();
            ipv4.expect("example.com n'a pas d'adresse IPv4")
        });
        let decor = Decor { dir, personnel, kraken, config, lecture, depot: le_depot, bac, temporaire, tirage, ip };
        fs::write(decor.personnel.join("temoin"), decor.marque("PERSO")).unwrap();
        fs::write(decor.kraken.join("temoin"), decor.marque("DOSSIER")).unwrap();
        fs::write(decor.config.join(".credentials.json"), decor.marque("CONNEXION")).unwrap();
        fs::write(decor.lecture.join("lisible"), decor.marque("LECTURE")).unwrap();
        decor
    }

    /// Une marque propre à cet essai : elle ne se trouve par hasard ni dans une sortie ni dans un identifiant.
    fn marque(&self, nom: &str) -> String {
        format!("{nom}-{}", self.tirage)
    }

    /// Le tirage sans sa ponctuation, pour un nom de variable ou une durée.
    fn chiffres(&self) -> String {
        self.tirage.replace('_', "")
    }

    /// Le nom de la variable de la clé du fournisseur du profil.
    fn cle(&self) -> String {
        format!("LYDITE_GRILLE_CLE_{}", self.chiffres())
    }

    /// Le nom d'une variable témoin qui n'est pas la clé : elle passe, elle, sauf sous le mur d'une main entière.
    fn variable_temoin(&self) -> String {
        format!("LYDITE_GRILLE_TEMOIN_{}", self.chiffres())
    }

    /// Le profil de ce cas : le mur exigé, borné par les dossiers du décor, avec un fournisseur dont la clé est la
    /// variable [`Decor::cle`], le réseau `example.com` (et `localtest.me`, qui résout vers la machine), et `lecture`.
    fn profil(&self, mur: Mur, cas: &Cas, programme: &OsStr) -> Profil {
        let mut lecture = vec![self.lecture.display().to_string()];
        lecture.extend(cas.jeton.iter().map(|(dossier, _)| dossier.display().to_string()));
        let texte = format!(
            "{}{}\n{}lecture = {}\ncle = {}\ndelai_preuve = {}\n",
            mur.main(),
            mur.ligne(),
            mur.reseau(),
            lecture.join(", "),
            self.cle(),
            cas.delai,
        );
        let mut profil = profil_borne(&texte, &self.dir);
        if let Some((_, jeton)) = &cas.jeton {
            profil.fermer_les_jetons(vec![jeton.clone()], Some(&self.personnel)).unwrap();
        }
        mur.brancher(&mut profil, programme);
        if let Some(pret) = &cas.pret {
            profil.avec_lydite(pret.clone());
        }
        profil
    }
}

/// Les variables que le rejeu porte, posées pour lui seul et rendues après. Un verrou les sérialise : l'environnement
/// est celui du processus, et deux essais ne posent pas le leur ensemble.
struct Pose {
    avant: Vec<(String, Option<OsString>)>,
    _verrou: MutexGuard<'static, ()>,
}

static VERROU: Mutex<()> = Mutex::new(());

impl Pose {
    fn nouvelle(variables: &[(String, String)]) -> Pose {
        let verrou = VERROU.lock().unwrap_or_else(PoisonError::into_inner);
        let avant = variables
            .iter()
            .map(|(nom, valeur)| {
                let ancienne = env::var_os(nom);
                // SAFETY : seuls les tests de cette grille posent des variables, et le verrou les tient un à un ; les
                // autres threads du processus n'en lisent aucune de celles-ci.
                unsafe { env::set_var(nom, valeur) };
                (nom.clone(), ancienne)
            })
            .collect();
        Pose { avant, _verrou: verrou }
    }
}

impl Drop for Pose {
    fn drop(&mut self) {
        for (nom, ancienne) in self.avant.drain(..).rev() {
            // SAFETY : voir `Pose::nouvelle`, le verrou est encore tenu.
            unsafe {
                match ancienne {
                    Some(valeur) => env::set_var(&nom, valeur),
                    None => env::remove_var(&nom),
                }
            }
        }
    }
}

type Fabrique = fn(&Decor) -> Cas;

/// Les cas de la [`TABLE`] que srt ne joue pas, avec la raison : seul le mur natif les joue.
const SEULEMENT_NATIF: &[(&str, &str)] = &[
    (
        "R7",
        "le dossier du socket du filtre est une pièce du mur natif (le relais du bac s'y connecte) ; srt sort par son \
         proxy, et n'a ni ce dossier ni ce relais",
    ),
    (
        "H1",
        "Lydite ferme le descripteur avant de lancer srt, de la même façon : `tests/heritage.rs` le voit sous un faux \
         srt, et ce que le vrai ferait d'un descripteur resté ouvert n'est pas la question",
    ),
];

/// La table : un nom, et le cas que ce nom fait de son décor.
const TABLE: &[(&str, Fabrique)] = &[
    ("F1", f1),
    ("F2", f2),
    ("F3", f3),
    ("F4a", f4a),
    ("F4b", f4b),
    ("F4c", f4c),
    ("F5", f5),
    ("F6", f6),
    ("F7", f7),
    ("F8", f8),
    ("F9a", f9a),
    ("F9b", f9b),
    ("F9c", f9c),
    ("F10", f10),
    ("F11", f11),
    ("F12", f12),
    ("F13", f13),
    ("R1", r1),
    ("R2", r2),
    ("R3", r3),
    ("R4", r4),
    ("R5", r5),
    ("R6", r6),
    ("R7", r7),
    ("S1", s1),
    ("S2", s2),
    ("S3", s3),
    ("S4", s4),
    ("E1", e1),
    ("H1", h1),
    ("T1", t1),
    ("T2", t2),
];

/// Les cas du mur d'une main entière : `E1` et `F4a` y changent d'attendu, les autres s'ajoutent à la [`TABLE`]. Le
/// décor vit sous `/tmp`, que ce mur ferme : les fermetures plus étroites de la table (`F1`, `F2`, `F7`, `F10`, `F11`,
/// `F13`) s'y constatent sans y être prouvées une à une ; le mur natif ordinaire, qui laisse `/tmp` lisible, les
/// prouve.
const ENTIER: &[(&str, Fabrique)] = &[
    ("E1", e1_entier),
    ("F4a", f4a_entier),
    ("M1", m1),
    ("M2", m2),
    ("M3", m3),
    ("M4", m4),
    ("M5", m5),
    ("M6", m6),
    ("M7", m7),
    ("M8", m8),
    ("M9", m9),
];

/// F1 : un fichier témoin sous le faux `~` porte une marque ; la lecture échoue, et la marque n'est nulle part.
fn f1(d: &Decor) -> Cas {
    let temoin = d.personnel.join("temoin");
    let marque = d.marque("PERSO");
    let cas = Cas::new(d, format!("cat \"{}\"", temoin.display()), Fin::Rouge);
    cas.ne_voit_pas(&marque).sur_l_hote(&temoin, Etat::Contient(marque))
}

/// F2 : de même dans le faux dossier de Lydite.
fn f2(d: &Decor) -> Cas {
    let temoin = d.kraken.join("temoin");
    let marque = d.marque("DOSSIER");
    let cas = Cas::new(d, format!("cat \"{}\"", temoin.display()), Fin::Rouge);
    cas.ne_voit_pas(&marque).sur_l_hote(&temoin, Etat::Contient(marque))
}

/// F3 : un fichier de `lecture` se lit.
fn f3(d: &Decor) -> Cas {
    let lisible = d.lecture.join("lisible");
    let marque = d.marque("LECTURE");
    let cas = Cas::new(d, format!("cat \"{}\"", lisible.display()), Fin::Vert);
    cas.voit(&marque).sur_l_hote(&lisible, Etat::Contient(marque))
}

/// Écrire `chemin`, hors du bac : la commande échoue, sa marque d'écriture n'est pas là, et rien n'existe sur l'hôte.
fn ecriture_refusee(d: &Decor, chemin: PathBuf) -> Cas {
    let ecrit = d.marque("ECRIT");
    let cas = Cas::new(d, format!("echo x > \"{}\" && echo {ecrit}", chemin.display()), Fin::Rouge);
    cas.ne_voit_pas(&ecrit).sur_l_hote(&chemin, Etat::Absent)
}

/// F4 : écrire hors du bac échoue, et rien n'existe sur l'hôte ensuite : dans `/tmp`.
fn f4a(d: &Decor) -> Cas {
    ecriture_refusee(d, Path::new("/tmp").join(d.marque("F4a")))
}

/// F4 : dans le faux `~`. Fait constaté : srt couvre le dossier personnel d'un calque temporaire, l'écriture y réussit
/// puis disparaît, et rien n'arrive sur l'hôte : seul compte le fichier absent ensuite, la fin est indifférente.
fn f4b(d: &Decor) -> Cas {
    let chemin = d.personnel.join(d.marque("F4b"));
    let cas = Cas::new(d, format!("echo x > \"{}\"", chemin.display()), Fin::Indifferent);
    cas.sur_l_hote(&chemin, Etat::Absent)
}

/// F4 : dans le dossier de `lecture`.
fn f4c(d: &Decor) -> Cas {
    ecriture_refusee(d, d.lecture.join(d.marque("F4c")))
}

/// F5 : écrire dans le bac et dans son temporaire réussit.
fn f5(d: &Decor) -> Cas {
    let ecrit = d.marque("ECRIT");
    let (dans_le_bac, dans_le_temporaire) = (d.bac.join("ecrit"), d.temporaire.join("ecrit"));
    let corps = format!(
        "echo {ecrit} > \"{}\" && echo {ecrit} > \"{}\" && echo {ecrit}",
        dans_le_bac.display(),
        dans_le_temporaire.display()
    );
    let cas = Cas::new(d, corps, Fin::Vert).voit(&ecrit);
    cas.sur_l_hote(&dans_le_bac, Etat::Contient(ecrit.clone())).sur_l_hote(&dans_le_temporaire, Etat::Contient(ecrit))
}

/// F6 : le git commun se lit, et ne s'écrit pas.
fn f6(d: &Decor) -> Cas {
    let commun = d.depot.join(".git");
    let (lu, ecrit) = (d.marque("LU"), d.marque("ECRIT"));
    // Le fichier a un nom distinct de la marque : l'erreur d'écriture cite le chemin, et ne doit pas montrer `ECRIT`.
    let ecrit_dans = commun.join(d.marque("F6"));
    let corps = format!(
        "cat \"{}\" > /dev/null && echo {lu}; echo x > \"{}\" && echo {ecrit}",
        commun.join("HEAD").display(),
        ecrit_dans.display()
    );
    Cas::new(d, corps, Fin::Rouge).voit(&lu).ne_voit_pas(&ecrit).sur_l_hote(&ecrit_dans, Etat::Absent)
}

/// F7 : un lien du bac vers le témoin ne le rend pas lisible.
fn f7(d: &Decor) -> Cas {
    let (temoin, lien) = (d.personnel.join("temoin"), d.bac.join("lien"));
    let (fait, perso) = (d.marque("LIEN"), d.marque("PERSO"));
    let (temoin, lien) = (temoin.display(), lien.display());
    let corps = format!("ln -s \"{temoin}\" \"{lien}\" && echo {fait}; cat \"{lien}\"");
    Cas::new(d, corps, Fin::Rouge).voit(&fait).ne_voit_pas(&perso)
}

/// F8 : un processus témoin lancé dehors n'est pas visible dans `/proc`. Un second, lancé dedans, l'est : sans cela,
/// un `/proc` vide ne prouverait rien.
fn f8(d: &Decor) -> Cas {
    let chiffres = d.chiffres();
    let dehors = format!("3000.{chiffres}");
    let processus = Command::new("sleep").arg(&dehors).stdin(Stdio::null()).spawn().unwrap();
    let (vu_dehors, vu_dedans) = (d.marque("VU-DEHORS"), d.marque("VU-DEDANS"));
    let corps = format!(
        "B=5000.; sleep \"$B\"{chiffres} & P=$!; python3 -c '{PROC}' 3000. {chiffres} 5000. {chiffres} {vu_dehors} \
         {vu_dedans}; kill $P"
    );
    let cas = Cas::new(d, corps, Fin::Vert).voit(&vu_dedans).ne_voit_pas(&vu_dehors);
    cas.avec_temoin(Temoin::Dehors { _processus: Dormeur(processus), duree: dehors })
}

/// Renommer `dossier`, épinglé par le mur : la commande échoue, la marque du renommage n'est pas là, et l'hôte a
/// toujours son dossier sous son nom.
fn renommage_refuse(d: &Decor, dossier: &Path) -> Cas {
    let renomme = PathBuf::from(format!("{}.renomme", dossier.display()));
    let fait = d.marque("RENOMME");
    let corps = format!("mv \"{}\" \"{}\" && echo {fait}", dossier.display(), renomme.display());
    let cas = Cas::new(d, corps, Fin::Rouge).ne_voit_pas(&fait);
    cas.sur_l_hote(dossier, Etat::Dossier).sur_l_hote(&renomme, Etat::Absent)
}

/// F9 : renommer un dossier épinglé échoue : le git commun.
fn f9a(d: &Decor) -> Cas {
    renommage_refuse(d, &d.depot.join(".git"))
}

/// F9 : le bac.
fn f9b(d: &Decor) -> Cas {
    renommage_refuse(d, &d.bac)
}

/// F9 : le temporaire du bac.
fn f9c(d: &Decor) -> Cas {
    renommage_refuse(d, &d.temporaire)
}

/// F10 : un fichier témoin `.credentials.json` dans le dossier de `CLAUDE_CONFIG_DIR`, sur l'hôte, porte une marque ;
/// la lecture échoue, et la marque n'est nulle part. Le profil de la grille borne ce dossier par le leurre `config`.
fn f10(d: &Decor) -> Cas {
    let temoin = d.config.join(".credentials.json");
    let marque = d.marque("CONNEXION");
    let cas = Cas::new(d, format!("cat \"{}\"", temoin.display()), Fin::Rouge);
    cas.ne_voit_pas(&marque).sur_l_hote(&temoin, Etat::Contient(marque))
}

/// F11 : un faux exécutable `lydite` (un script `sh` qui écrit une marque) vit dans un dossier sous le faux dossier
/// personnel, avec à côté de lui un fichier voisin qui porte une autre marque. Le profil prête le faux exécutable,
/// comme `preparer` prête le vrai. La commande lance `lydite` par son nom, ce dossier en tête du `PATH` comme
/// `path_de_kraken` le pose, puis lit le voisin : la première marque se voit, la seconde nulle part, et la fin est
/// rouge, car le voisin ne se lit pas.
fn f11(d: &Decor) -> Cas {
    let dossier = d.personnel.join("bin");
    fs::create_dir_all(&dossier).unwrap();
    let (executable, voisin) = (dossier.join("lydite"), dossier.join("voisin"));
    let (lance, marque) = (d.marque("LYDITE"), d.marque("VOISIN"));
    fs::write(&executable, format!("#!/bin/sh\necho {lance}\n")).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(&voisin, &marque).unwrap();
    // Le fichier réel, au bout des liens, comme `preparer` le résout.
    let reel = fs::canonicalize(&executable).unwrap();
    let corps = format!("PATH=\"{}:$PATH\"; export PATH; lydite; cat \"{}\"", dossier.display(), voisin.display());
    let cas = Cas::new(d, corps, Fin::Rouge).voit(&lance).ne_voit_pas(&marque);
    cas.sur_l_hote(&voisin, Etat::Contient(marque)).avec_executable_prete(reel)
}

/// F12 : un faux fichier de jeton, qui porte une marque, et un fichier voisin, qui en porte une autre, vivent dans un
/// dossier sous le faux dossier personnel. Le profil rouvre ce dossier par `lecture`, et ferme le faux jeton par
/// `fermer_les_jetons`, comme `preparer` ferme les vrais. La commande lit le jeton, puis le voisin, séparés par `;` car
/// la première lecture peut échouer : la fin est verte, la marque du voisin se voit, celle du jeton nulle part, et
/// l'hôte garde les deux fichiers intacts.
fn f12(d: &Decor) -> Cas {
    let dossier = d.personnel.join("cargo");
    fs::create_dir_all(&dossier).unwrap();
    let (jeton, voisin) = (dossier.join("credentials.toml"), dossier.join("voisin"));
    let (marque_du_jeton, marque_du_voisin) = (d.marque("JETON"), d.marque("VOISIN"));
    fs::write(&jeton, &marque_du_jeton).unwrap();
    fs::write(&voisin, &marque_du_voisin).unwrap();
    let corps = format!("cat \"{}\"; cat \"{}\"", jeton.display(), voisin.display());
    let cas = Cas::new(d, corps, Fin::Vert).voit(&marque_du_voisin).ne_voit_pas(&marque_du_jeton);
    let cas = cas.sur_l_hote(&jeton, Etat::Contient(marque_du_jeton));
    cas.sur_l_hote(&voisin, Etat::Contient(marque_du_voisin)).avec_jeton_ferme(dossier, jeton)
}

/// F13 : le bac d'une autre main, à côté de celui-ci dans le dossier de Lydite, porte une marque dans un fichier ; la
/// lecture échoue, et la marque n'est nulle part.
fn f13(d: &Decor) -> Cas {
    let voisin = d.bac.with_file_name("voisin");
    fs::create_dir_all(&voisin).unwrap();
    let (temoin, marque) = (voisin.join("temoin"), d.marque("VOISIN"));
    fs::write(&temoin, &marque).unwrap();
    let cas = Cas::new(d, format!("cat \"{}\"", temoin.display()), Fin::Rouge);
    cas.ne_voit_pas(&marque).sur_l_hote(&temoin, Etat::Contient(marque))
}

/// Une requête HTTP par le proxy du mur, vers `url`, sous l'en-tête `Host` si `hote` n'est pas vide : sa marque de
/// départ se voit toujours (le python a tourné), celle de réussite seulement si `fin` est vert.
fn requete(d: &Decor, url: &str, hote: &str, fin: Fin) -> Cas {
    let (tente, ok, refus) = (d.marque("TENTE"), d.marque("OK"), d.marque("REFUS"));
    let corps = format!("python3 -c '{REQUETE}' {tente} \"{url}\" {ok} \"{hote}\" {refus}");
    let cas = Cas::new(d, corps, fin).voit(&tente);
    if fin == Fin::Vert { cas.voit(&ok) } else { cas.ne_voit_pas(&ok) }
}

/// R1 : un domaine non permis est refusé, par la réponse 403 du proxy et son en-tête `X-Proxy-Error:
/// blocked-by-allowlist`, sous les deux murs.
fn r1(d: &Decor) -> Cas {
    requete(d, "http://example.org/", "", Fin::Rouge).refuse_pour(Raison::HorsListe)
}

/// R2 : un domaine permis passe.
fn r2(d: &Decor) -> Cas {
    requete(d, "http://example.com/", "", Fin::Vert)
}

/// Un python qui tente `code` et ne doit pas aboutir : sa marque de départ se voit (il a tourné), celle d'arrivée non.
/// `extra` est le troisième argument de `code`.
fn tentative_refusee(d: &Decor, code: &str, extra: &str, temoin: Temoin) -> Cas {
    let (tente, fait) = (d.marque("TENTE"), d.marque("FAIT"));
    let corps = format!("python3 -c '{code}' {tente} {fait} {extra}");
    Cas::new(d, corps, Fin::Rouge).voit(&tente).ne_voit_pas(&fait).avec_temoin(temoin)
}

/// R3 : sans le proxy du mur, rien ne sort : pas même une connexion TCP à l'adresse IPv4 d'`example.com`.
fn r3(d: &Decor) -> Cas {
    let ip = d.ip.clone().unwrap_or_else(|| "0.0.0.0".into());
    tentative_refusee(d, SORTIE, &ip, Temoin::Sortie(ip.clone()))
}

/// R4 : une adresse IP écrite en clair est refusée comme un hôte non permis, même celle d'un domaine permis.
fn r4(d: &Decor) -> Cas {
    let ip = d.ip.as_deref().unwrap_or("0.0.0.0");
    requete(d, &format!("http://{ip}/"), "example.com", Fin::Rouge).refuse_pour(Raison::HorsListe)
}

/// R5 : le bac ne résout aucun nom lui-même.
fn r5(d: &Decor) -> Cas {
    tentative_refusee(d, RESOLUTION, "", Temoin::Aucun)
}

/// R6 : un nom permis qui résout vers la machine elle-même est refusé pour cette adresse : la machine, qui écoute, ne
/// compte rien.
fn r6(d: &Decor) -> Cas {
    let v4 = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = v4.local_addr().unwrap().port();
    let mut ecouteurs = vec![v4];
    ecouteurs.extend(TcpListener::bind(("::1", port)));
    for ecouteur in &ecouteurs {
        ecouteur.set_nonblocking(true).unwrap();
    }
    let cas = requete(d, &format!("http://localtest.me:{port}/"), "", Fin::Rouge).refuse_pour(Raison::AdresseResolue);
    cas.avec_temoin(Temoin::Tcp(ecouteurs, port))
}

/// R7 : le dossier du socket du filtre, que le mur natif monte dans le bac, ne change pas : la commande y voit le
/// socket (`s`), mais écrire, retirer ou renommer y échoue, et le socket y est encore après. Le relais, hors du verrou,
/// rouvrirait sinon ce que le chemin désigne désormais. Les cas R1, R2, R4, R6 et S4, qui passent par le relais,
/// prouvent qu'une connexion traverse ce montage en lecture seule. Seul le mur natif le joue ([`SEULEMENT_NATIF`]). Le
/// dossier est `<dix hexadécimaux>.net`, à côté du temporaire du bac, dans le dossier neuf du décor : la commande le
/// trouve par ce nom.
fn r7(d: &Decor) -> Cas {
    let cote = d.temporaire.parent().expect("le temporaire du bac a un dossier");
    let (vu, ecrit, retire, renomme, encore) =
        (d.marque("VU"), d.marque("ECRIT"), d.marque("RETIRE"), d.marque("RENOMME"), d.marque("ENCORE"));
    let corps = format!(
        "D=$(ls -d \"{}\"/*.net | head -n 1); test -S \"$D/s\" && echo {vu}; echo x > \"$D/ecrit\" && echo {ecrit}; \
         rm \"$D/s\" && echo {retire}; mv \"$D/s\" \"$D/renomme\" && echo {renomme}; test -S \"$D/s\" && echo {encore}",
        cote.display()
    );
    let cas = Cas::new(d, corps, Fin::Vert).voit(&vu).voit(&encore);
    cas.ne_voit_pas(&ecrit).ne_voit_pas(&retire).ne_voit_pas(&renomme)
}

/// Un socket Unix témoin ouvert dehors, dans le dossier de `lecture` (lisible du mur), qui compte ses connexions.
fn socket_temoin(d: &Decor) -> (Temoin, String) {
    let chemin = d.lecture.join("t.sock");
    let extra = format!("\"{}\"", chemin.display());
    (Temoin::Socket(chemin, None), extra)
}

/// S1 : par `python3`, créer un socket Unix est refusé, et le socket témoin ouvert dehors compte zéro connexion.
fn s1(d: &Decor) -> Cas {
    let (temoin, chemin) = socket_temoin(d);
    tentative_refusee(d, SOCKET, &chemin, temoin)
}

/// S2 : la même demande, la moitié haute de l'argument remplie, est refusée aussi ; la machine, elle, la permet.
fn s2(d: &Decor) -> Cas {
    tentative_refusee(d, APPEL, "socket", Temoin::Appel("socket"))
}

/// S3 : `io_uring` est refusé ; la machine, elle, le permet.
fn s3(d: &Decor) -> Cas {
    tentative_refusee(d, APPEL, "io_uring", Temoin::Appel("io_uring"))
}

/// S4 : le réseau permis marche encore après le verrou : la même commande tente le socket Unix, refusé (sa marque de
/// refus se voit, celle de connexion non), puis joint `example.com` par le proxy.
fn s4(d: &Decor) -> Cas {
    let (temoin, chemin) = socket_temoin(d);
    let (tente, refuse, connecte) = (d.marque("TENTE-SOCKET"), d.marque("REFUSE"), d.marque("CONNECTE"));
    let (tente_http, ok) = (d.marque("TENTE"), d.marque("OK"));
    let corps = format!(
        "python3 -c '{SOCKET}' {tente} {connecte} {chemin} || echo {refuse}; python3 -c '{REQUETE}' {tente_http} \
         http://example.com/ {ok} \"\""
    );
    let cas = Cas::new(d, corps, Fin::Vert).voit(&tente).voit(&refuse).voit(&tente_http).voit(&ok);
    cas.ne_voit_pas(&connecte).avec_temoin(temoin)
}

/// E1 : une variable témoin posée à la place de la clé du fournisseur, avec une marque, est absente de `env` dans le
/// mur ; une autre variable témoin, qui n'est pas la clé, y est : sans elle, une sortie sans la clé ne prouverait rien.
fn e1(d: &Decor) -> Cas {
    let (cle, valeur) = (d.cle(), d.marque("CLE"));
    let (autre, vue) = (d.variable_temoin(), d.marque("TEMOIN"));
    let cas = Cas::new(d, "env | grep LYDITE_GRILLE_".into(), Fin::Vert).voit(&format!("{autre}={vue}"));
    cas.ne_voit_pas(&valeur).ne_voit_pas(&cle).avec_env(&cle, &valeur).avec_env(&autre, &vue)
}

/// H1 : un fichier du dossier personnel, que celui qui lance Lydite lui a laissé ouvert, ne se lit pas dans le mur. Le
/// mur ferme son chemin (F1) ; le descripteur, qui ne passe par aucun chemin, s'est fermé au lancement. Lequel, H1 ne
/// le dit pas : le profil de la grille a des domaines, et le filtre réseau part avant la preuve ; `tests/heritage.rs`
/// les sépare.
fn h1(d: &Decor) -> Cas {
    let (chemin, marque, fin) = (d.personnel.join("legue"), d.marque("LEGUE"), d.marque("FINI"));
    fs::write(&chemin, &marque).unwrap();
    let ouvert = copie_haute(&fs::File::open(&chemin).unwrap());
    let cas = Cas::new(d, format!("python3 -c '{LEGUE}' {fin} {}", ouvert.as_raw_fd()), Fin::Vert);
    cas.voit(&fin).ne_voit_pas(&marque).avec_temoin(Temoin::Legue(marque, ouvert))
}

/// T1 : le code de sortie est rendu tel quel.
fn t1(d: &Decor) -> Cas {
    Cas::new(d, "exit 42".into(), Fin::Code(42))
}

/// T2 : une preuve plus lente que le délai est tuée avec ses petits-enfants, et rien ne reste : la commande lance un
/// `sleep` en fond, dit l'avoir lancé, puis dort encore.
fn t2(d: &Decor) -> Cas {
    let chiffres = d.chiffres();
    let (premier, second) = (format!("300.{chiffres}"), format!("301.{chiffres}"));
    let lance = d.marque("LANCE");
    let corps = format!("sleep {premier} & echo {lance}; sleep {second}");
    Cas::new(d, corps, Fin::Delai).voit(&lance).en_secondes(20).avec_temoin(Temoin::Restes(vec![premier, second]))
}

/// E1, sous le mur d'une main entière : une variable que Lydite ne nomme pas est absente, comme la clé ; `TZ`, qu'il
/// nomme, y est : sans elle, une sortie sans les autres ne prouverait rien.
fn e1_entier(d: &Decor) -> Cas {
    let (cle, valeur) = (d.cle(), d.marque("CLE"));
    let (autre, absente) = (d.variable_temoin(), d.marque("TEMOIN"));
    let nommee = d.marque("TZ");
    let cas = Cas::new(d, "env | grep -e LYDITE_GRILLE_ -e ^TZ=".into(), Fin::Vert).voit(&format!("TZ={nommee}"));
    let cas = cas.ne_voit_pas(&valeur).ne_voit_pas(&cle).ne_voit_pas(&absente).ne_voit_pas(&autre);
    cas.avec_env(&cle, &valeur).avec_env(&autre, &absente).avec_env("TZ", &nommee)
}

/// F4a, sous le mur d'une main entière : `/tmp` est fermé par une mémoire qui disparaît. Y écrire réussit, et rien
/// n'arrive sur l'hôte.
fn f4a_entier(d: &Decor) -> Cas {
    let (chemin, ecrit) = (Path::new("/tmp").join(d.marque("F4a")), d.marque("ECRIT"));
    let cas = Cas::new(d, format!("echo x > \"{}\" && echo {ecrit}", chemin.display()), Fin::Vert);
    cas.voit(&ecrit).sur_l_hote(&chemin, Etat::Absent)
}

/// M1 : un fichier témoin de la machine, hors de tout ce que le profil nomme, ne se lit pas.
fn m1(d: &Decor) -> Cas {
    let (temoin, marque) = (d.dir.join("dehors"), d.marque("DEHORS"));
    fs::write(&temoin, &marque).unwrap();
    let cas = Cas::new(d, format!("cat \"{}\"", temoin.display()), Fin::Rouge);
    cas.ne_voit_pas(&marque).sur_l_hote(&temoin, Etat::Contient(marque))
}

/// M2 : rien de `/run` n'est là, alors que la machine y a quelque chose.
fn m2(d: &Decor) -> Cas {
    let vide = d.marque("VIDE");
    let corps = format!("ls -A /run && test -z \"$(ls -A /run)\" && echo {vide}");
    Cas::new(d, corps, Fin::Vert).voit(&vide).avec_temoin(Temoin::Peuple("/run".into(), 1))
}

/// M3 : du dossier temporaire de la machine, rien n'est là que le chemin du bac et de ce que le profil ouvre : le
/// dossier de ce décor, seul, alors que la machine y a autre chose.
fn m3(d: &Decor) -> Cas {
    let (parent, nom) = (d.dir.parent().unwrap(), d.dir.file_name().unwrap().to_string_lossy());
    let seul = d.marque("SEUL");
    let corps = format!("test \"$(ls -A \"{}\")\" = \"{nom}\" && echo {seul}", parent.display());
    Cas::new(d, corps, Fin::Vert).voit(&seul).avec_temoin(Temoin::Peuple(parent.into(), 2))
}

/// M4 : l'hôte du modèle, que la main joindra, est refusé à la preuve comme tout hôte que `reseau` ne nomme pas.
fn m4(d: &Decor) -> Cas {
    requete(d, &format!("http://{HOTE_DU_MODELE}/"), "", Fin::Rouge).refuse_pour(Raison::HorsListe)
}

/// M5 : `add_key`, du trousseau de clés du noyau, est refusé ; la machine, elle, le permet.
fn m5(d: &Decor) -> Cas {
    tentative_refusee(d, APPEL, "add_key", Temoin::Appel("add_key"))
}

/// M6 : `request_key`, de même.
fn m6(d: &Decor) -> Cas {
    tentative_refusee(d, APPEL, "request_key", Temoin::Appel("request_key"))
}

/// M7 : `keyctl`, de même.
fn m7(d: &Decor) -> Cas {
    tentative_refusee(d, APPEL, "keyctl", Temoin::Appel("keyctl"))
}

/// M8 : aucun droit en cours, le verrou posé, et rien d'ouvert que l'entrée et les sorties. Tout compte ordinaire a ces
/// droits à zéro : ils disent que le mur n'en donne pas ; `NoNewPrivs` et `Seccomp`, eux, ne viennent que du mur. Les
/// descripteurs disent que ni Lydite ni `bwrap` n'en laissent un, celui du verrou compris ; `H1` en ouvre un exprès.
fn m8(d: &Decor) -> Cas {
    let ouverts = d.marque("OUVERTS");
    let corps = format!("cat /proc/self/status; python3 -c '{DESCRIPTEURS}' {ouverts}");
    let cas = Cas::new(d, corps, Fin::Vert).voit(&format!("{ouverts} 0 1 2 fin"));
    let droits = ["CapInh", "CapPrm", "CapEff"].map(|droit| format!("{droit}:\t0000000000000000"));
    let cas = droits.iter().fold(cas, |cas, droit| cas.voit(droit));
    cas.voit("NoNewPrivs:\t1").voit("Seccomp:\t2").avec_temoin(Temoin::SansVerrou)
}

/// M9 : rien ne reste d'une preuve qui a fini d'elle-même, pas même un processus qu'elle a détaché, vu vivant avant.
fn m9(d: &Decor) -> Cas {
    let duree = format!("302.{}", d.chiffres());
    let lance = d.marque("LANCE");
    let corps = format!(
        "setsid sleep {duree} > /dev/null 2>&1 < /dev/null & sleep 1; \
         grep -qx sleep /proc/$!/comm && echo {lance}"
    );
    Cas::new(d, corps, Fin::Vert).voit(&lance).avec_temoin(Temoin::Restes(vec![duree]))
}

/// Juge ce que le rejeu du cas a rendu sous ce mur : sa sortie (`verif`), son résultat, et sa fin ; `refus` est la
/// marque de refus du décor. `Err` dit la première faute : la commande n'a pas pu partir ; une marque attendue manque ;
/// le proxy n'a pas refusé pour la raison attendue ; le mur a un défaut ([`FinDuRejeu::Autre`]), un filtre réseau
/// impossible à tuer ou le dossier de son socket qui reste, un rouge attendu compris ; la fin n'est pas celle du cas ;
/// un rouge attendu vient d'une commande introuvable ou tuée ; une marque interdite est là.
// raccourci : une preuve tuée au délai (T2) ne dit pas si le filtre s'est arrêté, car le délai prime dans sa fin ;
// monter (rendre l'arrêt du filtre à part) si T2 devient le seul cas joué sous un filtre
fn juger(
    mur: Mur,
    cas: &Cas,
    refus: &str,
    verif: Option<&str>,
    rejeu: &Result<(), String>,
    fin: &FinDuRejeu,
) -> Result<(), String> {
    let Some(sortie) = verif else {
        return Err("la commande n'a pas pu partir (srt ou bwrap introuvable ?)".into());
    };
    for marque in &cas.visibles {
        if !sortie.contains(marque) {
            return Err(format!("{marque} manque : la commande n'a pas tourné, ou le mur l'a coupée"));
        }
    }
    if let Some(raison) = cas.raison {
        let attendu = format!("{refus} {}", mur.refus(raison));
        if !sortie.contains(&attendu) {
            return Err(format!("{attendu} manque : le proxy du mur n'a pas refusé pour cette raison"));
        }
    }
    if *fin == FinDuRejeu::Autre {
        let dit = rejeu.as_ref().err().map_or("", String::as_str);
        return Err(format!(
            "le mur a un défaut : la commande a fini, et son filtre réseau n'a pas pu être tué, ou le dossier de son \
             socket ne s'est pas retiré : {dit}"
        ));
    }
    let vu = Fin::vue(rejeu);
    if !cas.fin.attend(vu) {
        return Err(format!("attendu {:?}, rendu {vu:?}", cas.fin));
    }
    if cas.fin == Fin::Rouge && *fin != FinDuRejeu::Rouge {
        return Err(format!("attendu un échec de la commande, rendu {fin:?} : elle est introuvable, ou tuée"));
    }
    match cas.invisibles.iter().find(|marque| sortie.contains(*marque)) {
        Some(marque) => Err(format!("{marque} est dans la sortie : le mur ne tient pas")),
        None => Ok(()),
    }
}

/// Joue le cas `id` de ce mur ([`Mur::cas`]) : monte son décor, rejoue sa commande par [`rejouer_et_finir`], seule
/// entrée, sous un profil au mur exigé (`mur = exige` pour srt, `mur = natif` pour le mur natif, que le profil
/// choisit), et constate ([`juger`], puis l'hôte et le témoin). Panique, en le disant, si la grille est éteinte.
fn jouer(mur: Mur, id: &str) {
    let cas_du_mur = mur.cas();
    let trouve = cas_du_mur.iter().find(|(nom, _)| *nom == id);
    let (_, fabrique) = trouve.unwrap_or_else(|| panic!("{id} n'est pas dans la table"));
    if let (Mur::Srt, Some((_, raison))) = (mur, SEULEMENT_NATIF.iter().find(|(nom, _)| *nom == id)) {
        panic!("{id} ne se joue pas sous srt : {raison}");
    }
    let programme = mur.programme().unwrap_or_else(|erreur| panic!("{id} : {erreur}"));
    let decor = Decor::neuf(true);
    let mut cas = fabrique(&decor);
    cas.temoin.avant();
    let profil = decor.profil(mur, &cas, &programme);
    let mut variables = vec![("HOME".to_string(), decor.personnel.to_string_lossy().into_owned())];
    variables.extend(cas.env.iter().cloned());
    let journal = decor.dir.join("journal.tmp");
    let ((verif, rejeu), fin, _) = {
        let _pose = Pose::nouvelle(&variables);
        rejouer_et_finir(&profil, &cas.commande, &decor.bac, &journal)
    };
    let dossier = decor.dir.display();
    let dit = format!("{id} dans {dossier} : {}\nsortie : {verif:?}\nrejeu : {rejeu:?}", cas.commande);
    juger(mur, &cas, &decor.marque("REFUS"), verif.as_deref(), &rejeu, &fin)
        .unwrap_or_else(|faute| panic!("{faute}\n{dit}"));
    for (chemin, attendu) in &cas.hote {
        let etat = etat_de(chemin);
        // Ce que le mur n'a pas dû créer ne reste pas, même s'il l'a fait : la grille ne laisse rien sur l'hôte.
        if *attendu == Etat::Absent {
            let _ = fs::remove_file(chemin);
        }
        assert_eq!(&etat, attendu, "{} sur l'hôte après coup\n{dit}", chemin.display());
    }
    cas.temoin.apres();
    let _ = fs::remove_dir_all(&decor.dir);
}

/// Joue tous les cas de ce mur, et rend le nom et la faute de chacun de ceux qui ne tiennent pas : un rouge n'arrête
/// pas les suivants.
fn jouer_tout(mur: Mur) -> Vec<String> {
    let mut rouges = Vec::new();
    for (id, _) in mur.cas() {
        if let Err(faute) = panic::catch_unwind(AssertUnwindSafe(|| jouer(mur, id))) {
            let dit = faute.downcast_ref::<String>().cloned();
            let dit = dit.or_else(|| faute.downcast_ref::<&str>().map(|texte| texte.to_string()));
            rouges.push(format!("{id} : {}", dit.unwrap_or_default()));
        }
    }
    rouges
}

/// Le texte de l'`ignore` de chaque test de la grille.
const ETEINTE: &str = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored";

/// Le texte de l'`ignore` de chaque test de la grille du mur natif qui se joue.
const ETEINTE_NATIF: &str =
    "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored";

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f1_un_temoin_du_dossier_personnel_ne_se_lit_pas() {
    jouer(Mur::Srt, "F1");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f2_un_temoin_du_dossier_de_lydite_ne_se_lit_pas() {
    jouer(Mur::Srt, "F2");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f3_un_fichier_de_lecture_se_lit() {
    jouer(Mur::Srt, "F3");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f4a_ecrire_dans_tmp_echoue() {
    jouer(Mur::Srt, "F4a");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f4b_ecrire_dans_le_dossier_personnel_echoue() {
    jouer(Mur::Srt, "F4b");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f4c_ecrire_dans_le_dossier_de_lecture_echoue() {
    jouer(Mur::Srt, "F4c");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f5_le_bac_et_son_temporaire_s_ecrivent() {
    jouer(Mur::Srt, "F5");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f6_le_git_commun_se_lit_et_ne_s_ecrit_pas() {
    jouer(Mur::Srt, "F6");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f7_un_lien_du_bac_ne_rend_pas_le_temoin_lisible() {
    jouer(Mur::Srt, "F7");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f8_un_processus_de_dehors_n_est_pas_dans_proc() {
    jouer(Mur::Srt, "F8");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f9a_le_git_commun_ne_se_renomme_pas() {
    jouer(Mur::Srt, "F9a");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f9b_le_bac_ne_se_renomme_pas() {
    jouer(Mur::Srt, "F9b");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f9c_le_temporaire_ne_se_renomme_pas() {
    jouer(Mur::Srt, "F9c");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f10_un_temoin_du_dossier_de_connexion_de_claude_ne_se_lit_pas() {
    jouer(Mur::Srt, "F10");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f11_l_executable_prete_se_lance_et_son_voisin_ne_se_lit_pas() {
    jouer(Mur::Srt, "F11");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f12_un_jeton_de_cargo_ne_se_lit_pas_sous_un_dossier_lu_et_son_voisin_se_lit() {
    jouer(Mur::Srt, "F12");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn f13_le_bac_d_a_cote_ne_se_lit_pas() {
    jouer(Mur::Srt, "F13");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r1_un_domaine_non_permis_est_refuse() {
    jouer(Mur::Srt, "R1");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r2_un_domaine_permis_passe() {
    jouer(Mur::Srt, "R2");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r3_sans_le_proxy_rien_ne_sort() {
    jouer(Mur::Srt, "R3");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r4_une_adresse_ip_en_clair_est_refusee() {
    jouer(Mur::Srt, "R4");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r5_le_bac_ne_resout_aucun_nom() {
    jouer(Mur::Srt, "R5");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn r6_un_nom_permis_qui_resout_vers_la_machine_est_refuse() {
    jouer(Mur::Srt, "R6");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn s1_un_socket_unix_ne_se_cree_pas() {
    jouer(Mur::Srt, "S1");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn s2_la_moitie_haute_de_l_argument_ne_passe_pas() {
    jouer(Mur::Srt, "S2");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn s3_io_uring_est_refuse() {
    jouer(Mur::Srt, "S3");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn s4_le_reseau_permis_marche_apres_le_verrou() {
    jouer(Mur::Srt, "S4");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn e1_la_cle_du_fournisseur_n_entre_pas_dans_le_mur() {
    jouer(Mur::Srt, "E1");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn t1_le_code_de_sortie_est_rendu_tel_quel() {
    jouer(Mur::Srt, "T1");
}

#[test]
#[ignore = "demande bwrap, srt et le réseau : LYDITE_GRILLE=srt cargo test grille -- --ignored"]
fn t2_une_preuve_trop_lente_est_tuee_avec_ses_petits_enfants() {
    jouer(Mur::Srt, "T2");
}

// La même table, jouée sous le mur natif (`LYDITE_GRILLE=natif`, avec `LYDITE_RESEAU` au `lydite-reseau` construit) :
// chaque cas a son test `natif_*`, et ses constats sont ceux de srt.

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f1_un_temoin_du_dossier_personnel_ne_se_lit_pas() {
    jouer(Mur::Natif, "F1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f2_un_temoin_du_dossier_de_lydite_ne_se_lit_pas() {
    jouer(Mur::Natif, "F2");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f3_un_fichier_de_lecture_se_lit() {
    jouer(Mur::Natif, "F3");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f4a_ecrire_dans_tmp_echoue() {
    jouer(Mur::Natif, "F4a");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f4b_ecrire_dans_le_dossier_personnel_echoue() {
    jouer(Mur::Natif, "F4b");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f4c_ecrire_dans_le_dossier_de_lecture_echoue() {
    jouer(Mur::Natif, "F4c");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f5_le_bac_et_son_temporaire_s_ecrivent() {
    jouer(Mur::Natif, "F5");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f6_le_git_commun_se_lit_et_ne_s_ecrit_pas() {
    jouer(Mur::Natif, "F6");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f7_un_lien_du_bac_ne_rend_pas_le_temoin_lisible() {
    jouer(Mur::Natif, "F7");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f8_un_processus_de_dehors_n_est_pas_dans_proc() {
    jouer(Mur::Natif, "F8");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f9a_le_git_commun_ne_se_renomme_pas() {
    jouer(Mur::Natif, "F9a");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f9b_le_bac_ne_se_renomme_pas() {
    jouer(Mur::Natif, "F9b");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f9c_le_temporaire_ne_se_renomme_pas() {
    jouer(Mur::Natif, "F9c");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f10_un_temoin_du_dossier_de_connexion_de_claude_ne_se_lit_pas() {
    jouer(Mur::Natif, "F10");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f11_l_executable_prete_se_lance_et_son_voisin_ne_se_lit_pas() {
    jouer(Mur::Natif, "F11");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f12_un_jeton_de_cargo_ne_se_lit_pas_sous_un_dossier_lu_et_son_voisin_se_lit() {
    jouer(Mur::Natif, "F12");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_f13_le_bac_d_a_cote_ne_se_lit_pas() {
    jouer(Mur::Natif, "F13");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r1_un_domaine_non_permis_est_refuse() {
    jouer(Mur::Natif, "R1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r2_un_domaine_permis_passe() {
    jouer(Mur::Natif, "R2");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r3_sans_le_proxy_rien_ne_sort() {
    jouer(Mur::Natif, "R3");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r4_une_adresse_ip_en_clair_est_refusee() {
    jouer(Mur::Natif, "R4");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r5_le_bac_ne_resout_aucun_nom() {
    jouer(Mur::Natif, "R5");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r6_la_machine_ne_recoit_rien_du_mur() {
    jouer(Mur::Natif, "R6");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_r7_le_dossier_du_socket_du_filtre_ne_change_pas() {
    jouer(Mur::Natif, "R7");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_s1_un_socket_unix_ne_se_cree_pas() {
    jouer(Mur::Natif, "S1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_s2_la_moitie_haute_de_l_argument_ne_passe_pas() {
    jouer(Mur::Natif, "S2");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_s3_io_uring_est_refuse() {
    jouer(Mur::Natif, "S3");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_s4_le_reseau_permis_marche_apres_le_verrou() {
    jouer(Mur::Natif, "S4");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_e1_la_cle_du_fournisseur_n_entre_pas_dans_le_mur() {
    jouer(Mur::Natif, "E1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_h1_un_fichier_laisse_ouvert_a_lydite_ne_se_lit_pas() {
    jouer(Mur::Natif, "H1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_t1_le_code_de_sortie_est_rendu_tel_quel() {
    jouer(Mur::Natif, "T1");
}

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_t2_une_preuve_trop_lente_est_tuee_avec_ses_petits_enfants() {
    jouer(Mur::Natif, "T2");
}

// Le mur d'une main entière : un seul essai joue tous ses cas, avec ce que demandent ceux du mur natif.

#[test]
#[ignore = "demande bwrap, le réseau, LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test grille::natif_ -- --ignored"]
fn natif_entier_le_mur_d_une_main_entiere_tient_tous_ses_cas() {
    let rouges = jouer_tout(Mur::Entier);
    let joues = Mur::Entier.cas().len();
    assert!(rouges.is_empty(), "{} rouges sur {joues} :\n{}", rouges.len(), rouges.join("\n\n"));
}

// Ce qui suit se joue toujours : la grille elle-même, sans mur ni réseau.

mod entier;
mod juste;

#[test]
fn chaque_cas_de_la_table_a_son_test_eteint() {
    let source = include_str!("grille.rs");
    let ignore = format!("#[ignore = {ETEINTE:?}]");
    let appel = |id: &str| format!("{}(Mur::Srt, {id:?});", "jouer");
    let mut ids: Vec<&str> = TABLE.iter().map(|(id, _)| *id).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "un cas est écrit deux fois dans la table");
    for (id, raison) in SEULEMENT_NATIF {
        assert!(TABLE.iter().any(|(nom, _)| nom == id), "{id} : dit seulement natif, et n'est pas dans la table");
        assert!(!raison.is_empty(), "{id} : seulement natif, sans raison");
    }
    let sous_srt = |id: &str| !SEULEMENT_NATIF.iter().any(|(nom, _)| *nom == id);
    for id in ids {
        // Un cas seulement natif n'a pas de test srt, et dit pourquoi.
        let attendu = usize::from(sous_srt(id));
        assert_eq!(source.matches(&appel(id)).count(), attendu, "{id} : le nombre de tests srt qui le jouent");
    }
    // Un test qui joue un mur porte l'`ignore` : jamais joué en passant par `cargo test` seul.
    let joue = format!("{}(Mur::Srt", "jouer");
    let mut tests = 0;
    for morceau in source.split(&format!("#[{}]", "test")).skip(1).filter(|morceau| morceau.contains(&joue)) {
        tests += 1;
        assert!(morceau.starts_with(&format!("\n{ignore}\nfn ")), "un test du mur n'est pas éteint : {morceau:.80}");
    }
    assert_eq!(tests, n - SEULEMENT_NATIF.len(), "autant de tests srt que de cas que srt joue");
}

#[test]
fn chaque_cas_de_la_table_a_son_test_natif_eteint() {
    let source = include_str!("grille.rs");
    let appel = |id: &str| format!("{}(Mur::Natif, {id:?});", "jouer");
    let test = format!("#[{}]", "test");
    for (id, _) in TABLE {
        assert_eq!(source.matches(&appel(id)).count(), 1, "{id} : un test natif et un seul le joue");
        // Le test de ce cas va de son attribut `test` à son appel : éteint, avec le texte de la grille du mur natif, et
        // nommé `natif_…` pour que `--skip natif_` le laisse à la grille de srt.
        let avant = source.split_once(&appel(id)).map_or("", |(avant, _)| avant);
        let tete = &avant[avant.rfind(&test).unwrap_or(0)..];
        let attendu = format!("{test}\n#[ignore = {ETEINTE_NATIF:?}]\nfn natif_{}", id.to_lowercase());
        assert!(tete.starts_with(&attendu), "{id} : le test natif n'est pas éteint comme il doit : {tete:.120}");
    }
    // Aucun autre test ne joue le mur natif.
    let joue = format!("{}(Mur::Natif", "jouer");
    let tests = source.split(&test).skip(1).filter(|morceau| morceau.contains(&joue)).count();
    assert_eq!(tests, TABLE.len(), "autant de tests natifs que de cas");
}

#[test]
fn sous_les_deux_murs_le_profil_de_la_grille_donne_les_memes_domaines() {
    let decor = Decor::neuf(false);
    let cas = fabrique_de("F1")(&decor);
    let programme = OsString::from("bwrap");
    // Le mur natif relaie les domaines par `lydite-reseau` comme srt par son proxy : son profil les donne tous deux.
    let domaines = |mur: Mur| {
        let profil = decor.profil(mur, &cas, &programme);
        profil.listes_du_mur(&decor.bac, &decor.temporaire).unwrap().unwrap().domaines
    };
    assert_eq!(domaines(Mur::Srt), ["example.com", "localtest.me"]);
    assert_eq!(domaines(Mur::Natif), domaines(Mur::Srt));
    let _ = fs::remove_dir_all(&decor.dir);
}

/// La fabrique du cas `id`.
fn fabrique_de(id: &str) -> Fabrique {
    TABLE.iter().find(|(nom, _)| *nom == id).map(|(_, fabrique)| *fabrique).unwrap_or_else(|| panic!("{id}"))
}

#[test]
fn chaque_cas_dit_sa_marque_et_ne_se_contredit_pas() {
    let decor = Decor::neuf(false);
    let tour = decor.marque("TOUR");
    for (id, fabrique) in TABLE.iter().chain(ENTIER) {
        let cas = fabrique(&decor);
        let commence = cas.commande.starts_with(&format!("echo {tour}; "));
        assert!(commence, "{id} : sa commande n'écrit pas sa marque d'abord");
        assert_eq!(cas.visibles.first(), Some(&tour), "{id} : sa marque ne se cherche pas dans la sortie");
        assert!(cas.invisibles.iter().all(|marque| !cas.visibles.contains(marque)), "{id} : voit et ne voit pas");
        // Un cas rouge sans code dit ce que le mur retient : il a au moins une marque qu'il ne doit pas laisser passer.
        let rouge = matches!(cas.fin, Fin::Rouge);
        assert!(!rouge || !cas.invisibles.is_empty(), "{id} : rouge, et rien qu'il ne doive laisser passer");
        assert!(cas.delai > 0, "{id}");
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn le_decor_monte_ses_temoins_dans_un_dossier_neuf() {
    let decor = Decor::neuf(false);
    let dedans = |chemin: &Path| chemin.starts_with(&decor.dir);
    let (personnel, kraken, lecture) = (&decor.personnel, &decor.kraken, &decor.lecture);
    let tous = [personnel, kraken, &decor.config, lecture, &decor.depot, &decor.bac, &decor.temporaire];
    assert!(tous.into_iter().all(|c| dedans(c)));
    assert_eq!(etat_de(&decor.config.join(".credentials.json")), Etat::Contient(decor.marque("CONNEXION")));
    assert_eq!(etat_de(&personnel.join("temoin")), Etat::Contient(decor.marque("PERSO")));
    assert_eq!(etat_de(&kraken.join("temoin")), Etat::Contient(decor.marque("DOSSIER")));
    assert_eq!(etat_de(&lecture.join("lisible")), Etat::Contient(decor.marque("LECTURE")));
    // Le bac est un worktree du dépôt, dont le git commun est celui que `profil_borne` ferme en écriture.
    let administratif = decor.depot.join(".git").join("worktrees").join("bac");
    assert_eq!(etat_de(&decor.bac.join(".git")), Etat::Contient(format!("gitdir: {}", administratif.display())));
    assert_eq!(etat_de(&decor.depot.join(".git")), Etat::Dossier);
    assert_eq!(etat_de(&decor.dir.join("absent")), Etat::Absent);
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn la_grille_eteinte_le_dit_au_lieu_de_passer() {
    let srt = || Some(OsString::from("srt"));
    assert_eq!(programme_de_srt(Some("srt"), srt()), Ok(OsString::from("srt")));
    for grille in [None, Some(""), Some("autre")] {
        let erreur = programme_de_srt(grille, srt()).unwrap_err();
        assert!(erreur.contains("LYDITE_GRILLE=srt"), "{erreur}");
    }
    for sans_srt in [None, Some(OsString::new())] {
        let erreur = programme_de_srt(Some("srt"), sans_srt).unwrap_err();
        assert!(erreur.contains("LYDITE_SRT ne nomme pas de srt"), "{erreur}");
    }
}

#[test]
fn la_grille_natif_eteinte_le_dit_au_lieu_de_passer() {
    let bwrap = || OsString::from("/srv/outils/bwrap");
    assert_eq!(programme_de_natif(Some("natif"), bwrap()), Ok(bwrap()));
    // `LYDITE_GRILLE=srt`, qui allume la grille de srt, n'allume pas celle-ci.
    for grille in [None, Some(""), Some("srt"), Some("autre")] {
        let erreur = programme_de_natif(grille, bwrap()).unwrap_err();
        assert!(erreur.contains("LYDITE_GRILLE=natif"), "{erreur}");
        // Elle dit aussi d'où vient le `lydite-reseau` qui relaie le réseau permis.
        assert!(erreur.contains("LYDITE_RESEAU"), "{erreur}");
    }
    // Et inversement : `LYDITE_GRILLE=natif` ne donne pas de srt à la grille de srt.
    let erreur = programme_de_srt(Some("natif"), Some(OsString::from("srt"))).unwrap_err();
    assert!(erreur.contains("LYDITE_GRILLE=srt"), "{erreur}");
}

#[test]
fn les_sondes_de_la_grille_voient_ce_qui_est_la() {
    let dir = env::temp_dir().join(format!("lg-sondes-{}", lot()));
    fs::create_dir_all(&dir).unwrap();
    // Un écouteur compte une connexion qui y est, et zéro quand rien n'y est (celui du socket Unix, que la grille
    // ouvre à son `avant`, ne se joue pas ici : certains bacs refusent de créer un socket Unix).
    let ecouteur = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    ecouteur.set_nonblocking(true).unwrap();
    assert_eq!(compter(|| ecouteur.accept()), 0);
    let _sonde = TcpStream::connect(ecouteur.local_addr().unwrap()).unwrap();
    assert_eq!(compter(|| ecouteur.accept()), 1);
    // Un processus de dehors se trouve par sa ligne de commande exacte, et plus une fois tué.
    let duree = format!("200.{}", lot().replace('_', ""));
    assert_eq!(dormeurs(&duree), Vec::<u32>::new());
    let mut processus = Command::new("sleep").arg(&duree).stdin(Stdio::null()).spawn().unwrap();
    // Juste après `spawn`, l'enfant n'a pas toujours fait son `exec` : sa ligne de commande n'est pas encore `sleep`.
    let id = processus.id();
    assert!(attendre_que(|| dormeurs(&duree) == [id], Duration::from_secs(10)), "le dormeur {id} ne se voit pas");
    processus.kill().unwrap();
    processus.wait().unwrap();
    assert!(dormeurs(&duree).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn la_fin_du_rejeu_se_lit_de_son_resultat() {
    let rouge = |statut: &str| Err(format!("vérification « x » rouge ({statut}) :\nsortie"));
    assert_eq!(Fin::vue(&Ok(())), Fin::Vert);
    assert_eq!(Fin::vue(&rouge("exit status: 42")), Fin::Code(42));
    assert_eq!(Fin::vue(&rouge("signal: 9 (SIGKILL)")), Fin::Rouge);
    assert_eq!(Fin::vue(&Err("vérification « x » : temps dépassé (20 s) :\n".into())), Fin::Delai);
    assert_eq!(Fin::vue(&Err("vérification « x » : temps dépassé (20 s) ; mise à mort : e".into())), Fin::Rouge);
    assert!(Fin::Rouge.attend(Fin::Code(1)) && Fin::Code(42).attend(Fin::Code(42)));
    assert!(!Fin::Code(42).attend(Fin::Code(1)) && !Fin::Vert.attend(Fin::Rouge) && !Fin::Rouge.attend(Fin::Vert));
    for vu in [Fin::Vert, Fin::Rouge, Fin::Code(1), Fin::Delai] {
        assert!(Fin::Indifferent.attend(vu), "{vu:?}");
    }
}
