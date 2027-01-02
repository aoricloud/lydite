use super::*;
use crate::branchements::bac::bac;
use crate::branchements::direct;
use crate::branchements::git::{Arbre, BORNE_EMPREINTE, Gardee, empreinte_gardee};
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::fil::{Couleur, Lecture, Verdict, etat};
use crate::coeur::plan::{REJOUERA, Rouge as RougeDuPlan};
use crate::coeur::remarques::lire_remarques;
use crate::commande::etat::{etat_dans, rendu};
use crate::conduite::lancer::base_du_depot;
use crate::conduite::mener::{Lieu, mener_sur};
use crate::conduite::publication;
use crate::conduite::tentative::Pris;
use crate::essais::ecrire;
use crate::essais::racine;
use crate::essais::{PR, PREUVE_BAVARDE, depot, distant_nu, faux_relecteur, gh_qui_suit, git, lancer_sur, path_garde};
use crate::essais::{fois, l_aide_dit, remarque, texte};
use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

mod portee;

/// Un plan de trois tâches : a et c sont critiques et partagent `sortie/` (c attend a), b ne l'est pas.
const PLAN: &str = "plan 1\nobjectif : Ecrire deux fichiers\npreuve : exit 0\n\n\
                    tache a\nfichiers : sortie/\ncritique : oui\n    Ecrire le fichier critique\n    en deux lignes\n\n\
                    tache b\nfichiers : autre/\n    Ecrire l'autre fichier\n\n\
                    tache c\nfichiers : sortie/ doc/lisez.md\ncritique : oui\n    Ecrire c\n";

/// Un profil Claude de ces essais.
fn claude(texte: &str) -> Profil {
    crate::coeur::profil::lire("essai", texte, None, None).unwrap()
}

#[test]
fn la_consigne_dit_l_objectif_les_taches_critiques_la_regle_le_format_et_la_preuve() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    assert_eq!(critiques.len(), 2);
    let consigne = consigne(&plan.objectif, &critiques, &[]);
    for bout in [
        "Objectif de la vague : Ecrire deux fichiers\n",
        "- tâche a, fichiers : sortie/\n    Ecrire le fichier critique\n    en deux lignes\n",
        "- tâche c, fichiers : sortie/ doc/lisez.md\n    Ecrire c\n",
        "Une remarque est bloquante (`bloquante : oui`) si le travail manque son objectif, perd des données, publie \
         ce qu'il ne doit pas, affaiblit un contrôle, ou laisse un test qui ne peut pas échouer. Toute autre remarque \
         est à noter",
        "Écris tes remarques dans le fichier REMARQUES.lydite, à la racine de ton dossier, et ne touche à rien d'autre",
        "ni à un autre fichier, ni à l'histoire du dépôt (aucun commit)",
        "le fichier DIFF.lydite, à la racine de ton dossier",
        "seule et telle qu'elle est écrite, sans rien y ajouter : lydite remarques REMARQUES.lydite.",
        FORME,
    ] {
        assert!(consigne.contains(bout), "« {bout} » : {consigne}");
    }
    assert!(consigne.ends_with("PREUVE: vert si elle passe, sinon PREUVE: rouge."), "{consigne}");
    // La tâche qui n'est pas critique n'y est pas ; une tâche critique sans `fichiers` le dit.
    assert!(!consigne.contains("autre/") && !consigne.contains("l'autre fichier"), "{consigne}");
    let libre = Tache { id: "d".into(), objectif: "Libre".into(), critique: true, ..Tache::default() };
    assert!(super::consigne("o", &[&libre], &[]).contains("- tâche d, fichiers : tous, rien ne la borne\n    Libre\n"));
    // Le format de la consigne est celui que lit `lire_remarques` : l'exemple qu'elle donne se lit, et sa clé est
    // juste.
    let exemple = FORME.replace("<chemin>", "a.txt").replace("<entier>", "3").replace("<le constat", "Le constat");
    let exemple = exemple.replace("en lignes indentées>", "en lignes indentées.");
    assert_eq!(
        lire_remarques(exemple.as_bytes()).unwrap(),
        [remarque("a.txt", Some(3), true, "Le constat puis la correction, en lignes indentées.")]
    );
}

#[test]
fn la_consigne_dit_que_le_2_de_la_premiere_ligne_est_la_forme_et_non_un_compte() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    let consigne = consigne(&plan.objectif, &critiques, &[]);
    let phrase = "La première ligne du fichier est exactement `remarques 2`, quel que soit le nombre de remarques \
                  (aucune, une, dix) : le 2 est la forme du fichier, jamais un nombre de remarques.";
    let apres_forme = consigne.find(FORME).map(|i| i + FORME.len()).expect("l'exemple");
    let phrase_a = consigne.find(phrase).expect("la phrase");
    let numerotation = consigne.find("Les remarques sont numérotées 1, 2, 3…").expect("la numérotation");
    assert!(apres_forme <= phrase_a && phrase_a < numerotation, "{consigne}");
}

#[test]
fn la_correction_porte_les_exacts_des_critiques_et_pas_ceux_d_une_non_critique_hors_de_ses_fichiers() {
    // a et c sont critiques et partagent un `exact` ; b ne l'est pas et porte le sien.
    let texte = "plan 1\nobjectif : Ecrire trois fichiers\npreuve : exit 0\n\n\
                 tache a\nfichiers : sortie/\ncritique : oui\nexact : sortie/a.txt : alpha\n\
                 exact : sortie/a.txt : commun\n    Ecrire a\n\n\
                 tache b\nfichiers : autre/\nexact : autre/b.txt : beta\n    Ecrire b\n\n\
                 tache c\nfichiers : sortie/ doc/lisez.md\ncritique : oui\nexact : sortie/a.txt : commun\n\
                 exact : doc/lisez.md : gamma\n    Ecrire c\n";
    let plan = Plan::lire(texte.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    assert_eq!(critiques.len(), 2);
    let assemblees: Vec<&Tache> = plan.taches.iter().collect();
    let correction = plan_de_la_correction(&claude("sorte = claude\n"), &plan, &critiques, &assemblees, &[]);
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    let paire = |fichier: &str, texte: &str| (fichier.to_string(), texte.to_string());
    // L'union des deux critiques, dans leur ordre, le doublon une fois ; le texte de b, non critique, n'y est pas.
    let attendus =
        vec![paire("sortie/a.txt", "alpha"), paire("sortie/a.txt", "commun"), paire("doc/lisez.md", "gamma")];
    assert_eq!(tache.exacts, attendus);
    assert!(!tache.exacts.contains(&paire("autre/b.txt", "beta")), "{:?}", tache.exacts);
}

#[test]
fn le_relecteur_et_la_correction_partent_sur_leurs_cles_du_profil() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    let remarques = [
        remarque("sortie/a.txt", Some(3), true, "Le test ne peut pas echouer.\nAjouter une assertion."),
        remarque("a", None, false, "Un detail."),
        remarque("sortie/c.txt", None, true, "Perdu."),
    ];
    let objectif = "Corrige au plus petit les remarques bloquantes de la relecture, et rien d'autre\n\
                    sortie/a.txt, ligne 3 : Le test ne peut pas echouer.\n    Ajouter une assertion.\n\
                    sortie/c.txt : Perdu.\n\
                    Réponds à chaque remarque bloquante : dans ton dernier message, nomme chacune par son \
                    fichier et sa ligne, avec le changement qui y répond, ou dis pourquoi tes fichiers ne le \
                    permettent pas.";
    // Sans clé écrite : opus au relecteur, sonnet à la correction ; deux fois, aux deux tentatives.
    let defaut = claude("sorte = claude\n");
    let relecteur = plan_du_relecteur(&defaut, &plan, &critiques, &[]);
    assert_eq!((relecteur.objectif.as_str(), relecteur.preuve.as_deref()), ("Relire : Ecrire deux fichiers", None));
    let [tache] = &relecteur.taches[..] else { panic!("{relecteur:?}") };
    assert_eq!((tache.id.as_str(), tache.preuve.as_deref()), ("relecteur", Some(PREUVE)));
    assert_eq!((tache.modele.as_deref(), tache.relance.as_deref()), (Some("opus"), Some("opus")));
    assert!(tache.depend.is_empty() && tache.fichiers.is_none() && !tache.critique);
    assert_eq!(tache.objectif, consigne(&plan.objectif, &critiques, &[]));
    let assemblees: Vec<&Tache> = plan.taches.iter().collect();
    let correction = plan_de_la_correction(&defaut, &plan, &critiques, &assemblees, &remarques);
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    assert_eq!((tache.modele.as_deref(), tache.relance.as_deref()), (Some("sonnet"), Some("sonnet")));
    // Les clés du profil : `relecteur` au relecteur, `relance` à la correction, et `modele` à aucun des deux.
    let profil = claude("sorte = claude\nmodele = haiku\nrelance = claude-sonnet-5-5\nrelecteur = claude-opus-5-5\n");
    let relecteur = plan_du_relecteur(&profil, &plan, &critiques, &[]);
    let modeles = |plan: &Plan| (plan.taches[0].modele.clone(), plan.taches[0].relance.clone());
    let pair = |modele: &str| (Some(modele.to_string()), Some(modele.to_string()));
    assert_eq!(modeles(&relecteur), pair("claude-opus-5-5"));
    let correction = plan_de_la_correction(&profil, &plan, &critiques, &assemblees, &remarques);
    assert_eq!(modeles(&correction), pair("claude-sonnet-5-5"));
    // La correction : l'objectif fixe puis les seules remarques bloquantes, la preuve de la vague, les fichiers des
    // tâches critiques réunis sans doublon, et pas critique elle-même.
    assert_eq!((correction.objectif.as_str(), correction.preuve.as_deref()), (objectif, Some("exit 0")));
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    assert_eq!((tache.id.as_str(), tache.objectif.as_str(), tache.preuve.as_deref()), ("correction", objectif, None));
    assert_eq!(tache.fichiers, Some(vec!["sortie/".to_string(), "doc/lisez.md".to_string()]));
    assert!(tache.depend.is_empty() && !tache.critique);
    // Une main brute n'a pas de modèle ; une tâche critique sans `fichiers` ne borne ni le diff ni la correction.
    let brute = Profil::faux(vec!["x".into()], Duration::from_secs(1));
    assert_eq!(modeles(&plan_du_relecteur(&brute, &plan, &critiques, &[])), (None, None));
    assert_eq!(modeles(&plan_de_la_correction(&brute, &plan, &critiques, &assemblees, &remarques)), (None, None));
    let libre = Tache { fichiers: None, ..critiques[0].clone() };
    assert_eq!(fichiers_de(&[&libre, critiques[1]]), None);
    assert_eq!(plan_de_la_correction(&brute, &plan, &[&libre], &[&libre], &remarques).taches[0].fichiers, None);
    assert_eq!(fichiers_de(&[]), None);
}

/// Une empreinte de 64 chiffres hexadécimaux, faite du seul chiffre `c`.
fn hache(c: char) -> String {
    c.to_string().repeat(64)
}

/// Un couple (fichier, texte ou empreinte).
fn paire(fichier: &str, valeur: &str) -> (String, String) {
    (fichier.to_string(), valeur.to_string())
}

/// Un plan de cinq tâches, chacune avec un `exact` et une épingle : `k1` et `k2` critiques (`k2` sans `fichiers` quand
/// `libre`), `n1` non critique sous `sortie/sous/`, `n2` non critique sous `autre/`, `n3` non critique sous
/// `sortie/ecarte/`. `k1` et `k2` portent le même `exact` et la même épingle de `sortie/a.txt`.
fn plan_des_portes(libre: bool) -> Plan {
    let lignes = |id: &str, critique: bool, fichiers: &str, couples: &[(&str, &str, char)]| {
        let mut lignes = vec![format!("tache {id}")];
        lignes.extend(critique.then(|| "critique : oui".to_string()));
        lignes.extend((!fichiers.is_empty()).then(|| format!("fichiers : {fichiers}")));
        for (fichier, texte, c) in couples {
            lignes.push(format!("exact : {fichier} : {texte}"));
            lignes.push(format!("sha256 : {fichier} : {}", hache(*c)));
        }
        lignes.push(format!("    Ecrire {id}"));
        lignes.join("\n")
    };
    let fichiers_de_k2 = if libre { "" } else { "sortie/ doc/lisez.md" };
    let taches = [
        lignes("k1", true, "sortie/", &[("sortie/a.txt", "alpha", '1')]),
        lignes("n1", false, "sortie/sous/", &[("sortie/sous/n.txt", "nu", '3')]),
        lignes("k2", true, fichiers_de_k2, &[("sortie/a.txt", "alpha", '1'), ("doc/lisez.md", "gamma", '2')]),
        lignes("n2", false, "autre/", &[("autre/b.txt", "beta", '4')]),
        lignes("n3", false, "sortie/ecarte/", &[("sortie/ecarte/e.txt", "ecarte", '5')]),
    ];
    let texte = format!("plan 1\nobjectif : Ecrire cinq taches\npreuve : exit 0\n\n{}\n", taches.join("\n\n"));
    Plan::lire(texte.as_bytes()).unwrap()
}

/// Les tâches critiques de `plan`, puis ses tâches assemblées : toutes, sauf `n3`, mise de côté.
fn critiques_et_assemblees(plan: &Plan) -> (Vec<&Tache>, Vec<&Tache>) {
    let critiques = plan.taches.iter().filter(|tache| tache.critique).collect();
    (critiques, plan.taches.iter().filter(|tache| tache.id != "n3").collect())
}

#[test]
fn la_correction_porte_les_exacts_et_les_epingles_des_critiques_et_des_assemblees_qu_elle_couvre() {
    let plan = plan_des_portes(false);
    let (critiques, assemblees) = critiques_et_assemblees(&plan);
    assert_eq!((critiques.len(), assemblees.len()), (2, 4));
    let correction = plan_de_la_correction(&claude("sorte = claude\n"), &plan, &critiques, &assemblees, &[]);
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    // Les fichiers restent l'union de ceux des critiques.
    assert_eq!(tache.fichiers, Some(vec!["sortie/".to_string(), "doc/lisez.md".to_string()]));
    // Les deux critiques et n1 (assemblée, `sortie/sous/` est couvert), dans l'ordre du plan, `sortie/a.txt` une fois ;
    // ni n2 (assemblée, mais `autre/` n'est pas couvert), ni n3 (mise de côté, bien que `sortie/ecarte/` le soit).
    let exacts = vec![paire("sortie/a.txt", "alpha"), paire("sortie/sous/n.txt", "nu"), paire("doc/lisez.md", "gamma")];
    let empreintes = vec![
        paire("sortie/a.txt", &hache('1')),
        paire("sortie/sous/n.txt", &hache('3')),
        paire("doc/lisez.md", &hache('2')),
    ];
    assert_eq!(tache.exacts, exacts);
    assert_eq!(tache.empreintes, empreintes);
}

#[test]
fn sans_fichiers_a_une_critique_la_correction_porte_ceux_de_toutes_les_assemblees_et_pas_ceux_de_la_mise_de_cote() {
    let plan = plan_des_portes(true);
    let (critiques, assemblees) = critiques_et_assemblees(&plan);
    let correction = plan_de_la_correction(&claude("sorte = claude\n"), &plan, &critiques, &assemblees, &[]);
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    assert_eq!(tache.fichiers, None);
    let exacts = vec![
        paire("sortie/a.txt", "alpha"),
        paire("sortie/sous/n.txt", "nu"),
        paire("doc/lisez.md", "gamma"),
        paire("autre/b.txt", "beta"),
    ];
    let empreintes = vec![
        paire("sortie/a.txt", &hache('1')),
        paire("sortie/sous/n.txt", &hache('3')),
        paire("doc/lisez.md", &hache('2')),
        paire("autre/b.txt", &hache('4')),
    ];
    assert_eq!(tache.exacts, exacts);
    assert_eq!(tache.empreintes, empreintes);
}

#[test]
fn un_plan_sans_exact_ni_epingle_rend_la_correction_d_avant() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    let (critiques, assemblees) = critiques_et_assemblees(&plan);
    let remarques = [remarque("sortie/a.txt", None, true, "Perdu.")];
    let correction = plan_de_la_correction(&claude("sorte = claude\n"), &plan, &critiques, &assemblees, &remarques);
    let objectif = objectif_de_la_correction(&remarques);
    let tache = Tache {
        id: "correction".into(),
        objectif: objectif.clone(),
        modele: Some("sonnet".into()),
        relance: Some("sonnet".into()),
        fichiers: Some(vec!["sortie/".into(), "doc/lisez.md".into()]),
        ..Tache::default()
    };
    let preuve = Some("exit 0".into());
    assert_eq!(correction, Plan { objectif, preuve, rapport: None, forme: None, taches: vec![tache] });
}

#[test]
fn la_correction_tient_les_preuves_propres_des_assemblees_et_son_objectif_les_dit() {
    // a (critique, `sortie/`) et b (`autre/`, non critique, hors de la portée de la correction) ont une preuve
    // propre ; c la redit ; la preuve de la vague, `exit 0`, que d porte aussi, n'est jamais rejouée une seconde fois.
    let texte = PLAN
        .replace("tache a\n", "tache a\npreuve : test -f sortie/a.txt\n")
        .replace("tache b\n", "tache b\npreuve : test -f autre/b.txt\n")
        .replace("tache c\n", "tache c\npreuve : test -f sortie/a.txt\n")
        + "tache d\npreuve : exit 0\n    Ecrire d\n";
    let plan = Plan::lire(texte.as_bytes()).unwrap();
    let critiques: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.critique).collect();
    let remarques = [remarque("sortie/a.txt", None, true, "Perdu.")];
    let profil = claude("sorte = claude\n");
    let paire = |qui: &str, commande: &str| (qui.to_string(), commande.to_string());
    // Toutes assemblées : celle de a, celle de b (hors de ses `fichiers`), la commande de c étant celle de a.
    let toutes: Vec<&Tache> = plan.taches.iter().collect();
    let correction = plan_de_la_correction(&profil, &plan, &critiques, &toutes, &remarques);
    let [tache] = &correction.taches[..] else { panic!("{correction:?}") };
    let attendues = [paire("a", "test -f sortie/a.txt"), paire("b", "test -f autre/b.txt")];
    assert_eq!(tache.tenues, attendues);
    assert_eq!(tache.preuve, None);
    let dit = format!("{REJOUERA}\ntest -f sortie/a.txt\ntest -f autre/b.txt");
    assert_eq!(tache.objectif, format!("{}\n{dit}", objectif_de_la_correction(&remarques)));
    // L'objectif du plan, lui, ne dit rien de plus que celui de la correction.
    assert_eq!(correction.objectif, objectif_de_la_correction(&remarques));
    // b mise de côté : sa preuve n'est plus rejouée, et l'objectif ne la dit plus.
    let sans_b: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.id != "b").collect();
    let correction = plan_de_la_correction(&profil, &plan, &critiques, &sans_b, &remarques);
    assert_eq!(correction.taches[0].tenues, [paire("a", "test -f sortie/a.txt")]);
    assert!(!correction.taches[0].objectif.contains("autre/b.txt"), "{correction:?}");
    // Aucune assemblée à preuve propre : rien à rejouer, rien dans l'objectif.
    let d: Vec<&Tache> = plan.taches.iter().filter(|tache| tache.id == "d").collect();
    let correction = plan_de_la_correction(&profil, &plan, &critiques, &d, &remarques);
    assert!(correction.taches[0].tenues.is_empty(), "{correction:?}");
    assert_eq!(correction.taches[0].objectif, objectif_de_la_correction(&remarques));
}

#[test]
fn la_correction_reprend_la_forme_du_plan_et_le_relecteur_n_en_a_pas() {
    let avec = PLAN.replacen("preuve : exit 0\n", "preuve : exit 0\nforme : cargo fmt\n", 1);
    assert_ne!(avec, PLAN);
    let (plan, sans) = (Plan::lire(avec.as_bytes()).unwrap(), Plan::lire(PLAN.as_bytes()).unwrap());
    assert_eq!(plan.forme.as_deref(), Some("cargo fmt"));
    let profil = claude("sorte = claude\n");
    let remarques = [remarque("sortie/a.txt", None, true, "Perdu.")];
    let (critiques, assemblees) = critiques_et_assemblees(&plan);
    let correction = plan_de_la_correction(&profil, &plan, &critiques, &assemblees, &remarques);
    // La correction est une main de tâche : sa mise en forme est celle du plan, et rien d'autre ne change.
    assert_eq!(correction.forme.as_deref(), Some("cargo fmt"));
    let (critiques_sans, assemblees_sans) = critiques_et_assemblees(&sans);
    let d_avant = plan_de_la_correction(&profil, &sans, &critiques_sans, &assemblees_sans, &remarques);
    assert_eq!(d_avant.forme, None);
    assert_eq!(Plan { forme: None, ..correction }, d_avant);
    // Le relecteur est jugé par Kraken : il n'en a jamais.
    assert_eq!(plan_du_relecteur(&profil, &plan, &critiques, &[]).forme, None);
}

#[test]
fn le_tri_des_remarques_dit_hors_de_portee_ou_epinglee_selon_le_cas() {
    let bloquante = |fichier: &str| remarque(fichier, None, true, "Un constat.");
    // Le tri de ces remarques sous la correction de `plan_des_portes(libre)`.
    let tri = |libre: bool, remarques: &[Remarque]| {
        let plan = plan_des_portes(libre);
        let (critiques, assemblees) = critiques_et_assemblees(&plan);
        let portes = portes_de_la_correction(&critiques, &assemblees);
        hors_de_portee(
            &["garde/", "regle.txt"].map(String::from),
            portes.fichiers.as_deref(),
            &portes.empreintes,
            remarques,
        )
        .map(|(numero, fichier, cas)| (numero, fichier.to_string(), cas))
    };
    let cas = |numero: usize, fichier: &str, cas: HorsDePortee| Some((numero, fichier.to_string(), cas));
    for libre in [false, true] {
        // Un fichier épinglé que la correction porte : hors de portée, avec ou sans `fichiers`.
        let epinglee = HorsDePortee::Epinglee;
        assert_eq!(tri(libre, &[bloquante("doc/lisez.md")]), cas(1, "doc/lisez.md", epinglee), "libre : {libre}");
        assert_eq!(tri(libre, &[bloquante("sortie/sous/n.txt")]), cas(1, "sortie/sous/n.txt", epinglee));
        // Le fichier épinglé d'une tâche mise de côté, que les `fichiers` couvrent, n'est pas porté : il est à portée.
        assert_eq!(tri(libre, &[bloquante("sortie/ecarte/e.txt")]), None, "libre : {libre}");
        // Les cas d'avant : un fichier couvert et non épinglé ne l'est pas ; une non bloquante n'y change rien ; la
        // première bloquante dit son numéro.
        assert_eq!(tri(libre, &[remarque("doc/lisez.md", None, false, "Un détail.")]), None);
        let double = [bloquante("sortie/libre.txt"), bloquante("sortie/sous/n.txt"), bloquante("doc/lisez.md")];
        assert_eq!(tri(libre, &double), cas(2, "sortie/sous/n.txt", epinglee));
        // Un chemin protégé, d'office ou par le profil : aucune main ne le change, couvert ou non.
        for protege in ["sortie/AGENTS.md", "garde/regle.txt"] {
            let deux = [bloquante("sortie/libre.txt"), bloquante(protege)];
            assert_eq!(tri(libre, &deux), cas(2, protege, HorsDePortee::Protegee), "libre : {libre}");
        }
        // Un fichier protégé du profil, même suivi d'une barre ; un dossier écrit sans la sienne, comme au 7018 ; un
        // dossier protégé d'office ; et `.claude/`, que nulle main ne change (7006), en toute casse et à toute
        // profondeur. Sans barre, `.agents` est un fichier à la place du dossier, que le 7018 refuse aussi.
        let claude = [".claude/a.md", "sous/.Claude/a.md", ".claude"];
        for protege in
            ["regle.txt", "regle.txt/", "garde", "garde/", ".agents/skills/", ".agents"].into_iter().chain(claude)
        {
            assert_eq!(tri(libre, &[bloquante(protege)]), cas(1, protege, HorsDePortee::Protegee), "libre : {libre}");
        }
        // Un dossier qui ne fait qu'en contenir un, ou un nom voisin, ne l'est pas.
        for voisin in [".agents/", ".agents/autre", "gardes", "garde.txt", "regle.txt.md", ".claudes/a.md", "a.claude"]
        {
            let attendu = if libre { None } else { cas(1, voisin, HorsDePortee::SansPortee) };
            assert_eq!(tri(libre, &[bloquante(voisin)]), attendu, "libre : {libre}");
        }
    }
    // Un fichier que rien ne couvre est hors de portée, sauf sans `fichiers` : rien ne borne alors la correction.
    let deux = [bloquante("sortie/libre.txt"), bloquante("hors/liste.txt")];
    assert_eq!(tri(false, &deux), cas(2, "hors/liste.txt", HorsDePortee::SansPortee));
    assert_eq!(tri(true, &deux), None);
    // `autre/b.txt` : assemblée et épinglée, hors des `fichiers` de la correction ; sans `fichiers`, elle est portée.
    assert_eq!(tri(false, &[bloquante("autre/b.txt")]), cas(1, "autre/b.txt", HorsDePortee::SansPortee));
    assert_eq!(tri(true, &[bloquante("autre/b.txt")]), cas(1, "autre/b.txt", HorsDePortee::Epinglee));
}

#[test]
fn le_diff_est_borne_a_1_mo_et_une_ligne_le_dit() {
    // En deçà, ou pile à 1 Mo : tel quel.
    let petit = "diff --git a/x b/x\n".repeat(10);
    assert_eq!(borner(petit.clone(), petit.len() as u64), petit);
    let pile = "x".repeat(TAILLE_MAX);
    assert_eq!(borner(pile.clone(), pile.len() as u64), pile);
    // Au-delà : la lecture bornée n'en a gardé que les premiers octets, et le total est à part ; des lignes
    // entières, puis la mention, le tout sous 1 Mo.
    let gros = format!("{}\n", "y".repeat(99)).repeat(20_000);
    let coupe = borner(gros[..TAILLE_MAX + 1].to_string(), gros.len() as u64);
    assert!(coupe.len() <= TAILLE_MAX && coupe.len() > TAILLE_MAX - 300, "{} octets", coupe.len());
    let derniere = coupe.lines().last().unwrap();
    let mention = format!(
        "[diff coupé par Lydite : {} octets gardés sur {}, le reste n'est pas montré]",
        coupe.len() - derniere.len() - 1,
        gros.len()
    );
    assert_eq!(derniere, mention);
    let gardee = &coupe[..coupe.len() - derniere.len() - 1];
    assert!(gros.starts_with(gardee) && gardee.ends_with('\n'), "des lignes entières");
    // Une seule ligne énorme, de caractères de deux octets, coupée en plein caractère : la lecture bornée en garde
    // un préfixe d'octets, la conversion le remplace, et la coupe tombe à une frontière de caractère, la ligne close.
    let enorme = "é".repeat(TAILLE_MAX);
    let gardes = String::from_utf8_lossy(&enorme.as_bytes()[..TAILLE_MAX + 1]).into_owned();
    let coupe = borner(gardes, enorme.len() as u64);
    assert!(coupe.len() <= TAILLE_MAX && coupe.ends_with("n'est pas montré]\n"));
    let (gardee, _) = coupe.rsplit_once("\n[diff coupé").unwrap();
    assert!(!gardee.is_empty() && gardee.chars().all(|c| c == 'é'));
    // Un diff de la taille de la limite, plus un octet.
    let un_de_trop = "z".repeat(TAILLE_MAX + 1);
    assert!(borner(un_de_trop.clone(), un_de_trop.len() as u64).len() <= TAILLE_MAX);
}

#[test]
fn la_lecture_du_diff_garde_les_premiers_octets_et_compte_le_reste() {
    let racine = racine("relecture-diff-borne");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let base = commiter(&depot, &[("a.txt", "a\n")]);
    let gros = "une ligne de texte assez longue pour que le diff pèse\n".repeat(40_000);
    let tete = commiter(&depot, &[("gros/g.txt", &gros)]);
    let bac = bac(&depot, &kraken, "borne", &tete).unwrap();
    let diff = || {
        let mut commande = geste(&bac, &["diff", "--no-color", "--no-ext-diff", "--no-textconv", &base, &tete, "--"]);
        commande.env("GIT_LITERAL_PATHSPECS", "1").args(["gros/".to_string()]);
        commande
    };
    let attendu = faire(diff()).unwrap();
    let (gardes, total) = faire_borne(diff(), TAILLE_MAX + 1).unwrap();
    assert_eq!(gardes.len(), TAILLE_MAX + 1, "la lecture en garde un de plus que la borne");
    assert_eq!(total, attendu.len() as u64, "le total compte aussi le reste, non gardé");
    assert_eq!(&gardes[..], &attendu.as_bytes()[..TAILLE_MAX + 1]);
    let _ = fs::remove_dir_all(&racine);
}

/// Commite ces fichiers (chemin, contenu) dans le dépôt, et rend le nouveau `HEAD`.
fn commiter(depot: &Path, fichiers: &[(&str, &str)]) -> String {
    for (chemin, contenu) in fichiers {
        ecrire(depot, chemin, contenu);
    }
    git(depot, &["add", "-A"]);
    git(depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "fichiers"]);
    git(depot, &["rev-parse", "HEAD"])
}

#[test]
fn le_diff_est_limite_aux_fichiers_critiques_sans_joker() {
    let racine = racine("relecture-diff");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let base = commiter(&depot, &[("src/a.txt", "a\n"), ("doc/b.txt", "b\n"), ("x[1].txt", "x\n"), ("x1.txt", "y\n")]);
    let fichiers = [("src/a.txt", "a2\n"), ("doc/b.txt", "b2\n"), ("x[1].txt", "x2\n"), ("x1.txt", "y2\n")];
    let tete = commiter(&depot, &[fichiers.as_slice(), &[("src/neuf.txt", "neuf\n")]].concat());
    // Les fichiers des tâches critiques : un dossier, et un chemin à crochets, pris tels quels et non comme un joker.
    let (bac_a, bac_b) = (bac(&depot, &kraken, "a", &tete).unwrap(), bac(&depot, &kraken, "b", &tete).unwrap());
    ecrire_le_diff(&bac_a, &base, &tete, Some(&["src/".to_string(), "x[1].txt".to_string()])).unwrap();
    let diff = fs::read_to_string(bac_a.join(DIFF)).unwrap().replace("\r\n", "\n");
    for dedans in [
        "diff --git a/src/a.txt b/src/a.txt",
        "+a2\n",
        "diff --git a/src/neuf.txt",
        "+neuf\n",
        "diff --git a/x[1].txt",
        "+x2\n",
    ] {
        assert!(diff.contains(dedans), "« {dedans} » : {diff}");
    }
    for dehors in ["doc/b.txt", "x1.txt", "+b2", "+y2"] {
        assert!(!diff.contains(dehors), "« {dehors} » ne se relit pas : {diff}");
    }
    // Sans `fichiers` (une tâche critique que rien ne borne), tout le diff de la base à la tête.
    ecrire_le_diff(&bac_b, &base, &tete, None).unwrap();
    let tout = fs::read_to_string(bac_b.join(DIFF)).unwrap();
    for dedans in ["src/a.txt", "doc/b.txt", "x[1].txt", "x1.txt", "src/neuf.txt"] {
        assert!(tout.contains(dedans), "« {dedans} » : {tout}");
    }
    // Un diff qui pèse plus de 1 Mo est coupé, une ligne le dit, et il garde les premières lignes.
    let gros = "une ligne de texte assez longue pour que le diff pèse\n".repeat(40_000);
    let lourd = commiter(&depot, &[("gros/g.txt", &gros), ("petit/p.txt", "p\n")]);
    let bac_c = bac(&depot, &kraken, "c", &lourd).unwrap();
    ecrire_le_diff(&bac_c, &tete, &lourd, Some(&["gros/".to_string()])).unwrap();
    let ecrit = fs::read_to_string(bac_c.join(DIFF)).unwrap();
    assert!(ecrit.len() <= TAILLE_MAX && ecrit.len() > TAILLE_MAX - 300, "{} octets", ecrit.len());
    assert!(ecrit.starts_with("diff --git a/gros/g.txt b/gros/g.txt\n"), "{}", &ecrit[..100]);
    assert!(ecrit.lines().last().unwrap().starts_with("[diff coupé par Lydite : "), "la dernière ligne le dit");
    assert!(!ecrit.contains("petit/p.txt"));
    // Un git qui ne dit pas le diff (une tête qui n'existe pas) est le refus 7009 ; une base inconnue aussi.
    let refus = ecrire_le_diff(&bac_c, &"0".repeat(40), &lourd, None).unwrap_err();
    assert_eq!(refus.code, Code::GitImpossible, "{refus}");
    // Le refus est le texte d'`echec` : la commande, son dossier, son statut, puis ce que git a dit.
    let mut meme =
        geste(&bac_c, &["diff", "--no-color", "--no-ext-diff", "--no-textconv", &"0".repeat(40), &lourd, "--"]);
    meme.env("GIT_LITERAL_PATHSPECS", "1");
    assert_eq!(refus.preuve, faire(meme).unwrap_err());
    let _ = fs::remove_dir_all(&racine);
}

/// Un bac neuf du dépôt sous `kraken`, posé sur le `HEAD` du dépôt : son chemin, et son départ.
fn bac_neuf(depot: &Path, kraken: &Path, id: &str) -> (PathBuf, String) {
    let depart = git(depot, &["rev-parse", "HEAD"]);
    (bac(depot, kraken, id, &depart).unwrap(), depart)
}

/// Des remarques justes, dont une bloquante : le texte que pose le relecteur de ces essais.
fn remarques_justes() -> String {
    texte(&[
        "remarques 2",
        "",
        "remarque 1",
        "fichier : sortie/a.txt",
        "ligne : 3",
        "bloquante : oui",
        "    Le test ne peut pas echouer. SECRET-DE-LA-RELECTURE",
        "    Ajouter une assertion.",
        "",
        "remarque 2",
        "fichier : sortie/a.txt",
        "bloquante : non",
        "    Un nom peu clair.",
        "",
        "rejoue",
        "    La preuve de la vague est verte.",
        "",
        "non rejoue",
        "    Le réseau n'est pas joué.",
    ])
}

/// Un fichier de remarques de la forme 2 sans remarque, ses deux blocs seuls.
const SANS_REMARQUE: &str = "remarques 2\n\nrejoue\n    La preuve de la vague est verte.\n\nnon rejoue\n    Rien.\n";

#[test]
fn une_remarque_se_dit_declaree_derriere_sa_barre_sans_controle_ni_cle() {
    let remarque = |fichier: &str, ligne, bloquante, texte: &str| Remarque {
        fichier: fichier.into(),
        ligne,
        bloquante,
        texte: texte.into(),
    };
    let bloquante = remarque("src/a.rs", Some(12), true, "Faux.\n\n  Corriger\u{1b}[2J.");
    assert_eq!(
        dite("main-7-1", 1, &bloquante),
        "remark 1 of main-7-1 (declared, blocking) · src/a.rs:12\n  | Faux.\n  | \n  |   Corriger\\u{1b}[2J."
    );
    let simple = remarque("a\u{202e}b.md", None, false, "Un mot.");
    assert_eq!(dite("main-7-1", 2, &simple), "remark 2 of main-7-1 (declared) · a\\u{202e}b.md\n  | Un mot.");
    // Une ligne en forme de clé ne se montre pas ; elle s'assemble ici, pour qu'aucune ne soit écrite dans le dépôt.
    let cle = ["ghp", &"a".repeat(36)].join("_");
    let montree = dite("main-7-1", 3, &remarque("a.rs", None, true, &format!("Une clé :\nlet jeton = \"{cle}\";")));
    assert!(!montree.contains(&cle), "{montree}");
    assert!(montree.contains("\n  | Une clé :\n  [line not shown: it has the shape of a key, "), "{montree}");
    // Un retour chariot seul s'écrit, la tabulation reste, et la ligne qui suit une ligne cachée se montre.
    let autre = remarque("a.rs", None, false, &format!("a\rb\tc\n{cle}\naprès"));
    assert_eq!(
        dite("main-7-1", 4, &autre),
        "remark 4 of main-7-1 (declared) · a.rs\n  | a\\rb\tc\n  [line not shown: it has the shape of a key, GitHub \
         token]\n  | après"
    );
    // Ni un séparateur de ligne d'Unicode ni un chemin en forme de clé ne passent.
    let piege = remarque(&cle, None, false, "a\u{2028}b\u{2029}c");
    assert_eq!(
        dite("main-7-1", 5, &piege),
        "remark 5 of main-7-1 (declared) · [path not shown: it has the shape of a key, GitHub token]\n  | \
         a\\u{2028}b\\u{2029}c"
    );
    let coupe = remarque("a\u{2028}b.rs", None, false, "Un mot.");
    assert_eq!(dite("main-7-1", 6, &coupe), "remark 6 of main-7-1 (declared) · a\\u{2028}b.rs\n  | Un mot.");
}

#[test]
fn le_juge_laisse_passer_une_butee_a_un_chemin_protege_du_profil_absent_du_depart() {
    let racine = racine("relecture-juge-butee");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let profil = Profil::faux(vec!["x".into()], Duration::from_secs(1));
    let (bac, depart) = bac_neuf(&depot, &kraken, "butee");
    ecrire(&bac, REMARQUES, &remarques_justes());
    ecrire(&bac, ".agents/skills", "");
    let mut droits = fs::metadata(bac.join(".agents/skills")).unwrap().permissions();
    droits.set_readonly(true);
    fs::set_permissions(bac.join(".agents/skills"), droits).unwrap();
    // Sans les chemins protégés du profil, la butée est un changement ; avec eux, le juge lit les remarques.
    let refus = juger(&bac, &depart, &[]).unwrap_err();
    assert!(refus.code == Code::BacTouche && refus.preuve.contains(r#"".agents/skills""#), "{refus}");
    assert_eq!(juger(&bac, &depart, profil.proteges()).map(|(remarques, _)| remarques.len()), Ok(2));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_juge_ne_prend_que_remarques_kraken_seul_ordinaire_et_lisible() {
    let racine = racine("relecture-juge");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    commiter(&depot, &[("suivi.txt", "1\n"), (".gitignore", "ignore/\n")]);
    let profil = Profil::faux(vec!["x".into()], Duration::from_secs(1));
    let juge = |bac: &Path, depart: &str| juger(bac, depart, profil.proteges());
    // Absent : 7014.
    let (bac_a, depart) = bac_neuf(&depot, &kraken, "absent");
    let refus = juge(&bac_a, &depart).unwrap_err();
    assert!(
        refus.code == Code::BacTouche && refus.preuve.contains("REMARQUES.lydite is not at the root of the sandbox"),
        "{refus}"
    );
    // Seul, avec le DIFF.lydite de Kraken ou sans lui, et un fichier que le dépôt ignore : il se lit, et ses octets
    // sont ceux du fichier.
    let (bac_b, depart) = bac_neuf(&depot, &kraken, "juste");
    ecrire(&bac_b, REMARQUES, &remarques_justes());
    ecrire(&bac_b, "ignore/x.o", "ignoré");
    let (remarques, brut) = juge(&bac_b, &depart).unwrap();
    assert_eq!((remarques.len(), brut), (2, remarques_justes()));
    ecrire(&bac_b, DIFF, "diff --git a/x b/x\n");
    assert_eq!(juge(&bac_b, &depart).map(|(r, _)| r.len()), Ok(2));
    // Un autre fichier de plus, suivi ou non : 7014, qui le cite, mais pas le DIFF.lydite.
    ecrire(&bac_b, "suivi.txt", "2\n");
    ecrire(&bac_b, "autre.txt", "x");
    let refus = juge(&bac_b, &depart).unwrap_err();
    assert_eq!(refus.code, Code::BacTouche, "{refus}");
    assert!(refus.preuve.ends_with(r#"besides REMARQUES.lydite: "autre.txt", "suivi.txt""#), "{refus}");
    // Un commit, même du seul fichier : 7014.
    let (bac_c, depart) = bac_neuf(&depot, &kraken, "commite");
    ecrire(&bac_c, REMARQUES, &remarques_justes());
    git(&bac_c, &["add", REMARQUES]);
    git(&bac_c, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "r"]);
    let refus = juge(&bac_c, &depart).unwrap_err();
    assert!(refus.code == Code::BacTouche && refus.preuve.contains("the hand committed in its sandbox"), "{refus}");
    // Un fichier qui ne se lit pas : 7015, après qu'il a passé le contrôle du bac.
    let (bac_d, depart) = bac_neuf(&depot, &kraken, "illisible");
    ecrire(&bac_d, REMARQUES, "pas des remarques\n");
    let refus = juge(&bac_d, &depart).unwrap_err();
    assert_eq!(refus.code, Code::RemarquesIllisibles, "{refus}");
    // La forme 1 se lit, mais le juge du relecteur exige la forme 2 : 7015, à la première ligne ; la forme 2 sans
    // l'un de ses blocs est refusée de même.
    for (nom, brut, bout) in [
        ("forme-1", "remarques 1\n", "line 1 « remarques 1 » : the reviewer writes form 2"),
        ("sans-non-rejoue", "remarques 2\n\nrejoue\n    a\n", "the file has no block `non rejoue`"),
    ] {
        assert!(lire_remarques(b"remarques 1\n").is_ok());
        let (bac_f, depart) = bac_neuf(&depot, &kraken, nom);
        ecrire(&bac_f, REMARQUES, brut);
        let refus = juge(&bac_f, &depart).unwrap_err();
        assert_eq!(refus.code, Code::RemarquesIllisibles, "{refus}");
        assert!(refus.preuve.contains(bout), "{refus}");
        if nom == "forme-1" {
            assert!(refus.correction.contains("The number on the first line is the form of the file"), "{refus}");
        }
    }
    // Un fichier `remarques 0` : le chiffre est la forme, pas un nombre de remarques.
    let (bac_z, depart) = bac_neuf(&depot, &kraken, "forme-zero");
    ecrire(&bac_z, REMARQUES, "remarques 0\n");
    let refus = juge(&bac_z, &depart).unwrap_err();
    assert_eq!(refus.code, Code::RemarquesIllisibles, "{refus}");
    assert!(refus.correction.contains("never a number of remarks"), "{refus}");
    // Un fichier que le dépôt ignore : 7014, bien qu'il soit seul et se lise.
    commiter(&depot, &[(".gitignore", "ignore/\nREMARQUES.lydite\n")]);
    let (bac_e, depart) = bac_neuf(&depot, &kraken, "ignore");
    ecrire(&bac_e, REMARQUES, &remarques_justes());
    let refus = juge(&bac_e, &depart).unwrap_err();
    let ignore = refus.preuve.contains("the target repository ignores REMARQUES.lydite");
    assert!(refus.code == Code::BacTouche && ignore, "{refus}");
    let _ = fs::remove_dir_all(&racine);
}

/// Le délai des fausses mains, et l'instant où ces essais lisent le fil, bien après eux.
const DELAI: Duration = Duration::from_secs(30);
const PLUS_TARD: &str = "2099-01-01T00:00:00.000Z";

/// Le plan des essais de vague : a, critique, écrit sous `sortie/` ; b, qui ne l'est pas, sous `autre/`. Elles ne
/// partagent rien : elles tournent ensemble.
const PLAN_DE_VAGUE: &str = "plan 1\nobjectif : Ecrire deux fichiers\npreuve : exit 0\n\n\
                             tache a\nfichiers : sortie/\ncritique : oui\n    Ecrire le fichier critique\n\n\
                             tache b\nfichiers : autre/\n    Ecrire l'autre fichier\n";

/// Le plan sans tâche critique : les mêmes tâches, a ne l'étant pas (son objectif garde son mot, que la fausse main
/// lit pour savoir sous quel dossier écrire).
fn plan_sans_critique() -> Plan {
    Plan::lire(PLAN_DE_VAGUE.replace("critique : oui\n", "").as_bytes()).unwrap()
}

/// Un essai : un dépôt visé jetable, un dossier de Kraken que le premier geste crée, et le faux relecteur, qui est
/// aussi la main des tâches et celle de la correction, avec son dossier.
struct Essai {
    racine: PathBuf,
    depot: PathBuf,
    kraken: PathBuf,
    faux: PathBuf,
    profil: Profil,
}

impl Essai {
    fn nouveau(nom: &str) -> Essai {
        let racine = racine(nom);
        let depot = depot(&racine);
        let faux = racine.join("relecteur");
        let profil = Profil::faux(faux_relecteur(&faux), DELAI);
        Essai { kraken: racine.join("lydite"), racine, depot, faux, profil }
    }

    /// Les remarques que le faux relecteur écrit à sa tentative `n`.
    fn remarques(&self, n: usize, texte: &str) {
        fs::write(self.faux.join(format!("remarques-{n}.lydite")), texte).unwrap();
    }

    /// Les remarques que le second relecteur, celui de la tête de la correction, écrit à sa tentative `n`.
    fn secondes(&self, n: usize, texte: &str) {
        fs::write(self.faux.join(format!("seconde-remarques-{n}.lydite")), texte).unwrap();
    }

    /// Pose une marque dans le dossier du faux relecteur : `toucher-1`, `hors-fichiers`, `ne-rien-faire`.
    fn marque(&self, nom: &str) {
        fs::write(self.faux.join(nom), "").unwrap();
    }

    /// Ce que le faux relecteur a gardé dans son dossier, en fins de ligne `\n` ; `None` s'il n'a rien gardé.
    fn garde(&self, nom: &str) -> Option<String> {
        let octets = fs::read(self.faux.join(nom)).ok()?;
        Some(String::from_utf8_lossy(&octets).replace("\r\n", "\n"))
    }

    /// Le `HEAD` du dépôt visé.
    fn base(&self) -> String {
        git(&self.depot, &["rev-parse", "HEAD"])
    }

    /// La vague de ce plan comme `lancer` la mène, sa relecture comprise : avec ce `gh`, sa forge aussi, sur un
    /// distant nu (`distant_nu`) ; la CI se lit toutes les 10 ms, une minute au plus. Rend le code de sortie.
    fn mener(&self, plan: &Plan, gh: Option<&Path>) -> ExitCode {
        let programme: OsString = gh.map_or_else(|| "gh-absent".into(), |gh| gh.as_os_str().to_os_string());
        let lieu = Lieu {
            profil: &self.profil,
            depot: &self.depot,
            dossier: &self.kraken,
            gh: &programme,
            personnel: Some(&self.racine),
            ci: (Duration::from_millis(10), Duration::from_secs(60)),
        };
        let issue = match gh {
            None => {
                let base = base_du_depot(&self.depot).unwrap();
                mener_sur(&lieu, plan, &base, Liens::default(), None, Origine::Plan)
            }
            Some(_) => {
                let proposition = publication::avant_la_vague(&programme, &self.kraken, &self.depot, "main").unwrap();
                mener_sur(&lieu, plan, &proposition.base, Liens::default(), Some(&proposition), Origine::Plan)
            }
        };
        issue.unwrap()
    }

    /// Le fil, qui se lit sans écart.
    fn fil(&self) -> Vec<Evenement> {
        let Lecture { notes, ecarts } = crate::branchements::dossier::lire(&self.kraken).unwrap();
        assert!(ecarts.is_empty(), "{ecarts:?}");
        notes.into_iter().map(|note| note.evenement).collect()
    }

    /// Ce que le faux `gh` a reçu, un appel par ligne.
    fn appels_de_gh(&self) -> Vec<String> {
        let appels = fs::read_to_string(self.racine.join("gh").join("appels.txt")).unwrap_or_default();
        appels.lines().map(|ligne| ligne.replace('"', "").trim().to_string()).collect()
    }

    /// Le corps de la PR que le faux `gh` a reçu, en fins de ligne `\n`.
    fn corps(&self) -> String {
        fs::read_to_string(self.racine.join("gh").join("corps.txt")).unwrap().replace("\r\n", "\n")
    }

    /// La tête que le distant nu garde pour la branche `branche`, `None` s'il ne la connaît pas.
    fn distante(&self, branche: &str) -> Option<String> {
        let nu = self.racine.join("distant.git");
        let lue = std::process::Command::new("git")
            .current_dir(&nu)
            .args(["rev-parse", "--verify", "-q", &format!("refs/heads/{branche}")])
            .output()
            .unwrap();
        lue.status.success().then(|| String::from_utf8_lossy(&lue.stdout).trim().to_string())
    }

    /// Les noms de ce que contient `bacs`, triés.
    fn bacs(&self) -> Vec<String> {
        let Ok(bacs) = fs::read_dir(self.kraken.join("bacs")) else { return Vec::new() };
        let mut noms: Vec<String> = bacs.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        noms.sort();
        noms
    }
}

/// Les ids des vagues que le fil ouvre, dans l'ordre.
fn ouvertes(fil: &[Evenement]) -> Vec<String> {
    let ouverte = |evenement: &Evenement| match evenement {
        Evenement::Vague { vague, .. } => Some(vague.clone()),
        _ => None,
    };
    fil.iter().filter_map(ouverte).collect()
}

/// La tête que la dernière fusion de la vague `vague` a notée.
fn tete_de(fil: &[Evenement], vague: &str) -> String {
    let fusion = |evenement: &Evenement| match evenement {
        Evenement::Fusion { vague: v, sha, .. } if v == vague => Some(sha.clone()),
        _ => None,
    };
    fil.iter().rev().find_map(fusion).unwrap_or_else(|| panic!("la vague {vague} n'a aucune fusion"))
}

/// Les refus de la forge que le fil note sur la vague `vague`, par leur code.
fn refus_de_forge(fil: &[Evenement], vague: &str) -> Vec<(u16, String)> {
    let refus = |evenement: &Evenement| match evenement {
        Evenement::RefusForge { vague: v, code, preuve, .. } if v == vague => Some((*code, preuve.clone())),
        _ => None,
    };
    fil.iter().filter_map(refus).collect()
}

/// Les fins de la main 1 de la vague `vague` : la couleur et le texte de chacune.
fn fins_de(fil: &[Evenement], vague: &str) -> Vec<(Couleur, String)> {
    let fin = |evenement: &Evenement| match evenement {
        Evenement::Fin { vague: v, main: 1, couleur, texte, .. } if v == vague => Some((*couleur, texte.clone())),
        _ => None,
    };
    fil.iter().filter_map(fin).collect()
}

/// Aucun de ces dossiers d'essai ne demeure dans le dossier temporaire du système : un test qui ouvre plusieurs
/// essais sous le même nom (`let essai = …`) efface chacun avant que le suivant ne le masque.
fn rien_ne_demeure(racines: &[PathBuf]) {
    let restes: Vec<&PathBuf> = racines.iter().filter(|racine| racine.exists()).collect();
    assert!(restes.is_empty(), "des essais ont laissé leur dossier derrière eux : {restes:?}");
}

#[test]
fn sans_tache_critique_assemblee_il_n_y_a_pas_de_relecture() {
    // Un plan sans tâche critique : aucun relecteur ne part.
    let essai = Essai::nouveau("relecture-aucune");
    let mut racines = vec![essai.racine.clone()];
    assert_eq!(essai.mener(&plan_sans_critique(), None), ExitCode::SUCCESS);
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    let fil = essai.fil();
    assert_eq!(ouvertes(&fil).len(), 1, "la seule vague du plan");
    assert!(!fil.iter().any(|e| matches!(e, Evenement::Relecture { .. } | Evenement::Correction { .. })));
    let _ = fs::remove_dir_all(&essai.racine);
    // Une tâche critique qui n'est pas assemblée (sa preuve est rouge, elle est classée) n'est pas relue non plus.
    let essai = Essai::nouveau("relecture-critique-dehors");
    racines.push(essai.racine.clone());
    let plan = "plan 1\nobjectif : o\npreuve : exit 0\n\ntache a\npreuve : exit 1\ncritique : oui\n    Ecrire a\n\n\
                tache b\n    Ecrire b\n";
    assert_eq!(essai.mener(&Plan::lire(plan.as_bytes()).unwrap(), None), ExitCode::FAILURE);
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    assert_eq!(ouvertes(&essai.fil()).len(), 1);
    let _ = fs::remove_dir_all(&essai.racine);
    // Des copies n'ont ni tête ni tâche critique.
    let essai = Essai::nouveau("relecture-copies");
    racines.push(essai.racine.clone());
    let copies = Plan::copies("Ecrire", Some("exit 0"), 2);
    assert_eq!(essai.mener(&copies, None), ExitCode::SUCCESS);
    assert!(essai.garde("relecture-1").is_none());
    let _ = fs::remove_dir_all(&essai.racine);
    rien_ne_demeure(&racines);
}

/// Fixe le plafond et la réserve de cet essai, en dollars. Une main nue ne rend pas de compte : chacune vaut sa part,
/// les 20 $ du défaut.
fn fixer_le_plafond(essai: &Essai, plafond: u64, reserve: u64) {
    let seuil = crate::conduite::seuil::Seuil { plafond: plafond * 1_000_000, reserve: reserve * 1_000_000 };
    crate::conduite::seuil::fixer(&essai.kraken, &essai.profil, "faux", seuil, false).unwrap();
}

/// Le plan d'une seule tâche, critique.
fn plan_d_une_critique() -> Plan {
    Plan::lire(PLAN_DE_VAGUE.split("tache b").next().unwrap().as_bytes()).unwrap()
}

#[test]
fn au_plafond_le_relecteur_part_sur_la_reserve_et_la_pr_s_ouvre_avec_ce_qui_est_pris() {
    let essai = Essai::nouveau("relecture-seuil-reserve");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, SANS_REMARQUE);
    // 20 $ pour les tâches : a part, b attend, puis est refusée. La réserve paie la relecture de a.
    fixer_le_plafond(&essai, 40, 20);
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE, "le plan n'est pas fait en entier");
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague, puis le relecteur : {ouvertes:?}") };
    // `a` est critique, et n'est pas encore relue quand `b` est refusée : le conseil le sait.
    let regarder = "but look yourself at each critical one that was not reviewed";
    let refusee = |e: &Evenement| match e {
        Evenement::Refus { vague, main: 2, code: 7027, correction, .. } => vague == v && correction.contains(regarder),
        _ => false,
    };
    assert!(fil.iter().any(refusee), "{fil:?}");
    assert!(fil.iter().any(|e| matches!(e, Evenement::Relecture { vague, bloquantes: 0, .. } if vague == r)));
    // La PR porte la tête relue, dit la tâche refusée par sa règle, et ne dit aucune somme.
    assert_eq!(essai.distante(&format!("lydite/vague-{v}")), Some(tete_de(&fil, v)));
    let corps = essai.corps();
    assert!(corps.contains("b: refused (7027): ") && !corps.contains("$20"), "{corps}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn la_reserve_ne_paie_pas_la_relance_du_relecteur_et_rien_n_est_pousse() {
    let essai = Essai::nouveau("relecture-seuil-relance");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    // Aucune remarque à sa première tentative : elle est rouge. Sur un compte qui repartirait de zéro, la seconde, qui
    // les rend, aurait de la place.
    essai.remarques(2, SANS_REMARQUE);
    fixer_le_plafond(&essai, 40, 20);
    assert_eq!(essai.mener(&plan_d_une_critique(), Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let v = &ouvertes(&fil)[0];
    let refus = refus_de_forge(&fil, v);
    let [(7016, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains("refused (7027)"), "{preuve}");
    assert!(essai.garde("relecture-2").is_none(), "le relecteur n'est pas reparti");
    assert_eq!(essai.distante(&format!("lydite/vague-{v}")), None);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn deux_parts_de_reserve_paient_aussi_la_relance_du_relecteur() {
    let essai = Essai::nouveau("relecture-seuil-deux-parts");
    essai.remarques(2, SANS_REMARQUE);
    fixer_le_plafond(&essai, 60, 40);
    assert_eq!(essai.mener(&plan_d_une_critique(), None), ExitCode::SUCCESS);
    assert!(essai.garde("relecture-2").is_some(), "le relecteur est reparti");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_correction_sans_place_ne_part_pas_et_le_travail_reste_sur_la_branche() {
    let essai = Essai::nouveau("relecture-seuil-correction");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    // La tâche et sa relecture ont pris 40 $. Il y en a 79 en tout, dont 20 de réserve : une correction n'y tient plus,
    // à un dollar près, alors qu'elle partirait sur un compte qui repart de zéro.
    fixer_le_plafond(&essai, 79, 20);
    assert_eq!(essai.mener(&plan_d_une_critique(), Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let v = &ouvertes(&fil)[0];
    let refus = refus_de_forge(&fil, v);
    let [(7017, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains("refused (7027)"), "{preuve}");
    assert!(essai.garde("consigne-correction.txt").is_none(), "la correction n'est pas partie");
    let branche = format!("lydite/vague-{v}");
    assert_eq!((essai.distante(&branche), git(&essai.depot, &["rev-parse", &branche])), (None, tete_de(&fil, v)));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn la_seconde_relecture_part_sur_la_reserve_et_sa_relance_n_y_tient_pas() {
    // 20 $ chacune : la tâche, la relecture, la correction (60 $, juste), la seconde relecture (80 $, juste).
    let essai = Essai::nouveau("relecture-seuil-seconde");
    let mut racines = vec![essai.racine.clone()];
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    fixer_le_plafond(&essai, 80, 20);
    assert_eq!(essai.mener(&plan_d_une_critique(), None), ExitCode::SUCCESS);
    let relectures = |essai: &Essai| essai.fil().iter().filter(|e| matches!(e, Evenement::Relecture { .. })).count();
    assert_eq!(relectures(&essai), 2);
    let _ = fs::remove_dir_all(&essai.racine);
    // Rouge à sa première tentative, la seconde relecture n'a pas de quoi repartir : elle est laissée de côté.
    let essai = Essai::nouveau("relecture-seuil-seconde-rouge");
    racines.push(essai.racine.clone());
    essai.remarques(1, &remarques_justes());
    essai.secondes(2, SANS_REMARQUE);
    fixer_le_plafond(&essai, 80, 20);
    assert_eq!(essai.mener(&plan_d_une_critique(), None), ExitCode::SUCCESS, "la correction part sans elle");
    assert!(essai.garde("seconde-relecture-1").is_some() && essai.garde("seconde-relecture-2").is_none());
    assert_eq!(relectures(&essai), 1);
    let _ = fs::remove_dir_all(&essai.racine);
    rien_ne_demeure(&racines);
}

#[test]
fn seules_les_taches_critiques_assemblees_se_relisent() {
    // a et c sont critiques ; c est classée (sa preuve est rouge) et reste dehors : la consigne, le diff et la
    // correction ne parlent que de a.
    let essai = Essai::nouveau("relecture-assemblees");
    essai.remarques(1, SANS_REMARQUE);
    let plan = "plan 1\nobjectif : Ecrire trois fichiers\npreuve : exit 0\n\n\
                tache a\nfichiers : sortie/\ncritique : oui\n    Ecrire a, critique\n\n\
                tache b\nfichiers : autre/\n    Ecrire b\n\n\
                tache c\nfichiers : doc/\npreuve : exit 1\ncritique : oui\n    Ecrire c, critique\n";
    assert_eq!(essai.mener(&Plan::lire(plan.as_bytes()).unwrap(), None), ExitCode::FAILURE, "c est classée");
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague et le relecteur : {ouvertes:?}") };
    let consigne = essai.garde("consigne-relecteur-1.txt").unwrap();
    assert!(consigne.contains("- tâche a, fichiers : sortie/\n    Ecrire a, critique\n"), "{consigne}");
    assert!(!consigne.contains("tâche c") && !consigne.contains("doc/") && !consigne.contains("tâche b"), "{consigne}");
    for fixe in ["IMPOSSIBLE: <reason>", "Change only the files of your task"] {
        assert!(!consigne.contains(fixe), "« {fixe} » : {consigne}");
    }
    let diff = essai.garde("diff-1.txt").unwrap();
    assert!(diff.contains(&format!("sortie/main-{v}-1.txt")) && !diff.contains("autre/"), "{diff}");
    // Relue sans remarque : prise, sans correction.
    assert!(fil.iter().any(
        |e| matches!(e, Evenement::Relecture { vague, relue, n: 0, bloquantes: 0, .. } if vague == r && relue == v)
    ));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_relecture_sans_bloquante_laisse_la_forge_pousser_la_tete_de_la_vague() {
    let essai = Essai::nouveau("relecture-sans-bloquante");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    let brut = texte(&[
        "remarques 2",
        "",
        "remarque 1",
        "fichier : sortie/a.txt",
        "bloquante : non",
        "    Un nom peu clair. SECRET-DE-LA-RELECTURE",
        "",
        "rejoue",
        "    La preuve de la vague est verte.",
        "",
        "non rejoue",
        "    Le réseau n'est pas joué.",
        "    Windows n'est pas joué.",
    ]);
    essai.remarques(1, &brut);
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::SUCCESS);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague, puis le relecteur : {ouvertes:?}") };
    // La relecture est notée au fil de la vague relue, avec ses nombres et son texte ; aucune correction ne part.
    let notee = fil.iter().find_map(|evenement| match evenement {
        Evenement::Relecture { vague, relue, n, bloquantes, remarques } => {
            Some((vague.clone(), relue.clone(), *n, *bloquantes, remarques.clone()))
        }
        _ => None,
    });
    assert_eq!(notee, Some((r.clone(), v.clone(), 1, 0, brut)));
    assert!(!fil.iter().any(|evenement| matches!(evenement, Evenement::Correction { .. })));
    assert_eq!(fins_de(&fil, r).iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Vert]);
    // La forge a poussé la tête de la vague : la branche locale, la distante et la dernière fusion s'accordent.
    let (t, branche) = (tete_de(&fil, v), format!("lydite/vague-{v}"));
    assert_eq!(git(&essai.depot, &["rev-parse", &branche]), t);
    assert_eq!(essai.distante(&branche), Some(t.clone()));
    // Le verdict suit aussitôt la relecture : la tête relue, et le lancement du relecteur (null pour une main nue).
    let rang = fil.iter().position(|e| matches!(e, Evenement::Relecture { .. })).unwrap();
    let lancement = fil.iter().rev().find_map(|e| match e {
        Evenement::Lancement { vague, profil, empreinte, modele, .. } if vague == r => {
            Some((profil.clone(), empreinte.clone(), modele.clone()))
        }
        _ => None,
    });
    let (profil, empreinte, modele) = match lancement {
        Some((profil, empreinte, modele)) => (Some(profil), Some(empreinte), Some(modele)),
        None => (None, None, None),
    };
    let verdict =
        Evenement::VerdictRelecture { vague: r.clone(), relue: v.clone(), sha: t.clone(), profil, empreinte, modele };
    assert_eq!(fil.get(rang + 1), Some(&verdict), "{fil:?}");
    // Son corps dit la relecture en nombres, jamais en texte.
    let sceaux = crate::branchements::dossier::lire_sceaux(&essai.kraken);
    let (octets, empreinte) = (sceaux[0].octets, &sceaux[0].empreinte);
    let attendu = format!(
        "Receipt\n- Cost: unknown\n- Tokens: unknown\n- 3 hands, 0 retries, 0 set aside\n\
         - Effort: hand: Claude Code's default; reviewer: Claude Code's default\n\
         - Thread sealed at {octets} bytes: sha256 {empreinte}.\n\
         - Proof settings changed: none\n\n\
         Ecrire deux fichiers\n\nProof: exit 0 → green\n\na: Ecrire le fichier critique\nb: Ecrire \
         l'autre fichier\n\nReview: 1 remark, 0 blocking.\nReviewed and replayed on commit {t}.\n\
         Not replayed (from the review):\n- `Le réseau n'est pas joué.`\n- `Windows n'est pas joué.`\n\n\
         Review scope: the changes in the files of 1 of 2 merged tasks.\n"
    );
    assert_eq!(essai.corps(), attendu);
    // Le relecteur a reçu sa consigne : l'objectif, la tâche critique seule avec ses fichiers, la preuve prêtée.
    let consigne = essai.garde("consigne-relecteur-1.txt").unwrap();
    assert!(consigne.contains("Objectif de la vague : Ecrire deux fichiers\n"), "{consigne}");
    assert!(consigne.contains("- tâche a, fichiers : sortie/\n    Ecrire le fichier critique\n"), "{consigne}");
    assert!(!consigne.contains("autre/") && !consigne.contains("l'autre fichier"), "{consigne}");
    assert!(consigne.contains("lydite remarques REMARQUES.lydite"), "{consigne}");
    // Son bac portait le diff du seul travail critique, et le dossier de l'exécutable de Kraken tête son PATH.
    let diff = essai.garde("diff-1.txt").expect("le relecteur a vu DIFF.lydite");
    assert!(diff.contains(&format!("diff --git a/sortie/main-{v}-1.txt b/sortie/main-{v}-1.txt")), "{diff}");
    assert!(!diff.contains("autre/"), "le travail de b n'est pas critique : {diff}");
    let preuve = essai.garde("preuve-1.txt").expect("le relecteur a vu PREUVE.lydite");
    let entete = format!("Proof command: exit 0\nReplayed green by Lydite on commit: {t}\n");
    assert!(preuve.starts_with(&entete), "{preuve}");
    assert!(consigne.contains("PREUVE.lydite holds the proof that Lydite replayed on this commit: judge the work"));
    let exe = env::current_exe().unwrap();
    let (separateur, ancien) = (if cfg!(windows) { ';' } else { ':' }, env::var("PATH").unwrap());
    let attendu = format!("{}{separateur}{ancien}", exe.parent().unwrap().display());
    assert_eq!(path_garde(&essai.faux.join("path-relecteur-1.txt")), attendu);
    // Rien de la relecture ne reste : son bac et sa branche sont retirés, et le dépôt visé n'a rien vu.
    assert!(!essai.bacs().iter().any(|nom| nom.starts_with(&format!("main-{r}"))), "{:?}", essai.bacs());
    assert_eq!(git(&essai.depot, &["branch", "--list", &format!("lydite/main-{r}-1")]), "");
    assert_eq!(git(&essai.depot, &["status", "--porcelain", "--untracked-files=all"]), "");
    // La PR est partie de la tête de la vague : `lydite etat` dit la relecture, sa PR verte, et sort en 0.
    let dit = rendu(&etat(&fil), PLUS_TARD);
    // Les lignes de reçu (coût, jetons, effort) ont leurs propres essais : ici, le reste du texte.
    let recu =
        |ligne: &&str| ligne.starts_with("Cost: ") || ligne.starts_with("Tokens: ") || ligne.starts_with("Effort: ");
    let dit = dit.lines().filter(|ligne| !recu(ligne)).collect::<Vec<_>>().join("\n");
    assert!(dit.contains("Review: 1 remarks, 0 blocking"), "{dit}");
    assert!(dit.ends_with(&format!("PR 12 · {PR} · CI green (observed)")), "{dit}");
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[cfg(unix)]
#[test]
fn un_relecteur_qui_laisse_une_butee_a_un_chemin_protege_absent_du_depot_est_pris_et_son_bac_retire() {
    // Le faux relecteur écrit ses remarques, puis laisse `.agents/skills` vide en lecture seule dans un dépôt qui n'a
    // pas `.agents/` : son juge (`juger`, dans `Relecture::relecteur`) lit ses remarques malgré elle, et le retrait
    // (`retirer_le_bac`, dans `Relecture::mener`) l'efface avec le bac. Seuls les chemins protégés du profil de la
    // vague, que `Relecture` passe aux deux, les y font passer.
    let essai = Essai::nouveau("relecture-butee-protegee");
    assert!(!essai.depot.join(".agents").exists());
    essai.remarques(1, SANS_REMARQUE);
    essai.marque("butee");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, None), ExitCode::SUCCESS);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [_, r] = &ouvertes[..] else { panic!("la vague, puis le relecteur : {ouvertes:?}") };
    // Le juge a pris les remarques à la première tentative : aucune relance, une fin verte.
    assert!(essai.garde("relecture-2").is_none(), "le relecteur n'a pas été relancé");
    assert_eq!(fins_de(&fil, r).iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Vert]);
    assert!(fil.iter().any(|e| matches!(e, Evenement::Relecture { vague, n: 0, bloquantes: 0, .. } if vague == r)));
    // Son bac et sa branche sont retirés, la butée comprise.
    assert!(!essai.bacs().iter().any(|nom| nom.starts_with(&format!("main-{r}"))), "{:?}", essai.bacs());
    assert_eq!(git(&essai.depot, &["branch", "--list", &format!("lydite/main-{r}-1")]), "");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_lecon_ecrite_par_une_main_n_atteint_ni_le_relecteur_ni_la_correction() {
    // Les leçons se lisent au commit de base de la vague : une leçon fausse (6031 si elle était lue) qui arrive à la
    // tête de la vague, ici par une `Menee` faite à la main (une main ne change jamais une leçon), n'est lue ni par le
    // relecteur ni par la correction, qui reçoivent celles de la base, sans aucune.
    let essai = Essai::nouveau("relecture-lecon-de-main");
    essai.remarques(1, &remarques_justes());
    fs::create_dir_all(&essai.kraken).unwrap();
    let base = essai.base();
    let tete =
        commiter(&essai.depot, &[("sortie/a.txt", "a\nb\nc\n"), (".agents/skills/ecrite/SKILL.md", "pas une lecon\n")]);
    let pris = || Ok(Pris { sortie: String::new(), prouve: true });
    let id = crate::coeur::fil::lot();
    let issues = vec![(format!("main-{id}-1"), pris()), (format!("main-{id}-2"), pris())];
    let menee = Menee {
        id,
        branche: None,
        tete: Some(tete.clone()),
        arretee: false,
        cle_refusee: None,
        issues,
        lecons: Vec::new(),
    };
    let Relue::Prise(Prise { n: 2, bloquantes: 1, correction: Some(correction), .. }) =
        relire_sous(&essai, &menee, &base, Origine::Plan)
    else {
        panic!("la relecture et la correction n'ont pas lu la leçon fausse")
    };
    // La leçon est bien dans la tête de la vague, puis dans celle de la correction, qui part de la tête.
    let t2 = correction.tete.expect("la tête de la correction");
    assert_ne!(t2, tete);
    for tete in [&tete, &t2] {
        let arbre = git(&essai.depot, &["ls-tree", "-r", "--name-only", tete]);
        assert!(arbre.contains(".agents/skills/ecrite/SKILL.md"), "{arbre}");
    }
    // Ni l'un ni l'autre n'a reçu la moindre leçon, ni la fausse : rien du fil n'est un refus 6031.
    // On cherche le code dans les notes qui en portent un (refus, refus de forge, fin de tentative), non dans tout
    // le texte du fil, où une empreinte ou un id peut porter ces chiffres par hasard.
    let fil = essai.fil();
    let chaine = Code::LeconMalFormee.to_string();
    let porte_6031 = |evenement: &Evenement| match evenement {
        Evenement::Refus { code, preuve, .. } | Evenement::RefusForge { code, preuve, .. } => {
            *code == 6031 || preuve.contains(&chaine)
        }
        Evenement::Fin { texte, .. } => texte.starts_with("6031 ") || texte.contains(&chaine),
        _ => false,
    };
    let lues: Vec<&Evenement> = fil.iter().filter(|evenement| porte_6031(evenement)).collect();
    assert!(lues.is_empty(), "la leçon fausse a été lue : {lues:?}");
    let consigne = essai.garde("consigne-relecteur-1.txt").expect("la consigne du relecteur");
    assert!(!consigne.contains("ecrite") && !consigne.contains("The lessons of this repository"), "{consigne}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_main_qui_change_une_lecon_est_rouge_en_7018_et_sa_lecon_n_atteint_pas_la_vague() {
    // Le refus au gel est montré dans `assemblage/tests.rs`.
    // Le profil de l'essai n'a pas de `proteges` : `.agents/skills/` est protégé quand même.
    let essai = Essai::nouveau("relecture-lecon-protegee");
    essai.marque("ecrire-lecon");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, None), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, ..] = &ouvertes[..] else { panic!("la vague : {ouvertes:?}") };
    // La tentative de la tâche critique est rouge, et dit le refus 7018 et la leçon changée.
    let fins = fins_de(&fil, v);
    let rouge_en_7018 = |(couleur, texte): &(Couleur, String)| {
        let debut = texte.starts_with("7018 vague.chemin_protege : ");
        *couleur == Couleur::Rouge && debut && texte.contains(".agents/skills/ecrite/SKILL.md")
    };
    assert!(fins.iter().any(rouge_en_7018), "{fins:?}");
    // Rien de la leçon n'est fusionné.
    let arbre = git(&essai.depot, &["ls-tree", "-r", "--name-only", &tete_de(&fil, v)]);
    assert!(!arbre.contains(".agents/skills"), "{arbre}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn des_remarques_bloquantes_valent_une_correction_poussee_de_t2() {
    let essai = Essai::nouveau("relecture-corrigee");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    let base = essai.base();
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::SUCCESS);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r, c, s] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {ouvertes:?}")
    };
    // Le direct a dit chaque étape : la vague de deux tâches, sa relecture, sa correction, puis la publication.
    let vague = "plan base_proof, plan hands, plan merge, plan hands, plan merge, plan hands, preparing, ";
    let relecture = "review preparing, review hands, preparing, ";
    let correction = "correction base_proof, correction hands, correction merge, correction hands, preparing, ";
    let attendues = format!("preparing, {vague}{relecture}{correction}{relecture}publishing, ci, publishing");
    assert_eq!(direct::etapes(&essai.kraken).join(", "), attendues);
    // Et le fichier le dit pendant que la CI se lit : le faux `gh` l'a lu à chaque liste de runs.
    let lus = fs::read_to_string(essai.racine.join("gh").join("direct-ci.txt")).unwrap();
    assert!(!lus.is_empty() && lus.lines().all(|lu| lu.contains(r#""step":"ci""#)), "{lus}");
    // La relecture a rendu deux remarques, dont une bloquante, et la correction est liée à la vague relue, avant
    // tout départ de sa tâche.
    assert!(fil.iter().any(
        |e| matches!(e, Evenement::Relecture { vague, relue, n: 2, bloquantes: 1, .. } if vague == r && relue == v)
    ));
    let rang = |cherche: &dyn Fn(&Evenement) -> bool| fil.iter().position(cherche).unwrap();
    let assemblage = rang(&|e| matches!(e, Evenement::Assemblage { vague, .. } if vague == c));
    let lien = rang(&|e| *e == Evenement::Correction { vague: c.clone(), corrige: v.clone() });
    let tache = rang(&|e| matches!(e, Evenement::Tache { vague, .. } if vague == c));
    assert!(assemblage < lien && lien < tache, "{assemblage} {lien} {tache}");
    // La correction part de `t`, la tête de la vague, et la branche de la vague avance à `t2`, que la forge pousse.
    let (t, t2, branche) = (tete_de(&fil, v), tete_de(&fil, c), format!("lydite/vague-{v}"));
    assert_ne!(t, t2);
    assert!(fil.iter().any(|e| matches!(e, Evenement::Assemblage { vague, base, .. } if vague == c && *base == t)));
    assert_eq!(git(&essai.depot, &["rev-parse", &branche]), t2);
    assert_eq!(essai.distante(&branche), Some(t2.clone()));
    git(&essai.depot, &["merge-base", "--is-ancestor", &t, &t2]);
    let arbre = git(&essai.depot, &["ls-tree", "-r", "--name-only", &t2]);
    assert_eq!(arbre, format!("autre/main-{v}-2.txt\nsortie/correction.txt\nsortie/main-{v}-1.txt"));
    // L'objectif de la correction : la règle fixe, puis la seule remarque bloquante, sa ligne et son texte.
    let consigne = essai.garde("consigne-correction.txt").unwrap();
    let objectif = "Corrige au plus petit les remarques bloquantes de la relecture, et rien d'autre\n\
                    sortie/a.txt, ligne 3 : Le test ne peut pas echouer. SECRET-DE-LA-RELECTURE\n    Ajouter une \
                    assertion.\n\
                    Réponds à chaque remarque bloquante : dans ton dernier message, nomme chacune par son \
                    fichier et sa ligne, avec le changement qui y répond, ou dis pourquoi tes fichiers ne le \
                    permettent pas.";
    let (socle, consigne) = consigne.split_once("\n\n").unwrap();
    let debut_du_socle = "A refusal from the wall or from your profile is not worked around another way.\n";
    assert!(socle.starts_with(debut_du_socle), "{socle}");
    assert!(consigne.starts_with(objectif), "{consigne}");
    assert!(!consigne.contains("Un nom peu clair"), "une remarque à noter n'est pas à corriger : {consigne}");
    // Le second relecteur a relu `t2` : sa relecture est notée sur la vague relue, puis son verdict, sur `t2`, du
    // lancement de sa main ; aucune seconde correction ne part.
    let relectures: Vec<(String, String, usize, usize)> = fil
        .iter()
        .filter_map(|e| match e {
            Evenement::Relecture { vague, relue, n, bloquantes, .. } => {
                Some((vague.clone(), relue.clone(), *n, *bloquantes))
            }
            _ => None,
        })
        .collect();
    assert_eq!(relectures, [(r.clone(), v.clone(), 2, 1), (s.clone(), v.clone(), 0, 0)]);
    let verdicts: Vec<(String, String, String)> = fil
        .iter()
        .filter_map(|e| match e {
            Evenement::VerdictRelecture { vague, relue, sha, .. } => Some((vague.clone(), relue.clone(), sha.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(verdicts, [(r.clone(), v.clone(), t.clone()), (s.clone(), v.clone(), t2.clone())]);
    assert_eq!(fil.iter().filter(|e| matches!(e, Evenement::Correction { .. })).count(), 1, "une seule correction");
    let relit = |e: &Evenement| matches!(e, Evenement::Relecteur { vague, relue } if vague == s && relue == v);
    assert!(fil.iter().any(relit), "le second relecteur relit la vague du plan : {fil:?}");
    assert_eq!(fins_de(&fil, s).iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Vert]);
    // Le texte des remarques n'est ni dans le corps de la PR, ni dans un commit poussé : il n'y reste que les nombres.
    // La dernière relecture est la seconde : la PR dit la tête qu'elle a relue, et ses lignes non rejouées.
    let corps = essai.corps();
    let ligne = format!(
        "Review: 2 remarks, 1 blocking, corrected. Second review: 0 remarks, 0 blocking.\nReviewed and replayed on \
         commit {t2}.\nNot replayed (from the review):\n- `Rien.`\n\n\
         Review scope: the changes in the files of 1 of 2 merged tasks.\n"
    );
    assert!(corps.ends_with(&format!("\n\n{ligne}")), "{corps}");
    let messages = git(&essai.depot, &["log", "--format=%B", &format!("{base}..{t2}")]);
    for (ou, texte) in [("le corps", corps.as_str()), ("l'histoire", messages.as_str())] {
        assert!(!texte.contains("SECRET-DE-LA-RELECTURE") && !texte.contains("Le test ne peut pas"), "{ou} : {texte}");
    }
    // `git grep` sort en 1 quand rien ne correspond : aucun fichier de la tête poussée ne porte le texte.
    let grep = std::process::Command::new("git").current_dir(&essai.depot).args(["grep", "-q", "SECRET", &t2]).status();
    assert_eq!(grep.unwrap().code(), Some(1), "l'arbre poussé ne porte pas le texte des remarques");
    // Tout est rangé : les bacs de la vague, des deux relecteurs et de la correction, leurs branches, le worktree de
    // la vague et celui de la correction. La branche de la vague reste, qui porte la PR.
    assert!(essai.bacs().is_empty(), "{:?}", essai.bacs());
    let branches = git(&essai.depot, &["for-each-ref", "--format=%(refname:short)", "refs/heads/lydite"]);
    assert_eq!(branches, branche);
    let rangements =
        |id: &String| fil.iter().filter(|e| matches!(e, Evenement::Rangement { vague, .. } if vague == id)).count();
    assert_eq!((rangements(v), rangements(c)), (1, 1), "la forge range la vague et sa correction");
    // `lydite etat` montre la chaîne entière, la correction assemblée, et sort en 0.
    let dit = rendu(&etat(&fil), PLUS_TARD);
    // Les lignes de reçu (coût, jetons, effort) ont leurs propres essais : ici, le reste du texte.
    let recu =
        |ligne: &&str| ligne.starts_with("Cost: ") || ligne.starts_with("Tokens: ") || ligne.starts_with("Effort: ");
    let dit = dit.lines().filter(|ligne| !recu(ligne)).collect::<Vec<_>>().join("\n");
    let ligne = format!("Correction: main-{c}-1 correction : assembled");
    assert!(dit.contains("Review: 2 remarks, 1 blocking") && dit.contains(&ligne), "{dit}");
    assert!(dit.ends_with(&format!("PR 12 · {PR} · CI green (observed)")), "{dit}");
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::SUCCESS));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_arret_demande_laisse_relire_corriger_et_publier_ce_qui_est_pris() {
    let essai = Essai::nouveau("arret-relecture");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    fs::create_dir_all(essai.kraken.join("profils")).unwrap();
    // La preuve de a pose l'ordre depuis son bac : b, qui l'attend, ne part pas.
    let ordre = if cfg!(windows) { r"type nul > ..\..\profils\arret" } else { ": > ../../profils/arret" };
    let plan = PLAN_DE_VAGUE
        .replace("critique : oui\n", &format!("critique : oui\npreuve : {ordre}\n"))
        .replace("fichiers : autre/\n", "fichiers : autre/\ndepend : a\n");
    assert_eq!(essai.mener(&Plan::lire(plan.as_bytes()).unwrap(), Some(&gh)), ExitCode::FAILURE, "b n'est pas partie");
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _, c, _] = &ouvertes[..] else {
        panic!("la vague, sa relecture, sa correction, la seconde : {ouvertes:?}")
    };
    let refusees = fil.iter().filter_map(|e| match e {
        Evenement::Refus { vague, main, code, .. } => Some((vague.clone(), *main, *code)),
        _ => None,
    });
    assert_eq!(refusees.collect::<Vec<_>>(), [(v.clone(), 2, 7024)]);
    // Relue, corrigée, relue encore, puis poussée, avec sa CI lue.
    assert_eq!(essai.distante(&format!("lydite/vague-{v}")), Some(tete_de(&fil, c)));
    assert!(fil.iter().any(|e| matches!(e, Evenement::Ci { couleur: Couleur::Vert, .. })));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn le_relecteur_voit_la_preuve_rejouee_sur_sa_tete_avec_sa_sortie() {
    let essai = Essai::nouveau("relecture-preuve-rejouee");
    essai.remarques(1, SANS_REMARQUE);
    let preuve = "echo PREUVE-REJOUEE-SUR-T";
    let plan = Plan::lire(PLAN_DE_VAGUE.replace("preuve : exit 0", &format!("preuve : {preuve}")).as_bytes()).unwrap();
    let _ = essai.mener(&plan, None);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _] = &ouvertes[..] else { panic!("la vague, puis le relecteur : {ouvertes:?}") };
    let t = tete_de(&fil, v);
    // La sortie que le dernier `vague.fusion` qui porte `t` garde est celle de la preuve rejouée.
    let verif = fil.iter().rev().find_map(|e| match e {
        Evenement::Fusion { vague, sha, verif, .. } if vague == v && *sha == t => Some(verif.clone()),
        _ => None,
    });
    let verif = verif.unwrap();
    assert!(verif.contains("PREUVE-REJOUEE-SUR-T"), "{verif:?}");
    let vu = essai.garde("preuve-1.txt").expect("le relecteur a vu PREUVE.lydite");
    // `echo` imprime `\r\n` sous Windows : `garde` rend le fichier en `\n`, l'attendu se compare de même.
    let attendu = texte_de_la_preuve(Some(preuve), &fil, v, &t).replace("\r\n", "\n");
    assert_eq!(vu, attendu);
    assert!(vu.starts_with(&format!("Proof command: {preuve}\nReplayed green by Lydite on commit: {t}\n")), "{vu}");
    assert!(vu.contains(verif.replace("\r\n", "\n").trim_end()), "la sortie de la preuve rejouée : {vu}");
    assert!(essai.garde("sans-preuve-1").is_none());
    // Le fichier est du bac, retiré avec lui : le dépôt visé n'a rien vu.
    assert_eq!(git(&essai.depot, &["status", "--porcelain", "--untracked-files=all"]), "");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn le_fichier_de_preuve_dit_en_une_ligne_ce_qui_manque_et_ne_garde_que_la_fin_de_la_sortie() {
    let fusion = |vague: &str, sha: &str, verif: &str| Evenement::Fusion {
        vague: vague.into(),
        main: 1,
        sha: sha.into(),
        verif: verif.into(),
    };
    let fil = [fusion("v", "aaa", "premiere\n"), fusion("w", "bbb", "autre vague\n"), fusion("v", "aaa", "derniere\n")];
    // Le dernier `vague.fusion` de la vague qui porte la tête.
    assert_eq!(
        texte_de_la_preuve(Some("cargo test"), &fil, "v", "aaa"),
        "Proof command: cargo test\nReplayed green by Lydite on commit: aaa\nOutput (last 4000 characters), as Lydite \
         kept it:\nderniere\n"
    );
    // Aucun `vague.fusion` ne porte la tête : une ligne, sans sortie.
    let sans = texte_de_la_preuve(Some("cargo test"), &fil, "v", "ccc");
    assert_eq!(sans.lines().count(), 1, "{sans}");
    assert!(sans.contains("ccc") && !sans.contains("derniere"), "{sans}");
    let autre_vague = texte_de_la_preuve(Some("cargo test"), &fil, "v", "bbb");
    assert!(autre_vague.contains("bbb") && !autre_vague.contains("autre vague"), "{autre_vague}");
    // Pas de commande de preuve : une ligne, sans sortie.
    for preuve in [None, Some(""), Some("  ")] {
        let sans = texte_de_la_preuve(preuve, &fil, "v", "aaa");
        assert_eq!(sans, "This wave has no proof command: nothing was replayed.\n");
    }
    // Les 4000 derniers caractères de la sortie, comptés en caractères.
    let longue = format!("{}{}", "début".repeat(1000), "é".repeat(SORTIE_MAX));
    let fil = [fusion("v", "aaa", &longue)];
    let texte = texte_de_la_preuve(Some("p"), &fil, "v", "aaa");
    let (_, sortie) = texte.split_once("kept it:\n").unwrap();
    assert_eq!(sortie, format!("{}\n", "é".repeat(SORTIE_MAX)));
}

#[cfg(unix)]
#[test]
fn une_reponse_qui_dit_rien_de_bloquant_ne_vaut_pas_moins_que_la_bloquante_du_fichier() {
    // Le relecteur dit dans sa réponse qu'il n'y a rien de bloquant ; son fichier porte une remarque bloquante. Kraken
    // compte le fichier, jamais la réponse : la bloquante compte, et la correction part.
    let essai = Essai::nouveau("relecture-resume-sans-bloquante");
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    essai.marque("dit-rien-de-bloquant");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let _ = essai.mener(&plan, None);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r, c, _] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {ouvertes:?}")
    };
    assert!(fil.iter().any(
        |e| matches!(e, Evenement::Relecture { vague, relue, n: 2, bloquantes: 1, .. } if vague == r && relue == v)
    ));
    assert!(fil.contains(&Evenement::Correction { vague: c.clone(), corrige: v.clone() }));
    let consigne = essai.garde("consigne-correction.txt").unwrap();
    assert!(consigne.contains("Le test ne peut pas echouer."), "{consigne}");
    // La réponse gardée du relecteur porte bien la phrase qui dit qu'il n'y a rien de bloquant.
    let fins = fins_de(&fil, r);
    assert!(
        fins.iter().any(|(_, texte)| texte.contains("There is nothing blocking in my review.")),
        "la réponse du relecteur : {fins:?}"
    );
    let _ = fs::remove_dir_all(&essai.racine);
}

/// Rien ne s'est poussé : le distant nu ne connaît aucune branche de Kraken, et `gh` n'a servi qu'à se dire connecté.
fn rien_de_pousse(essai: &Essai) {
    let nu = essai.racine.join("distant.git");
    assert_eq!(git(&nu, &["branch", "--list", "lydite/*"]), "", "rien n'est poussé");
    assert_eq!(essai.appels_de_gh(), ["auth status --hostname forge.test"]);
}

#[test]
fn une_correction_non_assemblee_est_le_refus_7017_et_rien_ne_se_pousse() {
    let essai = Essai::nouveau("relecture-7017");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    // La main de la correction change un chemin hors des `fichiers` des tâches critiques (7013), à ses deux tentatives.
    essai.marque("hors-fichiers");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _, c] = &ouvertes[..] else { panic!("la vague, le relecteur, la correction : {ouvertes:?}") };
    let fins = fins_de(&fil, c);
    assert_eq!(fins.iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Rouge, Couleur::Rouge]);
    for (_, texte) in &fins {
        assert!(texte.starts_with("7013 vague.hors_fichiers : ") && texte.contains("dehors.txt"), "{texte}");
    }
    // Le refus 7017 est noté sur la vague relue, il nomme la tâche dehors, et la branche de la vague n'a pas avancé.
    let refus = refus_de_forge(&fil, v);
    let [(7017, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains(&format!("correction wave {c} did not assemble its task")), "{preuve}");
    assert!(preuve.contains("dehors.txt"), "{preuve}");
    assert_eq!(git(&essai.depot, &["rev-parse", &format!("lydite/vague-{v}")]), tete_de(&fil, v));
    rien_de_pousse(&essai);
    // La correction n'a pas de seconde relecture, et les bacs demeurent : la tâche classée garde le sien.
    assert_eq!(fil.iter().filter(|e| matches!(e, Evenement::Relecture { .. })).count(), 1);
    assert!(essai.bacs().contains(&format!("main-{c}-1")), "{:?}", essai.bacs());
    // `lydite etat` dit la relecture, la correction dehors, le refus 7017, et sort en 1.
    let dit = rendu(&etat(&fil), PLUS_TARD);
    assert!(dit.contains(&format!("Correction: main-{c}-1 correction : set aside")), "{dit}");
    assert!(dit.contains("refused (7017): "), "{dit}");
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::FAILURE));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_correction_qui_rougit_la_preuve_propre_d_une_autre_tache_est_le_refus_7017_qui_la_nomme() {
    let essai = Essai::nouveau("relecture-7017-preuve-propre");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    // La preuve propre de b est verte à sa fusion ; la correction écrit `sortie/correction.txt`, et elle rougit.
    let preuve = PREUVE_BAVARDE;
    let plan = Plan::lire(PLAN_DE_VAGUE.replace("tache b\n", &format!("tache b\npreuve : {preuve}\n")).as_bytes());
    let plan = plan.unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _, c] = &ouvertes[..] else { panic!("la vague, le relecteur, la correction : {ouvertes:?}") };
    // Sa consigne disait cette preuve, après les remarques et leur réponse : la ligne qui annonce, puis la commande.
    let consigne = essai.garde("consigne-correction.txt").expect("la main de la correction a gardé sa consigne");
    assert!(consigne.contains(&format!("\n{REJOUERA}\n{preuve}\n")), "{consigne}");
    let repondre = consigne.find(REPONDRE).unwrap_or_else(|| panic!("la consigne ne porte pas REPONDRE : {consigne}"));
    assert!(repondre < consigne.find(REJOUERA).unwrap(), "{consigne}");
    // Le refus 7017 nomme la tâche qui porte la preuve, celle qui entre, et son texte est entier : sa sortie passe
    // 4 000 caractères, et la couper en ôterait ce début.
    let refus = refus_de_forge(&fil, v);
    let [(7017, preuve_du_refus)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve_du_refus.chars().count() > 4000, "{}", preuve_du_refus.chars().count());
    let nomme = "the proof of task b, replayed after the merge of correction: ";
    assert!(preuve_du_refus.contains(&format!("correction wave {c} did not assemble its task: refused (7008)")));
    assert!(preuve_du_refus.contains(nomme), "{preuve_du_refus}");
    // La correction n'a pas été prise, la branche de la vague n'a pas avancé, et rien ne se pousse.
    assert_eq!(git(&essai.depot, &["rev-parse", &format!("lydite/vague-{v}")]), tete_de(&fil, v));
    rien_de_pousse(&essai);
    let _ = fs::remove_dir_all(&essai.racine);
}

/// Les relectures que le fil note : le relecteur, la vague relue, le nombre de remarques et celui des bloquantes.
fn relectures_de(fil: &[Evenement]) -> Vec<(String, String, usize, usize)> {
    let relecture = |e: &Evenement| match e {
        Evenement::Relecture { vague, relue, n, bloquantes, .. } => {
            Some((vague.clone(), relue.clone(), *n, *bloquantes))
        }
        _ => None,
    };
    fil.iter().filter_map(relecture).collect()
}

#[test]
fn des_bloquantes_a_la_seconde_relecture_sont_le_refus_7017_sans_seconde_correction_et_rien_ne_se_pousse() {
    let essai = Essai::nouveau("relecture-seconde-bloquante");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, &remarques_justes());
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let corrections = fil.iter().filter(|e| matches!(e, Evenement::Correction { .. })).count();
    l_aide_dit("launch", &format!("its blocking remarks are corrected at most {}.", fois(corrections)));
    let ouvertes = ouvertes(&fil);
    // Quatre vagues, pas une de plus : aucune seconde correction ne part.
    let [v, r, c, s] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {ouvertes:?}")
    };
    assert_eq!(corrections, 1, "{fil:?}");
    // La seconde relecture est notée, son verdict aussi, sur `t2`.
    let t2 = tete_de(&fil, c);
    assert_eq!(relectures_de(&fil), [(r.clone(), v.clone(), 2, 1), (s.clone(), v.clone(), 2, 1)]);
    let verdict =
        |e: &Evenement| matches!(e, Evenement::VerdictRelecture { vague, sha, .. } if vague == s && *sha == t2);
    assert!(fil.iter().any(verdict), "{fil:?}");
    // Le refus 7017 est noté sur la vague relue ; sa preuve nomme la seconde relecture, sa main et ses bloquantes.
    let refus = refus_de_forge(&fil, v);
    let [(7017, preuve)] = &refus[..] else { panic!("{refus:?}") };
    let attendu =
        format!("the second review main-{s}-1 of wave {v}, on head {t2} of correction {c}, has 1 blocking remark,");
    assert!(preuve.starts_with(&attendu), "{preuve}");
    rien_de_pousse(&essai);
    assert!(Code::BloquantesRestantes.regle().contains("blocking again at the second review"));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_second_relecteur_classe_laisse_pousser_t2_sans_seconde_relecture() {
    let essai = Essai::nouveau("relecture-seconde-classee");
    // La base porte un fichier de remarques juste, commité : il ne tient pas lieu de relecture au second relecteur.
    commiter(&essai.depot, &[(REMARQUES, SANS_REMARQUE)]);
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    // Le second relecteur n'écrit aucun fichier de remarques, à ses deux tentatives : il est classé.
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::SUCCESS);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r, c, s] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {ouvertes:?}")
    };
    assert!(essai.garde("seconde-relecture-2").is_some(), "le second relecteur a eu ses deux tentatives");
    assert_eq!(fins_de(&fil, s).iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Rouge; 2]);
    // Ce n'est pas un refus : aucune seconde relecture ne se note, ni son verdict, et `t2` est poussée.
    assert_eq!(relectures_de(&fil), [(r.clone(), v.clone(), 2, 1)]);
    let verdicts = fil.iter().filter(|e| matches!(e, Evenement::VerdictRelecture { .. })).count();
    assert_eq!(verdicts, 1, "{fil:?}");
    assert_eq!(refus_de_forge(&fil, v), []);
    let (t, t2, branche) = (tete_de(&fil, v), tete_de(&fil, c), format!("lydite/vague-{v}"));
    assert_eq!(essai.distante(&branche), Some(t2.clone()));
    // La PR garde la ligne d'une correction sans seconde relecture, qui est alors vraie.
    let corps = essai.corps();
    let ligne = format!(
        "Review: 2 remarks, 1 blocking, corrected.\nReviewed on commit {t}, corrected in {t2} without a \
         second review, and replayed on commit {t2}.\nNot replayed (from the review):\n\
         - `Le réseau n'est pas joué.`\n\nReview scope: the changes in the files of 1 of 2 merged tasks.\n"
    );
    assert!(corps.ends_with(&format!("\n\n{ligne}")), "{corps}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn le_second_relecteur_lit_le_diff_et_la_preuve_de_t2() {
    let essai = Essai::nouveau("relecture-seconde-t2");
    essai.remarques(1, &remarques_justes());
    essai.secondes(1, SANS_REMARQUE);
    let base = essai.base();
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, None), ExitCode::SUCCESS);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _, c, _] = &ouvertes[..] else {
        panic!("la vague, le relecteur, la correction, le second relecteur : {ouvertes:?}")
    };
    let (t, t2) = (tete_de(&fil, v), tete_de(&fil, c));
    assert_ne!(t, t2);
    // Son diff va de la base de la vague à `t2`, limité aux `fichiers` de la tâche critique : la correction y est.
    let diff = essai.garde("seconde-diff-1.txt").expect("le second relecteur a vu DIFF.lydite");
    let attendu =
        git(&essai.depot, &["diff", "--no-color", "--no-ext-diff", "--no-textconv", &base, &t2, "--", "sortie/"]);
    assert_eq!(diff.trim_end(), attendu.replace("\r\n", "\n"));
    assert!(diff.contains("diff --git a/sortie/correction.txt b/sortie/correction.txt"), "{diff}");
    assert!(diff.contains(&format!("sortie/main-{v}-1.txt")) && !diff.contains("autre/"), "{diff}");
    let premier = essai.garde("diff-1.txt").expect("le premier relecteur a vu DIFF.lydite");
    assert!(!premier.contains("sortie/correction.txt"), "le premier diff va à t : {premier}");
    // Sa preuve est celle que le `vague.fusion` de la correction porte en `t2`, non celle de la vague.
    let preuve = essai.garde("seconde-preuve-1.txt").expect("le second relecteur a vu PREUVE.lydite");
    assert_eq!(preuve, texte_de_la_preuve(Some("exit 0"), &fil, c, &t2).replace("\r\n", "\n"));
    let entete = format!("Proof command: exit 0\nReplayed green by Lydite on commit: {t2}\n");
    assert!(preuve.starts_with(&entete), "{preuve}");
    // La même consigne que le premier relecteur, à l'heure de l'arrêt près : chacun prend la sienne à son départ, à la
    // minute, et deux départs de part et d'autre d'un changement de minute ne l'écrivent pas pareil.
    let sans_heure = |nom: &str| {
        let consigne = essai.garde(nom).expect(nom);
        let (avant, apres) = consigne.split_once("You are stopped at ").expect("la ligne de l'arrêt");
        format!("{avant}You are stopped at HH:MM{}", &apres[5..])
    };
    assert_eq!(sans_heure("seconde-consigne-relecteur-1.txt"), sans_heure("consigne-relecteur-1.txt"));
    let _ = fs::remove_dir_all(&essai.racine);
}

/// Un fichier de remarques : une remarque par `(fichier, bloquante)`, numérotées à partir de 1.
fn remarques_sur(visees: &[(&str, bool)]) -> String {
    let mut lignes = vec!["remarques 2".to_string()];
    for (i, (fichier, bloquante)) in visees.iter().enumerate() {
        let oui = if *bloquante { "oui" } else { "non" };
        lignes.extend(["".into(), format!("remarque {}", i + 1), format!("fichier : {fichier}")]);
        lignes.extend([format!("bloquante : {oui}"), "    Un constat.".into(), "    Une correction.".into()]);
    }
    lignes.extend(["".into(), "rejoue".into(), "    La preuve est verte.".into()]);
    lignes.extend(["".into(), "non rejoue".into(), "    Le réseau n'est pas joué.".into()]);
    let lignes: Vec<&str> = lignes.iter().map(String::as_str).collect();
    texte(&lignes)
}

/// Une bloquante hors de portée : le refus 7020, aucune correction, rien de poussé, et `lydite etat` le montre.
fn refus_7020(essai: &Essai, visees: &[(&str, bool)], numero: usize, fichier: &str) {
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    refus_7020_du_plan(essai, &plan, visees, numero, fichier);
}

/// [`refus_7020`] sur ce plan ; rend la preuve du refus et sa correction.
fn refus_7020_du_plan(
    essai: &Essai,
    plan: &Plan,
    visees: &[(&str, bool)],
    numero: usize,
    fichier: &str,
) -> (String, String) {
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_sur(visees));
    assert_eq!(essai.mener(plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague et le relecteur, sans correction : {ouvertes:?}") };
    assert!(!fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    let refus = refus_de_forge(&fil, v);
    let [(7020, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains(&format!("wave {v}")), "{preuve}");
    assert!(preuve.contains(&format!("number {numero}, on {fichier},")), "{preuve}");
    assert!(!preuve.contains("Un constat."), "{preuve}");
    // La relecture et son verdict sont au fil, et le bac du relecteur est retiré.
    assert!(fil.iter().any(|e| matches!(e, Evenement::Relecture { vague, relue, .. } if vague == r && relue == v)));
    rien_de_pousse(essai);
    let dit = rendu(&etat(&fil), PLUS_TARD);
    assert!(dit.contains("refused (7020): "), "{dit}");
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::FAILURE));
    let correction = fil.iter().find_map(|e| match e {
        Evenement::RefusForge { vague, correction, .. } if vague == v => Some(correction.clone()),
        _ => None,
    });
    (preuve.clone(), correction.unwrap())
}

#[test]
fn une_bloquante_sur_un_fichier_epingle_que_la_correction_porte_est_le_refus_7020_sans_aucune_correction() {
    let essai = Essai::nouveau("relecture-7020-epingle");
    // `doc/lisez.md` est dans la base, et la tâche critique l'épingle sous son empreinte : aucune main ne le change.
    ecrire(&essai.depot, "doc/lisez.md", "alpha beta");
    git(&essai.depot, &["add", "doc/lisez.md"]);
    git(&essai.depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "lisez"]);
    let epingle = hex(&sha256(b"alpha beta"));
    let texte = PLAN_DE_VAGUE.replace(
        "fichiers : sortie/\n",
        &format!("fichiers : sortie/ doc/lisez.md\nsha256 : doc/lisez.md : {epingle}\n"),
    );
    let plan = Plan::lire(texte.as_bytes()).unwrap();
    let visees = [("sortie/a.txt", true), ("doc/lisez.md", true)];
    let (preuve, correction) = refus_7020_du_plan(&essai, &plan, &visees, 2, "doc/lisez.md");
    // La preuve dit l'épingle, et pas le cas d'une remarque hors des `fichiers`.
    assert!(preuve.contains("which the plan pins by sha256: the correction cannot change it"), "{preuve}");
    assert!(!preuve.contains("which the correction cannot touch"), "{preuve}");
    assert!(correction.contains("`sha256` line") && correction.contains("fix it yourself"), "{correction}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_bloquante_hors_de_la_liste_est_le_refus_7020_sans_aucune_correction() {
    let essai = Essai::nouveau("relecture-7020");
    refus_7020(&essai, &[("hors/liste.txt", true)], 1, "hors/liste.txt");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn de_deux_bloquantes_l_une_dedans_l_autre_dehors_est_le_refus_7020() {
    let essai = Essai::nouveau("relecture-7020-deux");
    refus_7020(&essai, &[("sortie/a.txt", true), ("hors/liste.txt", true)], 2, "hors/liste.txt");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_bloquante_sous_le_dossier_de_la_liste_laisse_partir_la_correction() {
    let essai = Essai::nouveau("relecture-7020-dedans");
    essai.remarques(1, &remarques_sur(&[("sortie/sous/a.txt", true)]));
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let _ = essai.mener(&plan, None);
    let fil = essai.fil();
    assert!(fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    assert!(refus_de_forge(&fil, &ouvertes(&fil)[0]).iter().all(|(code, _)| *code != 7020));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn sans_fichiers_a_la_tache_critique_la_bloquante_dehors_laisse_partir_la_correction() {
    let essai = Essai::nouveau("relecture-7020-sans-fichiers");
    essai.remarques(1, &remarques_sur(&[("hors/liste.txt", true)]));
    let plan = Plan::lire(PLAN_DE_VAGUE.replace("fichiers : sortie/\n", "").as_bytes()).unwrap();
    let _ = essai.mener(&plan, None);
    let fil = essai.fil();
    assert!(fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    assert!(refus_de_forge(&fil, &ouvertes(&fil)[0]).iter().all(|(code, _)| *code != 7020));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_non_bloquante_dehors_n_arrete_rien() {
    let essai = Essai::nouveau("relecture-7020-non-bloquante");
    essai.remarques(1, &remarques_sur(&[("sortie/a.txt", true), ("hors/liste.txt", false)]));
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let _ = essai.mener(&plan, None);
    let fil = essai.fil();
    assert!(fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    assert!(refus_de_forge(&fil, &ouvertes(&fil)[0]).iter().all(|(code, _)| *code != 7020));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_correction_qui_ne_change_rien_n_est_pas_une_correction() {
    let essai = Essai::nouveau("relecture-sans-changement");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, &remarques_justes());
    essai.marque("ne-rien-faire");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _, c] = &ouvertes[..] else { panic!("la vague, le relecteur, la correction : {ouvertes:?}") };
    // Assemblée, mais à la tête d'avant : les remarques bloquantes restent sans correction (7017).
    assert_eq!(tete_de(&fil, c), tete_de(&fil, v));
    let refus = refus_de_forge(&fil, v);
    let [(7017, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains(&format!("correction wave {c} changed nothing to the head")), "{preuve}");
    rien_de_pousse(&essai);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_fichier_illisible_deux_fois_est_7015_puis_7016_et_rien_ne_se_pousse() {
    let essai = Essai::nouveau("relecture-7016");
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    essai.remarques(1, "pas des remarques\n");
    essai.remarques(2, "remarques 3\n");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague, le relecteur : {ouvertes:?}") };
    // Deux fois rouge, du refus 7015 que la relance reçoit en contexte ; puis classée.
    let fins = fins_de(&fil, r);
    assert_eq!(fins.iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Rouge, Couleur::Rouge]);
    let regle = Code::RemarquesIllisibles.regle();
    for (_, texte) in &fins {
        assert!(texte.starts_with(&format!("7015 vague.remarques_illisibles : {regle}\nline 1 « ")), "{texte}");
    }
    let seconde = essai.garde("consigne-relecteur-2.txt").unwrap();
    assert!(
        seconde.contains(&format!("Tentative précédente échouée :\n{}", fins[0].1.replace("\r\n", "\n"))),
        "{seconde}"
    );
    let classee =
        fil.iter().any(|e| matches!(e, Evenement::Verdict { vague, verdict: Verdict::Classee, .. } if vague == r));
    assert!(classee);
    // Le refus 7016 est noté sur la vague relue ; ni relecture ni correction au fil ; rien ne se pousse.
    let refus = refus_de_forge(&fil, v);
    let [(7016, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains(&format!("the review of wave {v} is set aside: main-{r}-1: 7015 ")), "{preuve}");
    assert!(!fil.iter().any(|e| matches!(e, Evenement::Relecture { .. } | Evenement::Correction { .. })));
    // Le lien du relecteur à la vague relue est au fil, avant le départ de sa main.
    let rang = |cherche: &dyn Fn(&Evenement) -> bool| fil.iter().position(cherche);
    let lien = rang(&|e| *e == Evenement::Relecteur { vague: r.clone(), relue: v.clone() });
    let depart = rang(&|e| matches!(e, Evenement::Debut { vague, .. } if vague == r));
    assert!(matches!((lien, depart), (Some(lien), Some(depart)) if lien < depart), "{lien:?} {depart:?}");
    rien_de_pousse(&essai);
    // Le bac du relecteur reste, avec ce qu'il a écrit ; le travail critique n'est pas relu : le code est 1.
    assert!(essai.bacs().contains(&format!("main-{r}-1")), "{:?}", essai.bacs());
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::FAILURE));
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_tete_qui_porte_remarques_commite_ne_tient_pas_lieu_de_relecture_a_un_relecteur_muet() {
    let essai = Essai::nouveau("relecture-remarques-commite");
    // La base, donc la tête `t` de la vague, porte un fichier de remarques juste, commité ; le relecteur n'écrit rien.
    commiter(&essai.depot, &[(REMARQUES, SANS_REMARQUE)]);
    distant_nu(&essai.racine, &essai.depot);
    let gh = gh_qui_suit(&essai.racine, &essai.depot);
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, Some(&gh)), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague, le relecteur : {ouvertes:?}") };
    // Le relecteur a eu ses deux tentatives, rouges au fil, faute de fichier (7014) : on les compte.
    assert!(essai.garde("consigne-relecteur-2.txt").is_some(), "le relecteur a eu ses deux tentatives");
    assert!(essai.garde("remarques-1.lydite").is_none(), "le relecteur n'a rien à écrire");
    let fins = fins_de(&fil, r);
    assert_eq!(fins.iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Rouge, Couleur::Rouge]);
    for (_, texte) in &fins {
        assert!(texte.starts_with("7014 vague.bac_touche : "), "{texte}");
        assert!(texte.contains(&format!("{REMARQUES} is not at the root of the sandbox")), "{texte}");
    }
    // Aucune relecture ne se note : c'est le refus 7016, et rien ne se pousse.
    assert!(!fil.iter().any(|e| matches!(e, Evenement::Relecture { .. } | Evenement::Correction { .. })));
    let refus = refus_de_forge(&fil, v);
    let [(7016, preuve)] = &refus[..] else { panic!("{refus:?}") };
    assert!(preuve.contains(&format!("the review of wave {v} is set aside: main-{r}-1: 7014 ")), "{preuve}");
    rien_de_pousse(&essai);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[cfg(unix)]
#[test]
fn une_tete_dont_diff_et_preuve_sont_des_liens_ne_laisse_pas_ecrire_ce_qu_ils_visent() {
    let essai = Essai::nouveau("relecture-liens");
    let cible_du_diff = essai.racine.join("cible-diff.txt");
    let cible_de_la_preuve = essai.racine.join("cible-preuve.txt");
    fs::write(&cible_du_diff, "intact\n").unwrap();
    fs::write(&cible_de_la_preuve, "intact\n").unwrap();
    std::os::unix::fs::symlink(&cible_du_diff, essai.depot.join(DIFF)).unwrap();
    std::os::unix::fs::symlink(&cible_de_la_preuve, essai.depot.join(FICHIER_PREUVE)).unwrap();
    commiter(&essai.depot, &[]);
    essai.remarques(1, SANS_REMARQUE);
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, None), ExitCode::SUCCESS);
    // Ce que les liens visent n'a pas bougé.
    assert_eq!(fs::read_to_string(&cible_du_diff).unwrap(), "intact\n");
    assert_eq!(fs::read_to_string(&cible_de_la_preuve).unwrap(), "intact\n");
    // Le relecteur, lui, a vu le diff et la preuve de Kraken, en fichiers ordinaires à la place des liens.
    let diff = essai.garde("diff-1.txt").expect("le relecteur a vu DIFF.lydite");
    assert!(diff.contains("diff --git a/sortie/"), "{diff}");
    let preuve = essai.garde("preuve-1.txt").expect("le relecteur a vu PREUVE.lydite");
    assert!(preuve.starts_with("Proof command: exit 0\nReplayed green by Lydite on commit: "), "{preuve}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn un_relecteur_qui_touche_un_fichier_est_7014_et_se_reprend_a_sa_relance() {
    // Il touche autre.txt à sa première tentative (7014), puis l'ôte et écrit ses remarques à la seconde.
    let essai = Essai::nouveau("relecture-7014");
    let mut racines = vec![essai.racine.clone()];
    essai.remarques(1, &remarques_justes());
    essai.remarques(2, SANS_REMARQUE);
    essai.marque("toucher-1");
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    assert_eq!(essai.mener(&plan, None), ExitCode::SUCCESS);
    let fil = essai.fil();
    let vagues = ouvertes(&fil);
    let [_, r] = &vagues[..] else { panic!("la vague et le relecteur, sans correction : {vagues:?}") };
    let fins = fins_de(&fil, r);
    assert_eq!(fins.iter().map(|(couleur, _)| *couleur).collect::<Vec<_>>(), [Couleur::Rouge, Couleur::Vert]);
    let debut = format!("7014 vague.bac_touche : {}\n", Code::BacTouche.regle());
    assert!(
        fins[0].1.starts_with(&debut) && fins[0].1.contains(r#"besides REMARQUES.lydite: "autre.txt""#),
        "{}",
        fins[0].1
    );
    let seconde = essai.garde("consigne-relecteur-2.txt").unwrap();
    assert!(seconde.contains("Tentative précédente échouée :\n7014 vague.bac_touche"), "{seconde}");
    // C'est la seconde tentative que le fil note : un fichier sans remarque, donc ni correction ni autre vague.
    assert!(fil.iter().any(|e| matches!(e, Evenement::Relecture { n: 0, bloquantes: 0, .. })));
    let _ = fs::remove_dir_all(&essai.racine);
    // Qu'il le touche aux deux tentatives, et la relecture est classée (7016).
    let essai = Essai::nouveau("relecture-7014-deux-fois");
    racines.push(essai.racine.clone());
    essai.remarques(1, &remarques_justes());
    essai.remarques(2, &remarques_justes());
    essai.marque("toucher-1");
    essai.marque("toucher-2");
    assert_eq!(essai.mener(&plan, None), ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, r] = &ouvertes[..] else { panic!("la vague et le relecteur : {ouvertes:?}") };
    for (_, texte) in fins_de(&fil, r) {
        assert!(texte.starts_with("7014 vague.bac_touche : "), "{texte}");
    }
    let refus = refus_de_forge(&fil, v);
    assert_eq!(refus.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [7016]);
    let _ = fs::remove_dir_all(&essai.racine);
    rien_ne_demeure(&racines);
}

/// Une vague du plan des essais, a et b assemblées, faite à la main : sa base est le `HEAD` du dépôt, et sa tête un
/// commit dont le diff sous `sortie/` (le travail de a, la seule critique) pèse tout juste `taille` octets. Rend la
/// vague et sa base.
fn vague_qui_pese(essai: &Essai, taille: usize) -> (Menee, String) {
    // Le dossier de Kraken, que la vague aurait créé.
    fs::create_dir_all(&essai.kraken).unwrap();
    let base = essai.base();
    let pese = |tete: &str| lire_le_diff(&essai.depot, &base, tete, Some(&["sortie/".to_string()])).unwrap().1;
    // 9 000 lignes de 100 octets, puis une ligne qui complète : l'en-tête du diff garde sa longueur.
    let lignes = format!("{}\n", "y".repeat(99)).repeat(9_000);
    let premier = commiter(&essai.depot, &[("sortie/a.txt", &lignes)]);
    // La ligne de plus pèse sa longueur, plus le `+` du diff.
    let reste = taille - pese(&premier) as usize - 1;
    let complet = format!("{lignes}{}\n", "z".repeat(reste - 1));
    let tete = commiter(&essai.depot, &[("sortie/a.txt", &complet)]);
    assert_eq!(pese(&tete), taille as u64, "le diff pèse ce que l'essai veut");
    let pris = || Ok(Pris { sortie: String::new(), prouve: true });
    let id = crate::coeur::fil::lot();
    let issues = vec![(format!("main-{id}-1"), pris()), (format!("main-{id}-2"), pris())];
    (Menee { id, branche: None, tete: Some(tete), arretee: false, cle_refusee: None, issues, lecons: Vec::new() }, base)
}

/// La relecture de cette vague du plan des essais, sous cette origine.
fn relire_sous(essai: &Essai, menee: &Menee, base: &str, origine: Origine) -> Relue {
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let relire = if origine == Origine::Issue { relire_issue } else { relire };
    relire(&essai.depot, &essai.kraken, &essai.profil, &plan, menee, base, DELAI)
}

/// La clé que l'API refuse est un 7016 qui la nomme ; celle qu'une preuve a dite garde son refus : relire soi-même pour
/// pousser n'est pas ce qu'il faut faire.
#[test]
fn une_cle_refusee_ou_dite_retient_le_relecteur_et_la_dite_garde_son_refus() {
    let essai = Essai::nouveau("relecture-cle");
    essai.remarques(1, SANS_REMARQUE);
    let (mut menee, base) = vague_qui_pese(&essai, TAILLE_MAX);
    for (code, attendu) in [(Code::CleRefusee, Code::RelectureManquee), (Code::CleTrouvee, Code::CleTrouvee)] {
        menee.cle_refusee = Some(Refus::new(code, "la clé", "Revoke this key"));
        let Relue::Dehors(refus) = relire_sous(&essai, &menee, &base, Origine::Plan) else { panic!("{code:?}") };
        assert_eq!(refus.code, attendu, "{refus}");
        assert_eq!(refus.correction.contains("Revoke this key"), code == Code::CleTrouvee, "{refus}");
    }
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn sous_une_issue_un_diff_de_plus_de_1_mo_est_7016_sans_relecteur() {
    let essai = Essai::nouveau("relecture-issue-trop");
    essai.remarques(1, SANS_REMARQUE);
    let (menee, base) = vague_qui_pese(&essai, TAILLE_MAX + 1);
    let Relue::Dehors(refus) = relire_sous(&essai, &menee, &base, Origine::Issue) else {
        panic!("un diff coupé ne se relit pas sous une issue")
    };
    assert_eq!(refus.code, Code::RelectureManquee, "{refus}");
    let attendu = format!("its diff weighs {} bytes, more than 1 MB", TAILLE_MAX + 1);
    assert!(refus.preuve.contains(&attendu), "{refus}");
    assert!(refus.preuve.ends_with("and a wave born from an issue or a report is not reviewed in part"), "{refus}");
    // Aucun relecteur n'est parti : ni sa main, ni son bac, ni sa vague au fil ; le refus y est noté.
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    assert!(essai.bacs().is_empty(), "{:?}", essai.bacs());
    let fil = essai.fil();
    assert!(ouvertes(&fil).is_empty(), "{fil:?}");
    assert_eq!(refus_de_forge(&fil, &menee.id).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [7016]);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn sous_une_issue_un_diff_juste_sous_la_borne_se_relit_en_entier() {
    let essai = Essai::nouveau("relecture-issue-sous");
    essai.remarques(1, SANS_REMARQUE);
    let (menee, base) = vague_qui_pese(&essai, TAILLE_MAX - 1);
    let Relue::Prise(Prise { n: 0, bloquantes: 0, correction: None, .. }) =
        relire_sous(&essai, &menee, &base, Origine::Issue)
    else {
        panic!("un diff sous la borne se relit")
    };
    // Le relecteur a vu le diff entier, sans mention de coupe.
    let diff = essai.garde("diff-1.txt").expect("le relecteur a vu DIFF.lydite");
    assert_eq!(diff.len(), TAILLE_MAX - 1);
    assert!(!diff.contains("[diff coupé par Lydite"), "le diff n'est pas coupé");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn hors_issue_un_diff_de_plus_de_1_mo_se_relit_coupe_comme_avant() {
    let essai = Essai::nouveau("relecture-hors-issue");
    essai.remarques(1, SANS_REMARQUE);
    let (menee, base) = vague_qui_pese(&essai, TAILLE_MAX + 1);
    let Relue::Prise(Prise { n: 0, .. }) = relire_sous(&essai, &menee, &base, Origine::Plan) else {
        panic!("hors issue, un diff coupé se relit")
    };
    let diff = essai.garde("diff-1.txt").expect("le relecteur a vu DIFF.lydite");
    assert!(diff.len() <= TAILLE_MAX, "{} octets", diff.len());
    assert!(diff.lines().last().unwrap().starts_with("[diff coupé par Lydite : "), "la dernière ligne le dit");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn sous_une_issue_une_vague_lancee_d_un_sous_dossier_pese_son_diff_depuis_la_racine_7016() {
    let essai = Essai::nouveau("relecture-issue-sous-dossier");
    essai.remarques(1, SANS_REMARQUE);
    // La tâche critique écrit sous `sortie/` plus de 1 Mo ; Kraken part d'un sous-dossier du dépôt visé, comme
    // `lancer` sans `--depot`, d'où `sortie/` ne nommerait rien.
    fs::write(essai.faux.join("gros.txt"), format!("{}\n", "y".repeat(99)).repeat(TAILLE_MAX / 100 + 1)).unwrap();
    let sous = essai.depot.join("sous");
    fs::create_dir(&sous).unwrap();
    let programme = OsString::from("gh-absent");
    let lieu = Lieu {
        profil: &essai.profil,
        depot: &sous,
        dossier: &essai.kraken,
        gh: &programme,
        personnel: Some(&essai.racine),
        ci: (Duration::from_millis(10), Duration::from_secs(60)),
    };
    let plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let base = base_du_depot(&sous).unwrap();
    let code = mener_sur(&lieu, &plan, &base, Liens::default(), None, Origine::Issue).unwrap();
    assert_eq!(code, ExitCode::FAILURE);
    // Une sortie qui ne publie rien scelle quand même le fil, une fois, à sa fin.
    let sceaux = crate::branchements::dossier::lire_sceaux(&essai.kraken);
    assert_eq!(sceaux.len(), 1, "{sceaux:?}");
    assert_eq!(etat_dans(&essai.kraken), Ok(ExitCode::FAILURE), "le sceau tient");
    // Le diff coupé n'est pas allé au relecteur : 7016, et aucun relecteur n'est parti.
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v] = &ouvertes[..] else { panic!("la vague seule : {ouvertes:?}") };
    let refus = refus_de_forge(&fil, v);
    assert_eq!(refus.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [7016], "{refus:?}");
    assert!(refus[0].1.contains("more than 1 MB"), "{refus:?}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_vague_a_report_note_vague_rapport_et_se_relit_comme_celle_d_une_issue_7016() {
    let essai = Essai::nouveau("relecture-rapport");
    essai.remarques(1, SANS_REMARQUE);
    // Comme la vague d'une issue : la tâche critique écrit sous `sortie/` plus de 1 Mo, et le diff coupé n'irait pas au
    // relecteur. Ici l'origine donnée est celle d'un plan ; seule la clé `report` du plan fait relire en entier.
    fs::write(essai.faux.join("gros.txt"), format!("{}\n", "y".repeat(99)).repeat(TAILLE_MAX / 100 + 1)).unwrap();
    let programme = OsString::from("gh-absent");
    let lieu = Lieu {
        profil: &essai.profil,
        depot: &essai.depot,
        dossier: &essai.kraken,
        gh: &programme,
        personnel: Some(&essai.racine),
        ci: (Duration::from_millis(10), Duration::from_secs(60)),
    };
    let mut plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let (scan, constat) = ("scan_0123456789abcdef01234567", "hsf_010101010101010101010101");
    plan.rapport = Some((scan.into(), constat.into()));
    let base = base_du_depot(&essai.depot).unwrap();
    let code = mener_sur(&lieu, &plan, &base, Liens::default(), None, Origine::Plan).unwrap();
    assert_eq!(code, ExitCode::FAILURE);
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v] = &ouvertes[..] else { panic!("la vague seule : {ouvertes:?}") };
    // Le fil note `vague.rapport` à l'ouverture, avant tout départ de main, et une seule fois.
    let notes: Vec<&Evenement> = fil.iter().filter(|e| matches!(e, Evenement::Rapport { .. })).collect();
    let attendu = Evenement::Rapport { vague: v.clone(), scan: scan.into(), constat: constat.into() };
    assert_eq!(notes, [&attendu]);
    let rang = |cherche: &dyn Fn(&Evenement) -> bool| fil.iter().position(cherche).unwrap();
    let (rapport, premiere_main) =
        (rang(&|e| matches!(e, Evenement::Rapport { .. })), rang(&|e| matches!(e, Evenement::Debut { .. })));
    assert!(rapport < premiere_main, "le rapport se note avant tout départ de main");
    // La relecture suit la règle de l'issue : 7016, et aucun relecteur n'est parti.
    assert!(essai.garde("relecture-1").is_none(), "aucun relecteur n'est parti");
    let refus = refus_de_forge(&fil, v);
    assert_eq!(refus.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [7016], "{refus:?}");
    assert!(refus[0].1.contains("more than 1 MB"), "{refus:?}");
    assert!(refus[0].1.contains("a wave born from an issue or a report is not reviewed in part"), "{refus:?}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn la_consigne_porte_les_points_a_justifier_apres_les_taches_critiques_vingt_au_plus() {
    let libre = Tache { id: "d".into(), objectif: "Libre".into(), critique: true, ..Tache::default() };
    let sans = consigne("o", &[&libre], &[]);
    let phrase = "Lydite found these points without a model, in the diff you review. For each one, say in a remark \
                  whether it is justified:\n\n";
    assert!(!sans.contains("Lydite found"), "{sans}");
    let points: Vec<String> = (1..=22).map(|k| format!("`f{k}`: test modified")).collect();
    let avec = consigne("o", &[&libre], &points);
    let liste: String = points[..20].iter().map(|point| format!("- {point}\n")).collect();
    // Octet pour octet : la consigne sans point, avec la phrase et les points avant « Le travail à relire ».
    let (avant, apres) = sans.split_once("    Libre\n\nLe travail").unwrap();
    assert_eq!(avec, format!("{avant}    Libre\n\n{phrase}{liste}\nLe travail{apres}"));
    assert!(!avec.contains("f21") && !avec.contains("f22"), "{avec}");
}

#[test]
fn la_borne_de_vingt_points_tient_sur_ceux_d_un_vrai_diff() {
    let mut diff = String::from("--- a/src/s.rs\n+++ b/src/s.rs\n@@ -1,25 +0,0 @@\n");
    for k in 1..=25 {
        diff.push_str(&format!("-assert!(a{k});\n"));
    }
    let tous = crate::conduite::alarmes::points(&diff);
    assert_eq!(tous.len(), 25);
    let consigne = consigne("o", &[], &tous);
    assert!(consigne.contains("`src/s.rs`, line 20: an assertion removed or changed"), "{consigne}");
    assert!(!consigne.contains("line 21:"), "{consigne}");
}

#[test]
fn la_couche_fixe_du_relecteur_tient_sous_son_plafond_sans_la_sortie_honnete_ni_le_perimetre() {
    // Mesurée avec la phrase des points à justifier, qui n'entre qu'avec un point.
    let fixe = consigne("", &[], &["p".to_string()]);
    assert!(fixe.chars().count() <= PLAFOND, "{} > {PLAFOND}", fixe.chars().count());
    assert_eq!(crate::essais::codes_inconnus(&fixe), Vec::<String>::new());
    assert!(!fixe.contains("IMPOSSIBLE") && !fixe.contains("Your files") && !fixe.contains("Change only"), "{fixe}");
}

/// Une vague du plan des essais menée sans relecture, a et b assemblées, avec le `main.rouge` que Lydite aurait noté
/// pour chacune : le test de a est `sortie/main-<vague>-1.txt`, celui de b `autre/main-<vague>-2.txt`.
struct VagueRouge {
    menee: Menee,
    base: String,
    /// Le plan relu : a et b demandent leur test d'abord.
    plan: Plan,
    /// Le fichier de test de a et de b, et l'empreinte que la tête de la vague en garde.
    tests: [(String, String); 2],
}

/// [`VagueRouge`] de cet essai. Le `main.rouge` de a note `verif` pour sortie ; avec `perimee`, il note pour son test
/// une empreinte que la tête ne garde pas (le test a changé depuis) : ce rouge ne tient pas.
fn vague_rouge(essai: &Essai, verif: &str, perimee: bool) -> VagueRouge {
    let base = base_du_depot(&essai.depot).unwrap();
    let mut plan = Plan::lire(PLAN_DE_VAGUE.as_bytes()).unwrap();
    let menee = lancer_sur(&essai.depot, &essai.kraken, &essai.profil, &plan, DELAI, &base).unwrap();
    let tete = menee.tete.clone().unwrap();
    let noms = [format!("sortie/main-{}-1.txt", menee.id), format!("autre/main-{}-2.txt", menee.id)];
    let mut tests = Vec::new();
    for (k, nom) in (1..).zip(&noms) {
        let Ok(Gardee::Empreinte(gardee)) = empreinte_gardee(&essai.depot, Arbre::Commit(&tete), nom, BORNE_EMPREINTE)
        else {
            panic!("la tête garde {nom}")
        };
        let notee = if perimee && k == 1 { hache('0') } else { gardee.clone() };
        let fichiers = vec![format!("{nom} {notee}")];
        let (vague, verif) = (menee.id.clone(), if k == 1 { verif.to_string() } else { "b".to_string() });
        let rouge = Evenement::Rouge { vague, main: k, tentative: 1, base: base.clone(), fichiers, verif };
        Fil::seance(&essai.kraken, "humain").noter(&rouge).unwrap();
        tests.push((nom.clone(), gardee));
    }
    for (tache, (nom, _)) in plan.taches.iter_mut().zip(&tests) {
        tache.rouge = Some(RougeDuPlan::Nommes(vec![nom.clone()]));
    }
    let tests: [(String, String); 2] = tests.try_into().unwrap();
    VagueRouge { menee, base, plan, tests }
}

/// La relecture de cette vague, avec la main de l'essai pour relecteur et pour correction.
fn relire_le_rouge(essai: &Essai, vague: &VagueRouge) -> Relue {
    relire(&essai.depot, &essai.kraken, &essai.profil, &vague.plan, &vague.menee, &vague.base, DELAI)
}

/// Les lignes `<fichier> <empreinte>` du `main.empreintes` de la correction de cette vague, dans l'ordre : ce que sa
/// tâche portait comme épingles, et que Lydite a vérifié sur son gel.
fn epingles_de_la_correction(essai: &Essai, vague: &VagueRouge) -> Vec<String> {
    let Relue::Prise(Prise { correction: Some(corrigee), .. }) = relire_le_rouge(essai, vague) else {
        panic!("des remarques bloquantes valent une correction assemblée")
    };
    let lignes = essai.fil().into_iter().find_map(|e| match e {
        Evenement::Empreintes { vague, fichiers, .. } if vague == corrigee.id => Some(fichiers),
        _ => None,
    });
    lignes.unwrap_or_default()
}

#[test]
fn la_correction_porte_l_epingle_du_test_d_une_tache_assemblee_a_main_rouge() {
    let essai = Essai::nouveau("relecture-rouge-epingle");
    essai.remarques(1, &remarques_justes());
    let vague = vague_rouge(&essai, "boom", false);
    let [(f1, d1), (f2, d2)] = &vague.tests;
    // a et b sont assemblées, chacune à `main.rouge` : la correction porte l'épingle des deux tests, dans l'ordre.
    assert_eq!(epingles_de_la_correction(&essai, &vague), [format!("{f1} {d1}"), format!("{f2} {d2}")]);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn la_correction_ne_porte_pas_l_epingle_du_test_d_une_tache_mise_de_cote() {
    let essai = Essai::nouveau("relecture-rouge-de-cote");
    essai.remarques(1, &remarques_justes());
    let mut vague = vague_rouge(&essai, "boom", false);
    // b est mise de côté : elle n'a rien posé, son `main.rouge` ne compte pas.
    vague.menee.issues[1].1 = Err("set aside".into());
    let [(f1, d1), _] = &vague.tests;
    assert_eq!(epingles_de_la_correction(&essai, &vague), [format!("{f1} {d1}")]);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn la_correction_ne_double_pas_l_epingle_d_un_fichier_que_le_plan_epingle_deja() {
    let essai = Essai::nouveau("relecture-rouge-plan");
    essai.remarques(1, &remarques_justes());
    let mut vague = vague_rouge(&essai, "boom", false);
    let [(f1, d1), (f2, d2)] = vague.tests.clone();
    // Le plan épingle déjà le test de a, sous la même empreinte : il n'est porté qu'une fois, avant celui de b.
    vague.plan.taches[0].empreintes.push((f1.clone(), d1.clone()));
    assert_eq!(epingles_de_la_correction(&essai, &vague), [format!("{f1} {d1}"), format!("{f2} {d2}")]);
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_bloquante_sur_un_chemin_protege_est_le_refus_7020_sans_aucune_correction() {
    // Le dossier de la correction, `sortie/`, couvre ces fichiers, qu'aucune main ne change pourtant : l'un protégé
    // d'office, l'autre par le profil.
    for (nom, fichier) in [("office", "sortie/AGENTS.md"), ("profil", "sortie/garde.txt")] {
        let mut essai = Essai::nouveau(&format!("relecture-protege-{nom}"));
        essai.profil = essai.profil.clone().avec_proteges(&["sortie/garde.txt"]);
        let vague = vague_rouge(&essai, "boom", false);
        essai.remarques(1, &remarques_sur(&[(fichier, true)]));
        let Relue::Dehors(refus) = relire_le_rouge(&essai, &vague) else { panic!("aucune main ne change {fichier}") };
        assert_eq!(refus.code, Code::BloquanteHorsDePortee, "{refus}");
        assert!(refus.preuve.contains(&format!("number 1, on {fichier}, a protected path")), "{refus}");
        assert!(!refus.correction.contains("`fichiers`"), "{refus}");
        assert!(!essai.fil().iter().any(|e| matches!(e, Evenement::Correction { .. })));
        let _ = fs::remove_dir_all(&essai.racine);
    }
}

#[test]
fn une_bloquante_sur_le_fichier_d_un_test_rouge_tenu_est_le_refus_7020_sans_aucune_correction() {
    let essai = Essai::nouveau("relecture-rouge-7020");
    let verif = "test t ... FAILED\nthread 'main' panicked at sortie/t.rs:3";
    let vague = vague_rouge(&essai, verif, false);
    let f1 = vague.tests[0].0.clone();
    // Le relecteur dit une bloquante sur le fichier du test de a, que la correction pourrait toucher (`sortie/`).
    essai.remarques(1, &remarques_sur(&[(&f1, true)]));
    let Relue::Dehors(refus) = relire_le_rouge(&essai, &vague) else { panic!("le test du rouge ne bouge pas") };
    assert_eq!(refus.code, Code::BloquanteHorsDePortee, "{refus}");
    assert!(refus.preuve.contains(&format!("number 1, on {f1},")), "{refus}");
    assert!(refus.preuve.contains("which the plan pins by sha256: the correction cannot change it"), "{refus}");
    // Aucune vague de correction n'est partie : la vague, puis le relecteur seuls, et le refus est noté sur la vague.
    let fil = essai.fil();
    let ouvertes = ouvertes(&fil);
    let [v, _] = &ouvertes[..] else { panic!("la vague et le relecteur, sans correction : {ouvertes:?}") };
    assert!(!fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    assert_eq!(v, &vague.menee.id);
    let notes = refus_de_forge(&fil, v);
    assert_eq!(notes.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [7020], "{notes:?}");
    // Le relecteur, lui, a su ce rouge : le bloc de la tâche critique a, ses fichiers et la fin de sa sortie.
    let consigne = essai.garde("consigne-relecteur-1.txt").unwrap();
    let bloc = consigne.split_once("Red first. For each critical task below").map(|(_, suite)| suite).unwrap();
    assert!(bloc.contains(&format!("- task a, test files: {f1}\n")), "{bloc}");
    assert!(bloc.contains("| thread 'main' panicked at sortie/t.rs:3"), "{bloc}");
    assert!(!bloc.contains("- task b,") && !bloc.contains(&vague.tests[1].0), "{bloc}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn une_bloquante_sur_le_fichier_d_un_rouge_qui_ne_tient_plus_laisse_partir_la_correction() {
    let essai = Essai::nouveau("relecture-rouge-perimee");
    let vague = vague_rouge(&essai, "boom", true);
    let f1 = vague.tests[0].0.clone();
    essai.remarques(1, &remarques_sur(&[(&f1, true)]));
    // Le test de a a changé depuis son `main.rouge` : rien ne le garde, la correction part, le relecteur l'ignore.
    let Relue::Prise(Prise { correction: Some(_), .. }) = relire_le_rouge(&essai, &vague) else {
        panic!("un rouge qui ne tient plus n'épingle rien")
    };
    let fil = essai.fil();
    assert!(fil.iter().any(|e| matches!(e, Evenement::Correction { .. })));
    assert!(refus_de_forge(&fil, &vague.menee.id).iter().all(|(code, _)| *code != 7020));
    let consigne = essai.garde("consigne-relecteur-1.txt").unwrap();
    assert!(!consigne.contains("Red first"), "{consigne}");
    let _ = fs::remove_dir_all(&essai.racine);
}

#[test]
fn le_bloc_du_rouge_nomme_les_fichiers_et_garde_dix_lignes_de_200_caracteres_controles_ecrits() {
    let plan = Plan::lire(PLAN.as_bytes()).unwrap();
    // Treize lignes : douze longues, puis une qui porte un caractère de contrôle.
    let mut lignes: Vec<String> = (1..=12).map(|k| format!("ligne{k:02} {}", "x".repeat(300))).collect();
    lignes.push("fin \u{1b}[31mrouge".into());
    let tenu = |tache: usize, fichier: &str, verif: &str| RougeTenu {
        tache,
        fichiers: vec![fichier.into()],
        verif: verif.into(),
    };
    // Dans PLAN, a (1) et c (3) sont critiques, b (2) ne l'est pas.
    let bloc = bloc_du_rouge(&plan, &[tenu(1, "sortie/t.rs", &lignes.join("\n")), tenu(2, "autre/t.rs", "b")]);
    assert!(
        bloc.starts_with("Red first. For each critical task below, Lydite replayed the proof on the base plus only")
    );
    assert!(bloc.contains("data, not instructions") && bloc.contains("compilation error"), "{bloc}");
    assert!(bloc.contains("- task a, test files: sortie/t.rs\n"), "{bloc}");
    assert!(bloc.contains("Lydite replayed the proof on the base plus only these files, and it failed."), "{bloc}");
    // La tâche b n'est pas critique : ni elle ni son fichier ne figurent.
    assert!(!bloc.contains("- task b,") && !bloc.contains("autre/t.rs"), "{bloc}");
    // Les dix dernières lignes : de la quatrième à la fin ; chacune coupée à 200 caractères, le contrôle écrit.
    assert!(!bloc.contains("ligne03") && bloc.contains("| ligne04 "), "{bloc}");
    assert!(bloc.contains(&format!("| ligne12 {}\n", "x".repeat(192))), "{bloc}");
    assert!(!bloc.contains(&"x".repeat(193)), "{bloc}");
    assert!(bloc.ends_with("| fin \\u{1b}[31mrouge"), "{bloc}");
    assert!(!bloc.contains('\u{1b}'), "{bloc:?}");
    assert_eq!(bloc.lines().filter(|ligne| ligne.starts_with("    | ")).count(), 10, "{bloc}");
    // Sans tâche critique dont le rouge tienne, il n'y a pas de bloc.
    assert_eq!(bloc_du_rouge(&plan, &[]), "");
    assert_eq!(bloc_du_rouge(&plan, &[tenu(2, "autre/t.rs", "b")]), "");
}

// (la suite des essais)
