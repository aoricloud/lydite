//! La CI lue par workflow et par événement ; un statut arrivé avant le premier run ne donne plus de vert au premier
//! tour.
use super::*;
use crate::essais::forge::{Lieu, TETE, lieu, rendre_ci};

const T1: &str = "2026-11-02T10:00:00Z";
const T2: &str = "2026-11-02T10:05:00Z";
const T3: &str = "2026-11-02T10:06:00Z";

/// Un run terminé, tel que `gh run list --json` le rend : ce workflow, lancé par `evenement` à `instant`.
fn run(workflow: u64, evenement: &str, conclusion: &str, instant: &str) -> String {
    format!(
        concat!(
            r#"{{"conclusion":"{conclusion}","createdAt":"{instant}","event":"{evenement}","name":"test","#,
            r#""startedAt":"{instant}","status":"completed","workflowDatabaseId":{workflow},"workflowName":"ci"}}"#,
        ),
        conclusion = conclusion,
        instant = instant,
        evenement = evenement,
        workflow = workflow,
    )
}

/// Ce run, fini à `instant` : le `updatedAt` d'un run terminé.
fn fini(run: String, instant: &str) -> String {
    run.replacen('{', &format!(r#"{{"updatedAt":"{instant}","#), 1)
}

/// Ce run, avec ce `databaseId`.
fn numerote(run: String, numero: u64) -> String {
    run.replacen('{', &format!(r#"{{"databaseId":{numero},"#), 1)
}

/// Un statut du commit, tel que l'api le rend dans `statuses`.
fn statut(contexte: &str, etat: &str) -> String {
    format!(r#"{{"context":"{contexte}","state":"{etat}"}}"#)
}

fn classe(checks: &[String]) -> (Option<Couleur>, String) {
    let Ok(Json::Liste(checks)) = json::document(&format!("[{}]", checks.join(","))) else { panic!("{checks:?}") };
    classer(&checks)
}

#[test]
fn un_run_se_designe_par_son_workflow_et_son_evenement() {
    let (vert, rouge) = (Some(Couleur::Vert), Some(Couleur::Rouge));
    let (push, pr) = ("push", "pull_request");
    let ancien = |id, conclusion| {
        format!(
            concat!(
                r#"{{"conclusion":"{}","createdAt":"{}","name":"test","startedAt":"","#,
                r#""status":"completed","workflowName":"{}"}}"#,
            ),
            conclusion, T1, id
        )
    };
    let cas = [
        // Le rouge d'un `push` ne se cache pas sous le vert plus récent du `pull_request`.
        (
            vec![run(7, push, "failure", T1), run(7, pr, "success", T2)],
            rouge,
            "test (push) : FAILURE\ntest (pull_request) : SUCCESS",
        ),
        // Annulé puis suivi, par une règle `concurrency` commune aux deux événements : il ne compte pas, quel que soit
        // son rang dans la liste.
        (
            vec![fini(run(7, push, "cancelled", T1), T2), run(7, pr, "success", T2)],
            vert,
            "test (pull_request) : SUCCESS",
        ),
        (
            vec![run(7, pr, "success", T2), fini(run(7, push, "cancelled", T1), T3)],
            vert,
            "test (pull_request) : SUCCESS",
        ),
        // À la même seconde, le numéro du run départage, quel que soit l'ordre de la liste.
        (
            vec![numerote(run(7, pr, "success", T1), 9), numerote(fini(run(7, push, "cancelled", T1), T1), 8)],
            vert,
            "test (pull_request) : SUCCESS",
        ),
        (
            vec![numerote(fini(run(7, push, "cancelled", T1), T1), 9), numerote(run(7, pr, "success", T1), 8)],
            rouge,
            "test (push) : CANCELLED\ntest (pull_request) : SUCCESS",
        ),
        // Un run sauté n'est pas la suite d'un run annulé : rien n'y a tourné.
        (
            vec![fini(run(7, push, "cancelled", T1), T2), run(7, pr, "skipped", T2)],
            rouge,
            "test (push) : CANCELLED\ntest (pull_request) : SKIPPED",
        ),
        // Annulé puis suivi, il ne cache pas non plus le rouge d'avant lui.
        (
            vec![run(7, pr, "failure", T1), fini(run(7, pr, "cancelled", T2), T3), run(7, push, "success", T3)],
            rouge,
            "test (pull_request) : FAILURE\ntest (push) : SUCCESS",
        ),
        // Annulé sans suite : un échec, même à côté d'un run plus ancien du même workflow ou plus récent d'un autre.
        (vec![run(7, push, "cancelled", T1)], rouge, "test (push) : CANCELLED"),
        (
            vec![run(7, pr, "success", T1), run(7, push, "cancelled", T2)],
            rouge,
            "test (pull_request) : SUCCESS\ntest (push) : CANCELLED",
        ),
        (
            vec![fini(run(7, push, "cancelled", T1), T2), run(8, push, "success", T2)],
            rouge,
            "test (push) : CANCELLED\ntest (push) : SUCCESS",
        ),
        // Deux fichiers de workflow de même nom : aucun ne cache l'autre.
        (
            vec![run(7, push, "failure", T1), run(8, push, "success", T2)],
            rouge,
            "test (push) : FAILURE\ntest (push) : SUCCESS",
        ),
        // Le même workflow et le même événement : seul le plus récent compte.
        (vec![run(7, push, "failure", T1), run(7, push, "success", T2)], vert, "test (push) : SUCCESS"),
        // Mais un run sauté ne cache pas celui qui a tourné, et tout autre le remplace, même plus ancien.
        (vec![run(7, pr, "failure", T1), run(7, pr, "skipped", T2)], rouge, "test (pull_request) : FAILURE"),
        (vec![run(7, pr, "cancelled", T1), run(7, pr, "skipped", T2)], rouge, "test (pull_request) : CANCELLED"),
        (vec![run(7, pr, "skipped", T2), run(7, pr, "success", T1)], vert, "test (pull_request) : SUCCESS"),
        // Sans les deux champs neufs, un run se lit comme avant : désigné par son nom de workflow, sans événement.
        (vec![ancien("ci", "failure"), ancien("ci", "success")], vert, "test : SUCCESS"),
        (vec![ancien("ci", "failure"), ancien("doc", "success")], rouge, "test : FAILURE\ntest : SUCCESS"),
        // Sans workflow lisible, rien ne dit que l'un suit l'autre : l'annulé reste un échec.
        (vec![fini(ancien("", "cancelled"), T1), ancien("", "success")], rouge, "test : CANCELLED\ntest : SUCCESS"),
    ];
    for (checks, couleur, texte) in cas {
        assert_eq!(classe(&checks), (couleur, texte.to_string()), "{checks:?}");
    }
}

#[test]
fn un_run_annule_ne_s_ote_que_s_il_finit_quand_le_suivant_part() {
    // Le `push`, parti à 10:00, est annulé ; le `pull_request` du même workflow part à 10:05, et il est vert.
    let suivant = || run(7, "pull_request", "success", T2);
    let remplace = "test (pull_request) : SUCCESS";
    let garde = "test (push) : CANCELLED\ntest (pull_request) : SUCCESS";
    let cas = [
        // Une règle `concurrency` l'annule quand le suivant part : il finit au même instant, ou six minutes après.
        (Some(T2), true),
        (Some("2026-11-02T10:11:00Z"), true),
        // Son `timeout-minutes` l'a arrêté avant que l'autre parte, ou bien après : GitHub écrit `cancelled` aussi.
        (Some("2026-11-02T10:04:59Z"), false),
        (Some("2026-11-02T10:11:01Z"), false),
        (Some("2026-11-02T10:35:00Z"), false),
        // Le même jour une autre année, un autre mois, le lendemain : l'instant se lit en entier.
        (Some("2027-11-02T10:05:00Z"), false),
        (Some("2026-12-02T10:05:00Z"), false),
        (Some("2026-11-03T10:05:00Z"), false),
        // Rien ne dit quand il a fini.
        (None, false),
        (Some(""), false),
        (Some("0001-01-01T00:00:00Z"), false),
        (Some("hier"), false),
    ];
    for (fin, ote) in cas {
        let annule = run(7, "push", "cancelled", T1);
        let annule = fin.map_or(annule.clone(), |fin| fini(annule, fin));
        let attendu = if ote { (Some(Couleur::Vert), remplace) } else { (Some(Couleur::Rouge), garde) };
        assert_eq!(classe(&[annule, suivant()]), (attendu.0, attendu.1.to_string()), "{fin:?}");
    }
    // Le suivant relancé à 10:20 : son `startedAt` a changé, son `createdAt` dit encore quand il a remplacé l'autre.
    let relance = suivant().replace(&format!(r#""startedAt":"{T2}""#), r#""startedAt":"2026-11-02T10:20:00Z""#);
    let annule = fini(run(7, "push", "cancelled", T1), "2026-11-02T10:05:20Z");
    assert_eq!(classe(&[annule.clone(), relance]), (Some(Couleur::Vert), remplace.to_string()));
    // Sans `createdAt`, son `startedAt` le dit.
    let sans_creation = suivant().replace(&format!(r#""createdAt":"{T2}""#), r#""createdAt":"""#);
    assert_eq!(classe(&[annule, sans_creation]), (Some(Couleur::Vert), remplace.to_string()));
    // D'un jour, d'un mois, d'une année à l'autre, un 29 février compris, la seconde qui suit reste la suivante.
    for (depart, fin) in [
        ("2026-12-31T23:59:59Z", "2027-01-01T00:00:00Z"),
        ("2028-02-28T23:59:59Z", "2028-02-29T00:00:00Z"),
        ("2028-02-29T23:59:59Z", "2028-03-01T00:00:00Z"),
        ("2027-02-28T23:59:59Z", "2027-03-01T00:00:00Z"),
    ] {
        let annule = fini(run(7, "push", "cancelled", T1), fin);
        let checks = [annule, run(7, "pull_request", "success", depart)];
        assert_eq!(classe(&checks), (Some(Couleur::Vert), remplace.to_string()), "{depart} {fin}");
    }
}

fn forge(lieu: &Lieu) -> Forge<'_> {
    let distant = distant(&lieu.kraken, &lieu.depot).unwrap();
    Forge { gh: &lieu.gh.programme, dossier: &lieu.kraken, depot: &lieu.depot, distant, pause: &|_| {} }
}

#[test]
fn un_vert_sans_run_ne_se_croit_qu_au_second_tour_de_suite() {
    let lieu = lieu("forge-ci-statut-seul");
    let forge = forge(&lieu);
    let lire = |delai: Duration| forge.lire_ci(12, TETE, None, Duration::from_millis(10), delai);
    let vert = [statut("ci/externe", "success")];
    // Un statut vert et un run sauté, qui n'a rien vu, puis le premier run qui tourne, rouge.
    let saute = run(8, "push", "skipped", T1);
    rendre_ci(&lieu.gh, 1, TETE, std::slice::from_ref(&saute), &vert);
    rendre_ci(&lieu.gh, 4, TETE, &[saute, run(7, "push", "failure", T1)], &vert);
    let texte = "test (push) : SKIPPED\ntest (push) : FAILURE\nci/externe : SUCCESS".into();
    assert_eq!(lire(Duration::from_secs(60)), Ok(Ci { couleur: Couleur::Rouge, texte }));
    // Un statut vert seul à deux tours de suite.
    rendre_ci(&lieu.gh, 7, TETE, &[], &vert);
    rendre_ci(&lieu.gh, 10, TETE, &[], &vert);
    let ci = || Ci { couleur: Couleur::Vert, texte: "ci/externe : SUCCESS".into() };
    assert_eq!(lire(Duration::from_secs(60)), Ok(ci()));
    assert_eq!(lieu.appels_bien_partis(), 12);
    // Deux tours qui ne se suivent pas n'en font pas deux de suite.
    rendre_ci(&lieu.gh, 13, TETE, &[], &vert);
    rendre_ci(&lieu.gh, 16, TETE, &[], &[statut("ci/externe", "pending")]);
    rendre_ci(&lieu.gh, 19, TETE, &[], &vert);
    rendre_ci(&lieu.gh, 22, TETE, &[], &vert);
    assert_eq!(lire(Duration::from_secs(60)), Ok(ci()));
    assert_eq!(lieu.appels_bien_partis(), 24);
    // Le délai passe au premier tour : 8008, qui dit pourquoi.
    rendre_ci(&lieu.gh, 25, TETE, &[], &vert);
    let refus = lire(Duration::ZERO).unwrap_err();
    assert_eq!(refus.code, Code::CiMuette, "{refus}");
    let dit = "a green with no Actions run, or only skipped ones, is believed only when the next read says it again: ";
    assert!(refus.preuve.ends_with(&format!("{dit}ci/externe : SUCCESS")), "{refus}");
    let _ = fs::remove_dir_all(&lieu.racine);
}
