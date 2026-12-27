//! `lydite --help` et `lydite <commande> --help` (ou `-h`), joués sur le binaire lui-même : la liste des commandes et
//! la page de chacune, sans rien lire ni écrire d'autre ; ailleurs sur la ligne, ces mots sont le refus 1006, et rien
//! ne part. L'accueil de `lydite` seul s'essaie dans `contrat.rs`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Un dossier neuf et vide, à ce test, dans le dossier temporaire du système.
fn neuf(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-aide-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Le binaire, dont le dossier de Lydite est `dossier` et dont le dossier personnel et `CLAUDE_CONFIG_DIR` vont à des
/// leurres sous le dossier temporaire, jamais créés : le vrai dossier personnel de l'humain n'est jamais lu.
fn kraken(dossier: &Path) -> Command {
    let leurres = std::env::temp_dir().join(format!("lydite-aide-leurres-{}", std::process::id()));
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande
        .env("LYDITE_DOSSIER", dossier)
        .env("USERPROFILE", leurres.join("personnel"))
        .env("HOME", leurres.join("personnel"))
        .env_remove("XDG_STATE_HOME")
        .env("CLAUDE_CONFIG_DIR", leurres.join("config"));
    commande
}

fn jouer(commande: &mut Command) -> Output {
    commande.output().unwrap()
}

/// Les noms que contient un dossier.
fn noms(dossier: &Path) -> Vec<String> {
    let entrees = fs::read_dir(dossier).unwrap();
    let mut noms: Vec<String> =
        entrees.map(|entree| entree.unwrap().file_name().to_string_lossy().into_owned()).collect();
    noms.sort();
    noms
}

/// Ce que ces mots font écrire sur stdout, sans les `\r` qu'une plateforme aurait pu y mettre : la ligne sort en 0, et
/// rien ne va sur stderr.
fn dit(dossier: &Path, mots: &[&str]) -> String {
    let sortie = jouer(kraken(dossier).args(mots));
    assert_eq!(sortie.status.code(), Some(0), "{mots:?} : {}", String::from_utf8_lossy(&sortie.stderr));
    assert!(sortie.stderr.is_empty(), "{mots:?} : {}", String::from_utf8_lossy(&sortie.stderr));
    String::from_utf8(sortie.stdout).unwrap().replace("\r\n", "\n")
}

#[test]
fn la_page_d_une_commande_donne_ses_formes_et_elles_seules_dans_l_ordre_et_la_liste_l_annonce() {
    let dossier = neuf("usage");
    let liste = dit(&dossier, &["--help"]);
    let formes = [
        "lydite new <folder> [--lang en|fr] [--verify \"<proof>\"] [--keep]",
        "lydite launch <profile> \"<objective>\" [--n N] [--verify \"<command>\"] [--repo <path>]",
        "lydite launch <profile> --plan <file> [--repo <path>] [--pr <branch>]",
        concat!(
            "lydite launch <profile> \"<objective>\" --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
            " [--pr <branch>]"
        ),
        concat!(
            "lydite launch <profile> --issue <n> --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
            " [--pr <branch>]"
        ),
        "lydite rehearse <profile> --plan <file> --reference <commit> [--repo <path>]",
        "lydite plan [--split] <file>",
        "lydite remarks <file>",
        "lydite findings <report> [--plan <id> --verify \"<proof>\"]",
        "lydite lessons <folder>",
        "lydite accept <profile>",
        "lydite profile <profile>",
        "lydite doctor [<profile>]",
        "lydite status [--json]",
        "lydite wait [--json]",
        "lydite memory",
        "lydite memory recall <address>",
        "lydite skill",
    ];
    let commande_de = |forme: &'static str| forme.split(' ').nth(1).unwrap();
    let mut commandes: Vec<&str> = formes.into_iter().map(commande_de).collect();
    commandes.dedup();
    for commande in commandes {
        let page = dit(&dossier, &[commande, "--help"]);
        let (texte, reste) = page.split_once("\n\nUsage:\n").unwrap();
        let (usage, _) = reste.split_once("\n\nNeeds:\n").unwrap();
        // L'ordre compte : la page de `launch` numérote ses formes.
        let siennes = formes.into_iter().filter(|forme| commande_de(forme) == commande);
        assert_eq!(usage, siennes.map(|forme| format!("  {forme}")).collect::<Vec<_>>().join("\n"), "{commande}");
        // La page commence par la phrase que la liste donne à sa commande.
        let annonce = liste.lines().find(|ligne| ligne.starts_with(&format!("  {commande} "))).unwrap();
        assert!(annonce.ends_with(texte.lines().next().unwrap()), "{annonce}\n{page}");
    }
    assert!(liste.contains("lydite <command> --help") && liste.contains("lydite --version"), "{liste}");
}

#[test]
fn l_accueil_et_l_aide_ne_creent_rien_dans_le_dossier_de_lydite() {
    // Un dossier neuf et vide : tout ce que la commande y écrirait s'y verrait.
    let dossier = neuf("rien");
    for mots in [&[][..], &["--help"], &["-h"], &["launch", "--help"], &["accept", "-h"]] {
        assert!(!dit(&dossier, mots).is_empty(), "{mots:?}");
    }
    assert_eq!(noms(&dossier), Vec::<String>::new());
}

#[test]
fn l_aide_avec_un_mot_de_plus_ou_ailleurs_est_le_refus_1006_et_ne_lance_rien() {
    let dossier = neuf("refus");
    // `accept claude` écrirait une empreinte : avec `--help`, il n'accepte rien, et ne rend pas 0.
    for mots in [&["--help", "x"][..], &["launch", "claude", "--help"], &["accept", "claude", "--help"]] {
        let sortie = jouer(kraken(&dossier).args(mots));
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{mots:?}: {erreur}");
        assert!(erreur.starts_with("lydite : 1006 contrat.commande_mal_formee\n"), "{mots:?}: {erreur}");
        assert!(sortie.stdout.is_empty(), "{mots:?}: l'usage ne s'écrit pas avec un refus");
        assert_eq!(noms(&dossier), Vec::<String>::new(), "{mots:?}");
    }
}
