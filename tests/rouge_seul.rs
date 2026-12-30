//! Le rouge d'abord, vu par `lydite rehearse` sur le binaire : chaque essai que `red` nomme rougit seul sur la base, et
//! un programme introuvable n'est pas un rouge. Sans cargo, sans `claude`, sans srt et sans réseau : le profil demande
//! le mur sans l'exiger, et les preuves sont des `git grep`, que `cmd` et `sh` lisent de même.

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
        let dir = std::env::temp_dir().join(format!("lydite-rouge-seul-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", &[("a.txt", "vieux\n"), ("essai-1.txt", "vieux\n"), ("essai-2.txt", "vieux\n")]);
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

    /// `lydite rehearse libre` sur une tâche `a` qui nomme ces `essais` par `red`, sous cette preuve. La référence les
    /// change et ajoute `fix.txt`, le correctif. Rend la sortie, dont la fin de ligne est `\n`, et le code.
    fn repeter(&self, preuve: &str, essais: &[&str]) -> (String, Option<i32>) {
        let neufs: Vec<(&str, &str)> =
            essais.iter().flat_map(|ligne| ligne.split(' ')).map(|e| (e, "neuf\n")).collect();
        self.commit("a", &[&neufs[..], &[("fix.txt", "neuf\n")]].concat());
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let rouges: String = essais.iter().map(|essai| format!("red : {essai}\n")).collect();
        let plan = format!(
            "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\ntache a\nfichiers : fix.txt {}\n\
             preuve : {preuve}\n{rouges}    Change fix.txt.\n",
            essais.join(" ")
        );
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        let mut commande = self.lydite();
        commande.args(["rehearse", "libre", "--plan"]).arg(self.dir.join("essai.plan"));
        let sortie = commande.args(["--reference", &reference]).output().unwrap();
        assert_eq!(self.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1, "{}", dit(&sortie));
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

/// Une preuve qui réussit si `fichier` porte `texte`. `--untracked` : dans son bac, un fichier neuf n'est pas suivi.
fn porte(texte: &str, fichier: &str) -> String {
    format!("git grep --untracked -q -e {texte} -- {fichier}")
}

const ESSAIS: [&str; 2] = ["essai-1.txt", "essai-2.txt"];

#[test]
fn un_essai_qui_ne_rougit_pas_seul_est_nomme_et_la_tentative_est_rouge() {
    let essai = Essai::neuf("un-des-deux");
    // Sans le correctif, la preuve rougit dès que `essai-1.txt` change ; `essai-2.txt` n'y fait rien.
    let preuve = format!("{} || {}", porte("neuf", "fix.txt"), porte("vieux", ESSAIS[0]));
    let (lignes, code) = essai.repeter(&preuve, &ESSAIS);
    assert_eq!(code, Some(1), "{lignes}");
    let dite =
        "\na: red: red first: the proof passes on the base plus only essai-2.txt: this test does not fail there ";
    assert!(lignes.contains(dite), "{lignes}");
    let remede = ". Each test must fail there alone: name what a test reads after it, on the same line, even when \
                  another test reads it too\n";
    assert!(lignes.contains(remede), "{lignes}");
    essai.nettoyer();
    // Seul nommé, le premier suffit : un seul essai se rejoue une fois, comme avant.
    let essai = Essai::neuf("le-premier");
    let (lignes, code) = essai.repeter(&preuve, &ESSAIS[..1]);
    assert_eq!(code, Some(0), "{lignes}");
    assert!(lignes.contains("\na: red first, with only essai-1.txt:\n"), "{lignes}");
    essai.nettoyer();
}

#[test]
fn deux_essais_qui_rougissent_chacun_seul_passent() {
    let essai = Essai::neuf("les-deux");
    let vieux = format!("({} && {})", porte("vieux", ESSAIS[0]), porte("vieux", ESSAIS[1]));
    let (lignes, code) = essai.repeter(&format!("{} || {vieux}", porte("neuf", "fix.txt")), &ESSAIS);
    assert_eq!(code, Some(0), "{lignes}");
    let dite = "\na: red first, with only essai-1.txt, essai-2.txt, then with each `red` line alone:\n  each test \
                fails alone too: essai-1.txt; essai-2.txt\n";
    assert!(lignes.contains(dite), "{lignes}");
    essai.nettoyer();
}

#[test]
fn un_essai_et_la_donnee_qu_il_lit_tiennent_sur_une_ligne() {
    // La preuve compare l'essai à sa donnée, et veut le correctif s'ils ont changé tous deux ; la donnée seule ne la
    // rougit pas : sur sa propre ligne, elle est refusée.
    let ancien = format!("({} || {})", porte("vieux", ESSAIS[0]), porte("vieux", ESSAIS[1]));
    let preuve = format!("{} || {ancien}", porte("neuf", "fix.txt"));
    let essai = Essai::neuf("sa-donnee");
    let (lignes, code) = essai.repeter(&preuve, &["essai-1.txt essai-2.txt"]);
    assert_eq!(code, Some(0), "{lignes}");
    assert!(lignes.contains("\na: red first, with only essai-1.txt, essai-2.txt:\n"), "{lignes}");
    essai.nettoyer();
    let essai = Essai::neuf("sur-deux-lignes");
    let (lignes, code) = essai.repeter(&preuve, &ESSAIS);
    assert_eq!(code, Some(1), "{lignes}");
    // Les deux qui passent seuls sont nommés.
    let dite = "\na: red: red first: the proof passes on the base plus only essai-1.txt, or only essai-2.txt: ";
    assert!(lignes.contains(dite), "{lignes}");
    essai.nettoyer();
}

#[test]
fn une_donnee_suivie_dans_un_dossier_ignore_se_nomme_avec_son_essai() {
    let essai = Essai::neuf("dossier-ignore");
    fs::create_dir(essai.depot().join("dist")).unwrap();
    // `-f` : la base suit la donnée d'un dossier qu'elle ignore.
    fs::write(essai.depot().join("dist").join("donnee.txt"), "vieux\n").unwrap();
    essai.git(&["add", "-f", "dist/donnee.txt"]);
    essai.commit("dist", &[(".gitignore", "dist/\n")]);
    let essai = Essai { base: essai.git(&["rev-parse", "HEAD"]), ..essai };
    let preuve = format!("{} || {}", porte("neuf", "fix.txt"), porte("vieux", ESSAIS[0]));
    let (lignes, code) = essai.repeter(&preuve, &["essai-1.txt dist/donnee.txt"]);
    assert_eq!(code, Some(0), "{lignes}");
    essai.nettoyer();
}

#[test]
fn deux_essais_rouges_seuls_mais_verts_ensemble_sur_la_base_ne_passent_pas() {
    let essai = Essai::neuf("ensemble");
    // Un essai et la donnée qu'il lit : changés tous deux, ils s'accordent sans le correctif.
    let accord = |texte| format!("({} && {})", porte(texte, ESSAIS[0]), porte(texte, ESSAIS[1]));
    let preuve = format!("{} || {} || {}", porte("neuf", "fix.txt"), accord("vieux"), accord("neuf"));
    let (lignes, code) = essai.repeter(&preuve, &ESSAIS);
    assert_eq!(code, Some(1), "{lignes}");
    let dite = "\na: red: red first: the proof passes on the base plus only essai-1.txt, essai-2.txt: ";
    assert!(lignes.contains(dite), "{lignes}");
    essai.nettoyer();
}

#[test]
fn un_programme_introuvable_n_est_pas_le_rouge_d_un_essai() {
    // Les deux codes d'une coquille qui ne lance pas un programme, puis un code voisin, qui est un rouge ordinaire.
    for (rendu, pris) in [(127, false), (126, false), (125, true)] {
        let essai = Essai::neuf(&format!("code-{rendu}"));
        let preuve = format!("{} || exit {rendu}", porte("neuf", "fix.txt"));
        let (lignes, code) = essai.repeter(&preuve, &ESSAIS[..1]);
        assert_eq!(code, Some(if pris { 0 } else { 1 }), "{rendu} : {lignes}");
        let dite = format!(
            "\na: red: red first: the proof replayed on the base plus only essai-1.txt ended with code {rendu}, \
             which a shell gives when it cannot run a program (it is missing, or not executable), and that is not the \
             red of a test. If this program is what the task adds, make the test itself fail, with `|| exit 1` for \
             example: "
        );
        assert_eq!(lignes.contains(&dite), !pris, "{rendu} : {lignes}");
        essai.nettoyer();
    }
}
