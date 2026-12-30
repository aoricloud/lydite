//! Ce qu'un profil n'ouvre pas, joué sur le binaire lui-même : la machine, dans `reseau`, et le dossier où gh garde son
//! jeton, dans `lecture`. Aucune main ne part : le profil est refusé avant elle, ou bute sur un srt qui n'existe pas.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Un dépôt, un dossier de Lydite et un dossier personnel jetables, sous la racine de l'essai : rien de l'humain n'est
/// lu. Le dossier personnel n'est jamais créé.
struct Essai {
    racine: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-ouvertures-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        let depot = racine.join("depot");
        fs::create_dir_all(racine.join("lydite").join("profils")).unwrap();
        fs::create_dir(&depot).unwrap();
        for args in [&["init", "-q"][..], &["commit", "-q", "--allow-empty", "-m", "base"]] {
            let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            let sortie = Command::new("git").current_dir(&depot).args(identite).args(args).output().unwrap();
            assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        }
        Essai { racine }
    }

    fn lydite(&self, args: &[&str]) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        commande
            .args(args)
            .current_dir(self.racine.join("depot"))
            .env("LYDITE_DOSSIER", self.racine.join("lydite"))
            .env("LYDITE_CLAUDE", self.racine.join("claude-absent"))
            .env("LYDITE_SRT", self.racine.join("srt-absent"))
            .env("USERPROFILE", self.personnel())
            .env("HOME", self.personnel())
            .env("CLAUDE_CONFIG_DIR", self.racine.join("config"))
            .env_remove("GH_CONFIG_DIR")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("CARGO_HOME");
        commande
    }

    fn personnel(&self) -> PathBuf {
        self.racine.join("personnel")
    }

    /// Écrit le profil `essai`, `sorte = claude` et cette ligne, puis ce que `lydite accept essai` en dit.
    fn accepter(&self, ligne: &str) -> Output {
        let fichier = self.racine.join("lydite").join("profils").join("essai.profil");
        fs::write(fichier, format!("sorte = claude\n{ligne}\n")).unwrap();
        self.lydite(&["accept", "essai"]).output().unwrap()
    }

    /// Accepte le profil à cette ligne, puis ce que `lydite launch essai` en dit, `gh` étant le `GH_CONFIG_DIR` posé.
    fn lancer(&self, ligne: &str, gh: Option<&Path>) -> Output {
        let accepte = self.accepter(ligne);
        assert_eq!(accepte.status.code(), Some(0), "{ligne} : {}", dit(&accepte));
        let mut commande = self.lydite(&["launch", "essai", "x", "--verify", "exit 0"]);
        if let Some(gh) = gh {
            commande.env("GH_CONFIG_DIR", gh);
        }
        commande.output().unwrap()
    }
}

fn dit(sortie: &Output) -> String {
    let (sortant, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {sortant}\nstderr : {erreur}", sortie.status.code())
}

/// La commande est refusée, avant toute main, par ce code, et sa preuve contient ce texte.
fn refuse(sortie: &Output, code: &str, texte: &str) {
    assert_eq!(sortie.status.code(), Some(2), "{code} attendu : {}", dit(sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.starts_with(&format!("lydite : {code} ")) && erreur.contains(texte), "{code}, {texte} : {erreur}");
}

#[test]
fn reseau_ne_nomme_pas_la_machine_elle_meme() {
    let essai = Essai::neuf("reseau");
    // Sous toutes ses écritures : seule, dans une liste, avec un point final, en majuscules.
    let refusees = [
        "localhost",
        "App.LOCALHOST",
        "localhost.",
        "127.0.0.1",
        "a.test, 127.8.9.10",
        "127.0.0.1.",
        "0.0.0.0",
        "0.1.2.3, a.test",
    ];
    for hotes in refusees {
        let ligne = format!("reseau = {hotes}");
        let sortie = essai.accepter(&ligne);
        refuse(&sortie, "6009", "reseau ne nomme pas la machine elle-même (localhost, 127.x, 0.x)");
        refuse(&sortie, "6009", "essai.profil:2 : « reseau » : ");
    }
    // Un nom qui commence comme une adresse de la machine n'en est pas une, et une adresse d'ailleurs passe. Une valeur
    // hors de la forme garde son refus.
    let noms = "0.pool.exemple.test, 127.exemple.test, localhost.exemple.test, monlocalhost, 192.0.2.1";
    let sortie = essai.accepter(&format!("reseau = {noms}"));
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    refuse(&essai.accepter("reseau = localhost:80"), "6009", "un domaine s'écrit en [A-Za-z0-9.-], sans joker ni port");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn lecture_ne_rouvre_pas_le_dossier_de_gh_par_defaut() {
    // Sans `GH_CONFIG_DIR` ni `XDG_CONFIG_HOME`, gh garde son jeton dans le `.config/gh` du dossier personnel, que le
    // mur ferme avec lui : une lecture qui le rouvrirait est le refus 6009, qui le nomme, écrite en absolu ou par `~/`.
    // De même quand gh est nommé ailleurs : le jeton d'une connexion passée peut y rester.
    let essai = Essai::neuf("gh");
    let defaut = essai.personnel().join(".config").join("gh").display().to_string();
    let ailleurs = essai.racine.join("gh");
    for gh in [None, Some(ailleurs.as_path())] {
        for entree in ["~/.config", "~/.config/gh", "~/.config/gh/hosts.yml", &defaut] {
            let sortie = essai.lancer(&format!("lecture = {entree}"), gh);
            refuse(&sortie, "6009", &format!("le dossier de configuration de gh {defaut} "));
            refuse(&sortie, "6009", &format!("et {entree} le recouvre"));
        }
        // Un voisin ne le recouvre pas : le lancement bute plus loin, sur le mur, dont le srt n'existe pas.
        refuse(&essai.lancer("lecture = ~/.config/git", gh), "6028", "srt does not play `true`");
    }
    let _ = fs::remove_dir_all(&essai.racine);
}
