//! Les essais de plus d'un push et de l'ouverture d'une PR : ce qui se rejoue, après quelles pauses, ce qui ne se
//! rejoue pas, et le corps gardé. La pause des essais ne dort pas : elle note sa durée, et change le monde s'il le
//! faut.

use std::cell::RefCell;

use super::*;
use crate::essais::forge::{Lieu, PR, TETE, lieu, pr_vue, sur};
use crate::essais::git;

const CREATE: &str =
    "pr create --base main --head lydite/vague-v --title Fix HTTP 403 --body-file - --repo forge.test/p/d";
const VIEW: &str = "pr view lydite/vague-v --json number,url,headRefOid --repo forge.test/p/d";

/// Ce que `gh pr view` écrit d'une branche sans PR.
const AUCUNE: &str = "no pull requests found for branch \"lydite/vague-v\"\n";

/// Ouvre la PR de `lydite/vague-v` sur [`TETE`], dont le titre porte des mots d'un refus. Rend l'issue, et les secondes
/// de chaque pause.
fn ouvrir(lieu: &Lieu) -> (Result<PrOuverte, Refus>, Vec<u64>) {
    let pauses = RefCell::new(Vec::new());
    let pause = |duree: Duration| pauses.borrow_mut().push(duree.as_secs());
    let forge = Forge { pause: &pause, ..lieu.forge() };
    let issue = forge.ouvrir("main", "lydite/vague-v", "Fix HTTP 403", "le corps\n", TETE);
    (issue, pauses.take())
}

/// La PR 12, que le faux `gh` ouvre.
fn pr() -> PrOuverte {
    PrOuverte { numero: 12, url: PR.into() }
}

/// Les fichiers de corps que le dossier de Lydite garde.
fn corps_gardes(lieu: &Lieu) -> Vec<std::path::PathBuf> {
    let fichiers = fs::read_dir(&lieu.kraken).unwrap().map(|entree| entree.unwrap().path());
    fichiers.filter(|chemin| chemin.extension().is_some_and(|extension| extension == "corps")).collect()
}

#[test]
fn un_push_que_le_reseau_rate_se_rejoue_deux_fois_apres_10_puis_60_secondes_8006() {
    let lieu = lieu("encore-push");
    let tete = sur(&lieu.depot, &lieu.base(), &[("a.txt", "a\n")], "a");
    let parti = lieu.racine.join("parti.git");
    fs::rename(&lieu.nu, &parti).unwrap();
    // Le distant ne revient pas : trois essais, puis le refus.
    let pauses = RefCell::new(Vec::new());
    let note = |duree: Duration| pauses.borrow_mut().push(duree.as_secs());
    let refus = Forge { pause: &note, ..lieu.forge() }.pousser(&tete, "lydite/vague-v").unwrap_err();
    assert_eq!((refus.code, pauses.take()), (Code::PousseeRefusee, vec![10, 60]), "{refus}");
    let commande = format!("`git push origin {tete}:refs/heads/lydite/vague-v`");
    assert!(refus.correction.contains(&commande), "{refus}");
    assert!(refus.correction.starts_with("Look at why the push failed (the network, "), "{refus}");
    // Il revient pendant la seconde pause : le troisième essai passe.
    let revient = |duree: Duration| {
        pauses.borrow_mut().push(duree.as_secs());
        if duree.as_secs() == 60 {
            fs::rename(&parti, &lieu.nu).unwrap();
        }
    };
    assert_eq!(Forge { pause: &revient, ..lieu.forge() }.pousser(&tete, "lydite/vague-v"), Ok(()));
    assert_eq!((lieu.distante("lydite/vague-v"), pauses.take()), (tete.clone(), vec![10, 60]));
    // Une branche distante qui porte un autre commit : le temps n'y change rien, et rien ne se rejoue.
    let autre = sur(&lieu.depot, &lieu.base(), &[("b.txt", "b\n")], "b");
    git(&lieu.depot, &["push", "-q", "origin", &format!("{autre}:refs/heads/lydite/vague-w")]);
    let refus = Forge { pause: &note, ..lieu.forge() }.pousser(&tete, "lydite/vague-w").unwrap_err();
    assert_eq!((refus.code, pauses.take()), (Code::PousseeRefusee, Vec::new()), "{refus}");
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn un_create_rate_se_rejoue_quand_la_branche_n_a_toujours_pas_de_pr_8007() {
    let lieu = lieu("encore-create");
    // Le create rate (1), aucune PR (2) ; après la pause, toujours aucune (3) : il se rejoue (4), et se relit (5).
    lieu.gh.rendre(1, 1, "", "Post \"https://api.forge.test/graphql\": dial tcp: i/o timeout\n");
    lieu.gh.rendre(2, 1, "", AUCUNE);
    lieu.gh.rendre(3, 1, "", AUCUNE);
    lieu.gh.rendre(5, 0, &pr_vue(TETE), "");
    assert_eq!(ouvrir(&lieu), (Ok(pr()), vec![10]));
    assert_eq!(lieu.gh.appels(), [CREATE, VIEW, VIEW, CREATE, VIEW]);
    assert_eq!((lieu.gh.entree(1), lieu.gh.entree(4)), ("le corps\n".into(), "le corps\n".into()));
    assert_eq!(corps_gardes(&lieu), Vec::<std::path::PathBuf>::new(), "la PR ouverte, le corps s'efface");
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn jamais_deux_pr_un_create_ne_se_rejoue_que_si_gh_dit_qu_il_n_y_en_a_pas_8007() {
    // Le create a raté (1), mais la PR est là après la pause (3).
    let tardive = lieu("encore-tardive");
    tardive.gh.rendre(1, 1, "", "HTTP 502: Bad Gateway\n");
    tardive.gh.rendre(2, 1, "", AUCUNE);
    tardive.gh.rendre(3, 0, &pr_vue(TETE), "");
    let creations = |lieu: &Lieu| lieu.gh.appels().iter().filter(|appel| **appel == CREATE).count();
    assert_eq!((ouvrir(&tardive), creations(&tardive)), ((Ok(pr()), vec![10]), 1));
    assert_eq!(corps_gardes(&tardive), Vec::<std::path::PathBuf>::new(), "la PR ouverte, le corps s'efface");
    // `gh` ne dit pas s'il y en a une : rien ne prouve qu'il n'y en a pas, et le create ne se rejoue pas.
    let muette = lieu("encore-muette");
    muette.gh.rendre(1, 1, "", "HTTP 502: Bad Gateway\n");
    for appel in 2..=6 {
        muette.gh.rendre(appel, 1, "", "HTTP 502: Bad Gateway\n");
    }
    let (issue, pauses) = ouvrir(&muette);
    assert_eq!((issue.unwrap_err().code, pauses), (Code::PrImpossible, vec![10, 60]));
    assert_eq!(creations(&muette), 1);
    // Le create a réussi, et `gh` dit deux fois encore qu'il n'y a pas de PR : seule la relecture se rejoue.
    let creee = lieu("encore-creee");
    creee.gh.rendre(1, 0, &format!("{PR}\n"), "");
    creee.gh.rendre(2, 1, "", AUCUNE);
    creee.gh.rendre(3, 1, "", AUCUNE);
    creee.gh.rendre(4, 0, &pr_vue(TETE), "");
    assert_eq!((ouvrir(&creee).0, creations(&creee)), (Ok(pr()), 1));
    // Elle ne se relit jamais : le refus dit l'adresse que le create a donnée.
    let perdue = lieu("encore-perdue");
    perdue.gh.rendre(1, 0, &format!("{PR}\n"), "");
    for appel in 2..=6 {
        perdue.gh.rendre(appel, 1, "", "HTTP 502: Bad Gateway\n");
    }
    let refus = ouvrir(&perdue).0.unwrap_err();
    assert!(refus.preuve.starts_with(&format!("gh pr create answered \"{PR}\", but ")), "{refus}");
    assert_eq!(creations(&perdue), 1);
    for lieu in [tardive, muette, creee, perdue] {
        let _ = fs::remove_dir_all(&lieu.racine);
    }
}

#[test]
fn un_refus_que_le_temps_ne_change_pas_ne_se_rejoue_pas_et_une_limite_de_debit_oui_8007() {
    let cas = [
        ("pull request create failed: GraphQL: Resource not accessible by personal access token\n", false),
        ("HTTP 403: Must have admin rights to Repository.\n", false),
        ("pull request create failed: GraphQL: Body is too long (maximum is 65536 characters)\n", false),
        ("HTTP 403: You have exceeded a secondary rate limit.\n", true),
        ("HTTP 504: this request took too long\n", true),
    ];
    for (k, (erreur, rejoue)) in cas.into_iter().enumerate() {
        let lieu = lieu(&format!("encore-refus-{k}"));
        for appel in 1..=8 {
            let dit = if [1, 4, 7].contains(&appel) { erreur } else { AUCUNE };
            lieu.gh.rendre(appel, 1, "", dit);
        }
        let (issue, pauses) = ouvrir(&lieu);
        let refus = issue.unwrap_err();
        let attendus = if rejoue { (vec![10, 60], 8) } else { (vec![], 2) };
        assert_eq!((pauses, lieu.gh.appels().len()), attendus, "{erreur}");
        // Le refus dit ce que `gh` a dit, et nomme le fichier du corps, qui reste.
        assert!(refus.code == Code::PrImpossible && refus.preuve.contains(erreur.trim()), "{refus}");
        let gardes = corps_gardes(&lieu);
        let [corps] = &gardes[..] else { panic!("un corps gardé : {gardes:?}") };
        assert_eq!(fs::read_to_string(corps).unwrap(), "le corps\n");
        assert!(refus.correction.contains(&corps.display().to_string()), "{refus}");
        assert!(refus.correction.contains(", shortened if the forge says that it is too long, "), "{refus}");
        let _ = fs::remove_dir_all(&lieu.racine);
    }
}

#[test]
fn les_mots_d_un_refus_de_droits_ne_sont_pas_ceux_d_un_reseau_coupe() {
    let sans_espoir = |dit: &str| SANS_ESPOIR.iter().any(|mot| dit.to_lowercase().contains(mot));
    for refus in [
        "! [remote rejected] a -> b (push declined due to repository rule violations)",
        "! [remote rejected] a -> b (protected branch hook declined)",
        "! [remote rejected] a -> b (refusing to allow a Personal Access Token to create or update workflow `x`)",
        "ERROR: Permission to p/d.git denied to someone.",
        "git@forge.test: Permission denied (publickey).",
        "fatal: unable to access 'https://forge.test/p/d/': The requested URL returned error: 403",
        "fatal: could not read Username for 'https://forge.test': terminal prompts disabled",
        "fatal: Authentication failed for 'https://forge.test/p/d/'",
        "HTTP 401: Bad credentials (https://api.forge.test/graphql)",
        "HTTP 404: Not Found (https://api.forge.test/graphql)",
        "pull request create failed: GraphQL: must be a collaborator (createPullRequest)",
        "ERROR: The key you are authenticating with has been marked as read only.",
        "ERROR: Repository not found.",
        "GraphQL: Could not resolve to a Repository with the name 'p/d'. (repository)",
    ] {
        assert!(sans_espoir(refus), "{refus}");
    }
    // git finit par la phrase sur les droits tout échec de ssh, même celui du réseau.
    for passager in [
        "ssh: connect to host forge.test port 22: Connection timed out\nfatal: Could not read from remote \
         repository.\n\nPlease make sure you have the correct access rights\nand the repository exists.",
        "fatal: unable to access 'https://forge.test/p/d/': Could not resolve host: forge.test",
        "fatal: unable to access 'https://forge.test/p/d/': The requested URL returned error: 502",
        "! [remote rejected] a -> b (Internal Server Error)",
        "fatal: the remote end hung up unexpectedly",
    ] {
        assert!(!sans_espoir(passager), "{passager}");
    }
}

#[test]
fn un_chemin_du_poste_d_un_seul_nom_pris_dans_un_autre_chemin_ne_compte_pas_8005() {
    let garde = Garde { lignes: Vec::new() };
    let porte = |texte: &str, chemin: &str| {
        garde.dans_les_lieux(&[("the body".into(), texte.into())], &[Path::new(chemin)]).is_some()
    };
    for innocent in [
        "src/root.rs",
        "../rootfs",
        "a_/root2/x",
        "b-/root-old",
        "c1/root_a",
        "src/root.d/x",
        "a\tsrc/root.rs\n",
        "\u{1}HOME/root1",
    ] {
        assert!(!porte(innocent, "/root"), "{innocent}");
    }
    // La phrase finit après le chemin, un nom ne le touche que d'un côté, ou un second passage le porte vraiment.
    for poste in [
        "/root",
        "/root/x",
        "voir /root.",
        "/root. Puis",
        "(/root)",
        "\"/root\"",
        "src/root.rs, puis /root/x",
        "-I/root/include",
        "-I/root.",
        "/root-old",
        "das /root-Verzeichnis",
        "路径为/root的目录",
        "路径为/root.d",
        "src/root的目录",
    ] {
        assert!(porte(poste, "/root"), "{poste}");
    }
    // Sous Windows, un seul nom suit la lettre du disque.
    assert!(!porte("xC:/root.rs", "C:\\root") && porte("dans C:\\root", "C:\\root"));
    // Un chemin donné avec sa barre finale se trouve sans elle.
    assert!(porte("dans /srv/depot", "/srv/depot/") && porte("dans \\srv\\depot", "/srv/depot//"));
    assert!(porte("dans /srv/depot", "/srv/depot\\"));
}

#[test]
fn une_commande_qui_ne_rend_rien_se_rejoue_8007() {
    let lieu = lieu("encore-absent");
    let pauses = RefCell::new(Vec::new());
    let pause = |duree: Duration| pauses.borrow_mut().push(duree.as_secs());
    let absent = lieu.racine.join("gh-absent");
    let forge = Forge { gh: absent.as_os_str(), pause: &pause, ..lieu.forge() };
    let refus = forge.ouvrir("main", "lydite/vague-v", "t", "c\n", TETE).unwrap_err();
    assert_eq!((refus.code, pauses.take()), (Code::PrImpossible, vec![10, 60]), "{refus}");
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn le_dossier_de_quelqu_un_compte_meme_colle_a_ses_voisins_8005() {
    let lieu = lieu("encore-colle");
    let base = lieu.base();
    // Une base SQLite et un CBOR (`{"HOME": …, "USER": "ada"}`) rangent leurs champs sans séparateur, le CBOR sans un
    // caractère de contrôle ; ce que `strings` rend de la première est un texte, comme un drapeau de compilateur.
    for (k, contenu) in [
        "\u{15}\u{1d}HOME/srv/ada1\u{1}\u{3}",
        "\u{fffd}dHOMEh/srv/adadUSERcada",
        "HOME/srv/ada1\n",
        "cc -I/srv/ada-old/include\n",
    ]
    .into_iter()
    .enumerate()
    {
        let tete = sur(&lieu.depot, &base, &[(&format!("etat-{k}"), contenu)], "etat");
        let refus = lieu.forge().publiable(&base, &tete, "lydite/vague-v", "t", "c", &[Path::new("/srv/ada")]);
        let preuve = refus.expect_err(contenu).preuve;
        assert!(preuve.starts_with("the workstation path /srv/ada appears in "), "{contenu} : {preuve}");
    }
    // Deux noms font déjà le dossier de quelqu'un, sous Windows et sur un partage comme ici.
    let garde = Garde { lignes: Vec::new() };
    for chemin in ["/srv/depot", "D:\\comptes\\ada", "\\\\hote\\partage\\ada"] {
        let texte = format!("x{chemin}s");
        assert!(garde.dans_les_lieux(&[("the body".into(), texte)], &[Path::new(chemin)]).is_some(), "{chemin}");
    }
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn une_pr_lue_apres_la_pause_est_prise_meme_si_gh_retombe_8007() {
    let lieu = lieu("encore-retombe");
    for appel in 1..=8 {
        lieu.gh.rendre(appel, 1, "", "HTTP 502: Bad Gateway\n");
    }
    // `gh` ne répond qu'une fois : au premier appel d'après la seconde pause.
    let pause = |duree: Duration| {
        if duree.as_secs() == 60 {
            lieu.gh.rendre(lieu.gh.appels().len() + 1, 0, &pr_vue(TETE), "");
        }
    };
    let forge = Forge { pause: &pause, ..lieu.forge() };
    assert_eq!(forge.ouvrir("main", "lydite/vague-v", "t", "c\n", TETE), Ok(pr()));
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn git_pousse_en_anglais_pour_que_ses_mots_se_lisent_8006() {
    let lieu = lieu("encore-langue");
    let tete = sur(&lieu.depot, &lieu.base(), &[("a.txt", "a\n")], "a");
    let (crochets, vue) = (lieu.nu.join("hooks"), lieu.racine.join("langue.txt"));
    fs::create_dir_all(&crochets).unwrap();
    let corps = format!("echo \"$LC_ALL\" > '{}'", crate::essais::pour_sh(&vue));
    crate::essais::script(&crochets.join("pre-receive"), &corps);
    assert_eq!(lieu.forge().pousser(&tete, "lydite/vague-v"), Ok(()));
    assert_eq!(fs::read_to_string(&vue).unwrap().trim(), "C");
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn une_relecture_interdite_ne_se_rejoue_pas_8007() {
    let lieu = lieu("encore-interdite");
    lieu.gh.rendre(1, 0, &format!("{PR}\n"), "");
    lieu.gh.rendre(2, 1, "", "GraphQL: Resource not accessible by personal access token\n");
    let (issue, pauses) = ouvrir(&lieu);
    assert_eq!((issue.unwrap_err().code, pauses, lieu.gh.appels().len()), (Code::PrImpossible, vec![], 2));
    let _ = fs::remove_dir_all(&lieu.racine);
}

#[test]
fn un_corps_qui_ne_s_ecrit_pas_ne_se_dit_pas_garde_8007() {
    let lieu = lieu("encore-sans-corps");
    // Le dossier de Lydite est un fichier : rien ne s'y écrit, et `gh` ne part pas.
    let fichier = lieu.racine.join("fichier");
    fs::write(&fichier, "").unwrap();
    let forge = Forge { dossier: &fichier, ..lieu.forge() };
    let refus = forge.ouvrir("main", "lydite/vague-v", "t", "c\n", TETE).unwrap_err();
    assert!(refus.code == Code::PrImpossible && !refus.correction.contains("kept"), "{refus}");
    assert_eq!(lieu.gh.appels(), Vec::<String>::new());
    let _ = fs::remove_dir_all(&lieu.racine);
}
