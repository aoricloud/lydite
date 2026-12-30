//! Ce que Lydite dit d'une base où la vague ne peut pas réussir, joué sur le binaire lui-même : la preuve y est rouge,
//! ou elle y est verte et laisse un changement que git voit, qui passerait dans chaque bac pour le travail de la main.
//! Aucune main ne part : `LYDITE_CLAUDE` vise un programme absent. Sans srt ni réseau : le profil demande le mur sans
//! l'exiger, et les preuves sont des commandes que `cmd` et `sh` lisent de même.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Un dépôt, sa base, un commit de référence qui change `a.txt`, et un dossier de Lydite au profil accepté, `libre`.
struct Essai {
    dir: PathBuf,
    reference: String,
}

impl Essai {
    /// La base suit `a.txt` et `suivi.txt`, et ignore `ignore.txt`.
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-base-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, reference: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", &[("a.txt", "vieux\n"), ("suivi.txt", "tel quel\n"), (".gitignore", "ignore.txt\n")]);
        let base = essai.git(&["rev-parse", "HEAD"]);
        essai.commit("reference", &[("a.txt", "neuf\n")]);
        essai.reference = essai.git(&["rev-parse", "HEAD"]);
        essai.git(&["checkout", "-q", "--detach", &base]);
        let profil = essai.dir.join("lydite").join("profils").join("libre.profil");
        fs::write(profil, "sorte = claude\nmur = demande\n").unwrap();
        let sortie = essai.lydite(&["accept", "libre"]);
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    /// Un plan d'une tâche, `a`, sous la preuve `preuve` ; `cle` est sa ligne `fichiers` ou `preuve`, ou rien.
    fn ecrire_le_plan(&self, preuve: &str, cle: &str) {
        let plan = format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\ntache a\n{cle}    Change a.\n");
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
    }

    fn commit(&self, titre: &str, fichiers: &[(&str, &str)]) {
        for (chemin, contenu) in fichiers {
            fs::write(self.dir.join("depot").join(chemin), contenu).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", titre]);
    }

    fn git(&self, args: &[&str]) -> String {
        let sortie = self.jouer("git", args);
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    fn lydite(&self, args: &[&str]) -> Output {
        self.jouer(env!("CARGO_BIN_EXE_lydite"), args)
    }

    /// Le programme, joué dans le dépôt, sans ce que l'environnement de qui lance l'essai lui ferait lire.
    fn jouer(&self, programme: &str, args: &[&str]) -> Output {
        let mut commande = Command::new(programme);
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande
            .args(args)
            .current_dir(self.dir.join("depot"))
            .env("HOME", &leurre)
            .env("USERPROFILE", &leurre)
            .env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
            .env("LYDITE_DOSSIER", self.dir.join("lydite"))
            .env("LYDITE_CLAUDE", self.dir.join("claude-absent"))
            .output()
            .unwrap()
    }

    fn lancer(&self) -> Output {
        self.lydite(&["launch", "libre", "--plan", &self.dir.join("essai.plan").to_string_lossy()])
    }

    /// Le même objectif sans plan : `--split` éprouve la base avant de lancer son découpeur.
    fn decouper(&self, preuve: &str) -> Output {
        self.lydite(&["launch", "libre", "Change a.", "--split", "--verify", preuve])
    }

    fn repeter(&self) -> Output {
        let plan = self.dir.join("essai.plan");
        self.lydite(&["rehearse", "libre", "--plan", &plan.to_string_lossy(), "--reference", &self.reference])
    }

    /// Le refus 6022, en code 2, avant toute vague : ni worktree, ni branche, ni fil. Rend ce qu'il dit.
    fn refuse(&self, sortie: &Output) -> String {
        assert_eq!(sortie.status.code(), Some(2), "{}", dit(sortie));
        let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
        assert!(erreur.contains("lydite : 6022 lancer.base_rouge"), "{}", dit(sortie));
        assert_eq!(self.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
        assert_eq!(self.git(&["branch", "--list", "lydite/*"]), "");
        assert!(!self.dir.join("lydite").join("fil.jsonl").exists(), "aucune vague ne s'est ouverte");
        erreur
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn une_preuve_qui_laisse_un_fichier_est_refusee_avant_toute_main() {
    let essai = Essai::neuf("laisse");
    // Un fichier neuf que git n'ignore pas ; puis un fichier suivi, que la preuve change : que la tâche ait ou non le
    // droit de le changer, et même si elle a une autre preuve, car une correction jouerait celle-ci.
    let cas = [
        ("rapport.txt", "fichiers : a.txt\n"),
        ("suivi.txt", "fichiers : a.txt suivi.txt\n"),
        ("rapport.txt", "preuve : git grep -q -e neuf -- a.txt\n"),
    ];
    for (laisse, cle) in cas {
        let preuve = format!("echo vu> {laisse}");
        essai.ecrire_le_plan(&preuve, cle);
        for sortie in [essai.lancer(), essai.repeter(), essai.decouper(&preuve)] {
            let erreur = essai.refuse(&sortie);
            assert!(erreur.contains(&format!("\"{laisse}\"")), "le fichier est nommé : {erreur}");
            assert!(erreur.contains(".gitignore"), "{erreur}");
        }
    }
}

#[test]
fn une_base_rouge_dit_ou_la_preuve_se_joue_sauf_sous_un_plafond_refuse_avant_elle() {
    let essai = Essai::neuf("rouge");
    // Verte chez la personne, par un fichier qu'elle n'a pas commité ; rouge dans la copie neuve où Lydite la joue.
    fs::write(essai.dir.join("depot").join("chez-moi.txt"), "la\n").unwrap();
    essai.git(&["grep", "--untracked", "-q", "-e", "la", "--", "chez-moi.txt"]);
    let preuve = "git grep --untracked -q -e la -- chez-moi.txt";
    essai.ecrire_le_plan(preuve, "fichiers : a.txt\n");
    for sortie in [essai.lancer(), essai.decouper(preuve)] {
        let erreur = essai.refuse(&sortie);
        assert!(erreur.contains("fresh copy of the base commit") && erreur.contains(".gitignore"), "{erreur}");
    }
    // Un plafond de lancement qui ne peut pas marcher est refusé avant tout : la preuve sur la base, rouge, ne se joue
    // pas encore. Le `plafond` du profil vaut 20 $, le défaut. Les quatre formes de `launch` passent par là.
    let plan = essai.dir.join("essai.plan").to_string_lossy().into_owned();
    let formes = [
        vec!["launch", "libre", "--plan", &plan],
        vec!["launch", "libre", "Change a.", "--verify", preuve],
        vec!["launch", "libre", "Change a.", "--split", "--verify", preuve],
        vec!["launch", "libre", "--issue", "7", "--split", "--verify", preuve],
    ];
    let bacs = || fs::read_dir(essai.dir.join("lydite").join("bacs")).unwrap().count();
    let avant = bacs();
    for forme in &formes {
        for (plafond, reserve) in [("39.99", "20"), ("100", "19.99")] {
            let sortie = essai.lydite(&[&forme[..], &["--ceiling", plafond, "--review-reserve", reserve]].concat());
            let erreur = String::from_utf8_lossy(&sortie.stderr);
            assert_eq!(sortie.status.code(), Some(2), "{}", dit(&sortie));
            assert!(erreur.contains("lydite : 6044 lancer.plafond_trop_bas"), "{forme:?} : {erreur}");
            assert!(erreur.contains("lydite accept <profile>"), "{erreur}");
            assert!(!essai.dir.join("lydite").join("fil.jsonl").exists() && bacs() == avant, "ni fil, ni bac");
        }
    }
    // Un travail à découper, puis à jouer, demande une main de plus ; à découper seulement, non.
    let quarante = ["--ceiling", "40", "--review-reserve", "20"];
    for forme in &formes[2..] {
        let sortie = essai.lydite(&[&forme[..], &quarante].concat());
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert!(
            erreur.contains("lydite : 6044 ") && erreur.contains("`--ceiling 60.00 --review-reserve 20.00`"),
            "{forme:?} : {erreur}"
        );
    }
    essai.refuse(&essai.lydite(&[&formes[2][..], &["--dry-run"], &quarante].concat()));
    // Un plafond qui suffit laisse le lancement aller jusqu'à la preuve.
    essai.refuse(&essai.lydite(&[&formes[0][..], &["--ceiling", "40", "--review-reserve", "20"]].concat()));
    // Sur une base verte, il se note sur la vague, et `status --json` le dit. Une main qui n'a pas pu partir ne coûte
    // rien : les trois tâches, dont le programme manque, échouent chacune, et aucune n'est refusée au plafond.
    let taches = ["a", "b", "c"].map(|id| format!("tache {id}\n    Change {id}.\n")).concat();
    fs::write(&plan, format!("plan 1\nobjectif : un essai\npreuve : exit 0\n\n{taches}")).unwrap();
    let sortie = essai.lydite(&[&formes[0][..], &["--review-reserve", "20", "--ceiling", "40.50"]].concat());
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!((sortie.status.code(), erreur.matches("set aside: ").count()), (Some(1), 3), "{}", dit(&sortie));
    let objet = String::from_utf8(essai.lydite(&["status", "--json"]).stdout).unwrap();
    let plafond = r#""ceiling":{"micro_dollars":40500000,"review_reserve_micro_dollars":20000000}"#;
    assert!(objet.contains(plafond), "{objet}");
}

#[test]
fn un_reste_que_git_ignore_laisse_partir_la_vague() {
    let essai = Essai::neuf("permis");
    essai.ecrire_le_plan("echo vu> ignore.txt", "fichiers : a.txt\n");
    let sortie = essai.repeter();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    assert_eq!(String::from_utf8_lossy(&sortie.stderr), "");
}
