//! La fiche de chaque tâche au fil (`vague.fiche`), jouée sur le binaire lui-même : `lydite launch <profil> --plan
//! <fichier>` sur un dépôt git jetable, avec un dossier de Lydite jetable et un `claude` qui n'existe pas. Chaque main
//! échoue à partir, mais ce qui s'écrit avant son départ est au fil : l'ouverture de la vague, puis le lancement que
//! chaque tentative déclare.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Le SHA-256 d'un fichier vide.
const VIDE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Une racine neuve et vide, à ce test : le dépôt visé et le dossier de Lydite y vivent côte à côte.
fn racine(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-fiche-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let depot = dir.join("depot");
    fs::create_dir(&depot).unwrap();
    let identite = ["-c", "user.name=t", "-c", "user.email=t@exemple.invalid", "-c", "commit.gpgsign=false"];
    let commit = [&identite[..], &["commit", "-q", "--allow-empty", "-m", "init"]].concat();
    for args in [&["init", "-q"][..], &commit] {
        let sortie = Command::new("git").current_dir(&depot).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
    }
    dir
}

/// Le faux srt : il saute `--settings <fichier>`, puis joue la preuve ; `true`, l'épreuve du mur, sort en 0.
fn faux_srt(racine: &Path) -> PathBuf {
    let (nom, corps) = if cfg!(windows) {
        ("faux-srt.cmd", "@echo off\r\nif \"%~5\"==\"true\" exit /b 0\r\n%~5\r\nexit /b %errorlevel%\r\n")
    } else {
        ("faux-srt.sh", "#!/bin/sh\nshift 2\nexec \"$@\"\n")
    };
    let chemin = racine.join(nom);
    fs::write(&chemin, corps).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    chemin
}

/// `lydite <args>` sur le dossier de Lydite de la racine. Le dossier personnel et `CLAUDE_CONFIG_DIR` vont à des
/// leurres : le vrai dossier personnel de l'humain n'est jamais lu, et aucun vrai `claude` ne part.
fn lydite(racine: &Path, args: &[&str]) -> Output {
    let personnel = racine.join("personnel");
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .args(args)
        .current_dir(racine)
        .env("LYDITE_DOSSIER", racine.join("lydite"))
        .env("LYDITE_CLAUDE", racine.join("claude-absent"))
        .env("LYDITE_SRT", racine.join(if cfg!(windows) { "faux-srt.cmd" } else { "faux-srt.sh" }))
        .env("USERPROFILE", &personnel)
        .env("HOME", personnel)
        .env("CLAUDE_CONFIG_DIR", racine.join("config"))
        .env_remove("GH_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME");
    commande.output().unwrap()
}

/// Les lignes du fil de la racine.
fn fil(racine: &Path) -> Vec<String> {
    let texte = fs::read_to_string(racine.join("lydite").join("fil.jsonl")).unwrap();
    texte.lines().map(str::to_string).collect()
}

/// Les lignes de ce type.
fn du_type<'a>(lignes: &'a [String], genre: &str) -> Vec<&'a str> {
    let marque = format!(r#""type":"{genre}""#);
    lignes.iter().map(String::as_str).filter(|ligne| ligne.contains(&marque)).collect()
}

/// Le type d'une ligne.
fn genre(ligne: &str) -> &str {
    ligne.split_once(r#""type":""#).and_then(|(_, reste)| reste.split('"').next()).unwrap_or_default()
}

/// La valeur brute, telle qu'écrite, du champ plat `champ`, dont la valeur ne porte pas de guillemet échappé.
fn champ<'a>(ligne: &'a str, champ: &str) -> Option<&'a str> {
    let (_, reste) = ligne.split_once(&format!(r#""{champ}":"#))?;
    match reste.strip_prefix('"') {
        Some(texte) => texte.split('"').next().map(|dedans| &reste[..dedans.len() + 2]),
        None => reste.split([',', '}']).next(),
    }
}

/// Un profil dont les modèles, les efforts et les chemins protégés ne sont ceux d'aucun défaut.
const PROFIL: &str = "sorte = claude\nmodele = opus\nrelance = haiku\neffort = medium\neffort_relance = xhigh\n\
                      proteges = Cargo.lock, infra/\n";

/// Le profil d'essai, de texte `texte`, accepté.
fn profil(racine: &Path, texte: &str) {
    let profils = racine.join("lydite").join("profils");
    fs::create_dir_all(&profils).unwrap();
    fs::write(profils.join("essai.profil"), texte).unwrap();
    let sortie = lydite(racine, &["accept", "essai"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", String::from_utf8_lossy(&sortie.stderr));
}

#[test]
fn un_plan_ecrit_a_la_main_laisse_la_fiche_de_chaque_tache_avant_tout_depart() {
    let racine = racine("plan");
    faux_srt(&racine);
    profil(&racine, PROFIL);
    let plan = format!(
        "plan 1\nobjectif : o\npreuve : git status\n\n\
         tache a\nmodele : sonnet\nrelance : opus\neffort : low\nfichiers : src/a.rs tests/\ncritique : oui\n\
         sha256 : tests/x.md : {VIDE}\nplace : tests/pose.md : {VIDE}\nred : tests/a.rs\nred : tests/b.rs\n\
         \x20   Écrire a\n\n\
         tache b\n    Écrire b\n\n\
         tache c\ndepend : a\nmodele : haiku\nfichiers : docs/\nred : declared\n    Écrire c\n"
    );
    fs::write(racine.join("a.plan"), plan).unwrap();
    let poses = racine.join("a.plan.files").join("tests");
    fs::create_dir_all(&poses).unwrap();
    fs::write(poses.join("pose.md"), "").unwrap();
    let sortie = lydite(&racine, &["launch", "essai", "--plan", "a.plan", "--repo", "depot"]);
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!(sortie.status.code(), Some(1), "les tâches, sans claude, sont classées : {erreur}");
    let lignes = fil(&racine);

    // L'ouverture, dans l'ordre : chaque tâche est suivie de sa fiche, et rien ne part avant la dernière. Les heures de
    // la preuve de la base, jouée avant la vague, précèdent son lancement.
    let ouverture: Vec<&str> = lignes.iter().map(|ligne| genre(ligne)).take(10).collect();
    let attendue = [
        "vague.ouverte",
        "vague.assemblage",
        "vague.tache",
        "vague.fiche",
        "vague.tache",
        "vague.fiche",
        "vague.tache",
        "vague.fiche",
        "vague.preuve",
        "vague.lancement",
    ];
    assert_eq!(ouverture, attendue, "{lignes:#?}");

    // Le corps de chaque fiche, en entier : les clés de la tâche, à défaut celles du profil.
    let proteges = r#""proteges":".agents/skills/\nCargo.lock\ninfra/","foi":"declare"}"#;
    let attendus = [
        format!(
            concat!(
                r#""main":1,"modele":"sonnet","relance":"opus","effort":"low","effort_relance":"low","#,
                r#""fichiers":"src/a.rs\ntests/","critique":true,"rouge":"tests/a.rs\ntests/b.rs","#,
                r#""empreintes":"tests/x.md {}\ntests/pose.md {}",{}"#
            ),
            VIDE, VIDE, proteges
        ),
        format!(
            concat!(
                r#""main":2,"modele":"opus","relance":"haiku","effort":"medium","effort_relance":"xhigh","#,
                r#""fichiers":null,"critique":false,"rouge":null,"empreintes":"",{}"#
            ),
            proteges
        ),
        format!(
            concat!(
                r#""main":3,"modele":"haiku","relance":"haiku","effort":"medium","effort_relance":"xhigh","#,
                r#""fichiers":"docs/","critique":false,"rouge":"declared","empreintes":"",{}"#
            ),
            proteges
        ),
    ];
    let fiches = du_type(&lignes, "vague.fiche");
    assert_eq!(fiches.len(), 3, "une fiche par tâche : {fiches:#?}");
    let vague = champ(&lignes[0], "vague").unwrap();
    for (fiche, attendu) in fiches.iter().zip(&attendus) {
        assert!(fiche.starts_with(r#"{"v":2,"#), "un type neuf ne change pas `v` : {fiche}");
        let corps = format!(r#""type":"vague.fiche","vague":{vague},{attendu}"#);
        assert!(fiche.ends_with(&corps), "{fiche}\nne finit pas par\n{corps}");
    }

    // Ce que la fiche annonce est ce que chaque tentative déclare ensuite : la première, puis la relance.
    let lancements = du_type(&lignes, "main.lancement");
    assert_eq!(lancements.len(), 4, "a et b, deux tentatives chacune ; c, qui dépend de a, est sautée : {lignes:#?}");
    for lancement in lancements {
        let fiche = fiches.iter().find(|fiche| champ(fiche, "main") == champ(lancement, "main")).unwrap();
        let (modele, effort) = if champ(lancement, "tentative") == Some("1") {
            ("modele", "effort")
        } else {
            ("relance", "effort_relance")
        };
        assert_eq!(champ(fiche, modele), champ(lancement, "modele"), "{fiche}\n{lancement}");
        assert_eq!(champ(fiche, effort), champ(lancement, "effort"), "{fiche}\n{lancement}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn sans_effort_demande_la_fiche_n_en_annonce_aucun() {
    let racine = racine("sans-effort");
    faux_srt(&racine);
    profil(&racine, "sorte = claude\n");
    fs::write(racine.join("a.plan"), "plan 1\nobjectif : o\npreuve : git status\n\ntache a\n    Écrire a\n").unwrap();
    let sortie = lydite(&racine, &["launch", "essai", "--plan", "a.plan", "--repo", "depot"]);
    assert_eq!(sortie.status.code(), Some(1), "{}", String::from_utf8_lossy(&sortie.stderr));
    let lignes = fil(&racine);
    let fiches = du_type(&lignes, "vague.fiche");
    assert_eq!(fiches.len(), 1, "{lignes:#?}");
    let modeles = r#""modele":"sonnet","relance":"sonnet","effort":null,"effort_relance":null,"#;
    assert!(fiches[0].contains(modeles), "{}", fiches[0]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn des_copies_n_ont_pas_de_fiche() {
    let racine = racine("copies");
    faux_srt(&racine);
    profil(&racine, PROFIL);
    let sortie = lydite(&racine, &["launch", "essai", "Dire bonjour", "--n", "2", "--repo", "depot"]);
    assert_eq!(sortie.status.code(), Some(1), "{}", String::from_utf8_lossy(&sortie.stderr));
    let lignes = fil(&racine);
    assert_eq!(du_type(&lignes, "main.lancement").len(), 4, "deux copies, deux tentatives : {lignes:#?}");
    assert!(du_type(&lignes, "vague.tache").is_empty() && du_type(&lignes, "vague.fiche").is_empty(), "{lignes:#?}");
    let _ = fs::remove_dir_all(&racine);
}
