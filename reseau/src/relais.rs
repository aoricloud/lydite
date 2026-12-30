//! Le relais : dans le bac, il ouvre une écoute TCP puis lance la commande ; chaque connexion va au socket Unix.
//!
//! La cible est épinglée avant la commande : le dossier du socket s'ouvre une fois, et chaque connexion passe par ce
//! descripteur, jamais par le chemin d'origine. Ce que la commande ferait de ce chemin ne change donc rien.
//!
//! Au-delà de `connexions::MAX` connexions à la fois, celle de trop est fermée, et le relais l'écrit sur son erreur
//! standard, donc dans la sortie de la preuve : la première fois, puis, à la fin de la commande, leur nombre. De cette
//! sortie, Lydite ne garde que la fin. Le journal du filtre ne les voit pas : elles n'y arrivent jamais.

use std::io::{self, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use crate::connexions::{self, Garde, Plafond};

#[cfg(unix)]
use crate::flux::tunnel;
use crate::flux::{BORNES, Bornes};

#[cfg(unix)]
use std::ffi::OsString;
#[cfg(unix)]
use std::fs::File;
#[cfg(unix)]
use std::path::PathBuf;

/// Les bornes du tunnel du relais : une minute de plus que le filtre pour l'inactivité. Le filtre, de l'autre côté du
/// socket, coupe donc toujours le premier, et l'écrit à son journal.
pub const BORNES_DU_RELAIS: Bornes =
    Bornes { ecriture: BORNES.ecriture, inactivite: BORNES.inactivite.saturating_add(Duration::from_secs(60)) };

/// La cible du relais, fixée au départ. Sous Unix : le dossier du socket, ouvert pour toute la vie du relais, et le
/// nom du socket dedans.
#[cfg(unix)]
struct Cible {
    dossier: File,
    nom: OsString,
}

#[cfg(not(unix))]
struct Cible;

/// Les connexions Unix ne tiennent pas plus de 107 octets de chemin.
#[cfg(unix)]
const CHEMIN_MAX: usize = 107;

#[cfg(unix)]
fn epingler(vers: &Path) -> io::Result<Cible> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    let refus = |texte: String| io::Error::new(io::ErrorKind::InvalidInput, texte);
    let nom = vers
        .file_name()
        .ok_or_else(|| refus(format!("relay target {} has no socket name", vers.display())))?
        .to_os_string();
    let dossier = match vers.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    // Sans suivre de lien : un dossier qui est un lien est refusé.
    let avant = std::fs::symlink_metadata(dossier)?;
    if avant.file_type().is_symlink() {
        return Err(refus(format!("relay target directory {} is a symbolic link", dossier.display())));
    }
    if !avant.is_dir() {
        return Err(refus(format!("relay target directory {} is not a directory", dossier.display())));
    }
    let ouvert = File::open(dossier)?;
    // Le dossier ouvert est celui qu'on a regardé : un remplacement entre les deux ne passe pas.
    let vu = ouvert.metadata()?;
    if (vu.dev(), vu.ino()) != (avant.dev(), avant.ino()) {
        return Err(refus(format!("relay target directory {} changed while it was opened", dossier.display())));
    }
    let cible = Cible { dossier: ouvert, nom };
    let chemin = cible.chemin();
    if chemin.as_os_str().len() > CHEMIN_MAX {
        return Err(refus(format!("relay target {} is too long for a Unix socket", vers.display())));
    }
    // L'entrée se regarde par le descripteur, sans suivre de lien : ni lien, ni fichier, ni rien.
    let entree = std::fs::symlink_metadata(&chemin)
        .map_err(|e| refus(format!("relay target {} cannot be read: {e}", vers.display())))?;
    if !entree.file_type().is_socket() {
        return Err(refus(format!("relay target {} is not a Unix socket", vers.display())));
    }
    Ok(cible)
}

#[cfg(not(unix))]
fn epingler(_vers: &Path) -> io::Result<Cible> {
    Ok(Cible)
}

#[cfg(unix)]
impl Cible {
    /// Le chemin de connexion : par le descripteur du dossier, jamais par le chemin d'origine.
    fn chemin(&self) -> PathBuf {
        use std::os::unix::io::AsRawFd;
        Path::new("/proc/self/fd").join(self.dossier.as_raw_fd().to_string()).join(&self.nom)
    }
}

/// Ouvre l'écoute TCP, puis lance la commande. Rend le code de sortie de la commande. `ecoute` est une adresse de la
/// boucle locale et un port : elle se juge avant tout, donc aucune écoute ne s'ouvre jamais ailleurs. La cible `vers`
/// est épinglée ensuite : si elle ne convient pas, rien ne s'ouvre et la commande ne part pas.
pub fn relais<F>(ecoute: &str, vers: &Path, lancer: F) -> io::Result<i32>
where
    F: FnOnce() -> io::Result<i32>,
{
    let locale = ecoute.parse::<SocketAddr>().ok().filter(|adresse| adresse.ip().is_loopback());
    let Some(adresse) = locale else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "relay listen address must be loopback"));
    };
    let cible = epingler(vers)?;
    relais_epingle(TcpListener::bind(adresse)?, cible, lancer)
}

/// Même chose avec une écoute déjà ouverte : la cible s'épingle ici, après l'écoute, puis tout passe à
/// `relais_epingle`, comme dans `relais`. C'est le point testable de l'ordre « écoute avant la commande ».
pub fn relais_sur<F>(listener: TcpListener, vers: &Path, lancer: F) -> io::Result<i32>
where
    F: FnOnce() -> io::Result<i32>,
{
    relais_epingle(listener, epingler(vers)?, lancer)
}

fn relais_epingle<F>(listener: TcpListener, cible: Cible, lancer: F) -> io::Result<i32>
where
    F: FnOnce() -> io::Result<i32>,
{
    let cible = Arc::new(cible);
    let refusees = Arc::new(AtomicUsize::new(0));
    let compte = Arc::clone(&refusees);
    let _ecoute = thread::spawn(move || {
        let plafond = Plafond::nouveau(connexions::MAX);
        for client in listener.incoming() {
            let client = match client {
                Ok(client) => client,
                Err(erreur)
                    if matches!(
                        erreur.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted | io::ErrorKind::ConnectionReset
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    // Erreur passagère (descripteurs épuisés) : ne pas boucler à vide.
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
            };
            let Some(garde) = prendre_ou_dire(&plafond, &compte, &mut io::stderr()) else {
                continue;
            };
            let cible = Arc::clone(&cible);
            let _ = thread::Builder::new().spawn(move || {
                let _garde = garde;
                let _ = relayer(client, &cible);
            });
        }
    });
    let code = lancer();
    dire_le_compte(&refusees, connexions::MAX, &mut io::stderr());
    code
}

/// Une place de `plafond`, ou `None` pour la connexion de trop, que `refusees` compte. La première s'écrit sur `sortie`
/// ; les suivantes se taisent, pour que la sortie d'une preuve garde sa propre erreur.
pub fn prendre_ou_dire(plafond: &Plafond, refusees: &AtomicUsize, sortie: &mut impl Write) -> Option<Garde> {
    let place = plafond.prendre();
    if place.is_none() && refusees.fetch_add(1, Ordering::SeqCst) == 0 {
        let _ = writeln!(
            sortie,
            "lydite-reseau: a network connection was closed: {} are already open, the most this wall allows at once",
            plafond.max()
        );
    }
    place
}

/// Le nombre de connexions de trop, écrit sur `sortie` quand la commande a fini ; rien s'il n'y en a pas eu.
pub fn dire_le_compte(refusees: &AtomicUsize, max: usize, sortie: &mut impl Write) {
    let nombre = refusees.load(Ordering::SeqCst);
    if nombre > 0 {
        let _ = writeln!(sortie, "lydite-reseau: network connections closed because {max} were already open: {nombre}");
    }
}

#[cfg(unix)]
fn relayer(client: TcpStream, cible: &Cible) -> io::Result<()> {
    let amont = std::os::unix::net::UnixStream::connect(cible.chemin())?;
    tunnel(client, amont, BORNES_DU_RELAIS)
}

#[cfg(not(unix))]
fn relayer(_client: TcpStream, _cible: &Cible) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Unix sockets are not supported on this platform"))
}
