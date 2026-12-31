//! `lydite doctor`, joué sur le binaire lui-même, avec de faux programmes que rien de l'humain ne remplace.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Le binaire, dont le dossier personnel et `CLAUDE_CONFIG_DIR` vont à des leurres sous le dossier temporaire, jamais
/// créés : posés sur l'enfant seul, ils ne touchent pas le processus du test, et le vrai dossier personnel de l'humain
/// n'est jamais lu.
fn kraken() -> Command {
    let leurres = std::env::temp_dir().join(format!("lydite-doctor-leurres-{}", std::process::id()));
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .env("USERPROFILE", leurres.join("personnel"))
        .env("HOME", leurres.join("personnel"))
        .env("CLAUDE_CONFIG_DIR", leurres.join("config"));
    commande
}

/// Un faux programme dans `dir` : sous Windows un `.bat`, ailleurs un script `#!/bin/sh` exécutable. Il dit une ligne
/// et rend le code qu'on lui donne. Rend son chemin.
fn faux(dir: &Path, nom: &str, code: u8) -> OsString {
    if cfg!(windows) {
        let chemin = dir.join(format!("{nom}.bat"));
        fs::write(&chemin, format!("@echo off\r\necho {nom} 9.9\r\nexit /b {code}\r\n")).unwrap();
        chemin.into_os_string()
    } else {
        let chemin = dir.join(nom);
        fs::write(&chemin, format!("#!/bin/sh\n[ \"$1\" = --chauffe ] && exit 0\necho '{nom} 9.9'\nexit {code}\n"))
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
            chauffer(&chemin);
        }
        chemin.into_os_string()
    }
}

/// Lance le script qu'on vient d'écrire, sans rien jouer (`--chauffe`), jusqu'à ce qu'il parte : un autre test qui
/// lance un processus au même instant tient un moment le descripteur d'écriture du script, et son `exec` rend alors
/// « Text file busy ». Le délai est un garde-fou, non une attente.
#[cfg(unix)]
fn chauffer(chemin: &Path) {
    // Ses imports vivent ici : sous Windows, où `chauffer` n'existe pas, ils seraient inutilisés.
    use std::process::Stdio;
    use std::thread;
    use std::time::{Duration, Instant};
    let debut = Instant::now();
    loop {
        let lancement = Command::new(chemin).arg("--chauffe").stdin(Stdio::null()).stdout(Stdio::null()).status();
        match lancement {
            Err(e)
                if e.kind() == std::io::ErrorKind::ExecutableFileBusy && debut.elapsed() < Duration::from_secs(30) =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            autre => return assert!(autre.unwrap().success(), "{} ne chauffe pas", chemin.display()),
        }
    }
}

/// Un dossier neuf et vide, à ce test, dans le dossier temporaire du système.
fn neuf(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-doctor-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    dir
}

/// Un dossier de Lydite neuf, et s'il est assez court : son chemin tient dans les 51 octets que le socket de pont d'un
/// bac laisse (`doctor` le refuse au-delà, hors de Windows). Le dossier temporaire du système, s'il est assez court,
/// sinon `/tmp`, sinon un dossier long, dans le dossier temporaire : un système dont le dossier temporaire est long, et
/// où `/tmp` ne s'écrit pas, n'a aucun dossier court à donner.
fn dossier_de_lydite(nom: &str) -> (PathBuf, bool) {
    let nom = format!("ld-{nom}-{}", std::process::id());
    for candidat in [std::env::temp_dir(), PathBuf::from("/tmp")] {
        let dir = candidat.join(&nom);
        let _ = fs::remove_dir_all(&dir);
        let court = cfg!(windows) || dir.as_os_str().as_encoded_bytes().len() <= 51;
        if court && fs::create_dir(&dir).is_ok() {
            return (dir, true);
        }
    }
    let dir = std::env::temp_dir().join(nom);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    (dir, false)
}

/// Joue git dans ce dossier, avec une identité de passage : le dépôt jetable n'a pas de configuration.
fn git(dir: &Path, args: &[&str]) {
    let identite = ["-c", "user.name=t", "-c", "user.email=t@t"];
    let sortie = Command::new("git").current_dir(dir).args(identite).args(args).output().unwrap();
    assert!(sortie.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&sortie.stderr));
}

/// Les trois faux programmes, tous à 0, dans `dir`, posés sur la commande : `LYDITE_GH`, `LYDITE_CLAUDE`, `LYDITE_SRT`.
fn avec_les_faux<'a>(commande: &'a mut Command, dir: &Path) -> &'a mut Command {
    commande
        .env("LYDITE_GH", faux(dir, "gh", 0))
        .env("LYDITE_CLAUDE", faux(dir, "claude", 0))
        .env("LYDITE_SRT", faux(dir, "srt", 0))
}

/// Les lignes que la commande a écrites sur stdout, et son code de sortie. Rien sur stderr : `doctor` n'est jamais un
/// refus (code 2) tant que la ligne se lit.
fn jouer(commande: &mut Command) -> (Vec<String>, i32) {
    let Output { status, stdout, stderr } = commande.output().unwrap();
    let erreur = String::from_utf8_lossy(&stderr);
    assert!(erreur.is_empty(), "{commande:?} écrit sur stderr : {erreur}");
    let lignes = String::from_utf8_lossy(&stdout).lines().map(str::to_string).collect();
    (lignes, status.code().unwrap())
}

/// Un dossier de Lydite court qui n'existe pas : `doctor` n'écrit rien, il ne le crée pas.
fn dossier_absent(nom: &str, dir: &Path) -> PathBuf {
    if cfg!(windows) { dir.join("absent") } else { PathBuf::from(format!("/ld-{nom}-{}", std::process::id())) }
}

#[test]
fn doctor_sort_en_0_et_finit_sur_ready_quand_tout_est_la() {
    let dir = neuf("pret");
    let dossier = dossier_absent("pret", &dir);
    let (lignes, code) = jouer(avec_les_faux(kraken().arg("doctor").env("LYDITE_DOSSIER", &dossier), &dir));
    assert_eq!(code, 0, "{lignes:?}");
    assert_eq!(lignes.last().map(String::as_str), Some("ready"), "{lignes:?}");
    assert!(lignes.iter().any(|ligne| ligne == "ok gh: logged in"), "{lignes:?}");
    assert!(lignes.iter().any(|ligne| ligne == "ok claude login: signed in"), "{lignes:?}");
    let creation = format!("ok state folder: {} (created at the first launch)", dossier.display());
    assert!(lignes.contains(&creation), "{lignes:?}");
    assert!(!dossier.exists(), "doctor a créé {}", dossier.display());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn doctor_ne_donne_pas_une_variable_qui_nomme_un_descripteur() {
    // Joué partout, Windows compris ; `tests/numeros.rs` regarde chaque autre porte, sous Linux.
    let dir = neuf("numeros");
    let notes = dir.join("notes.txt");
    let mut commande = kraken();
    avec_les_faux(commande.arg("doctor").env("LYDITE_DOSSIER", dossier_absent("numeros", &dir)), &dir);
    // Ce `gh` note ses variables, puis fait comme l'autre.
    let gh = dir.join(if cfg!(windows) { "gh.bat" } else { "gh" });
    let (debut, note) = if cfg!(windows) { ("@echo off\r\n", "set") } else { ("--chauffe ] && exit 0\n", "env") };
    let texte = fs::read_to_string(&gh).unwrap();
    assert!(texte.contains(debut), "{texte}");
    let fin = if cfg!(windows) { "\r\n" } else { "\n" };
    fs::write(&gh, texte.replace(debut, &format!("{debut}{note} >> \"{}\"{fin}", notes.display()))).unwrap();
    #[cfg(unix)]
    chauffer(&gh);
    let recues = [("GIT_TRACE_ESSAI_TROIS", "3"), ("NODE_CHANNEL_FD", "3"), ("GIT_TRACE_ESSAI_DEUX", "2")];
    jouer(commande.envs(recues));
    let vues = fs::read_to_string(&notes).unwrap();
    let vue = |nom: &str| vues.lines().any(|ligne| ligne.starts_with(&format!("{nom}=")));
    assert_eq!(recues.map(|(nom, _)| vue(nom)), [false, false, true], "{vues}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn un_gh_qui_n_existe_pas_est_un_manque_et_le_code_1() {
    let dir = neuf("sans-gh");
    let dossier = dossier_absent("sans-gh", &dir);
    let mut commande = kraken();
    avec_les_faux(commande.arg("doctor").env("LYDITE_DOSSIER", &dossier), &dir);
    commande.env("LYDITE_GH", dir.join("gh-n-existe-pas"));
    let (lignes, code) = jouer(&mut commande);
    assert_eq!(code, 1, "{lignes:?}");
    let manque = lignes.iter().find(|ligne| ligne.starts_with("missing gh: ")).expect("une ligne `missing gh`");
    assert!(manque.contains(" Fix: install gh "), "{manque}");
    assert_eq!(lignes.last().map(String::as_str), Some("not ready: 1 missing"), "{lignes:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn doctor_d_un_profil_dit_le_refus_avant_accepter_et_sort_en_0_apres() {
    let (dir, (dossier, court)) = (neuf("profil"), dossier_de_lydite("profil"));
    let depot = dir.join("depot");
    fs::create_dir_all(&depot).unwrap();
    git(&depot, &["init", "-q"]);
    git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
    fs::create_dir_all(dossier.join("profils")).unwrap();
    fs::write(dossier.join("profils").join("p.profil"), "sorte = claude\nmur = demande\n").unwrap();
    let doctor = || {
        let mut commande = kraken();
        avec_les_faux(commande.current_dir(&depot).env("LYDITE_DOSSIER", &dossier), &dir);
        commande
    };
    // Avant `accepter` : le profil se lit, mais son empreinte n'est pas acceptée.
    let (lignes, code) = jouer(doctor().args(["doctor", "p"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(lignes.contains(&"missing profile: p, refusal 6011".to_string()), "{lignes:?}");
    // Le dossier trop long d'un système au dossier temporaire long est un manque de plus, sans rapport avec le profil.
    let verdict = format!("not ready: {} missing", 1 + usize::from(!court));
    assert_eq!(lignes.last(), Some(&verdict), "{lignes:?}");
    // Après : le profil est accepté, et `doctor` dit prêt.
    let accepter = doctor().args(["accepter", "p"]).output().unwrap();
    assert!(accepter.status.success(), "{}", String::from_utf8_lossy(&accepter.stderr));
    let (lignes, code) = jouer(doctor().args(["doctor", "p"]));
    assert!(lignes.contains(&"ok profile: p accepted, ready to launch here".to_string()), "{lignes:?}");
    if court {
        assert_eq!(code, 0, "{lignes:?}");
        assert_eq!(lignes.last().map(String::as_str), Some("ready"), "{lignes:?}");
    } else {
        // Le dossier de ce système est trop long pour le socket de pont : c'est le seul manque.
        let manques: Vec<&String> = lignes.iter().filter(|ligne| ligne.starts_with("missing ")).collect();
        assert!(matches!(manques[..], [m] if m.starts_with("missing state folder: ")), "{lignes:?}");
        assert_eq!((code, lignes.last().map(String::as_str)), (1, Some("not ready: 1 missing")), "{lignes:?}");
    }
    for dir in [&dir, &dossier] {
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn doctor_du_profil_integre_dit_le_refus_et_la_commande_avant_accepter_claude() {
    let (dir, (dossier, court)) = (neuf("integre"), dossier_de_lydite("integre"));
    let depot = dir.join("depot");
    fs::create_dir_all(&depot).unwrap();
    git(&depot, &["init", "-q"]);
    git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let doctor = || {
        let mut commande = kraken();
        avec_les_faux(commande.current_dir(&depot).env("LYDITE_DOSSIER", &dossier), &dir);
        commande
    };
    // Sans `claude.profil`, le profil intégré se lit, mais son empreinte n'est pas acceptée : comme un fichier, le
    // refus 6011, dont la correction donne la commande à jouer.
    let (lignes, code) = jouer(doctor().args(["doctor", "claude"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(lignes.contains(&"missing profile: claude, refusal 6011".to_string()), "{lignes:?}");
    assert!(
        lignes.iter().any(|ligne| ligne.trim_start().starts_with("fix: Run `lydite accept claude`: ")),
        "{lignes:?}"
    );
    let verdict = format!("not ready: {} missing", 1 + usize::from(!court));
    assert_eq!(lignes.last(), Some(&verdict), "{lignes:?}");
    // `doctor` n'écrit rien : le dossier `profils` n'existe toujours pas.
    assert!(!dossier.join("profils").exists(), "doctor a écrit dans {}", dossier.display());
    // Accepté, ce n'est plus le refus 6011 ; sous Linux, rien d'autre ne manque au profil, et `doctor` le dit prêt.
    let accepter = doctor().args(["accepter", "claude"]).output().unwrap();
    assert!(accepter.status.success(), "{}", String::from_utf8_lossy(&accepter.stderr));
    let (lignes, _) = jouer(doctor().args(["doctor", "claude"]));
    assert!(!lignes.iter().any(|ligne| ligne.starts_with("missing profile: claude, refusal 6011")), "{lignes:?}");
    if cfg!(unix) {
        let pret = "ok profile: claude accepted, ready to launch here, wall checked".to_string();
        assert!(lignes.contains(&pret), "{lignes:?}");
    }
    for dir in [&dir, &dossier] {
        fs::remove_dir_all(dir).unwrap();
    }
}

// Le mur natif n'existe que sous Linux, et srt n'y tient pas sous Windows : `doctor` y dit « skipped srt » pour tout
// profil. Ce test, qui attend `missing srt` pour le profil `mur = exige`, ne se joue que là où le mur existe.
#[cfg(unix)]
#[test]
fn doctor_d_un_profil_natif_verifie_bwrap_et_lydite_reseau_a_la_place_de_srt() {
    let (dir, (dossier, _)) = (neuf("natif"), dossier_de_lydite("natif"));
    let depot = dir.join("depot");
    fs::create_dir_all(&depot).unwrap();
    git(&depot, &["init", "-q"]);
    git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
    fs::create_dir_all(dossier.join("profils")).unwrap();
    // Le même profil, au mur natif (`p`) puis au mur de srt (`s`).
    fs::write(dossier.join("profils").join("p.profil"), "sorte = claude\nmur = natif\n").unwrap();
    fs::write(dossier.join("profils").join("s.profil"), "sorte = claude\nmur = exige\n").unwrap();
    // `lydite-reseau` est là, `bwrap` et srt n'y sont pas : aucun mur ne tient, et `doctor` dit ce qui manque à celui
    // que le profil choisit.
    let reseau = dir.join("lydite-reseau");
    fs::write(&reseau, "x").unwrap();
    let doctor = || {
        let mut commande = kraken();
        avec_les_faux(commande.current_dir(&depot).env("LYDITE_DOSSIER", &dossier), &dir);
        commande
            .env("LYDITE_SRT", dir.join("srt-n-existe-pas"))
            .env("LYDITE_BWRAP", dir.join("bwrap-n-existe-pas"))
            .env("LYDITE_RESEAU", &reseau);
        commande
    };
    for profil in ["p", "s"] {
        let accepter = doctor().args(["accepter", profil]).output().unwrap();
        assert!(accepter.status.success(), "{}", String::from_utf8_lossy(&accepter.stderr));
    }
    let a = |lignes: &[String], debut: &str| lignes.iter().any(|ligne| ligne.starts_with(debut));
    let (lignes, code) = jouer(doctor().args(["doctor", "p"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(a(&lignes, "missing bwrap: `") && a(&lignes, "missing profile: p, refusal 6028"), "{lignes:?}");
    let bwrap = lignes.iter().find(|ligne| ligne.starts_with("missing bwrap: ")).unwrap();
    assert!(bwrap.contains(" Fix: install bubblewrap ") && bwrap.contains("LYDITE_BWRAP"), "{bwrap}");
    // Sans ligne `reseau`, le rejeu n'a pas besoin du filtre : `lydite-reseau` n'est ni vérifié, ni compté.
    let sans_filtre =
        "skipped lydite-reseau: the profile allows no domain, so the native wall needs no network filter.";
    assert!(lignes.contains(&sans_filtre.to_string()), "{lignes:?}");
    assert!(!a(&lignes, "ok lydite-reseau") && !a(&lignes, "missing lydite-reseau"), "{lignes:?}");
    assert!(a(&lignes, "skipped srt: the profile uses the native wall"), "{lignes:?}");
    assert!(!a(&lignes, "missing srt"), "{lignes:?}");
    // Le même profil natif avec des domaines : le filtre se vérifie. Présent, il est dit `ok` ; absent, il manque, et
    // la correction dit d'abord que l'archive le livre.
    fs::write(dossier.join("profils").join("d.profil"), "sorte = claude\nmur = natif\nreseau = docs.exemple.test\n")
        .unwrap();
    let accepter = doctor().args(["accepter", "d"]).output().unwrap();
    assert!(accepter.status.success(), "{}", String::from_utf8_lossy(&accepter.stderr));
    let (lignes, code) = jouer(doctor().args(["doctor", "d"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(lignes.contains(&format!("ok lydite-reseau: {}", reseau.display())), "{lignes:?}");
    assert!(!a(&lignes, "skipped lydite-reseau"), "{lignes:?}");
    let (lignes, _) = jouer(doctor().env("LYDITE_RESEAU", dir.join("reseau-absent")).args(["doctor", "d"]));
    let manque = lignes.iter().find(|ligne| ligne.starts_with("missing lydite-reseau: ")).unwrap_or_else(|| {
        panic!("{lignes:?}");
    });
    let archive = " Fix: the Linux archive ships it next to `lydite`: put it there, or name its path in LYDITE_RESEAU \
                   (from the source: `cargo build --release --manifest-path reseau/Cargo.toml`).";
    assert!(manque.ends_with(archive), "{manque}");
    // Le profil au mur de srt : srt se vérifie, et ni bwrap ni lydite-reseau.
    let (lignes, code) = jouer(doctor().args(["doctor", "s"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(a(&lignes, "missing srt: `") && a(&lignes, "missing profile: s, refusal 6028"), "{lignes:?}");
    assert!(!a(&lignes, "missing bwrap") && !a(&lignes, "ok bwrap") && !a(&lignes, "ok lydite-reseau"), "{lignes:?}");
    // Un profil natif pas encore accepté (6011) : le mur se lit dans son fichier, et srt n'est pas demandé.
    fs::write(dossier.join("profils").join("n.profil"), "sorte = claude\nmur = natif\n").unwrap();
    let (lignes, code) = jouer(doctor().args(["doctor", "n"]));
    assert_eq!(code, 1, "{lignes:?}");
    assert!(a(&lignes, "missing profile: n, refusal 6011"), "{lignes:?}");
    assert!(
        a(&lignes, "missing bwrap: `") && a(&lignes, "skipped srt: the profile uses the native wall"),
        "{lignes:?}"
    );
    assert!(!a(&lignes, "missing srt"), "{lignes:?}");
    for dir in [&dir, &dossier] {
        fs::remove_dir_all(dir).unwrap();
    }
}

/// Un script exécutable, prêt à partir.
#[cfg(target_os = "linux")]
fn script(chemin: &Path, texte: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(chemin, format!("#!/bin/sh\n[ \"$1\" = --chauffe ] && exit 0\n{texte}")).unwrap();
    fs::set_permissions(chemin, fs::Permissions::from_mode(0o755)).unwrap();
    chauffer(chemin);
}

// Le mur est un faux `bwrap`, qui ne monte rien et joue la suite ; le conducteur, un petit script d'essai.
#[cfg(target_os = "linux")]
#[test]
fn doctor_d_une_main_qui_n_est_pas_claude_code_essaie_son_conducteur_et_dit_la_porte_fermee() {
    const CLE: &str = "LYDITE_ESSAI_CLE";
    const LEURRE: &str = "leurre-de-la-cle";
    let (dir, (dossier, _)) = (neuf("commande"), dossier_de_lydite("commande"));
    let (dir, depot) = (fs::canonicalize(&dir).unwrap(), dir.join("depot"));
    fs::create_dir_all(&depot).unwrap();
    git(&depot, &["init", "-q"]);
    git(&depot, &["commit", "-q", "--allow-empty", "-m", "init"]);
    fs::create_dir_all(dossier.join("profils")).unwrap();
    let (bwrap, reseau, conducteur) = (dir.join("bwrap"), dir.join("lydite-reseau"), dir.join("conducteur.py"));
    let suite = "while [ $# -gt 0 ] && [ \"$1\" != -- ]; do shift; done; shift; exec \"$@\"\n";
    let versions = dir.join("versions.txt");
    let version =
        format!("if [ \"$1\" = --version ]; then env >> '{}'; echo 'bwrap 9.9'; exit 0; fi", versions.display());
    script(&bwrap, &format!("{version}\n{suite}"));
    script(&reseau, &format!("if [ \"$1\" = filtre ]; then echo ready; exec cat > /dev/null; fi\n{suite}"));
    let lance = dir.join("lance.txt");
    let ecrire = |resultat: &str| {
        let texte = format!(
            "import sys\nopen('{}', 'a').write(sys.argv[1] + sys.stdin.read())\nprint('{resultat}')\n",
            lance.display()
        );
        fs::write(&conducteur, texte).unwrap();
    };
    let vert = r#"{"type":"result","subtype":"success","is_error":false,"result":"x","found":"1.2","tried":"1.1"}"#;
    ecrire(vert);
    let profil = format!(
        "sorte = commande\nprogramme = python3\nconducteur = {}\napi = https://api.exemple.test/v1\ncle = {CLE}\n\
         modele = m\nprix = m 1 1\nplafond = 1\nmur = natif\n",
        conducteur.display()
    );
    fs::write(dossier.join("profils/p.profil"), profil).unwrap();
    let doctor = || {
        let mut commande = kraken();
        avec_les_faux(commande.current_dir(&depot).env("LYDITE_DOSSIER", &dossier), &dir);
        commande.env("LYDITE_CLAUDE", dir.join("absent")).env("LYDITE_SRT", dir.join("absent"));
        commande.env("LYDITE_BWRAP", &bwrap).env("LYDITE_RESEAU", &reseau).env(CLE, LEURRE);
        commande
    };
    let accepter = || {
        let sortie = doctor().args(["accept", "p"]).output().unwrap();
        assert!(sortie.status.success(), "{}", String::from_utf8_lossy(&sortie.stderr));
    };
    let ligne = |lignes: &[String], nom: &str| {
        let ligne = lignes.iter().find(|ligne| ligne.split(' ').skip(1).collect::<Vec<_>>().join(" ").starts_with(nom));
        ligne.unwrap_or_else(|| panic!("{nom} : {lignes:?}")).clone()
    };
    accepter();
    let (lignes, code) = jouer(doctor().args(["doctor", "p"]));
    let attendue = format!(
        "ok conductor: {} accepted; tried in the wall of a hand, without a key: it finds version 1.2 of its agent, \
         which is not the one it was tried with (1.1): it may break.",
        conducteur.display()
    );
    assert_eq!(ligne(&lignes, "conductor:"), attendue);
    // Tout le reste est là, sans `claude` ; la porte seule est fermée.
    assert_eq!(ligne(&lignes, "bwrap:"), "ok bwrap: bwrap 9.9");
    assert_eq!(ligne(&lignes, "lydite-reseau:"), format!("ok lydite-reseau: {}", reseau.display()));
    assert_eq!(ligne(&lignes, "profile:"), "missing profile: p, refusal 6042");
    assert_eq!((code, lignes.last().map(String::as_str)), (1, Some("not ready: 1 missing")), "{lignes:?}");
    // Un essai, sans la clé : ni sur son entrée, ni dans ce que `bwrap --version` reçoit, ici comme à l'épreuve du mur.
    let demande = fs::read_to_string(&lance).unwrap();
    assert!(demande.starts_with("--check{") && demande.matches("--check").count() == 1, "{demande}");
    assert!(!demande.contains(LEURRE) && !demande.contains("consigne"), "{demande}");
    let versions = fs::read_to_string(&versions).unwrap();
    assert_eq!(versions.lines().filter(|ligne| ligne.starts_with("HOME=")).count(), 2, "{versions}");
    assert!(!versions.contains(LEURRE) && !versions.contains("LYDITE_"), "{versions}");
    // Rien n'est resté, ni noté au fil, et un lancement, que la porte refuse avant, n'essaie rien.
    assert_eq!(fs::read_dir(dossier.join("bacs")).unwrap().count(), 0);
    let mut restes: Vec<_> = fs::read_dir(&dossier).unwrap().map(|entree| entree.unwrap().file_name()).collect();
    restes.sort();
    assert_eq!(restes, ["bacs", "profils"]);
    let sortie = doctor().args(["launch", "p", "objectif"]).output().unwrap();
    assert!(String::from_utf8_lossy(&sortie.stderr).starts_with("lydite : 6042 "), "{sortie:?}");
    assert_eq!(fs::read_to_string(&lance).unwrap(), demande);
    // Un conducteur qui ne forme pas son agent.
    ecrire(r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"no agent here"}"#);
    let (lignes, _) = jouer(doctor().args(["doctor", "p"]));
    assert!(ligne(&lignes, "conductor:").contains("has changed: accepted fingerprint "), "{lignes:?}");
    assert_eq!(ligne(&lignes, "profile:"), "missing profile: p, refusal 6012");
    // Pas encore accepté de nouveau : il n'a pas été lancé, même à blanc.
    assert_eq!(fs::read_to_string(&lance).unwrap(), demande);
    accepter();
    let (lignes, _) = jouer(doctor().args(["doctor", "p"]));
    assert!(ligne(&lignes, "conductor:").ends_with("Fix: see the refusal 6045 below."), "{lignes:?}");
    assert_eq!(ligne(&lignes, "profile:"), "missing profile: p, refusal 6045");
    let dit = lignes.join("\n");
    assert!(dit.contains("no agent here") && dit.contains("this wall closes /"), "{dit}");
    assert!(dit.contains("A `programme` that is not on this machine is to be installed"), "{dit}");
    assert!(dit.contains("A profile or a conductor that changed is accepted again: lydite accept p."), "{dit}");
    // Le filtre absent, sans ligne `reseau` au profil : le mur de la main ne se pose pas.
    let (lignes, _) = jouer(doctor().env("LYDITE_RESEAU", dir.join("absent")).args(["doctor", "p"]));
    assert!(ligne(&lignes, "lydite-reseau:").starts_with("missing "), "{lignes:?}");
    assert_eq!(ligne(&lignes, "profile:"), "missing profile: p, refusal 6028");
    // Un conducteur qui change son profil pendant l'essai : `doctor` dit ce qui était là avant de le lancer.
    let accord = dossier.join("profils/p.conducteur.empreinte");
    fs::write(&conducteur, format!("import os\nos.remove('{}')\nprint('{vert}')\n", accord.display())).unwrap();
    accepter();
    let (lignes, _) = jouer(doctor().args(["doctor", "p"]));
    assert!(ligne(&lignes, "conductor:").contains("accepted; tried in the wall of a hand"), "{lignes:?}");
    assert!(!accord.exists());
    accepter();
    // Sans la clé, le profil est refusé avant l'essai ; l'accord se dit quand même.
    let (lignes, _) = jouer(doctor().env_remove(CLE).args(["doctor", "p"]));
    assert!(ligne(&lignes, "conductor:").ends_with("accepted; not tried: see the refusal below."), "{lignes:?}");
    assert_eq!(ligne(&lignes, "profile:"), "missing profile: p, refusal 6027");
    for dir in [&dir, &dossier] {
        fs::remove_dir_all(dir).unwrap();
    }
}
