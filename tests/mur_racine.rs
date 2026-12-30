//! La racine que voit une main entière (`sorte = commande`) : le système, et ce que le profil nomme. Les arguments du
//! mur se comparent à la racine de la machine qui joue. Un profil Claude Code garde son mur.
#![cfg(unix)]

#[path = "bancs/mur_entier.rs"]
#[allow(dead_code)]
mod banc;

use banc::Banc;
use std::fs;
use std::path::{Path, PathBuf};

/// Les entrées de la racine qui sont du système : elles seules restent lisibles.
const DU_SYSTEME: [&str; 11] = ["bin", "sbin", "lib", "lib32", "lib64", "libx32", "usr", "etc", "dev", "proc", "sys"];

/// Les entrées de la racine de cette machine, sans les liens : (chemin, dossier).
fn racine() -> Vec<(PathBuf, bool)> {
    let entrees = fs::read_dir("/").unwrap().map(|entree| entree.unwrap());
    let genre = |entree: &fs::DirEntry| entree.file_type().unwrap();
    entrees.filter(|e| !genre(e).is_symlink()).map(|e| (e.path(), genre(&e).is_dir())).collect()
}

/// Où est, dans ces arguments, l'option `option` posée sur `chemin` (sa destination) ; `None` si elle n'y est pas.
fn place(mur: &[String], option: &str, chemin: &Path) -> Option<usize> {
    let chemin = chemin.to_str().unwrap();
    let sur = |i: usize| match option {
        "--tmpfs" => mur[i + 1] == chemin,
        _ => mur.get(i + 2).is_some_and(|dest| dest == chemin),
    };
    (0..mur.len() - 1).rfind(|&i| mur[i] == option && sur(i))
}

/// Le premier montage qui n'est pas celui de la racine ni une fermeture : tout ce qui se rouvre vient à partir de là.
fn premiere_ouverture(mur: &[String]) -> usize {
    let ouvre = |i: &usize| ["--ro-bind", "--bind"].contains(&mur[*i].as_str()) && mur[i + 1] != "/dev/null";
    (0..mur.len() - 2).filter(ouvre).find(|&i| mur[i + 1] != "/").unwrap()
}

#[test]
fn tout_ce_qui_n_est_pas_du_systeme_se_ferme_avant_que_rien_ne_se_rouvre() {
    let banc = Banc::neuf();
    // Sans domaine, puis avec : une main entière en a toujours un.
    let murs = ["", "reseau = exemple.test\n"].map(|lignes| banc.relever(&banc.entier(lignes)).murs).concat();
    for mur in &murs {
        let ouverture = premiere_ouverture(mur);
        let personnel = place(mur, "--tmpfs", &banc.racine.join("humain")).expect("le dossier personnel se ferme");
        let mut fermees = 0;
        for (chemin, dossier) in racine() {
            let nom = chemin.file_name().unwrap().to_str().unwrap().to_string();
            let ferme = if dossier { place(mur, "--tmpfs", &chemin) } else { place(mur, "--ro-bind", &chemin) };
            if DU_SYSTEME.contains(&nom.as_str()) {
                assert_eq!(ferme, None, "{} est du système", chemin.display());
                continue;
            }
            let ferme = ferme.unwrap_or_else(|| panic!("{} reste ouvert : {mur:?}", chemin.display()));
            if dossier {
                assert!(ferme < ouverture, "{} se ferme après une ouverture", chemin.display());
                assert!(ferme < personnel, "{} se ferme après `~/`, et le recouvrirait", chemin.display());
            } else {
                // Si cette machine n'a aucun fichier à sa racine, seul `branchements/natif/tests/entier.rs` les essaie.
                assert_eq!(mur[ferme + 1], "/dev/null", "{} se rouvre", chemin.display());
            }
            fermees += 1;
        }
        // `/tmp`, où vit le banc, `/var`, `/home` : une machine ordinaire a au moins ceux-là.
        assert!(fermees >= 3, "la racine de cette machine n'a rien à fermer : l'essai ne prouve rien");
        // Le bac et le git commun, sous un dossier fermé, se rouvrent.
        let bac = PathBuf::from(&mur[(0..mur.len()).find(|&i| mur[i] == "--bind").unwrap() + 1]);
        assert!(bac.starts_with(&banc.racine), "{}", bac.display());
        assert!(place(mur, "--ro-bind", &banc.racine.join("depot").join(".git")).is_some());
    }
}

#[test]
fn une_lecture_qui_nomme_un_dossier_de_la_racine_l_ouvre_et_lui_seul() {
    let banc = Banc::neuf();
    // Un dossier de la racine de cette machine, hors du système et hors de ce que le banc emploie.
    let sous_le_banc = |chemin: &Path| banc.racine.starts_with(chemin);
    let libres: Vec<PathBuf> = racine()
        .into_iter()
        .filter(|(chemin, dossier)| *dossier && !sous_le_banc(chemin))
        .map(|(chemin, _)| chemin)
        .filter(|chemin| !DU_SYSTEME.contains(&chemin.file_name().unwrap().to_str().unwrap()))
        .collect();
    let nomme = libres.first().expect("un dossier de la racine hors du système").clone();
    // Écrit tel quel, puis avec une barre de fin : le même dossier.
    for ecrit in [nomme.display().to_string(), format!("{}/", nomme.display())] {
        let releve = banc.relever(&banc.entier(&format!("lecture = {ecrit}\n")));
        for mur in &releve.murs {
            assert_eq!(place(mur, "--tmpfs", &nomme), None, "{ecrit} est nommé, et se ferme");
            assert!(place(mur, "--ro-bind", &nomme).is_some(), "{ecrit} est nommé, et ne se monte pas");
            for autre in &libres[1..] {
                assert!(place(mur, "--tmpfs", autre).is_some(), "{} s'ouvre avec {ecrit}", autre.display());
            }
        }
    }
}

#[test]
fn une_lecture_plus_profonde_laisse_son_dossier_de_la_racine_ferme() {
    let banc = Banc::neuf();
    let lu = banc.racine.join("lu");
    fs::create_dir(&lu).unwrap();
    let premier = Path::new("/").join(banc.racine.components().nth(1).unwrap());
    let releve = banc.relever(&banc.entier(&format!("lecture = {}\n", lu.display())));
    for mur in &releve.murs {
        let ferme = place(mur, "--tmpfs", &premier).expect("son dossier de la racine se ferme");
        assert!(place(mur, "--ro-bind", &lu).expect("la lecture se monte") > ferme, "la lecture serait recouverte");
    }
}

#[test]
fn le_mur_d_une_main_claude_code_ne_ferme_aucun_dossier_de_la_racine() {
    let banc = Banc::neuf();
    let releve = banc.relever(&banc.claude(""));
    for mur in &releve.murs {
        // Le dossier personnel, celui de Lydite, ceux de connexion : tous sont dans le banc.
        let fermes = (0..mur.len()).filter(|&i| mur[i] == "--tmpfs").map(|i| Path::new(&mur[i + 1]));
        let fermes: Vec<&Path> = fermes.collect();
        assert!(fermes.contains(&banc.racine.join("humain").as_path()), "{fermes:?}");
        assert!(fermes.iter().all(|ferme| ferme.starts_with(&banc.racine)), "{fermes:?}");
    }
}

/// Ce chemin se voit dans ce mur : le dernier montage posé sur lui, ou au-dessus de lui, n'est pas une fermeture, ni
/// celle d'un dossier (`--tmpfs`) ni celle d'un fichier (`/dev/null`).
fn se_voit(mur: &[String], chemin: &Path) -> bool {
    let dernier = |option: &str| chemin.ancestors().filter_map(|dessus| place(mur, option, dessus)).max();
    let ouvre = dernier("--ro-bind").max(dernier("--bind"));
    ouvre > dernier("--tmpfs") && ouvre.is_some_and(|i| mur[i + 1] != "/dev/null")
}

/// Les dossiers de la racine de cette machine que ce mur ferme.
fn fermes_de_la_racine(mur: &[String]) -> Vec<PathBuf> {
    racine().into_iter().map(|(chemin, _)| chemin).filter(|chemin| place(mur, "--tmpfs", chemin).is_some()).collect()
}

/// Un dossier de la racine de cette machine, hors du système et hors de ce que le banc emploie.
fn dossier_libre(banc: &Banc) -> PathBuf {
    let du_systeme = |chemin: &Path| DU_SYSTEME.contains(&chemin.file_name().unwrap().to_str().unwrap());
    let libre = |chemin: &Path| !banc.racine.starts_with(chemin) && !du_systeme(chemin);
    racine().into_iter().find(|(chemin, dossier)| *dossier && libre(chemin)).expect("un dossier de la racine libre").0
}

/// Les chemins que le mur nomme après ses montages, et qu'il ferme : le fichier du verrou, le second `bwrap`, et, avec
/// un domaine, `lydite-reseau` et son socket. Aucun, sinon rien ne part.
fn nommes_et_fermes(mur: &[String]) -> Vec<String> {
    let montages = mur.iter().position(|argument| argument == "--").unwrap();
    let nommes = mur[montages..mur.len() - 1].iter().filter(|argument| argument.starts_with('/'));
    nommes.filter(|nomme| !se_voit(&mur[..montages], Path::new(nomme))).cloned().collect()
}

#[test]
fn ce_que_le_mur_lance_se_voit_dedans() {
    let banc = Banc::neuf();
    for lignes in ["", "reseau = exemple.test\n"] {
        for mur in &banc.relever(&banc.entier(lignes)).murs {
            assert_eq!(nommes_et_fermes(mur), Vec::<String>::new());
        }
    }
}

#[test]
fn un_dossier_de_lydite_derriere_un_lien_se_voit_aussi() {
    let mut banc = Banc::neuf();
    std::os::unix::fs::symlink(&banc.racine, banc.racine.join("lien")).unwrap();
    let dossier = banc.racine.join("lien").join("l").display().to_string();
    banc.donnees.insert("LYDITE_DOSSIER".into(), dossier.clone());
    for mur in &banc.relever(&banc.entier("")).murs {
        let fermes = nommes_et_fermes(mur);
        assert!(!fermes.iter().any(|ferme| ferme.starts_with(&dossier)), "{fermes:?}");
    }
}

#[test]
fn une_lecture_qui_mene_par_un_lien_a_un_dossier_de_la_racine_l_ouvre() {
    let banc = Banc::neuf();
    let libre = dossier_libre(&banc);
    let tous = fermes_de_la_racine(&banc.relever(&banc.entier("")).murs[0]);
    assert!(tous.contains(&libre));
    // Le lien se nomme par son chemin, ou depuis le dossier personnel : `~/` se déplie avant de se suivre.
    let (lien, personnel) = (banc.racine.join("lien"), banc.racine.join("humain").join("outils"));
    for pose in [&lien, &personnel] {
        std::os::unix::fs::symlink(&libre, pose).unwrap();
    }
    for (ecrit, pose) in [(lien.display().to_string(), &lien), ("~/outils".to_string(), &personnel)] {
        for mur in &banc.relever(&banc.entier(&format!("lecture = {ecrit}\n"))).murs {
            assert!(se_voit(mur, &libre), "{} est nommé par {ecrit}, et se ferme", libre.display());
            let mut fermes = fermes_de_la_racine(mur);
            fermes.push(libre.clone());
            fermes.sort();
            let mut attendus = tous.clone();
            attendus.sort();
            assert_eq!(fermes, attendus, "{ecrit} ouvre autre chose que ce qu'il nomme");
            // Le lien lui-même, sous un dossier fermé, se recrée.
            let recree = ["--symlink".into(), libre.display().to_string(), pose.display().to_string()];
            assert!(mur.windows(3).any(|trois| *trois == recree), "{ecrit} : {mur:?}");
        }
        // Une main Claude Code garde le mur d'avant.
        for mur in &banc.relever(&banc.claude(&format!("lecture = {ecrit}\n"))).murs {
            assert!(!mur.iter().any(|argument| argument == "--symlink"), "{ecrit} : {mur:?}");
        }
    }
}

#[test]
fn un_dossier_nomme_tilde_dans_le_depot_vise_n_ouvre_rien() {
    // Lydite est lancé dans le dépôt visé : un `~/outils` qui s'y lirait mènerait à ce lien, que le dépôt porte.
    let banc = Banc::neuf();
    let libre = dossier_libre(&banc);
    fs::create_dir(banc.racine.join("humain").join("outils")).unwrap();
    let profil = banc.entier("lecture = ~/outils\n");
    let sans = fermes_de_la_racine(&banc.relever(&profil).murs[0]);
    assert!(sans.contains(&libre));
    let tilde = banc.racine.join("depot").join("~");
    fs::create_dir(&tilde).unwrap();
    std::os::unix::fs::symlink(&libre, tilde.join("outils")).unwrap();
    for mur in &banc.relever(&profil).murs {
        assert_eq!(fermes_de_la_racine(mur), sans, "le contenu du dépôt change ce que le mur ferme");
        assert!(!se_voit(mur, &libre), "{}", libre.display());
    }
}
