//! Les fichiers où cargo garde ses jetons, joués sur le binaire lui-même : Lydite les trouve et les ferme sans qu'un
//! profil le demande. Aucune main ne part, et aucun jeton n'est lu : les fichiers de l'essai sont vides.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Ce qui lance des mains, et ce qui n'en lance pas mais rejoue la preuve : les deux ferment les mêmes fichiers.
const LANCER: &[&str] = &["launch", "essai", "x", "--verify", "exit 0"];
#[cfg(unix)]
const REPETER: &[&str] = &["rehearse", "essai", "--plan", "absent.plan", "--reference", "HEAD"];

/// Un dépôt, un dossier de Lydite et un dossier personnel jetables, sous la racine de l'essai : rien de l'humain n'est
/// lu.
struct Essai {
    racine: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-jetons-{nom}-{}", std::process::id()));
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

    /// Pose un faux jeton, vide, dans ce dossier de cargo, et rend son fichier.
    fn jeton(&self, dossier: &Path) -> PathBuf {
        fs::create_dir_all(dossier).unwrap();
        fs::write(dossier.join("credentials.toml"), "").unwrap();
        dossier.join("credentials.toml")
    }

    /// Le dossier de cargo du dossier personnel de l'essai, où `cargo login` écrit d'office.
    fn d_office(&self) -> PathBuf {
        self.racine.join("personnel").join(".cargo")
    }

    /// Accepte un profil au mur exigé et à cette `lecture`, puis ce que `lydite <args>` en dit, sous ce srt et ce
    /// `CARGO_HOME`.
    fn jouer(&self, args: &[&str], lecture: &str, srt: &Path, cargo_home: Option<&Path>) -> Output {
        let fichier = self.racine.join("lydite").join("profils").join("essai.profil");
        fs::write(fichier, format!("sorte = claude\nlecture = {lecture}\n")).unwrap();
        let lydite = |args: &[&str]| {
            let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
            commande
                .args(args)
                .current_dir(self.racine.join("depot"))
                .env("LYDITE_DOSSIER", self.racine.join("lydite"))
                .env("LYDITE_CLAUDE", self.racine.join("claude-absent"))
                .env("LYDITE_SRT", srt)
                .env("USERPROFILE", self.racine.join("personnel"))
                .env("HOME", self.racine.join("personnel"))
                .env("CLAUDE_CONFIG_DIR", self.racine.join("config"))
                .env_remove("GH_CONFIG_DIR")
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("CARGO_HOME");
            if let Some(dossier) = cargo_home {
                commande.env("CARGO_HOME", dossier);
            }
            commande.output().unwrap()
        };
        let accepte = lydite(&["accept", "essai"]);
        assert_eq!(accepte.status.code(), Some(0), "{lecture} : {}", dit(&accepte));
        lydite(args)
    }

    fn lancer(&self, lecture: &str, srt: &Path, cargo_home: Option<&Path>) -> Output {
        self.jouer(LANCER, lecture, srt, cargo_home)
    }
}

fn dit(sortie: &Output) -> String {
    let (sortant, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {sortant}\nstderr : {erreur}", sortie.status.code())
}

/// Le lancement est refusé, avant toute main, par ce code, et sa preuve contient ce texte.
fn refuse(sortie: &Output, code: &str, texte: &str) {
    assert_eq!(sortie.status.code(), Some(2), "{code} attendu : {}", dit(sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.starts_with(&format!("lydite : {code} ")) && erreur.contains(texte), "{code}, {texte} : {erreur}");
}

#[test]
fn une_lecture_ne_nomme_pas_un_fichier_de_jetons_que_lydite_a_trouve() {
    // Une lecture qui nomme ce fichier exact l'emporterait sur la fermeture : le refus 6009, qui le nomme. Le jeton
    // d'office se trouve que `CARGO_HOME` soit posé ou non, et celui que `CARGO_HOME` nomme se trouve aussi.
    let essai = Essai::neuf("nommes");
    let (ailleurs, srt) = (essai.racine.join("cargo"), essai.racine.join("srt-absent"));
    let (d_office, nomme) = (essai.jeton(&essai.d_office()), essai.jeton(&ailleurs));
    for (lecture, jeton, cargo_home) in [
        ("~/.cargo/credentials.toml", &d_office, None),
        ("~/.cargo/credentials.toml", &d_office, Some(ailleurs.as_path())),
        (nomme.to_str().unwrap(), &nomme, Some(ailleurs.as_path())),
    ] {
        let sortie = essai.lancer(lecture, &srt, cargo_home);
        refuse(&sortie, "6009", &format!("une lecture ne nomme pas {}, où cargo garde tes jetons", jeton.display()));
        refuse(&sortie, "6009", &format!("et {lecture} le nomme"));
    }
    // Le dossier entier passe, et un chemin qu'aucun jeton trouvé n'occupe aussi : le lancement bute plus loin, au mur.
    for (lecture, cargo_home) in [("~/.cargo", Some(ailleurs.as_path())), (nomme.to_str().unwrap(), None)] {
        refuse(&essai.lancer(lecture, &srt, cargo_home), "6028", "srt does not play `true`");
    }
    // Un dossier de cargo au nom que le mur lirait comme un joker ne se fermerait pas : 6023, qui nomme le fichier.
    let joker = essai.racine.join("c[1]");
    let jeton = essai.jeton(&joker);
    refuse(&essai.lancer("~/.cargo", &srt, Some(&joker)), "6023", &jeton.display().to_string());
    let _ = fs::remove_dir_all(&essai.racine);
}

/// Le faux srt garde les réglages qu'il reçoit, puis rend 1 : le mur ne tient pas, et le lancement s'arrête là (6028).
#[cfg(unix)]
#[test]
fn les_fichiers_de_jetons_sont_fermes_dans_les_reglages_du_mur() {
    use std::os::unix::fs::PermissionsExt;
    let essai = Essai::neuf("fermes");
    let (ailleurs, srt, vus) = (essai.racine.join("cargo"), essai.racine.join("srt"), essai.racine.join("vus.json"));
    fs::write(&srt, format!("#!/bin/sh\ncp \"$2\" '{}'\nexit 1\n", vus.display())).unwrap();
    fs::set_permissions(&srt, fs::Permissions::from_mode(0o755)).unwrap();
    let ferme = |cargo_home: Option<&Path>| {
        let [lance, repete] = [LANCER, REPETER].map(|args| {
            refuse(&essai.jouer(args, "~/.cargo", &srt, cargo_home), "6028", "srt does not play `true`");
            let reglages = fs::read_to_string(&vus).unwrap();
            fs::remove_file(&vus).unwrap();
            let (_, reste) = reglages.split_once(r#""denyRead":["#).unwrap_or_else(|| panic!("{reglages}"));
            let liste = reste.split_once(']').unwrap().0.to_string();
            liste.split(',').map(|chemin| chemin.trim_matches('"').to_string()).collect::<Vec<_>>()
        });
        assert_eq!(lance, repete);
        lance
    };
    // Sans jeton, les dossiers d'aujourd'hui seuls ; avec, chaque fichier de plus, à la fin, le dossier rouvert ou non.
    let sans = ferme(Some(&ailleurs));
    let avec = |jetons: &[&Path]| {
        sans.iter().cloned().chain(jetons.iter().map(|jeton| jeton.display().to_string())).collect::<Vec<_>>()
    };
    let d_office = essai.jeton(&essai.d_office());
    assert_eq!(ferme(None), avec(&[&d_office]));
    let nomme = essai.jeton(&ailleurs);
    assert_eq!(ferme(Some(&ailleurs)), avec(&[&d_office, &nomme]));
    let _ = fs::remove_dir_all(&essai.racine);
}
