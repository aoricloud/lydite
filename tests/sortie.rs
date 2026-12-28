//! La sortie d'une commande dont c'est tout le rendu (`lydite plan`, `lydite profile`…), quand elle ne s'écrit pas : un
//! tube que plus personne ne lit (`| head`) n'est pas une faute, et la commande rend le code qu'elle rend lue ; toute
//! autre écriture ratée est le refus 6006 (`status` et `wait` en texte la taisent). Une vague entière que plus personne
//! ne lit s'essaie dans `relecture.rs`, et `launch --split --dry-run` dans `decoupage.rs`.
//! `kraken` tourne sur un dossier jetable, avec un `claude`, un `gh` et un `srt` qui n'existent pas.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Une racine neuve et vide, à ce test : le dossier de Kraken (`lydite`) et le plan y vivent.
fn racine(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-sortie-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

/// Les commandes dont la sortie est tout le rendu, et le code qu'elles rendent lues : `doctor` dit ce qui manque.
fn commandes(racine: &Path) -> Vec<(Vec<String>, i32)> {
    // Deux tâches qui partagent un fichier : `lydite plan` écrit donc une ligne, l'attente qu'il ajoute.
    let plan = racine.join("plan.txt");
    let taches = "tache a\nfichiers : a.txt\n    Écrire a.txt\n\ntache b\nfichiers : a.txt\n    Écrire a.txt\n";
    fs::write(&plan, format!("plan 1\nobjectif : o\npreuve : git status\n\n{taches}")).unwrap();
    let rapport = concat!(env!("CARGO_MANIFEST_DIR"), "/src/coeur/constats/exemples/00-juste.json");
    let commande = |mots: &[&str], code| (mots.iter().map(|mot| mot.to_string()).collect(), code);
    vec![
        commande(&[], 0),
        commande(&["--help"], 0),
        commande(&["--version"], 0),
        commande(&["skill"], 0),
        commande(&["accept", "claude"], 0),
        commande(&["profile", "claude"], 0),
        commande(&["plan", plan.to_str().unwrap()], 0),
        commande(&["findings", rapport], 0),
        commande(&["doctor"], 1),
    ]
}

/// La commande `lydite <args>`, jouée dans la racine : le dossier de Kraken, le dossier personnel et ceux de connexion
/// sont sous elle.
fn kraken(racine: &Path, args: &[String]) -> Command {
    let personnel = racine.join("personnel");
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .args(args)
        .current_dir(racine)
        .env("LYDITE_DOSSIER", racine.join("lydite"))
        .env("LYDITE_CLAUDE", racine.join("claude-absent"))
        .env("LYDITE_GH", racine.join("gh-absent"))
        .env("LYDITE_SRT", racine.join("srt-absent"))
        .env("USERPROFILE", &personnel)
        .env("HOME", personnel)
        .env("CLAUDE_CONFIG_DIR", racine.join("config"))
        .env_remove("GH_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME");
    commande
}

fn dit(sortie: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr))
}

#[test]
fn une_commande_que_plus_personne_ne_lit_rend_le_code_qu_elle_rend_lue() {
    let racine = racine("fermee");
    for (args, code) in commandes(&racine) {
        let lue = kraken(&racine, &args).output().unwrap();
        // Le témoin : la commande écrit bien sur sa sortie quand on la lit.
        assert!(lue.status.code() == Some(code) && !lue.stdout.is_empty(), "{args:?} : {}", dit(&lue));
        let (lecteur, ecrivain) = std::io::pipe().unwrap();
        drop(lecteur);
        let non_lue = kraken(&racine, &args).stdout(Stdio::from(ecrivain)).output().unwrap();
        assert_eq!(non_lue.status.code(), Some(code), "{args:?} : {}", dit(&non_lue));
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_refus_que_personne_ne_lit_sort_encore_en_2() {
    let racine = racine("refus");
    let args = ["profile".to_string(), "absent".to_string()];
    let lue = kraken(&racine, &args).output().unwrap();
    assert!(lue.status.code() == Some(2) && !lue.stderr.is_empty(), "{}", dit(&lue));
    let (lecteur, ecrivain) = std::io::pipe().unwrap();
    drop(lecteur);
    let non_lue = kraken(&racine, &args).stderr(Stdio::from(ecrivain)).output().unwrap();
    assert_eq!(non_lue.status.code(), Some(2), "{}", dit(&non_lue));
    let _ = fs::remove_dir_all(&racine);
}

#[cfg(target_os = "linux")]
#[test]
fn une_commande_dont_le_rendu_ne_s_ecrit_pas_le_refuse_en_6006() {
    let racine = racine("pleine");
    for (args, _) in commandes(&racine) {
        // Toute écriture y rate comme sur un disque plein.
        let plein = fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
        let sortie = kraken(&racine, &args).stdout(plein).output().unwrap();
        assert_eq!(sortie.status.code(), Some(2), "{args:?} : {}", dit(&sortie));
        assert!(dit(&sortie).contains("lydite : 6006 "), "{args:?} : {}", dit(&sortie));
    }
    let _ = fs::remove_dir_all(&racine);
}
