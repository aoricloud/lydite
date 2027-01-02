use super::*;
use crate::coeur::fil::{Foi, Verdict};
use crate::coeur::json;
use crate::coeur::profil::Demande;
use crate::essais::{depot, l_aide_dit, main_de_vague, nombre_du_code, racine};
use std::fs;

mod commande;

#[test]
fn chaque_tache_d_un_plan_se_dit_assemblee_classee_ou_refusee() {
    let pris = || -> Result<Pris, String> { Ok(Pris { sortie: "fait".into(), prouve: true }) };
    assert_eq!(annonce_tache("main-v-1", "a", &pris()), "assembled: main-v-1 (a)");
    let erreur = Err("vérification « git status » rouge (exit code: 1) :\nfatal".to_string());
    assert_eq!(
        annonce_tache("main-v-1", "a", &erreur),
        "set aside: main-v-1 (a)\nvérification « git status » rouge (exit code: 1) :\nfatal"
    );
    // Un refus se dit en clair, tel que `lancer` le rend : ses trois lignes suivent la première.
    let refus =
        crate::coeur::fil::refus_en_clair(7011, Code::Sautee.regle(), "main-v-2 (b) ne part pas", "Relance-la.");
    let attendu = format!("refused: main-v-2 (b)\n{refus}");
    assert_eq!(annonce_tache("main-v-2", "b", &Err(refus)), attendu);
    assert!(attendu.lines().count() == 4 && attendu.lines().nth(1).unwrap().starts_with("refused (7011): "));
    // Une erreur de main qui commence comme un refus s'affiche refusée : la limite connue du raccourci.
    let limite = Err("refused (1): une main qui le dit".to_string());
    assert!(annonce_tache("main-v-3", "c", &limite).starts_with("refused: main-v-3 (c)\n"));
}

#[test]
fn preparer_rend_le_premier_refus_dans_son_ordre() {
    // Le dossier de Kraken, `CLAUDE_CONFIG_DIR` et le dossier personnel sont des leurres jetables : `preparer_dans`
    // les reçoit, et aucun test ne lit ceux de l'humain ni l'environnement. Chaque cas est le premier refus de sa
    // ligne, par son code.
    let racine = racine("preparer");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let (config, personnel) = (racine.join("config"), racine.join("personnel"));
    let profils = kraken.join("profils");
    fs::create_dir_all(&profils).unwrap();
    let code = |nom: &str, visee: &Path, dossier: &Path| {
        let issue = preparer_dans(nom, Some(visee), dossier.to_path_buf(), Some(&config), None, Some(&personnel), None);
        issue.err().unwrap_or_else(|| panic!("{nom} dans {} devait être refusé", dossier.display())).code
    };
    // Le dépôt d'abord, le profil, inconnu ici, ensuite. Un chemin vide ne se rend pas absolu (6006) ; un dépôt
    // absent n'est pas un dossier (6002, avant tout geste git) ; un dossier hors git est refusé par git (6003).
    let vide =
        preparer_dans("inconnu", Some(Path::new("")), kraken.clone(), Some(&config), None, Some(&personnel), None);
    let refus = vide.err().expect("un dépôt vide");
    assert_eq!(refus.code, Code::EntreeSortie);
    assert!(refus.preuve.contains("chemin absolu de"), "{refus}");
    let (absent, nu) = (racine.join("absent"), racine.join("nu"));
    fs::create_dir(&nu).unwrap();
    assert_eq!(code("inconnu", &absent, &kraken), Code::DepotIntrouvable);
    assert_eq!(code("inconnu", &nu, &kraken), Code::BacImpossible);
    // Puis le dossier de Kraken hors du dépôt (6015), avant le profil ; le dépôt, lui, passe avant le dossier.
    assert_eq!(code("inconnu", &depot, &depot.join("lydite")), Code::DossierSousLeDepot);
    assert_eq!(code("claude", &nu, &nu.join("lydite")), Code::BacImpossible);
    // Puis le profil : son nom (6007), son fichier (6008, 6009, 6010), ou le profil intégré, sinon inconnu (6001).
    assert_eq!(code("../x", &depot, &kraken), Code::ProfilNomRefuse);
    assert_eq!(code("inconnu", &depot, &kraken), Code::ProfilInconnu);
    let poser = |nom: &str, octets: &[u8]| fs::write(profils.join(format!("{nom}.profil")), octets).unwrap();
    poser("utf16", b"\xFF\xFEs\x00");
    assert_eq!(code("utf16", &depot, &kraken), Code::ProfilIllisible);
    poser("budget", b"sorte = claude\nbudget = 5\n");
    assert_eq!(code("budget", &depot, &kraken), Code::ProfilLigneRefusee);
    poser("vide", b"");
    assert_eq!(code("vide", &depot, &kraken), Code::ProfilIncomplet);
    // Puis l'empreinte (6011, 6012), avant ce que `borner` refuse.
    poser("veille", b"sorte = claude\nmodele = haiku\n");
    assert_eq!(code("veille", &depot, &kraken), Code::ProfilNonAccepte);
    dossier::accepter("veille", &kraken).unwrap();
    poser("veille", b"sorte = claude\nmodele = haiku\n\n");
    assert_eq!(code("veille", &depot, &kraken), Code::ProfilChange);
    dossier::accepter("veille", &kraken).unwrap();
    // Puis `borner` : un dossier qu'une règle de permission ne sait pas écrire (6023), et une lecture qui recouvre
    // le dossier de Kraken (6009). Le profil intégré s'accepte comme un fichier : sans accord il est refusé en 6011,
    // avant le chemin ; une fois accepté, le chemin le refuse aussi.
    let rare = racine.join("k(1)");
    fs::create_dir_all(rare.join("profils")).unwrap();
    fs::write(rare.join("profils").join("veille.profil"), "sorte = claude\n").unwrap();
    assert_eq!(code("veille", &depot, &rare), Code::ProfilNonAccepte, "l'empreinte se garde avant le chemin");
    dossier::accepter("veille", &rare).unwrap();
    assert_eq!(code("veille", &depot, &rare), Code::DossierCheminRefuse);
    assert_eq!(code("claude", &depot, &rare), Code::ProfilNonAccepte, "l'intégré aussi se garde avant le chemin");
    dossier::accepter("claude", &rare).unwrap();
    assert_eq!(code("claude", &depot, &rare), Code::DossierCheminRefuse);
    // Un dossier de connexion de Claude aussi : `CLAUDE_CONFIG_DIR` relatif ou à un chemin refusé, ou un dossier
    // personnel à un chemin refusé qui garde un fichier de connexion. Sans lui, `CLAUDE_CONFIG_DIR` posé, ce dossier
    // personnel n'est plus un refus.
    fs::create_dir_all(rare.join(".claude")).unwrap();
    assert_eq!(
        preparer_dans("veille", Some(&depot), kraken.clone(), Some(&config), None, Some(&rare), None).map(drop),
        Ok(())
    );
    fs::write(rare.join(".claude").join(".credentials.json"), "").unwrap();
    let relatif = PathBuf::from("relatif");
    for (config, personnel) in [(&relatif, &personnel), (&rare, &personnel), (&config, &rare)] {
        let refus = preparer_dans("veille", Some(&depot), kraken.clone(), Some(config), None, Some(personnel), None);
        let refus = refus.err();
        assert_eq!(refus.map(|refus| refus.code), Some(Code::DossierCheminRefuse), "{}", config.display());
    }
    poser("lecteur", format!("sorte = claude\nlecture = {}\n", racine.display()).as_bytes());
    dossier::accepter("lecteur", &kraken).unwrap();
    assert_eq!(code("lecteur", &depot, &kraken), Code::ProfilLigneRefusee);
    // Aucun refus : le profil, le dépôt en chemin absolu et le dossier, tels quels ; le profil est borné, sa main part.
    // Le profil intégré passe une fois accepté.
    dossier::accepter("claude", &kraken).unwrap();
    for nom in ["claude", "veille"] {
        let pret = preparer_dans(nom, Some(&depot), kraken.clone(), Some(&config), None, Some(&personnel), None);
        let Ok((profil, visee, dossier)) = pret else { panic!("{nom} devait passer") };
        assert_eq!((visee, dossier), (depot.clone(), kraken.clone()));
        let Demande { argv, declaration } = profil.demande(&racine.join("bac"), None, false);
        let declaration = declaration.expect("une main Claude bornée");
        assert!(argv.contains(&"--settings".to_string()), "{argv:?}");
        // Le dossier de Lydite, puis celui de `CLAUDE_CONFIG_DIR`, hors du dossier personnel : fermés aux commandes.
        let (fermee, de_config) = (json::chaine(&kraken.to_string_lossy()), json::chaine(&config.to_string_lossy()));
        let fermes = format!(r#""denyRead":["~/",{fermee},{de_config}]"#);
        assert!(declaration.reglages.contains(&fermes), "{}", declaration.reglages);
        assert!(declaration.reglages.contains("depot/.git"), "le git commun du dépôt : {}", declaration.reglages);
    }
    // Rien n'a été créé hors du dossier jetable, et le dépôt ne porte que son `.git`.
    assert_eq!(fs::read_dir(&depot).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_dossier_de_gh_se_resout_comme_gh_le_resout() {
    // Un environnement fictif, que `lire` consulte : celui de l'humain n'est pas lu.
    let resolu = |variables: &[(&str, &str)]| {
        dossier_de_gh(|nom| variables.iter().find(|(cle, _)| *cle == nom).map(|(_, valeur)| OsString::from(valeur)))
    };
    let (gh, xdg) = ("/srv/gh", "/srv/xdg");
    assert_eq!(resolu(&[("GH_CONFIG_DIR", gh), ("XDG_CONFIG_HOME", xdg)]), Some(PathBuf::from(gh)));
    assert_eq!(resolu(&[("XDG_CONFIG_HOME", xdg)]), Some(Path::new(xdg).join("gh")));
    // Vide, une variable compte comme absente.
    assert_eq!(resolu(&[("GH_CONFIG_DIR", ""), ("XDG_CONFIG_HOME", xdg)]), Some(Path::new(xdg).join("gh")));
    // Sans l'une ni l'autre, gh prend `~/.config/gh`, sous le dossier personnel déjà fermé : rien à fermer de plus.
    assert_eq!(resolu(&[("GH_CONFIG_DIR", ""), ("XDG_CONFIG_HOME", "")]), None);
    assert_eq!(resolu(&[("HOME", "/srv/humain")]), None);
}

#[test]
fn le_dossier_de_gh_tire_de_xdg_config_home_est_ferme_a_la_main() {
    // `XDG_CONFIG_HOME` posé hors du dossier personnel, sans `GH_CONFIG_DIR` : le dossier de gh qui s'en tire, résolu
    // comme dans `preparer`, se ferme aux commandes de la main et son fichier de jeton à ses outils.
    let racine = racine("preparer-gh");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let (config, personnel, xdg) = (racine.join("config"), racine.join("personnel"), racine.join("xdg"));
    fs::create_dir_all(kraken.join("profils")).unwrap();
    let gh = dossier_de_gh(|nom| (nom == "XDG_CONFIG_HOME").then(|| xdg.clone().into_os_string()));
    assert_eq!(gh, Some(xdg.join("gh")));
    dossier::accepter("claude", &kraken).unwrap();
    let pret =
        preparer_dans("claude", Some(&depot), kraken.clone(), Some(&config), gh.as_deref(), Some(&personnel), None);
    let Ok((profil, _, _)) = pret else { panic!("le profil intégré devait passer") };
    let reglages =
        profil.demande(&racine.join("bac"), None, false).declaration.expect("une main Claude bornée").reglages;
    let (fermee, de_config) = (json::chaine(&kraken.to_string_lossy()), json::chaine(&config.to_string_lossy()));
    let du_gh = json::chaine(&xdg.join("gh").to_string_lossy());
    assert!(reglages.contains(&format!(r#""denyRead":["~/",{fermee},{de_config},{du_gh}]"#)), "{reglages}");
    assert!(reglages.contains("/hosts.yml)"), "{reglages}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn l_executable_de_lydite_prepare_n_est_lu_que_sous_un_mur_exige_et_s_il_se_resout() {
    // `preparer_dans` reçoit le fichier réel de l'exécutable : le profil le garde, et le `--settings` de la main le
    // met dans `allowRead` sous `exige` et `natif`, jamais sous `demande`, ni quand il manque.
    let racine = racine("preparer-lydite");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let (config, personnel) = (racine.join("config"), racine.join("personnel"));
    let reel = racine.join("outils").join("bin").join("lydite");
    fs::create_dir_all(kraken.join("profils")).unwrap();
    let preter = |mur: &str, lydite: Option<&Path>| {
        let nom = format!("m-{mur}");
        let texte = format!("sorte = claude\nmur = {mur}\n");
        fs::write(kraken.join("profils").join(format!("{nom}.profil")), texte).unwrap();
        dossier::accepter(&nom, &kraken).unwrap();
        let pret = preparer_dans(
            &nom,
            Some(&depot),
            kraken.clone(),
            Some(&config),
            None,
            Some(&personnel),
            lydite.map(Path::to_path_buf),
        );
        let Ok((profil, _, _)) = pret else { panic!("{nom} devait passer") };
        profil.demande(&racine.join("bac"), None, false).declaration.expect("une main Claude bornée").reglages
    };
    let ecrit = json::chaine(&reel.to_string_lossy());
    for mur in ["exige", "natif"] {
        let reglages = preter(mur, Some(&reel));
        let lus = reglages.split_once(r#""allowRead":["#).map_or("", |(_, reste)| reste);
        let lus = lus.split_once(']').map_or("", |(lus, _)| lus);
        assert!(lus.split(',').any(|lu| lu == ecrit), "{mur} : {ecrit} manque de {lus}");
        // Le fichier seul : son dossier n'est pas lu.
        let dossier_lu = json::chaine(&reel.parent().unwrap().to_string_lossy());
        assert!(!lus.split(',').any(|lu| lu == dossier_lu), "{mur} : le dossier est lu : {lus}");
        assert!(!preter(mur, None).contains(&ecrit), "{mur} sans exécutable");
    }
    assert!(!preter("demande", Some(&reel)).contains(&ecrit), "demande");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn les_jetons_de_cargo_se_cherchent_la_ou_cargo_les_garde() {
    // Deux faux dossiers de cargo, sous la racine jetable, aux fichiers vides : seule leur existence compte, et
    // l'environnement de l'humain n'est pas lu.
    let racine = racine("jetons-cherches");
    let (personnel, nomme) = (racine.join("personnel"), racine.join("cargo"));
    let d_office = personnel.join(".cargo");
    let trouves = |cargo_home: Option<&Path>| {
        jetons_de_cargo(cargo_home.map(|dossier| dossier.as_os_str().to_owned()), Some(&personnel))
    };
    // Aucun dossier, puis des dossiers sans jeton : un dossier qui porte le nom d'un jeton n'en est pas un.
    assert!(trouves(Some(&nomme)).is_empty());
    fs::create_dir_all(d_office.join("credentials")).unwrap();
    fs::create_dir_all(&nomme).unwrap();
    assert!(trouves(Some(&nomme)).is_empty());
    // Le jeton du dossier personnel, que `CARGO_HOME` soit absent, vide, ou le même dossier : une seule fois.
    let premier = d_office.join("credentials.toml");
    fs::write(&premier, "").unwrap();
    for cargo_home in [None, Some(Path::new("")), Some(&d_office)] {
        assert_eq!(trouves(cargo_home), std::slice::from_ref(&premier), "{cargo_home:?}");
    }
    // `CARGO_HOME` ailleurs, avec le fichier d'aujourd'hui et l'ancien : le jeton du dossier personnel compte aussi.
    let (second, ancien) = (nomme.join("credentials.toml"), nomme.join("credentials"));
    fs::write(&second, "").unwrap();
    fs::write(&ancien, "").unwrap();
    assert_eq!(trouves(Some(&nomme)), [premier, second.clone(), ancien.clone()]);
    // `CARGO_HOME` relatif part du dossier courant, comme pour cargo, et le chemin à fermer est absolu.
    #[cfg(unix)]
    {
        let remonte: PathBuf = std::env::current_dir().unwrap().components().skip(1).map(|_| "..").collect();
        let relatif = remonte.join(nomme.strip_prefix("/").unwrap());
        let vus = jetons_de_cargo(Some(relatif.into_os_string()), None);
        assert!(vus.len() == 2 && vus.iter().all(|jeton| jeton.is_absolute()), "{vus:?}");
    }
    // Sans dossier personnel, `CARGO_HOME` seul.
    assert_eq!(jetons_de_cargo(Some(nomme.into_os_string()), None), [second, ancien]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_jeton_de_cargo_se_ferme_sous_les_trois_murs_et_aucune_lecture_ne_le_nomme() {
    let racine = racine("jetons-fermes");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let (config, personnel) = (racine.join("config"), racine.join("personnel"));
    fs::create_dir_all(kraken.join("profils")).unwrap();
    let jeton = personnel.join(".cargo").join("credentials.toml");
    let (bac, temporaire) = (racine.join("bac"), racine.join("tmp"));
    let preparer = |mur: &str, lecture: &str, jetons: &[&Path]| -> Result<Profil, Refus> {
        let texte = format!("sorte = claude\nmur = {mur}\nlecture = {lecture}\n");
        fs::write(kraken.join("profils").join("essai.profil"), texte).unwrap();
        dossier::accepter("essai", &kraken).unwrap();
        let (mut profil, _, _) =
            preparer_dans("essai", Some(&depot), kraken.clone(), Some(&config), None, Some(&personnel), None)?;
        profil.fermer_les_jetons(jetons.iter().map(|jeton| jeton.to_path_buf()).collect(), Some(&personnel))?;
        Ok(profil)
    };
    let ecrits = [&kraken, &config, &jeton].map(|chemin| json::chaine(&chemin.to_string_lossy()));
    let avec = format!(r#""denyRead":["~/",{}],"#, ecrits.join(","));
    let sans = format!(r#""denyRead":["~/",{}],"#, ecrits[..2].join(","));
    for mur in ["exige", "natif", "demande"] {
        // Le dossier de cargo est rouvert en entier : le jeton reste fermé, au bout de la liste.
        for (jetons, attendu) in [(&[jeton.as_path()][..], &avec), (&[][..], &sans)] {
            let profil = preparer(mur, "~/.cargo, ~/.rustup", jetons).unwrap_or_else(|refus| panic!("{refus}"));
            let reglages = profil.demande(&bac, None, false).declaration.expect("une main bornée").reglages;
            assert!(reglages.contains(attendu.as_str()), "{mur} : {attendu}\n{reglages}");
            // Ce que la preuve rejouée ne lit pas : la même liste, par srt et par le mur natif.
            let Some(listes) = profil.listes_du_mur(&bac, &temporaire).unwrap() else {
                assert_eq!(mur, "demande");
                continue;
            };
            let fermes: Vec<String> = listes.fermes[1..].iter().map(|ferme| json::chaine(ferme)).collect();
            assert_eq!(format!(r#""denyRead":["~/",{}],"#, fermes.join(",")), *attendu, "{mur}");
        }
        // Une lecture qui nomme ce fichier l'emporterait : 6009, qui le nomme, en absolu ou par `~/`. Un voisin passe.
        let absolue = jeton.display().to_string();
        for entree in ["~/.cargo/credentials.toml", &absolue] {
            let refus = preparer(mur, &format!("~/.rustup, {entree}"), &[&jeton]).err().expect("nommé");
            assert_eq!(refus.code, Code::ProfilLigneRefusee, "{refus}");
            let faute = format!("une lecture ne nomme pas {absolue}, où cargo garde tes jetons, et {entree} le nomme");
            assert!(refus.preuve.ends_with(&format!(":3 : « lecture » : {faute}")), "{refus}");
        }
        assert!(preparer(mur, "~/.cargo/config.toml", &[&jeton]).is_ok());
        // De même dans une autre casse, le même fichier pour un système de fichiers qui l'ignore.
        for entree in ["~/.cargo/Credentials.TOML", "~/.CARGO/credentials.toml", &absolue.to_uppercase()] {
            let refus = preparer(mur, entree, &[&jeton]).err().unwrap_or_else(|| panic!("{entree} passe"));
            let faute = format!("une lecture ne nomme pas {absolue}, où cargo garde tes jetons, et {entree} le nomme");
            assert!(refus.preuve.ends_with(&faute), "{refus}");
        }
        // Et son dossier : le mur rouvrirait un autre chemin que celui où il ferme le jeton.
        let refus = preparer(mur, "~/.CARGO", &[&jeton]).err().unwrap_or_else(|| panic!("~/.CARGO passe"));
        assert_eq!(refus.code, Code::ProfilLigneRefusee, "{refus}");
        assert!(refus.preuve.contains(&absolue) && refus.preuve.contains("~/.CARGO"), "{refus}");
        assert!(preparer(mur, "~/.CARGO", &[]).is_ok(), "sans jeton, rien n'est à garder");
        // `CARGO_HOME` écrit dans une autre casse que le dossier d'office : le jeton est fermé par les deux chemins.
        let deux = [jeton.as_path(), &personnel.join(".Cargo").join("credentials.toml")];
        for lecture in ["~/.cargo", "~/.Cargo"] {
            let profil = preparer(mur, lecture, &deux).unwrap_or_else(|refus| panic!("{refus}"));
            let reglages = profil.demande(&bac, None, false).declaration.expect("une main bornée").reglages;
            let ecrits = deux.map(|jeton| json::chaine(&jeton.to_string_lossy())).join(",");
            assert!(reglages.contains(&format!("{ecrits}],")), "{mur}, {lecture} : {ecrits}\n{reglages}");
        }
        assert!(preparer(mur, "~/.CARGO", &deux).is_err());
    }
    // Le mur lirait un joker dans ce chemin, ou ne saurait pas écrire cet octet, et ne fermerait rien, en silence :
    // 6023, qui le nomme.
    #[cfg(windows)]
    let hors_utf8: OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xD800]);
    #[cfg(unix)]
    let hors_utf8: OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0xFF]);
    for dossier in [OsString::from("c[1]"), hors_utf8] {
        let refuse = racine.join(dossier).join("credentials.toml");
        let refus = preparer("exige", "~/.cargo", &[&jeton, &refuse]).err().expect("un chemin qui ne se ferme pas");
        assert_eq!(refus.code, Code::DossierCheminRefuse, "{refus}");
        assert!(refus.preuve.contains(&refuse.display().to_string()), "{refus}");
        assert!(refus.correction.contains("CARGO_HOME") && refus.correction.contains("cargo logout"), "{refus}");
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn la_relance_de_la_ci_porte_son_drapeau_et_aucun_autre_lien() {
    let liens = liens_de_la_relance(&[]);
    assert!(liens.relance_ci);
    assert_eq!(liens.lecons, Some(&[][..]));
    assert!(liens.decoupage.is_none() && liens.issue.is_none() && liens.corrige.is_none());
    assert!(liens.juge.is_none() && liens.relit.is_none() && liens.preparation.is_none());
}

#[test]
fn lancer_ne_rend_0_que_si_chaque_prise_est_constatee() {
    let pris = |id: &str, prouve| -> (String, Result<Pris, String>) {
        (id.into(), Ok(Pris { sortie: "fait".into(), prouve }))
    };
    assert!(toutes_constatees(&[pris("main-v-1", true), pris("main-v-2", true)]));
    // Une prise déclarée donne 1, comme une main classée.
    assert!(!toutes_constatees(&[pris("main-v-1", true), pris("main-v-2", false)]));
    assert!(!toutes_constatees(&[pris("main-v-1", true), ("main-v-2".into(), Err("classée".into()))]));
}

#[test]
fn un_objectif_sans_verify_sort_sur_le_code_que_dit_l_aide_meme_si_sa_main_se_dit_verte() {
    let racine = racine("mener-sans-verify");
    let (depot, dossier) = (depot(&racine), racine.join("lydite"));
    let profil = Profil::faux(main_de_vague(&racine), Duration::from_secs(30));
    let ci = (Duration::ZERO, Duration::ZERO);
    let lieu =
        Lieu { profil: &profil, depot: &depot, dossier: &dossier, gh: OsStr::new("gh-absent"), personnel: None, ci };
    let (plan, base) = (Plan::copies("objectif", None, 1), base_du_depot(&depot).unwrap());
    let code = mener_sur(&lieu, &plan, &base, Liens::default(), None, Origine::Plan).unwrap();
    let notes = dossier::lire(&dossier).unwrap().notes;
    let prise = |e: &Evenement| matches!(e, Evenement::Verdict { verdict: Verdict::Prise, foi: Foi::Declare, .. });
    assert!(notes.iter().any(|note| prise(&note.evenement)), "la main est prise sur parole : {notes:?}");
    let code = nombre_du_code(code);
    l_aide_dit("launch", &format!("Without --verify, you only have the hand's word, and the exit code is {code}."));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn le_refus_apres_l_ouverture_scelle_la_vague_ouverte_pendant_l_appel_et_elle_seule() {
    let racine = racine("sceau-refus");
    let kraken = racine.join("lydite");
    fs::create_dir_all(&kraken).unwrap();
    let ouvrir = |id: &str| {
        let ouverte =
            Evenement::Vague { vague: id.into(), n: 1, depot: "d".into(), verifier: None, objectif: "o".into() };
        dossier::Fil::seance(&kraken, "humain").noter(&ouverte).unwrap();
    };
    let scellees = || -> Vec<String> { dossier::lire_sceaux(&kraken).into_iter().map(|s| s.vague).collect() };
    // Aucune vague ouverte : aucun sceau.
    assert!(sceller_la_neuve(&kraken, &[]).is_none());
    assert!(!kraken.join("fil.jsonl").exists(), "et rien n'est écrit");
    // Une vague ouverte avant l'appel n'est pas scellée à la place d'une autre.
    ouvrir("avant");
    let connues = ouvertes_au_fil(&kraken);
    assert_eq!(connues, ["avant"]);
    assert!(sceller_la_neuve(&kraken, &connues).is_none());
    assert!(scellees().is_empty());
    // Une vague ouverte pendant l'appel est scellée, elle seule.
    ouvrir("pendant");
    let sceau = sceller_la_neuve(&kraken, &connues).expect("une vague neuve").expect("le sceau s'écrit");
    assert_eq!(sceau.vague, "pendant");
    assert_eq!(scellees(), ["pendant"]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_refus_6032_ne_scelle_rien_au_fil_d_un_autre_lancement() {
    let racine = racine("sceau-refus-6032");
    let kraken = racine.join("lydite");
    fs::create_dir_all(&kraken).unwrap();
    let ouverte =
        Evenement::Vague { vague: "autre".into(), n: 1, depot: "d".into(), verifier: None, objectif: "o".into() };
    dossier::Fil::seance(&kraken, "humain").noter(&ouverte).unwrap();
    let pris = Refus::new(Code::DossierPris, "dossier tenu", "Attends.");
    assert!(sceller_apres_refus(&kraken, &[], &pris).is_none());
    assert!(dossier::lire_sceaux(&kraken).is_empty());
    // Le même fil, pour un autre refus, scelle la vague neuve : la garde ne tient qu'au code.
    let autre = Refus::new(Code::Sautee, "autre", "Relance.");
    let sceau = sceller_apres_refus(&kraken, &[], &autre).expect("une vague neuve").expect("le sceau s'écrit");
    assert_eq!(sceau.vague, "autre");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn chaque_copie_se_dit_prise_refusee_ou_classee() {
    let pris = |prouve| -> Result<Pris, String> { Ok(Pris { sortie: "fait".into(), prouve }) };
    assert_eq!(annonce("main-v-1", &pris(true)), "taken: main-v-1");
    assert_eq!(annonce("main-v-1", &pris(false)), "taken, declared, not proven: main-v-1");
    // Une copie refusée (sa main tuée à son délai, un `.claude/` touché, un fil injoignable) se dit refusée, avec son
    // refus en clair, tel que `lancer` le rend : ses trois lignes suivent la première. Elle n'est pas « set aside ».
    let preuve = "main-v-2 : main : temps dépassé (1 s)";
    let refus = crate::coeur::fil::refus_en_clair(7005, Code::MainTuee.regle(), preuve, "Relève le délai de la main.");
    let attendu = format!("refused: main-v-2\n{refus}");
    assert_eq!(annonce("main-v-2", &Err(refus)), attendu);
    assert!(attendu.lines().count() == 4 && attendu.lines().nth(1).unwrap().starts_with("refused (7005): "));
    assert!(!attendu.contains("set aside"), "{attendu}");
    // « set aside » reste aux classées, deux fois rouges, dont l'erreur se lit telle quelle.
    let rouge = Err("vérification « exit 3 » rouge (exit code: 3) :\noups".to_string());
    let attendu = "set aside: main-v-3\nvérification « exit 3 » rouge (exit code: 3) :\noups";
    assert_eq!(annonce("main-v-3", &rouge), attendu);
    // Une erreur de main qui commence comme un refus s'affiche refusée : la limite connue du raccourci, la même que
    // celle d'`annonce_tache`.
    let limite = Err("refused (1): une main qui le dit".to_string());
    assert!(annonce("main-v-4", &limite).starts_with("refused: main-v-4\n"));
}

/// Le plan que cette ligne d'origine (`report : …`, ou rien) donne à une tâche critique.
fn plan_d_origine(origine: &str) -> Plan {
    let entete = "plan 1\nobjectif : x\npreuve : cargo test\n";
    let texte = format!("{entete}{origine}\ntache a\ncritique : oui\nred : declared\n    x\n");
    Plan::lire(texte.as_bytes()).unwrap_or_else(|refus| panic!("le plan se lit : {refus}"))
}

#[test]
fn exiger_le_mur_du_rapport_refuse_en_6037_un_plan_a_report_sous_un_mur_demande_ou_une_main_brute() {
    let rapport = plan_d_origine("report : scan_0123456789abcdef01234567 hsf_0a0a0a0a0a0a0a0a0a0a0a0a");
    let sans_rapport = plan_d_origine("");
    assert!(rapport.rapport.is_some() && sans_rapport.rapport.is_none());
    let profil =
        |mur: &str| crate::coeur::profil::lire("essai", &format!("sorte = claude\nmur = {mur}\n"), None, None).unwrap();
    // Le mur exigé, par srt ou par le mur natif : le plan à `report` passe.
    for mur in ["exige", "natif"] {
        assert!(exiger_le_mur_du_rapport(&rapport, &profil(mur), "essai").is_ok(), "mur = {mur}");
    }
    // Le mur demandé, ou une main brute, qui n'en a pas : 6037, qui nomme le profil.
    let brute = Profil::faux(vec!["true".into()], std::time::Duration::from_secs(1));
    for (nom, refuse) in [("mur = demande", profil("demande")), ("une main brute", brute)] {
        let refus = exiger_le_mur_du_rapport(&rapport, &refuse, "essai").expect_err(nom);
        assert_eq!(refus.code, Code::RapportSansMur, "{nom} : {refus}");
        assert_eq!(refus.code.numero(), 6037, "{nom}");
        assert!(refus.preuve.contains("the profile essai does not require the wall"), "{nom} : {refus}");
        assert!(refus.correction.contains("`lydite accept essai`"), "{nom} : {refus}");
        // Le même profil ne refuse pas un plan sans `report`, que le mur ne regarde pas.
        assert!(exiger_le_mur_du_rapport(&sans_rapport, &refuse, "essai").is_ok(), "{nom} : un plan sans report");
    }
}
