//! Les tests des gestes git.
use super::*;
use crate::branchements::bac::poser;
use crate::essais::{depot_neuf as depot, ecrire, git};
#[cfg(unix)]
use crate::essais::{lier, neuf};
use std::ffi::OsStr;
use std::fs;

#[test]
fn un_echec_de_faire_borne_ne_recopie_pas_sa_sortie() {
    let depot = depot("borne-echec");
    ecrire(&depot, "temoin-de-sortie.txt", "a\n");
    git(&depot, &["add", "temoin-de-sortie.txt"]);
    // `temoin-de-sortie.txt` et une fin de ligne sur la sortie standard (21 octets), puis `absent` ne correspond à
    // rien : git sort en 1. Gardée en partie (2 octets) ou en entier (64), sa sortie n'est pas recopiée.
    let commande = || geste(&depot, &["ls-files", "--error-unmatch", "*.txt", "absent"]);
    for garde in [2, 64] {
        let erreur = faire_borne(commande(), garde).unwrap_err();
        assert!(erreur.contains("21 bytes on the standard output, not shown"), "{garde} : {erreur}");
        assert!(!erreur.contains("temoin"), "{garde} : {erreur}");
    }
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn aucun_geste_n_entretient_le_depot_ni_ne_marque_ses_fichiers_quoi_que_sa_configuration_dise() {
    // Un `git gc` détaché tournerait dans le worktree de la vague, où la mise à mort des restes d'une preuve le
    // frapperait ; `core.ignoreStat` marquerait chaque fichier d'un bac à sa pose. Ce que git en lit, sous un dépôt qui
    // les demande.
    let depot = depot("reglages");
    for (cle, demande, lu) in
        [("gc.auto", "1", "0"), ("maintenance.auto", "true", "false"), ("core.ignoreStat", "true", "false")]
    {
        git(&depot, &["config", cle, demande]);
        assert_eq!(faire(geste(&depot, &["config", "--get", cle])).unwrap().trim(), lu, "{cle}");
    }
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn une_copie_posee_a_tous_les_fichiers_d_un_depot_en_sparse_checkout() {
    // Ni absent, ni marqué : toute marque qu'elle porte ensuite, quelqu'un l'y a posée. Un `reset` n'en retire aucun.
    let depot = depot("sparse");
    ecrire(&depot, "loin/a.txt", "vieux\n");
    git(&depot, &["add", "-A"]);
    commiter(&depot);
    git(&depot, &["sparse-checkout", "init", "--cone"]);
    assert!(!depot.join("loin").exists(), "le dépôt de la personne ne l'a plus");
    let bac = depot.join("bac");
    poser(&depot, &bac, &["--detach"], "HEAD").unwrap();
    faire(geste(&bac, &["reset", "-q", "--hard", "HEAD"])).unwrap();
    assert_eq!(fs::read_to_string(bac.join("loin/a.txt")).unwrap(), "vieux\n");
    assert!(marques(&bac).unwrap().is_empty());
    ecrire(&bac, "loin/a.txt", "neuf\n");
    git(&bac, &["update-index", "--skip-worktree", "loin/a.txt"]);
    assert_eq!(changes_caches(&bac, &[]).unwrap(), ["loin/a.txt"]);
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn ce_qu_une_marque_cache_se_dit_et_l_index_garde_ses_marques() {
    let depot = depot("caches");
    for nom in ["a", "b", "c", "d", "sous/e"] {
        ecrire(&depot, nom, "vieux\n");
    }
    git(&depot, &["add", "-A"]);
    commiter(&depot);
    git(&depot, &["update-index", "--assume-unchanged", "a", "c"]);
    git(&depot, &["update-index", "--skip-worktree", "b", "c", "sous/e"]);
    // De la même taille que `vieux` : git, ci-dessous, ne peut pas les juger sans passer par leur filtre.
    for nom in ["a", "c", "d", "sous/e"] {
        ecrire(&depot, nom, "neufs\n");
    }
    let marques = faire(geste(&depot, &["ls-files", "-v"])).unwrap();
    assert!(marques.contains("h a\nS b\ns c\nH d\n") && marques.contains("S sous/e\n"), "{marques}");
    let git_dir = || {
        let mut noms: Vec<_> = fs::read_dir(depot.join(".git")).unwrap().map(|nom| nom.unwrap().file_name()).collect();
        noms.sort();
        (fs::read(depot.join(".git/index")).unwrap(), noms)
    };
    let avant = git_dir();
    // Une copie laissée là d'avance, par un arrêt au milieu ou exprès, vers un autre fichier : elle est refaite.
    let ailleurs = depot.join("d");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&ailleurs, depot.join(".git/index.lydite")).unwrap();
    #[cfg(not(unix))]
    fs::copy(&ailleurs, depot.join(".git/index.lydite")).unwrap();
    // `b` est marqué sans rien cacher, et git voit `d`.
    assert_eq!(changes_caches(&depot, &[]).unwrap(), ["a", "c", "sous/e"]);
    assert_eq!(changes_caches(&depot, &["sous"]).unwrap(), ["sous/e"]);
    assert_eq!(fs::read_to_string(&ailleurs).unwrap(), "neufs\n");
    // Ni l'index n'est récrit, ni sa copie ne reste, même quand git ne répond pas : une marque ôtée puis à remettre
    // pourrait ne pas l'être, et le gel prendrait alors ce qu'elle cache.
    git(&depot, &["config", "filter.muet.clean", "false"]);
    git(&depot, &["config", "filter.muet.required", "true"]);
    ecrire(&depot, ".git/info/attributes", "sous/e filter=muet\n");
    let muet = changes_caches(&depot, &[]).unwrap_err();
    assert!(muet.contains("sous/e"), "{muet}");
    assert!(git_dir() == avant, "le dossier de git a changé");
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn un_changement_cache_de_meme_taille_et_de_meme_date_se_voit() {
    // Le fichier, son changement et l'index sont de la même seconde : git le relit pour cette seule raison, et une
    // copie de l'index plus jeune le lui ferait croire propre.
    let depot = depot("seconde");
    git(&depot, &["config", "core.trustctime", "false"]);
    let date = |chemin: &str| {
        let date = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        fs::File::options().write(true).open(depot.join(chemin)).unwrap().set_modified(date).unwrap();
    };
    ecrire(&depot, "a", "vieux\n");
    date("a");
    git(&depot, &["add", "a"]);
    commiter(&depot);
    git(&depot, &["update-index", "--skip-worktree", "a"]);
    ecrire(&depot, "a", "neufs\n");
    date("a");
    date(".git/index");
    assert_eq!(changes_caches(&depot, &[]).unwrap(), ["a"]);
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn un_geste_ote_de_l_enfant_les_variables_qui_nomment_un_depot() {
    // Le test ne pose rien dans son processus : il lit ce que la `Command` ôte à l'enfant (`None`), que le
    // processus qui le joue porte ces variables ou non.
    let git = geste(Path::new("."), &["status"]);
    let otees: Vec<&OsStr> = git.get_envs().filter(|(_, valeur)| valeur.is_none()).map(|(nom, _)| nom).collect();
    let noms = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_NAMESPACE",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_EXEC_PATH",
    ];
    for nom in noms {
        assert!(otees.contains(&OsStr::new(nom)), "{nom} passerait à git : {otees:?}");
    }
    // Ce que le geste laisse passer, sans l'ôter ni le poser : les moyens de s'authentifier, que Kraken garde pour ses
    // propres gestes (le push de la forge), et les fichiers de configuration de l'humain.
    let gardees = [
        "GIT_SSH_COMMAND",
        "GIT_SSH",
        "GIT_ASKPASS",
        "SSH_ASKPASS",
        "SSH_AUTH_SOCK",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
    ];
    for nom in gardees {
        assert!(git.get_envs().all(|(vue, _)| vue != OsStr::new(nom)), "{nom} serait touchée par le geste");
    }
}

#[test]
fn un_geste_ne_pose_aucune_question_au_terminal() {
    // Dans un clone partiel, tout geste qui lit un objet absent va le chercher, et pourrait demander un mot de passe.
    let git = geste(Path::new("."), &["status"]);
    for (nom, valeur) in [("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never")] {
        assert!(git.get_envs().any(|vu| vu == (OsStr::new(nom), Some(OsStr::new(valeur)))), "{nom}");
    }
}

#[test]
fn un_geste_ote_de_l_enfant_les_variables_qui_changent_la_lecture_des_pathspecs() {
    // Sans elles ôtées, `GIT_LITERAL_PATHSPECS=1` ferait lire mot pour mot les pathspecs à magie des refus 7006 et
    // 7021, qui ne trouveraient plus rien. Le test lit ce que la `Command` ôte à l'enfant, sans rien poser dans son
    // processus.
    let git = geste(Path::new("."), &["status"]);
    let otees: Vec<&OsStr> = git.get_envs().filter(|(_, valeur)| valeur.is_none()).map(|(nom, _)| nom).collect();
    let noms = ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"];
    for nom in noms {
        assert!(otees.contains(&OsStr::new(nom)), "{nom} passerait à git : {otees:?}");
    }
}

#[test]
fn seuls_les_gestes_qui_ecrivent_des_fichiers_portent_les_fins_de_ligne_du_commit() {
    // Le test lit la `Command` que rend `geste`, sans rien jouer : les arguments qu'elle porte.
    let porte = |args: &[&str]| -> bool {
        let vus: Vec<String> =
            geste(Path::new("."), args).get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        ["core.autocrlf=false", "core.eol=lf"].iter().all(|reglage| vus.iter().any(|vu| vu == reglage))
    };
    let ecrivent: [&[&str]; 5] = [
        &["worktree", "add", "x"],
        &["reset", "--hard"],
        &["merge", "-q", "autre"],
        &["restore", "--source=HEAD", "--", "a"],
        &["checkout-index", "-f", "--", "a"],
    ];
    for args in ecrivent {
        assert!(porte(args), "{args:?} écrit des fichiers sans les fins de ligne du commit");
    }
    let lisent: [&[&str]; 5] = [
        &["worktree", "remove", "x"],
        &["add", "-A"],
        &["status", "--porcelain"],
        &["diff", "--name-only"],
        &["merge-base", "a", "b"],
    ];
    for args in lisent {
        assert!(!porte(args), "{args:?} lit le travail d'une main : il suit les réglages de la personne");
    }
}

/// Le SHA-256 de ces octets, en hexadécimaux.
fn sha(octets: &str) -> String {
    hex(&sha256(octets.as_bytes()))
}

/// Commite l'index du dépôt et rend le sha du commit.
fn commiter(dir: &Path) -> String {
    git(dir, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "x"]);
    git(dir, &["rev-parse", "HEAD"])
}

#[test]
fn la_lecture_d_un_fichier_epingle_dit_ce_que_git_garde_dans_l_index_et_dans_un_commit() {
    let dir = depot("empreinte-lue");
    ecrire(&dir, "a.txt", "a\n");
    ecrire(&dir, "src/b.txt", "b\n");
    git(&dir, &["add", "."]);
    // Dans l'index, avant tout commit.
    let lu = |arbre, chemin: &str| empreinte_gardee(&dir, arbre, chemin, BORNE_EMPREINTE);
    assert_eq!(lu(Arbre::Index, "a.txt"), Ok(Gardee::Empreinte(sha("a\n"))));
    assert_eq!(lu(Arbre::Index, "src/b.txt"), Ok(Gardee::Empreinte(sha("b\n"))));
    assert_eq!(lu(Arbre::Index, "absent.txt"), Ok(Gardee::Absent));
    // Un dossier n'est pas un fichier : l'index n'a pas d'entrée à son nom.
    assert_eq!(lu(Arbre::Index, "src"), Ok(Gardee::Absent));
    // Dans un commit, les mêmes réponses ; le fichier de l'index que le commit n'a pas encore est absent.
    let commit = commiter(&dir);
    assert_eq!(lu(Arbre::Commit(&commit), "a.txt"), Ok(Gardee::Empreinte(sha("a\n"))));
    assert_eq!(lu(Arbre::Commit(&commit), "src/b.txt"), Ok(Gardee::Empreinte(sha("b\n"))));
    assert_eq!(lu(Arbre::Commit(&commit), "absent.txt"), Ok(Gardee::Absent));
    assert_eq!(lu(Arbre::Commit(&commit), "src"), Ok(Gardee::PasOrdinaire("040000".into())));
    // Ce que git garde, pas le disque : le fichier du disque change, l'index et le commit gardent leurs octets.
    ecrire(&dir, "a.txt", "changé\n");
    assert_eq!(lu(Arbre::Index, "a.txt"), Ok(Gardee::Empreinte(sha("a\n"))));
    assert_eq!(lu(Arbre::Commit(&commit), "a.txt"), Ok(Gardee::Empreinte(sha("a\n"))));
    // Un fichier exécutable est ordinaire.
    git(&dir, &["update-index", "--chmod=+x", "src/b.txt"]);
    assert_eq!(lu(Arbre::Index, "src/b.txt"), Ok(Gardee::Empreinte(sha("b\n"))));
    // Un sous-dépôt n'est pas un fichier ordinaire, et rien n'est lu de lui.
    let objet = "1111111111111111111111111111111111111111";
    git(&dir, &["update-index", "--add", "--cacheinfo", &format!("160000,{objet},sous")]);
    assert_eq!(lu(Arbre::Index, "sous"), Ok(Gardee::PasOrdinaire("160000".into())));
    let _ = fs::remove_dir_all(&dir);
}

// Sous Unix seulement : git pour Windows refuse d'inscrire dans l'index une entrée nommée `:(icase)A.txt`
// (« error: Invalid path »), car un `:` n'est pas un nom de fichier sous Windows.
#[cfg(unix)]
#[test]
fn la_lecture_d_un_fichier_epingle_lit_le_chemin_a_la_lettre_meme_quand_il_ressemble_a_une_magie() {
    let dir = depot("empreinte-lue-magie");
    ecrire(&dir, "a.txt", "a\n");
    ecrire(&dir, "motif.txt", "le motif\n");
    git(&dir, &["add", "a.txt"]);
    // Une entrée dont le nom est une magie de pathspec, posée dans l'index sans fichier du disque : lu comme magie,
    // `:(icase)A.txt` désignerait `a.txt`.
    let motif = git(&dir, &["hash-object", "-w", "motif.txt"]);
    git(&dir, &["update-index", "--add", "--cacheinfo", &format!("100644,{motif},:(icase)A.txt")]);
    let lu = |arbre, chemin: &str| empreinte_gardee(&dir, arbre, chemin, BORNE_EMPREINTE);
    // Le chemin se lit à la lettre : `:(icase)A.txt` est le nom d'une entrée, pas une magie.
    assert_eq!(lu(Arbre::Index, ":(icase)A.txt"), Ok(Gardee::Empreinte(sha("le motif\n"))));
    assert_eq!(lu(Arbre::Index, ":(icase)a.txt"), Ok(Gardee::Absent));
    // Dans un commit, les mêmes réponses.
    let commit = commiter(&dir);
    assert_eq!(lu(Arbre::Commit(&commit), ":(icase)A.txt"), Ok(Gardee::Empreinte(sha("le motif\n"))));
    assert_eq!(lu(Arbre::Commit(&commit), ":(icase)a.txt"), Ok(Gardee::Absent));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn la_lecture_d_un_fichier_epingle_rend_trop_lourd_un_fichier_de_plus_que_la_borne() {
    let dir = depot("empreinte-borne");
    ecrire(&dir, "a.txt", "abcd\n");
    git(&dir, &["add", "."]);
    let commit = commiter(&dir);
    for arbre in [Arbre::Index, Arbre::Commit(&commit)] {
        // Cinq octets : la borne de quatre ne les prend pas, celle de cinq oui.
        assert_eq!(empreinte_gardee(&dir, arbre, "a.txt", 4), Ok(Gardee::TropLourd), "{arbre:?}");
        assert_eq!(empreinte_gardee(&dir, arbre, "a.txt", 5), Ok(Gardee::Empreinte(sha("abcd\n"))), "{arbre:?}");
    }
    assert_eq!(BORNE_EMPREINTE, 67_108_864);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn un_git_qui_echoue_n_est_pas_un_fichier_absent_pour_la_lecture_d_un_fichier_epingle() {
    let dir = depot("empreinte-git-echoue");
    ecrire(&dir, "a.txt", "a\n");
    git(&dir, &["add", "."]);
    commiter(&dir);
    let inconnu = "0123456789abcdef0123456789abcdef01234567";
    let vu = empreinte_gardee(&dir, Arbre::Commit(inconnu), "a.txt", BORNE_EMPREINTE);
    assert!(vu.as_ref().is_err_and(|erreur| erreur.contains("ls-tree")), "{vu:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn la_lecture_d_un_fichier_epingle_ne_lit_rien_hors_du_bac_par_un_lien_symbolique() {
    let dir = depot("empreinte-liens");
    // Hors du bac : un fichier dont l'empreinte ne doit paraître nulle part.
    let dehors = neuf("empreinte-liens-dehors");
    fs::create_dir_all(&dehors).unwrap();
    ecrire(&dehors, "secret.txt", "secret\n");
    let secret = sha("secret\n");
    // Un lien symbolique à la place du fichier : git l'a en mode 120000, et rien n'est lu de ce qu'il vise.
    assert!(lier(&dehors.join("secret.txt"), &dir.join("lien.txt")));
    // Un fichier derrière un dossier qui est un lien vers un dossier hors du bac : git n'a aucune entrée à ce chemin.
    assert!(lier(&dehors, &dir.join("dossier")));
    git(&dir, &["add", "."]);
    let commit = commiter(&dir);
    for arbre in [Arbre::Index, Arbre::Commit(&commit)] {
        let lien = empreinte_gardee(&dir, arbre, "lien.txt", BORNE_EMPREINTE);
        assert_eq!(lien, Ok(Gardee::PasOrdinaire("120000".into())), "{arbre:?}");
        let derriere = empreinte_gardee(&dir, arbre, "dossier/secret.txt", BORNE_EMPREINTE);
        assert_eq!(derriere, Ok(Gardee::Absent), "{arbre:?}");
        let dit = format!("{lien:?} {derriere:?}");
        assert!(!dit.contains(&secret), "{dit}");
    }
    // Le fichier visé existe bien sur le disque, derrière le lien : la lecture par le disque l'aurait trouvé.
    assert_eq!(fs::read_to_string(dir.join("dossier/secret.txt")).unwrap(), "secret\n");
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dehors);
}

#[test]
fn l_entree_de_l_index_dit_le_mode_et_l_objet_d_un_fichier_ordinaire_et_rien_d_un_absent() {
    let dir = depot("entree-index");
    ecrire(&dir, "a.txt", "a\n");
    ecrire(&dir, "src/b.txt", "b\n");
    git(&dir, &["add", "."]);
    let objet = git(&dir, &["hash-object", "a.txt"]);
    assert_eq!(entree_de_l_index(&dir, "a.txt"), Ok(Some(("100644".to_string(), objet.clone()))));
    assert_eq!(objet.len(), 40, "un objet git : {objet}");
    // Un chemin sous un dossier se lit à son nom entier ; absent, un dossier, un préfixe : aucune entrée.
    let objet_b = git(&dir, &["hash-object", "src/b.txt"]);
    assert_eq!(entree_de_l_index(&dir, "src/b.txt"), Ok(Some(("100644".to_string(), objet_b))));
    for chemin in ["absent.txt", "src", "a.tx", "a.txt/b"] {
        assert_eq!(entree_de_l_index(&dir, chemin), Ok(None), "{chemin}");
    }
    // Ce que git garde, pas le disque : le fichier du disque change, l'entrée de l'index reste.
    ecrire(&dir, "a.txt", "changé\n");
    assert_eq!(entree_de_l_index(&dir, "a.txt").unwrap().map(|(_, objet)| objet), Some(objet));
    // Un sous-dépôt a son mode, que l'appelant juge : elle ne le juge pas.
    let sous = "1111111111111111111111111111111111111111";
    git(&dir, &["update-index", "--add", "--cacheinfo", &format!("160000,{sous},sous")]);
    assert_eq!(entree_de_l_index(&dir, "sous"), Ok(Some(("160000".to_string(), sous.to_string()))));
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn l_entree_de_l_index_dit_le_mode_d_un_executable_et_d_un_lien_symbolique() {
    let dir = depot("entree-index-modes");
    ecrire(&dir, "outil.sh", "echo\n");
    assert!(lier(Path::new("outil.sh"), &dir.join("lien.sh")));
    git(&dir, &["add", "."]);
    git(&dir, &["update-index", "--chmod=+x", "outil.sh"]);
    let objet = git(&dir, &["hash-object", "outil.sh"]);
    assert_eq!(entree_de_l_index(&dir, "outil.sh"), Ok(Some(("100755".to_string(), objet))));
    // Le lien : git garde le texte de sa cible, en mode 120000, et rien n'est lu de ce qu'il vise.
    let (mode, cible) = entree_de_l_index(&dir, "lien.sh").unwrap().unwrap();
    assert_eq!(mode, "120000");
    assert_eq!(git(&dir, &["cat-file", "blob", &cible]), "outil.sh");
    let _ = fs::remove_dir_all(&dir);
}

// Sous Unix seulement, comme `la_lecture_d_un_fichier_epingle_lit_le_chemin_a_la_lettre_…` : un nom à magie de pathspec
// ne s'inscrit pas dans l'index sous Windows.
#[cfg(unix)]
#[test]
fn l_entree_de_l_index_lit_le_chemin_a_la_lettre_meme_quand_il_ressemble_a_une_magie() {
    let dir = depot("entree-index-magie");
    ecrire(&dir, "a.txt", "a\n");
    ecrire(&dir, "motif.txt", "le motif\n");
    git(&dir, &["add", "a.txt"]);
    let motif = git(&dir, &["hash-object", "-w", "motif.txt"]);
    git(&dir, &["update-index", "--add", "--cacheinfo", &format!("100644,{motif},:(icase)A.txt")]);
    assert_eq!(entree_de_l_index(&dir, ":(icase)A.txt"), Ok(Some(("100644".to_string(), motif))));
    assert_eq!(entree_de_l_index(&dir, ":(icase)a.txt"), Ok(None));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn l_entree_de_l_index_refuse_un_git_qui_echoue_ou_un_conflit() {
    let dir = depot("entree-index-erreurs");
    ecrire(&dir, "a.txt", "base\n");
    git(&dir, &["add", "."]);
    commiter(&dir);
    // Un bac que git ne lit pas : une erreur, jamais une absence.
    let erreur = entree_de_l_index(&dir.join("absent"), "a.txt").unwrap_err();
    assert!(erreur.contains("ls-files"), "{erreur}");
    // Un conflit : trois entrées (une par étape) au même chemin.
    git(&dir, &["checkout", "-q", "-b", "autre"]);
    ecrire(&dir, "a.txt", "autre\n");
    commiter_tout(&dir);
    git(&dir, &["checkout", "-q", "-"]);
    ecrire(&dir, "a.txt", "ici\n");
    commiter_tout(&dir);
    let fusion = geste(&dir, &["merge", "-q", "autre"]).output().unwrap();
    assert!(!fusion.status.success(), "la fusion devait buter sur un conflit");
    let stages = git(&dir, &["ls-files", "-s", "a.txt"]);
    assert_eq!(stages.lines().count(), 3, "le conflit a trois étapes : {stages}");
    let erreur = entree_de_l_index(&dir, "a.txt").unwrap_err();
    assert!(erreur.contains("more than one entry") && erreur.contains("\"a.txt\""), "{erreur}");
    let _ = fs::remove_dir_all(&dir);
}

/// Commite tout ce que le dépôt suit.
fn commiter_tout(dir: &Path) {
    git(dir, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-a", "-m", "x"]);
}

// Les tests du dépôt visé (ses racines, le dossier de Kraken hors de lui), à part : `depot` y nomme l'aide des tests
// qui pose un dépôt sous une racine, pas `depot_neuf`.
mod racines;

#[test]
fn un_skill_qui_est_un_lien_n_est_pas_suivi_et_se_refuse_comme_une_lecon() {
    // Git garde d'un lien le chemin qu'il vise, pas le texte d'en face : sa première ligne n'est pas `---`. L'entrée se
    // pose à l'index, sans lien sur le disque, que Windows ne laisse pas toujours poser.
    let depot = depot("skill-lien");
    ecrire(&depot, "ailleurs/des.md", "---\nname: des\ndescription: Lancer un dé.\n---\n");
    ecrire(&depot, "cible", "../../../ailleurs/des.md");
    git(&depot, &["add", "ailleurs"]);
    let objet = git(&depot, &["hash-object", "-w", "cible"]);
    let chemin = ".agents/skills/des/SKILL.md";
    git(&depot, &["update-index", "--add", "--cacheinfo", &format!("120000,{},{chemin}", objet.trim())]);
    commiter(&depot);
    let refus = lecons_du_commit(&depot, "HEAD").unwrap_err();
    assert_eq!(refus.code, Code::LeconMalFormee);
    assert!(refus.preuve.starts_with(&format!("{chemin}: line 1: ")), "{refus}");
    let _ = fs::remove_dir_all(&depot);
}

#[test]
fn une_fusion_ne_deplace_aucun_fichier_en_silence_quoi_que_la_configuration_dise() {
    // Une branche vide `outils/` dans `.agents/` ; l'autre ajoute `outils/hooks.json`. Aucune ne touche un chemin
    // protégé, et git, à qui la personne demande de suivre les dossiers renommés, en ferait `.agents/hooks.json`.
    for demande in ["true", "conflict", "false"] {
        let depot = depot(&format!("dossier-renomme-{demande}"));
        git(&depot, &["config", "merge.directoryRenames", demande]);
        // Sans le suivi des renommés, que la machine de l'essai peut couper, git ne verrait aucun dossier renommé.
        git(&depot, &["config", "merge.renames", "true"]);
        for n in 1..4 {
            ecrire(&depot, &format!("outils/f{n}.md"), &format!("fichier {n}\nune ligne\nune autre\n"));
        }
        git(&depot, &["add", "-A"]);
        commiter_tout(&depot);
        let base = git(&depot, &["rev-parse", "HEAD"]);
        fs::create_dir(depot.join(".agents")).unwrap();
        for n in 1..4 {
            git(&depot, &["mv", &format!("outils/f{n}.md"), &format!(".agents/f{n}.md")]);
        }
        commiter_tout(&depot);
        let tete = git(&depot, &["rev-parse", "HEAD"]);
        git(&depot, &["checkout", "-q", "-b", "autre", base.trim()]);
        ecrire(&depot, "outils/hooks.json", "{}\n");
        git(&depot, &["add", "-A"]);
        commiter_tout(&depot);
        git(&depot, &["checkout", "-q", "--detach", tete.trim()]);
        let fusion = faire(geste(&depot, &["merge", "-q", "--no-ff", "--no-log", "-m", "b", "autre"]));
        assert!(fusion.is_err(), "{demande} : git fusionne sans rien dire");
        assert_eq!(git(&depot, &["rev-parse", "HEAD"]), tete, "{demande} : rien n'est fusionné");
        // Le conflit nomme le fichier, que le refus 7007 dira.
        let en_conflit = faire(geste(&depot, &["diff", "--name-only", "--diff-filter=U"])).unwrap();
        assert_eq!(en_conflit.trim(), ".agents/hooks.json", "{demande}");
        let _ = fs::remove_dir_all(&depot);
    }
}
