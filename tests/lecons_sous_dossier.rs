//! Lydite, lancé d'un sous-dossier du dépôt, lit les leçons que le dépôt garde à sa racine : une leçon fausse y arrête
//! le lancement comme à la racine. Joué sur le binaire, sans cargo, sans `claude`, sans srt et sans réseau.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Un dépôt, son commit de base, et un dossier de Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
    base: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-sous-dossier-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", &[("a.txt", "vieux\n"), ("sous/b.txt", "b\n"), (LECON, FAUSSE)]);
        essai.base = essai.git(&["rev-parse", "HEAD"]);
        fs::write(essai.dir.join("lydite").join("profils").join("libre.profil"), "sorte = claude\nmur = demande\n")
            .unwrap();
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn depot(&self) -> PathBuf {
        self.dir.join("depot")
    }

    fn commit(&self, titre: &str, fichiers: &[(&str, &str)]) {
        for (fichier, contenu) in fichiers {
            let chemin = self.depot().join(fichier);
            fs::create_dir_all(chemin.parent().unwrap()).unwrap();
            fs::write(chemin, contenu).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", titre]);
    }

    fn git(&self, args: &[&str]) -> String {
        let mut commande = Command::new("git");
        let sortie = self.a_part(&mut commande).current_dir(self.depot()).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// La commande sans ce que l'environnement de qui lance l'essai lui ferait lire : un dossier personnel de leurre,
    /// jamais créé, et aucune variable de Lydite, de cargo ou d'un dépôt de git.
    fn a_part<'c>(&self, commande: &'c mut Command) -> &'c mut Command {
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande.env("HOME", &leurre).env("USERPROFILE", &leurre).env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .current_dir(self.depot().join("sous"))
            .env("LYDITE_DOSSIER", self.dir.join("lydite"));
        commande
    }

    /// `lydite rehearse libre`, lancé de `sous/`, sur une tâche qui change `a.txt`.
    fn repeter(&self) -> Output {
        self.commit("a", &[("a.txt", "neuf\n")]);
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let plan =
            "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\ntache a\nfichiers : a.txt\n    a\n";
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        let mut commande = self.lydite();
        commande.args(["rehearse", "libre", "--plan"]).arg(self.dir.join("essai.plan"));
        commande.args(["--reference", &reference]).output().unwrap()
    }

    fn nettoyer(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// Une leçon du dépôt : elle a le titre d'une leçon, et rien d'autre de sa forme.
const LECON: &str = ".agents/skills/fausse/SKILL.md";
const FAUSSE: &str = "## What happened\nA.\n";

/// Le refus 6031, en code 2, qui nomme la leçon. Le chemin d'un refus de `lessons` est celui du disque.
fn refusee(sortie: &Output) {
    let erreur = String::from_utf8_lossy(&sortie.stderr).replace('\\', "/");
    assert_eq!(sortie.status.code(), Some(2), "{}", dit(sortie));
    assert!(erreur.starts_with("lydite : 6031 lancer.lecon_mal_formee"), "{}", dit(sortie));
    assert!(erreur.contains(LECON), "{}", dit(sortie));
}

#[test]
fn une_lecon_fausse_arrete_un_lancement_parti_d_un_sous_dossier() {
    let essai = Essai::neuf("lancer");
    refusee(&essai.repeter());
    essai.nettoyer();
}

#[test]
fn lydite_lessons_sur_un_sous_dossier_lit_les_lecons_du_depot() {
    let essai = Essai::neuf("lessons");
    refusee(&essai.lydite().args(["lessons", "."]).output().unwrap());
    // Hors d'un dépôt git, un dossier sans leçon n'en a aucune à lire, sans un mot.
    let dehors = essai.dir.join("dehors");
    fs::create_dir(&dehors).unwrap();
    let sortie = essai.lydite().arg("lessons").arg(&dehors).output().unwrap();
    assert_eq!((sortie.status.code(), sortie.stderr.len()), (Some(0), 0), "{}", dit(&sortie));
    essai.nettoyer();
}
