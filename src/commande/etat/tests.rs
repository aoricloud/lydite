use super::*;
use crate::branchements::dossier::Fil;
use crate::coeur::erreur::Code;
use crate::coeur::fil::{self, Couleur, lot};
use crate::conduite::mener::{annonce, toutes_constatees};
use crate::conduite::tentative::Pris;
use crate::essais::{MAINTENANT, V1, en_lettres, l_aide_dit, lacher, nombre_du_code, ouverture};
use std::env;
use std::fs;

mod json;

const V2: &str = "1761901200000_42_0";

fn debut(vague: &str, main: usize, tentative: usize) -> Evenement {
    Evenement::Debut { vague: vague.into(), main, tentative }
}

fn fin(vague: &str, main: usize, tentative: usize, (couleur, foi): (Couleur, Foi), texte: &str) -> Evenement {
    Evenement::Fin { vague: vague.into(), main, tentative, couleur, foi, texte: texte.into(), verif: None }
}

fn verdict(vague: &str, main: usize, (verdict, foi): (Verdict, Foi)) -> Evenement {
    Evenement::Verdict { vague: vague.into(), main, verdict, foi }
}

/// Le lancement d'une tentative, d'un profil qui exige ou demande le mur.
fn lancement(vague: &str, main: usize, tentative: usize, mur: fil::Mur) -> Evenement {
    Evenement::Lancement {
        vague: vague.into(),
        main,
        tentative,
        profil: "claude".into(),
        empreinte: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
        commande: false,
        modele: "sonnet".into(),
        effort: None,
        mur,
        reglages: "{}".into(),
        reglages_depot: String::new(),
    }
}

/// Le constat d'une tentative : le mur actif ou non, `None` si Claude Code ne l'a pas dit.
fn constat(vague: &str, main: usize, tentative: usize, mur_actif: Option<bool>) -> Evenement {
    Evenement::Constat { vague: vague.into(), main, tentative, version: Some("2.1.312".into()), mur_actif }
}

/// Ce que Kraken écrit : rouge et classée sont constatées ; verte et prise, constatées ou déclarées.
const ROUGE: (Couleur, Foi) = (Couleur::Rouge, Foi::Constate);
const VERTE: (Couleur, Foi) = (Couleur::Vert, Foi::Constate);
const VERTE_DECLAREE: (Couleur, Foi) = (Couleur::Vert, Foi::Declare);
const PRISE: (Verdict, Foi) = (Verdict::Prise, Foi::Constate);
const PRISE_DECLAREE: (Verdict, Foi) = (Verdict::Prise, Foi::Declare);
const CLASSEE: (Verdict, Foi) = (Verdict::Classee, Foi::Constate);

/// Deux vagues. L'ancienne a une main classée ; la dernière en a cinq : une prise, une prise déclarée, une classée
/// après deux échecs (son erreur tient sur plusieurs lignes), une en cours à sa tentative 2, et une pas commencée.
fn exemple() -> Vec<Evenement> {
    vec![
        ouverture(V1, 1, "Ancienne vague"),
        debut(V1, 1, 1),
        fin(V1, 1, 1, ROUGE, "lancement impossible de claude : introuvable"),
        verdict(V1, 1, CLASSEE),
        ouverture(V2, 5, "Écrire bonjour.txt"),
        debut(V2, 1, 1),
        fin(V2, 1, 1, VERTE, "bonjour.txt écrit"),
        verdict(V2, 1, PRISE),
        debut(V2, 2, 1),
        fin(V2, 2, 1, VERTE_DECLAREE, "bonjour.txt écrit\nPREUVE: vert"),
        verdict(V2, 2, PRISE_DECLAREE),
        debut(V2, 3, 1),
        fin(V2, 3, 1, ROUGE, "premier échec"),
        debut(V2, 3, 2),
        fin(
            V2,
            3,
            2,
            ROUGE,
            concat!(
                "vérification « cargo test » rouge (exit code: 101) :\n",
                "test bonjour ... ok\n",
                "test salut ... FAILED\n\n",
            ),
        ),
        verdict(V2, 3, CLASSEE),
        debut(V2, 4, 1),
        fin(V2, 4, 1, ROUGE, "premier échec"),
        debut(V2, 4, 2),
    ]
}

#[test]
fn kraken_etat_affiche_la_derniere_vague() {
    let attendu = format!(
        "Écrire bonjour.txt\n\
         main-{V2}-1 : taken\n\
         main-{V2}-2 : taken, declared, not proven\n\
         main-{V2}-3 : set aside: test salut ... FAILED\n\
         main-{V2}-4 : running, attempt 2\n\
         main-{V2}-5 : waiting\n\
         Cost: unknown · 6 hands, 2 retries, 1 set aside\n\
         Tokens: unknown\nEffort: Claude Code's default"
    );
    assert_eq!(rendu(&etat(&exemple()), MAINTENANT), attendu);
}

/// Deux échéances de bail, l'une passée à cette heure (sans décimale : le rejeu la range à la milliseconde), l'autre à
/// venir.
const PASSEE: &str = "2026-10-31T21:59:00Z";
const A_VENIR: &str = "2026-10-31T22:30:00.5Z";

/// Le sha d'où partent les vagues à plan de ces tests, et que leurs fusions notent.
const BASE: &str = "9f2c41a7d3b85e60c1a49d27b8e3f5a60d1c2b34";

fn assemblage(vague: &str) -> Evenement {
    let (branche, base, preuve) = (format!("lydite/vague-{vague}"), BASE.into(), "cargo test".into());
    Evenement::Assemblage { vague: vague.into(), branche, base, preuve }
}

fn tache(vague: &str, main: usize, id: &str, depend: &[&str]) -> Evenement {
    let depend = depend.iter().map(|id| id.to_string()).collect();
    let (preuve, objectif) = ("cargo test".into(), format!("Tâche {id}"));
    Evenement::Tache { vague: vague.into(), main, id: id.into(), depend, preuve, objectif }
}

fn bail(vague: &str, main: usize, tentative: usize, echeance: &str) -> Evenement {
    Evenement::Bail { vague: vague.into(), main, tentative, echeance: echeance.into() }
}

fn fusion(vague: &str, main: usize) -> Evenement {
    Evenement::Fusion { vague: vague.into(), main, sha: BASE.into(), verif: "vert".into() }
}

/// Le refus de la tâche par ce code, avec la règle du code.
fn refus(vague: &str, main: usize, code: Code) -> Evenement {
    let (regle, preuve, correction) = (code.regle().into(), format!("preuve {main}"), format!("correction {main}"));
    Evenement::Refus { vague: vague.into(), main, code: code.numero(), regle, preuve, correction, verif: None }
}

/// Ce que le fil note d'une main prise du premier coup : son bail, son début, sa fin verte et son verdict.
fn prise_de(vague: &str, main: usize) -> Vec<Evenement> {
    let verte = fin(vague, main, 1, VERTE, "fait");
    vec![bail(vague, main, 1, A_VENIR), debut(vague, main, 1), verte, verdict(vague, main, PRISE)]
}

/// Les notes d'une vague de deux mains, sous l'id de cette vague : ce qu'un test écrit au fil.
type Notes = fn(&str) -> Vec<Evenement>;

/// Ce que `lydite etat` dit de la tâche `t`, seule de la vague à plan V1, après ces événements.
fn etat_de_t(evenements: &[Evenement]) -> String {
    let tete = [ouverture(V1, 1, "o"), assemblage(V1), tache(V1, 1, "t", &[])];
    let texte = rendu(&etat(&[&tete[..], evenements].concat()), MAINTENANT);
    let prefixe = format!("main-{V1}-1 t : ");
    let ligne = texte.lines().find_map(|ligne| ligne.strip_prefix(&prefixe));
    ligne.unwrap_or_else(|| panic!("{texte}")).to_string()
}

#[test]
fn kraken_etat_affiche_une_vague_a_plan() {
    let rouge = concat!(
        "vérification « cargo test » rouge (exit code: 101) :\n",
        "test bonjour ... ok\n",
        "test salut ... FAILED\n\n",
    );
    let tache_rouge_deux_fois = vec![
        bail(V2, 3, 1, A_VENIR),
        debut(V2, 3, 1),
        fin(V2, 3, 1, ROUGE, "premier échec"),
        bail(V2, 3, 2, A_VENIR),
        debut(V2, 3, 2),
        fin(V2, 3, 2, ROUGE, rouge),
        verdict(V2, 3, CLASSEE),
    ];
    let tache_relancee = vec![
        bail(V2, 7, 1, A_VENIR),
        debut(V2, 7, 1),
        fin(V2, 7, 1, ROUGE, "premier échec"),
        bail(V2, 7, 2, A_VENIR),
        debut(V2, 7, 2),
    ];
    let evenements = [
        vec![
            ouverture(V2, 10, "Dix tâches"),
            assemblage(V2),
            tache(V2, 1, "a", &[]),
            tache(V2, 2, "b", &["a"]),
            tache(V2, 3, "c", &[]),
            tache(V2, 4, "d", &["c"]),
            tache(V2, 5, "e", &[]),
            tache(V2, 6, "f", &[]),
            tache(V2, 7, "g", &[]),
            tache(V2, 8, "h", &["a", "c"]),
            tache(V2, 9, "i", &["a"]),
            tache(V2, 10, "j", &["a", "f", "e"]),
        ],
        // a : prise, puis assemblée.
        prise_de(V2, 1),
        vec![fusion(V2, 1)],
        // b : prise, puis refusée à l'assemblage (un conflit) : le refus l'emporte sur son verdict.
        prise_de(V2, 2),
        vec![refus(V2, 2, Code::Conflit)],
        // c : rouge deux fois, classée.
        tache_rouge_deux_fois,
        // d : sautée, sans bac ni main, car c n'est pas assemblée.
        vec![refus(V2, 4, Code::Sautee)],
        // e : prise, elle attend son assemblage.
        prise_de(V2, 5),
        // f : sa main n'a rien rendu, et l'échéance de son bail est passée.
        vec![bail(V2, 6, 1, PASSEE), debut(V2, 6, 1)],
        // g : relancée, sa seconde tentative court dans son bail.
        tache_relancee,
        // h, i et j n'ont pas commencé : h attend c, les dépendances de i sont assemblées, j attend f et e.
    ]
    .concat();
    let attendu = [
        "Dix tâches".to_string(),
        format!("branch: lydite/vague-{V2} · proof: cargo test"),
        format!("main-{V2}-1 a : assembled"),
        format!("main-{V2}-2 b : refused (7007): {}", Code::Conflit.regle()),
        format!("main-{V2}-3 c : set aside: test salut ... FAILED"),
        format!("main-{V2}-4 d : refused (7011): {}", Code::Sautee.regle()),
        format!("main-{V2}-5 e : taken, waiting to be assembled"),
        format!("main-{V2}-6 f : no news since 2026-10-31T21:59:00.000Z (inferred)"),
        format!("main-{V2}-7 g : running, attempt 2"),
        format!("main-{V2}-8 h : waiting for c"),
        format!("main-{V2}-9 i : waiting"),
        format!("main-{V2}-10 j : waiting for f, e"),
        "Cost: unknown · 8 hands, 2 retries, 1 set aside, 2 refused".to_string(),
        "Tokens: unknown".to_string(),
        "Effort: Claude Code's default".to_string(),
    ];
    assert_eq!(rendu(&etat(&evenements), MAINTENANT), attendu.join("\n"));
    // Une même tâche remplit parfois plusieurs états à la fois : le premier de la liste l'emporte, et de la
    // fusion et du refus, le dernier noté.
    let refusee = |code: Code| format!("refused ({}): {}", code.numero(), code.regle());
    let classee =
        vec![bail(V1, 1, 1, A_VENIR), debut(V1, 1, 1), fin(V1, 1, 1, ROUGE, "rouge"), verdict(V1, 1, CLASSEE)];
    let sans_fin_et_passee = vec![bail(V1, 1, 1, PASSEE), debut(V1, 1, 1)];
    let cas: Vec<(&str, Vec<Evenement>, String)> = vec![
        ("la fusion l'emporte sur la prise", [prise_de(V1, 1), vec![fusion(V1, 1)]].concat(), "assembled".into()),
        (
            "le refus l'emporte sur la prise",
            [prise_de(V1, 1), vec![refus(V1, 1, Code::Conflit)]].concat(),
            refusee(Code::Conflit),
        ),
        (
            "le refus l'emporte sur la classée",
            [classee, vec![refus(V1, 1, Code::PreuveRouge)]].concat(),
            refusee(Code::PreuveRouge),
        ),
        (
            "le refus l'emporte sur le silence",
            [sans_fin_et_passee.clone(), vec![refus(V1, 1, Code::MainExpiree)]].concat(),
            refusee(Code::MainExpiree),
        ),
        (
            "le verdict l'emporte sur le silence",
            [sans_fin_et_passee, vec![verdict(V1, 1, PRISE)]].concat(),
            "taken, waiting to be assembled".into(),
        ),
        (
            "le dernier mot est au refus",
            [prise_de(V1, 1), vec![fusion(V1, 1), refus(V1, 1, Code::GitImpossible)]].concat(),
            refusee(Code::GitImpossible),
        ),
        (
            "le dernier mot est à la fusion",
            [prise_de(V1, 1), vec![refus(V1, 1, Code::GitImpossible), fusion(V1, 1)]].concat(),
            "assembled".into(),
        ),
        (
            "un verdict déclaré porte son mot",
            vec![
                bail(V1, 1, 1, A_VENIR),
                debut(V1, 1, 1),
                fin(V1, 1, 1, VERTE_DECLAREE, "fait\nPREUVE: vert"),
                verdict(V1, 1, PRISE_DECLAREE),
            ],
            "taken, declared, not proven, waiting to be assembled".into(),
        ),
        ("rien n'a commencé", vec![], "waiting".into()),
    ];
    for (quoi, evenements, attendu) in cas {
        assert_eq!(etat_de_t(&evenements), attendu, "{quoi}");
    }
}

#[test]
fn une_main_sans_nouvelles_n_est_jamais_dite_expiree() {
    // L'heure est 22:00:00.000. Une tentative sans fin dont l'échéance est atteinte : Kraken ne sait rien de sa
    // main, il a pu s'arrêter. Il le déduit, le dit, et ne la dit pas expirée. L'échéance se dit à la milliseconde.
    let tentative = |echeance: &str| vec![bail(V1, 1, 1, echeance), debut(V1, 1, 1)];
    let sans_nouvelles = |depuis: &str| format!("no news since {depuis} (inferred)");
    let cas = [
        // Passée d'une milliseconde, d'une seconde, d'un jour.
        ("2026-10-31T21:59:59.999Z", sans_nouvelles("2026-10-31T21:59:59.999Z")),
        ("2026-10-31T21:59:59Z", sans_nouvelles("2026-10-31T21:59:59.000Z")),
        ("2026-10-30T22:00:00.000Z", sans_nouvelles("2026-10-30T22:00:00.000Z")),
        // Atteinte à l'instant même, avec ou sans décimale : comme pour le bail, une échéance atteinte est échue.
        ("2026-10-31T22:00:00.000Z", sans_nouvelles("2026-10-31T22:00:00.000Z")),
        ("2026-10-31T22:00:00Z", sans_nouvelles("2026-10-31T22:00:00.000Z")),
        // À venir d'une milliseconde, d'une demi-seconde, d'une seconde.
        ("2026-10-31T22:00:00.001Z", "running, attempt 1".to_string()),
        ("2026-10-31T22:00:00.5Z", "running, attempt 1".to_string()),
        ("2026-10-31T22:00:01Z", "running, attempt 1".to_string()),
    ];
    for (echeance, attendu) in cas {
        let dit = etat_de_t(&tentative(echeance));
        assert_eq!(dit, attendu, "échéance {echeance}");
        assert!(!dit.contains("expir"), "une main sans nouvelles n'est pas dite expirée : {dit}");
    }
    // Seule la dernière tentative compte, avec sa propre échéance : la première a fini rouge, la seconde court.
    let relancee = |echeance: &str| {
        let premiere = [bail(V1, 1, 1, PASSEE), debut(V1, 1, 1), fin(V1, 1, 1, ROUGE, "rouge")];
        [&premiere[..], &[bail(V1, 1, 2, echeance), debut(V1, 1, 2)]].concat()
    };
    assert_eq!(etat_de_t(&relancee(A_VENIR)), "running, attempt 2");
    assert_eq!(etat_de_t(&relancee("2026-10-31T21:59:59.999Z")), sans_nouvelles("2026-10-31T21:59:59.999Z"));
    // Une tentative qui a fini n'est pas sans nouvelles, son échéance fût-elle passée ; sans bail, rien à déduire.
    let finie = [bail(V1, 1, 1, PASSEE), debut(V1, 1, 1), fin(V1, 1, 1, VERTE, "fait")];
    assert_eq!(etat_de_t(&finie), "running, attempt 1");
    assert_eq!(etat_de_t(&[debut(V1, 1, 1)]), "running, attempt 1");
    // Quand la vague a expiré la main elle-même, elle l'a noté : c'est son refus (7004), pas une déduction.
    let expiree = etat_de_t(&[bail(V1, 1, 1, PASSEE), debut(V1, 1, 1), refus(V1, 1, Code::MainExpiree)]);
    assert_eq!(expiree, format!("refused (7004): {}", Code::MainExpiree.regle()));
}

#[test]
fn des_copies_refusees_ou_sans_nouvelles_le_disent() {
    let evenements = [
        vec![ouverture(V1, 6, "Écrire bonjour.txt")],
        // 1 : sa main n'a rien rendu, et l'échéance de son bail est passée.
        vec![bail(V1, 1, 1, PASSEE), debut(V1, 1, 1)],
        // 2 : sa main est tuée à son délai, refusée (7005) : le refus l'emporte sur le verdict classé, que le fil
        // porte aussi.
        vec![
            bail(V1, 2, 1, A_VENIR),
            debut(V1, 2, 1),
            fin(V1, 2, 1, ROUGE, "main : temps dépassé (3600 s)"),
            refus(V1, 2, Code::MainTuee),
            verdict(V1, 2, CLASSEE),
        ],
        // 3 : en cours, dans son bail.
        vec![bail(V1, 3, 1, A_VENIR), debut(V1, 3, 1)],
        // 4 : prise et constatée.
        prise_de(V1, 4),
        // 5 : prise, qu'une fusion venue d'ailleurs ne dit pas assemblée : des copies n'ont pas d'assemblage.
        [prise_de(V1, 5), vec![fusion(V1, 5)]].concat(),
        // 6 : pas commencée.
    ]
    .concat();
    let attendu = [
        "Écrire bonjour.txt".to_string(),
        format!("main-{V1}-1 : no news since 2026-10-31T21:59:00.000Z (inferred)"),
        format!("main-{V1}-2 : refused (7005): {}", Code::MainTuee.regle()),
        format!("main-{V1}-3 : running, attempt 1"),
        format!("main-{V1}-4 : taken"),
        format!("main-{V1}-5 : taken"),
        format!("main-{V1}-6 : waiting"),
        "Cost: unknown · 5 hands, 0 retries, 1 set aside, 1 refused".to_string(),
        "Tokens: unknown".to_string(),
        "Effort: Claude Code's default".to_string(),
    ];
    assert_eq!(rendu(&etat(&evenements), MAINTENANT), attendu.join("\n"));
    // Leur code reste celui des prises constatées : deux copies prises donnent 0, une copie refusée donne 1.
    let dossier = env::temp_dir().join(format!("lydite-test-copies-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    let cas: [(&str, Notes, ExitCode); 2] = [
        ("deux copies prises", |v| [prise_de(v, 1), prise_de(v, 2)].concat(), ExitCode::SUCCESS),
        ("une copie refusée", |v| [prise_de(v, 1), vec![refus(v, 2, Code::MainTuee)]].concat(), ExitCode::FAILURE),
    ];
    for (i, (quoi, notes, attendu)) in cas.into_iter().enumerate() {
        let vague = format!("17619013000{i}_7_0");
        for evenement in [vec![ouverture(&vague, 2, quoi)], notes(&vague)].concat() {
            fil.noter(&evenement).unwrap();
        }
        assert_eq!(etat_dans(&dossier), Ok(attendu), "{quoi}");
    }
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn toutes_assemblees_si_chaque_tache_l_est() {
    let derniere = |evenements: Vec<Evenement>| etat(&evenements).pop().unwrap();
    let plan =
        |n: usize, suite: Vec<Evenement>| derniere([vec![ouverture(V1, n, "o"), assemblage(V1)], suite].concat());
    let assemblees = plan(2, vec![fusion(V1, 1), fusion(V1, 2)]);
    assert!(toutes_assemblees(&assemblees) && menee_a_bout(&assemblees));
    // Une prise n'est pas une assemblée : elle attend son assemblage, et le code de la vague reste à 1 alors que
    // ses mains sont toutes prises et constatées.
    let prises = plan(2, [prise_de(V1, 1), vec![fusion(V1, 1)], prise_de(V1, 2)].concat());
    assert!(toutes_prises(&prises) && !toutes_assemblees(&prises) && !menee_a_bout(&prises));
    // Une refusée, une refusée après avoir été assemblée, une tâche absente (la vague en compte trois), une tâche
    // de trop, une vague sans ouverture, une vague sans tâche.
    let refusee = plan(2, vec![fusion(V1, 1), refus(V1, 2, Code::Conflit)]);
    let defaite = plan(2, vec![fusion(V1, 1), fusion(V1, 2), refus(V1, 2, Code::GitImpossible)]);
    let absente = plan(3, vec![fusion(V1, 1), fusion(V1, 2)]);
    let de_trop = plan(2, vec![fusion(V1, 1), fusion(V1, 2), fusion(V1, 3)]);
    let sans_ouverture = derniere(vec![fusion(V1, 1)]);
    let sans_tache = derniere(vec![assemblage(V1)]);
    for (quoi, vague) in [
        ("refusée", refusee),
        ("défaite", defaite),
        ("absente", absente),
        ("de trop", de_trop),
        ("sans ouverture", sans_ouverture),
        ("sans tâche", sans_tache),
    ] {
        assert!(!toutes_assemblees(&vague) && !menee_a_bout(&vague), "{quoi}");
    }
    // Des copies gardent le code des prises constatées.
    let copies = derniere(vec![ouverture(V1, 2, "o"), verdict(V1, 1, PRISE), verdict(V1, 2, PRISE)]);
    assert!(menee_a_bout(&copies) && !toutes_assemblees(&copies));
    // `lydite etat` ne sort en 0 que sur une vague à plan toute assemblée : cinq vagues de deux tâches, ajoutées au
    // même fil, dont seule la dernière compte.
    let dossier = env::temp_dir().join(format!("lydite-test-assemblees-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    let cas: [(&str, Notes, ExitCode); 5] = [
        ("deux tâches assemblées", |v| vec![fusion(v, 1), fusion(v, 2)], ExitCode::SUCCESS),
        ("une prise non assemblée", |v| [vec![fusion(v, 1)], prise_de(v, 2)].concat(), ExitCode::FAILURE),
        ("une refusée", |v| vec![fusion(v, 1), refus(v, 2, Code::Conflit)], ExitCode::FAILURE),
        ("une classée", |v| vec![fusion(v, 1), verdict(v, 2, CLASSEE)], ExitCode::FAILURE),
        ("deux tâches assemblées, de nouveau", |v| vec![fusion(v, 1), fusion(v, 2)], ExitCode::SUCCESS),
    ];
    for (i, (quoi, notes, attendu)) in cas.into_iter().enumerate() {
        let vague = format!("17619013000{i}_7_0");
        let ouverte = vec![ouverture(&vague, 2, quoi), assemblage(&vague)];
        let taches = vec![tache(&vague, 1, "a", &[]), tache(&vague, 2, "b", &["a"])];
        for evenement in [ouverte, taches, notes(&vague)].concat() {
            fil.noter(&evenement).unwrap();
        }
        assert_eq!(etat_dans(&dossier), Ok(attendu), "{quoi}");
    }
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn kraken_etat_dit_le_mur() {
    use crate::coeur::fil::Mur::{Demande, Exige};
    // Une vague de sept mains, chacune d'un cas : le mot du mur finit la ligne de la main, d'après sa dernière
    // tentative.
    let evenements = vec![
        ouverture(V2, 7, "Écrire bonjour.txt"),
        // 1 : Claude Code dit son mur actif. Constaté, quoi que le profil ait demandé.
        debut(V2, 1, 1),
        lancement(V2, 1, 1, Exige),
        constat(V2, 1, 1, Some(true)),
        fin(V2, 1, 1, VERTE, "bonjour.txt écrit"),
        verdict(V2, 1, PRISE),
        // 2 : Claude Code dit son mur inactif. Constaté aussi, même si le profil l'exigeait.
        debut(V2, 2, 1),
        lancement(V2, 2, 1, Exige),
        constat(V2, 2, 1, Some(false)),
        fin(V2, 2, 1, VERTE, "bonjour.txt écrit"),
        verdict(V2, 2, PRISE),
        // 3 : un constat qui ne dit rien du mur laisse le lancement : exigé, déclaré.
        debut(V2, 3, 1),
        lancement(V2, 3, 1, Exige),
        constat(V2, 3, 1, None),
        fin(V2, 3, 1, ROUGE, "hand: settings not applied"),
        verdict(V2, 3, CLASSEE),
        // 4 : pas de constat (la main est encore en route) : demandé, non exigé, déclaré.
        debut(V2, 4, 1),
        lancement(V2, 4, 1, Demande),
        // 5 : un fil d'avant M2, sans lancement ni constat : rien.
        debut(V2, 5, 1),
        fin(V2, 5, 1, VERTE, "bonjour.txt écrit"),
        verdict(V2, 5, PRISE),
        // 6 : la dernière tentative l'emporte. La première avait un mur actif constaté, la relance seulement le
        // lancement : demandé, non exigé.
        debut(V2, 6, 1),
        lancement(V2, 6, 1, Exige),
        constat(V2, 6, 1, Some(true)),
        fin(V2, 6, 1, ROUGE, "premier échec"),
        debut(V2, 6, 2),
        lancement(V2, 6, 2, Demande),
        // 7 : une relance sans lancement ni constat n'a pas de mot, même si sa première tentative en avait un.
        debut(V2, 7, 1),
        lancement(V2, 7, 1, Exige),
        constat(V2, 7, 1, Some(true)),
        fin(V2, 7, 1, ROUGE, "premier échec"),
        debut(V2, 7, 2),
    ];
    let attendu = format!(
        "Écrire bonjour.txt\n\
         main-{V2}-1 : taken · wall active (observed)\n\
         main-{V2}-2 : taken · wall inactive (observed)\n\
         main-{V2}-3 : set aside: hand: settings not applied · wall required (declared)\n\
         main-{V2}-4 : running, attempt 1 · wall requested, not required (declared)\n\
         main-{V2}-5 : taken\n\
         main-{V2}-6 : running, attempt 2 · wall requested, not required (declared)\n\
         main-{V2}-7 : running, attempt 2\n\
         Cost: unknown · 9 hands, 2 retries, 1 set aside\n\
         Tokens: unknown\nEffort: Claude Code's default"
    );
    let vagues = etat(&evenements);
    assert_eq!(rendu(&vagues, MAINTENANT), attendu);
    // La fonction à part, pour qui rend d'autres lignes : rien sans main, et un constat sans lancement se dit.
    let main = |n| vagues[0].mains.get(&n);
    assert_eq!(mot_du_mur(None), "");
    assert_eq!(mot_du_mur(main(1)), " · wall active (observed)");
    assert_eq!(mot_du_mur(main(5)), "");
    let seul = etat(&[constat(V1, 1, 1, Some(false))]);
    assert_eq!(mot_du_mur(seul[0].mains.get(&1)), " · wall inactive (observed)");
    // La ligne d'une tâche de vague à plan finit par le même mot, par la même fonction : son état d'abord.
    let lancee = [bail(V1, 1, 1, A_VENIR), debut(V1, 1, 1), lancement(V1, 1, 1, Exige)];
    assert_eq!(etat_de_t(&lancee), "running, attempt 1 · wall required (declared)");
    let assemblee = [constat(V1, 1, 1, Some(true)), fin(V1, 1, 1, VERTE, "fait"), verdict(V1, 1, PRISE)];
    let assemblee = [&lancee[..], &assemblee[..], &[fusion(V1, 1)]].concat();
    assert_eq!(etat_de_t(&assemblee), "assembled · wall active (observed)");
}

#[test]
fn kraken_etat_dit_le_mur_natif_declare() {
    // Un profil `mur = natif` : le lancement le déclare, et la ligne le dit comme ses deux voisines, sans rien changer
    // à celle d'un mur exigé par srt.
    let natif = etat(&[ouverture(V2, 2, "Écrire bonjour.txt"), debut(V2, 1, 1), lancement(V2, 1, 1, fil::Mur::Natif)]);
    assert_eq!(mot_du_mur(natif[0].mains.get(&1)), " · wall required, native (declared)");
    let exige = etat(&[ouverture(V2, 2, "Écrire bonjour.txt"), debut(V2, 1, 1), lancement(V2, 1, 1, fil::Mur::Exige)]);
    assert_eq!(mot_du_mur(exige[0].mains.get(&1)), " · wall required (declared)");
    let ligne = format!("main-{V2}-1 : running, attempt 1 · wall required, native (declared)");
    assert!(rendu(&natif, MAINTENANT).contains(&ligne), "{ligne}");
    // Un constat qui dit le mur actif l'emporte sur le mot déclaré, natif comme les autres.
    let constate = etat(&[
        ouverture(V2, 2, "Écrire bonjour.txt"),
        debut(V2, 1, 1),
        lancement(V2, 1, 1, fil::Mur::Natif),
        constat(V2, 1, 1, Some(true)),
    ]);
    assert_eq!(mot_du_mur(constate[0].mains.get(&1)), " · wall active (observed)");
}

/// Le sha de la tête que la forge pousse dans ces tests, et l'adresse de la PR 12 qu'elle ouvre.
const TETE: &str = "c3a91e07d5f2486b0a7e3d915c28b4f60e1d7a39";
const URL_DE_LA_PR: &str = "https://github.com/exemple/depot/pull/12";

/// La branche distante où la forge pousse la vague : celle de son assemblage.
fn branche_de(vague: &str) -> String {
    format!("lydite/vague-{vague}")
}

fn poussee(vague: &str, branche: &str) -> Evenement {
    Evenement::Poussee { vague: vague.into(), branche: branche.into(), sha: TETE.into() }
}

/// La PR 12 que `vague` note, portée par `branche` : celle de la vague, ou celle d'une vague qu'elle relance.
fn pr(vague: &str, branche: &str, foi: Foi) -> Evenement {
    let (vague, branche, base) = (vague.into(), branche.into(), "main".into());
    Evenement::Pr { vague, branche, base, sha: TETE.into(), numero: 12, url: URL_DE_LA_PR.into(), foi }
}

fn ci(vague: &str, couleur: Couleur, foi: Foi) -> Evenement {
    let texte = "test (linux) : SUCCESS".into();
    Evenement::Ci { vague: vague.into(), numero: 12, sha: TETE.into(), couleur, texte, foi }
}

/// L'assemblage d'une vague partie de la tête que [`pr`] porte.
fn depuis_la_tete(vague: &str) -> Evenement {
    let (branche, base, preuve) = (branche_de(vague), TETE.into(), "cargo test".into());
    Evenement::Assemblage { vague: vague.into(), branche, base, preuve }
}

/// La consigne de la main 1 d'une relance de la CI, à sa première tentative.
fn consigne_de_relance(vague: &str) -> Evenement {
    Evenement::Consigne {
        vague: vague.into(),
        main: 1,
        tentative: 1,
        role: fil::Role::Relance,
        consigne: "c".repeat(64),
        systeme: None,
        lecons: String::new(),
        ecartees: String::new(),
        mesure: String::new(),
    }
}

/// Un refus de forge de ce code, aux textes de l'essai : le fil ne tient que le numéro du code, et `lydite etat` dit
/// la règle que porte la note.
fn refus_de_forge(vague: &str, code: u16) -> Evenement {
    let (regle, preuve, correction) = ("Une règle de l'essai.".into(), format!("preuve {code}"), "Corrige.".into());
    Evenement::RefusForge { vague: vague.into(), code, regle, preuve, correction }
}

/// Les notes d'une vague à plan dont les tâches `ids`, indépendantes, sont toutes assemblées, et ce que `lydite etat`
/// en dit.
fn assemblees(vague: &str, objectif: &str, ids: &[&str]) -> (Vec<Evenement>, String) {
    let mut notes = vec![ouverture(vague, ids.len(), objectif), assemblage(vague)];
    notes.extend((1..).zip(ids).map(|(main, id)| tache(vague, main, id, &[])));
    notes.extend((1..=ids.len()).map(|main| fusion(vague, main)));
    let lignes: String = (1..).zip(ids).map(|(main, id)| format!("\nmain-{vague}-{main} {id} : assembled")).collect();
    let texte = format!("{objectif}\nbranch: lydite/vague-{vague} · proof: cargo test{lignes}");
    (notes, texte)
}

/// Écrit ces événements au fil d'un dossier neuf, comme Kraken, puis rend ce que `lydite etat` en dit : son texte et
/// son code de sortie.
fn etat_du_fil(evenements: &[Evenement]) -> (String, ExitCode) {
    let dossier = env::temp_dir().join(format!("lydite-test-forge-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    for evenement in evenements {
        fil.noter(evenement).unwrap();
    }
    let Lecture { notes, ecarts } = crate::branchements::dossier::lire(&dossier).unwrap();
    assert!(ecarts.is_empty(), "{ecarts:?}");
    let lus: Vec<Evenement> = notes.into_iter().map(|note| note.evenement).collect();
    assert_eq!(lus, evenements, "le fil rend ce qu'on y a écrit");
    let code = etat_dans(&dossier).unwrap();
    let _ = fs::remove_dir_all(&dossier);
    // Les lignes de reçu de chaque vague (coût, jetons, effort) ont leurs propres essais : ici, le reste du texte.
    let texte = rendu(&etat(&lus), MAINTENANT);
    let sans_recu: Vec<&str> = texte
        .lines()
        .filter(|ligne| {
            !ligne.starts_with("Cost: ") && !ligne.starts_with("Tokens: ") && !ligne.starts_with("Effort: ")
        })
        .collect();
    (sans_recu.join("\n"), code)
}

#[test]
fn kraken_etat_dit_la_pr_et_sa_ci() {
    let branche = branche_de(V1);
    let ligne_pr = |ci: &str| format!("PR 12 · {URL_DE_LA_PR} · {ci}");
    let refusee = |code: u16| format!("refused ({code}): Une règle de l'essai.");
    let ouverte = || vec![poussee(V1, &branche), pr(V1, &branche, Foi::Constate)];
    let verte = || ci(V1, Couleur::Vert, Foi::Constate);
    // Chaque cas : les notes de forge qui suivent les deux tâches assemblées, les lignes que `lydite etat` ajoute à
    // leur texte, et son code. Seule une CI verte constatée, sans refus de forge, donne 0.
    let cas = [
        ("PR verte", [ouverte(), vec![verte()]].concat(), vec![ligne_pr("CI green (observed)")], ExitCode::SUCCESS),
        (
            "PR rouge",
            [ouverte(), vec![ci(V1, Couleur::Rouge, Foi::Constate)]].concat(),
            vec![ligne_pr("CI red (observed)")],
            ExitCode::FAILURE,
        ),
        ("CI en attente", ouverte(), vec![ligne_pr("CI pending")], ExitCode::FAILURE),
        ("refusée en forge, sans PR", vec![refus_de_forge(V1, 8005)], vec![refusee(8005)], ExitCode::FAILURE),
        (
            "refusée en forge, la CI muette",
            [ouverte(), vec![refus_de_forge(V1, 8008)]].concat(),
            vec![ligne_pr("CI pending"), refusee(8008)],
            ExitCode::FAILURE,
        ),
        (
            "refusée en forge, malgré sa CI verte",
            [ouverte(), vec![verte(), refus_de_forge(V1, 8010)]].concat(),
            vec![ligne_pr("CI green (observed)"), refusee(8010)],
            ExitCode::FAILURE,
        ),
        ("poussée seule, sans PR", vec![poussee(V1, &branche)], vec![], ExitCode::FAILURE),
    ];
    let (taches, texte) = assemblees(V1, "Deux tâches", &["a", "b"]);
    for (quoi, forge, lignes, attendu) in cas {
        let (dit, code) = etat_du_fil(&[taches.clone(), forge].concat());
        let attendu_texte = [vec![texte.clone()], lignes].concat().join("\n");
        assert_eq!((dit, code), (attendu_texte, attendu), "{quoi}");
    }
    // Une vague sans note de forge garde la règle de M3b : ses tâches assemblées donnent 0, sans ligne de PR.
    assert_eq!(etat_du_fil(&taches), (texte, ExitCode::SUCCESS));
}

#[test]
fn kraken_etat_ne_dit_pas_comme_un_fait_une_pr_declaree() {
    // Une PR et une CI déclarées, que Kraken n'a pas lues, ne s'affichent pas et ne comptent pas : la vague garde la
    // règle de M3b, comme si le fil n'en disait rien.
    let branche = branche_de(V1);
    let (taches, texte) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let declarees = vec![pr(V1, &branche, Foi::Declare), ci(V1, Couleur::Vert, Foi::Declare)];
    assert_eq!(etat_du_fil(&[taches.clone(), declarees].concat()), (texte.clone(), ExitCode::SUCCESS));
    // Une CI verte déclarée ne sauve pas une CI rouge constatée : seule la constatée est prise.
    let constatee = vec![pr(V1, &branche, Foi::Constate), ci(V1, Couleur::Rouge, Foi::Constate)];
    let verte_declaree = vec![ci(V1, Couleur::Vert, Foi::Declare)];
    let (dit, code) = etat_du_fil(&[taches, constatee, verte_declaree].concat());
    assert_eq!(code, ExitCode::FAILURE);
    assert_eq!(dit, format!("{texte}\nPR 12 · {URL_DE_LA_PR} · CI red (observed)"));
}

#[test]
fn kraken_etat_montre_la_vague_relancee_avant_sa_relance() {
    const V0: &str = "1761901000000_7_0";
    let (v1, v2) = (branche_de(V1), branche_de(V2));
    let (ancienne, _) = assemblees(V0, "Une vague plus ancienne", &["a"]);
    let (relancee, texte_relancee) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let (relance, texte_relance) = assemblees(V2, "Make the CI of PR 12 green", &["ci"]);
    let ligne_pr = |ci: &str| format!("PR 12 · {URL_DE_LA_PR} · {ci}");
    // V1 ouvre sa PR 12, dont la CI est rouge ; sa relance V2 pousse dans la même branche, sous son id, et la CI est
    // verte.
    let ouverte = vec![poussee(V1, &v1), pr(V1, &v1, Foi::Constate), ci(V1, Couleur::Rouge, Foi::Constate)];
    let suite = vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate), ci(V2, Couleur::Vert, Foi::Constate)];
    let fil = [ancienne.clone(), relancee.clone(), ouverte.clone(), relance.clone(), suite].concat();
    // La vague relancée d'abord, puis sa relance ; la vague plus ancienne n'est pas montrée. Les deux sont menées à
    // bout, et la dernière CI est verte : le code est 0.
    let (rouge, verte) = (ligne_pr("CI red (observed)"), ligne_pr("CI green (observed)"));
    let attendu = format!("{texte_relancee}\n{rouge}\n\n{texte_relance}\n{verte}");
    assert_eq!(etat_du_fil(&fil), (attendu, ExitCode::SUCCESS));
    // Le lien vient de la branche que la PR nomme, pas de l'ordre du fil : une vague qui pousse la sienne ne relance
    // rien, et se montre seule.
    let propre = vec![poussee(V2, &v2), pr(V2, &v2, Foi::Constate), ci(V2, Couleur::Vert, Foi::Constate)];
    let fil = [relancee.clone(), ouverte.clone(), relance.clone(), propre].concat();
    assert_eq!(etat_du_fil(&fil), (format!("{texte_relance}\n{verte}"), ExitCode::SUCCESS));
    // De même, une relance dont le fil ne porte pas la vague relancée se montre seule, sa CI en attente.
    let seule = [ancienne, relance.clone(), vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate)]].concat();
    assert_eq!(etat_du_fil(&seule), (format!("{texte_relance}\n{}", ligne_pr("CI pending")), ExitCode::FAILURE));
    // Rouge encore : la CI de la relance est rouge, et la vague relancée a le refus 8011 (une seule relance).
    let encore = vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate), ci(V2, Couleur::Rouge, Foi::Constate)];
    let fil = [relancee, ouverte.clone(), vec![refus_de_forge(V1, 8011)], relance.clone(), encore].concat();
    let (dit, code) = etat_du_fil(&fil);
    assert_eq!(code, ExitCode::FAILURE);
    let attendu =
        format!("{texte_relancee}\n{rouge}\nrefused (8011): Une règle de l'essai.\n\n{texte_relance}\n{rouge}");
    assert_eq!(dit, attendu);
    // La relance est assemblée, puis tuée avant toute note de forge, dans un fil d'avant `vague.fin` : la dernière CI
    // lue est celle de la vague relancée, rouge, et le code est 1.
    let (relancee, _) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let sans_forge = [&relance[..], &[depuis_la_tete(V2), consigne_de_relance(V2)]].concat();
    let (dit, code) = etat_du_fil(&[relancee, ouverte.clone(), sans_forge].concat());
    assert_eq!(dit, format!("{texte_relancee}\n{rouge}\n\n{texte_relance}"));
    assert_eq!(code, ExitCode::FAILURE);
    // La vague relancée a une tâche dehors (b, refusée à l'assemblage) : la CI de la relance est verte, et le code
    // reste 1.
    let (mut dehors, _) = assemblees(V1, "Deux tâches", &["a", "b"]);
    dehors.pop(); // la fusion de b
    dehors.push(refus(V1, 2, Code::Conflit));
    let suite = vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate), ci(V2, Couleur::Vert, Foi::Constate)];
    let (dit, code) = etat_du_fil(&[dehors, ouverte, relance, suite].concat());
    assert_eq!(code, ExitCode::FAILURE, "{dit}");
    let b = format!("main-{V1}-2 b : refused (7007): {}", Code::Conflit.regle());
    assert!(dit.contains(&b) && dit.contains(&verte), "{dit}");
}

/// Les vagues de M5 de ces tests, dans l'ordre où le fil les nomme : le découpage, la relecture et la correction.
const DECOUPAGE: &str = "1761900900000_7_0";
const RELECTURE: &str = "1761901050000_7_0";
const CORRECTION: &str = "1761901060000_7_0";
/// Le relecteur de la seconde relecture, celle de la correction.
const SECONDE: &str = "1761901070000_7_0";

/// L'empreinte que porte le plan d'un découpage dans ces tests : celle d'un texte vide, que le fil ne recalcule pas.
const EMPREINTE_DU_PLAN: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// La vague de copies du découpeur, une main prise au premier coup, avec ce verdict.
fn decoupeur_pris(issue: (Verdict, Foi)) -> Vec<Evenement> {
    let vague = DECOUPAGE;
    vec![
        ouverture(vague, 1, "Découper l'objectif"),
        debut(vague, 1, 1),
        fin(vague, 1, 1, VERTE, "PLAN.lydite écrit"),
        verdict(vague, 1, issue),
    ]
}

/// Le découpeur classé : rouge deux fois, la seconde sur un plan que Kraken refuse.
fn decoupeur_classe() -> Vec<Evenement> {
    let vague = DECOUPAGE;
    vec![
        ouverture(vague, 1, "Découper l'objectif"),
        debut(vague, 1, 1),
        fin(vague, 1, 1, ROUGE, "PLAN.lydite manque"),
        debut(vague, 1, 2),
        fin(vague, 1, 2, ROUGE, "plan refusé\n6021 : le plan ne contient aucune tâche\n"),
        verdict(vague, 1, CLASSEE),
    ]
}

/// Le plan de `taches` tâches que prend le découpage.
fn plan_pris(taches: usize) -> Evenement {
    let (vague, empreinte, plan) = (DECOUPAGE.into(), EMPREINTE_DU_PLAN.into(), "plan 1\nobjectif : o".into());
    Evenement::Decoupage { vague, taches, empreinte, plan }
}

/// La vague `vague` joue le plan du découpage de ces tests.
fn joue(vague: &str) -> Evenement {
    Evenement::Joue { vague: vague.into(), decoupage: DECOUPAGE.into() }
}

/// La vague d'une main du relecteur, prise du premier coup, puis ce qu'elle a rendu de la vague `relue`.
fn relecture_rendue(relue: &str, n: usize, bloquantes: usize) -> Vec<Evenement> {
    let remarques = "remarques 1".into();
    let rendu = Evenement::Relecture { vague: RELECTURE.into(), relue: relue.into(), n, bloquantes, remarques };
    [vec![ouverture(RELECTURE, 1, "Relire le travail critique")], prise_de(RELECTURE, 1), vec![rendu]].concat()
}

/// La vague de correction de la vague `corrige` : une tâche `correction`, dont `issue` est la fusion ou le refus.
fn correction_de_la(corrige: &str, issue: Evenement) -> Vec<Evenement> {
    let lien = Evenement::Correction { vague: CORRECTION.into(), corrige: corrige.into() };
    let ouverte = ouverture(CORRECTION, 1, "Corrige au plus petit les remarques bloquantes de la relecture");
    vec![ouverte, assemblage(CORRECTION), lien, tache(CORRECTION, 1, "correction", &[]), issue]
}

/// La ligne que `lydite etat` dit d'un découpage qui a pris un plan de `taches` tâches.
fn ligne_du_decoupage_pris(taches: usize) -> String {
    format!("Split: {taches} tasks · main-{DECOUPAGE}-1 · taken (observed)")
}

#[test]
fn kraken_etat_dit_la_chaine_d_une_vague_decoupee() {
    let (plan, texte) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let decoupee = [decoupeur_pris(PRISE), vec![plan_pris(2)], plan, vec![joue(V1)]].concat();
    // Le texte attendu : la ligne du découpage, la vague comme en M3b, puis ces lignes.
    let dit =
        |lignes: &[String]| [vec![ligne_du_decoupage_pris(2), texte.clone()], lignes.to_vec()].concat().join("\n");
    // Une vague découpée et assemblée : sa première ligne est celle de son découpage, et le code est 0.
    assert_eq!(etat_du_fil(&decoupee), (dit(&[]), ExitCode::SUCCESS));
    // Un découpage observé (`--observer`) : aucune vague ne joue son plan, il ne dit que sa ligne, et le code est 0.
    let observe = [decoupeur_pris(PRISE), vec![plan_pris(3)]].concat();
    assert_eq!(etat_du_fil(&observe), (ligne_du_decoupage_pris(3), ExitCode::SUCCESS));
    // Un découpage classé : il se dit comme une vague de copies, sa main classée, et le code est 1.
    let attendu =
        format!("Découper l'objectif\nmain-{DECOUPAGE}-1 : set aside: 6021 : le plan ne contient aucune tâche");
    assert_eq!(etat_du_fil(&decoupeur_classe()), (attendu, ExitCode::FAILURE));
    // Relue, sans remarque bloquante : la ligne de la relecture suit les tâches, le relecteur ne se montre pas, et le
    // code est 0.
    let sans_bloquante = [decoupee.clone(), relecture_rendue(V1, 2, 0)].concat();
    let ligne = "Review: 2 remarks, 0 blocking".to_string();
    assert_eq!(etat_du_fil(&sans_bloquante), (dit(&[ligne]), ExitCode::SUCCESS));
    // Relue, corrigée : la correction suit la relecture, et le code est 0.
    let corrigee = correction_de_la(V1, fusion(CORRECTION, 1));
    let corrigee = [decoupee.clone(), relecture_rendue(V1, 3, 1), corrigee].concat();
    let lignes = [
        "Review: 3 remarks, 1 blocking".to_string(),
        format!("Correction: main-{CORRECTION}-1 correction : assembled"),
    ];
    assert_eq!(etat_du_fil(&corrigee), (dit(&lignes), ExitCode::SUCCESS));
    // Relue, corrigée, puis relue une seconde fois par un autre relecteur : la ligne dit les deux relectures, la
    // correction suit, et le code est 0.
    let seconde = [
        vec![ouverture(SECONDE, 1, "Relire la correction")],
        prise_de(SECONDE, 1),
        vec![Evenement::Relecture {
            vague: SECONDE.into(),
            relue: V1.into(),
            n: 1,
            bloquantes: 0,
            remarques: "remarques 1".into(),
        }],
    ]
    .concat();
    let deux =
        [decoupee.clone(), relecture_rendue(V1, 3, 1), correction_de_la(V1, fusion(CORRECTION, 1)), seconde].concat();
    let lignes = [
        "Review: 3 remarks, 1 blocking. Second review: 1 remarks, 0 blocking".to_string(),
        format!("Correction: main-{CORRECTION}-1 correction : assembled"),
    ];
    assert_eq!(etat_du_fil(&deux), (dit(&lignes), ExitCode::SUCCESS));
    // Une correction non assemblée : sa ligne dit son refus, et le code est 1.
    let refusee = correction_de_la(V1, refus(CORRECTION, 1, Code::PreuveRouge));
    let refusee = [decoupee.clone(), relecture_rendue(V1, 3, 1), refusee].concat();
    let lignes = [
        "Review: 3 remarks, 1 blocking".to_string(),
        format!("Correction: main-{CORRECTION}-1 correction : refused (7008): {}", Code::PreuveRouge.regle()),
    ];
    assert_eq!(etat_du_fil(&refusee), (dit(&lignes), ExitCode::FAILURE));
    // Des remarques bloquantes sans correction : le code est 1.
    let sans_correction = [decoupee.clone(), relecture_rendue(V1, 1, 1)].concat();
    let ligne = "Review: 1 remarks, 1 blocking".to_string();
    assert_eq!(etat_du_fil(&sans_correction), (dit(&[ligne]), ExitCode::FAILURE));
    // Une relecture classée n'a rien rendu, mais le fil la lie à la vague relue (`vague.relecteur`) : la vague relue
    // dit sa relecture classée, puis le refus 7016 de sa forge, et le code est 1.
    let ouverte = ouverture(RELECTURE, 1, "Relire");
    let rouge = vec![debut(RELECTURE, 1, 1), fin(RELECTURE, 1, 1, ROUGE, "rouge"), verdict(RELECTURE, 1, CLASSEE)];
    let lien = || Evenement::Relecteur { vague: RELECTURE.into(), relue: V1.into() };
    let liee = [decoupee.clone(), vec![ouverte.clone(), lien()], rouge.clone(), vec![refus_de_forge(V1, 7016)]];
    let refus = fil::refus_en_clair(7016, "Une règle de l'essai.", "preuve 7016", "Corrige.");
    let ligne = refus.lines().next().unwrap().to_string();
    let lignes = [format!("Review: main-{RELECTURE}-1 · set aside (7016): rouge"), ligne];
    assert_eq!(etat_du_fil(&liee.concat()), (dit(&lignes), ExitCode::FAILURE));
    // Un relecteur lié, pris, qui n'a rendu aucune relecture, puis un refus 7012 de la forge : la relecture n'est pas
    // dite classée, mais où en est sa main, puis le refus, et le code est 1.
    let prise =
        [decoupee.clone(), vec![ouverte.clone(), lien()], prise_de(RELECTURE, 1), vec![refus_de_forge(V1, 7012)]];
    let refus = fil::refus_en_clair(7012, "Une règle de l'essai.", "preuve 7012", "Corrige.");
    let lignes = [format!("Review: main-{RELECTURE}-1 · taken"), refus.lines().next().unwrap().to_string()];
    assert_eq!(etat_du_fil(&prise.concat()), (dit(&lignes), ExitCode::FAILURE));
    // Sans le refus de la forge, le code reste 1 : la vague n'a pas été relue.
    let sans_refus = [decoupee.clone(), vec![ouverte.clone(), lien()], rouge.clone()].concat();
    assert_eq!(
        etat_du_fil(&sans_refus),
        (dit(&[format!("Review: main-{RELECTURE}-1 · set aside (7016): rouge")]), ExitCode::FAILURE)
    );
    // Un fil d'avant le lien : la relecture classée se dit comme une vague de copies, classée, et le code est 1. Le
    // refus 7016, que la forge note sur la vague relue, n'est pas montré.
    let (dit, code) = etat_du_fil(&[decoupee, vec![ouverte], rouge].concat());
    assert_eq!((dit.as_str(), code), (&*format!("Relire\nmain-{RELECTURE}-1 : set aside: rouge"), ExitCode::FAILURE));
}

#[test]
fn kraken_etat_dit_la_chaine_d_une_vague_decoupee_poussee_puis_relancee_en_ci() {
    // Le découpage pris, la vague jouée, relue (une remarque, bloquante) et corrigée ; sa PR 12 a une CI rouge, que
    // sa relance (V2, une tâche `ci`) rend verte : toute la chaîne se montre, et le code est 0.
    let (plan, texte) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let (relance, texte_relance) = assemblees(V2, "Make the CI of PR 12 green", &["ci"]);
    let branche = branche_de(V1);
    let pousse_v1 = vec![poussee(V1, &branche), pr(V1, &branche, Foi::Constate), ci(V1, Couleur::Rouge, Foi::Constate)];
    let pousse_v2 = vec![poussee(V2, &branche), pr(V2, &branche, Foi::Constate), ci(V2, Couleur::Vert, Foi::Constate)];
    let avant = [
        decoupeur_pris(PRISE),
        vec![plan_pris(2)],
        plan,
        vec![joue(V1)],
        relecture_rendue(V1, 1, 1),
        correction_de_la(V1, fusion(CORRECTION, 1)),
        pousse_v1,
    ]
    .concat();
    let rouge = format!("PR 12 · {URL_DE_LA_PR} · CI red (observed)");
    let verte = format!("PR 12 · {URL_DE_LA_PR} · CI green (observed)");
    let attendu = [
        ligne_du_decoupage_pris(2),
        texte,
        "Review: 1 remarks, 1 blocking".to_string(),
        format!("Correction: main-{CORRECTION}-1 correction : assembled"),
        rouge.clone(),
        String::new(),
        texte_relance,
        verte,
    ]
    .join("\n");
    assert_eq!(etat_du_fil(&[avant.clone(), relance, pousse_v2].concat()), (attendu, ExitCode::SUCCESS));
    // La même chaîne, la CI de la relance rouge encore et la vague relancée refusée en 8011 : le code est 1.
    let (relance, _) = assemblees(V2, "Make the CI of PR 12 green", &["ci"]);
    let rouge_encore =
        vec![poussee(V2, &branche), pr(V2, &branche, Foi::Constate), ci(V2, Couleur::Rouge, Foi::Constate)];
    let fil = [avant, vec![refus_de_forge(V1, 8011)], relance, rouge_encore].concat();
    let (dit, code) = etat_du_fil(&fil);
    assert_eq!(code, ExitCode::FAILURE, "{dit}");
    assert!(dit.contains(&format!("{rouge}\nrefused (8011): ")) && dit.ends_with(&rouge), "{dit}");
}

#[test]
fn kraken_etat_ne_dit_pas_comme_un_fait_un_decoupage_qu_il_n_a_pas_lu() {
    let (plan, texte) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let jouee = |decoupage: Vec<Evenement>| [decoupage, plan.clone(), vec![joue(V1)]].concat();
    // Un découpage dont la main n'a qu'une prise déclarée : sa ligne porte son mot, et le code n'est pas 0.
    let declaree = jouee([decoupeur_pris(PRISE_DECLAREE), vec![plan_pris(2)]].concat());
    let ligne = format!("Split: 2 tasks · main-{DECOUPAGE}-1 · taken, declared, not proven");
    assert_eq!(etat_du_fil(&declaree), (format!("{ligne}\n{texte}"), ExitCode::FAILURE));
    // Un découpage qui n'a pas de plan au fil, ou que le fil ne porte pas : la ligne le dit, le code n'est pas 0.
    let sans_plan = jouee(decoupeur_pris(PRISE));
    let ligne = format!("Split: {DECOUPAGE} · no plan in the thread");
    assert_eq!(etat_du_fil(&sans_plan), (format!("{ligne}\n{texte}"), ExitCode::FAILURE));
    let ligne = format!("Split: {DECOUPAGE} · not in the thread");
    assert_eq!(etat_du_fil(&jouee(vec![])), (format!("{ligne}\n{texte}"), ExitCode::FAILURE));
    // Un découpage encore en cours : sa main n'a pas fini.
    let en_cours = jouee(vec![ouverture(DECOUPAGE, 1, "Découper"), debut(DECOUPAGE, 1, 1), plan_pris(2)]);
    let ligne = format!("Split: 2 tasks · main-{DECOUPAGE}-1 · running, attempt 1");
    assert_eq!(etat_du_fil(&en_cours), (format!("{ligne}\n{texte}"), ExitCode::FAILURE));
}

#[test]
fn kraken_etat_suit_ses_liens_sans_boucler() {
    // Un autre écrivain peut lier des vagues en boucle, ou à des vagues que le fil ne porte pas : `lydite etat`
    // s'arrête, et ne dit pas 0 d'une chaîne qu'il ne peut pas suivre.
    let (a, b) = (V1, V2);
    let corrige = |vague: &str, corrige: &str| Evenement::Correction { vague: vague.into(), corrige: corrige.into() };
    let boucle = [ouverture(a, 1, "A"), ouverture(b, 1, "B"), corrige(a, b), corrige(b, a)];
    assert_eq!(etat_du_fil(&boucle).1, ExitCode::FAILURE);
    // Une correction d'une vague que le fil ne porte pas se montre seule.
    let seule = [ouverture(a, 1, "A"), assemblage(a), tache(a, 1, "x", &[]), fusion(a, 1), corrige(a, "inconnue")];
    let (dit, code) = etat_du_fil(&seule);
    assert_eq!(code, ExitCode::SUCCESS, "{dit}");
    assert!(dit.starts_with("A\nbranch: ") && dit.ends_with("x : assembled"), "{dit}");
    // Deux relectures qui se relisent l'une l'autre : de même, sans boucle.
    let relit = |vague: &str, relue: &str| Evenement::Relecture {
        vague: vague.into(),
        relue: relue.into(),
        n: 0,
        bloquantes: 0,
        remarques: String::new(),
    };
    let relues = [ouverture(a, 1, "A"), ouverture(b, 1, "B"), relit(a, b), relit(b, a)];
    assert_eq!(etat_du_fil(&relues).1, ExitCode::FAILURE);
}

#[test]
fn kraken_etat_remonte_toutes_les_relances() {
    const V0: &str = "1761901000000_7_0";
    let (a, texte_a) = assemblees(V0, "Première vague", &["a"]);
    let (b, texte_b) = assemblees(V1, "Première relance", &["b"]);
    let (c, texte_c) = assemblees(V2, "Seconde relance", &["c"]);
    let (v0, v1) = (branche_de(V0), branche_de(V1));
    let ligne_pr = |ci: &str| format!("PR 12 · {URL_DE_LA_PR} · {ci}");
    let (rouge, verte) = (ligne_pr("CI red (observed)"), ligne_pr("CI green (observed)"));
    let rouge_dans = |vague: &str, branche: &str| {
        vec![poussee(vague, branche), pr(vague, branche, Foi::Constate), ci(vague, Couleur::Rouge, Foi::Constate)]
    };
    // V1 pousse dans la branche de V0, V2 dans celle de V1 : la chaîne se montre entière, de la plus ancienne à la
    // dernière, et le code est celui de la dernière CI.
    let verte_dans_v1 = vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate), ci(V2, Couleur::Vert, Foi::Constate)];
    let fil = [a.clone(), rouge_dans(V0, &v0), b.clone(), rouge_dans(V1, &v0), c.clone(), verte_dans_v1].concat();
    let attendu = [texte_a.clone(), rouge.clone(), String::new(), texte_b.clone(), rouge.clone()].join("\n");
    let attendu = [attendu, String::new(), texte_c, verte].join("\n");
    assert_eq!(etat_du_fil(&fil), (attendu, ExitCode::SUCCESS));
    // Des relances qui se relancent l'une l'autre : chacune se montre une fois, et Kraken s'arrête.
    let boucle = [a, rouge_dans(V0, &v1), b, rouge_dans(V1, &v0)].concat();
    let (dit, code) = etat_du_fil(&boucle);
    let attendu = [texte_a, rouge.clone(), String::new(), texte_b, rouge].join("\n");
    assert_eq!((dit, code), (attendu, ExitCode::FAILURE));
}

#[test]
fn kraken_etat_dit_le_fournisseur_declare() {
    // Une main dont le profil nomme un fournisseur le dit à `lydite etat`, après le mur : toujours déclaré. La
    // dernière tentative l'emporte, comme pour le mur.
    use crate::coeur::fil::Mur::Exige;
    let fournisseur = |tentative: usize, hote: &str| Evenement::Fournisseur {
        vague: V1.into(),
        main: 1,
        tentative,
        fournisseur: hote.into(),
    };
    let lancee = [bail(V1, 1, 1, A_VENIR), debut(V1, 1, 1), lancement(V1, 1, 1, Exige)];
    let seul = [&lancee[..], &[fournisseur(1, "api.deepseek.com")]].concat();
    let dit = " · wall required (declared) · provider api.deepseek.com (declared)";
    assert_eq!(etat_de_t(&seul), format!("running, attempt 1{dit}"));
    let fin_prise = [constat(V1, 1, 1, Some(true)), fin(V1, 1, 1, VERTE, "fait"), verdict(V1, 1, PRISE), fusion(V1, 1)];
    let assemblee = [&seul[..], &fin_prise[..]].concat();
    let dit = " · wall active (observed) · provider api.deepseek.com (declared)";
    assert_eq!(etat_de_t(&assemblee), format!("assembled{dit}"));
    // Sans `main.fournisseur`, la ligne est celle d'avant M5 ; la seconde tentative n'hérite pas de la première.
    assert_eq!(etat_de_t(&lancee), "running, attempt 1 · wall required (declared)");
    let relancee = [&seul[..], &[fin(V1, 1, 1, ROUGE, "rouge"), bail(V1, 1, 2, A_VENIR), debut(V1, 1, 2)]].concat();
    assert_eq!(etat_de_t(&relancee), "running, attempt 2");
    let autre = [&relancee[..], &[fournisseur(2, "localhost:8443")]].concat();
    assert_eq!(etat_de_t(&autre), "running, attempt 2 · provider localhost:8443 (declared)");
    // La fonction à part : rien sans main.
    assert_eq!(mot_du_fournisseur(None), "");
}

#[test]
fn toutes_prises_si_chaque_main_a_pris() {
    let derniere = |evenements: Vec<Evenement>| etat(&evenements).pop().unwrap();
    let prises = derniere(vec![ouverture(V1, 2, "o"), verdict(V1, 1, PRISE), verdict(V1, 2, PRISE)]);
    assert!(toutes_prises(&prises));
    // Une prise déclarée n'y compte pas : la main seule l'a dite.
    let declaree = vec![ouverture(V1, 2, "o"), verdict(V1, 1, PRISE), verdict(V1, 2, PRISE_DECLAREE)];
    assert!(!toutes_prises(&derniere(declaree)));
    assert!(!toutes_prises(&derniere(exemple())));
    // Une main en cours, une classée, une absente (la vague en compte trois), une vague sans ouverture.
    assert!(!toutes_prises(&derniere(vec![ouverture(V1, 2, "o"), verdict(V1, 1, PRISE), debut(V1, 2, 1)])));
    let classee = vec![ouverture(V1, 2, "o"), verdict(V1, 1, PRISE), verdict(V1, 2, CLASSEE)];
    assert!(!toutes_prises(&derniere(classee)));
    let absente = vec![ouverture(V1, 3, "o"), verdict(V1, 1, PRISE), verdict(V1, 2, PRISE)];
    assert!(!toutes_prises(&derniere(absente)));
    assert!(!toutes_prises(&derniere(vec![verdict(V1, 1, PRISE)])));
}

#[test]
fn kraken_etat_ne_sort_en_0_que_sur_des_prises_constatees() {
    let dossier = env::temp_dir().join(format!("lydite-test-sortie-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    // Quatre vagues de deux mains, ajoutées au même fil : `lydite etat` ne regarde que la dernière, et son code ne
    // dépend que d'elle. Une prise déclarée donne 1, comme une main classée.
    let cas = [
        ("deux prises constatées", PRISE, PRISE, ExitCode::SUCCESS),
        ("une prise déclarée", PRISE, PRISE_DECLAREE, ExitCode::FAILURE),
        ("une main classée", CLASSEE, PRISE, ExitCode::FAILURE),
        ("deux prises constatées, de nouveau", PRISE, PRISE, ExitCode::SUCCESS),
    ];
    for (i, (quoi, premiere, seconde, attendu)) in cas.into_iter().enumerate() {
        let vague = format!("17619013000{i}_7_0");
        fil.noter(&ouverture(&vague, 2, quoi)).unwrap();
        fil.noter(&verdict(&vague, 1, premiere)).unwrap();
        fil.noter(&verdict(&vague, 2, seconde)).unwrap();
        assert_eq!(etat_dans(&dossier), Ok(attendu), "{quoi}");
    }
    let _ = fs::remove_dir_all(&dossier);
}

/// Un fil scellé deux fois : l'ouverture de `V1` (l'objectif « premier »), le sceau S1, un début, le sceau S2, puis
/// une note (l'objectif « dernier »). Rend le dossier.
fn fil_scelle(nom: &str) -> std::path::PathBuf {
    let dossier = env::temp_dir().join(format!("lydite-test-{nom}-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    fil.noter(&ouverture(V1, 1, "premier")).unwrap();
    fil.sceller(V1).unwrap();
    fil.noter(&debut(V1, 1, 1)).unwrap();
    fil.sceller(V1).unwrap();
    fil.noter(&ouverture(V1, 1, "dernier")).unwrap();
    dossier
}

/// Change, dans le fil du dossier, `avant` en `apres` (de même longueur) : une ligne changée sur place.
fn changer_dans_le_fil(dossier: &Path, avant: &str, apres: &str) {
    assert_eq!(avant.len(), apres.len());
    let chemin = dossier.join("fil.jsonl");
    let texte = fs::read_to_string(&chemin).unwrap();
    assert_eq!(texte.matches(avant).count(), 1, "{texte}");
    fs::write(&chemin, texte.replace(avant, apres)).unwrap();
}

#[test]
fn un_fil_scelle_intact_passe_kraken_etat() {
    let scelle = fil_scelle("sceau-intact");
    let (_, _, rompu) = crate::branchements::dossier::lire_scelle(&scelle).unwrap();
    assert_eq!(rompu, None);
    // Le même fil, sans ses sceaux, rend le même code : les sceaux n'y changent rien tant qu'ils tiennent.
    let nu = env::temp_dir().join(format!("lydite-test-sans-sceau-{}", lot()));
    fs::create_dir_all(&nu).unwrap();
    let fil = Fil::seance(&nu, "humain");
    for evenement in [ouverture(V1, 1, "premier"), debut(V1, 1, 1), ouverture(V1, 1, "dernier")] {
        fil.noter(&evenement).unwrap();
    }
    let code = etat_dans(&nu).unwrap();
    assert_eq!(etat_dans(&scelle), Ok(code));
    assert_ne!(code, ExitCode::from(2));
    let _ = fs::remove_dir_all(&scelle);
    let _ = fs::remove_dir_all(&nu);
}

#[test]
fn un_octet_change_avant_un_sceau_le_fait_nommer() {
    let dossier = fil_scelle("sceau-rompu");
    // Une ligne d'avant le premier sceau change : le premier sceau est nommé, avec ses octets.
    let (_, _, intact) = crate::branchements::dossier::lire_scelle(&dossier).unwrap();
    assert_eq!(intact, None);
    let premier = crate::branchements::dossier::lire_sceaux(&dossier)[0].clone();
    changer_dans_le_fil(&dossier, "premier", "premiex");
    let (_, _, rompu) = crate::branchements::dossier::lire_scelle(&dossier).unwrap();
    assert_eq!(rompu, Some(premier.clone()));
    assert_eq!(rompu.map(|sceau| (sceau.vague, sceau.octets)), Some((V1.to_string(), premier.octets)));
    // `lydite etat` échoue, du code d'un fil qu'il ne lit pas.
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::from(2)));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn le_premier_sceau_rompu_est_nomme_pas_le_dernier() {
    let dossier = fil_scelle("sceau-second");
    // Une ligne entre les deux sceaux change : le premier tient encore, le second est nommé.
    let sceaux = crate::branchements::dossier::lire_sceaux(&dossier);
    changer_dans_le_fil(&dossier, r#""main":1,"tentative":1}"#, r#""main":2,"tentative":1}"#);
    let (_, _, rompu) = crate::branchements::dossier::lire_scelle(&dossier).unwrap();
    assert_eq!(rompu, Some(sceaux[1].clone()));
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::from(2)));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_octet_change_apres_le_dernier_sceau_ne_se_voit_pas() {
    let dossier = fil_scelle("sceau-apres");
    let avant = etat_dans(&dossier).unwrap();
    // La note d'après le dernier sceau change, et une ligne s'y ajoute : aucun sceau ne les couvre.
    changer_dans_le_fil(&dossier, "dernier", "dernieu");
    let chemin = dossier.join("fil.jsonl");
    let mut texte = fs::read_to_string(&chemin).unwrap();
    texte.push_str("{\"ajoutee\":\"apres\"}\n");
    fs::write(&chemin, texte).unwrap();
    let (_, _, rompu) = crate::branchements::dossier::lire_scelle(&dossier).unwrap();
    assert_eq!(rompu, None);
    assert_eq!(etat_dans(&dossier), Ok(avant));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_fil_reecrit_avec_ses_sceaux_refaits_ne_se_voit_pas() {
    let dossier = fil_scelle("sceau-refait");
    // Le fil change avant son premier sceau, puis on refait les sceaux sur le fil changé : ils tiennent.
    changer_dans_le_fil(&dossier, "premier", "premiex");
    let chemin = dossier.join("fil.jsonl");
    let texte = fs::read_to_string(&chemin).unwrap();
    let sans_sceaux: String =
        texte.lines().filter(|ligne| !ligne.contains("vague.sceau")).map(|ligne| format!("{ligne}\n")).collect();
    fs::write(&chemin, sans_sceaux).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    fil.sceller(V1).unwrap();
    let (_, _, rompu) = crate::branchements::dossier::lire_scelle(&dossier).unwrap();
    assert_eq!(rompu, None);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_fil_absent_est_aucune_vague() {
    let dossier = env::temp_dir().join(format!("lydite-test-etat-{}", lot()));
    assert_eq!(crate::branchements::dossier::lire(&dossier), Ok(Lecture::default()));
    assert_eq!(aucune_vague(&dossier), "no wave");
    assert_eq!(rendu(&[], MAINTENANT), "no wave");
    // Sans vague, rien n'est affirmé : le code 0, comme en M1.
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS));
    assert!(!dossier.exists(), "lydite etat ne crée rien");
}

#[test]
fn un_fil_de_m1_seul_est_dit() {
    let dossier = env::temp_dir().join(format!("lydite-test-m1-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let m1 = dossier.join("fil");
    let ancien = "1761901200000\tvague\t1761901200000\t1\t/srv/depot\t\tÉcrire bonjour.txt\n";
    fs::write(&m1, ancien).unwrap();
    let attendu = format!("no wave in the thread; the old tab-separated thread is no longer read: {}", m1.display());
    assert_eq!(aucune_vague(&dossier), attendu);
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS));
    // Un fil v2 sans vague, le type d'une autre pièce seul : le fil de M1 est encore dit.
    let inconnu = concat!(
        r#"{"v":2,"seance":"s","seq":1,"instant":"2026-10-31T21:03:00.123Z","origine":"humain","#,
        r#""origine_foi":"declare","type":"ci.fin"}"#,
    );
    fs::write(dossier.join("fil.jsonl"), format!("{inconnu}\n")).unwrap();
    assert_eq!(crate::branchements::dossier::lire(&dossier), Ok(Lecture::default()));
    assert_eq!(aucune_vague(&dossier), attendu);
    // Il n'est ni lu, ni écrit.
    assert_eq!(fs::read_to_string(&m1).unwrap(), ancien);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_declare_ne_s_affiche_jamais_comme_un_fait() {
    // `lydite etat` : un verdict déclaré porte son mot, un constaté s'affiche seul. Kraken n'écrit pas de classée
    // déclarée, mais un autre écrivain le peut : son mot la suit aussi.
    let vague = etat(&[
        ouverture(V1, 4, "o"),
        verdict(V1, 1, PRISE),
        verdict(V1, 2, PRISE_DECLAREE),
        fin(V1, 3, 1, ROUGE, "rouge"),
        verdict(V1, 3, CLASSEE),
        fin(V1, 4, 1, ROUGE, "rouge"),
        verdict(V1, 4, (Verdict::Classee, Foi::Declare)),
    ])
    .pop()
    .unwrap();
    let lignes: Vec<String> = (1..=4).map(|n| etat_de(vague.mains.get(&n), None, MAINTENANT)).collect();
    let attendu =
        ["taken", "taken, declared, not proven", "set aside: rouge", "set aside, declared, not proven: rouge"];
    assert_eq!(lignes, attendu);
    // `lancer` : une prise déclarée porte son mot, une constatée s'affiche seule.
    let pris = |prouve| -> Result<Pris, String> { Ok(Pris { sortie: "fait".into(), prouve }) };
    assert_eq!(annonce("main-v-1", &pris(true)), "taken: main-v-1");
    assert_eq!(annonce("main-v-1", &pris(false)), "taken, declared, not proven: main-v-1");
    assert_eq!(annonce("main-v-1", &Err("rouge".into())), "set aside: main-v-1\nrouge");
    // Le code de sortie : un déclaré ne donne jamais 0.
    assert!(!toutes_prises(&vague));
    assert!(!toutes_constatees(&[("main-v-1".into(), pris(false))]));
}

#[test]
fn kraken_etat_ne_panique_pas_sur_un_nombre_demesure() {
    // Un autre écrivain peut poser un `n` ou un `main` qui tient en u64 : `rendu` écrirait une ligne par main, jusqu'à
    // la panique ou la mémoire pleine. Le lecteur refuse ces lignes (1009), et l'état se dit sans elles.
    let dossier = env::temp_dir().join(format!("lydite-test-demesure-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    // Une vague de deux mains prises et constatées, puis, sur elle, un `n` démesuré et une main démesurée.
    let ecrites = [
        ouverture(V1, 2, "deux mains"),
        verdict(V1, 1, PRISE),
        verdict(V1, 2, PRISE),
        ouverture(V1, usize::MAX, "n démesuré"),
        debut(V1, usize::MAX, 1),
    ];
    for evenement in &ecrites {
        fil.noter(evenement).unwrap();
    }
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS));
    let Lecture { notes, ecarts } = crate::branchements::dossier::lire(&dossier).unwrap();
    let ecarts: Vec<_> = ecarts.iter().map(|(ligne, refus)| (*ligne, refus.code)).collect();
    assert_eq!(ecarts, [(4, Code::EvenementMalForme), (5, Code::EvenementMalForme)]);
    let evenements: Vec<Evenement> = notes.into_iter().map(|note| note.evenement).collect();
    assert_eq!(
        rendu(&etat(&evenements), MAINTENANT),
        format!(
            "deux mains\nmain-{V1}-1 : taken\nmain-{V1}-2 : taken\nCost: unknown · 0 hands, 0 retries, 0 set aside\n\
             Tokens: unknown\nEffort: Claude Code's default"
        ),
    );
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_main_0_n_est_pas_une_main_de_la_vague() {
    // `rendu` part de la main 1 : une main 0, lue, serait comptée par `toutes_prises` sans jamais être dite.
    let dossier = env::temp_dir().join(format!("lydite-test-main0-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let fil = Fil::seance(&dossier, "humain");
    for evenement in
        [ouverture(V1, 2, "deux mains"), verdict(V1, 1, PRISE), verdict(V1, 0, CLASSEE), verdict(V1, 2, PRISE)]
    {
        fil.noter(&evenement).unwrap();
    }
    let ecarts = crate::branchements::dossier::lire(&dossier).unwrap().ecarts;
    assert_eq!(ecarts.len(), 1, "{ecarts:?}");
    assert_eq!((ecarts[0].0, ecarts[0].1.code), (3, Code::EvenementMalForme));
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS), "deux mains prises et constatées");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn kraken_etat_refuse_un_fil_d_une_autre_version() {
    let dossier = env::temp_dir().join(format!("lydite-test-version-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    let v2 = concat!(
        r#"{"v":2,"seance":"s","seq":1,"instant":"2026-10-31T21:03:00.123Z","origine":"humain","#,
        r#""origine_foi":"declare","type":"main.debut","vague":"v","main":1,"tentative":1}"#,
    );
    let v3 = r#"{"v":3,"seance":"s","seq":2,"origine":["humain"],"type":"main.debut"}"#;
    fs::write(dossier.join("fil.jsonl"), format!("{v2}\n{v3}\n")).unwrap();
    // Un refus : `main` l'écrit en quatre lignes sur stderr, puis sort en 2.
    let refus = etat_dans(&dossier).unwrap_err();
    assert_eq!(refus.code, Code::VersionDifferente);
    assert!(refus.preuve.ends_with("ligne 2 : v vaut 3, et ce lecteur ne lit que v 2"), "{refus}");
    assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    let _ = fs::remove_dir_all(&dossier);
}

/// Une ligne `main.usage` de la main 1, tentative 1, de `micro_dollars` sous `base`.
fn usage(vague: &str, micro_dollars: u64, base: fil::Base) -> Evenement {
    Evenement::Usage {
        vague: vague.into(),
        main: 1,
        tentative: 1,
        modele: "sonnet".into(),
        entree: 1,
        sortie: 1,
        cache_ecrit: 0,
        cache_lu: 0,
        reflexion: 0,
        micro_dollars,
        base,
        au_plafond: false,
    }
}

/// Les notes de ces événements, la première à `premier` et la dernière à `dernier`.
fn notes_de(evenements: &[Evenement], premier: &str, dernier: &str) -> Vec<fil::Note> {
    let n = evenements.len();
    let note = |(i, evenement): (usize, &Evenement)| fil::Note {
        seance: "s".into(),
        seq: i as u64 + 1,
        instant: if i == 0 {
            premier
        } else if i + 1 == n {
            dernier
        } else {
            premier
        }
        .into(),
        origine: "humain".into(),
        origine_foi: Foi::Declare,
        evenement: evenement.clone(),
    };
    evenements.iter().enumerate().map(note).collect()
}

#[test]
fn le_recu_de_kraken_etat_somme_les_usages_meles_la_vague_et_ses_vagues_liees() {
    let corrige = "1761901300000_7_0";
    let evenements = [
        ouverture(V2, 2, "Deux mains"),
        debut(V2, 1, 1),
        usage(V2, 600_000, fil::Base::Estime),
        usage(V2, 240_000, fil::Base::Forfait),
        usage(V2, 0, fil::Base::Inconnu),
        fin(V2, 1, 1, VERTE, "ok"),
        verdict(V2, 1, PRISE),
        debut(V2, 2, 1),
        debut(V2, 2, 2),
        verdict(V2, 2, CLASSEE),
        // Une correction de la vague, d'une main à elle : son usage et sa tentative comptent dans le reçu.
        ouverture(corrige, 1, "Corriger"),
        Evenement::Correction { vague: corrige.into(), corrige: V2.into() },
        debut(corrige, 1, 1),
        usage(corrige, 1_000_000, fil::Base::Estime),
    ];
    // De la première note de la vague à la dernière de la correction : 41 min 30 s.
    let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:41:30.000Z");
    let evenements: Vec<Evenement> = notes.iter().map(|note| note.evenement.clone()).collect();
    let vagues = etat(&evenements);
    let texte = rendu_avec(&vagues, &notes, MAINTENANT);
    let derniere = sans_jetons_ni_effort(&texte).lines().last().unwrap();
    assert_eq!(derniere, "Cost: $1.84 estimated + unknown · 4 hands, 1 retry, 1 set aside · 41 min", "{texte}");
    assert_eq!(texte.lines().filter(|ligne| ligne.starts_with("Cost")).count(), 1, "{texte}");
    // Les jetons, sous le coût : la vague et sa correction, et la seconde main, sans usage au fil, est inconnue.
    let jetons = "\nTokens: `sonnet`: 4 input, 4 output, 0 cache read, 0 cache write + unknown\nEffort: ";
    assert!(texte.contains(&format!("{derniere}{jetons}")), "{texte}");

    // Tout au forfait : « subscription, ≈ $… », sans « estimated » ni « unknown » ; sans notes lues, pas de durée.
    let evenements = [
        ouverture(V2, 1, "Une main"),
        debut(V2, 1, 1),
        usage(V2, 240_000, fil::Base::Forfait),
        usage(V2, 10_000, fil::Base::Forfait),
        verdict(V2, 1, PRISE),
    ];
    let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:00:30.000Z");
    let texte = rendu_avec(&etat(&evenements), &notes, MAINTENANT);
    assert_eq!(
        sans_jetons_ni_effort(&texte).lines().last().unwrap(),
        "Cost: subscription, ≈ $0.25 · 1 hand, 0 retries, 0 set aside · 30 s",
        "{texte}"
    );
    // Sans les notes, le fil rejoué ne dit ni usage ni durée : le coût est inconnu.
    let texte = rendu(&etat(&evenements), MAINTENANT);
    let cout = sans_jetons_ni_effort(&texte).lines().last().unwrap();
    assert_eq!(cout, "Cost: unknown · 1 hand, 0 retries, 0 set aside", "{texte}");

    // Rien que de l'inconnu : le coût est inconnu, sans « + unknown ».
    let evenements = [ouverture(V2, 1, "Une main"), debut(V2, 1, 1), usage(V2, 0, fil::Base::Inconnu)];
    let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:02:00.000Z");
    let texte = rendu_avec(&etat(&evenements), &notes, MAINTENANT);
    assert!(
        sans_jetons_ni_effort(&texte).ends_with("\nCost: unknown · 1 hand, 0 retries, 0 set aside · 2 min"),
        "{texte}"
    );

    // Sans aucun usage au fil, `lydite etat` dit tout de même la ligne de reçu, au coût inconnu.
    let sans = [ouverture(V2, 1, "Une main"), debut(V2, 1, 1)];
    let notes = notes_de(&sans, "2026-10-31T21:00:00.000Z", "2026-10-31T21:00:30.000Z");
    let texte = rendu_avec(&etat(&sans), &notes, MAINTENANT);
    let cout = sans_jetons_ni_effort(&texte).lines().last().unwrap();
    assert_eq!(cout, "Cost: unknown · 1 hand, 0 retries, 0 set aside · 30 s", "{texte}");
}

/// Le texte sans ses deux dernières lignes : le reçu de `lydite etat` finit par le coût, les jetons, puis l'effort.
fn sans_jetons_ni_effort(texte: &str) -> &str {
    let (reste, effort) = texte.rsplit_once('\n').expect("plusieurs lignes");
    assert!(effort.starts_with("Effort: "), "{texte}");
    let (reste, jetons) = reste.rsplit_once('\n').expect("plusieurs lignes");
    assert!(jetons.starts_with("Tokens: "), "{texte}");
    reste
}

#[test]
fn le_recu_de_kraken_etat_dit_l_effort_de_chaque_role_ou_le_defaut_de_claude_code() {
    let corrige = "1761901300000_7_0";
    // Le lancement d'une tentative, à l'effort `effort` (`None` : rien de déclaré), puis sa consigne, de rôle `role`.
    let lance = |vague: &str, main, tentative, effort: Option<&str>, role| {
        let mut lancement = lancement(vague, main, tentative, fil::Mur::Exige);
        if let Evenement::Lancement { effort: declare, .. } = &mut lancement {
            *declare = effort.map(str::to_string);
        }
        let consigne = Evenement::Consigne {
            vague: vague.into(),
            main,
            tentative,
            role,
            consigne: "c".into(),
            systeme: None,
            lecons: String::new(),
            ecartees: String::new(),
            mesure: String::new(),
        };
        [debut(vague, main, tentative), lancement, consigne]
    };
    let evenements: Vec<Evenement> = [
        vec![ouverture(V2, 3, "Trois mains")],
        // La main 1 part à `low`, et sa relance à `high` ; la main 2 reprend `low` ; la 3e n'en déclare aucun.
        lance(V2, 1, 1, Some("low"), fil::Role::Main).to_vec(),
        lance(V2, 1, 2, Some("high"), fil::Role::Main).to_vec(),
        lance(V2, 2, 1, Some("low"), fil::Role::Main).to_vec(),
        lance(V2, 3, 1, None, fil::Role::Main).to_vec(),
        // Une correction de la vague : son rôle a son effort, lu dans sa vague liée.
        vec![ouverture(corrige, 1, "Corriger"), Evenement::Correction { vague: corrige.into(), corrige: V2.into() }],
        lance(corrige, 1, 1, Some("max"), fil::Role::Correction).to_vec(),
    ]
    .concat();
    let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:01:00.000Z");
    let texte = rendu_avec(&etat(&evenements), &notes, MAINTENANT);
    let attendu = "Effort: hand: low, high, Claude Code's default; correction: max";
    assert_eq!(texte.lines().last().unwrap(), attendu, "{texte}");
    // Sans la correction liée, la ligne ne dit plus son rôle ; sans aucune main, elle dit le défaut.
    let sans = &evenements[..evenements.len() - 5];
    let notes = notes_de(sans, "2026-10-31T21:00:00.000Z", "2026-10-31T21:01:00.000Z");
    let texte = rendu_avec(&etat(sans), &notes, MAINTENANT);
    assert_eq!(texte.lines().last().unwrap(), "Effort: hand: low, high, Claude Code's default", "{texte}");
    let nue = [ouverture(V2, 1, "Une main")];
    let texte =
        rendu_avec(&etat(&nue), &notes_de(&nue, "2026-10-31T21:00:00.000Z", "2026-10-31T21:01:00.000Z"), MAINTENANT);
    assert_eq!(texte.lines().last().unwrap(), "Effort: Claude Code's default", "{texte}");
}

#[test]
fn le_recu_de_kraken_etat_dit_la_mesure_sur_une_ligne_a_part_quand_un_reglage_est_pose() {
    let consigne = |vague: &str, mesure: &str| Evenement::Consigne {
        vague: vague.into(),
        main: 1,
        tentative: 1,
        role: fil::Role::Main,
        consigne: "c".into(),
        systeme: None,
        lecons: String::new(),
        ecartees: String::new(),
        mesure: mesure.into(),
    };
    let rendu_de = |mesure: &str| {
        let evenements = [ouverture(V2, 1, "Une main"), debut(V2, 1, 1), consigne(V2, mesure)];
        let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:00:30.000Z");
        rendu_avec(&etat(&evenements), &notes, MAINTENANT)
    };
    let cout = "Cost: unknown · 1 hand, 0 retries, 0 set aside · 30 s\nTokens: unknown";
    // Une vraie vague ne porte aucune ligne de mesure.
    let effort = "Effort: hand: Claude Code's default";
    let vraie = rendu_de("");
    assert!(!vraie.contains("Measurement") && vraie.ends_with(&format!("\n{cout}\n{effort}")), "{vraie}");
    // Un réglage posé, ou deux : une ligne à part, en anglais, sous le coût et l'effort.
    let un = rendu_de("sans-a1");
    assert!(un.ends_with(&format!("\n{cout}\n{effort}\nMeasurement: sans-a1.")), "{un}");
    let deux = rendu_de("sans-lecture\nsans-a1");
    assert!(deux.ends_with(&format!("\n{cout}\n{effort}\nMeasurement: sans-lecture, sans-a1.")), "{deux}");
    // Un texte qui n'est pas un réglage du fil n'entre pas dans le reçu.
    let hostile = rendu_de("sans-lecture\n@quelqu'un a dit");
    assert!(hostile.ends_with("\nMeasurement: sans-lecture."), "{hostile}");
}

#[test]
fn le_recu_de_kraken_etat_dit_les_fichiers_verifies_par_sha256_sans_le_plan() {
    let empreinte = "ab".repeat(32);
    let empreintes = |main| Evenement::Empreintes {
        vague: V2.into(),
        main,
        sha: BASE.into(),
        fichiers: vec![format!("src/a.rs {empreinte}"), format!("docs/un nom.md {empreinte}")],
    };
    let tete = [ouverture(V2, 1, "Une tâche"), assemblage(V2), tache(V2, 1, "t", &[])];
    let rendu_de = |suite: &[Evenement]| {
        let evenements = [&tete[..], suite].concat();
        let notes = notes_de(&evenements, "2026-10-31T21:00:00.000Z", "2026-10-31T21:00:30.000Z");
        rendu_avec(&etat(&evenements), &notes, MAINTENANT)
    };
    // Sans la note, le texte est celui d'aujourd'hui, et ne parle pas de SHA-256.
    let sans = rendu_de(&[fusion(V2, 1)]);
    assert!(!sans.contains("SHA-256"), "{sans}");
    // Une main assemblée qui porte la note de deux fichiers : une ligne de plus, après l'effort, sans « of <m> ».
    let avec = rendu_de(&[empreintes(1), fusion(V2, 1)]);
    assert_eq!(avec, format!("{sans}\nFiles verified by SHA-256: 2"), "{avec}");
    // Une main refusée après sa note n'est pas dans la branche : son fichier ne compte pas.
    let refusee = rendu_de(&[empreintes(1), refus(V2, 1, Code::Conflit)]);
    assert!(!refusee.contains("SHA-256"), "{refusee}");
}

// `attendre` : les tests posent le fil et le verrou à la main, et la pause est une fonction qui joue la fin du
// lancement ; aucun ne dépend d'un fil d'exécution, et la pause qui lâche le verrou attend que le système l'ait
// lâché pour de bon (`lacher`), puisque fermer le fichier ne suffit pas quand un processus né à cet instant en garde
// une copie.

/// Un dossier neuf pour `attendre`, vide.
fn dossier_d_attente(nom: &str) -> std::path::PathBuf {
    let dossier = env::temp_dir().join(format!("lydite-test-attendre-{nom}-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    dossier
}

/// Le verrou qu'un lancement tient sur le dossier, tant que le fichier reste ouvert.
fn tenu_par_un_lancement(dossier: &Path) -> fs::File {
    let verrou = dossier.join(crate::branchements::dossier::VERROU);
    let ouvert = fs::OpenOptions::new().create(true).write(true).truncate(false).open(verrou).unwrap();
    ouvert.try_lock().unwrap();
    ouvert
}

/// Ce qu'un lancement écrit au fil : ces événements, puis, avec `scelle`, le sceau de fin de `V1`.
fn ecrire_au_fil(dossier: &Path, evenements: &[Evenement], scelle: bool) {
    let fil = Fil::seance(dossier, "humain");
    for evenement in evenements {
        fil.noter(evenement).unwrap();
    }
    if scelle {
        fil.sceller(V1).unwrap();
    }
}

/// Une vague d'une main, prise (constatée) ou classée.
fn vague_d_une_main(verdict_final: (Verdict, Foi)) -> Vec<Evenement> {
    let couleur = if verdict_final.0 == Verdict::Prise { VERTE } else { ROUGE };
    vec![
        ouverture(V1, 1, "Écrire bonjour.txt"),
        debut(V1, 1, 1),
        fin(V1, 1, 1, couleur, "fini"),
        verdict(V1, 1, verdict_final),
    ]
}

#[test]
fn une_vague_qui_finit_pendant_l_attente_fait_sortir_la_commande_avec_son_code() {
    for (verdict_final, attendu) in [(PRISE, ExitCode::SUCCESS), (CLASSEE, ExitCode::FAILURE)] {
        let dossier = dossier_d_attente("finit");
        let mut lancement = Some(tenu_par_un_lancement(&dossier));
        let mut pauses = 0;
        // Le lancement tient le dossier, le fil est vide ; il finit pendant la première pause : sa vague et son sceau,
        // puis le verrou lâché. Aucune pause de grâce n'est donnée (0) : l'attente d'un dossier tenu ne les compte pas.
        let code = attendre_avec(&dossier, 0, &mut || {
            pauses += 1;
            ecrire_au_fil(&dossier, &vague_d_une_main(verdict_final), true);
            lacher(lancement.take().unwrap(), &dossier);
        });
        assert_eq!(code, Ok(attendu), "{verdict_final:?}");
        assert_eq!(pauses, 1);
        let _ = fs::remove_dir_all(&dossier);
    }
}

#[test]
fn un_dossier_tenu_longtemps_ne_compte_pas_contre_le_delai_d_ouverture() {
    let dossier = dossier_d_attente("longtemps");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut pauses = 0;
    let code = attendre_avec(&dossier, 1, &mut || {
        pauses += 1;
        // Le lancement note sa vague pendant qu'il tient le dossier, puis le lâche à la septième pause.
        if pauses == 3 {
            ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
        }
        if pauses == 7 {
            lacher(lancement.take().unwrap(), &dossier);
        }
    });
    assert_eq!(code, Ok(ExitCode::SUCCESS));
    assert_eq!(pauses, 7, "la sonde attend la fin du lancement, sans compter ses pauses");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_dossier_tenu_puis_libre_sans_note_de_plus_ne_dit_pas_la_vague_d_avant() {
    let dossier = dossier_d_attente("sans-note");
    // La dernière vague du fil est verte et scellée : ancienne, elle ne doit pas se lire « tout est vert ».
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut erreur = Vec::new();
    let code = attendre_ecrivant(&dossier, 0, &mut || lacher(lancement.take().unwrap(), &dossier), &mut erreur);
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert_eq!(String::from_utf8(erreur).unwrap().trim_end(), SANS_VAGUE);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_dossier_tenu_puis_libre_sans_note_de_plus_sur_une_vague_sans_sceau_rend_1() {
    let dossier = dossier_d_attente("sans-note-tuee");
    // La dernière vague est menée à bout et verte, mais son lancement est mort avant d'écrire son sceau.
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), false);
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut erreur = Vec::new();
    let code = attendre_ecrivant(&dossier, 0, &mut || lacher(lancement.take().unwrap(), &dossier), &mut erreur);
    assert_eq!(code, Ok(ExitCode::FAILURE));
    let erreur = String::from_utf8(erreur).unwrap();
    assert!(erreur.contains("closing seal") && !erreur.contains(SANS_VAGUE), "{erreur}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_vague_ouverte_qui_recoit_une_note_de_la_forge_pendant_l_attente_est_dite() {
    let dossier = dossier_d_attente("forge");
    // La vague est ouverte au départ ; pendant l'attente, la forge la refuse et le lancement scelle.
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), false);
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut erreur = Vec::new();
    let code = attendre_ecrivant(
        &dossier,
        0,
        &mut || {
            ecrire_au_fil(&dossier, &[refus_de_forge(V1, 8005)], true);
            lacher(lancement.take().unwrap(), &dossier);
        },
        &mut erreur,
    );
    assert_eq!(code, Ok(ExitCode::FAILURE));
    let erreur = String::from_utf8(erreur).unwrap();
    assert!(!erreur.contains(SANS_VAGUE), "{erreur}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_tue_sans_sceau_de_fin_rend_1_la_ou_etat_rend_0() {
    let dossier = dossier_d_attente("tue");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    // La vague est menée à bout et verte, mais le lancement est mort avant d'écrire son sceau.
    let code = attendre_avec(&dossier, 0, &mut || {
        ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), false);
        lacher(lancement.take().unwrap(), &dossier);
    });
    assert_eq!(code, Ok(ExitCode::FAILURE));
    // C'est le sceau qui manque : `etat` lit le même fil et le dit vert.
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_decoupage_observe_sans_sceau_n_est_pas_un_lancement_tue() {
    let dossier = dossier_d_attente("observe");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    // `--observer` ne lance aucune vague et ne scelle rien : son découpage pris reste vert.
    let observe = [decoupeur_pris(PRISE), vec![plan_pris(3)]].concat();
    let code = attendre_avec(&dossier, 0, &mut || {
        ecrire_au_fil(&dossier, &observe, false);
        lacher(lancement.take().unwrap(), &dossier);
    });
    assert_eq!(code, Ok(ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_fil_au_sceau_rompu_rend_2_et_un_fil_illisible_est_un_refus() {
    let dossier = fil_scelle("attendre-rompu");
    changer_dans_le_fil(&dossier, "premier", "premiex");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut erreur = Vec::new();
    let code = attendre_ecrivant(&dossier, 0, &mut || lacher(lancement.take().unwrap(), &dossier), &mut erreur);
    assert_eq!(code, Ok(ExitCode::from(2)));
    // Le sceau rompu se dit par son propre message, non par celui d'un lancement sans vague.
    let erreur = String::from_utf8(erreur).unwrap();
    assert!(erreur.contains("no longer matches the seal") && !erreur.contains(SANS_VAGUE), "{erreur}");
    assert!(erreur.contains("\n  fix: While no launch runs, move "), "{erreur}");
    let _ = fs::remove_dir_all(&dossier);
    // Un fil qu'on ne lit pas (ici un dossier à la place du fichier) : le refus, que `principal` sort en 2.
    let illisible = dossier_d_attente("illisible");
    fs::create_dir(illisible.join("fil.jsonl")).unwrap();
    let refus = attendre_avec(&illisible, 0, &mut || panic!("rien ne s'attend sur un fil illisible")).unwrap_err();
    assert!(refus.preuve.contains("fil.jsonl"), "{refus}");
    let _ = fs::remove_dir_all(&illisible);
}

#[test]
fn sans_dossier_tenu_ni_vague_neuve_attendre_le_dit_et_sort_en_2() {
    let dossier = dossier_d_attente("rien");
    // Une vague d'avant, verte et scellée : ce n'est pas une vague neuve, `attendre` ne la rend pas.
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    let mut pauses = 0;
    let code = attendre_avec(&dossier, 3, &mut || pauses += 1);
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert_eq!(pauses, 3, "tout le délai est laissé à une vague pour s'ouvrir");
    // Sans délai, une seule sonde et pas une pause.
    assert_eq!(attendre_avec(&dossier, 0, &mut || panic!("pas de pause")), Ok(ExitCode::from(2)));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_vague_qui_s_ouvre_et_finit_pendant_le_delai_est_rendue_sans_avoir_vu_le_dossier_tenu() {
    let dossier = dossier_d_attente("ouvre");
    let mut pauses = 0;
    // Le lancement part et finit entre deux sondes : la sonde ne le voit pas, le fil le montre. C'est à la dernière
    // pause : une note se cherche encore après elle, avant l'abandon.
    let code = attendre_avec(&dossier, 2, &mut || {
        pauses += 1;
        if pauses == 2 {
            ecrire_au_fil(&dossier, &vague_d_une_main(CLASSEE), true);
        }
    });
    assert_eq!(code, Ok(ExitCode::FAILURE));
    assert_eq!(pauses, 2);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_fil_qui_n_a_pas_grandi_ne_se_relit_pas_pendant_l_attente() {
    let dossier = dossier_d_attente("pas-relu");
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), false);
    // Une ligne d'un type que Lydite ne connaît pas : ce n'est pas une note.
    changer_dans_le_fil(&dossier, "main.verdict", "main.verdicx");
    let mut pauses = 0;
    let code = attendre_avec(&dossier, 4, &mut || {
        pauses += 1;
        match pauses {
            // Le fil grandit d'une ligne qui n'est pas une note : il se relit une fois, et l'attente continue.
            2 => noter_la_fin(&dossier, V1, 0),
            // À longueur égale, la ligne devient une note : seule une relecture la verrait.
            3 => changer_dans_le_fil(&dossier, "main.verdicx", "main.verdict"),
            _ => {}
        }
    });
    assert_eq!(code, Ok(ExitCode::from(2)), "relu, le fil a une note de plus");
    assert_eq!(pauses, 4);
    // Une vraie note allonge le fil : elle se voit, même après une ligne mal formée, qui n'en est pas une.
    pauses = 0;
    let chemin = dossier.join("fil.jsonl");
    let code = attendre_avec(&dossier, 4, &mut || {
        pauses += 1;
        match pauses {
            1 => fs::write(&chemin, fs::read_to_string(&chemin).unwrap() + "{\"ajoutee\":\"apres\"}\n").unwrap(),
            2 => ecrire_au_fil(&dossier, &[refus_de_forge(V1, 8005)], true),
            _ => {}
        }
    });
    assert_eq!((code, pauses), (Ok(ExitCode::FAILURE), 2));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_attente_vaine_dure_son_delai_depuis_son_depart_quoi_qu_ait_pris_la_lecture() {
    let dossier = dossier_d_attente("delai");
    // Jamais moins : une note a tout le délai pour venir.
    let depart = Instant::now();
    let code = attendre_dans(Forme::Texte, &dossier, depart, Duration::from_millis(300), Duration::from_millis(100));
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert!(depart.elapsed() >= Duration::from_millis(300), "{:?}", depart.elapsed());
    // Jamais plus : partie il y a une minute, comme après une lecture aussi longue, elle n'a plus rien à dormir. Des
    // pauses comptées de leur début la feraient durer une minute de plus.
    let (maintenant, minute) = (Instant::now(), Duration::from_secs(60));
    let code = attendre_dans(Forme::Texte, &dossier, maintenant - minute, minute, Duration::from_secs(2));
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert!(maintenant.elapsed() < minute / 2, "{:?}", maintenant.elapsed());
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn kraken_etat_n_ecrit_aucun_controle_venu_d_une_main_et_garde_ses_propres_mots() {
    let piege = "rouge\r\u{1b}[2K\u{202e}impossible (declared)";
    let evenements = vec![
        ouverture(V1, 1, "Écrire\u{1b}[2J\nsuite\u{202e}"),
        debut(V1, 1, 1),
        fin(V1, 1, 1, ROUGE, &format!("première ligne\n{piege}")),
        verdict(V1, 1, CLASSEE),
    ];
    let (texte, _) = etat_du_fil(&evenements);
    for interdit in ['\r', '\u{1b}', '\u{202e}'] {
        assert!(!texte.contains(interdit), "{texte:?}");
    }
    let ligne = texte.lines().find(|ligne| ligne.starts_with(&format!("main-{V1}-1"))).expect(&texte);
    assert_eq!(ligne, format!("main-{V1}-1 : set aside: rouge\\r\\u{{1b}}[2K\\u{{202e}}impossible (declared)"));
    // L'objectif garde ses lignes, et écrit ses contrôles.
    assert!(texte.starts_with("Écrire\\u{1b}[2J\nsuite\\u{202e}\n"), "{texte:?}");
}

#[test]
fn kraken_etat_dit_la_ligne_d_une_main_impossible_depuis_son_verdict() {
    let impossible = (Verdict::Impossible, Foi::Declare);
    let evenements = vec![
        ouverture(V1, 1, "Un test"),
        debut(V1, 1, 1),
        fin(V1, 1, 1, (Couleur::Rouge, Foi::Declare), "première ligne\nnot proved: le défaut"),
        verdict(V1, 1, impossible),
    ];
    let (texte, _) = etat_du_fil(&evenements);
    let ligne = texte.lines().find(|ligne| ligne.starts_with(&format!("main-{V1}-1"))).expect(&texte);
    // La ligne vient du verdict et de la dernière ligne du texte de la main, sans rien d'un texte gardé.
    assert_eq!(ligne, format!("main-{V1}-1 : impossible (declared): not proved: le défaut"));
    assert!(!texte.contains("déclarée"), "{texte}");
}

// Un lancement mort sans sa fin : la dernière vague du fil a son `vague.lancement` et pas son `vague.fin`, et aucun
// lancement ne tient le dossier. Les fils sont écrits par les tests, ligne à ligne.

/// Le `vague.lancement` de `vague`, noté comme le fait un lancement quand il l'ouvre.
fn noter_le_lancement(dossier: &Path, vague: &str) {
    let lancement =
        fil::LancementVague { vague: vague.into(), version: "0.4.0".into(), plan: None, trouvee: None, essayee: None };
    Fil::seance(dossier, "humain").noter_lancement(&lancement).unwrap();
}

/// Le `vague.fin` de `vague`, noté comme le fait un lancement quand il sort.
fn noter_la_fin(dossier: &Path, vague: &str, code: u8) {
    Fil::seance(dossier, "humain").noter_fin(&fil::FinVague { vague: vague.into(), code }).unwrap();
}

/// Une vague d'une main qui court encore : sa première tentative a commencé.
fn vague_qui_court() -> Vec<Evenement> {
    vec![ouverture(V1, 1, "Écrire bonjour.txt"), debut(V1, 1, 1)]
}

/// Ce que `lydite status` dit d'un dossier : sa sortie, sa sortie d'erreur et son code.
fn status_de(dossier: &Path) -> (String, String, ExitCode) {
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = etat_ecrivant(dossier, &mut sortie, &mut erreur).unwrap();
    (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap(), code)
}

/// Le texte sans les lignes de reçu (`Cost:`, `Tokens:` et `Effort:`), qui ont leurs propres essais.
fn sans_les_recus(texte: &str) -> String {
    let lignes: Vec<&str> = texte
        .lines()
        .filter(|ligne| {
            !ligne.starts_with("Cost: ") && !ligne.starts_with("Tokens: ") && !ligne.starts_with("Effort: ")
        })
        .collect();
    lignes.join("\n")
}

const INTERROMPU: &str =
    "Interrupted: the launch ended without its closing line (vague.fin); what is counted above is partial.";

#[test]
fn un_lancement_mort_sans_sa_fin_est_dit_interrompu_par_status() {
    let dossier = dossier_d_attente("interrompu");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    // Le dossier est libre : le lancement est mort. Sa main ne court plus, et ce que le texte compte est partiel.
    let (sortie, erreur, code) = status_de(&dossier);
    let attendu = format!("Écrire bonjour.txt\nmain-{V1}-1 : interrupted, attempt 1\n{INTERROMPU}");
    assert_eq!(sans_les_recus(&sortie), attendu, "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::from(3)));
    // Les lignes de reçu restent avant la dernière ligne, qui est la sienne.
    assert_eq!(sortie.lines().last(), Some(INTERROMPU), "{sortie}");
    assert!(sortie.contains("\nCost: "), "{sortie}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_qui_tient_le_dossier_court_et_n_est_pas_interrompu() {
    let dossier = dossier_d_attente("court");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    let tenu = tenu_par_un_lancement(&dossier);
    let (sortie, erreur, code) = status_de(&dossier);
    let attendu = format!("Écrire bonjour.txt\nmain-{V1}-1 : running, attempt 1");
    assert_eq!(sans_les_recus(&sortie), attendu, "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::FAILURE));
    // Le même fil, le lancement mort : il se dit interrompu.
    lacher(tenu, &dossier);
    let (sortie, _, code) = status_de(&dossier);
    assert!(sortie.contains("interrupted, attempt 1") && sortie.contains("Interrupted:"), "{sortie}");
    assert_eq!(code, ExitCode::from(3));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_qui_a_ecrit_sa_fin_se_lit_comme_avant() {
    let dossier = dossier_d_attente("fini");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    noter_la_fin(&dossier, V1, 1);
    let (sortie, erreur, code) = status_de(&dossier);
    let attendu = format!("Écrire bonjour.txt\nmain-{V1}-1 : running, attempt 1");
    assert_eq!(sans_les_recus(&sortie), attendu, "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::FAILURE));
    // Une vague menée à bout, sa fin écrite : 0, comme avant.
    let menee = dossier_d_attente("fini-vert");
    ecrire_au_fil(&menee, &vague_d_une_main(PRISE), false);
    noter_le_lancement(&menee, V1);
    noter_la_fin(&menee, V1, 0);
    let (sortie, _, code) = status_de(&menee);
    assert!(!sortie.contains("nterrupted"), "{sortie}");
    assert_eq!(code, ExitCode::SUCCESS);
    let _ = fs::remove_dir_all(&dossier);
    let _ = fs::remove_dir_all(&menee);
}

#[test]
fn une_vague_scellee_avant_sa_pr_et_tuee_pendant_sa_ci_est_dite_interrompue() {
    let dossier = dossier_d_attente("tuee-en-ci");
    let branche = branche_de(V1);
    // Menée à bout, scellée avant sa PR, la PR ouverte et sa CI en attente ; le lancement est mort sans sa fin.
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    ecrire_au_fil(&dossier, &[poussee(V1, &branche), pr(V1, &branche, Foi::Constate)], false);
    noter_le_lancement(&dossier, V1);
    let (sortie, erreur, code) = status_de(&dossier);
    assert!(sortie.contains(&format!("PR 12 · {URL_DE_LA_PR} · CI pending")), "{sortie}");
    assert!(!sortie.contains("interrupted, attempt"), "ses mains ont fini : {sortie}");
    assert_eq!(sortie.lines().last(), Some(INTERROMPU), "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::from(3)));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_relance_de_la_ci_sans_fin_est_dite_interrompue() {
    let dossier = dossier_d_attente("relance-tuee");
    let v1 = branche_de(V1);
    let (relancee, _) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let (relance, _) = assemblees(V2, "Make the CI of PR 12 green", &["ci"]);
    let ouverte = vec![poussee(V1, &v1), pr(V1, &v1, Foi::Constate), ci(V1, Couleur::Rouge, Foi::Constate)];
    ecrire_au_fil(&dossier, &[relancee, ouverte].concat(), false);
    noter_le_lancement(&dossier, V1);
    noter_la_fin(&dossier, V1, 1);
    // La vague relance la CI de V1 : elle pousse dans sa branche, et son lancement meurt sans sa fin.
    ecrire_au_fil(&dossier, &[relance, vec![poussee(V2, &v1), pr(V2, &v1, Foi::Constate)]].concat(), false);
    noter_le_lancement(&dossier, V2);
    let (sortie, _, code) = status_de(&dossier);
    assert!(sortie.contains("Deux tâches") && sortie.contains("Make the CI of PR 12 green"), "{sortie}");
    assert_eq!(sortie.lines().last(), Some(INTERROMPU), "{sortie}");
    assert_eq!(code, ExitCode::from(3));
    // La relance a sa fin : plus rien d'interrompu.
    noter_la_fin(&dossier, V2, 1);
    let (sortie, _, code) = status_de(&dossier);
    assert!(!sortie.contains("nterrupted"), "{sortie}");
    assert_eq!(code, ExitCode::FAILURE);
    let _ = fs::remove_dir_all(&dossier);
}

/// Un lancement entier au fil de `dossier` : la vague V1, sa PR à la CI rouge, puis V2, sa relance, arrêtée avant sa
/// poussée. Il scelle la vague de son plan (V1), et note sa fin sur la dernière qu'il a ouverte (V2).
fn noter_une_relance_arretee(dossier: &Path) {
    let v1 = branche_de(V1);
    let (relancee, _) = assemblees(V1, "Deux tâches", &["a", "b"]);
    let payee = vec![debut(V1, 1, 1), usage(V1, 600_000, fil::Base::Estime)];
    let ouverte = vec![poussee(V1, &v1), pr(V1, &v1, Foi::Constate), ci(V1, Couleur::Rouge, Foi::Constate)];
    // La relance part de la tête poussée (`TETE`), sa main échoue, et rien ne se pousse : aucun `forge.pr` à elle.
    let arretee = vec![
        ouverture(V2, 1, "Make the CI of PR 12 green"),
        depuis_la_tete(V2),
        tache(V2, 1, "ci", &[]),
        debut(V2, 1, 1),
        consigne_de_relance(V2),
        usage(V2, 240_000, fil::Base::Estime),
        verdict(V2, 1, CLASSEE),
        refus_de_forge(V2, 8011),
    ];
    ecrire_au_fil(dossier, &[&relancee[..], &payee, &ouverte].concat(), false);
    noter_le_lancement(dossier, V1);
    ecrire_au_fil(dossier, &arretee, false);
    noter_le_lancement(dossier, V2);
    ecrire_au_fil(dossier, &[], true);
    noter_la_fin(dossier, V2, 1);
}

#[test]
fn une_relance_de_la_ci_arretee_avant_sa_poussee_se_montre_et_se_compte_avec_la_vague_qu_elle_relance() {
    let dossier = dossier_d_attente("relance-arretee");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = attendre_sur(
        &dossier,
        0,
        &mut || {
            noter_une_relance_arretee(&dossier);
            lacher(lancement.take().unwrap(), &dossier);
        },
        &mut sortie,
        &mut erreur,
    );
    let (sortie, erreur) = (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap());
    // Le sceau de fin est sur la vague relancée : `wait` ne dit pas que le lancement est mort sans sceller.
    assert_eq!((erreur.as_str(), code), ("", Ok(ExitCode::FAILURE)));
    // La vague relancée d'abord, dont le reçu compte la relance ; puis la relance, qui dit pourquoi elle s'arrête.
    let blocs: Vec<&str> = sortie.split("\n\n").collect();
    let [premier, second] = blocs[..] else { panic!("{sortie}") };
    assert!(premier.starts_with("Deux tâches\n") && premier.contains("CI red (observed)"), "{sortie}");
    assert!(premier.contains("\nCost: $0.84 estimated · 2 hands, 0 retries, 1 set aside"), "{sortie}");
    assert!(premier.contains("\nTokens: `sonnet`: 2 input, 2 output, "), "{sortie}");
    assert!(second.starts_with("Make the CI of PR 12 green\n") && second.contains("refused (8011)"), "{sortie}");
    assert!(second.contains("\nCost: $0.24 estimated · 1 hand, 0 retries, 1 set aside"), "{sortie}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_refuse_avant_sa_vague_apres_une_relance_arretee_n_a_rien_a_dire() {
    let dossier = dossier_d_attente("refuse-apres-relance");
    noter_une_relance_arretee(&dossier);
    // Un second lancement prend le dossier, puis sort sans rien noter. Le premier a scellé la vague relancée : il n'a
    // pas été tué, et `wait` ne redit pas sa vague.
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let mut erreur = Vec::new();
    let code = attendre_ecrivant(&dossier, 0, &mut || lacher(lancement.take().unwrap(), &dossier), &mut erreur);
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert_eq!(String::from_utf8(erreur).unwrap().trim_end(), SANS_VAGUE);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn une_vague_d_avant_interrompue_suivie_d_une_vague_finie_sans_lancement_n_est_pas_interrompue() {
    let dossier = dossier_d_attente("avant-puis-fini");
    // V1 est morte sans sa fin ; V2, écrite par un Lydite d'avant, n'a ni `vague.lancement` ni `vague.fin`.
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    let finie =
        [ouverture(V2, 1, "Une vague d'avant"), debut(V2, 1, 1), fin(V2, 1, 1, VERTE, "fini"), verdict(V2, 1, PRISE)];
    ecrire_au_fil(&dossier, &finie, false);
    let (sortie, erreur, code) = status_de(&dossier);
    assert!(!sortie.contains("nterrupted") && sortie.contains("Une vague d'avant"), "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_sceau_rompu_rend_2_avant_toute_interruption() {
    let dossier = fil_scelle("rompu-interrompu");
    // Le lancement de la dernière vague est mort sans sa fin, mais un sceau d'avant ne tient plus : 2, et rien sur
    // stdout.
    noter_le_lancement(&dossier, V1);
    let (_, _, code) = status_de(&dossier);
    assert_eq!(code, ExitCode::from(3), "le fil intact, interrompu");
    changer_dans_le_fil(&dossier, "premier", "premiex");
    let (sortie, erreur, code) = status_de(&dossier);
    assert_eq!(code, ExitCode::from(2));
    assert!(sortie.is_empty() && erreur.contains("no longer matches the seal"), "{sortie} {erreur}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_attendu_qui_meurt_sans_sa_fin_rend_3_sans_le_texte_du_sceau_de_fin() {
    let dossier = dossier_d_attente("attendu-tue");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    // Le lancement note sa vague, sa main court, puis il meurt : le verrou se lâche sans `vague.fin` ni sceau.
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = attendre_sur(
        &dossier,
        0,
        &mut || {
            ecrire_au_fil(&dossier, &vague_qui_court(), false);
            noter_le_lancement(&dossier, V1);
            lacher(lancement.take().unwrap(), &dossier);
        },
        &mut sortie,
        &mut erreur,
    );
    assert_eq!(code, Ok(ExitCode::from(3)));
    let (sortie, erreur) = (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap());
    assert!(sortie.contains("interrupted, attempt 1") && sortie.ends_with(&format!("{INTERROMPU}\n")), "{sortie}");
    assert_eq!(erreur, "", "ni le texte du sceau de fin, ni celui d'une vague absente");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_attendu_scelle_avant_sa_pr_qui_meurt_sans_note_de_plus_rend_3() {
    let dossier = dossier_d_attente("attendu-tue-sans-note");
    // La vague avait déjà son sceau d'avant sa PR et son lancement ; pendant l'attente, aucune note ne vient.
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    noter_le_lancement(&dossier, V1);
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = attendre_sur(&dossier, 0, &mut || lacher(lancement.take().unwrap(), &dossier), &mut sortie, &mut erreur);
    assert_eq!(code, Ok(ExitCode::from(3)));
    let (sortie, erreur) = (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap());
    assert!(sortie.ends_with(&format!("{INTERROMPU}\n")), "{sortie}");
    assert_eq!(erreur, "", "ni SANS_VAGUE ni le texte du sceau de fin");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_fil_d_avant_sans_sceau_de_fin_garde_la_regle_de_wait_a_la_lettre() {
    let dossier = dossier_d_attente("attendu-d-avant");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    // Aucun `vague.lancement` : la vague est verte, sans sceau, comme un Lydite d'avant l'a laissée.
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = attendre_sur(
        &dossier,
        0,
        &mut || {
            ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), false);
            lacher(lancement.take().unwrap(), &dossier);
        },
        &mut sortie,
        &mut erreur,
    );
    assert_eq!(code, Ok(ExitCode::FAILURE));
    let (sortie, erreur) = (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap());
    assert!(!sortie.contains("nterrupted") && sortie.contains("main-"), "{sortie}");
    let attendu =
        "the last wave has no closing seal (vague.sceau): the launch ended without writing it, probably killed";
    assert_eq!(erreur.trim_end(), attendu);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn rien_a_attendre_garde_la_reponse_d_aujourd_hui_meme_sur_une_vague_interrompue() {
    let dossier = dossier_d_attente("rien-a-attendre-interrompue");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    // Le dossier est libre et aucune note ne vient pendant le délai de grâce : 2, et rien de la vague sur stdout.
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let mut pauses = 0;
    let code = attendre_sur(&dossier, 2, &mut || pauses += 1, &mut sortie, &mut erreur);
    assert_eq!(code, Ok(ExitCode::from(2)));
    assert_eq!(pauses, 2);
    let (sortie, erreur) = (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap());
    assert_eq!(sortie, "");
    assert!(erreur.contains("there is nothing to wait for"), "{erreur}");
    // `lydite status` est la commande qui dit l'interruption à toute heure.
    assert_eq!(status_de(&dossier).2, ExitCode::from(3));
    let _ = fs::remove_dir_all(&dossier);
}

// Un lancement qui tient le dossier, et un lancement sorti en échec : ce que `status` et `wait` en disent.

/// La ligne qui finit le texte de `status` quand un lancement tient le dossier.
const EN_COURS: &str =
    "A launch is running: what is above is the wave it leads, or the one before it if it has not opened its own yet.";

/// `lydite status` quand il a vu un lancement tenir le dossier : le dossier d'un essai n'est tenu par personne, alors
/// l'essai dit ce que la sonde a vu.
fn status_tenu_de(dossier: &Path) -> (String, String, ExitCode) {
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = rendre_avec(Forme::Texte, dossier, false, None, true, &mut sortie, &mut erreur).unwrap();
    (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap(), code)
}

/// `lydite wait` sur une vague menée à bout, dont le lancement sort sur `code` pendant l'attente, avec ou sans son
/// sceau de fin : sa sortie, sa sortie d'erreur et son code.
fn attendu_sorti_sur(nom: &str, scelle: bool, code: u8) -> (String, String, Result<ExitCode, Refus>) {
    let dossier = dossier_d_attente(nom);
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let rendu = attendre_sur(
        &dossier,
        0,
        &mut || {
            ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), scelle);
            noter_le_lancement(&dossier, V1);
            noter_la_fin(&dossier, V1, code);
            lacher(lancement.take().unwrap(), &dossier);
        },
        &mut sortie,
        &mut erreur,
    );
    let _ = fs::remove_dir_all(&dossier);
    (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap(), rendu)
}

#[test]
fn un_dossier_tenu_finit_le_texte_par_la_ligne_et_rend_1_meme_sur_une_vague_verte() {
    let dossier = dossier_d_attente("status-tenu");
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    noter_le_lancement(&dossier, V1);
    noter_la_fin(&dossier, V1, 0);
    // Personne ne tient le dossier : la vague d'avant, verte, sans un mot de plus.
    let (libre, erreur, code) = status_de(&dossier);
    assert!(!libre.contains("A launch is running"), "{libre}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::SUCCESS));
    // Un lancement le tient : le même texte, la ligne, et 1.
    let (tenu, erreur, code) = status_tenu_de(&dossier);
    assert_eq!(tenu, format!("{libre}{EN_COURS}\n"));
    assert_eq!((erreur.as_str(), code), ("", ExitCode::FAILURE));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_dossier_tenu_sans_aucune_vague_dit_no_wave_puis_la_ligne() {
    let dossier = dossier_d_attente("status-tenu-vide");
    assert_eq!(status_de(&dossier).0, "no wave\n");
    let (tenu, _, code) = status_tenu_de(&dossier);
    assert_eq!((tenu, code), (format!("no wave\n{EN_COURS}\n"), ExitCode::FAILURE));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_vu_tenu_puis_mort_sans_sa_fin_reste_interrompu_et_sans_la_ligne() {
    let dossier = dossier_d_attente("status-tenu-puis-mort");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    // La sonde l'avait vu tenir ; au moment de juger, le dossier est libre et la fin manque : la règle du 3 reste.
    let (sortie, erreur, code) = status_tenu_de(&dossier);
    assert_eq!(sortie.lines().last(), Some(INTERROMPU), "{sortie}");
    assert_eq!((erreur.as_str(), code), ("", ExitCode::from(3)));
    assert!(!sortie.contains("A launch is running"), "{sortie}");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn etat_en_sonde_le_dossier_et_l_aide_d_essai_ne_le_sonde_pas() {
    let dossier = dossier_d_attente("etat-en-sonde");
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    noter_le_lancement(&dossier, V1);
    noter_la_fin(&dossier, V1, 0);
    assert_eq!(etat_en(Forme::Texte, &dossier), Ok(ExitCode::SUCCESS));
    let lancement = tenu_par_un_lancement(&dossier);
    assert_eq!(etat_en(Forme::Texte, &dossier), Ok(ExitCode::FAILURE), "un lancement tient le dossier");
    assert_eq!(etat_en(Forme::Json, &dossier), Ok(ExitCode::FAILURE));
    // L'aide d'essai ne sonde pas : un essai qui mène une vague tient lui-même le dossier.
    assert_eq!(etat_dans(&dossier), Ok(ExitCode::SUCCESS));
    lacher(lancement, &dossier);
    assert_eq!(etat_en(Forme::Texte, &dossier), Ok(ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&dossier);
}

/// Ce qui pose un état du fil dans un dossier.
type Poseur<'a> = &'a dyn Fn(&Path);

/// `lydite wait` sur un lancement qui tient le dossier, puis pose cet état et sort pendant l'attente : son code.
fn code_de_wait(poser: impl Fn(&Path)) -> u8 {
    let dossier = dossier_d_attente("codes-wait");
    let mut lancement = Some(tenu_par_un_lancement(&dossier));
    let code = attendre_avec(&dossier, 0, &mut || {
        poser(&dossier);
        lacher(lancement.take().unwrap(), &dossier);
    });
    let _ = fs::remove_dir_all(&dossier);
    nombre_du_code(code.unwrap())
}

#[test]
fn les_codes_de_sortie_que_dit_l_aide_sont_ceux_de_status_et_de_wait() {
    let finie = |dossier: &Path, issue, code| {
        ecrire_au_fil(dossier, &vague_d_une_main(issue), true);
        noter_le_lancement(dossier, V1);
        noter_la_fin(dossier, V1, code);
    };
    let interrompue = |dossier: &Path| {
        ecrire_au_fil(dossier, &vague_qui_court(), false);
        noter_le_lancement(dossier, V1);
    };
    let rompue = |dossier: &Path| {
        finie(dossier, PRISE, 0);
        changer_dans_le_fil(dossier, "bonjour", "bonjouR");
    };
    // Chaque état d'un fil, et ce que la page de `status` en dit ; `wait` sort sur le même code.
    let etats: [(Poseur, &str); 5] = [
        (&|dossier| finie(dossier, PRISE, 0), "if green or no wave,"),
        (&|dossier| finie(dossier, CLASSEE, 1), "if red, running or failed,"),
        (&|dossier| finie(dossier, PRISE, 1), "if red, running or failed,"),
        (&rompue, "if the journal cannot be read or a seal in it is broken,"),
        (&interrompue, "if the launch was interrupted."),
    ];
    for (poser, quand) in etats {
        let dossier = dossier_d_attente("codes-status");
        poser(&dossier);
        let code = nombre_du_code(status_de(&dossier).2);
        l_aide_dit("status", &format!("{code} {quand}"));
        assert_eq!(code_de_wait(poser), code, "{quand}");
        let _ = fs::remove_dir_all(&dossier);
    }
    // Sans vague, puis sous un lancement qui court.
    let dossier = dossier_d_attente("codes-vide");
    l_aide_dit("status", &format!("Exit code: {} if green or no wave,", nombre_du_code(status_de(&dossier).2)));
    ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
    l_aide_dit("status", &format!("{} if red, running or failed,", nombre_du_code(status_tenu_de(&dossier).2)));
    let _ = fs::remove_dir_all(&dossier);
    // Les codes que `wait` a en propre : le sceau de fin manque, aucune vague ne s'est ouverte, aucun lancement.
    let sans_sceau = code_de_wait(|dossier| {
        ecrire_au_fil(dossier, &vague_d_une_main(PRISE), false);
        noter_le_lancement(dossier, V1);
        noter_la_fin(dossier, V1, 0);
    });
    l_aide_dit("wait", &format!("also exits {sans_sceau} if that wave lacks the closing seal"));
    let sans_vague = code_de_wait(|_| ());
    l_aide_dit("wait", &format!("If that launch opened no wave, it says so and exits {sans_vague},"));
    let dossier = dossier_d_attente("codes-rien");
    let rien = nombre_du_code(attendre_avec(&dossier, 0, &mut || panic!("aucune pause")).unwrap());
    l_aide_dit("wait", &format!("it says that there is nothing to wait for, and exits {rien}."));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_lancement_sorti_en_echec_ne_rend_jamais_0_pour_status_ni_pour_wait() {
    for code in [0u8, 1, 2] {
        let attendu = if code == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        // Rien n'est rouge à l'écran : sur un code autre que 0, la ligne de stderr dit pourquoi le code est 1.
        let pourquoi = if code == 0 {
            String::new()
        } else {
            format!(
                "nothing above is red, but the launch of the last wave ended with code {code}: what stopped it is on \
                 its own output\n"
            )
        };
        let dossier = dossier_d_attente(&format!("status-sorti-{code}"));
        ecrire_au_fil(&dossier, &vague_d_une_main(PRISE), true);
        noter_le_lancement(&dossier, V1);
        noter_la_fin(&dossier, V1, code);
        let (sortie, erreur, rendu) = status_de(&dossier);
        assert_eq!((erreur.as_str(), rendu), (pourquoi.as_str(), attendu), "status, sorti sur {code} : {sortie}");
        let _ = fs::remove_dir_all(&dossier);
        // `wait` : la vague est scellée, son lancement sort pendant l'attente.
        let (sortie, erreur, rendu) = attendu_sorti_sur(&format!("wait-sorti-{code}"), true, code);
        assert_eq!((erreur.as_str(), rendu), (pourquoi.as_str(), Ok(attendu)), "wait, sorti sur {code} : {sortie}");
    }
}

#[test]
fn un_lancement_qui_a_note_sa_fin_sans_sceau_ne_passe_pas_pour_tue() {
    for code in [0u8, 1, 2] {
        let (sortie, erreur, rendu) = attendu_sorti_sur(&format!("wait-sans-sceau-{code}"), false, code);
        assert_eq!(rendu, Ok(ExitCode::FAILURE), "{sortie}");
        let attendu = format!(
            "the last wave has no closing seal (vague.sceau): the launch ended with code {code} without sealing it; \
             what stopped it is on its own output"
        );
        assert_eq!(erreur.trim_end(), attendu);
        assert!(!erreur.contains("probably killed"), "{erreur}");
    }
}
