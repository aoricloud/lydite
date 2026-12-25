//! La preuve propre d'une tâche, rejouée après chaque fusion suivante, vue par `lydite rehearse` sur le binaire : une
//! tâche qui casse la preuve d'une tâche déjà entrée n'entre pas. Sans cargo, sans `claude`, sans srt et sans réseau :
//! le profil demande le mur sans l'exiger, et les preuves sont des `git grep`, que `cmd` et `sh` lisent de même.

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
        let dir = std::env::temp_dir().join(format!("lydite-preuves-propres-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", "a.txt", "vieux\n");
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

    fn commit(&self, titre: &str, fichier: &str, contenu: &str) {
        fs::write(self.depot().join(fichier), contenu).unwrap();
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
        self.a_part(&mut commande).current_dir(self.depot()).env("LYDITE_DOSSIER", self.dir.join("lydite"));
        commande
    }

    /// `lydite rehearse libre` sur le plan de ces tâches et la référence qu'est la tête du dépôt, lequel revient
    /// ensuite à sa base.
    fn epreuve(&self, taches: &str) -> Output {
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let plan = format!("plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\n{taches}");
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

/// Une tâche à preuve propre : `fichier` porte `texte`. `--untracked` : dans son bac, un fichier neuf n'est pas suivi.
fn tache(id: &str, depend: &str, fichier: &str, texte: &str) -> String {
    format!(
        "tache {id}\ndepend : {depend}\nfichiers : {fichier}\n\
         preuve : git grep --untracked -q -e {texte} -- {fichier}\n    Change {fichier}.\n\n"
    )
}

#[test]
fn une_tache_qui_casse_la_preuve_propre_d_une_tache_entree_n_entre_pas() {
    let essai = Essai::neuf("cassee");
    // `a` ajoute neuf.txt, que sa preuve exige ; `b` en ôte ce qu'elle exige. L'épreuve ne pose que ce que la référence
    // change depuis la base : un fichier ajouté puis effacé n'y serait pas, `b` le réécrit donc.
    essai.commit("a", "neuf.txt", "de-a\n");
    essai.commit("b", "neuf.txt", "de-b\n");
    let plan = tache("a", "", "neuf.txt", "de-a") + &tache("b", "a", "neuf.txt", "de-b");
    let sortie = essai.epreuve(&plan);
    assert_eq!(sortie.status.code(), Some(1), "{}", dit(&sortie));
    let lignes = String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n");
    assert!(lignes.contains("\nb: red: ") && lignes.contains("7008"), "{lignes}");
    assert!(lignes.contains("the proof of task a, replayed after the merge of b: "), "{lignes}");
    assert!(lignes.ends_with("\n1 of 2 tasks pass\n"), "{lignes}");
    essai.nettoyer();
}

#[test]
fn deux_taches_dont_les_preuves_propres_se_tiennent_entrent() {
    let essai = Essai::neuf("tenues");
    essai.commit("a", "de-a.txt", "de-a\n");
    essai.commit("b", "de-b.txt", "de-b\n");
    let plan = tache("a", "", "de-a.txt", "de-a") + &tache("b", "a", "de-b.txt", "de-b");
    let sortie = essai.epreuve(&plan);
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let lignes = String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n");
    assert!(lignes.ends_with("\n2 of 2 tasks pass\n"), "{lignes}");
    essai.nettoyer();
}
