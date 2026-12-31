//! Ce que le mur d'une main entière (`sorte = commande`) ferme, sur une racine de papier.

use super::*;

#[test]
fn la_racine_se_ferme_sauf_le_systeme_et_ce_qui_est_ouvert() {
    let systeme = ["/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/usr", "/etc", "/dev", "/proc", "/sys"];
    assert_eq!(DU_SYSTEME[..], systeme[..], "la liste du système, en entier");
    // `/etcetera` et `/gnu` : un nom du système n'est qu'un début du premier, et l'autre n'est d'aucune liste.
    let reste = ["/etcetera", "/gnu", "/home", "/nix", "/opt", "/swap.img", "/var"];
    let racine = chemins(&[&systeme[..], &reste[..]].concat());
    assert_eq!(racine_fermee(&racine, &[]), chemins(&reste));
    // Le chemin exact, avec ou sans barre finale ; un chemin plus profond laisse son dossier fermé.
    let ouverts = chemins(&["/opt/", "/var/lib"]);
    assert_eq!(racine_fermee(&racine, &ouverts), chemins(&["/etcetera", "/gnu", "/home", "/nix", "/swap.img", "/var"]));
}

#[test]
fn un_lien_que_le_profil_nomme_sous_un_dossier_ferme_est_recree_dans_le_mur() {
    let entrees = [
        ("/opt", "/opt", true),
        ("/srv/maison", "/srv/maison", true),
        ("/opt/node", "/opt/node-v22", true),
        ("/usr/local/outil", "/opt/outil-3", true),
        ("/opt/droit", "/opt/droit", true),
        ("/srv/maison/ouvert", "/srv/maison/ouvert", true),
        ("/srv/maison/ouvert/python", "/usr/bin/python3", false),
        ("/bac", "/bac", true),
    ];
    let disque = Faux(entrees.map(|(nomme, reel, dossier)| (nomme.into(), reel.into(), dossier)).to_vec());
    let (fermes, ecrits) = (chemins(&["/opt", "~"]), chemins(&["/bac"]));
    let lus =
        chemins(&["/opt/node", "/usr/local/outil", "/opt/droit", "~/ouvert", "~/ouvert/python", "/opt/absent", "/bac"]);
    let jouer = |liens| {
        let regles = Regles {
            maison: Path::new("/srv/maison"),
            fermes: &fermes,
            lus: &lus,
            ecrits: &ecrits,
            refuses: &[],
            bac: Path::new("/bac"),
            liens,
            tenus: false,
            toujours: &[],
        };
        lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap())
    };
    // Le seul lien caché : les autres chemins sont le leur, hors d'un dossier fermé, ou dans un dossier rouvert.
    let avec = jouer(true);
    let lien = ["--symlink", "/opt/node-v22", "/opt/node"];
    let place = place(&avec, &lien).unwrap_or_else(|| panic!("{avec:?}"));
    assert_eq!(avec.iter().filter(|argument| *argument == "--symlink").count(), 1, "{avec:?}");
    // Après la fermeture du dossier, qui l'effacerait.
    assert!(place > super::place(&avec, &["--tmpfs", "/opt"]).unwrap());
    // Sans cette règle, celle d'un profil Claude Code, le mur est le même à ce lien près.
    let sans: Vec<String> = [&avec[..place], &avec[place + lien.len()..]].concat();
    assert_eq!(jouer(false), sans);
}

#[test]
fn un_lien_vers_un_chemin_que_rien_n_ouvre_n_est_pas_recree() {
    // `lecture` ouvre un dossier où vit un lien, et nomme un lien mort. Ni l'un ni l'autre ne mène hors du mur : seul
    // un chemin que le profil nomme se recrée, vers un chemin que ce même nom a déjà ouvert.
    let entrees = [
        ("/srv/maison", "/srv/maison", true),
        ("/srv/maison/ouvert", "/srv/maison/ouvert", true),
        ("/srv/maison/ouvert/ailleurs", "/srv/maison/ferme", true),
        ("/srv/maison/ferme", "/srv/maison/ferme", true),
        ("/bac", "/bac", true),
    ];
    let disque = Faux(entrees.map(|(nomme, reel, dossier)| (nomme.into(), reel.into(), dossier)).to_vec());
    let regles = Regles {
        maison: Path::new("/srv/maison"),
        fermes: &chemins(&["~"]),
        lus: &chemins(&["~/ouvert", "~/mort", "/bac"]),
        ecrits: &chemins(&["/bac"]),
        refuses: &[],
        bac: Path::new("/bac"),
        liens: true,
        tenus: false,
        toujours: &[],
    };
    let mur = lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap());
    assert!(!mur.iter().any(|argument| argument == "--symlink" || argument.contains("ferme")), "{mur:?}");
}

#[test]
fn un_lien_se_recree_une_fois_quelle_que_soit_sa_forme_et_porte_ce_qui_est_dessous() {
    let entrees = [
        ("/opt", "/opt", true),
        ("/opt/node", "/opt/node-v22", true),
        ("/opt/node/", "/opt/node-v22", true),
        ("/opt/node/lib", "/opt/node-v22/lib", true),
        ("/bac", "/bac", true),
    ];
    let disque = Faux(entrees.map(|(nomme, reel, dossier)| (nomme.into(), reel.into(), dossier)).to_vec());
    for lus in [&["/opt/node/lib", "/opt/node/", "/opt/node"][..], &["/opt/node/"], &["/opt/node", "/opt/node/lib"]] {
        let regles = Regles {
            maison: Path::new("/srv/maison"),
            fermes: &chemins(&["/opt"]),
            lus: &chemins(&[lus, &["/bac"]].concat()),
            ecrits: &chemins(&["/bac"]),
            refuses: &[],
            bac: Path::new("/bac"),
            liens: true,
            tenus: false,
            toujours: &[],
        };
        let mur = lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap());
        let liens: Vec<_> = mur.iter().skip_while(|argument| *argument != "--symlink").take(3).collect();
        assert_eq!(liens, ["--symlink", "/opt/node-v22", "/opt/node"], "{lus:?} : {mur:?}");
        assert_eq!(mur.iter().filter(|argument| *argument == "--symlink").count(), 1, "{lus:?} : {mur:?}");
    }
}

/// Le mur d'un disque de papier où `/home/x` est le dossier personnel, sous ces règles, `tenus` compris.
fn mur_tenu(fermes: &[&str], lus: &[&str], ecrits: &[&str], tenus: bool) -> Result<Vec<String>, String> {
    let fichier = |chemin: &str| chemin.ends_with(".conducteur") || chemin.ends_with(".jeton");
    let connus = fermes.iter().chain(lus).chain(ecrits).map(|chemin| chemin.replace('~', "/home/x"));
    // `/lien` mène au dossier où vit celui de Lydite.
    let reel = |chemin: &str| chemin.replace("/lien", "/home/x/.local/state");
    let disque = Faux(connus.map(|chemin| (chemin.clone(), reel(&chemin), !fichier(&chemin))).collect());
    let regles = Regles {
        maison: Path::new("/home/x"),
        fermes: &chemins(fermes),
        lus: &chemins(lus),
        ecrits: &chemins(ecrits),
        refuses: &[],
        bac: Path::new("/bac"),
        liens: true,
        tenus,
        toujours: &[],
    };
    arguments(&regles, |chemin| disque.sonder(chemin)).map(|natif| lignes(&natif))
}

/// Les dossiers en mémoire de ce mur, dans l'ordre où ils se posent, et tout le reste de ses arguments.
fn en_memoire(mur: &[String]) -> (Vec<&str>, Vec<&str>) {
    let pose = |i: usize| mur[i] == "--tmpfs";
    let dossiers = (0..mur.len()).filter(|&i| pose(i)).map(|i| mur[i + 1].as_str()).collect();
    let reste = (0..mur.len()).filter(|&i| !pose(i) && !(i > 0 && pose(i - 1))).map(|i| mur[i].as_str()).collect();
    (dossiers, reste)
}

#[test]
fn chaque_dossier_qui_mene_a_un_chemin_ouvert_est_un_montage() {
    // Un conducteur et un bac dans le dossier de Lydite, un agent dans deux dossiers du sien, et un dossier qui ne
    // s'ouvre qu'en écriture.
    let (copie, bac) = ("~/.local/state/lydite/verif.conducteur", "~/.local/state/lydite/bacs/a");
    let fermes = ["/home", "~", "~/.local/state/lydite"];
    let lus = [bac, "~/.agent/code/v1", "~/.local/outil", copie];
    let mur = |fermes: &[&str], lus: &[&str], tenus| mur_tenu(fermes, lus, &[bac, "~/.sortie/a"], tenus).unwrap();
    let (sans, avec) = (mur(&fermes, &lus, false), mur(&fermes, &lus, true));
    // Sans la règle, les dossiers fermés seuls, dans leur ordre.
    assert_eq!(en_memoire(&sans).0, ["/home", "/home/x", "/home/x/.local/state/lydite"]);
    let tenus = [
        "/home",
        "/home/x",
        "/home/x/.agent",
        "/home/x/.agent/code",
        "/home/x/.local",
        "/home/x/.local/state",
        "/home/x/.local/state/lydite",
        "/home/x/.local/state/lydite/bacs",
        "/home/x/.sortie",
    ];
    assert_eq!(en_memoire(&avec).0, tenus);
    // Rien d'autre ne change, et tout ce qui s'ouvre se monte après eux.
    assert_eq!(en_memoire(&avec).1, en_memoire(&sans).1);
    let dernier = place(&avec, &["--tmpfs", tenus[8]]).unwrap();
    assert!(dernier < (13..avec.len()).find(|&i| avec[i] == "--ro-bind").unwrap(), "{avec:?}");
    // Nommé par un lien, c'est son chemin réel qui se tient.
    let par_un_lien = [bac, "~/.agent/code/v1", "~/.local/outil", "/lien/lydite/verif.conducteur"];
    assert_eq!(en_memoire(&mur(&fermes, &par_un_lien, true)).0, tenus);
    // Un fichier fermé dessous n'est pas un dossier : il reste caché, et rien ne le pose.
    let jeton = [&fermes[..], &["/home/x/.local/share/a.jeton"]].concat();
    assert_eq!(en_memoire(&mur(&jeton, &lus, true)).0, tenus);
}

#[test]
fn les_dossiers_qui_menent_au_nom_d_un_lien_recree_sont_tenus_aussi() {
    let entrees = [("/opt", "/opt"), ("/opt/a/b/node", "/opt/v/node-22"), ("/bac", "/bac")];
    let disque = Faux(entrees.map(|(nomme, reel)| (nomme.into(), reel.into(), true)).to_vec());
    let regles = Regles {
        maison: Path::new("/home/x"),
        fermes: &chemins(&["/opt"]),
        lus: &chemins(&["/opt/a/b/node", "/bac"]),
        ecrits: &chemins(&["/bac"]),
        refuses: &[],
        bac: Path::new("/bac"),
        liens: true,
        tenus: true,
        toujours: &[],
    };
    let natif = arguments(&regles, |chemin| disque.sonder(chemin)).unwrap();
    let mur = lignes(&natif);
    assert_eq!(en_memoire(&mur).0, ["/opt", "/opt/a", "/opt/a/b", "/opt/v"]);
    // Le lien se recrée dans le dernier, qui l'effacerait s'il venait après ; il se rend, pour qu'on le dise.
    let lien = place(&mur, &["--symlink", "/opt/v/node-22", "/opt/a/b/node"]).unwrap();
    assert!(place(&mur, &["--tmpfs", "/opt/a/b"]).unwrap() < lien);
    assert_eq!(natif.liens, [("/opt/a/b/node".into(), "/opt/v/node-22".into())]);
}

#[test]
fn un_dossier_ouvert_sur_le_chemin_d_un_autre_ne_recoit_rien_de_plus() {
    // `b` est ouvert, donc déjà un montage ; `c`, dessous, est le sien. Seul `a`, en mémoire, se tient.
    let mur = |lus: &[&str]| mur_tenu(&["~"], lus, &[], true).unwrap();
    assert_eq!(en_memoire(&mur(&["~/.a/b", "~/.a/b/c/verif.conducteur"])).0, ["/home/x", "/home/x/.a"]);
    // Hors de tout dossier fermé, rien : la racine est en lecture seule.
    assert_eq!(en_memoire(&mur(&["/srv/x/verif.conducteur"])).0, ["/home/x"]);
}

#[test]
fn un_dossier_ferme_n_en_recouvre_pas_un_autre_quand_les_chemins_sont_tenus() {
    // Un dossier de connexion fermé après celui de Lydite, qu'il contient : dans cet ordre, celui du mur d'une preuve,
    // il recouvre celui-ci, qu'on n'y voit pas. Tenus, les deux se voient, vides.
    let (fermes, lus) = (["~", "~/.claude/lydite", "~/.claude"], ["~/.claude/lydite/verif.conducteur"]);
    let mur = |tenus| mur_tenu(&fermes, &lus, &[], tenus).unwrap();
    assert_eq!(en_memoire(&mur(false)).0, ["/home/x", "/home/x/.claude/lydite", "/home/x/.claude"]);
    assert_eq!(en_memoire(&mur(true)).0, ["/home/x", "/home/x/.claude", "/home/x/.claude/lydite"]);
    // Le dossier personnel à côté de celui de Lydite, sous un même dossier que rien ne ferme : chacun a le sien.
    let mur = mur_tenu(&["/data", "/data/u/x", "/data/u/lydite"], &["/data/u/lydite/verif.conducteur"], &[], true);
    assert_eq!(en_memoire(&mur.unwrap()).0, ["/data", "/data/u", "/data/u/lydite", "/data/u/x"]);
}

#[test]
fn un_chemin_ecrit_n_en_contient_pas_un_autre_quand_les_chemins_sont_tenus() {
    // Entre les deux, les dossiers seraient ceux du disque, que la main écrit.
    for (lus, ecrits) in [
        (&["/bac", "/bac/outil/agent"][..], &["/bac"][..]),
        (&["/bac"], &["/bac", "/bac/temporaire"]),
        (&["/ailleurs"], &["/ailleurs/x/bac", "/ailleurs/x"]),
    ] {
        let erreur = mur_tenu(&["~"], lus, ecrits, true).unwrap_err();
        assert!(erreur.starts_with("the hand writes /") && erreur.contains(" out of `lecture`"), "{erreur}");
        // Le mur d'une preuve et celui de Claude Code se forment comme avant.
        assert!(mur_tenu(&["~"], lus, ecrits, false).is_ok(), "{lus:?}");
    }
    // Le bac, lu et écrit, ne se contient pas ; ni un voisin dont le nom commence comme le sien.
    assert!(mur_tenu(&["~"], &["/bac", "/bac-voisin"], &["/bac"], true).is_ok());
    // Un chemin lu qui contient un chemin écrit reste permis : la main n'y renomme rien.
    assert!(mur_tenu(&["~"], &["/srv", "/srv/x/bac"], &["/srv/x/bac"], true).is_ok());
}
