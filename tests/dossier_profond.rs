//! Un fichier neuf rangé dans un dossier profond, vu par `lydite rehearse` sur le binaire : Lydite l'y voit comme à la
//! racine, qu'il soit l'essai de `red`, qu'`exact` y exige un texte ou que `sha256` l'épingle. Avant sa version 2.56,
//! git oublie presque toujours un tel fichier à `git add`, sans erreur, quand les exclusions de l'état de Claude Code
//! suivent son chemin et que son dossier compte 18 signes ou plus. Un git plus récent ne montre pas ce défaut : ces
//! essais lisent donc aussi, dans la trace de git, que rien n'est exclu de ce geste. Sans cargo, sans `claude`, sans
//! srt et sans réseau : le profil demande le mur sans l'exiger, et les preuves sont des `git grep`, que `cmd` et `sh`
//! lisent de même.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Le fichier neuf : son dossier compte 20 signes.
const NEUF: &str = "crates/format/tests/neuf.txt";

/// Un dépôt à sa base, un commit de référence qui y ajoute `fix.txt`, le correctif, et [`NEUF`], et un dossier de
/// Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
    reference: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-profond-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot/crates/format/tests")).unwrap();
        fs::create_dir_all(dir.join("lydite/profils")).unwrap();
        let mut essai = Essai { dir, reference: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit("base", &[("a.txt", "vieux\n"), ("crates/format/tests/ancien.txt", "vieux\n")]);
        let base = essai.git(&["rev-parse", "HEAD"]);
        essai.commit("a", &[("fix.txt", "neuf\n"), (NEUF, "le jeton\n")]);
        essai.reference = essai.git(&["rev-parse", "HEAD"]);
        essai.git(&["checkout", "-q", "--detach", &base]);
        fs::write(essai.dir.join("lydite/profils/libre.profil"), "sorte = claude\nmur = demande\n").unwrap();
        let sortie = essai.commande(env!("CARGO_BIN_EXE_lydite"), &["accept", "libre"]).output().unwrap();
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
        let sortie = self.commande("git", args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// Le programme, à jouer dans le dépôt, sans ce que l'environnement de qui lance l'essai lui ferait lire : un
    /// dossier personnel de leurre, jamais créé, et aucune variable de Lydite, de cargo ou d'un dépôt de git.
    fn commande(&self, programme: &str, args: &[&str]) -> Command {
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
        commande.current_dir(self.dir.join("depot")).args(args);
        commande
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

/// `lydite rehearse` prend la tâche `a`, qui porte la ligne `cle` au sujet de [`NEUF`], et dit `vu`. Aucun `git add` de
/// ce fichier ne porte d'exclusion.
fn prend(nom: &str, cle: &str, vu: &str) {
    let essai = Essai::neuf(nom);
    let plan = format!(
        "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\ntache a\nfichiers : fix.txt {NEUF}\n\
         preuve : git grep --untracked -q -e neuf -- fix.txt\n{cle}\n    Ajoute fix.txt.\n"
    );
    let chemin = essai.dir.join("essai.plan");
    fs::write(&chemin, plan).unwrap();
    let args = ["rehearse", "libre", "--plan", &chemin.to_string_lossy(), "--reference", &essai.reference];
    let trace = essai.dir.join("trace.txt");
    let sortie = essai.commande(env!("CARGO_BIN_EXE_lydite"), &args).env("GIT_TRACE", &trace).output().unwrap();
    assert_eq!(sortie.status.code(), Some(0), "{cle} : {}", dit(&sortie));
    let lignes = String::from_utf8_lossy(&sortie.stdout).replace("\r\n", "\n");
    assert!(lignes.contains(vu) && lignes.ends_with("\n1 of 1 tasks pass\n"), "{cle} : {lignes}");
    let trace = fs::read_to_string(&trace).unwrap();
    let ajouts: Vec<&str> = trace.lines().filter(|geste| geste.contains("git add ") && geste.contains(NEUF)).collect();
    assert!(!ajouts.is_empty() && ajouts.iter().all(|geste| !geste.contains("exclude")), "{cle} : {ajouts:#?}");
}

#[test]
fn un_essai_neuf_d_un_dossier_profond_se_voit_rougir_d_abord() {
    prend("rouge", &format!("red : {NEUF}"), &format!("\na: red first, with only {NEUF}:\n"));
}

#[test]
fn un_texte_exact_se_trouve_dans_un_fichier_neuf_d_un_dossier_profond() {
    prend("exact", &format!("exact : {NEUF} : jeton"), "\na: merged, ");
}

#[test]
fn une_epingle_tient_sur_un_fichier_neuf_d_un_dossier_profond() {
    // Le SHA-256 de « le jeton » et sa fin de ligne.
    let empreinte = "9fa4c3935095f17f5e56a05b0236131c3854cb49bd90e896aedda8690ae825a3";
    prend("epingle", &format!("sha256 : {NEUF} : {empreinte}"), "\na: merged, ");
}
