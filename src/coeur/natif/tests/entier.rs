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
            tenu: None,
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
        tenu: None,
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
            tenu: None,
            toujours: &[],
        };
        let mur = lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap());
        let liens: Vec<_> = mur.iter().skip_while(|argument| *argument != "--symlink").take(3).collect();
        assert_eq!(liens, ["--symlink", "/opt/node-v22", "/opt/node"], "{lus:?} : {mur:?}");
        assert_eq!(mur.iter().filter(|argument| *argument == "--symlink").count(), 1, "{lus:?} : {mur:?}");
    }
}

/// Le mur d'un disque de papier où `/home/x` est le dossier personnel, sous ces règles, `tenu` compris.
fn mur_tenu(fermes: &[&str], lus: &[&str], tenu: Option<&str>) -> Vec<String> {
    let fichier = |chemin: &str| chemin.ends_with(".conducteur") || chemin.ends_with(".jeton");
    let connus = fermes.iter().chain(lus).map(|chemin| chemin.replace('~', "/home/x"));
    // `/lien` mène au dossier où vit celui de Lydite.
    let reel = |chemin: &str| chemin.replace("/lien", "/home/x/.local/state");
    let disque = Faux(connus.map(|chemin| (chemin.clone(), reel(&chemin), !fichier(&chemin))).collect());
    let regles = Regles {
        maison: Path::new("/home/x"),
        fermes: &chemins(fermes),
        lus: &chemins(lus),
        ecrits: &[],
        refuses: &[],
        bac: Path::new("/bac"),
        liens: true,
        tenu: tenu.map(Path::new),
        toujours: &[],
    };
    lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap())
}

/// Les dossiers en mémoire de ce mur, dans l'ordre où ils se posent.
fn en_memoire(mur: &[String]) -> Vec<&str> {
    (0..mur.len()).filter(|&i| mur[i] == "--tmpfs").map(|i| mur[i + 1].as_str()).collect()
}

#[test]
fn chaque_dossier_qui_mene_a_un_chemin_tenu_est_un_montage() {
    let copie = "/home/x/.local/state/lydite/verif.conducteur";
    let (fermes, lus) = (["/home", "~", "~/.local/state/lydite"], ["~/.local/outil", copie]);
    let (sans, avec) = (mur_tenu(&fermes, &lus, None), mur_tenu(&fermes, &lus, Some(copie)));
    let fermes = ["/home", "/home/x", "/home/x/.local/state/lydite"];
    assert_eq!(en_memoire(&sans), fermes);
    // Le dossier de Lydite se repose : `.local`, posé après lui, le recouvrirait.
    let tenus = ["/home/x/.local", "/home/x/.local/state", "/home/x/.local/state/lydite"];
    assert_eq!(en_memoire(&avec), [&fermes[..], &tenus].concat());
    // Nommé par un lien, c'est son chemin réel qui se tient.
    let lien = "/lien/lydite/verif.conducteur";
    assert_eq!(en_memoire(&mur_tenu(&fermes, &[lien], Some(lien))), en_memoire(&avec));
    // Un fichier fermé dessous n'est pas un dossier : il reste caché, et rien ne le pose.
    let jeton = [&fermes[..], &["/home/x/.local/share/a.jeton"]].concat();
    assert_eq!(en_memoire(&mur_tenu(&jeton, &lus, Some(copie))), en_memoire(&avec));
    // Une lecture voisine, sous un dossier ainsi tenu, se monte après lui : elle reste lue. Et rien d'autre ne change.
    let outil = "/home/x/.local/outil";
    assert!(place(&avec, &["--tmpfs", tenus[0]]).unwrap() < place(&avec, &["--ro-bind", outil, outil]).unwrap());
    let debut = place(&avec, &["--tmpfs", tenus[0]]).unwrap();
    assert_eq!([&avec[..debut], &avec[debut + 2 * tenus.len()..]].concat(), sans);
}

#[test]
fn un_dossier_ouvert_sur_le_chemin_tenu_ne_recoit_rien_de_plus() {
    // `b` est ouvert, donc déjà un montage ; `c`, dessous, est le sien. Seul `a`, en mémoire, se tient.
    let copie = "/home/x/.a/b/c/verif.conducteur";
    let mur = mur_tenu(&["~"], &["~/.a/b", copie], Some(copie));
    assert_eq!(en_memoire(&mur), ["/home/x", "/home/x/.a"]);
    assert!(place(&mur, &["--tmpfs", "/home/x/.a"]) < place(&mur, &["--ro-bind", "/home/x/.a/b", "/home/x/.a/b"]));
    // Hors de tout dossier fermé, rien : la racine est en lecture seule.
    let ailleurs = "/srv/x/verif.conducteur";
    assert_eq!(en_memoire(&mur_tenu(&["~"], &[ailleurs], Some(ailleurs))), ["/home/x"]);
}

#[test]
fn les_dossiers_fermes_gardent_leur_place_autour_d_un_chemin_tenu() {
    // Un dossier de connexion fermé après celui de Lydite, qu'il contient : ce dernier n'est plus un montage.
    let copie = "/home/x/.claude/lydite/verif.conducteur";
    let mur = mur_tenu(&["~", "~/.claude/lydite", "~/.claude"], &[copie], Some(copie));
    let fermes = ["/home/x", "/home/x/.claude/lydite", "/home/x/.claude"];
    assert_eq!(en_memoire(&mur), [&fermes[..], &["/home/x/.claude/lydite"]].concat());
    // Le dossier personnel à côté de celui de Lydite, sous un même dossier que rien ne ferme : il se pose de nouveau,
    // et la main le voit comme sa preuve.
    let copie = "/data/u/lydite/verif.conducteur";
    let mur = mur_tenu(&["/data", "/data/u/x", "/data/u/lydite"], &[copie], Some(copie));
    let fermes = ["/data", "/data/u/x", "/data/u/lydite"];
    assert_eq!(en_memoire(&mur), [&fermes[..], &["/data/u", "/data/u/lydite", "/data/u/x"]].concat());
}
