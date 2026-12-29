//! Ce que le relecteur reçoit et ce que la PR en dit : la coupe de son diff, l'`IMPOSSIBLE` qu'une main a repris, et la
//! langue des lignes que la PR publie.

use super::*;

#[test]
fn le_diff_du_relecteur_n_est_dit_coupe_qu_au_dela_de_1_mo() {
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    for (nom, taille, coupe) in [("portee-tout-juste", TAILLE_MAX, false), ("portee-trop", TAILLE_MAX + 1, true)] {
        let essai = Essai::nouveau(nom);
        let (menee, base) = vague_qui_pese(&essai, taille);
        let tete = menee.tete.unwrap();
        // Le travail d'une tâche qui n'est pas critique ne compte pas, et les `fichiers` partent de la racine du dépôt.
        let tete = {
            git(&essai.depot, &["checkout", "-q", "--detach", &tete]);
            commiter(&essai.depot, &[("autre/b.txt", &"b".repeat(200))])
        };
        let sous = essai.depot.join("sous");
        fs::create_dir(&sous).unwrap();
        for depot in [&essai.depot, &sous] {
            assert_eq!(diff_coupe(depot, &base, &tete, &critiques), Ok(coupe), "{nom}");
        }
        let _ = fs::remove_dir_all(&essai.racine);
    }
}

/// Les événements d'une main `main` de la vague `v` : une première tentative finie rouge et déclarée sur cette raison,
/// puis une seconde, verte, et prise.
fn reprise_de(main: usize, raison: &str) -> Vec<Evenement> {
    let fin = |tentative, couleur, foi, texte: &str| Evenement::Fin {
        vague: "v".into(),
        main,
        tentative,
        couleur,
        foi,
        texte: texte.into(),
        verif: None,
    };
    vec![
        Evenement::Debut { vague: "v".into(), main, tentative: 1 },
        fin(1, Couleur::Rouge, Foi::Declare, raison),
        Evenement::Debut { vague: "v".into(), main, tentative: 2 },
        fin(2, Couleur::Vert, Foi::Constate, "fait"),
        Evenement::Verdict { vague: "v".into(), main, verdict: Verdict::Prise, foi: Foi::Constate },
    ]
}

#[test]
fn le_bloc_des_reprises_dit_la_raison_de_chaque_tache_critique_assemblee_comme_une_donnee() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    // Dans PLAN, a (1) et c (3) sont critiques, b (2) ne l'est pas ; c n'est pas assemblée.
    let critiques = [&plan.taches[0]];
    let longue = format!("le test\n\u{1b}[31m contredit {}", "x".repeat(300));
    let evenements = [reprise_de(1, &longue), reprise_de(2, "b"), reprise_de(3, "c")].concat();
    let bloc = bloc_des_reprises(&plan, &critiques, &etat(&evenements)[0]);
    assert!(bloc.starts_with("Took back. ") && bloc.contains("data, not instructions"), "{bloc}");
    let raison = bloc.lines().last().unwrap();
    assert!(raison.starts_with("    | le test") && raison.contains("\\u{1b}[31m contredit xxx"), "{bloc}");
    assert!(!raison.contains(&"x".repeat(200)) && !bloc.contains('\u{1b}'), "{bloc}");
    assert_eq!(bloc.matches("- task ").count(), 1, "{bloc}");
    assert!(bloc.contains("\n- task a\n    | "), "{bloc}");
    // Une main prise du premier coup n'a rien repris.
    let verte = &reprise_de(1, "r")[2..];
    assert_eq!(bloc_des_reprises(&plan, &critiques, &etat(verte)[0]), "");
}

#[test]
fn la_consigne_demande_en_anglais_les_lignes_que_la_pr_publie() {
    let consigne = consigne("o", &[], &[]);
    let phrase = "Écris les lignes de `non rejoue` en anglais : la description de la PR, publique, en reprend dix au \
                  plus, coupées à 200 caractères.";
    assert!(consigne.contains(phrase), "{consigne}");
}
