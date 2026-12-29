use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::essais::racine;

const T: &str = "2026-10-31T21:03:00.123Z";

/// Un direct dont chaque clé porte quelque chose.
fn plein() -> Direct {
    let main = |nom: &str, id: Option<&str>, tentative, etape: &str| MainEnRoute {
        nom: nom.into(),
        id: id.map(str::to_string),
        tentative,
        etape: etape.into(),
        depuis: T.into(),
    };
    Direct {
        debut: T.into(),
        ecrit: T.into(),
        pas: FUSION.into(),
        depuis: T.into(),
        genre: Some("plan".into()),
        vague: Some("1_2_3".into()),
        main: Some("main-1_2_3-1".into()),
        mains: vec![main("main-1_2_3-2", Some("b"), 1, AU_TRAVAIL), main("main-1_2_3-3", None, 2, PREUVE)],
    }
}

#[test]
fn la_forme_du_fichier_est_celle_ci_et_se_relit() {
    let attendu = concat!(
        r#"{"schema":1,"started":"2026-10-31T21:03:00.123Z","written":"2026-10-31T21:03:00.123Z","step":"merge","#,
        r#""since":"2026-10-31T21:03:00.123Z","kind":"plan","wave":"1_2_3","merging":"main-1_2_3-1","hands":["#,
        r#"{"name":"main-1_2_3-2","id":"b","attempt":1,"stage":"working","since":"2026-10-31T21:03:00.123Z"},"#,
        r#"{"name":"main-1_2_3-3","id":null,"attempt":2,"stage":"proof","since":"2026-10-31T21:03:00.123Z"}]}"#,
    );
    assert_eq!(plein().en_json(), attendu);
    assert_eq!(Direct::de_json(attendu), Ok(plein()));
    // Une clé et un mot neufs passent ; une autre forme, une clé qui manque ou d'un autre type, non.
    let neuf = attendu.replace(r#""schema":1"#, r#""schema":1,"neuve":[1]"#).replace("merge", "polishing");
    assert_eq!(Direct::de_json(&neuf).map(|direct| direct.pas), Ok("polishing".into()));
    for (avant, apres, erreur) in [
        (r#""schema":1"#, r#""schema":2"#, "its schema is 2, and this Lydite reads 1"),
        (r#""kind":"plan","#, "", "`kind` is missing"),
        (r#""step":"merge""#, r#""step":null"#, "`step` is null"),
        (r#""wave":"1_2_3""#, r#""wave":7"#, "`wave` is not a text"),
        (r#""attempt":1"#, r#""attempt":-1"#, "`attempt` is not an integer"),
    ] {
        assert_eq!(Direct::de_json(&attendu.replace(avant, apres)), Err(erreur.into()));
    }
    assert!(Direct::de_json(&attendu[..attendu.len() / 2]).is_err(), "un fichier coupé");
}

#[test]
fn la_page_dit_chaque_cle_et_chaque_mot_du_fichier() {
    let page = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join("live.md")).unwrap();
    // Les mots en tête des lignes de table, dans l'ordre de la page.
    let tete = |ligne: &str| Some(ligne.strip_prefix("| `")?.split_once('`')?.0.to_string());
    let dits: Vec<String> = page.lines().filter_map(tete).collect();
    let cles = "schema started written step since kind wave merging hands name id attempt stage since";
    let pas = [PREPARE, BASE, MAINS, FUSION, PUBLIE, CI];
    let etapes = [AU_TRAVAIL, PREUVE, ROUGE, EN_PAUSE, RENDUE];
    let attendus: Vec<&str> = cles.split(' ').chain(pas).chain(etapes).collect();
    assert_eq!(dits, attendus);
    // L'exemple de la page se lit.
    let exemple = page.lines().find(|ligne| ligne.starts_with("{\"schema\"")).unwrap();
    assert!(Direct::de_json(exemple).is_ok(), "{exemple}");
}

#[test]
fn seul_un_direct_commence_s_ecrit_et_sa_fin_le_retire() {
    let racine = racine("direct-vie");
    // Sans `commencer`, rien : une épreuve ne tient pas le dossier.
    changer(&racine, |direct| direct.passer(CI));
    assert_eq!(lire(&racine, true), Ok(None));
    // Un lancement mort a laissé le sien : le nouveau le remplace dès qu'il commence.
    fs::write(racine.join(FICHIER), plein().en_json()).unwrap();
    commencer(&racine);
    let neuf = lire(&racine, true).unwrap().unwrap();
    assert_eq!((neuf.pas.as_str(), &neuf.genre, neuf.mains.len()), (PREPARE, &None, 0));
    assert!(neuf.debut.as_str() > T, "{}", neuf.debut);
    // Le recommencer, à la vague d'après, ne le remet pas à zéro.
    changer(&racine, |direct| direct.preparer("review", true));
    commencer(&racine);
    let suite = lire(&racine, true).unwrap().unwrap();
    assert_eq!((suite.pas.as_str(), suite.genre.as_deref(), &suite.debut), (BASE, Some("review"), &neuf.debut));
    let restes = || fs::read_dir(&racine).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!(restes(), [FICHIER], "aucun voisin ne reste");
    // Seul ce dossier : `finir` retirerait celui des essais voisins, qui partagent ce processus.
    finir_dans(&racine);
    assert_eq!(restes().len(), 0);
    changer(&racine, |direct| direct.passer(CI));
    assert_eq!(restes().len(), 0, "un direct fini ne revient pas");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_lecteur_ne_voit_jamais_un_fichier_a_moitie_ecrit() {
    let racine = racine("direct-lecteur");
    commencer(&racine);
    let fini = AtomicBool::new(false);
    let lus = thread::scope(|s| {
        let lecteur = s.spawn(|| {
            let mut lus = 0;
            while !fini.load(Ordering::Relaxed) {
                // Sans réessai, ce qui s'ouvre est entier ; Windows peut refuser de l'ouvrir pendant un remplacement.
                if let Ok(brut) = fs::read_to_string(racine.join(FICHIER)) {
                    assert!(Direct::de_json(&brut).is_ok(), "{brut:?}");
                }
                let lu = lire(&racine, true);
                assert!(matches!(lu, Ok(Some(_))), "{lu:?}");
                lus += 1;
            }
            lus
        });
        let debut = Instant::now();
        let mut n = 0;
        while debut.elapsed() < Duration::from_secs(1) && !lecteur.is_finished() {
            n += 1;
            // Une taille qui change à chaque fois : une écriture sur place laisserait la fin de l'ancien.
            changer(&racine, |direct| {
                direct.mains.clear();
                (0..n % 5).for_each(|k| direct.partir(format!("main-1_2_3-{k}"), None, 1, AU_TRAVAIL));
            });
        }
        fini.store(true, Ordering::Relaxed);
        lecteur.join().unwrap()
    });
    assert!(lus > 10, "{lus}");
    finir_dans(&racine);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_direct_qui_ne_s_ecrit_plus_ne_laisse_pas_l_etape_d_avant() {
    let racine = racine("direct-rate");
    commencer(&racine);
    // Le voisin ne s'écrit pas : un dossier est à sa place.
    let voisin = racine.join(format!("{FICHIER}.tmp"));
    fs::create_dir(&voisin).unwrap();
    changer(&racine, |direct| direct.passer(MAINS));
    assert_eq!(lire(&racine, true), Ok(None), "l'étape passée ne reste pas");
    fs::remove_dir(&voisin).unwrap();
    changer(&racine, |direct| direct.passer(CI));
    assert_eq!(lire(&racine, true).unwrap().unwrap().pas, CI, "le direct reprend dès qu'il s'écrit");
    finir_dans(&racine);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn chaque_changement_remet_a_l_instant_ce_qu_il_change_et_rien_d_autre() {
    // Tout est d'avant ; ce qui change prend l'heure présente.
    let mut direct = plein();
    direct.avancer("main-1_2_3-2", PREUVE);
    assert_eq!((direct.mains[0].etape.as_str(), direct.mains[1].depuis.as_str()), (PREUVE, T));
    assert!(direct.mains[0].depuis.as_str() > T && direct.depuis == T, "{direct:?}");
    let avant = direct.clone();
    direct.avancer("main-1_2_3-9", PREUVE);
    assert_eq!(direct, avant, "une main qui n'est pas en route ne change rien");
    direct.passer(MAINS);
    assert!(direct.depuis.as_str() > T);
    assert_eq!((&direct.main, direct.vague.as_deref(), direct.mains.len()), (&None, Some("1_2_3"), 2));
    direct.recevoir("main-1_2_3-2");
    assert_eq!(direct.mains.iter().map(|main| main.nom.as_str()).collect::<Vec<_>>(), ["main-1_2_3-3"]);
    direct.hors_vague(CI);
    assert_eq!((direct.genre, direct.vague, direct.mains.len()), (None, None, 0));
    assert_eq!(direct.debut, T, "le lancement, lui, n'a pas recommencé");
    // Chaque écriture se date.
    let racine = racine("direct-date");
    commencer(&racine);
    let premier = lire(&racine, true).unwrap().unwrap().ecrit;
    thread::sleep(Duration::from_millis(20));
    changer(&racine, |_| ());
    assert!(lire(&racine, true).unwrap().unwrap().ecrit > premier);
    finir_dans(&racine);
    let _ = fs::remove_dir_all(&racine);
}

/// Un programme tient le fichier ouvert sans en permettre le retrait, comme l'`open` de Python : ni le renommage ni le
/// retrait ne passent.
#[cfg(windows)]
#[test]
fn un_fichier_tenu_ouvert_ne_montre_pas_l_etape_d_avant() {
    use std::os::windows::fs::OpenOptionsExt;
    let racine = racine("direct-tenu");
    commencer(&racine);
    let lecture_et_ecriture = 1 | 2;
    let tenu = fs::OpenOptions::new().read(true).share_mode(lecture_et_ecriture).open(racine.join(FICHIER)).unwrap();
    changer(&racine, |direct| direct.passer(CI));
    assert!(lire(&racine, false).is_err(), "{:?}", lire(&racine, false));
    drop(tenu);
    changer(&racine, |direct| direct.passer(PUBLIE));
    assert_eq!(lire(&racine, false).unwrap().unwrap().pas, PUBLIE);
    finir_dans(&racine);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_geste_se_reessaie_sauf_sur_un_fichier_absent() {
    let compter = |genre: io::ErrorKind, bon_au: u32| {
        let mut essais = 0;
        let issue = insister(3, || {
            essais += 1;
            if essais == bon_au { Ok(()) } else { Err(genre.into()) }
        });
        (essais, issue.is_ok())
    };
    assert_eq!(compter(io::ErrorKind::PermissionDenied, 3), (3, true));
    assert_eq!(compter(io::ErrorKind::PermissionDenied, 9), (4, false));
    assert_eq!(compter(io::ErrorKind::NotFound, 9), (1, false));
}
