//! Le relais n'écoute que sur la machine elle-même, et le vérifie avant d'ouvrir quoi que ce soit : une écoute ouverte
//! puis refusée serait déjà visible du réseau, et un pare-feu la montrerait à la personne. Aucun essai n'en ouvre une.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;

use lydite_reseau::relais::relais;

/// Le refus que `relais` rend pour cette écoute, la commande n'étant pas partie. Le socket à joindre n'existe pas : un
/// refus qui le dirait viendrait trop tard, l'adresse se juge d'abord.
fn refus(ecoute: &str) -> (ErrorKind, String) {
    let partie = Cell::new(false);
    let erreur = relais(ecoute, Path::new("/lydite-essai-absent/s"), || {
        partie.set(true);
        Ok(0)
    })
    .unwrap_err();
    assert!(!partie.get(), "la commande est partie malgré {ecoute}");
    (erreur.kind(), erreur.to_string())
}

const DIT: &str = "relay listen address must be loopback";

#[test]
fn une_adresse_qui_n_est_pas_de_la_boucle_locale_est_refusee_avant_toute_ouverture() {
    // Aucune de ces trois adresses n'est à cette machine : l'ouvrir échouerait, et l'erreur serait celle du système
    // (« cannot assign requested address »). Le refus dit la règle : personne n'a essayé de l'ouvrir.
    for ecoute in ["192.0.2.1:0", "198.51.100.7:3128", "[2001:db8::1]:0"] {
        assert_eq!(refus(ecoute), (ErrorKind::InvalidInput, DIT.to_string()), "{ecoute}");
    }
}

#[test]
fn toutes_les_adresses_de_la_machine_a_la_fois_sont_refusees_de_meme() {
    // Le port est déjà pris sur la boucle locale : sous Linux, `0.0.0.0` ne s'y ouvrirait pas, même si la règle
    // tombait.
    let prise = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = prise.local_addr().unwrap().port();
    assert_eq!(refus(&format!("0.0.0.0:{port}")), (ErrorKind::InvalidInput, DIT.to_string()));
}

#[test]
fn une_ecoute_se_donne_en_adresse_et_en_port() {
    // Un nom se résoudrait, peut-être hors de la machine : seule une adresse écrite se juge sans rien demander.
    for ecoute in ["localhost:0", "exemple.test:0", "127.0.0.1", "", ":0"] {
        assert_eq!(refus(ecoute), (ErrorKind::InvalidInput, DIT.to_string()), "{ecoute:?}");
    }
}

#[test]
fn une_adresse_de_la_boucle_locale_passe_ce_controle() {
    // Le relais va plus loin : il s'arrête au socket, qui n'existe pas, ou à ce poste, qui n'en a pas.
    for ecoute in ["127.0.0.1:0", "127.0.0.2:0", "[::1]:0"] {
        let partie = Cell::new(false);
        let fini = relais(ecoute, Path::new("/lydite-essai-absent/s"), || {
            partie.set(true);
            Ok(0)
        });
        if cfg!(unix) {
            assert!(!partie.get(), "{ecoute}");
            assert_ne!(fini.unwrap_err().to_string(), DIT, "{ecoute}");
        } else {
            assert_eq!(fini.unwrap(), 0, "{ecoute}");
        }
    }
}
