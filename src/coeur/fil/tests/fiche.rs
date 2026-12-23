//! La fiche d'une tâche (`vague.fiche`) : ce qu'elle écrit, ce qu'elle relit, et ce qu'elle refuse.

use super::*;

/// Le SHA-256 d'un fichier vide.
const VIDE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn mots(mots: &[&str]) -> Vec<String> {
    mots.iter().map(|mot| mot.to_string()).collect()
}

/// Une fiche dont rien n'est absent.
fn pleine() -> Evenement {
    Evenement::Fiche {
        vague: "v".into(),
        main: 2,
        modele: Some("haiku".into()),
        relance: Some("sonnet".into()),
        effort: Some("low".into()),
        effort_relance: Some("high".into()),
        fichiers: Some(mots(&["src/a.rs", "docs/"])),
        critique: true,
        rouge: Some(Rouge::Nommes(mots(&["tests/a.rs", "tests/b.rs"]))),
        empreintes: vec![format!("docs/a.md {VIDE}")],
        proteges: mots(&[".agents/skills/", "Cargo.lock"]),
    }
}

/// La fiche d'une main nue que son plan ne borne pas.
fn nue() -> Evenement {
    Evenement::Fiche {
        vague: "v".into(),
        main: 1,
        modele: None,
        relance: None,
        effort: None,
        effort_relance: None,
        fichiers: None,
        critique: false,
        rouge: None,
        empreintes: Vec::new(),
        proteges: mots(&[".agents/skills/"]),
    }
}

#[test]
fn une_fiche_s_ecrit_dans_l_ordre_du_contrat_et_se_relit_a_l_identique() {
    let mut nommee_par_la_main = pleine();
    if let Evenement::Fiche { rouge, .. } = &mut nommee_par_la_main {
        *rouge = Some(Rouge::Declare);
    }
    let debut = concat!(
        r#""type":"vague.fiche","vague":"v","main":2,"modele":"haiku","relance":"sonnet","effort":"low","#,
        r#""effort_relance":"high","fichiers":"src/a.rs\ndocs/","critique":true,"rouge":"#
    );
    let fin = format!(
        concat!(r#","empreintes":"docs/a.md {}","proteges":".agents/skills/\nCargo.lock","#, r#""foi":"declare"}}"#),
        VIDE
    );
    let vide = concat!(
        r#""type":"vague.fiche","vague":"v","main":1,"modele":null,"relance":null,"effort":null,"#,
        r#""effort_relance":null,"fichiers":null,"critique":false,"rouge":null,"empreintes":"","#,
        r#""proteges":".agents/skills/","foi":"declare"}"#
    );
    let cas = [
        (pleine(), format!(r#"{debut}"tests/a.rs\ntests/b.rs"{fin}"#)),
        (nommee_par_la_main, format!(r#"{debut}"declared"{fin}"#)),
        (nue(), vide.to_string()),
    ];
    let dir = dossier("fiche-aller-retour");
    let fil = Fil::seance(&dir, "humain");
    for (fiche, _) in &cas {
        fil.noter(fiche).unwrap();
    }
    let ecrit = fs::read_to_string(dir.join(FICHIER)).unwrap();
    for ((_, corps), ligne) in cas.iter().zip(ecrit.lines()) {
        assert!(ligne.starts_with(r#"{"v":2,"#), "un type neuf ne change pas `v` : {ligne}");
        assert!(ligne.ends_with(corps.as_str()), "{ligne}\nn'est pas\n{corps}");
    }
    let Lecture { notes, ecarts } = lire(&dir).unwrap();
    assert!(ecarts.is_empty(), "{ecarts:?}");
    assert_eq!(notes.into_iter().map(|note| note.evenement).collect::<Vec<_>>(), cas.map(|(fiche, _)| fiche));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn une_fiche_aux_champs_faux_est_mal_formee() {
    let juste = format!(
        concat!(
            r#""type":"vague.fiche","vague":"v","main":1,"modele":"haiku","relance":"sonnet","effort":"low","#,
            r#""effort_relance":null,"fichiers":"src/a.rs","critique":false,"rouge":"tests/a.rs","#,
            r#""empreintes":"docs/a.md {}","proteges":".agents/skills/","foi":"declare""#
        ),
        VIDE
    );
    let change = |vieux: &str, neuf: &str| {
        assert_eq!(juste.matches(vieux).count(), 1, "{vieux}");
        juste.replace(vieux, neuf)
    };
    let epingle = format!("docs/a.md {VIDE}");
    let cas = [
        (change(r#""vague":"v","#, ""), "vague"),
        (change(r#""main":1"#, r#""main":0"#), "main"),
        (change(r#""main":1"#, r#""main":10001"#), "main"),
        (change(r#""modele":"haiku","#, ""), "modele"),
        (change(r#""modele":"haiku""#, r#""modele":"""#), "modele"),
        (change(r#""modele":"haiku""#, r#""modele":"un modele""#), "modele"),
        (change(r#""relance":"sonnet""#, r#""relance":7"#), "relance"),
        (change(r#""effort":"low""#, r#""effort":"lent""#), "effort"),
        (change(r#""effort":"low","#, ""), "effort"),
        (change(r#""effort_relance":null"#, r#""effort_relance":"""#), "effort_relance"),
        (change(r#""fichiers":"src/a.rs","#, ""), "fichiers"),
        (change(r#""fichiers":"src/a.rs""#, r#""fichiers":"src/a.rs\n""#), "fichiers"),
        (change(r#""critique":false"#, r#""critique":null"#), "critique"),
        (change(r#""critique":false"#, r#""critique":"oui""#), "critique"),
        (change(r#""rouge":"tests/a.rs""#, r#""rouge":"""#), "rouge"),
        (change(r#""rouge":"tests/a.rs""#, r#""rouge":true"#), "rouge"),
        (change(&epingle, "docs/a.md"), "empreintes"),
        (change(&epingle, VIDE), "empreintes"),
        (change(&epingle, &epingle.to_uppercase()), "empreintes"),
        (change(r#""proteges":".agents/skills/""#, r#""proteges":null"#), "proteges"),
        (change(r#""foi":"declare""#, r#""foi":"constate""#), "foi"),
        (format!(r#"{juste},"exact":"x""#), "champ en trop pour vague.fiche : « exact »"),
    ];
    // Chaque ligne fausse est suivie d'une juste, de la même séance : aucun trou ne s'y voit.
    let mut lignes = Vec::new();
    for (i, (faux, _)) in cas.iter().enumerate() {
        lignes.push(ligne_s(2 * i as u64 + 1, faux));
        lignes.push(ligne_s(2 * i as u64 + 2, &juste));
    }
    let dir = dossier("fiche-fausse");
    poser(&dir, &lignes.iter().map(String::as_str).collect::<Vec<_>>());
    let Lecture { notes, ecarts } = lire(&dir).unwrap();
    assert_eq!(codes(&ecarts), (0..cas.len()).map(|i| (2 * i + 1, 1009)).collect::<Vec<_>>(), "et aucun 1010");
    for ((_, refus), (faux, bout)) in ecarts.iter().zip(&cas) {
        assert!(refus.preuve.contains(bout), "la preuve devait nommer « {bout} » : {refus}\n{faux}");
    }
    assert_eq!(notes.len(), cas.len(), "les lignes justes se lisent");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn une_fiche_ne_change_rien_a_ce_que_status_dit_d_une_vague() {
    // Une vague d'une tâche, sans fiche puis avec : le rejeu en tire les mêmes états, et une fiche dont la tâche manque
    // n'ouvre pas de main.
    let ouverte =
        Evenement::Vague { vague: "v".into(), n: 1, depot: "/srv/depot".into(), verifier: None, objectif: "o".into() };
    let tache = Evenement::Tache {
        vague: "v".into(),
        main: 1,
        id: "a".into(),
        depend: Vec::new(),
        preuve: "cargo test".into(),
        objectif: "Écrire a.txt".into(),
    };
    let dite = |evenements: &[Evenement]| {
        let vagues = etat(evenements);
        let mains = &vagues[0].mains;
        mains.iter().map(|(k, main)| (*k, main.tentatives.len(), main.verdict, main.tache.clone())).collect::<Vec<_>>()
    };
    let sans = dite(&[ouverte.clone(), tache.clone()]);
    assert_eq!(dite(&[ouverte.clone(), tache.clone(), nue()]), sans);
    assert_eq!(
        dite(&[ouverte.clone(), tache, nue(), pleine()]),
        sans,
        "la fiche d'une main 2 que rien d'autre ne nomme"
    );
    assert_eq!(dite(&[ouverte, nue()]), [], "une fiche dont la tâche manque n'ouvre pas de main");
    assert!(etat(&[nue()]).is_empty(), "une fiche seule n'ouvre pas de vague");
}
