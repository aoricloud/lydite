//! Deux silences de Lydite, joués sur le binaire : un chemin accentué sous `.claude/` se nomme tel quel dans un refus,
//! et `lydite lessons` dit ce que git lui refuse au lieu de sortir en 0 sans un mot. Sans `claude`, srt ni réseau.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Une leçon du dépôt : elle a le titre d'une leçon, et rien d'autre de sa forme.
const LECON: &str = ".agents/skills/fausse/SKILL.md";
const FAUSSE: &str = "## What happened\nA.\n";

/// Un dépôt d'un commit, `base`, et un dossier de Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str, fichiers: &[(&str, &str)]) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-accents-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit(fichiers);
        let profil = essai.dir.join("lydite").join("profils").join("libre.profil");
        fs::write(profil, "sorte = claude\nmur = demande\n").unwrap();
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn depot(&self) -> PathBuf {
        self.dir.join("depot")
    }

    fn commit(&self, fichiers: &[(&str, &str)]) {
        for (fichier, contenu) in fichiers {
            let chemin = self.depot().join(fichier);
            fs::create_dir_all(chemin.parent().unwrap()).unwrap();
            fs::write(chemin, contenu).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "essai"]);
    }

    fn git(&self, args: &[&str]) {
        let sortie = self.a_part("git").args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
    }

    /// Le programme, dans le dépôt, sans ce que l'environnement et la configuration de git de qui lance l'essai lui
    /// feraient lire : un dossier personnel de leurre, jamais créé, et git en anglais.
    fn a_part(&self, programme: &str) -> Command {
        let mut commande = Command::new(programme);
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande.current_dir(self.depot()).env("LC_ALL", "C").env("GIT_CONFIG_NOSYSTEM", "1");
        commande.env("HOME", &leurre).env("USERPROFILE", &leurre).env("CLAUDE_CONFIG_DIR", leurre.join("claude"));
        commande
    }

    fn lydite(&self) -> Command {
        let mut commande = self.a_part(env!("CARGO_BIN_EXE_lydite"));
        commande.env("LYDITE_DOSSIER", self.dir.join("lydite")).env("LYDITE_CLAUDE", self.dir.join("claude-absent"));
        commande
    }

    /// `lydite lessons .`, joué dans ce dossier ; `autre` : git voit le dépôt au nom d'un autre propriétaire.
    fn lecons(&self, dossier: PathBuf, autre: bool) -> Output {
        let mut commande = self.lydite();
        if autre {
            // La variable des essais de git même : aucun essai n'a le droit de donner un dossier à quelqu'un d'autre.
            commande.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        }
        commande.current_dir(dossier).args(["lessons", "."]).output().unwrap()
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
fn un_chemin_accentue_sous_claude_se_nomme_tel_quel() {
    let essai = Essai::neuf("nom", &[("a.txt", "a\n")]);
    // La preuve sort de la branche `garde` un fichier que la base n'a pas : elle le laisse dans sa copie (6022).
    essai.git(&["checkout", "-q", "-b", "garde"]);
    essai.commit(&[(".claude/règles/à garder.md", "x\n")]);
    essai.git(&["checkout", "-q", "main"]);
    let plan = essai.dir.join("essai.plan");
    let preuve = "git checkout -q garde -- .claude";
    fs::write(&plan, format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\ntache a\n    Change a.\n")).unwrap();
    let sortie = essai.lydite().args(["launch", "libre", "--plan"]).arg(&plan).output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains("lydite : 6022 "), "{}", dit(&sortie));
    assert!(erreur.contains("in its copy: \".claude/règles/à garder.md\""), "{}", dit(&sortie));
}

#[test]
fn lydite_lessons_dit_ce_que_git_refuse() {
    let essai = Essai::neuf("lecons", &[("sous/b.txt", "b\n"), (LECON, FAUSSE)]);
    let (depot, sous) = (essai.depot(), essai.depot().join("sous"));
    let refus = |sortie: &Output, code: &str, vu: &str| {
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{}", dit(sortie));
        assert!(erreur.starts_with(&format!("lydite : {code} ")) && erreur.contains(vu), "{}", dit(sortie));
    };
    // Le témoin : du sous-dossier, la leçon de la racine se lit.
    refus(&essai.lecons(sous.clone(), false), "6031", "fausse");
    // Le dépôt d'un autre propriétaire : git refuse d'en dire la racine. La racine elle-même se lit sans git.
    refus(&essai.lecons(sous.clone(), true), "6006", "dubious ownership");
    refus(&essai.lecons(depot.clone(), true), "6031", "fausse");
    // Un git qui ne part pas ne dit pas non plus la racine.
    let sans_git = essai.lydite().current_dir(&sous).env("PATH", "").args(["lessons", "."]).output().unwrap();
    refus(&sans_git, "6006", "cannot start git");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        // Par un lien vers le sous-dossier : le `.git` se cherche au-dessus du dossier visé.
        let (lien, skills) = (essai.dir.join("lien"), depot.join(".agents").join("skills"));
        symlink(&sous, &lien).unwrap();
        let mut par_le_lien = essai.lydite();
        par_le_lien.env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1").arg("lessons").arg(&lien);
        refus(&par_le_lien.output().unwrap(), "6006", "dubious ownership");
        // Un dossier de leçons fermé n'est pas un dossier absent. Root ouvre tout : ce cas se saute alors, et le dit.
        fs::set_permissions(&skills, fs::Permissions::from_mode(0o000)).unwrap();
        let ferme = fs::read_dir(&skills).is_err().then(|| essai.lecons(sous.clone(), false));
        fs::set_permissions(&skills, fs::Permissions::from_mode(0o755)).unwrap();
        match ferme {
            Some(sortie) => refus(&sortie, "6006", "reading the lessons "),
            None => eprintln!("cas sauté : ce processus lit un dossier en mode 000 (root ?)"),
        }
    }
    // Des leçons qui ne se lisent pas : dites du sous-dossier comme de la racine.
    let agents = depot.join(".agents");
    fs::remove_dir_all(agents.join("skills")).unwrap();
    fs::write(agents.join("skills"), "x").unwrap();
    for dossier in [&depot, &sous] {
        refus(&essai.lecons(dossier.clone(), false), "6006", "reading the lessons ");
    }
    // Aucune leçon à la racine, et elle le dit d'elle-même : rien à lire, sans un mot, même si git refuse ce dépôt.
    let muet =
        |sortie: &Output| assert_eq!((sortie.status.code(), sortie.stderr.len()), (Some(0), 0), "{}", dit(sortie));
    fs::remove_dir_all(&agents).unwrap();
    muet(&essai.lecons(depot.clone(), true));
    muet(&essai.lecons(sous.clone(), false));
    // Un dépôt posé dans ce dépôt : la racine est la sienne, non celle du dessus.
    fs::create_dir_all(depot.join("dedans").join(".git")).unwrap();
    muet(&essai.lecons(depot.join("dedans"), true));
    // Un dépôt cassé : git en dit ce qu'il dit d'un dossier hors de tout dépôt.
    fs::remove_file(depot.join(".git").join("HEAD")).unwrap();
    refus(&essai.lecons(sous, false), "6006", "not a git repository");
    // Une copie dont le dépôt a disparu : son `.git` est un fichier. Les mots de git changent avec sa version.
    let copie = essai.dir.join("copie");
    fs::create_dir_all(copie.join("sous")).unwrap();
    fs::write(copie.join(".git"), "gitdir: absent\n").unwrap();
    refus(&essai.lecons(copie.join("sous"), false), "6006", "git rev-parse in ");
    // Hors d'un dépôt : aucune leçon à lire, sans un mot.
    let dehors = essai.dir.join("dehors");
    fs::create_dir(&dehors).unwrap();
    muet(&essai.lecons(dehors, false));
}
