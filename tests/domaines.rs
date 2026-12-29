//! Un domaine que `reseau` accepte est un domaine avec lequel le filtre réseau part : le profil et `lydite-reseau`
//! jugent ici les mêmes noms, et disent la même chose de chacun. Le profil refuse de plus la machine elle-même, dont
//! `tests/ouvertures.rs` s'occupe.

use std::fs;
use std::path::PathBuf;
use std::process::{self, Command, Output};

/// Le jugement du filtre, lu dans sa propre source : une erreur de démarrage est un `None` d'ici.
#[path = "../reseau/src/adresses.rs"]
#[allow(dead_code)]
mod filtre;

/// Un dossier de Lydite neuf, retiré à la fin.
struct Essai(PathBuf);

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-domaines-{}-{nom}", process::id()));
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(racine.join("etat").join("profils")).unwrap();
        fs::create_dir_all(racine.join("personnel")).unwrap();
        Essai(racine)
    }

    /// `lydite accept essai`, ce profil Claude portant cette ligne `reseau`, sous ce mur.
    fn accepter(&self, mur: &str, reseau: &str) -> Output {
        let texte = format!("sorte = claude\nmur = {mur}\nreseau = {reseau}\n");
        fs::write(self.0.join("etat").join("profils").join("essai.profil"), texte).unwrap();
        Command::new(env!("CARGO_BIN_EXE_lydite"))
            .args(["accept", "essai"])
            .env("LYDITE_DOSSIER", self.0.join("etat"))
            .env("HOME", self.0.join("personnel"))
            .env("USERPROFILE", self.0.join("personnel"))
            .output()
            .unwrap()
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const REFUS: &str = "a domain in `reseau` has no empty part: no dot at its start, no two dots in a row";

#[test]
fn un_domaine_a_partie_vide_est_refuse_a_la_lecture_du_profil() {
    let essai = Essai::neuf("vide");
    for mur in ["natif", "exige"] {
        for reseau in [
            ".exemple.test",
            "a..test",
            "exemple.test..",
            ".",
            "..",
            "a.test, .b.test",
            ".a.test, b.test",
            ".localhost",
        ] {
            let sortie = essai.accepter(mur, reseau);
            let erreur = String::from_utf8_lossy(&sortie.stderr);
            assert_eq!(sortie.status.code(), Some(2), "{mur}, {reseau} : {erreur}");
            assert!(erreur.starts_with("lydite : 6009 ") && erreur.contains(REFUS), "{mur}, {reseau} : {erreur}");
            assert!(erreur.contains(&format!("« reseau = {reseau} »")), "la ligne se cite : {erreur}");
        }
    }
}

#[test]
fn le_profil_et_le_filtre_disent_la_meme_chose_de_chacun_de_ces_noms() {
    let essai = Essai::neuf("filtre");
    // Tous dans la forme `[A-Za-z0-9.-]`, sans tiret en tête : la forme seule ne tranche rien.
    let noms = [
        "exemple.test",
        "Exemple.TEST",
        "exemple.test.",
        "a",
        "a.",
        "a-.b",
        "a.-b",
        "a--b.test",
        "1.2.3",
        "192.0.2.1",
        "192.0.2.1.",
        "0x7f.exemple.test",
        ".exemple.test",
        "exemple..test",
        "exemple.test..",
        ".",
        "..",
        "a...b",
        ".a.",
    ];
    let (mut acceptes, mut refuses) = (0, 0);
    for nom in noms {
        let le_filtre_part = filtre::normaliser_hote(nom).is_some();
        let sortie = essai.accepter("natif", nom);
        let accepte = sortie.status.code() == Some(0);
        assert_eq!(accepte, le_filtre_part, "{nom} : {}", String::from_utf8_lossy(&sortie.stderr));
        if accepte { acceptes += 1 } else { refuses += 1 }
    }
    assert_eq!((acceptes, refuses), (12, 7));
}
