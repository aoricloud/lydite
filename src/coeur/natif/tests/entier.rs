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
            toujours: &[],
        };
        let mur = lignes(&arguments(&regles, |chemin| disque.sonder(chemin)).unwrap());
        let liens: Vec<_> = mur.iter().skip_while(|argument| *argument != "--symlink").take(3).collect();
        assert_eq!(liens, ["--symlink", "/opt/node-v22", "/opt/node"], "{lus:?} : {mur:?}");
        assert_eq!(mur.iter().filter(|argument| *argument == "--symlink").count(), 1, "{lus:?} : {mur:?}");
    }
}
