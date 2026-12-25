//! Ce qu'une preuve sans mur laisse en marche meurt avec elle : la preuve d'après, jouée sur un autre code, ne trouve
//! plus le serveur de celle d'avant. Joué sur le binaire par `lydite rehearse`, sous un profil qui demande le mur sans
//! l'exiger, sans cargo, sans `claude`, sans srt et sans réseau. Sous Linux seulement : ailleurs, rien ne le tue.
#![cfg(target_os = "linux")]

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
        let dir = std::env::temp_dir().join(format!("lydite-restes-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        let verifier = VERIFIER.replace("@PIDS@", &essai.dir.join("pids").to_string_lossy());
        essai.commit("base", &[("a.txt", "vieux\n"), ("verifier.sh", &verifier)]);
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

    /// `lydite rehearse libre` sur une tâche qui change `a.txt`.
    fn repeter(&self) -> Output {
        self.commit("a", &[("a.txt", "neuf\n")]);
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let plan = "plan 1\nobjectif : un essai\npreuve : sh verifier.sh\n\ntache a\nfichiers : a.txt\n    a\n";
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

/// La preuve : elle échoue si le programme qu'un jeu d'avant a laissé tourne encore (cinq secondes lui sont données
/// pour finir de mourir, et un mort que personne n'a relevé ne compte pas), puis laisse le sien en arrière-plan.
const VERIFIER: &str = "\
tourne() { [ -r /proc/$1/stat ] && ! grep -q ') Z ' /proc/$1/stat; }
for pid in $(cat '@PIDS@' 2> /dev/null); do
  n=0
  while tourne $pid && [ $n -lt 50 ]; do sleep 0.1; n=$((n + 1)); done
  if tourne $pid; then echo \"$pid tourne encore\"; exit 1; fi
done
sleep 300 > /dev/null 2>&1 &
echo $! >> '@PIDS@'
";

#[test]
fn ce_qu_une_preuve_sans_mur_laisse_en_marche_ne_voit_pas_la_preuve_d_apres() {
    let essai = Essai::neuf("serveur");
    let sortie = essai.repeter();
    // Ce que l'essai a pu laisser meurt ici, qu'il passe ou non.
    let pids = fs::read_to_string(essai.dir.join("pids")).unwrap_or_default();
    let _ = Command::new("kill").arg("-KILL").args(pids.split_whitespace()).output();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    // La base, le travail de la tâche, puis la fusion : trois jeux, trois programmes laissés.
    assert_eq!(pids.lines().count(), 3, "{}", dit(&sortie));
    essai.nettoyer();
}
