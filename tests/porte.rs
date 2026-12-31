//! La porte de la sorte `commande`, constatée sur le binaire : dans cette version, aucune main d'un tel profil ne part
//! (6042), et le refus ne laisse ni fil ni bac. Elle est la dernière chose que `lydite launch` regarde : tout ce qui
//! garde un profil Claude Code garde aussi celui-ci, avant elle. L'épreuve d'un plan, qui ne lance aucune main, passe.
//!
//! Le mur natif est tenu par un faux `bwrap` qui rend 0 sans rien jouer. Le jour où cette porte s'ouvre, ce fichier
//! s'efface.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// La variable que nomme `cle`.
const CLE: &str = "LYDITE_ESSAI_CLE";

/// Un modèle au nom d'un fournisseur, que le profil et le plan nomment.
const MODELE: &str = "Vendeur/Grand_Modele-1.5:libre";

/// Un dépôt d'un commit et d'une référence au-dessus, un plan d'une tâche, et un dossier de Lydite.
struct Essai {
    racine: PathBuf,
    reference: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let racine = std::env::temp_dir().join(format!("lydite-porte-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&racine);
        fs::create_dir_all(racine.join("depot")).unwrap();
        fs::create_dir_all(racine.join("lydite").join("profils")).unwrap();
        fs::create_dir_all(racine.join("personnel")).unwrap();
        // Le programme et le conducteur du profil : lancé par son nom ou par `sh`, l'un ou l'autre poserait sa marque.
        for faux in ["programme", "conducteur"] {
            let marque = racine.join(format!("{faux}-lance"));
            fs::write(racine.join(faux), format!("#!/bin/sh\n: > '{}'\n", marque.display())).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(racine.join(faux), fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let mut essai = Essai { racine, reference: String::new() };
        essai.git(&["init", "-q"]);
        let base = essai.commit("vieux");
        essai.reference = essai.commit("neuf");
        essai.git(&["checkout", "-q", "--detach", &base]);
        essai.ecrire_le_plan(&format!("modele : {MODELE}\nrelance : {MODELE}\n"));
        essai
    }

    /// Le plan d'une tâche, dont ces lignes sont les premières clés : la sixième du fichier, et les suivantes.
    fn ecrire_le_plan(&self, cles: &str) {
        let entete = "plan 1\nobjectif : o\npreuve : exit 0\n\ntache a\n";
        fs::write(self.plan(), format!("{entete}{cles}fichiers : a.txt\n    Change a.\n")).unwrap();
    }

    fn plan(&self) -> PathBuf {
        self.racine.join("p.plan")
    }

    fn dossier(&self) -> PathBuf {
        self.racine.join("lydite")
    }

    fn git(&self, args: &[&str]) -> String {
        let sortie = Command::new("git").current_dir(self.racine.join("depot")).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    fn commit(&self, contenu: &str) -> String {
        fs::write(self.racine.join("depot").join("a.txt"), contenu).unwrap();
        self.git(&["add", "-A"]);
        let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
        self.git(&[&identite[..], &["commit", "-q", "-m", contenu]].concat());
        self.git(&["rev-parse", "HEAD"])
    }

    /// Le profil de cette sorte, avec ces lignes de plus.
    fn commande(&self, plus: &str) -> String {
        format!(
            "sorte = commande\nprogramme = {}\nconducteur = {}\napi = https://api.exemple.test/v1\ncle = {CLE}\n\
             modele = {MODELE}\nprix = {MODELE} 0.30 1.20\nplafond = 0.50\nmur = natif\n{plus}",
            self.racine.join("programme").display(),
            self.racine.join("conducteur").display()
        )
    }

    /// Écrit le profil `nom`, sans l'accepter.
    fn ecrire(&self, nom: &str, texte: &str) {
        fs::write(self.dossier().join("profils").join(format!("{nom}.profil")), texte).unwrap();
    }

    /// Écrit le profil `nom` et l'accepte.
    fn accepter(&self, nom: &str, texte: &str) {
        self.ecrire(nom, texte);
        let sortie = self.lydite(&["accept", nom]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    }

    /// Un faux `bwrap` qui part et rend 0 quoi qu'on lui donne : l'épreuve du mur et chaque preuve sont vertes.
    fn bwrap(&self) -> OsString {
        if !cfg!(windows) {
            return "true".into();
        }
        let chemin = self.racine.join("bwrap.cmd");
        fs::write(&chemin, "@exit /b 0\r\n").unwrap();
        chemin.into_os_string()
    }

    /// `lydite <args>` dans le dépôt, sans rien de l'environnement de qui joue l'essai qui changerait sa réponse : la
    /// clé du fournisseur posée, le faux `bwrap`, et un `claude` qui n'existe pas.
    fn lydite(&self, args: &[&str]) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "CLAUDE", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let personnel = self.racine.join("personnel");
        commande
            .args(args)
            .current_dir(self.racine.join("depot"))
            .env("HOME", &personnel)
            .env("USERPROFILE", personnel);
        commande.env("LYDITE_DOSSIER", self.dossier()).env("LYDITE_CLAUDE", self.racine.join("claude-absent"));
        commande.env("LYDITE_BWRAP", self.bwrap()).env(CLE, "leurre");
        commande
    }

    /// Rien n'est parti et rien ne reste : ni fil, ni verrou, ni consigne, ni bac, ni worktree, ni branche.
    fn rien_n_est_parti(&self) {
        let dossier = noms(&self.dossier());
        assert!(dossier.iter().all(|nom| nom == "profils" || nom == "bacs"), "{dossier:?}");
        if self.dossier().join("bacs").exists() {
            assert_eq!(noms(&self.dossier().join("bacs")), Vec::<String>::new());
        }
        assert_eq!(self.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
        assert_eq!(self.git(&["branch", "--list", "lydite/*"]), "");
        assert!(!self.racine.join("programme-lance").exists() && !self.racine.join("conducteur-lance").exists());
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

/// Les noms de ce que contient un dossier, triés.
fn noms(dir: &Path) -> Vec<String> {
    let entrees = fs::read_dir(dir).unwrap();
    let mut noms: Vec<String> =
        entrees.map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned()).collect();
    noms.sort();
    noms
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// Le refus attendu : le code 2, rien sur stdout, et son numéro en tête de stderr. Rend sa preuve et sa correction.
fn refuse(commande: &mut Command, numero: u16) -> (String, String) {
    let sortie = commande.output().unwrap();
    assert!(sortie.status.code() == Some(2) && sortie.stdout.is_empty(), "{commande:?} : {}", dit(&sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr).into_owned();
    assert!(erreur.starts_with(&format!("lydite : {numero} ")), "{commande:?} : {erreur}");
    let ligne = |debut: &str| erreur.lines().find_map(|ligne| ligne.trim_start().strip_prefix(debut)).unwrap();
    (ligne("seen: ").to_string(), ligne("fix: ").to_string())
}

#[test]
fn aucune_main_de_cette_sorte_ne_part_et_rien_ne_reste() {
    let essai = Essai::neuf("fermee");
    essai.accepter("hermes", &essai.commande(""));
    let plan = essai.plan().display().to_string();
    let gestes: [&[&str]; 5] = [
        &["launch", "hermes", "objectif"],
        &["launch", "hermes", "objectif", "--n", "2", "--verify", "exit 0"],
        &["launch", "hermes", "--plan", &plan],
        &["launch", "hermes", "objectif", "--split", "--verify", "exit 0", "--dry-run"],
        &["launch", "hermes", "--issue", "5", "--split", "--verify", "exit 0"],
    ];
    for geste in gestes {
        let (preuve, correction) = refuse(&mut essai.lydite(geste), 6042);
        let vu = "the profile hermes is of the kind `commande`, and this version starts no hand of this kind";
        assert_eq!(preuve, vu, "{geste:?}");
        // Ce qui reste possible : une autre sorte, ou, sous ce profil-ci, le relire et éprouver un plan.
        assert_eq!(
            correction,
            "Launch under a profile of the kind `claude`. With this one, `lydite profile hermes` shows its main \
             settings, and `lydite rehearse hermes --plan <file> --reference <commit>` plays a plan without a hand."
        );
        essai.rien_n_est_parti();
    }
    // Le même regard voit une marque quand le programme part : son absence ci-dessus n'est pas un mauvais chemin.
    if !cfg!(windows) {
        assert!(Command::new(essai.racine.join("programme")).status().unwrap().success());
        assert!(essai.racine.join("programme-lance").exists());
    }
}

#[test]
fn la_porte_vient_apres_tout_ce_que_le_lancement_garde() {
    let essai = Essai::neuf("ordre");
    let lancer = ["launch", "hermes", "objectif"];
    // Pas accepté, puis changé depuis son accord, ne serait-ce que d'une ligne vide.
    essai.ecrire("hermes", &essai.commande(""));
    refuse(&mut essai.lydite(&lancer), 6011);
    essai.accepter("hermes", &essai.commande(""));
    essai.ecrire("hermes", &essai.commande("\n"));
    refuse(&mut essai.lydite(&lancer), 6012);
    // Une lecture qui montrerait le dossier de Lydite à la main.
    essai.accepter("hermes", &essai.commande(&format!("lecture = {}\n", essai.racine.display())));
    refuse(&mut essai.lydite(&lancer), 6009);
    // La clé absente, même sous un conducteur changé ; celui-ci, avant un mur qui ne part pas ; puis ce mur.
    essai.accepter("hermes", &essai.commande(""));
    let conducteur = essai.racine.join("conducteur");
    let accepte = fs::read(&conducteur).unwrap();
    fs::write(&conducteur, "autre").unwrap();
    let (preuve, correction) = refuse(essai.lydite(&lancer).env_remove(CLE), 6027);
    assert!(preuve.contains(CLE), "{preuve}");
    // Poser la clé ne suffirait pas : la correction le dit, et dit ce qui se joue sans elle.
    assert_eq!(
        correction,
        format!(
            "Launch under a profile of the kind `claude`. Setting {CLE} would not start a hand: this version starts \
             none of the kind `commande` (6042). With it set, `lydite doctor hermes` tries the conductor, without \
             giving it the key. `lydite rehearse hermes --plan <file> --reference <commit>` plays a plan without a \
             hand, and without the key."
        )
    );
    // Posée mais blanche, de même.
    assert_eq!(refuse(essai.lydite(&lancer).env(CLE, " "), 6027).1, correction);
    refuse(essai.lydite(&lancer).env("LYDITE_BWRAP", essai.racine.join("bwrap-absent")), 6012);
    fs::write(&conducteur, accepte).unwrap();
    refuse(essai.lydite(&lancer).env("LYDITE_BWRAP", essai.racine.join("bwrap-absent")), 6028);
    refuse(&mut essai.lydite(&lancer), 6042);
    essai.rien_n_est_parti();
}

#[test]
fn sous_sorte_claude_le_meme_geste_lance_sa_main() {
    let essai = Essai::neuf("claude");
    // Le même mur et le même fournisseur. Le programme n'existe pas : la main se note, puis ne part pas, deux fois.
    let absent = essai.racine.join("claude-absent");
    let claude = format!(
        "sorte = claude\nprogramme = {}\nmur = natif\napi = https://api.exemple.test/v1\ncle = {CLE}\n",
        absent.display()
    );
    essai.accepter("claude", &claude);
    let sortie = essai.lydite(&["launch", "claude", "objectif"]).output().unwrap();
    assert_eq!(sortie.status.code(), Some(1), "{}", dit(&sortie));
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert!(erreur.contains(&format!("cannot start {}", absent.display())), "{erreur}");
    let fil = fs::read_to_string(essai.dossier().join("fil.jsonl")).unwrap();
    assert_eq!(fil.matches(r#""type":"main.lancement""#).count(), 2, "{fil}");
}

#[test]
fn l_epreuve_d_un_plan_passe_sous_cette_sorte_sans_sa_cle() {
    let essai = Essai::neuf("epreuve");
    essai.accepter("hermes", &essai.commande(""));
    essai.accepter("claude", "sorte = claude\nmur = natif\n");
    let fournisseur = format!("api = https://api.exemple.test/v1\ncle = {CLE}\n");
    essai.accepter("claude-ailleurs", &format!("sorte = claude\nmur = natif\n{fournisseur}"));
    let plan = essai.plan().display().to_string();
    let eprouver = |profil| {
        let mut commande = essai.lydite(&["rehearse", profil, "--plan", &plan, "--reference", &essai.reference]);
        commande.env_remove(CLE);
        commande
    };
    // Le plan se tait sur les modèles, comme tout plan écrit à la main, puis nomme celui du fournisseur : il se lit.
    for cles in [String::new(), format!("modele : {MODELE}\nrelance : {MODELE}\n")] {
        essai.ecrire_le_plan(&cles);
        let sortie = eprouver("hermes").output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        assert!(String::from_utf8_lossy(&sortie.stdout).contains("\n1 of 1 tasks pass"), "{}", dit(&sortie));
    }
    // Il ne lance aucune main, et ne regarde pas son conducteur : changé, puis absent, il passe encore.
    let conducteur = essai.racine.join("conducteur");
    fs::write(&conducteur, "autre").unwrap();
    assert_eq!(eprouver("hermes").output().unwrap().status.code(), Some(0));
    fs::remove_file(&conducteur).unwrap();
    assert_eq!(eprouver("hermes").output().unwrap().status.code(), Some(0));
    essai.rien_n_est_parti();
    // Sous un profil Claude Code, même chez un autre fournisseur, et pour `lydite plan`, qui n'a pas de profil, le
    // refus d'aujourd'hui ne bouge pas.
    for mut commande in [eprouver("claude"), eprouver("claude-ailleurs"), essai.lydite(&["plan", &plan])] {
        let (preuve, _) = refuse(&mut commande, 6018);
        let vu = format!("ligne 6 « modele : {MODELE} » : le modèle « {MODELE} » ne s'écrit pas en [a-z0-9.-] sans");
        assert!(preuve.starts_with(&vu), "{preuve}");
    }
    // Un nom que la ligne de commande d'un conducteur prendrait pour une option, ou coupé par un blanc, reste refusé.
    for faux in ["-Vendeur/Modele", "Vendeur Modele", "modele[1m]", "a;b", "a$b"] {
        essai.ecrire_le_plan(&format!("modele : {faux}\n"));
        let (preuve, correction) = refuse(&mut eprouver("hermes"), 6018);
        assert!(preuve.contains(&format!("« {faux} »")) && preuve.contains("[A-Za-z0-9._:/-]"), "{preuve}");
        assert!(correction.contains("[A-Za-z0-9._:/-]"), "{correction}");
    }
}
