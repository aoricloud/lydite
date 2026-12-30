//! `lydite --help` et `lydite <commande> --help` (ou `-h`), joués sur le binaire lui-même : la liste des commandes et
//! la page de chacune, sans lire ni écrire le dossier de Lydite ; ailleurs sur la ligne, ces mots sont le refus 1006,
//! et rien ne part. L'accueil de `lydite` seul s'essaie dans `contrat.rs`.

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
        concat!(
            "lydite launch <profile> \"<objective>\" [--n N] [--verify \"<command>\"] [--repo <path>]",
            " [--ceiling <dollars> --review-reserve <dollars>]"
        ),
        concat!(
            "lydite launch <profile> --plan <file> [--repo <path>] [--pr <branch>]",
            " [--ceiling <dollars> --review-reserve <dollars>]"
        ),
        concat!(
            "lydite launch <profile> \"<objective>\" --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
            " [--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>]"
        ),
        concat!(
            "lydite launch <profile> --issue <n> --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
            " [--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>]"
        ),
        "lydite rehearse <profile> --plan <file> --reference <commit> [--repo <path>]",
        "lydite plan [--split] <file>",
        "lydite remarks <file>",
        "lydite findings <report> [--plan <id> --verify \"<proof>\"]",
        "lydite lessons <folder>",
        "lydite accept <profile>",
        "lydite profile <profile>",
        "lydite doctor [<profile>]",
        "lydite status [--json | --live]",
        "lydite wait [--json]",
        "lydite stop",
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
fn l_accueil_et_l_aide_ne_lisent_ni_n_ecrivent_le_dossier_de_lydite() {
    // Un dossier neuf et vide : tout ce que la commande y écrirait s'y verrait. Et un chemin relatif : une commande qui
    // demande ce dossier le refuse en 6004 (`contrat.rs` le montre pour `etat`).
    let dossier = neuf("rien");
    for mots in [&[][..], &["--help"], &["-h"], &["launch", "--help"], &["accept", "-h"]] {
        assert!(!dit(&dossier, mots).is_empty(), "{mots:?}");
        dit(Path::new("relatif"), mots);
    }
    assert_eq!(noms(&dossier), Vec::<String>::new());
}

#[test]
fn une_ligne_qui_rate_l_aide_est_refusee_sans_rien_lancer_et_dit_quoi_taper() {
    let dossier = neuf("refus");
    let (inconnue, mal_formee) = ("1005 contrat.commande_inconnue", "1006 contrat.commande_mal_formee");
    for (mots, code, aide) in [
        (&["help"][..], inconnue, "lydite --help"),
        (&["--help", "x"], mal_formee, "lydite --help"),
        (&["launch", "claude", "--help"], mal_formee, "lydite launch --help"),
        // `accept claude` écrirait une empreinte : avec `--help`, il n'accepte rien, et ne rend pas 0.
        (&["accept", "claude", "--help"], mal_formee, "lydite accept --help"),
    ] {
        let sortie = jouer(kraken(&dossier).args(mots));
        let erreur = String::from_utf8_lossy(&sortie.stderr);
        assert_eq!(sortie.status.code(), Some(2), "{mots:?}: {erreur}");
        assert!(erreur.starts_with(&format!("lydite : {code}\n")), "{mots:?}: {erreur}");
        assert!(erreur.contains(&format!("\n  fix: For help, type `{aide}`. ")), "{mots:?}: {erreur}");
        assert!(sortie.stdout.is_empty(), "{mots:?}: l'usage ne s'écrit pas avec un refus");
        assert_eq!(noms(&dossier), Vec::<String>::new(), "{mots:?}");
    }
}

#[test]
fn un_journal_qui_ne_se_lit_pas_sort_sur_le_code_que_dit_la_page_de_status() {
    let dossier = neuf("illisible");
    let page = dit(&dossier, &["status", "--help"]).split_whitespace().collect::<Vec<_>>().join(" ");
    // Un dossier à la place du journal.
    fs::create_dir(dossier.join("fil.jsonl")).unwrap();
    for commande in ["status", "wait"] {
        let code = jouer(kraken(&dossier).arg(commande)).status.code().unwrap();
        assert!(page.contains(&format!(" {code} if the journal cannot be read or")), "{commande} : {code} : {page}");
    }
}
