//! Un fil dont un sceau ne tient plus, joué sur le binaire : `status` et `memory` disent comment repartir, et un
//! lancement, qui continue d'écrire dans ce fil, le dit avant toute main. Aucune main ne part : `LYDITE_CLAUDE` vise un
//! programme absent. Sans srt ni réseau, et les preuves sont des commandes que `cmd` et `sh` lisent de même.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Ce que Lydite dit d'un sceau rompu, quel que soit le lancement : le début de sa ligne.
const ROMPU: &str = "the thread no longer matches the seal of wave ";

/// Ce qu'un lancement ajoute.
const CONTINUE: &str = "a broken seal does not stop a launch, but lydite status shows no wave written to this thread";

/// Un dépôt d'un commit, et un dossier de Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-sceau-rompu-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        let identite = ["-c", "user.name=t", "-c", "user.email=t@t"];
        for args in [&["init", "-q"][..], &[&identite[..], &["commit", "-q", "--allow-empty", "-m", "base"]].concat()] {
            assert!(essai.jouer("git", args).status.success());
        }
        let profil = essai.dir.join("lydite").join("profils").join("libre.profil");
        fs::write(profil, "sorte = claude\nmur = demande\n").unwrap();
        assert_eq!(essai.lydite(&["accept", "libre"]).status.code(), Some(0));
        essai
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

    fn lydite(&self, args: &[&str]) -> Output {
        self.jouer(env!("CARGO_BIN_EXE_lydite"), args)
    }

    /// Une vague d'une copie, dont la main ne part pas : elle s'ouvre, se scelle, et sort en 1.
    fn lancer(&self) -> Output {
        let sortie = self.lydite(&["launch", "libre", "Ecrire a.txt", "--verify", "exit 0"]);
        assert_eq!(sortie.status.code(), Some(1), "{}", erreur(&sortie));
        sortie
    }

    fn fil(&self) -> PathBuf {
        self.dir.join("lydite").join("fil.jsonl")
    }

    /// Une vague scellée, puis un mot changé dans une ligne que son sceau couvre, comme le ferait un éditeur. Rend le
    /// nom de la vague.
    fn rompre(&self) -> String {
        assert!(!erreur(&self.lancer()).contains("seal"), "un fil neuf n'a rien à dire");
        assert!(!erreur(&self.lydite(&["status"])).contains("seal"), "son sceau tient");
        let texte = fs::read_to_string(self.fil()).unwrap();
        assert!(texte.contains("Ecrire a.txt"), "{texte}");
        fs::write(self.fil(), texte.replacen("Ecrire a.txt", "Ecrire b.txt", 1)).unwrap();
        let vague = texte.split("\"vague\":\"").nth(1).unwrap();
        vague.split('"').next().unwrap().to_string()
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Ce que dit la sortie d'erreur, blancs repliés.
fn erreur(sortie: &Output) -> String {
    String::from_utf8_lossy(&sortie.stderr).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn un_sceau_rompu_dit_comment_repartir_et_repartir_marche() {
    let essai = Essai::neuf("repartir");
    let vague = essai.rompre();
    let fil = essai.fil().display().to_string();
    let rappel = "a".repeat(64);
    // Rien sur la sortie, le code 2, et le geste : quoi déplacer, quand, et ce que cela coûte.
    for mots in [&["status"][..], &["status", "--json"], &["memory"], &["memory", "recall", &rappel]] {
        let sortie = essai.lydite(mots);
        let dit = erreur(&sortie);
        assert_eq!((sortie.status.code(), sortie.stdout.len()), (Some(2), 0), "{mots:?} : {dit}");
        assert!(dit.contains(&format!("{ROMPU}{vague}, noted at ")), "{mots:?} : {dit}");
        let geste = format!(
            "  fix: While no launch runs, move {fil} to another folder, and keep it: the next launch starts a new \
             thread. The waves noted so far no longer show, and the spend that the daily quota counts starts again \
             from zero."
        );
        let brut = String::from_utf8_lossy(&sortie.stderr);
        assert!(brut.lines().any(|ligne| ligne == geste), "{mots:?} : {brut}");
        assert!(!dit.contains(CONTINUE), "aucun lancement ici : {dit}");
    }
    // Le geste joué : le fil d'avant est gardé, et le lancement d'après se voit.
    let garde = essai.dir.join("garde.jsonl");
    fs::rename(essai.fil(), &garde).unwrap();
    assert!(!erreur(&essai.lancer()).contains(ROMPU));
    let sortie = essai.lydite(&["status"]);
    assert_eq!(sortie.status.code(), Some(1), "{}", erreur(&sortie));
    assert!(String::from_utf8_lossy(&sortie.stdout).contains("Ecrire a.txt") && !erreur(&sortie).contains(ROMPU));
    assert!(fs::read_to_string(&garde).unwrap().contains("Ecrire b.txt"));
}

#[test]
fn un_lancement_dit_le_sceau_rompu_avant_toute_main_et_continue() {
    let essai = Essai::neuf("lancement");
    let vague = essai.rompre();
    let avant = fs::read(essai.fil()).unwrap();
    // Une base rouge arrête un lancement avant toute main (6022), le découpeur compris : le sceau est déjà dit.
    let plan = essai.dir.join("essai.plan");
    fs::write(&plan, "plan 1\nobjectif : un essai\npreuve : exit 1\n\ntache a\n    Change a.\n").unwrap();
    let plan = plan.to_string_lossy();
    for mots in [&["--plan", &*plan][..], &["Change a.", "--split", "--verify", "exit 1"]] {
        let dit = erreur(&essai.lydite(&[&["launch", "libre"], mots].concat()));
        let place = |texte: &str| dit.find(texte).unwrap_or_else(|| panic!("« {texte} » n'est pas dit : {dit}"));
        assert!(place(&format!("{ROMPU}{vague}, noted at ")) < place(CONTINUE), "{dit}");
        assert!(place(CONTINUE) < place("lydite : 6022 "), "{dit}");
        assert_eq!(dit.matches(ROMPU).count(), 1, "{dit}");
        assert!(dit.contains("fix: While no launch runs, move "), "{dit}");
        assert_eq!(fs::read(essai.fil()).unwrap(), avant, "aucune vague ne s'est ouverte");
    }
    // Ce n'est pas un refus : la vague s'ouvre, dans le même fil, à la suite.
    let dit = erreur(&essai.lancer());
    assert_eq!((dit.matches(ROMPU).count(), dit.matches(CONTINUE).count()), (1, 1), "{dit}");
    let apres = fs::read(essai.fil()).unwrap();
    assert!(apres.starts_with(&avant) && apres.len() > avant.len());
    assert_eq!(essai.lydite(&["status"]).status.code(), Some(2), "et elle ne se voit pas");
    // Une répétition n'écrit pas dans ce fil : elle n'en dit rien.
    let repetition = erreur(&essai.lydite(&["rehearse", "libre", "--plan", &plan, "--reference", "HEAD"]));
    assert!(!repetition.contains(ROMPU), "{repetition}");
    // Le nom de la vague vient de ce fil, que l'on dit réécrit : il n'y écrit pas une ligne à la place de Lydite.
    let texte = fs::read_to_string(essai.fil()).unwrap();
    let (juste, forge) = (format!("\"vague\":\"{vague}\",\"octets\""), "\"vague\":\"1\\n  fix: x\",\"octets\"");
    fs::write(essai.fil(), texte.replace(&juste, forge)).unwrap();
    let dit = String::from_utf8_lossy(&essai.lydite(&["status"]).stderr).into_owned();
    assert!(dit.contains("the seal of wave 1\\n  fix: x, noted at "), "{dit}");
    assert_eq!(dit.matches("\n  fix: ").count(), 1, "{dit}");
    // Un fil d'une autre version ne se juge pas ici : le lancement part, comme avant.
    fs::write(essai.fil(), texte.replacen("\"v\":2", "\"v\":3", 1)).unwrap();
    assert!(!erreur(&essai.lancer()).contains(ROMPU));
}
