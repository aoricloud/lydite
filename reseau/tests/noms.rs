//! La résolution d'un nom a un délai ; ses adresses, toutes vérifiées d'abord, s'essaient l'une après l'autre. Aucun
//! essai n'appelle le DNS.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use lydite_reseau::proxy::servir_sous;
use lydite_reseau::{BORNES, Bornes, DELAI, Decideur, Journal, Refus, Verdict};

/// Un garde-fou, non une attente.
const GARDE_FOU: Duration = Duration::from_secs(40);

fn boucle(dernier: u8) -> IpAddr {
    Ipv4Addr::new(127, 0, 0, dernier).into()
}

/// Un décideur qui permet `example.com` et ces adresses de la machine, écrites dans la liste, et résout vers
/// `adresses`.
fn decideur(listees: &[IpAddr], adresses: Vec<IpAddr>) -> Decideur {
    let mut domaines = vec!["example.com".to_string()];
    domaines.extend(listees.iter().map(IpAddr::to_string));
    Decideur::nouveau(domaines, Box::new(move |_| Ok(adresses.clone()))).unwrap()
}

fn journal(nom: &str) -> (Journal, PathBuf) {
    let chemin = std::env::temp_dir().join(format!("lydite-reseau-{}-noms-{nom}.log", std::process::id()));
    let _ = std::fs::remove_file(&chemin);
    (Journal::nouveau(Some(&chemin)).unwrap(), chemin)
}

fn lignes(chemin: PathBuf) -> Vec<String> {
    let contenu = std::fs::read_to_string(&chemin).unwrap();
    std::fs::remove_file(chemin).unwrap();
    contenu.lines().map(str::to_string).collect()
}

/// Sert `requete` sous ce décideur, et rend tout ce que le client a reçu, et le temps que cela a pris.
fn reponse(decideur: &Decideur, journal: &Journal, requete: &str) -> (String, Duration) {
    let ecoute = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut client = TcpStream::connect(ecoute.local_addr().unwrap()).unwrap();
    let (tenu, _) = ecoute.accept().unwrap();
    client.set_read_timeout(Some(GARDE_FOU)).unwrap();
    client.write_all(requete.as_bytes()).unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    let debut = Instant::now();
    let mut lu = Vec::new();
    // Une adresse jointe à tort ne tient pas l'essai pendant toute la vraie borne.
    let bornes = Bornes { inactivite: GARDE_FOU / 2, ..BORNES };
    thread::scope(|portee| {
        portee.spawn(|| servir_sous(tenu, decideur, journal, DELAI, bornes));
        client.read_to_end(&mut lu).unwrap();
    });
    (String::from_utf8_lossy(&lu).into_owned(), debut.elapsed())
}

/// Un serveur sur cette seule adresse de la machine : il lit jusqu'à la fin de l'en-tête s'il y en a un, puis répond.
fn serveur(adresse: IpAddr, entete: bool) -> (u16, thread::JoinHandle<()>) {
    let ecoute = TcpListener::bind((adresse, 0)).unwrap();
    let port = ecoute.local_addr().unwrap().port();
    let fil = thread::spawn(move || {
        let (mut flux, _) = ecoute.accept().unwrap();
        let (mut lu, mut octet) = (Vec::new(), [0u8; 1]);
        while entete && !lu.ends_with(b"\r\n\r\n") && flux.read(&mut octet).unwrap() == 1 {
            lu.push(octet[0]);
        }
        flux.write_all(b"bonjour").unwrap();
    });
    (port, fil)
}

#[test]
fn un_nom_en_invalid_ne_se_cherche_pas_meme_permis() {
    // Un résolveur qui répond à tout nom par une adresse publique, comme en ont certains fournisseurs d'accès.
    let cherches = std::sync::Arc::new(AtomicUsize::new(0));
    let compte = std::sync::Arc::clone(&cherches);
    let resolveur = move |_: &str| {
        compte.fetch_add(1, Ordering::SeqCst);
        Ok(vec!["192.0.2.1".parse().unwrap()])
    };
    let permis = ["nobody.invalid", "invalid", "invalid.example.com"].map(String::from);
    let decideur = Decideur::nouveau(permis.to_vec(), Box::new(resolveur)).unwrap();
    for hote in ["nobody.invalid", "NOBODY.Invalid.", "invalid"] {
        assert_eq!(decideur.decider(hote), Verdict::Refuse(Refus::ResolutionImpossible), "{hote}");
    }
    assert_eq!(cherches.load(Ordering::SeqCst), 0);
    // Un nom qui en porte le mot ailleurs qu'à sa fin se cherche.
    assert!(matches!(decideur.decider("invalid.example.com"), Verdict::Permis { .. }));
    assert_eq!(cherches.load(Ordering::SeqCst), 1);
}

#[test]
fn un_resolveur_qui_ne_repond_pas_rend_un_502_et_la_place() {
    // Il dort bien plus que tout délai du filtre, comme un serveur de noms qui ne répond jamais.
    let resolveur = |_: &str| {
        thread::sleep(GARDE_FOU * 2);
        Ok(vec![boucle(1)])
    };
    let decideur = Decideur::nouveau(vec!["example.com".into()], Box::new(resolveur)).unwrap();
    let (note, chemin) = journal("muet");
    let (recu, duree) = reponse(&decideur, &note, "CONNECT example.com:443 HTTP/1.1\r\n\r\n");
    assert_eq!(recu, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain\r\n\r\nBad Gateway");
    assert_eq!(lignes(chemin), ["refuse example.com 443 resolution-impossible"]);
    // Une réponse perdue se redemande après 5 secondes : la borne est au-dessus.
    let bornes = Duration::from_secs(7)..Duration::from_secs(15);
    assert!(bornes.contains(&duree), "{duree:?}");
}

#[test]
fn un_resolveur_lent_mais_vivant_passe() {
    let resolveur = |_: &str| {
        thread::sleep(Duration::from_secs(6));
        Ok(vec!["192.0.2.1".parse().unwrap()])
    };
    let decideur = Decideur::nouveau(vec!["example.com".into()], Box::new(resolveur)).unwrap();
    assert_eq!(decideur.decider("example.com"), Verdict::Permis { adresses: vec!["192.0.2.1".parse().unwrap()] });
}

#[test]
fn un_resolveur_qui_panique_est_une_resolution_impossible() {
    let decideur = Decideur::nouveau(vec!["example.com".into()], Box::new(|_| panic!("résolveur cassé"))).unwrap();
    let debut = Instant::now();
    assert_eq!(decideur.decider("example.com"), Verdict::Refuse(Refus::ResolutionImpossible));
    assert!(debut.elapsed() < Duration::from_secs(5), "le délai s'attend alors que le résolveur est mort");
}

#[test]
fn la_seconde_adresse_s_essaie_quand_la_premiere_refuse() {
    // 127.0.0.2 n'écoute rien sur ce port : la connexion y est refusée tout de suite. 127.0.0.1 répond.
    let adresses = vec![boucle(2), boucle(1)];
    for forme in ["CONNECT", "GET"] {
        let (port, fil) = serveur(boucle(1), forme == "GET");
        let (note, chemin) = journal(&format!("seconde-{forme}"));
        let requete = match forme {
            "CONNECT" => format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n"),
            _ => format!("GET http://example.com:{port}/ HTTP/1.1\r\n\r\n"),
        };
        let (recu, _) = reponse(&decideur(&adresses, adresses.clone()), &note, &requete);
        let attendu = if forme == "CONNECT" { "HTTP/1.1 200 Connection Established\r\n\r\nbonjour" } else { "bonjour" };
        assert_eq!(recu, attendu, "{forme}");
        // Le journal dit toutes les adresses qui ont pu être jointes, dans l'ordre.
        assert_eq!(lignes(chemin), [format!("permis example.com {port} 127.0.0.2,127.0.0.1 liste")]);
        fil.join().unwrap();
    }
}

/// Une adresse de la machine où une connexion reste sans réponse : une écoute que personne ne sert, sa file pleine.
#[cfg(target_os = "linux")]
fn adresse_muette(dernier: u8) -> (TcpListener, u16, Vec<TcpStream>) {
    let ecoute = TcpListener::bind((boucle(dernier), 0)).unwrap();
    let cible = ecoute.local_addr().unwrap();
    let mut file = Vec::new();
    while let Ok(flux) = TcpStream::connect_timeout(&cible, Duration::from_millis(500)) {
        file.push(flux);
        assert!(file.len() < 10_000, "la file de l'écoute ne se remplit pas");
    }
    (ecoute, cible.port(), file)
}

#[cfg(target_os = "linux")]
#[test]
fn la_derniere_adresse_s_essaie_meme_apres_quatre_qui_se_taisent() {
    // Chacune se tait : sans délai, la première prendrait deux minutes ; à 5 secondes chacune, les quatre prendraient
    // plus que le délai entier, et la cinquième, qui répond, ne serait pas jointe.
    let (_ecoute, port, _file) = adresse_muette(2);
    let serveur = TcpListener::bind((boucle(1), port)).unwrap();
    let repond = thread::spawn(move || serveur.accept().unwrap().0.write_all(b"bonjour").unwrap());
    let adresses = vec![boucle(2), boucle(2), boucle(2), boucle(2), boucle(1)];
    let (note, chemin) = journal("muettes");
    let requete = format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n");
    let (recu, duree) = reponse(&decideur(&[boucle(1), boucle(2)], adresses), &note, &requete);
    assert_eq!(recu, "HTTP/1.1 200 Connection Established\r\n\r\nbonjour");
    // Quatre fois trois secondes, les quinze partagées entre cinq : ni moins, ni plus que le délai entier.
    let bornes = Duration::from_secs(11)..Duration::from_secs(17);
    assert!(bornes.contains(&duree), "le délai de connexion d'un nom ne se partage pas : {duree:?}");
    assert_eq!(lignes(chemin).len(), 1);
    repond.join().unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn une_seule_adresse_qui_se_tait_n_a_que_ses_cinq_secondes() {
    let (_ecoute, port, _file) = adresse_muette(2);
    let (note, chemin) = journal("seule-muette");
    let requete = format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n");
    let (recu, duree) = reponse(&decideur(&[boucle(2)], vec![boucle(2)]), &note, &requete);
    assert!(recu.starts_with("HTTP/1.1 502 "), "{recu}");
    let bornes = Duration::from_secs(4)..Duration::from_secs(8);
    assert!(bornes.contains(&duree), "{duree:?} : les quinze secondes sont pour trois adresses ou plus");
    assert_eq!(lignes(chemin)[1..], [format!("echec example.com {port} injoignable")]);
}

#[test]
fn un_nom_dont_la_resolution_traine_n_en_retarde_pas_un_autre() {
    let resolveur = |hote: &str| {
        if hote == "lent.test" {
            thread::sleep(Duration::from_secs(4));
        }
        Ok(vec!["192.0.2.1".parse().unwrap()])
    };
    let decideur = Decideur::nouveau(vec!["lent.test".into(), "vif.test".into()], Box::new(resolveur)).unwrap();
    thread::scope(|portee| {
        let lent = portee.spawn(|| decideur.decider("lent.test"));
        thread::sleep(Duration::from_millis(300));
        let debut = Instant::now();
        assert!(matches!(decideur.decider("vif.test"), Verdict::Permis { .. }));
        assert!(debut.elapsed() < Duration::from_secs(2), "le nom vif a attendu le lent : {:?}", debut.elapsed());
        assert!(matches!(lent.join().unwrap(), Verdict::Permis { .. }));
    });
}

#[test]
fn aucune_adresse_qui_reponde_est_un_502_et_un_echec_au_journal() {
    let port = TcpListener::bind((boucle(1), 0)).unwrap().local_addr().unwrap().port();
    let adresses = vec![boucle(2), boucle(1)];
    let (note, chemin) = journal("aucune");
    let (recu, _) =
        reponse(&decideur(&adresses, adresses.clone()), &note, &format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n"));
    assert_eq!(recu, "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain\r\n\r\nBad Gateway");
    let attendu = [
        format!("permis example.com {port} 127.0.0.2,127.0.0.1 liste"),
        format!("echec example.com {port} injoignable"),
    ];
    assert_eq!(lignes(chemin), attendu);
}

#[test]
fn une_adresse_refusee_fait_refuser_le_nom_ou_qu_elle_soit_et_rien_ne_se_joint() {
    let ecoute = TcpListener::bind((boucle(1), 0)).unwrap();
    ecoute.set_nonblocking(true).unwrap();
    let port = ecoute.local_addr().unwrap().port();
    // 127.0.0.1 est écrite dans la liste, donc permise ; 127.0.0.3 ne l'est pas : le nom entier est refusé.
    for adresses in [vec![boucle(1), boucle(3)], vec![boucle(3), boucle(1)], vec![boucle(1), boucle(1), boucle(3)]] {
        let (note, chemin) = journal("refusee");
        let requete = format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n");
        let (recu, _) = reponse(&decideur(&[boucle(1)], adresses.clone()), &note, &requete);
        assert!(recu.contains("X-Proxy-Error: blocked-by-resolved-address"), "{adresses:?} : {recu}");
        assert_eq!(lignes(chemin), [format!("refuse example.com {port} adresse-refusee")]);
    }
    assert!(ecoute.accept().is_err(), "une adresse a été jointe avant que toutes soient vérifiées");
}

#[test]
fn les_adresses_ne_se_resolvent_qu_une_fois() {
    static APPELS: AtomicUsize = AtomicUsize::new(0);
    let resolveur = |_: &str| {
        APPELS.fetch_add(1, Ordering::SeqCst);
        Ok(vec![boucle(2), boucle(1)])
    };
    let domaines = vec!["example.com".into(), "127.0.0.1".into(), "127.0.0.2".into()];
    let decideur = Decideur::nouveau(domaines, Box::new(resolveur)).unwrap();
    let (port, fil) = serveur(boucle(1), false);
    let journal = Journal::nouveau(None).unwrap();
    let (recu, _) = reponse(&decideur, &journal, &format!("CONNECT example.com:{port} HTTP/1.1\r\n\r\n"));
    assert!(recu.ends_with("bonjour"), "{recu}");
    fil.join().unwrap();
    assert_eq!(APPELS.load(Ordering::SeqCst), 1, "la seconde adresse vient de la même réponse que la première");
}
