use super::*;
use std::fs;

use crate::branchements::direct::{AU_TRAVAIL, EN_PAUSE, PREUVE, RENDUE, ROUGE};
use crate::essais::racine;

/// Il est 22 h 10 ; le lancement est parti à 21 h 58, et chaque étape a commencé à 22 h 05.
const DEBUT: &str = "2026-12-29T21:58:00.000Z";
const ETAPE: &str = "2026-12-29T22:05:00.000Z";
const MAINTENANT: &str = "2026-12-29T22:10:00.000Z";

fn direct(pas: &str, genre: Option<&str>, etapes: &[&str]) -> Direct {
    let main = |(k, etape): (usize, &&str)| MainEnRoute {
        nom: format!("main-1_2_3-{k}"),
        id: (k == 1).then(|| "docs".into()),
        tentative: 1,
        etape: (*etape).into(),
        depuis: ETAPE.into(),
    };
    Direct {
        debut: DEBUT.into(),
        ecrit: ETAPE.into(),
        pas: pas.into(),
        depuis: ETAPE.into(),
        genre: genre.map(str::to_string),
        vague: None,
        main: Some("main-1_2_3-9".into()),
        mains: (1..).zip(etapes).map(main).collect(),
    }
}

fn dit(direct: &Direct) -> Vec<String> {
    let dit = dire(direct, millisecondes(MAINTENANT).unwrap());
    let (lignes, fin) = dit.rsplit_once('\n').unwrap();
    assert_eq!(fin, "The launch started 12 min ago.");
    lignes.lines().map(str::to_string).collect()
}

#[test]
fn chaque_etape_du_lancement_se_dit_avec_son_age() {
    for (pas, genre, attendu) in [
        ("base_proof", Some("plan"), "proof on the base, for 5 min"),
        ("base_proof", Some("split"), "split: proof on the base, for 5 min"),
        ("preparing", Some("review"), "review: getting ready, or wrapping up, for 5 min"),
        ("hands", Some("copies"), "no hand at work"),
        (
            "merge",
            Some("correction"),
            "correction: merging the work of main-1_2_3-9 into the wave branch and replaying the proof, for 5 min",
        ),
        (
            "merge",
            Some("ci_retry"),
            "CI retry: merging the work of main-1_2_3-9 into the wave branch and replaying the proof, for 5 min",
        ),
        ("publishing", None, "publishing, for 5 min"),
        ("ci", None, "waiting for the CI of the pull request, for 5 min"),
        // Un mot d'un autre Lydite se montre tel quel, sans rien commander au terminal.
        ("polishing\u{1b}[2J", None, "polishing\\u{1b}[2J, for 5 min"),
    ] {
        assert_eq!(dit(&direct(pas, genre, &[])), [attendu]);
    }
    // Une horloge reculée ne donne pas un âge négatif, et un instant illisible se dit.
    let mut faux = direct("ci", None, &[]);
    faux.depuis = "2027-01-01T00:00:00.000Z".into();
    assert_eq!(dit(&faux), ["waiting for the CI of the pull request, for 0 s"]);
    faux.depuis = "hier".into();
    assert_eq!(dit(&faux), ["waiting for the CI of the pull request, for an unknown time"]);
}

#[test]
fn les_mains_en_route_se_comptent_puis_se_disent_une_a_une() {
    let deux = direct("hands", Some("plan"), &[AU_TRAVAIL, AU_TRAVAIL]);
    let attendu = [
        "2 hands at work",
        "  main-1_2_3-1 docs, attempt 1: at work, for 5 min",
        "  main-1_2_3-2, attempt 1: at work, for 5 min",
    ];
    assert_eq!(dit(&deux), attendu);
    let melees = direct("merge", Some("plan"), &[AU_TRAVAIL, PREUVE, ROUGE, EN_PAUSE]);
    let attendu = [
        "merging the work of main-1_2_3-9 into the wave branch and replaying the proof, for 5 min",
        "1 hand at work, 2 proofs playing, 1 hand waiting",
        "  main-1_2_3-1 docs, attempt 1: at work, for 5 min",
        "  main-1_2_3-2, attempt 1: its proof is playing, for 5 min",
        "  main-1_2_3-3, attempt 1: its test is playing without its fix, where it must fail, for 5 min",
        "  main-1_2_3-4, attempt 1: paused after an API outage, for 5 min",
    ];
    assert_eq!(dit(&melees), attendu);
    // Une main qui a fini n'est plus au travail.
    let finie = ["1 hand waiting", "  main-1_2_3-1 docs, attempt 1: done, waiting for Lydite, for 5 min"];
    assert_eq!(dit(&direct("hands", None, &[RENDUE])), finie);
    // Une étape d'un autre Lydite ne se devine pas, et rien de ce que porte le fichier ne commande au terminal.
    let mut inconnue = direct("hands", Some("odd\u{1b}"), &["asleep\u{1b}"]);
    (inconnue.mains[0].nom, inconnue.mains[0].id) = ("m\u{1b}".into(), Some("i\u{1b}".into()));
    let attendu = ["odd\\u{1b}: 1 hand at another stage", "  m\\u{1b} i\\u{1b}, attempt 1: asleep\\u{1b}, for 5 min"];
    assert_eq!(dit(&inconnue), attendu);
}

/// Une sonde du dossier : ce qu'elle dit, et le geste qu'elle joue d'abord.
type Sonde<'a> = (bool, &'a dyn Fn());

/// Ce que `voir` dit d'un dossier que ces sondes disent tenu ou non, tour à tour, et son code ; chaque sonde joue
/// d'abord son geste.
fn vu(dossier: &Path, sondes: &[Sonde]) -> (String, ExitCode) {
    let mut suite = sondes.iter();
    let mut sonder = || {
        let (tenu, geste) = suite.next().unwrap();
        geste();
        Ok(*tenu)
    };
    let vu = voir(dossier, &mut sonder).unwrap();
    assert!(suite.next().is_none(), "toutes les sondes ont joué");
    vu
}

#[test]
fn un_fichier_sans_lancement_est_perime_et_un_lancement_sans_fichier_se_dit() {
    let racine = racine("direct-voir");
    let rien = || ();
    let (libre, tenu): (Sonde, Sonde) = ((false, &rien), (true, &rien));
    assert_eq!(vu(&racine, &[libre, libre]), ("No launch is running.".into(), ExitCode::FAILURE));
    let (dit, code) = vu(&racine, &[tenu, tenu]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(dit.starts_with("A launch is running, but there is no direct.json"), "{dit}");

    crate::branchements::direct::commencer(&racine);
    let fichier = racine.join(FICHIER);
    let ecrit = fs::read(&fichier).unwrap();
    let (dit, code) = vu(&racine, &[tenu, tenu]);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(dit.starts_with("getting ready, or wrapping up, for "), "{dit}");
    // Le même fichier, sans lancement : périmé, et son étape ne se montre pas.
    let (dit, code) = vu(&racine, &[libre, libre]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(dit.starts_with("No launch is running. direct.json is stale: ") && !dit.contains("getting ready"), "{dit}");

    // Le lancement finit entre la lecture et la seconde sonde, et retire son fichier : il n'est pas dit périmé.
    let retirer = || fs::remove_file(&fichier).unwrap();
    assert_eq!(vu(&racine, &[tenu, (false, &retirer), libre]).0, "No launch is running.");
    // Un lancement commence entre les deux : son fichier n'est pas dit périmé.
    let ecrire = || fs::write(&fichier, &ecrit).unwrap();
    assert_eq!(vu(&racine, &[libre, (true, &ecrire), tenu]).1, ExitCode::SUCCESS);

    // Un fichier illisible ne se devine pas.
    fs::write(&fichier, "{").unwrap();
    let (dit, code) = vu(&racine, &[tenu, tenu]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(dit.starts_with("A launch is running, but where it stands (direct.json) cannot be read: "), "{dit}");
    assert!(vu(&racine, &[libre, libre]).0.contains(" is stale: "));
    let _ = fs::remove_dir_all(&racine);
}
