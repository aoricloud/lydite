//! Le serveur du filtre : lit une requête HTTP/1.1, décide, puis relaie ou refuse.

use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::adresses::normaliser_hote;
use crate::decision::{Refus, Verdict, decider};
use crate::flux::{BORNES, Bornes, Flux, est_muette, tunnel};
use crate::journal::Journal;

/// La taille maximale de l'en-tête lu, terminaison comprise.
const ENTETE_MAX: usize = 8 * 1024;
/// Le délai de lecture de l'en-tête, et de connexion sortante vers une adresse.
pub const DELAI: Duration = Duration::from_secs(5);
/// Le délai de la résolution d'un nom : le double des 5 secondes que le résolveur de la machine donne d'habitude à un
/// serveur de noms, pour qu'une réponse perdue se redemande une fois.
pub const DELAI_RESOLUTION: Duration = Duration::from_secs(10);
/// Le délai de connexion d'un nom, toutes ses adresses comprises : trois adresses y ont chacune `DELAI`, le temps d'une
/// seule jusqu'ici ; au-delà de trois, elles se partagent ce temps, pour que la dernière s'essaie aussi.
pub const DELAI_CONNEXION: Duration = Duration::from_secs(15);

/// Le résolveur injecté : un nom → ses adresses. Les tests n'appellent jamais le DNS.
pub type Resolveur = dyn Fn(&str) -> io::Result<Vec<IpAddr>> + Send + Sync;

/// La liste et le résolveur, séparés des sockets.
pub struct Decideur {
    domaines: Vec<String>,
    resoudre: Arc<Resolveur>,
}

impl Decideur {
    /// Normalise la liste une fois ; un nom mal formé est une erreur de démarrage.
    pub fn nouveau(domaines: Vec<String>, resoudre: Box<Resolveur>) -> io::Result<Self> {
        let mut normalises = Vec::with_capacity(domaines.len());
        for domaine in domaines {
            let Some(domaine) = normaliser_hote(&domaine) else {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("invalid domain: {domaine}")));
            };
            normalises.push(domaine);
        }
        Ok(Self { domaines: normalises, resoudre: resoudre.into() })
    }

    /// Décide pour un hôte, en résolvant les noms. L'IP écrite en clair est permise si elle est listée, sans DNS.
    pub fn decider(&self, hote: &str) -> Verdict {
        let Some(hote) = normaliser_hote(hote) else {
            return Verdict::Refuse(Refus::HoteInvalide);
        };
        // Ce contrôle double celui de `decider` : il évite d'appeler le résolveur pour un nom hors liste.
        if !self.domaines.iter().any(|domaine| domaine == &hote) {
            return Verdict::Refuse(Refus::HorsListe);
        }
        if hote.parse::<IpAddr>().is_ok() {
            return decider(&self.domaines, &hote, &[]);
        }
        // Aucun hôte ne porte un nom en `.invalid` (RFC 2606). Il ne se cherche pas : un résolveur qui répond à tout
        // nom le mènerait quelque part.
        if hote.rsplit('.').next() == Some("invalid") {
            return Verdict::Refuse(Refus::ResolutionImpossible);
        }
        match self.resoudre_a_temps(&hote) {
            Ok(adresses) => decider(&self.domaines, &hote, &adresses),
            Err(_) => Verdict::Refuse(Refus::ResolutionImpossible),
        }
    }

    /// Les adresses de `hote`, ou une erreur passé `DELAI_RESOLUTION` : la place du plafond se rend alors, sans
    /// attendre le résolveur.
    // raccourci : le fil du résolveur en retard finit seul, quand le système renonce ; monter avec un résolveur qui
    // s'interrompt si ces fils s'accumulent
    fn resoudre_a_temps(&self, hote: &str) -> io::Result<Vec<IpAddr>> {
        let (envoi, reponse) = mpsc::channel();
        let (resoudre, hote) = (Arc::clone(&self.resoudre), hote.to_string());
        thread::Builder::new().spawn(move || {
            let _ = envoi.send(resoudre(&hote));
        })?;
        reponse.recv_timeout(DELAI_RESOLUTION).unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
    }
}

enum ErreurEntete {
    TropLong,
    Delai,
    Incomplet,
    Io,
}

enum Requete {
    Connect { hote: String, port: u16 },
    Absolue { methode: String, version: String, hote: String, port: u16, chemin: String, entetes: Vec<String> },
}

/// Sert une connexion : lit l'en-tête, décide, répond ou relaie. Générique sur le flux pour être testé sur TCP.
pub fn servir<S: Flux>(client: S, decideur: &Decideur, journal: &Journal, delai: Duration) -> io::Result<()> {
    servir_sous(client, decideur, journal, delai, BORNES)
}

/// [`servir`], avec ces bornes pour le tunnel d'une connexion permise. Celle d'écriture vaut dès le début, des deux
/// côtés : une réponse ou une requête qui reste bloquée avant le tunnel échoue aussi.
pub fn servir_sous<S: Flux>(
    mut client: S,
    decideur: &Decideur,
    journal: &Journal,
    delai: Duration,
    bornes: Bornes,
) -> io::Result<()> {
    client.delai_ecriture(bornes.ecriture)?;
    let lu = lire_entete(&mut client, delai);
    let _ = client.delai_lecture(None);
    let (entete, reste) = match lu {
        Ok(entete) => entete,
        Err(erreur) => {
            let raison = match erreur {
                ErreurEntete::TropLong => "entete-trop-long",
                ErreurEntete::Delai => "delai",
                ErreurEntete::Incomplet | ErreurEntete::Io => "requete-invalide",
            };
            journal_erreur(journal, raison);
            return repondre(&mut client, 400);
        }
    };
    let requete = match analyser(&entete) {
        Ok(requete) => requete,
        Err(_) => {
            journal_erreur(journal, "requete-invalide");
            return repondre(&mut client, 400);
        }
    };
    match requete {
        Requete::Connect { hote, port } => {
            let verdict = decideur.decider(&hote);
            journaliser(journal, &verdict, &hote, port);
            match verdict {
                Verdict::Refuse(refus) => repondre_refus(&mut client, refus),
                Verdict::Permis { adresses } => match connecter(&adresses, port, bornes.ecriture) {
                    Ok(mut amont) => {
                        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
                        client.flush()?;
                        if !reste.is_empty() {
                            amont.write_all(&reste)?;
                            amont.flush()?;
                        }
                        relayer(client, amont, bornes, journal, &hote, port)
                    }
                    Err(_) => {
                        journal_echec(journal, &hote, port);
                        repondre(&mut client, 502)
                    }
                },
            }
        }
        Requete::Absolue { methode, version, hote, port, chemin, entetes } => {
            let verdict = decideur.decider(&hote);
            journaliser(journal, &verdict, &hote, port);
            match verdict {
                Verdict::Refuse(refus) => repondre_refus(&mut client, refus),
                Verdict::Permis { adresses } => match connecter(&adresses, port, bornes.ecriture) {
                    Ok(mut amont) => {
                        let ipv6 = hote.parse::<IpAddr>().is_ok_and(|adresse| adresse.is_ipv6());
                        let hote_entete = if ipv6 { format!("[{hote}]") } else { hote.clone() };
                        let hote_entete = if port == 80 { hote_entete } else { format!("{hote_entete}:{port}") };
                        let mut requete =
                            format!("{methode} {chemin} {version}\r\nHost: {hote_entete}\r\nConnection: close\r\n");
                        for ligne in entetes {
                            requete.push_str(&ligne);
                            requete.push_str("\r\n");
                        }
                        requete.push_str("\r\n");
                        amont.write_all(requete.as_bytes())?;
                        amont.flush()?;
                        if !reste.is_empty() {
                            amont.write_all(&reste)?;
                            amont.flush()?;
                        }
                        relayer(client, amont, bornes, journal, &hote, port)
                    }
                    Err(_) => {
                        journal_echec(journal, &hote, port);
                        repondre(&mut client, 502)
                    }
                },
            }
        }
    }
}

/// Le tunnel d'une connexion permise. Coupé parce que plus rien ne passait, il l'écrit au journal.
fn relayer<S: Flux>(
    client: S,
    amont: TcpStream,
    bornes: Bornes,
    journal: &Journal,
    hote: &str,
    port: u16,
) -> io::Result<()> {
    let fini = tunnel(client, amont, bornes);
    if fini.as_ref().is_err_and(est_muette) {
        journal.noter(&format!("coupe {} {port} muette", hote_journal(hote)));
    }
    fini
}

/// Joint la première de ces adresses, toutes vérifiées, qui répond : chacune à son tour, `DELAI` chacune au plus, et
/// `DELAI_CONNEXION` en tout, dont ce qui reste se partage entre celles qui restent. Une écriture bloquée pendant
/// `ecriture` y échoue. L'erreur rendue est celle de la dernière essayée.
fn connecter(adresses: &[IpAddr], port: u16, ecriture: Duration) -> io::Result<TcpStream> {
    let debut = Instant::now();
    let mut echec = io::ErrorKind::TimedOut.into();
    for (adresse, restantes) in adresses.iter().zip((1..=adresses.len() as u32).rev()) {
        let part = DELAI_CONNEXION.saturating_sub(debut.elapsed()) / restantes;
        if part.is_zero() {
            break;
        }
        match TcpStream::connect_timeout(&SocketAddr::new(*adresse, port), part.min(DELAI)) {
            Ok(amont) => {
                amont.delai_ecriture(ecriture)?;
                return Ok(amont);
            }
            Err(erreur) => echec = erreur,
        }
    }
    Err(echec)
}

fn lire_entete<S: Flux>(client: &mut S, delai: Duration) -> Result<(Vec<u8>, Vec<u8>), ErreurEntete> {
    let mut tampon = Vec::new();
    let mut morceau = [0u8; 1024];
    let debut = Instant::now();
    loop {
        // La fin d'en-tête est cherchée avant la borne : un corps déjà lu ne fait pas refuser un en-tête valide.
        if let Some(fin) = position_fin(&tampon) {
            if fin > ENTETE_MAX {
                return Err(ErreurEntete::TropLong);
            }
            let reste = tampon.split_off(fin);
            let entete = tampon[..tampon.len() - 4].to_vec();
            return Ok((entete, reste));
        }
        if tampon.len() >= ENTETE_MAX {
            return Err(ErreurEntete::TropLong);
        }
        let restant = delai.saturating_sub(debut.elapsed());
        if restant.is_zero() {
            return Err(ErreurEntete::Delai);
        }
        let _ = client.delai_lecture(Some(restant));
        let n = client.read(&mut morceau).map_err(|erreur| match erreur.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => ErreurEntete::Delai,
            _ => ErreurEntete::Io,
        })?;
        if n == 0 {
            return Err(ErreurEntete::Incomplet);
        }
        tampon.extend_from_slice(&morceau[..n]);
    }
}

fn position_fin(tampon: &[u8]) -> Option<usize> {
    tampon.windows(4).position(|fenetre| fenetre == b"\r\n\r\n").map(|position| position + 4)
}

fn analyser(entete: &[u8]) -> Result<Requete, Refus> {
    controler_octets(entete)?;
    let texte = std::str::from_utf8(entete).map_err(|_| Refus::HoteInvalide)?;
    let mut lignes = texte.split("\r\n");
    let premiere = lignes.next().ok_or(Refus::HoteInvalide)?;
    let mut morceaux = premiere.split(' ');
    let methode = morceaux.next().unwrap_or_default();
    let cible = morceaux.next().unwrap_or_default();
    let version = morceaux.next().unwrap_or_default();
    if methode.is_empty() || cible.is_empty() || (version != "HTTP/1.1" && version != "HTTP/1.0") {
        return Err(Refus::HoteInvalide);
    }
    if morceaux.next().is_some() {
        return Err(Refus::HoteInvalide);
    }
    let entetes = entetes(lignes)?;
    if methode.eq_ignore_ascii_case("CONNECT") {
        let (hote, port) = autorite(cible, true).ok_or(Refus::HoteInvalide)?;
        Ok(Requete::Connect { hote, port })
    } else {
        let (hote, port, chemin) = absolue(cible).ok_or(Refus::HoteInvalide)?;
        Ok(Requete::Absolue { methode: methode.to_string(), version: version.to_string(), hote, port, chemin, entetes })
    }
}

/// Refuse tout octet de contrôle hors des `\r\n` de séparation ; la tabulation reste permise, comme dans une valeur.
fn controler_octets(entete: &[u8]) -> Result<(), Refus> {
    let mut i = 0;
    while i < entete.len() {
        match entete[i] {
            b'\r' => {
                if entete.get(i + 1) != Some(&b'\n') {
                    return Err(Refus::HoteInvalide);
                }
                i += 2;
            }
            b'\n' => return Err(Refus::HoteInvalide),
            b'\t' => i += 1,
            octet if octet < 0x20 || octet == 0x7f => return Err(Refus::HoteInvalide),
            _ => i += 1,
        }
    }
    Ok(())
}

fn entetes<'a>(lignes: impl Iterator<Item = &'a str>) -> Result<Vec<String>, Refus> {
    let mut gardees = Vec::new();
    for ligne in lignes {
        if ligne.is_empty() {
            continue;
        }
        let Some((nom, _)) = ligne.split_once(':') else {
            return Err(Refus::HoteInvalide);
        };
        // Un nom d'en-tête est un jeton sans blanc : `Host : x` ou une ligne qui commence par un blanc est refusé.
        if nom.is_empty()
            || !nom.bytes().all(|octet| octet.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&octet))
        {
            return Err(Refus::HoteInvalide);
        }
        // Le proxy réécrit ces trois en-têtes (dont `Host`) : les garder les ferait doublonner.
        if nom.eq_ignore_ascii_case("Host")
            || nom.eq_ignore_ascii_case("Connection")
            || nom.eq_ignore_ascii_case("Proxy-Connection")
        {
            continue;
        }
        gardees.push(ligne.to_string());
    }
    Ok(gardees)
}

fn autorite(cible: &str, port_requis: bool) -> Option<(String, u16)> {
    if let Some(reste) = cible.strip_prefix('[') {
        let fin = reste.find(']')?;
        let hote = &reste[..fin];
        let apres = &reste[fin + 1..];
        let port = if apres.is_empty() {
            if port_requis {
                return None;
            }
            80
        } else {
            apres.strip_prefix(':')?.parse().ok()?
        };
        if port == 0 || hote.is_empty() {
            return None;
        }
        return Some((hote.to_string(), port));
    }
    match cible.rsplit_once(':') {
        Some((hote, port)) => {
            if hote.is_empty() || hote.contains(':') {
                return None;
            }
            let port = port.parse().ok()?;
            (port != 0).then(|| (hote.to_string(), port))
        }
        None => {
            if port_requis || cible.is_empty() {
                None
            } else {
                Some((cible.to_string(), 80))
            }
        }
    }
}

fn absolue(cible: &str) -> Option<(String, u16, String)> {
    if !cible.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://")) {
        return None;
    }
    let reste = &cible[7..];
    let fin = reste.find(['/', '?', '#']).unwrap_or(reste.len());
    let morceau = &reste[..fin];
    let suite = &reste[fin..];
    let (hote, port) = autorite(morceau, false)?;
    let chemin = match suite.split('#').next().unwrap_or_default() {
        "" => "/".to_string(),
        chemin if chemin.starts_with('/') => chemin.to_string(),
        chemin => format!("/{chemin}"),
    };
    Some((hote, port, chemin))
}

fn journaliser(journal: &Journal, verdict: &Verdict, hote: &str, port: u16) {
    // Jamais les octets bruts du client : un LF dans l'hôte fabriquerait une seconde ligne de journal.
    let hote = hote_journal(hote);
    match verdict {
        Verdict::Permis { adresses } => {
            // Toutes les adresses que le filtre peut joindre, dans l'ordre où il les essaie.
            let adresses = adresses.iter().map(IpAddr::to_string).collect::<Vec<_>>().join(",");
            journal.noter(&format!("permis {hote} {port} {adresses} liste"));
        }
        Verdict::Refuse(refus) => journal.noter(&format!("refuse {hote} {port} {}", nom_refus(*refus))),
    }
}

fn journal_erreur(journal: &Journal, raison: &str) {
    journal.noter(&format!("refuse - - {raison}"));
}

fn journal_echec(journal: &Journal, hote: &str, port: u16) {
    let hote = hote_journal(hote);
    journal.noter(&format!("echec {hote} {port} injoignable"));
}

fn hote_journal(hote: &str) -> String {
    normaliser_hote(hote).unwrap_or_else(|| "-".to_string())
}

fn nom_refus(refus: Refus) -> &'static str {
    match refus {
        Refus::HoteInvalide => "hote-invalide",
        Refus::HorsListe => "hors-liste",
        Refus::AdresseRefusee => "adresse-refusee",
        Refus::ResolutionImpossible => "resolution-impossible",
    }
}

fn repondre_refus<S: Write>(client: &mut S, refus: Refus) -> io::Result<()> {
    let (code, entete, corps) = match refus {
        Refus::HorsListe => {
            ("403 Forbidden", "X-Proxy-Error: blocked-by-allowlist\r\n", "Connection blocked by network allowlist")
        }
        Refus::AdresseRefusee => (
            "403 Forbidden",
            "X-Proxy-Error: blocked-by-resolved-address\r\n",
            "Connection blocked by resolved address",
        ),
        Refus::HoteInvalide => ("400 Bad Request", "", "Bad Request"),
        Refus::ResolutionImpossible => ("502 Bad Gateway", "", "Bad Gateway"),
    };
    let reponse = format!("HTTP/1.1 {code}\r\nContent-Type: text/plain\r\n{entete}\r\n{corps}");
    client.write_all(reponse.as_bytes())?;
    client.flush()
}

fn repondre<S: Flux>(client: &mut S, code: u16) -> io::Result<()> {
    let (code, corps) = match code {
        400 => ("400 Bad Request", "Bad Request"),
        _ => ("502 Bad Gateway", "Bad Gateway"),
    };
    let reponse = format!("HTTP/1.1 {code}\r\nContent-Type: text/plain\r\n\r\n{corps}");
    client.write_all(reponse.as_bytes())?;
    client.flush()?;
    // Ferme l'écriture, puis lit et jette une courte suite : le noyau ne coupe pas la réponse par un RST.
    client.fin_ecriture();
    let _ = client.delai_lecture(Some(Duration::from_millis(50)));
    let mut tampon = [0u8; 512];
    for _ in 0..4 {
        match client.read(&mut tampon) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    #[test]
    fn la_connexion_sortante_a_sa_borne_d_ecriture_des_qu_elle_est_jointe() {
        let serveur = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = serveur.local_addr().unwrap().port();
        let borne = Duration::from_secs(7);
        let amont = connecter(&[Ipv4Addr::LOCALHOST.into()], port, borne).unwrap();
        assert_eq!(amont.write_timeout().unwrap(), Some(borne));
    }
}
