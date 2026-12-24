//! Les heures d'une preuve rejouée (`vague.preuve`) : ce que sa ligne écrit, ce qu'elle relit, et ce qu'elle refuse.

use super::*;

const DEBUT: &str = "2026-12-23T16:20:33.115Z";
const FIN: &str = "2026-12-23T16:27:29.716Z";

/// Cette preuve de la vague `v`, jouée de `debut` à `fin`.
fn jouee_entre(jouee: Jouee, debut: &str, fin: &str) -> PreuveVague {
    PreuveVague { vague: "v".into(), jouee, heures: Heures { debut: debut.into(), fin: fin.into() } }
}

/// Le fil du dossier, lu : ses notes et écarts, et ses lignes à part.
fn relu(dir: &Path) -> (Lecture, Vec<LancementLu>) {
    let octets = fs::read(dir.join(FICHIER)).unwrap();
    let ((lecture, issues, sceaux), lues) = lire_octets_avec_lancements(&dir.join(FICHIER), &octets).unwrap();
    assert!(issues.is_empty() && sceaux.is_empty());
    (lecture, lues)
}

#[test]
fn chaque_sorte_de_preuve_s_ecrit_dans_l_ordre_du_contrat_et_se_relit_a_l_identique() {
    let cas = [
        (Jouee::Base, r#""sorte":"base","main":null,"tentative":null"#),
        (Jouee::Tache { main: 2, tentative: 1 }, r#""sorte":"tache","main":2,"tentative":1"#),
        (Jouee::RougeDAbord { main: 2, tentative: 1 }, r#""sorte":"rouge_dabord","main":2,"tentative":1"#),
        (Jouee::Fusion { main: 2 }, r#""sorte":"fusion","main":2,"tentative":null"#),
    ];
    let dir = dossier("preuve-aller-retour");
    let fil = Fil::seance(&dir, "humain");
    for (jouee, _) in cas {
        fil.noter_preuve(&jouee_entre(jouee, DEBUT, FIN)).unwrap();
    }
    let ecrit = fs::read_to_string(dir.join(FICHIER)).unwrap();
    assert_eq!(ecrit.lines().count(), cas.len());
    for ((_, corps), ligne) in cas.iter().zip(ecrit.lines()) {
        assert!(ligne.starts_with(r#"{"v":2,"#), "un type neuf ne change pas `v` : {ligne}");
        let corps = format!(r#""type":"vague.preuve","vague":"v",{corps},"debut":"{DEBUT}","fin":"{FIN}"}}"#);
        assert!(ligne.ends_with(&corps), "{ligne}\nn'est pas\n{corps}");
    }
    // Une ligne à part, comme un lancement : lue sans écart, elle n'est pas une note, et le rejeu ne la voit pas.
    let (lecture, lues) = relu(&dir);
    assert_eq!(lecture, Lecture::default());
    assert_eq!(lues, cas.map(|(jouee, _)| LancementLu::Preuve(jouee_entre(jouee, DEBUT, FIN))));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn une_preuve_aux_champs_faux_est_mal_formee() {
    let juste = format!(
        concat!(
            r#""type":"vague.preuve","vague":"v","sorte":"tache","main":2,"tentative":1,"#,
            r#""debut":"{}","fin":"{}""#
        ),
        DEBUT, FIN
    );
    let change = |vieux: &str, neuf: &str| {
        assert_eq!(juste.matches(vieux).count(), 1, "{vieux}");
        juste.replace(vieux, neuf)
    };
    let de_sorte = |sorte: &str, main: &str, tentative: &str| {
        let qui = r#""sorte":"tache","main":2,"tentative":1"#;
        change(qui, &format!(r#""sorte":"{sorte}","main":{main},"tentative":{tentative}"#))
    };
    let cas = [
        (change(r#""vague":"v","#, ""), "« vague » manque"),
        (change(r#""sorte":"tache","#, ""), "« sorte » manque"),
        (change(r#""sorte":"tache""#, r#""sorte":null"#), "« sorte » manque"),
        (de_sorte("forme", "2", "1"), "« sorte » vaut \"forme\""),
        (de_sorte("rouge", "2", "1"), "« sorte » vaut \"rouge\""),
        (de_sorte("base", "2", "null"), "« sorte » vaut \"base\""),
        (de_sorte("base", "null", "1"), "« sorte » vaut \"base\""),
        (de_sorte("tache", "null", "1"), "« sorte » vaut \"tache\""),
        (de_sorte("tache", "2", "null"), "« sorte » vaut \"tache\""),
        (de_sorte("rouge_dabord", "null", "null"), "« sorte » vaut \"rouge_dabord\""),
        (de_sorte("fusion", "null", "null"), "« sorte » vaut \"fusion\""),
        (de_sorte("fusion", "2", "1"), "« sorte » vaut \"fusion\""),
        // Un nombre que la sorte n'a pas s'écrit `null` : absent, c'est une faute.
        (de_sorte("base", "null", "null").replace(r#""main":null,"#, ""), "« main » manque"),
        (de_sorte("fusion", "2", "null").replace(r#""tentative":null,"#, ""), "« tentative » manque"),
        (change(r#""main":2"#, r#""main":0"#), "« main » vaut 0"),
        (change(r#""main":2"#, r#""main":10001"#), "« main » vaut 10001"),
        (change(r#""main":2"#, r#""main":"2""#), "« main » manque ou n'est pas un entier"),
        (change(r#""tentative":1"#, r#""tentative":0"#), "« tentative » vaut 0"),
        (change(&format!(r#""debut":"{DEBUT}","#), ""), "« debut » manque"),
        (change(DEBUT, "2026-12-23 16:20:33"), "« debut » n'est pas un instant"),
        (change(&format!(r#""{DEBUT}""#), "null"), "« debut » manque"),
        (change(&format!(r#","fin":"{FIN}""#), ""), "« fin » manque"),
        (change(FIN, "2026-12-23T16:27:61Z"), "« fin » n'est pas un instant"),
        // La fin est avant le début, d'une milliseconde, puis d'une demi-seconde qu'un des deux n'écrit pas.
        (change(FIN, "2026-12-23T16:20:33.114Z"), "avant « debut »"),
        (change(DEBUT, "2026-12-23T16:27:29.5Z").replace(FIN, "2026-12-23T16:27:29Z"), "avant « debut »"),
        (format!(r#"{juste},"foi":"constate""#), "champ en trop pour vague.preuve : « foi »"),
    ];
    // Chaque ligne fausse est suivie d'une juste, de la même séance : aucun trou ne s'y voit.
    let mut lignes = Vec::new();
    for (i, (faux, _)) in cas.iter().enumerate() {
        lignes.push(ligne_s(2 * i as u64 + 1, faux));
        lignes.push(ligne_s(2 * i as u64 + 2, &juste));
    }
    let dir = dossier("preuve-fausse");
    poser(&dir, &lignes.iter().map(String::as_str).collect::<Vec<_>>());
    let (Lecture { notes, ecarts }, lues) = relu(&dir);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(codes(&ecarts), (0..cas.len()).map(|i| (2 * i + 1, 1009)).collect::<Vec<_>>(), "et aucun 1010");
    for ((_, refus), (faux, bout)) in ecarts.iter().zip(&cas) {
        assert!(refus.preuve.contains(bout), "la preuve devait nommer « {bout} » : {refus}\n{faux}");
    }
    assert_eq!(lues.len(), cas.len(), "les lignes justes se lisent");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn des_heures_se_relisent_a_la_milliseconde_et_la_fin_est_le_debut_plus_la_duree() {
    let corps = |debut: &str, fin: &str| {
        let qui = r#""type":"vague.preuve","vague":"v","sorte":"base","main":null,"tentative":null"#;
        format!(r#"{qui},"debut":"{debut}","fin":"{fin}""#)
    };
    let dir = dossier("preuve-milliseconde");
    poser(
        &dir,
        &[
            &ligne_s(1, &corps("2026-12-23T16:20:33Z", "2026-12-23T16:20:33.5Z")),
            &ligne_s(2, &corps("2026-12-23T16:20:33.50Z", "2026-12-23T16:20:33.5Z")),
        ],
    );
    let (lecture, lues) = relu(&dir);
    assert!(lecture.ecarts.is_empty(), "{:?}", lecture.ecarts);
    let (entiere, demie) = ("2026-12-23T16:20:33.000Z", "2026-12-23T16:20:33.500Z");
    let attendues = [(entiere, demie), (demie, demie)]
        .map(|(debut, fin)| jouee_entre(Jouee::Base, debut, fin))
        .map(LancementLu::Preuve);
    assert_eq!(lues, attendues);
    let _ = fs::remove_dir_all(&dir);
    // Ce que l'écrivain en fait : la durée s'ajoute au début, et se coupe à la milliseconde.
    let heures = |debut: &str, fin: &str| Heures { debut: debut.into(), fin: fin.into() };
    let dure = |micros| Heures::de(1_500, Duration::from_micros(micros));
    assert_eq!(dure(500_000), heures("1970-01-01T00:00:01.500Z", "1970-01-01T00:00:02.000Z"));
    assert_eq!(dure(999), heures("1970-01-01T00:00:01.500Z", "1970-01-01T00:00:01.500Z"));
}
