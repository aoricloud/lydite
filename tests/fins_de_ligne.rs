//! Les fins de ligne des copies de Lydite, vues par `lydite rehearse` sur le binaire : celles du commit, même chez une
//! personne dont le git en écrit d'autres. Le dépôt de l'essai porte les réglages de cette personne, que Linux suit
//! aussi : `core.autocrlf=true`, celui de Git pour Windows, et `core.eol=crlf`, qui joue la fin de ligne de Windows.
//! Sans cargo, sans `claude`, sans srt et sans réseau : le profil demande le mur sans l'exiger, et les preuves sont des
//! `git grep`, que `cmd` et `sh` lisent de même.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Un dépôt, son commit de base, et un dossier de Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
    base: String,
}

impl Essai {
    /// Un dépôt dont la base a ces `fichiers`. Ses commits gardent les octets que l'essai écrit : les réglages de la
    /// personne ne viennent qu'ensuite ([`Essai::repeter`]).
    fn neuf(nom: &str, fichiers: &[(&str, &str)]) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-fins-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite/profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.git(&["config", "core.autocrlf", "false"]);
        essai.git(&["config", "core.eol", "lf"]);
        essai.commit("base", fichiers);
        essai.base = essai.git(&["rev-parse", "HEAD"]);
        fs::write(essai.dir.join("lydite/profils/libre.profil"), "sorte = claude\nmur = demande\n").unwrap();
        let sortie = essai.jouer(env!("CARGO_BIN_EXE_lydite"), &["accept", "libre"]);
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn commit(&self, titre: &str, fichiers: &[(&str, &str)]) {
        for (fichier, contenu) in fichiers {
            fs::write(self.dir.join("depot").join(fichier), contenu).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", titre]);
    }

    fn git(&self, args: &[&str]) -> String {
        let sortie = self.jouer("git", args);
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// Le programme, joué dans le dépôt, sans ce que l'environnement de qui lance l'essai lui ferait lire : un dossier
    /// personnel de leurre, jamais créé, et aucune variable de Lydite, de cargo ou d'un dépôt de git.
    fn jouer(&self, programme: &str, args: &[&str]) -> Output {
        let mut commande = Command::new(programme);
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande.env("HOME", &leurre).env("USERPROFILE", &leurre).env("CLAUDE_CONFIG_DIR", leurre.join("claude"));
        commande.env("LYDITE_DOSSIER", self.dir.join("lydite"));
        commande.current_dir(self.dir.join("depot")).args(args).output().unwrap()
    }

    /// Chez une personne qui a ces `reglages`, `lydite rehearse` prend chaque tâche du plan, et sa branche finit sur la
    /// référence, la tête du dépôt, qui revient d'abord à sa base.
    fn repeter(&self, reglages: &[(&str, &str)], preuve: &str, taches: &str) {
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        for (cle, valeur) in reglages {
            self.git(&["config", cle, valeur]);
        }
        let plan = self.dir.join("essai.plan");
        fs::write(&plan, format!("plan 1\nobjectif : un essai\npreuve : {preuve}\n\n{taches}")).unwrap();
        let args = ["rehearse", "libre", "--plan", &plan.to_string_lossy(), "--reference", &reference];
        let sortie = self.jouer(env!("CARGO_BIN_EXE_lydite"), &args);
        assert_eq!(sortie.status.code(), Some(0), "{reglages:?} : {}", dit(&sortie));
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

/// Une preuve qui réussit si une ligne de `fichier` finit par `texte` : un retour chariot entre les deux la rougit.
/// `--untracked` : dans son bac, un fichier neuf n'est pas suivi.
fn finit(texte: &str, fichier: &str) -> String {
    format!("git grep --untracked -q -e {texte}$ -- {fichier}")
}

const AUTOCRLF: (&str, &str) = ("core.autocrlf", "true");
const EOL: (&str, &str) = ("core.eol", "crlf");
/// Refuse d'ajouter un fichier dont la conversion ne se défait pas : sous `core.autocrlf=true`, tout fichier en LF.
const SAFECRLF: (&str, &str) = ("core.safecrlf", "true");

#[test]
fn un_bon_travail_reste_vert_quand_le_git_de_la_personne_ecrit_des_crlf() {
    // Un dépôt qui ne dit rien de ses fins de ligne ; un dépôt sous `text=auto`, où `core.eol` choisit encore quand
    // `core.autocrlf` ne le fait pas ; une personne qui refuse aussi les conversions sans retour. La preuve du plan ne
    // lit aucune fin de ligne : seule celle de la tâche en juge.
    let prudente = vec![AUTOCRLF, SAFECRLF];
    for (nom, attributs, reglages) in
        [("rien", "", vec![AUTOCRLF]), ("auto", "* text=auto\n", vec![EOL]), ("prudente", "", prudente)]
    {
        let essai = Essai::neuf(nom, &[(".gitattributes", attributs), ("a.txt", "vieux\n")]);
        essai.commit("a", &[("a.txt", "neuf\n")]);
        let tache = format!("tache a\nfichiers : a.txt\npreuve : {}\n    Change a.txt.\n", finit("neuf", "a.txt"));
        essai.repeter(&reglages, "git grep -q -e . -- a.txt", &tache);
    }
}

#[test]
fn chaque_geste_qui_ecrit_dans_une_copie_y_met_les_fins_de_ligne_du_commit() {
    // `auto.txt` laisse git juger ; `dos.txt` demande des CRLF par son attribut, et les a.
    let attributs = "auto.txt text=auto\ndos.txt text eol=crlf\n";
    let base = [(".gitattributes", attributs), ("a.txt", "vieux\n"), ("auto.txt", "vieux\n"), ("dos.txt", "vieux\n")];
    let essai = Essai::neuf("gestes", &base);
    essai.commit("b", &[("fix.txt", "neuf\n"), ("b.txt", "neuf\n")]);
    fs::create_dir_all(essai.dir.join("essai.plan.files")).unwrap();
    fs::write(essai.dir.join("essai.plan.files/pose.txt"), "pose\n").unwrap();
    // `worktree add` écrit la base dans chaque copie. Le point prend le retour chariot de `dos.txt`.
    let base = [finit("vieux", "a.txt"), finit("vieux", "auto.txt"), finit("vieux.", "dos.txt")].join(" && ");
    // Dans le bac de `a`, `restore` écrit `fix.txt`, et `checkout-index` le fichier posé ; dans la copie de la vague,
    // `merge` les écrit tous deux. Une fois `b` fusionnée, la preuve de `a` y salit `fix.txt`, que `reset --hard` remet
    // avant que se joue celle de `b`.
    let (fix, b) = (finit("neuf", "fix.txt"), finit("neuf", "b.txt"));
    let a = format!("{fix} && {} && ({b} && echo sale> fix.txt || echo vert)", finit("pose", "pose.txt"));
    // Le SHA-256 de « pose » et de sa fin de ligne.
    let empreinte = "992cd4ab6acf6aaff208008dcdca6a449f1c1d4ff3e47aeb98be8343c4879782";
    let taches = format!(
        "tache a\nfichiers : fix.txt pose.txt\nplace : pose.txt : {empreinte}\npreuve : {a}\n    Ajoute fix.\n\n\
         tache b\ndepend : a\nfichiers : b.txt\npreuve : {fix} && {b}\n    Ajoute b.\n"
    );
    essai.repeter(&[AUTOCRLF, EOL], &base, &taches);
}

#[test]
fn un_fichier_que_le_git_de_la_personne_remet_ne_passe_pas_pour_change() {
    // Une main qui remet un fichier comme dans la base joue git sous les réglages de la personne : il y écrit des CRLF.
    // `b.txt` est hors des fichiers de la tâche : vu changé, il la rougirait (7013).
    let essai = Essai::neuf("remis", &[("a.txt", "vieux\n"), ("b.txt", "vieux\n")]);
    essai.commit("a", &[("a.txt", "neuf\n")]);
    let remise = format!("echo x> b.txt && git checkout -q -- b.txt && {}", finit("vieux.", "b.txt"));
    let preuve = format!("{remise} && {}", finit("neuf", "a.txt"));
    let tache = format!("tache a\nfichiers : a.txt\npreuve : {preuve}\n    Change a.txt.\n");
    essai.repeter(&[AUTOCRLF], &finit("vieux", "b.txt"), &tache);
}

#[test]
fn un_fichier_ecrit_en_crlf_garde_ses_octets_jusque_dans_la_branche() {
    // Chez une personne qui ne règle rien, ce qu'une main écrit en CRLF se commite en CRLF : Lydite n'y convertit rien.
    // Cet essai était déjà vert : il garde de `core.autocrlf=input` sur tous les gestes, qui le convertirait.
    let essai = Essai::neuf("dos", &[("a.txt", "vieux\n")]);
    essai.commit("a", &[("dos.txt", "neuf\r\n")]);
    let tache = format!("tache a\nfichiers : dos.txt\npreuve : {}\n    Ajoute dos.txt.\n", finit("neuf.", "dos.txt"));
    essai.repeter(&[], "git grep -q -e . -- a.txt", &tache);
}
