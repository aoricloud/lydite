//! Le texte qu'un plan exige (`exact`), jugé sur ce que git garde de son fichier, vu par `lydite rehearse` sur le
//! binaire. Sans cargo, sans `claude`, sans srt et sans réseau : le profil demande le mur sans l'exiger, et la preuve
//! est un `git grep`, que `cmd` et `sh` lisent de même.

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
        let dir = std::env::temp_dir().join(format!("lydite-exact-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit(
            "base",
            &[("a.txt", "vieux\n"), (".gitignore", "perdu.txt\n"), (".gitattributes", "id.txt ident\n")],
        );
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
            fs::write(self.depot().join(fichier), contenu).unwrap();
        }
        // `-f` : la référence porte aussi le fichier que le dépôt ignore.
        self.git(&["add", "-A", "-f"]);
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
        self.a_part(&mut commande).current_dir(self.depot()).env("LYDITE_DOSSIER", self.dir.join("lydite"));
        commande
    }

    /// `lydite rehearse libre` sur une tâche `a` qui exige `texte` dans `fichier`. La référence change `a.txt` et écrit
    /// `contenu` dans `fichier`. Rend la sortie, dont la fin de ligne est `\n`, et le code.
    fn repeter(&self, fichier: &str, contenu: &str, texte: &str) -> (String, Option<i32>) {
        self.commit("a", &[("a.txt", "neuf\n"), (fichier, contenu)]);
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let plan = format!(
            "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\ntache a\nfichiers : a.txt {fichier}\n\
             exact : {fichier} : {texte}\n    Change a.txt.\n"
        );
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        let mut commande = self.lydite();
        commande.args(["rehearse", "libre", "--plan"]).arg(self.dir.join("essai.plan"));
        let sortie = commande.args(["--reference", &reference]).output().unwrap();
        (String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n"), sortie.status.code())
    }

    fn nettoyer(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn un_texte_exact_dans_un_fichier_que_git_ignore_rougit_la_tentative() {
    let essai = Essai::neuf("ignore");
    let (lignes, code) = essai.repeter("perdu.txt", "le jeton\n", "jeton");
    assert_eq!(code, Some(1), "{lignes}");
    // La tâche n'est pas prise : le texte est dans le bac, et n'irait pas sur la branche.
    let dite = "\na: red: the text that the plan requires is missing from perdu.txt (git does not add it: ";
    assert!(lignes.contains(dite) && lignes.contains("): jeton\n"), "{lignes}");
    assert!(lignes.ends_with("\n0 of 1 tasks pass\n"), "{lignes}");
    essai.nettoyer();
    // Le même texte dans un fichier que git garde passe.
    let essai = Essai::neuf("garde");
    let (lignes, code) = essai.repeter("garde.txt", "le jeton\n", "jeton");
    assert_eq!(code, Some(0), "{lignes}");
    essai.nettoyer();
}

#[cfg(unix)]
#[test]
fn un_texte_exact_vu_a_travers_un_lien_ne_compte_pas() {
    let essai = Essai::neuf("lien");
    // Le lien vise `a.txt`, que la tâche change en « neuf » : le texte se lirait à travers lui.
    std::os::unix::fs::symlink("a.txt", essai.depot().join("lien.txt")).unwrap();
    let (lignes, code) = essai.repeter("lien.txt", "neuf\n", "neuf");
    assert_eq!(code, Some(1), "{lignes}");
    let dite = "missing from lien.txt (it is not an ordinary file for git (mode 120000)): neuf\n";
    assert!(lignes.contains(dite), "{lignes}");
    essai.nettoyer();
}

#[test]
fn un_fichier_suivi_dans_un_dossier_ignore_garde_son_texte() {
    let essai = Essai::neuf("suivi");
    // `git add` met ce fichier à l'index, puis sort en échec : son dossier est ignoré.
    fs::create_dir(essai.depot().join("dist")).unwrap();
    essai.commit("dist", &[("dist/version.txt", "vieux\n"), (".gitignore", "perdu.txt\ndist/\n")]);
    let essai = Essai { base: essai.git(&["rev-parse", "HEAD"]), ..essai };
    let (lignes, code) = essai.repeter("dist/version.txt", "neuf\n", "neuf");
    assert_eq!(code, Some(0), "{lignes}");
    essai.nettoyer();
}

#[test]
fn un_texte_exact_se_lit_dans_ce_que_git_garde_et_non_dans_le_bac() {
    // Sous l'attribut `ident`, git garde `$Id$`, et écrit `$Id: <empreinte> $` dans le bac.
    for (texte, pris) in [("$Id$", true), ("$Id: ", false)] {
        let essai = Essai::neuf(if pris { "ident-garde" } else { "ident-bac" });
        let (lignes, code) = essai.repeter("id.txt", "$Id$\n", texte);
        assert_eq!(code, Some(if pris { 0 } else { 1 }), "{lignes}");
        let dite = format!("\na: red: the text that the plan requires is missing from id.txt: {}\n", texte.trim_end());
        assert_eq!(lignes.contains(&dite), !pris, "{lignes}");
        essai.nettoyer();
    }
}
