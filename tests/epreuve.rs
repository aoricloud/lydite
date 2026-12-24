//! `lydite rehearse`, joué sur le binaire lui-même : ses codes de sortie, ses refus de ligne de commande, et ce qui ne
//! doit pas rester derrière lui. Sans cargo, sans `claude`, sans srt et sans réseau : le profil demande le mur sans
//! l'exiger, et les preuves sont des `git grep`, que `cmd` et `sh` lisent de même.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Les variables par lesquelles cargo sortirait la compilation du bac : aucune preuve ne les reçoit.
const COMPILATION_AILLEURS: [&str; 3] = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"];

/// La variable que nomme le profil `fournisseur`, et qu'aucun de ces essais ne pose.
const CLE: &str = "LYDITE_ESSAI_CLE_ABSENTE";

/// Un dépôt et sa base, un commit de référence, un plan d'une tâche à côté, et un dossier de Lydite à deux profils
/// acceptés : `libre`, et `fournisseur`, qui nomme une clé.
struct Essai {
    dir: PathBuf,
    reference: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-epreuve-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, reference: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", "a.txt", "vieux\n");
        let base = essai.git(&["rev-parse", "HEAD"]);
        essai.commit("reference", "a.txt", "neuf\n");
        essai.reference = essai.git(&["rev-parse", "HEAD"]);
        essai.git(&["checkout", "-q", "--detach", &base]);
        essai.ecrire_le_plan("neuf");
        let libre = "sorte = claude\nmur = demande\n".to_string();
        let fournisseur = format!("{libre}api = https://api.exemple.test/x\ncle = {CLE}\n");
        for (nom, texte) in [("libre", libre), ("fournisseur", fournisseur)] {
            fs::write(essai.dossier().join("profils").join(format!("{nom}.profil")), texte).unwrap();
            let sortie = essai.lydite().args(["accept", nom]).output().unwrap();
            assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        }
        essai
    }

    fn depot(&self) -> PathBuf {
        self.dir.join("depot")
    }

    fn dossier(&self) -> PathBuf {
        self.dir.join("lydite")
    }

    /// Un plan d'une tâche, dont la preuve cherche `texte` dans `a.txt`.
    fn ecrire_le_plan(&self, texte: &str) {
        let plan = format!(
            "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\n\
             tache a\nfichiers : a.txt\npreuve : git grep -q -e {texte} -- a.txt\n    Change a.\n"
        );
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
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
        self.a_part(&mut commande).current_dir(self.depot()).env("LYDITE_DOSSIER", self.dossier());
        commande
    }

    /// `lydite rehearse <profil>` sur le plan et la référence de l'essai, le dépôt étant le dossier courant.
    fn epreuve(&self, profil: &str) -> Command {
        let mut commande = self.lydite();
        commande.args(["rehearse", profil, "--plan"]).arg(self.dir.join("essai.plan"));
        commande.args(["--reference", &self.reference]);
        commande
    }

    /// Rien ne reste d'une épreuve : ni worktree, ni branche, ni fichier de plus que les profils et leur empreinte,
    /// donc aucun fil.
    fn rien_ne_reste(&self) {
        assert_eq!(self.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
        assert_eq!(self.git(&["branch", "--list", "lydite/*"]), "");
        let mut noms: Vec<String> = fichiers(&self.dossier());
        noms.sort();
        let attendus = ["fournisseur.empreinte", "fournisseur.profil", "libre.empreinte", "libre.profil"];
        assert_eq!(noms, attendus);
    }

    fn nettoyer(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Le nom de chaque fichier sous `dossier`, à toute profondeur.
fn fichiers(dossier: &Path) -> Vec<String> {
    let mut noms = Vec::new();
    for entree in fs::read_dir(dossier).unwrap() {
        let entree = entree.unwrap();
        if entree.path().is_dir() {
            noms.extend(fichiers(&entree.path()));
        } else {
            noms.push(entree.file_name().to_string_lossy().into_owned());
        }
    }
    noms
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// Le refus attendu : le code 2, et le numéro en tête de stderr.
fn refuse(sortie: &Output, numero: u16) {
    assert_eq!(sortie.status.code(), Some(2), "{}", dit(sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.starts_with(&format!("lydite : {numero} ")), "{}", dit(sortie));
}

#[test]
fn l_epreuve_sort_en_0_ou_en_1_et_ne_laisse_rien() {
    let essai = Essai::neuf("codes");
    let sortie = essai.epreuve("libre").output().unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    let lignes = String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n");
    let premiere = format!("plan {} (sha256 ", essai.dir.join("essai.plan").display());
    assert!(lignes.starts_with(&premiere) && lignes.lines().next().unwrap().ends_with(") · profile libre"), "{lignes}");
    assert!(lignes.contains(&format!("· reference {}\n", essai.reference)), "{lignes}");
    assert!(lignes.ends_with("\n1 of 1 tasks pass\n"), "{lignes}");
    essai.rien_ne_reste();
    // Depuis un sous-dossier d'un dépôt où `git diff` ne dirait que ce qui est dessous.
    essai.git(&["config", "diff.relative", "true"]);
    fs::create_dir(essai.depot().join("sous")).unwrap();
    let sortie = essai.epreuve("libre").current_dir(essai.depot().join("sous")).output().unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    essai.rien_ne_reste();
    // Une preuve que la référence ne satisfait pas ; et le dépôt donné par `--repo`, depuis un autre dossier.
    essai.ecrire_le_plan("absent");
    let sortie = essai.epreuve("libre").arg("--repo").arg(essai.depot()).current_dir(&essai.dir).output().unwrap();
    assert_eq!(sortie.status.code(), Some(1), "{}", dit(&sortie));
    let lignes = String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n");
    assert!(lignes.contains("\na: red: ") && lignes.ends_with("\n0 of 1 tasks pass\n"), "{lignes}");
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn une_reference_mauvaise_sort_en_2() {
    let essai = Essai::neuf("reference");
    let mut commande = essai.lydite();
    commande.args(["rehearse", "libre", "--reference", "nimporte", "--plan"]).arg(essai.dir.join("essai.plan"));
    refuse(&commande.output().unwrap(), 6039);
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn un_plan_ne_d_un_rapport_ne_se_joue_pas_sans_un_mur_exige() {
    let essai = Essai::neuf("rapport");
    let hexa = "0123456789abcdef01234567";
    let plan = format!(
        "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\nreport : scan_{hexa} hsf_{hexa}\n\n\
         tache a\nfichiers : a.txt\ncritique : oui\nred : a.txt\npreuve : git grep -q -e neuf -- a.txt\n    Change a.\n"
    );
    fs::write(essai.dir.join("essai.plan"), plan).unwrap();
    refuse(&essai.epreuve("libre").output().unwrap(), 6037);
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn une_variable_de_cargo_qui_partage_la_compilation_ne_passe_pas_a_la_preuve() {
    let essai = Essai::neuf("cargo");
    // L'épreuve d'un plan dont la preuve, celle de la base comme celle de la tâche, rougit si elle reçoit `variable`.
    let jouer = |variable: &str| {
        let preuve =
            if cfg!(windows) { format!("if defined {variable} exit 1") } else { format!("test -z \"${variable}\"") };
        let plan =
            format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\ntache a\nfichiers : a.txt\n    Change a.\n");
        fs::write(essai.dir.join("essai.plan"), plan).unwrap();
        essai.epreuve("libre").env(variable, essai.dir.join("cible")).output().unwrap()
    };
    for variable in COMPILATION_AILLEURS {
        let sortie = jouer(variable);
        assert_eq!(sortie.status.code(), Some(0), "{variable} : {}", dit(&sortie));
        essai.rien_ne_reste();
    }
    // La même preuve voit une variable que Lydite passe, et la base est rouge : son vert plus haut dit quelque chose.
    refuse(&jouer("ESSAI_QUI_PASSE"), 6022);
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn l_epreuve_ne_lit_pas_la_cle_du_fournisseur() {
    let essai = Essai::neuf("cle");
    // La variable n'est pas posée : une vague sous ce profil est refusée, son épreuve se joue.
    let mut vague = essai.lydite();
    vague.args(["launch", "fournisseur", "--plan"]).arg(essai.dir.join("essai.plan"));
    refuse(&vague.output().unwrap(), 6027);
    let sortie = essai.epreuve("fournisseur").output().unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn une_sortie_fermee_n_arrete_pas_l_epreuve_et_rien_ne_reste() {
    let essai = Essai::neuf("fermee");
    let mut enfant = essai.epreuve("libre").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    // Personne ne lit : le tuyau se ferme avant la fin de l'épreuve, comme sous `| head -1`.
    drop(enfant.stdout.take());
    assert_eq!(enfant.wait().unwrap().code(), Some(0));
    essai.rien_ne_reste();
    essai.nettoyer();
}

#[test]
fn une_ligne_de_commande_mal_formee_est_le_refus_1006() {
    let essai = Essai::neuf("ligne");
    for mots in [
        "",
        "--plan p --reference r",
        "libre",
        "libre --plan p",
        "libre --reference r",
        "libre --plan p --reference",
        "libre --plan --reference r",
        "libre --plan p --plan p --reference r",
        "libre --plan p --reference r --pr main",
        "libre --plan p --reference r de-trop",
    ] {
        let sortie = essai.lydite().arg("rehearse").args(mots.split_whitespace()).output().unwrap();
        refuse(&sortie, 1006);
        assert!(sortie.stdout.is_empty(), "{mots} : {}", dit(&sortie));
    }
    // Le mot n'a pas de double français.
    refuse(&essai.lydite().args(["repeter", "libre", "--plan", "p", "--reference", "r"]).output().unwrap(), 1005);
    essai.rien_ne_reste();
    essai.nettoyer();
}
