//! La portée de la relecture dans le corps de la PR, et le corps refait après la relance d'une CI rouge : ce qui le
//! refuse, et la CI muette, qui le laisse tel quel.

use super::*;

/// Trois tâches assemblées sous ce plan, dont les tâches critiques sont celles que nomme `critiques`, et le corps de
/// leur PR quand le diff du relecteur a été coupé, ou non.
fn portee(critiques: &[&str], fichiers: bool, coupe: bool) -> String {
    let mut lignes = vec!["plan 1".to_string(), "objectif : Trois fichiers".into(), "preuve : exit 0".into()];
    for id in ["a", "b", "c"] {
        lignes.push(format!("tache {id}"));
        lignes.extend(fichiers.then(|| format!("fichiers : {id}.txt")));
        lignes.extend(critiques.contains(&id).then(|| "critique : oui".to_string()));
        lignes.push(format!("    Ecrire {id}.txt"));
    }
    let plan = Plan::lire(lignes.join("\n").as_bytes()).unwrap();
    let v = "1761901500000_11_0";
    let vagues = etat(&trois_taches(v, fil::Mur::Exige, &[], None, true));
    let recu = Recu { diff_coupe: coupe, ..Recu::default() };
    let corps = corps(&plan, &vagues[0], None, Some(12), &recu, &[], &[]);
    corps.lines().filter(|ligne| ligne.starts_with("Review scope") || ligne.contains("text of the issue")).collect()
}

#[test]
fn la_portee_dit_la_coupe_du_diff_quand_il_a_ete_coupe_et_se_tait_sans_tache_critique() {
    let sans_issue = "The review did not receive the text of the issue: check the merged tasks against it.";
    let bornee = "Review scope: the changes in the files of 2 of 3 merged tasks";
    assert_eq!(portee(&["a", "c"], true, false), format!("{bornee}.{sans_issue}"));
    assert_eq!(
        portee(&["a", "c"], true, true),
        format!("{bornee} (cut at 1 MB: the reviewer did not get the rest).{sans_issue}")
    );
    let entiere = "Review scope: every change of the merged tasks";
    assert_eq!(portee(&["a"], false, false), format!("{entiere}.{sans_issue}"));
    assert_eq!(
        portee(&["a"], false, true),
        format!("{entiere} (cut at 1 MB: the reviewer did not get the rest).{sans_issue}")
    );
    // Aucune tâche critique assemblée : rien n'a été relu, et le corps n'écrit pas « 0 of 3 ».
    assert_eq!(portee(&[], true, false), "");
}

#[test]
fn le_corps_refait_qui_porte_un_mot_de_la_garde_ne_se_pose_pas() {
    let lieu = lieu("portee-garde");
    let proposition = lieu.proposition();
    let plan = plan_de_a();
    let menee = lieu.vague_rouge(&proposition, &plan);
    let garde = lieu.kraken.join("garde");
    let ouverte = |tete: &str, corps: &str| {
        // Le corps de l'ouverture dit « 1 hand » ; refait, il en dit deux, le mot gardé.
        assert!(corps.contains("\n- 1 hand, 0 retries") && !corps.contains("2 hands"), "{corps}");
        fs::write(&garde, "2 hands\n").unwrap();
        vue_du_corps(tete, "OPEN", corps)
    };
    let runs = vec![run("test (windows)", "completed", "success")];
    let verte = lieu.relance_et_sa_pr(main_de_vague(&lieu.racine), 9, runs, Some((12, &ouverte)));
    assert_eq!(lieu.apres_avec(&proposition, &plan, &menee, &verte, Duration::from_secs(60)), ExitCode::SUCCESS);
    // Refusé par la règle de publication, le corps neuf ne part pas : la PR n'est pas même relue, et rien ne s'arrête.
    let appels = lieu.gh.appels();
    assert_eq!((appels.len(), patchs(&appels).len()), (11, 0), "{appels:?}");
    let relance = lieu.vagues()[1].clone();
    assert_eq!(mots(&lieu.forge_du_fil(&relance)), ["poussée", "pr 12", "ci Vert", "rangement"]);
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn une_relance_dont_la_ci_reste_muette_ne_touche_pas_le_corps_8008() {
    let lieu = lieu("portee-8008");
    let proposition = lieu.proposition();
    let plan = plan_de_a();
    let menee = lieu.vague_rouge(&proposition, &plan);
    let ouverte = |tete: &str, corps: &str| vue_du_corps(tete, "OPEN", corps);
    // La CI de la relance tourne encore à la fin du délai, qui est nul : un seul tour.
    let runs = vec![run("test (windows)", "in_progress", "")];
    let muette = lieu.relance_et_sa_pr(main_de_vague(&lieu.racine), 9, runs, Some((12, &ouverte)));
    assert_eq!(lieu.apres_avec(&proposition, &plan, &menee, &muette, Duration::ZERO), ExitCode::FAILURE);
    let relance = lieu.vagues()[1].clone();
    assert_eq!(mots(&lieu.forge_du_fil(&relance)), ["poussée", "pr 12", "refus 8008", "rangement"]);
    let appels = lieu.gh.appels();
    assert_eq!((appels.len(), patchs(&appels).len()), (11, 0), "{appels:?}");
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn un_diff_du_relecteur_que_git_ne_relit_pas_arrete_la_forge_avant_le_push() {
    let lieu = lieu("portee-illisible");
    let proposition = lieu.proposition();
    let plan = plan(&["plan 1", "objectif : Ecrire a", "preuve : exit 0", "tache a", "critique : oui", "    Ecrire a"]);
    let menee = lieu.vague(&proposition, &plan);
    let tete = menee.tete.clone().unwrap();
    // La tête jugée n'est pas dans le dépôt ; celle de sa correction, que la forge pousserait, y est.
    let fil = Fil::seance(&lieu.kraken, "humain");
    let (relecteur, relue) = ("relecteur-1".to_string(), menee.id.clone());
    for note in [
        Evenement::Relecture {
            vague: relecteur.clone(),
            relue: relue.clone(),
            n: 1,
            bloquantes: 1,
            remarques: String::new(),
        },
        Evenement::VerdictRelecture {
            vague: relecteur,
            relue: relue.clone(),
            sha: TETE.into(),
            profil: None,
            empreinte: None,
            modele: None,
        },
        Evenement::Correction { vague: "c".into(), corrige: relue },
        Evenement::Fusion { vague: "c".into(), main: 1, sha: tete, verif: String::new() },
    ] {
        fil.noter(&note).unwrap();
    }
    // La forge ne dit pas « every change » sans savoir s'il a été coupé : rien ne se pousse, ni ne s'ouvre.
    assert_eq!(lieu.apres(&proposition, &plan, &menee, Duration::from_secs(60)), ExitCode::FAILURE);
    assert_eq!((lieu.poussees().as_str(), lieu.gh.appels().len()), ("", 1));
    let _ = fs::remove_dir_all(&lieu.racine);
}
