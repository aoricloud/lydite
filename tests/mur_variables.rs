//! Les variables que reçoit le mur d'une main entière (`sorte = commande`) : celles que Lydite nomme, et aucune autre.
//! Un profil Claude Code garde les siennes : `tests/temoin_claude.rs` les fige.
#![cfg(unix)]

#[path = "bancs/mur_entier.rs"]
#[allow(dead_code)]
mod banc;

use banc::{Banc, CLE, Variables, dit};
use std::path::Path;

/// Les noms que le mur d'une main entière laisse passer, quand Lydite les a ; `TMPDIR` se juge à part.
const NOMMEES: [&str; 8] = ["PATH", "HOME", "USER", "LANG", "LC_ALL", "TZ", "CARGO_HOME", "RUSTUP_HOME"];

/// Des variables que Lydite reçoit et que ce mur ne donne pas. Le mur d'une main Claude Code en retire peu : le socket
/// de l'agent SSH, et rien de ce que Lydite ne connaît pas.
const ETRANGERES: [(&str, &str); 11] = [
    ("NOM_INCONNU_DE_LYDITE", "inconnu"),
    ("AWS_ESSAI", "nuage"),
    ("LC_CTYPE", "C"),
    ("LANGUAGE", "fr"),
    ("CARGO_HOME_AUTRE", "x"),
    ("PATHEXT", "x"),
    ("home", "minuscule"),
    ("TERM", "dumb"),
    ("LOGNAME", "humain"),
    ("SSH_AUTH_SOCK", "/run/essai/agent"),
    ("XDG_RUNTIME_DIR", "/run/essai"),
];

fn paires(noms: &[(&str, &str)]) -> Variables {
    noms.iter().map(|(nom, valeur)| (nom.to_string(), valeur.to_string())).collect()
}

/// Ce que chaque rejeu a donné au `bwrap` extérieur et au second : ces variables, ni plus ni moins, et en `TMPDIR` le
/// dossier temporaire du bac.
fn chacun_recoit(banc: &Banc, recues: &[Variables], attendues: &Variables) {
    for recue in recues {
        let mut recue = recue.clone();
        let temporaire = recue.remove("TMPDIR").expect("le mur a son dossier temporaire");
        assert_eq!(Path::new(&temporaire).parent(), Some(banc.racine.join("l").join("bacs").as_path()));
        assert_eq!(&recue, attendues);
    }
}

#[test]
fn le_mur_d_une_main_entiere_ne_recoit_que_les_variables_nommees() {
    let nommees = [("LANG", "C"), ("LC_ALL", "C"), ("TZ", "UTC"), ("CARGO_HOME", "/srv/c"), ("RUSTUP_HOME", "/srv/r")];
    let banc = Banc::neuf().avec(&nommees).avec(&ETRANGERES).avec(&[(CLE, "leurre"), ("TMPDIR", "/tmp")]);
    let releve = banc.relever(&banc.entier(""));
    let attendues: Variables =
        banc.donnees.clone().into_iter().filter(|(n, _)| NOMMEES.contains(&n.as_str())).collect();
    assert_eq!(attendues.len(), NOMMEES.len(), "l'essai donne chacune des variables nommées");
    chacun_recoit(&banc, &releve.exterieures, &attendues);
    chacun_recoit(&banc, &releve.preuves, &attendues);
}

#[test]
fn une_variable_nommee_que_lydite_n_a_pas_ne_s_invente_pas_et_une_vide_reste_vide() {
    let banc = Banc::neuf().avec(&[("TZ", "")]);
    let releve = banc.relever(&banc.entier(""));
    let donnees = banc.donnees.clone().into_iter();
    let attendues: Variables = donnees.filter(|(n, _)| ["PATH", "HOME", "USER", "TZ"].contains(&n.as_str())).collect();
    chacun_recoit(&banc, &releve.preuves, &attendues);
}

#[test]
fn avec_un_domaine_le_mur_recoit_de_plus_les_variables_du_relais_et_jamais_l_hote_du_modele() {
    let banc = Banc::neuf().avec(&ETRANGERES).avec(&[(CLE, "leurre")]);
    let banc = banc.avec(&[("HTTPS_PROXY", "http://mandataire.exemple.test:8080")]);
    let releve = banc.relever(&banc.entier("reseau = exemple.test\n"));
    let mut attendues: Variables =
        banc.donnees.clone().into_iter().filter(|(n, _)| ["PATH", "HOME", "USER"].contains(&n.as_str())).collect();
    let relais = "http://127.0.0.1:3128";
    let locaux = "localhost,127.0.0.1,::1";
    attendues.extend(paires(&[
        ("HTTP_PROXY", relais),
        ("HTTPS_PROXY", relais),
        ("http_proxy", relais),
        ("https_proxy", relais),
        ("ALL_PROXY", relais),
        ("all_proxy", relais),
        ("NO_PROXY", locaux),
        ("no_proxy", locaux),
    ]));
    chacun_recoit(&banc, &releve.exterieures, &attendues);
    chacun_recoit(&banc, &releve.preuves, &attendues);
    // Le filtre reçoit les domaines du profil, et eux seuls : la preuve ne joint pas l'hôte du modèle. Aucune variable.
    assert_eq!(releve.env_des_filtres, vec![Variables::new(); 4]);
    assert_eq!(releve.filtres.len(), 4, "un filtre par rejeu");
    for filtre in &releve.filtres {
        assert!(filtre.contains(" --domaines exemple.test --"), "{filtre}");
    }
    let tout = format!("{:?}{:?}{:?}{:?}", releve.murs, releve.exterieures, releve.preuves, releve.filtres);
    assert!(!tout.contains("api.exemple.test"), "{tout}");
}

#[test]
fn la_variable_de_la_cle_ne_passe_pas_meme_si_elle_est_nommee() {
    // Un profil peut nommer n'importe quelle variable par `cle` : `TZ` est de celles que le mur laisse passer.
    let banc = Banc::neuf().avec(&[("TZ", "leurre"), ("LANG", "C")]);
    let releve = banc.relever(&banc.entier("").replace(CLE, "TZ"));
    assert!(!releve.epreuves.is_empty(), "Lydite n'a pas éprouvé `bwrap`");
    for recue in releve.exterieures.iter().chain(&releve.preuves).chain(&releve.epreuves) {
        assert_eq!((recue.get("TZ"), recue.get("LANG").map(String::as_str)), (None, Some("C")), "{recue:?}");
    }
}

#[test]
fn le_mur_d_une_main_entiere_se_lance_par_son_chemin_entier() {
    // Aucun `LYDITE_BWRAP` : Lydite cherche `bwrap` dans le `PATH`. Son premier dossier est relatif, et mène au même
    // `bwrap` depuis le dépôt, où Lydite est lancé : il ne compte pas, et le mur ne le reçoit pas.
    let banc = Banc::neuf();
    let faux = banc.racine.join("faux");
    let absolus = format!("{}:{}", faux.display(), banc.donnees["PATH"]);
    let chemin = format!("../faux:{absolus}");
    let mut banc = banc.avec(&[("PATH", &chemin)]);
    banc.donnees.remove("LYDITE_BWRAP");
    let entier = faux.join("bwrap").to_string_lossy().into_owned();
    // Le second `bwrap` est nommé à la fin des arguments du premier, juste avant la preuve.
    let second =
        |releve: &banc::Releve| -> Vec<String> { releve.murs.iter().map(|mur| mur[mur.len() - 2].clone()).collect() };
    let releve = banc.relever(&banc.entier(""));
    assert_eq!(second(&releve), vec![entier; 4]);
    for recue in releve.exterieures.iter().chain(&releve.preuves) {
        assert_eq!(recue["PATH"], absolus);
    }
    // Une main Claude Code garde le nom qu'elle a.
    assert_eq!(second(&banc.relever(&banc.claude(""))), vec!["bwrap".to_string(); 4]);
}

#[test]
fn un_bwrap_que_seul_un_dossier_relatif_du_path_donne_arrete_tout_avant_la_preuve() {
    // Un nom à lui : la machine qui joue peut avoir son propre `bwrap`.
    let banc = Banc::neuf().avec(&[("PATH", "../faux:/usr/bin:/bin"), ("LYDITE_BWRAP", "bwrap-du-banc")]);
    let faux = banc.racine.join("faux");
    std::fs::copy(faux.join("bwrap"), faux.join("bwrap-du-banc")).unwrap();
    let sortie = banc.repeter(&banc.entier(""));
    assert_eq!(sortie.status.code(), Some(2), "{}", dit(&sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(erreur.starts_with("lydite : 6028 "), "{erreur}");
    assert!(erreur.contains("bwrap-du-banc is in no absolute folder of PATH"), "{erreur}");
    assert!(!faux.join("murs.txt").exists() && !faux.join("preuve.env").exists(), "un mur est parti");
    // Le même, donné par un dossier absolu, part.
    let banc = banc.avec(&[("PATH", &format!("{}:/usr/bin:/bin", faux.display()))]);
    assert_eq!(banc.relever(&banc.entier("")).murs.len(), 4);
}

#[test]
fn l_epreuve_de_bwrap_ne_recoit_que_les_variables_nommees() {
    let banc = Banc::neuf().avec(&ETRANGERES).avec(&[(CLE, "leurre")]);
    let releve = banc.relever(&banc.entier(""));
    let attendues: Variables =
        banc.donnees.clone().into_iter().filter(|(n, _)| NOMMEES.contains(&n.as_str())).collect();
    assert!(!releve.epreuves.is_empty(), "Lydite n'a pas éprouvé `bwrap`");
    for recue in &releve.epreuves {
        assert_eq!(recue, &attendues);
    }
}
