//! Une connexion où plus rien ne passe se ferme, et rend sa place ; une connexion où un seul sens parle ne se ferme
//! pas. La connexion de trop se dit. Les bornes des essais sont courtes ; les vraies sont `flux::BORNES` et, pour le
//! relais, `relais::BORNES_DU_RELAIS`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lydite_reseau::connexions::{self, Plafond};
use lydite_reseau::flux::{BORNE_ECRITURE, BORNE_INACTIVITE, est_muette};
use lydite_reseau::proxy::servir_sous;
use lydite_reseau::relais::{BORNES_DU_RELAIS, dire_le_compte, prendre_ou_dire};
use lydite_reseau::{BORNES, Bornes, DELAI, Decideur, Flux, Journal, tunnel};

/// La borne d'inactivité des essais, et l'écart entre deux octets d'un sens qui parle : huit fois moins, pour qu'une
/// machine chargée ne fasse pas taire celui qui parle.
const BORNE: Duration = Duration::from_secs(2);
const PAS: Duration = Duration::from_millis(250);
/// Ce qu'une machine chargée peut mettre de plus que la borne à couper.
const MARGE: Duration = Duration::from_secs(5);
/// Un garde-fou, non une attente : la fin arrive dès que le tunnel rend la main.
const GARDE_FOU: Duration = Duration::from_secs(30);

/// Une paire TCP locale : le pair, et le côté que le tunnel tient.
fn paire() -> (TcpStream, TcpStream) {
    let ecoute = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let pair = TcpStream::connect(ecoute.local_addr().unwrap()).unwrap();
    let (tenu, _) = ecoute.accept().unwrap();
    pair.set_read_timeout(Some(GARDE_FOU)).unwrap();
    (pair, tenu)
}

/// Un tunnel lancé entre un client et un amont : les deux pairs, et la fin du tunnel, avec le temps qu'il a tenu.
fn tunnel_lance() -> (TcpStream, TcpStream, Receiver<(io::Result<()>, Duration)>) {
    let (client, client_tenu) = paire();
    let (amont, amont_tenu) = paire();
    let (envoi, fin) = mpsc::channel();
    thread::spawn(move || {
        let debut = Instant::now();
        let rendu = tunnel(client_tenu, amont_tenu, Bornes { inactivite: BORNE, ..BORNES });
        let _ = envoi.send((rendu, debut.elapsed()));
    });
    (client, amont, fin)
}

/// Le tunnel s'est coupé parce que plus rien ne passait, au bout de `tenu`, ni avant ni bien après.
fn coupe_apres(fin: &Receiver<(io::Result<()>, Duration)>, tenu: Duration) {
    let (rendu, duree) = fin.recv_timeout(GARDE_FOU).expect("le tunnel ne rend pas la main");
    let erreur = rendu.unwrap_err();
    assert!(erreur.kind() == ErrorKind::TimedOut && est_muette(&erreur), "{erreur:?}");
    assert!((tenu..tenu + MARGE).contains(&duree), "coupé après {duree:?}, au lieu de {tenu:?}");
}

#[test]
fn une_connexion_ou_personne_ne_parle_se_ferme_des_deux_cotes() {
    let (mut client, mut amont, fin) = tunnel_lance();
    coupe_apres(&fin, BORNE);
    let mut tampon = [0u8; 1];
    assert_eq!(client.read(&mut tampon).unwrap(), 0, "le client ne voit pas la fin");
    assert_eq!(amont.read(&mut tampon).unwrap(), 0, "l'amont ne voit pas la fin");
}

/// `parle` envoie un octet par pas pendant deux bornes et demie, `ecoute` les reçoit tous et ne dit rien : le tunnel
/// tient. Puis plus personne ne parle, et il se ferme.
fn un_seul_sens_parle(mut parle: TcpStream, mut ecoute: TcpStream, fin: &Receiver<(io::Result<()>, Duration)>) {
    let octets = (BORNE * 5 / 2).as_millis() / PAS.as_millis();
    for rang in 0..octets {
        parle.write_all(&[rang as u8]).unwrap_or_else(|e| panic!("coupé au {rang}e octet : {e}"));
        let mut recu = [0u8; 1];
        ecoute.read_exact(&mut recu).unwrap_or_else(|e| panic!("le {rang}e octet n'arrive pas : {e}"));
        assert_eq!(recu[0], rang as u8);
        thread::sleep(PAS);
    }
    assert!(fin.try_recv().is_err(), "le tunnel s'est fermé alors qu'un sens parlait");
    coupe_apres(fin, BORNE * 3);
}

#[test]
fn un_long_telechargement_ne_se_coupe_pas_parce_que_le_client_se_tait() {
    let (client, amont, fin) = tunnel_lance();
    un_seul_sens_parle(amont, client, &fin);
}

#[test]
fn un_long_envoi_ne_se_coupe_pas_parce_que_le_serveur_se_tait() {
    let (client, amont, fin) = tunnel_lance();
    un_seul_sens_parle(client, amont, &fin);
}

#[test]
fn une_connexion_a_demi_fermee_dont_le_pair_se_tait_se_ferme() {
    let (client, mut amont, fin) = tunnel_lance();
    client.shutdown(Shutdown::Write).unwrap();
    let mut tampon = [0u8; 1];
    assert_eq!(amont.read(&mut tampon).unwrap(), 0, "l'amont voit la fin de l'aller");
    // Il ne répond pas, et ne ferme pas.
    coupe_apres(&fin, BORNE);
}

#[test]
fn une_connexion_dont_le_serveur_a_fini_et_dont_le_client_se_tait_se_ferme() {
    let (mut client, amont, fin) = tunnel_lance();
    amont.shutdown(Shutdown::Write).unwrap();
    let mut tampon = [0u8; 1];
    assert_eq!(client.read(&mut tampon).unwrap(), 0, "le client voit la fin du retour");
    // Il n'envoie plus rien, et ne ferme pas : seule sa propre borne de lecture rend la place.
    coupe_apres(&fin, BORNE);
}

/// Les tunnels réels ont un bout Unix : la borne y vaut aussi, de chaque côté.
#[cfg(unix)]
#[test]
#[ignore = "requires Unix socket creation; run `cargo test -- --ignored` on a machine that allows it"]
fn la_borne_vaut_aussi_pour_un_bout_unix() {
    use std::os::unix::net::UnixStream;
    for demi_fermee in [false, true] {
        let (client, client_tenu) = UnixStream::pair().unwrap();
        let (amont, amont_tenu) = paire();
        if demi_fermee {
            amont.shutdown(Shutdown::Write).unwrap();
        }
        let (envoi, fin) = mpsc::channel();
        thread::spawn(move || {
            let debut = Instant::now();
            let rendu = tunnel(client_tenu, amont_tenu, Bornes { inactivite: BORNE, ..BORNES });
            let _ = envoi.send((rendu, debut.elapsed()));
        });
        coupe_apres(&fin, BORNE);
        drop((client, amont));
    }
}

/// Un client écrit d'avance : ses lectures rendent ces morceaux, puis, s'il a une panne, cette erreur, puis la fin. Il
/// note, dans l'ordre, les délais d'écriture qu'on lui règle et ce qu'on lui écrit.
#[derive(Clone)]
struct Scenario {
    lectures: Arc<Mutex<Vec<io::Result<Vec<u8>>>>>,
    gestes: Arc<Mutex<Vec<String>>>,
}

impl Scenario {
    fn nouveau(requete: &str, panne: Option<ErrorKind>) -> Self {
        let lectures = panne.map(|genre| Err(genre.into())).into_iter().chain([Ok(requete.as_bytes().to_vec())]);
        Self { lectures: Arc::new(Mutex::new(lectures.collect())), gestes: Arc::default() }
    }
}

impl Read for Scenario {
    fn read(&mut self, tampon: &mut [u8]) -> io::Result<usize> {
        let lu = self.lectures.lock().unwrap().pop().unwrap_or(Ok(Vec::new()))?;
        tampon[..lu.len()].copy_from_slice(&lu);
        Ok(lu.len())
    }
}

impl Write for Scenario {
    fn write(&mut self, octets: &[u8]) -> io::Result<usize> {
        self.gestes.lock().unwrap().push("écrit".into());
        Ok(octets.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Flux for Scenario {
    fn clone_flux(&self) -> io::Result<Self> {
        Ok(self.clone())
    }

    fn fin_ecriture(&self) {}

    fn fermer(&self) {}

    fn delai_lecture(&self, _: Option<Duration>) -> io::Result<()> {
        Ok(())
    }

    fn delai_ecriture(&self, delai: Duration) -> io::Result<()> {
        self.gestes.lock().unwrap().push(format!("délai {delai:?}"));
        Ok(())
    }
}

#[test]
fn le_filtre_borne_ses_ecritures_avant_la_premiere() {
    // Une requête qui ne se lit pas, un hôte refusé : la réponse part avant tout tunnel.
    for requete in ["", "CONNECT hors-liste.test:443 HTTP/1.1\r\n\r\n"] {
        let client = Scenario::nouveau(requete, None);
        servir_sous(client.clone(), &decideur(), &Journal::nouveau(None).unwrap(), DELAI, BORNES).unwrap();
        let gestes = client.gestes.lock().unwrap();
        assert_eq!(gestes[0], format!("délai {BORNE_ECRITURE:?}"), "{requete:?} : {gestes:?}");
        assert!(gestes[1..].iter().any(|geste| geste == "écrit"), "{requete:?} : {gestes:?}");
    }
}

/// Sous Unix, `TimedOut` est une connexion que le système a abandonnée ; sous Windows, c'est le délai de la socket.
#[cfg(unix)]
#[test]
fn une_connexion_que_le_systeme_abandonne_est_une_panne_et_non_un_silence() {
    let serveur = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = serveur.local_addr().unwrap().port();
    let chemin = std::env::temp_dir().join(format!("lydite-reseau-{}-abandon.log", std::process::id()));
    let _ = std::fs::remove_file(&chemin);
    let journal = Journal::nouveau(Some(&chemin)).unwrap();
    let requete = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n");
    let client = Scenario::nouveau(&requete, Some(ErrorKind::TimedOut));
    // Pris pour un silence, l'abandon se relirait, et le tunnel attendrait la fin de l'autre sens.
    let (envoi, fin) = mpsc::channel();
    thread::spawn(move || envoi.send(servir_sous(client, &decideur(), &journal, DELAI, BORNES)));
    let erreur = fin.recv_timeout(GARDE_FOU).expect("l'abandon est pris pour un silence").unwrap_err();
    assert!(erreur.kind() == ErrorKind::TimedOut && !est_muette(&erreur), "{erreur:?}");
    let contenu = std::fs::read_to_string(&chemin).unwrap();
    assert_eq!(contenu, format!("permis 127.0.0.1 {port} 127.0.0.1 liste\n"), "rien n'a été coupé pour son silence");
    std::fs::remove_file(chemin).unwrap();
}

#[test]
fn une_connexion_a_demi_fermee_laisse_arriver_une_reponse_lente() {
    let (client, amont, fin) = tunnel_lance();
    client.shutdown(Shutdown::Write).unwrap();
    un_seul_sens_parle(amont, client, &fin);
}

/// Un décideur qui permet cette adresse de la machine, écrite dans la liste, et `exemple.test`, qui y mène.
fn decideur() -> Decideur {
    let domaines = vec!["127.0.0.1".into(), "exemple.test".into()];
    Decideur::nouveau(domaines, Box::new(|_| Ok(vec![Ipv4Addr::LOCALHOST.into()]))).unwrap()
}

#[test]
fn le_filtre_ecrit_au_journal_la_connexion_qu_il_coupe() {
    // Le nom s'écrit au journal mis en forme, comme sur sa ligne `permis`.
    for (forme, hote) in [("CONNECT", "Exemple.TEST."), ("GET", "127.0.0.1")] {
        let (mut client, tenu) = paire();
        let serveur = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = serveur.local_addr().unwrap().port();
        let chemin = std::env::temp_dir().join(format!("lydite-reseau-{}-muette-{forme}.log", std::process::id()));
        let _ = std::fs::remove_file(&chemin);
        let journal = Journal::nouveau(Some(&chemin)).unwrap();
        let decideur = decideur();
        let requete = match forme {
            "CONNECT" => format!("CONNECT {hote}:{port} HTTP/1.1\r\n\r\n"),
            _ => format!("GET http://{hote}:{port}/ HTTP/1.1\r\n\r\n"),
        };
        client.write_all(requete.as_bytes()).unwrap();
        // Le serveur accepte, et ne dit rien.
        let bornes = Bornes { inactivite: Duration::from_millis(300), ..BORNES };
        let (envoi, fin) = mpsc::channel();
        thread::spawn(move || envoi.send(servir_sous(tenu, &decideur, &journal, DELAI, bornes)));
        let rendu = fin.recv_timeout(GARDE_FOU).expect("le filtre ne coupe pas la connexion muette");
        assert_eq!(rendu.unwrap_err().kind(), ErrorKind::TimedOut, "{forme}");
        let contenu = std::fs::read_to_string(&chemin).unwrap();
        let nom = if forme == "CONNECT" { "exemple.test" } else { hote };
        let attendu = [format!("permis {nom} {port} 127.0.0.1 liste"), format!("coupe {nom} {port} muette")];
        assert_eq!(contenu.lines().collect::<Vec<_>>(), attendu, "{forme}");
        std::fs::remove_file(chemin).unwrap();
    }
}

#[test]
fn une_connexion_finie_d_elle_meme_ne_s_ecrit_pas_comme_coupee() {
    // Finie proprement, puis coupée net par le serveur : il ferme sans avoir lu ce que le client lui a envoyé.
    for net in [false, true] {
        let (mut client, tenu) = paire();
        let serveur = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = serveur.local_addr().unwrap().port();
        let chemin = std::env::temp_dir().join(format!("lydite-reseau-{}-finie-{net}.log", std::process::id()));
        let _ = std::fs::remove_file(&chemin);
        let journal = Journal::nouveau(Some(&chemin)).unwrap();
        let finit = thread::spawn(move || {
            let (flux, _) = serveur.accept().unwrap();
            if net {
                flux.peek(&mut [0u8; 1]).unwrap();
            }
        });
        let suite = if net { "non lu" } else { "" };
        client.write_all(format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\n{suite}").as_bytes()).unwrap();
        if !net {
            client.shutdown(Shutdown::Write).unwrap();
        }
        let ferme = client.try_clone().unwrap();
        let garde = thread::spawn(move || {
            // Le client s'en va une fois la réponse finie : le tunnel n'attend pas sa borne.
            let _ = io::copy(&mut &ferme, &mut io::sink());
            let _ = ferme.shutdown(Shutdown::Both);
        });
        let rendu = servir_sous(tenu, &decideur(), &journal, DELAI, Bornes { inactivite: GARDE_FOU, ..BORNES });
        assert!(net || rendu.is_ok(), "{rendu:?}");
        // Le journal d'abord : si le filtre n'a pas joint le serveur, celui-ci attendrait sans fin.
        let contenu = std::fs::read_to_string(&chemin).unwrap();
        assert_eq!(contenu, format!("permis 127.0.0.1 {port} 127.0.0.1 liste\n"), "coupée net : {net}, {rendu:?}");
        finit.join().unwrap();
        garde.join().unwrap();
        std::fs::remove_file(chemin).unwrap();
    }
}

#[test]
fn la_connexion_de_trop_se_dit_une_fois_puis_leur_nombre_a_la_fin() {
    let plafond = Plafond::nouveau(connexions::MAX);
    let (refusees, mut sortie) = (AtomicUsize::new(0), Vec::new());
    let places: Vec<_> = (0..connexions::MAX).map(|_| prendre_ou_dire(&plafond, &refusees, &mut sortie)).collect();
    dire_le_compte(&refusees, connexions::MAX, &mut sortie);
    assert!(places.iter().all(Option::is_some) && sortie.is_empty(), "rien ne se dit sous le plafond");
    assert!(prendre_ou_dire(&plafond, &refusees, &mut sortie).is_none());
    let ligne =
        "lydite-reseau: a network connection was closed: 64 are already open, the most this wall allows at once\n";
    assert_eq!(String::from_utf8_lossy(&sortie), ligne);
    // Les suivantes se taisent ; une place rendue ressert.
    assert!(prendre_ou_dire(&plafond, &refusees, &mut sortie).is_none());
    drop(places);
    assert!(prendre_ou_dire(&plafond, &refusees, &mut sortie).is_some());
    assert_eq!(String::from_utf8_lossy(&sortie), ligne);
    dire_le_compte(&refusees, connexions::MAX, &mut sortie);
    let fin = "lydite-reseau: network connections closed because 64 were already open: 2\n";
    assert_eq!(String::from_utf8_lossy(&sortie), format!("{ligne}{fin}"));
}

#[test]
fn le_filtre_et_le_relais_ont_leurs_vraies_bornes_et_le_filtre_coupe_le_premier() {
    assert_eq!(BORNES, Bornes { ecriture: BORNE_ECRITURE, inactivite: BORNE_INACTIVITE });
    assert_eq!(BORNES_DU_RELAIS.ecriture, BORNES.ecriture);
    // Si le relais coupait avant lui, ou avec lui, la ligne `coupe` du journal pourrait manquer.
    assert!(BORNES_DU_RELAIS.inactivite >= BORNES.inactivite + Duration::from_secs(30));
    // Une borne de quinze minutes ne s'attend pas dans un essai : les deux appels se lisent dans la source.
    let proxy = include_str!("../src/proxy.rs");
    assert_eq!(proxy.matches("servir_sous(client, decideur, journal, delai, BORNES)").count(), 1);
    assert_eq!(include_str!("../src/filtre.rs").matches("servir(flux, ").count(), 1);
    assert_eq!(include_str!("../src/relais.rs").matches("tunnel(client, amont, BORNES_DU_RELAIS)").count(), 1);
}

/// Le relais et le filtre bout à bout, comme dans le mur : à une connexion muette, le filtre coupe le premier, et
/// l'écrit au journal ; le client voit la fin et ferme, et le relais finit sans atteindre sa borne. Un client qui ne
/// ferme pas garde sa place au relais jusqu'à cette borne
/// ([`une_connexion_dont_le_serveur_a_fini_et_dont_le_client_se_tait_se_ferme`]).
#[cfg(unix)]
#[test]
#[ignore = "requires Unix socket creation; run `cargo test -- --ignored` on a machine that allows it"]
fn joues_ensemble_le_filtre_coupe_avant_le_relais() {
    use std::os::unix::net::UnixStream;
    let (mut client, client_tenu) = paire();
    let (du_relais, du_filtre) = UnixStream::pair().unwrap();
    let serveur = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = serveur.local_addr().unwrap().port();
    let chemin = std::env::temp_dir().join(format!("lydite-reseau-{}-ensemble.log", std::process::id()));
    let _ = std::fs::remove_file(&chemin);
    let journal = Journal::nouveau(Some(&chemin)).unwrap();
    // L'écart des vraies bornes, en plus court.
    let relais = Bornes { inactivite: BORNE + MARGE, ..BORNES_DU_RELAIS };
    let (envoi, fin) = mpsc::channel();
    thread::spawn(move || {
        let debut = Instant::now();
        let rendu = tunnel(client_tenu, du_relais, relais);
        let _ = envoi.send((rendu, debut.elapsed()));
    });
    let filtre = thread::spawn(move || {
        servir_sous(du_filtre, &decideur(), &journal, DELAI, Bornes { inactivite: BORNE, ..BORNES })
    });
    client.write_all(format!("CONNECT exemple.test:{port} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
    let mut lu = Vec::new();
    client.read_to_end(&mut lu).unwrap();
    assert!(String::from_utf8_lossy(&lu).starts_with("HTTP/1.1 200 "), "{lu:?}");
    drop(client);
    let (rendu, duree) = fin.recv_timeout(GARDE_FOU).expect("le relais ne finit pas");
    assert!(!rendu.is_err_and(|erreur| est_muette(&erreur)) && duree < BORNE + MARGE, "{duree:?}");
    assert!(est_muette(&filtre.join().unwrap().unwrap_err()));
    let contenu = std::fs::read_to_string(&chemin).unwrap();
    assert!(contenu.ends_with(&format!("coupe exemple.test {port} muette\n")), "{contenu}");
    std::fs::remove_file(chemin).unwrap();
}

#[test]
fn le_readme_dit_la_vraie_borne_et_le_vrai_plafond() {
    let racine = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let readme = std::fs::read_to_string(racine.join("README.md")).unwrap();
    let secondes = BORNE_INACTIVITE.as_secs();
    assert_eq!(secondes % 60, 0);
    for phrase in [
        format!("when no byte has passed either way for {} minutes", secondes / 60),
        format!("It carries at most {} connections at once and closes any further one", connexions::MAX),
    ] {
        assert!(readme.contains(&phrase), "README.md ne dit pas : {phrase}");
    }
    // Une écriture bloquée se coupe avant : l'inactivité est la borne longue.
    assert!(BORNE_INACTIVITE > BORNE_ECRITURE);
}

/// Le relais entier, par son binaire : chaque connexion au-delà de la 64e est fermée, son erreur standard le dit une
/// fois, puis en donne le nombre quand la commande a fini.
#[cfg(unix)]
#[test]
#[ignore = "requires Unix socket creation; run `cargo test -- --ignored` on a machine that allows it"]
fn les_connexions_de_trop_se_disent_sur_l_erreur_du_relais() {
    use std::os::unix::net::UnixListener;
    use std::process::{Command, Stdio};

    let racine = std::env::temp_dir().join(format!("lr-{}-trop", std::process::id()));
    let _ = std::fs::remove_dir_all(&racine);
    std::fs::create_dir_all(&racine).unwrap();
    let _cible = UnixListener::bind(racine.join("s")).unwrap();
    // Un port libre, pris puis rendu : le relais l'écoute ensuite.
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let mut relais = Command::new(env!("CARGO_BIN_EXE_lydite-reseau"))
        .args(["relais", "--ecoute", &format!("127.0.0.1:{port}"), "--vers"])
        .arg(racine.join("s"))
        // La commande attend la fin de son entrée : l'essai la tient.
        .args(["--", "cat"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let debut = Instant::now();
    let mut ouvertes = Vec::new();
    while ouvertes.len() < connexions::MAX {
        match TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
            Ok(flux) => ouvertes.push(flux),
            Err(e) => {
                assert!(debut.elapsed() < GARDE_FOU, "le relais n'écoute pas : {e}");
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
    for rang in 1..=3 {
        let mut trop = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        trop.set_read_timeout(Some(GARDE_FOU)).unwrap();
        let vu = trop.read(&mut [0u8; 1]);
        assert!(
            matches!(vu, Ok(0)) || vu.as_ref().is_err_and(|e| e.kind() == ErrorKind::ConnectionReset),
            "{rang} : {vu:?}"
        );
    }
    drop(relais.stdin.take());
    let sortie = relais.wait_with_output().unwrap();
    let dit = String::from_utf8_lossy(&sortie.stderr).into_owned();
    let lignes: Vec<&str> = dit.lines().collect();
    assert_eq!(lignes.len(), 2, "{dit:?}");
    assert!(lignes[0].contains("a network connection was closed: 64 are already open"), "{dit:?}");
    assert_eq!(lignes[1], "lydite-reseau: network connections closed because 64 were already open: 3");
    let _ = std::fs::remove_dir_all(racine);
}
