//! `lydite status` pendant un lancement, joué sur le binaire lui-même. Le lancement est tenu par sa preuve, qui attend
//! un fichier avant qu'il n'ait rien écrit au fil : `status` se joue pendant ce temps. Le banc est celui de
//! `tests/vague.rs`, au minimum : un dépôt jetable, un dossier de Lydite jetable hors de lui, un `claude` qui n'existe
//! pas, et le dossier personnel à des leurres.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Le début de la ligne qui dit qu'un lancement court.
const EN_COURS: &str = "A launch is running: ";

/// Une racine neuve et vide, à ce test, dans le dossier temporaire du système : le dépôt visé (`depot`), le dossier de
/// Lydite (`lydite`) et le plan y vivent côte à côte.
fn racine(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-en-cours-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

/// Un dépôt git neuf avec un commit, dans `<racine>/depot`. L'identité du commit passe par `-c`.
fn depot(racine: &Path) {
    let dir = racine.join("depot");
    fs::create_dir_all(&dir).unwrap();
    let identite = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
    let commit = [&identite[..], &["commit", "-q", "--allow-empty", "-m", "init"]].concat();
    for args in [&["init", "-q"][..], &commit] {
        let sortie = Command::new("git").current_dir(&dir).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
    }
}

/// Le binaire sur le dossier de Lydite du test ; le dossier personnel et `CLAUDE_CONFIG_DIR` vont à des leurres sous la
/// racine, jamais créés.
fn lydite(racine: &Path, args: &[&str]) -> Command {
    let personnel = racine.join("personnel");
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .args(args)
        .current_dir(racine)
        .env("LYDITE_DOSSIER", racine.join("lydite"))
        .env("USERPROFILE", &personnel)
        .env("HOME", personnel)
        .env("CLAUDE_CONFIG_DIR", racine.join("config"))
        .env_remove("GH_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME");
    commande
}

/// `lydite status <suite>` : sa sortie et son code. Il ne dit rien sur stderr.
fn status(racine: &Path, suite: &[&str]) -> (String, Option<i32>) {
    let (sortie, code, erreur) = tout_status(racine, suite);
    assert_eq!(erreur, "");
    (sortie, code)
}

/// `lydite status <suite>` : sa sortie, son code, et ce qu'il dit sur stderr.
fn tout_status(racine: &Path, suite: &[&str]) -> (String, Option<i32>, String) {
    let sortie = lydite(racine, &[&["status"][..], suite].concat()).output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr).replace("\r\n", "\n");
    (String::from_utf8(sortie.stdout).unwrap(), sortie.status.code(), erreur)
}

/// Écrit un script exécutable de ces lignes.
fn script(chemin: &Path, lignes: &[String]) {
    let fin = if cfg!(windows) { "\r\n" } else { "\n" };
    fs::write(chemin, lignes.iter().map(|ligne| format!("{ligne}{fin}")).collect::<String>()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(chemin, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Le faux srt des essais : il saute `--settings <fichier>`, puis joue la preuve ; `true`, l'épreuve du mur, sort en 0.
fn faux_srt(racine: &Path) -> PathBuf {
    let (chemin, lignes) = if cfg!(windows) {
        let lignes = ["@echo off", r#"if "%~5"=="true" exit /b 0"#, "%~5", "exit /b %errorlevel%"];
        (racine.join("faux-srt.cmd"), lignes.map(String::from).to_vec())
    } else {
        let lignes = ["#!/bin/sh", "shift 2", r#"exec "$@""#];
        (racine.join("faux-srt.sh"), lignes.map(String::from).to_vec())
    };
    script(&chemin, &lignes);
    chemin
}

/// Une preuve qui pose la marque `demarre`, puis attend que le test pose `libre`, une minute au plus. Rend sa commande.
fn preuve_qui_attend(racine: &Path) -> String {
    let (demarre, libre) = (racine.join("demarre"), racine.join("libre"));
    if cfg!(windows) {
        let bat = racine.join("attendre.bat");
        let lignes = [
            "@echo off".to_string(),
            format!("echo x> \"{}\"", demarre.display()),
            "set /a n=0".to_string(),
            ":boucle".to_string(),
            format!("if exist \"{}\" exit /b 0", libre.display()),
            "set /a n+=1".to_string(),
            "if %n% geq 60 exit /b 1".to_string(),
            "ping -n 2 127.0.0.1 >nul".to_string(),
            "goto boucle".to_string(),
        ];
        script(&bat, &lignes);
        bat.display().to_string()
    } else {
        let sh = racine.join("attendre.sh");
        let lignes = [
            format!("touch '{}'", demarre.display()),
            "n=0".to_string(),
            format!("while [ ! -f '{}' ]; do", libre.display()),
            "  n=$((n + 1))".to_string(),
            "  [ \"$n\" -ge 600 ] && exit 1".to_string(),
            "  sleep 0.1".to_string(),
            "done".to_string(),
        ];
        script(&sh, &lignes);
        format!("sh {}", sh.display())
    }
}

/// Accepte le profil intégré, lance un plan d'une tâche dont la preuve attend, et rend l'enfant dès qu'elle a
/// démarré : il tient alors son dossier, et n'a encore rien écrit au fil.
fn lancement_tenu(racine: &Path) -> Child {
    let accepte = lydite(racine, &["accept", "claude"]).output().unwrap();
    assert_eq!(accepte.status.code(), Some(0), "{}", String::from_utf8_lossy(&accepte.stderr));
    let plan = racine.join("plan.txt");
    let preuve = preuve_qui_attend(racine);
    fs::write(&plan, format!("plan 1\nobjectif : o\npreuve : {preuve}\n\ntache a\n    Écrire a.txt\n")).unwrap();
    let mut enfant = lydite(racine, &["launch", "claude", "--plan"])
        .arg(&plan)
        .arg("--repo")
        .arg(racine.join("depot"))
        .env("LYDITE_CLAUDE", racine.join("claude-absent"))
        .env("LYDITE_SRT", faux_srt(racine))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let debut = Instant::now();
    while !racine.join("demarre").exists() {
        if enfant.try_wait().unwrap().is_some() {
            let sortie = enfant.wait_with_output().unwrap();
            panic!("le lancement est sorti avant sa preuve : {}", String::from_utf8_lossy(&sortie.stderr));
        }
        assert!(debut.elapsed() < Duration::from_secs(60), "la preuve n'a jamais démarré");
        thread::sleep(Duration::from_millis(20));
    }
    enfant
}

/// Libère la preuve et attend la fin du lancement : sa tâche, sans claude, est classée.
fn finir(racine: &Path, enfant: Child) {
    fs::write(racine.join("libre"), "").unwrap();
    let sortie = enfant.wait_with_output().unwrap();
    assert_eq!(sortie.status.code(), Some(1), "{}", String::from_utf8_lossy(&sortie.stderr));
}

/// Un fil écrit à la main : une copie prise et constatée, dont le lancement a noté sa fin sur ce code.
fn ecrire_un_fil_vert(racine: &Path, sorti: i32) {
    let fin = format!(r#""code":{sorti}"#);
    let notes = [
        ("vague.ouverte", r#""n":1,"depot":"/srv/depot","verifier":"make","objectif":"Avant""#),
        ("vague.lancement", r#""version":"0.5.2","plan":null"#),
        ("main.debut", r#""main":1,"tentative":1"#),
        ("main.fin", r#""main":1,"tentative":1,"couleur":"vert","foi":"constate","texte":"fait","verif":null"#),
        ("main.verdict", r#""main":1,"verdict":"prise","foi":"constate""#),
        ("vague.fin", &fin),
    ];
    let lignes: String = (1..)
        .zip(notes)
        .map(|(n, (genre, corps))| {
            format!(
                concat!(
                    r#"{{"v":2,"seance":"s","seq":{n},"instant":"2026-10-31T21:00:0{n}.000Z","origine":"humain","#,
                    r#""origine_foi":"declare","type":"{genre}","vague":"1000_7_0",{corps}}}"#,
                    "\n"
                ),
                n = n,
                genre = genre,
                corps = corps
            )
        })
        .collect();
    fs::create_dir_all(racine.join("lydite")).unwrap();
    fs::write(racine.join("lydite").join("fil.jsonl"), lignes).unwrap();
}

#[test]
fn un_lancement_sorti_en_echec_n_est_pas_vert_meme_si_sa_derniere_vague_l_est() {
    let racine = racine("sorti");
    // Rien n'est rouge à l'écran : la ligne de stderr dit pourquoi le code est 1.
    let pourquoi = |code: i32| match code {
        0 => String::new(),
        code => format!(
            "nothing above is red, but the launch of the last wave ended with code {code}: what stopped it is on its \
             own output\n"
        ),
    };
    for sorti in [0, 1, 2] {
        ecrire_un_fil_vert(&racine, sorti);
        for forme in [&[][..], &["--json"]] {
            let (dit, code, erreur) = tout_status(&racine, forme);
            assert_eq!(code, Some(sorti.min(1)), "{dit}");
            assert_eq!(erreur, pourquoi(sorti), "{dit}");
        }
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_vague_rouge_a_l_ecran_ne_se_redit_pas_sur_stderr() {
    let racine = racine("rouge");
    ecrire_un_fil_vert(&racine, 1);
    let fil = racine.join("lydite").join("fil.jsonl");
    let rouge = fs::read_to_string(&fil).unwrap().replace(r#""verdict":"prise""#, r#""verdict":"classee""#);
    fs::write(&fil, rouge.replace(r#""couleur":"vert""#, r#""couleur":"rouge""#)).unwrap();
    let (dit, code) = status(&racine, &[]);
    assert_eq!(code, Some(1), "{dit}");
    assert!(dit.contains("set aside"), "{dit}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_lancement_qui_n_a_pas_ouvert_sa_vague_se_dit_apres_la_vague_verte_d_avant() {
    let racine = racine("apres-vert");
    depot(&racine);
    ecrire_un_fil_vert(&racine, 0);
    // Aucun lancement ne court : la vague d'avant, verte, sans un mot de plus, et le code 0.
    let (avant, code) = status(&racine, &[]);
    assert!(avant.starts_with("Avant\n") && !avant.contains(EN_COURS), "{avant}");
    assert_eq!(code, Some(0), "{avant}");
    let (objet, code) = status(&racine, &["--json"]);
    assert!(objet.contains(r#""running":false"#), "{objet}");
    assert_eq!(code, Some(0));

    let enfant = lancement_tenu(&racine);
    let (pendant, code) = status(&racine, &[]);
    assert_eq!(code, Some(1), "{pendant}");
    let ligne = pendant.strip_prefix(&avant).unwrap_or_else(|| panic!("la vague d'avant reste dite : {pendant}"));
    assert!(ligne.starts_with(EN_COURS) && ligne.lines().count() == 1, "{pendant}");
    let (objet, code) = status(&racine, &["--json"]);
    assert!(objet.contains(r#""running":true"#), "{objet}");
    assert_eq!(code, Some(1));
    // Le code de la vague d'avant ne se dit pas tant qu'un lancement tient le dossier : c'est lui qui rend 1.
    ecrire_un_fil_vert(&racine, 1);
    assert_eq!(status(&racine, &[]).1, Some(1));
    ecrire_un_fil_vert(&racine, 0);

    finir(&racine, enfant);
    let (apres, _) = status(&racine, &[]);
    assert!(!apres.contains(EN_COURS), "{apres}");
    let _ = fs::remove_dir_all(&racine);
}

#[cfg(unix)]
#[test]
fn la_sortie_d_une_preuve_qu_un_lancement_tue_a_laissee_s_efface_au_lancement_suivant() {
    let racine = racine("tue-en-preuve");
    depot(&racine);
    let sorties = || {
        let entrees = fs::read_dir(racine.join("lydite")).unwrap();
        let noms = entrees.map(|entree| entree.unwrap().file_name().into_string().unwrap());
        noms.filter(|nom| nom.starts_with("verif-") && nom.ends_with(".tmp")).collect::<Vec<_>>()
    };
    // Tué pendant que sa preuve se joue : le journal où elle écrit tout ce qu'elle dit reste.
    let mut enfant = lancement_tenu(&racine);
    enfant.kill().unwrap();
    enfant.wait().unwrap();
    assert_eq!(sorties().len(), 1, "{:?}", sorties());
    // Sa preuve, qui lui survit, finit.
    fs::write(racine.join("libre"), "").unwrap();
    fs::remove_file(racine.join("demarre")).unwrap();
    let suivant = lancement_tenu(&racine);
    finir(&racine, suivant);
    assert!(sorties().is_empty(), "{:?}", sorties());
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn status_live_dit_ou_en_est_le_lancement_puis_perime_ce_qu_un_mort_a_laisse() {
    let racine = racine("live");
    depot(&racine);
    let direct = racine.join("lydite").join("direct.json");
    let aucun = ("No launch is running.\n".to_string(), Some(1));
    assert_eq!(status(&racine, &["--live"]), aucun);

    let mut enfant = lancement_tenu(&racine);
    let (pendant, code) = status(&racine, &["--live"]);
    assert_eq!(code, Some(0), "{pendant}");
    let lignes: Vec<&str> = pendant.lines().collect();
    assert!(lignes[0].starts_with("proof on the base, for ") && lignes[1].starts_with("The launch started "));
    assert_eq!(lignes.len(), 2, "{pendant}");
    let premier = fs::read_to_string(&direct).unwrap();

    // Un second lancement, refusé en 6032, ne touche pas au direct de celui qui tient le dossier.
    let second = lydite(&racine, &["launch", "claude", "o", "--repo"])
        .arg(racine.join("depot"))
        .env("LYDITE_SRT", racine.join(if cfg!(windows) { "faux-srt.cmd" } else { "faux-srt.sh" }))
        .output()
        .unwrap();
    let erreur = String::from_utf8_lossy(&second.stderr);
    assert!(second.status.code() == Some(2) && erreur.contains("6032"), "{erreur}");
    assert_eq!(fs::read_to_string(&direct).unwrap(), premier);

    // Tué, il laisse son fichier : personne ne tient le dossier, et l'étape ne se montre plus. Un enfant du lancement
    // peut tenir le verrou un instant après sa mort (`tests/vague.rs`).
    enfant.kill().unwrap();
    enfant.wait().unwrap();
    let debut = Instant::now();
    let (apres, code) = loop {
        let (dit, code) = status(&racine, &["--live"]);
        if code == Some(1) || debut.elapsed() > Duration::from_secs(30) {
            break (dit, code);
        }
        thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(code, Some(1), "{apres}");
    assert!(apres.starts_with("No launch is running. direct.json is stale: ") && !apres.contains("proof"), "{apres}");
    assert_eq!(fs::read_to_string(&direct).unwrap(), premier, "`status` ne touche à rien");

    // Le lancement d'après remplace ce reste, dit sa propre étape, et retire son fichier en sortant. La preuve
    // orpheline du premier attend encore `libre`, que `finir` pose pour les deux.
    fs::remove_file(racine.join("demarre")).unwrap();
    let enfant = lancement_tenu(&racine);
    assert_eq!(status(&racine, &["--live"]).1, Some(0));
    assert_ne!(fs::read_to_string(&direct).unwrap(), premier);
    finir(&racine, enfant);
    assert_eq!(status(&racine, &["--live"]), aucun);
    let restes: Vec<_> = fs::read_dir(racine.join("lydite")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(!restes.iter().any(|nom| nom.to_string_lossy().starts_with("direct.json")), "{restes:?}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn stop_arrete_le_lancement_en_cours_et_lui_seul() {
    let racine = racine("stop");
    depot(&racine);
    let stop = || {
        let sortie = lydite(&racine, &["stop"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&sortie.stderr), "");
        (String::from_utf8(sortie.stdout).unwrap(), sortie.status.code())
    };
    let ordre = racine.join("lydite").join("profils").join("arret");
    // Sans lancement, rien ne se pose.
    let (dit, code) = stop();
    assert!(code == Some(1) && dit.starts_with("No launch holds this state folder: nothing to stop."), "{dit}");
    assert!(!racine.join("lydite").exists());

    let enfant = lancement_tenu(&racine);
    let (dit, code) = stop();
    assert!(code == Some(0) && dit.starts_with("Stop asked. ") && ordre.exists(), "{dit}");
    // La preuve sur la base joue jusqu'au bout, puis la tâche ne part pas : l'arrêt ne tue rien, et n'attend rien.
    finir(&racine, enfant);
    let (dit, _) = status(&racine, &[]);
    assert!(dit.contains("refused (7024)"), "{dit}");

    // Le lancement d'après oublie l'ordre : sa tâche part, et c'est son `claude` absent qui la classe.
    fs::remove_file(racine.join("libre")).unwrap();
    fs::remove_file(racine.join("demarre")).unwrap();
    let enfant = lancement_tenu(&racine);
    assert!(!ordre.exists());
    finir(&racine, enfant);
    let (dit, _) = status(&racine, &[]);
    assert!(dit.contains("set aside") && !dit.contains("refused (7024)"), "{dit}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_fil_vide_et_un_lancement_en_cours_disent_no_wave_puis_la_ligne() {
    let racine = racine("fil-vide");
    depot(&racine);
    let enfant = lancement_tenu(&racine);
    let (pendant, code) = status(&racine, &[]);
    assert_eq!(code, Some(1), "{pendant}");
    let lignes: Vec<&str> = pendant.lines().collect();
    assert!(matches!(lignes[..], ["no wave", ligne] if ligne.starts_with(EN_COURS)), "{pendant}");
    let (objet, code) = status(&racine, &["--json"]);
    assert!(objet.contains(r#""running":true"#) && objet.contains(r#""launches":[]"#), "{objet}");
    assert_eq!(code, Some(1));
    finir(&racine, enfant);
    let _ = fs::remove_dir_all(&racine);
}
