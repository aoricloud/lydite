//! Les tests du dossier de Kraken.
use super::*;
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::fil::{instant, maintenant};
use crate::essais::{effacer, kraken, lacher, racine};
use std::time::{Duration, Instant};

#[test]
fn le_dossier_range_le_fil_et_les_profils_sous_les_noms_que_les_regles_de_la_main_ferment() {
    // Les règles `Edit` du profil visent ces noms (`profil::FIL`, `profil::PROFILS`) : le dossier les écrit sous eux.
    assert_eq!(FICHIER, profil::FIL);
    let dossier = Path::new("k");
    assert_eq!(fichier("veille", dossier).unwrap(), dossier.join(profil::PROFILS).join("veille.profil"));
    assert_eq!(fichier("veille", dossier).unwrap().parent(), Some(dossier.join("profils").as_path()));
}

#[test]
fn tenir_cree_le_dossier_et_son_fichier_a_part_du_fil() {
    let dir = racine("tenir").join("kraken");
    assert!(!dir.exists());
    tenir(&dir).unwrap();
    assert!(dir.join(VERROU).is_file());
    assert!(!dir.join(FICHIER).exists(), "le verrou n'est pas le fil");
    // Un lancement qui redemande son dossier (ses autres vagues) ne se refuse pas.
    tenir(&dir).unwrap();
    effacer(dir.parent().unwrap());
}

#[test]
fn un_dossier_que_tient_un_autre_est_refuse_en_6032_et_se_prend_des_qu_il_le_lache() {
    let dir = racine("pris-par-un-autre").join("kraken");
    fs::create_dir_all(&dir).unwrap();
    // L'autre lancement : un autre processus tient le même verrou du système, que ce fichier-ci fait de même.
    let autre = OpenOptions::new().create(true).write(true).truncate(false).open(dir.join(VERROU)).unwrap();
    autre.try_lock().unwrap();
    let refus = tenir(&dir).unwrap_err();
    assert_eq!(refus.code, Code::DossierPris);
    assert!(refus.preuve.contains(&dir.display().to_string()), "{refus}");
    assert!(refus.correction.contains("Wait for the other launch to finish"), "{refus}");
    // Un autre dossier n'est pas un remède sans suite : la liste des noms à ne pas publier n'y est pas.
    assert!(refus.correction.contains("`garde`") && refus.correction.contains("quota"), "{refus}");
    assert!(!dir.join(FICHIER).exists(), "le refus n'écrit pas au fil");
    // Il ne reste rien du refus : l'autre fini (ou tué), le dossier se prend.
    drop(autre);
    tenir(&dir).unwrap();
    effacer(dir.parent().unwrap());
}

/// Le verrou d'un autre lancement (ou de la sonde) sur `dir`, que le système tient tant que le fichier reste ouvert.
fn verrou_d_un_autre(dir: &Path) -> fs::File {
    let autre = OpenOptions::new().create(true).write(true).truncate(false).open(dir.join(VERROU)).unwrap();
    // La prise se réessaie : une prise exclusive qui suit une sonde peut tomber sur la copie égarée de cette sonde,
    // qu'un processus né à cet instant garde entre `fork` et `exec`.
    let debut = Instant::now();
    while autre.try_lock().is_err() {
        assert!(debut.elapsed() < Duration::from_secs(30), "le verrou de {} ne se prend pas", dir.display());
        std::thread::sleep(Duration::from_millis(1));
    }
    autre
}

#[test]
fn un_lancement_qui_tombe_sur_un_verrou_bref_reessaie_et_le_prend() {
    let dir = racine("reessai").join("kraken");
    fs::create_dir_all(&dir).unwrap();
    let mut autre = Some(verrou_d_un_autre(&dir));
    let mut pauses = 0;
    // Le verrou se lâche pendant la première pause : la sonde a fini. Le lancement l'a pris, sans refus.
    tenir_en(&dir, 30_000, &mut || {
        pauses += 1;
        autre = None;
        std::thread::sleep(Duration::from_millis(1));
    })
    .unwrap();
    // Il réessaie au moins une fois, puis prend le verrou ; « à l'essai suivant » ne se promet pas tant qu'une copie du
    // descripteur peut vivre.
    assert!(pauses >= 1);
    // Il le tient bien : une sonde le voit tenu.
    assert!(sonder(&dir).unwrap());
    effacer(dir.parent().unwrap());
}

#[test]
fn un_verrou_qui_ne_se_lache_pas_est_refuse_en_6032_apres_ses_reessais() {
    let dir = racine("reessai-vain").join("kraken");
    fs::create_dir_all(&dir).unwrap();
    let _autre = verrou_d_un_autre(&dir);
    let mut pauses = 0;
    let refus = tenir_en(&dir, 4, &mut || pauses += 1).unwrap_err();
    assert_eq!(refus.code, Code::DossierPris);
    assert_eq!(pauses, 4, "un essai de plus que de pauses, puis le refus");
    effacer(dir.parent().unwrap());
}

#[test]
fn la_sonde_dit_le_dossier_tenu_sans_le_garder_ni_rien_creer() {
    let racine = racine("sonde");
    let dir = racine.join("kraken");
    // Ni dossier ni fichier de verrou : personne ne tient, et la sonde ne crée rien.
    assert!(!sonder(&dir).unwrap());
    assert!(!dir.exists());
    fs::create_dir_all(&dir).unwrap();
    assert!(!sonder(&dir).unwrap());
    assert!(!dir.join(VERROU).exists(), "la sonde ne crée pas le fichier du verrou");
    // Un autre lancement le tient : tenu ; lâché : libre.
    let autre = verrou_d_un_autre(&dir);
    assert!(sonder(&dir).unwrap());
    lacher(autre, &dir);
    assert!(!sonder(&dir).unwrap());
    // La sonde ne garde rien : un verrou exclusif se prend après, d'un autre fichier.
    let suivant = verrou_d_un_autre(&dir);
    lacher(suivant, &dir);
    // Une sonde qui tient le verrou en partage fait réessayer `tenir_en`, non refuser : le cas des deux à la fois.
    let sonde = OpenOptions::new().read(true).open(dir.join(VERROU)).unwrap();
    sonde.try_lock_shared().unwrap();
    let mut sonde = Some(sonde);
    tenir_en(&dir, 30_000, &mut || {
        sonde = None;
        std::thread::sleep(Duration::from_millis(1));
    })
    .unwrap();
    effacer(&racine);
}

#[test]
fn deux_dossiers_se_tiennent_ensemble() {
    let racine = racine("deux-tenus");
    let (a, b) = (racine.join("a"), racine.join("b"));
    tenir(&a).unwrap();
    tenir(&b).unwrap();
    effacer(&racine);
}

#[test]
fn kraken_dossier_l_emporte_tel_quel() {
    for windows in [true, false] {
        let choisi = dossier_selon(valeur("k"), valeur("u"), valeur("x"), valeur("h"), windows).unwrap();
        assert_eq!(choisi, absolu("k"), "le dossier lui-même, sans `lydite` ajouté");
    }
    // Posé sans être absolu (relatif, vide) : le refus 6004 qui nomme la variable, pas un repli en silence.
    for faux in ["relatif", ""] {
        let refus = dossier_selon(Some(faux.into()), valeur("u"), valeur("x"), valeur("h"), false).unwrap_err();
        assert_eq!(refus.code, Code::DossierRelatif);
        assert!(refus.preuve.contains("LYDITE_DOSSIER"), "{refus}");
    }
}

#[test]
fn sous_windows_userprofile_et_rien_d_autre() {
    let choisi = dossier_selon(None, valeur("u"), valeur("x"), valeur("h"), true).unwrap();
    assert_eq!(choisi, absolu("u").join(".lydite"));
    let refus = dossier_selon(None, None, valeur("x"), valeur("h"), true).unwrap_err();
    assert_eq!(refus.code, Code::DossierIntrouvable);
    assert!(refus.preuve.contains("USERPROFILE"), "{refus}");
}

#[test]
fn ailleurs_xdg_state_home_puis_home() {
    let xdg = dossier_selon(None, valeur("u"), valeur("x"), valeur("h"), false).unwrap();
    assert_eq!(xdg, absolu("x").join("lydite"), "USERPROFILE ne compte pas hors de Windows");
    let home = dossier_selon(None, valeur("u"), None, valeur("h"), false).unwrap();
    assert_eq!(home, absolu("h").join(".local").join("state").join("lydite"));
    // Vide ou relative, XDG_STATE_HOME est ignorée (règle XDG) ; sans HOME, aucun dossier n'est possible.
    for faux in ["relatif", ""] {
        assert_eq!(dossier_selon(None, None, Some(faux.into()), valeur("h"), false).unwrap(), home);
    }
    let refus = dossier_selon(None, valeur("u"), None, None, false).unwrap_err();
    assert_eq!(refus.code, Code::DossierIntrouvable);
    assert!(refus.preuve.contains("XDG_STATE_HOME") && refus.preuve.contains("HOME"), "{refus}");
    assert!(refus.correction.contains("LYDITE_DOSSIER"), "{refus}");
}

#[test]
fn dossier_lit_les_vraies_variables() {
    // Lecture seule, rien n'est posé : absolu, ou un refus clair quand l'environnement ne dit rien de bon.
    match dossier() {
        Ok(dossier) => assert!(dossier.is_absolute(), "{}", dossier.display()),
        Err(refus) => assert!(refus.to_string().contains("LYDITE_DOSSIER"), "{refus}"),
    }
}

#[test]
fn l_empreinte_garde_le_profil() {
    let dossier = kraken("empreinte");
    let (chemin, garde) =
        (dossier.join("profils").join("veille.profil"), dossier.join("profils").join("veille.empreinte"));
    fs::write(&chemin, "sorte = claude\nmodele = haiku\n").unwrap();
    // Absente : le profil n'est pas lancé (6011), et la correction dit comment l'accepter.
    let refus = charger_dans("veille", &dossier).unwrap().garder().unwrap_err();
    assert_eq!(refus.code, Code::ProfilNonAccepte);
    assert!(refus.preuve.contains(&garde.display().to_string()), "{refus}");
    assert!(refus.correction.contains("lydite accepter veille"), "{refus}");
    // Acceptée : le texte et l'empreinte rendus, l'empreinte écrite en 64 hexadécimaux minuscules, et le profil
    // passe.
    let (texte, empreinte) = accepter("veille", &dossier).unwrap();
    assert_eq!(texte, "sorte = claude\nmodele = haiku\n");
    assert_eq!(empreinte, hex(&sha256(texte.as_bytes())));
    assert_eq!(fs::read_to_string(&garde).unwrap(), empreinte);
    assert_eq!(charger_dans("veille", &dossier).unwrap().garder(), Ok(()));
    // Changée, d'un retour de ligne même : le refus 6012, avec l'empreinte acceptée et celle lue.
    fs::write(&chemin, "sorte = claude\nmodele = haiku\n\n").unwrap();
    let refus = charger_dans("veille", &dossier).unwrap().garder().unwrap_err();
    assert_eq!(refus.code, Code::ProfilChange);
    let lue = hex(&sha256(b"sorte = claude\nmodele = haiku\n\n"));
    assert!(refus.preuve.contains(&format!("« {empreinte} »")) && refus.preuve.contains(&format!("« {lue} »")));
    assert!(refus.correction.contains("lydite accepter veille"), "{refus}");
    // Réacceptée, elle passe de nouveau ; une empreinte écrite à la main, finie par un retour, aussi.
    assert_eq!(accepter("veille", &dossier).unwrap().1, lue);
    assert_eq!(charger_dans("veille", &dossier).unwrap().garder(), Ok(()));
    fs::write(&garde, format!("{lue}\n")).unwrap();
    assert_eq!(charger_dans("veille", &dossier).unwrap().garder(), Ok(()));
    // Un nom sans fichier ni intégré est inconnu (6001), et rien n'est écrit pour lui.
    assert_eq!(accepter("absent", &dossier).unwrap_err().code, Code::ProfilInconnu);
    assert!(!dossier.join("profils").join("absent.empreinte").exists());
    // Un profil faux, ou un nom faux, ne s'accepte pas, et rien n'est écrit.
    fs::write(dossier.join("profils").join("faux.profil"), "sorte = claude\nbudget = 5\n").unwrap();
    assert_eq!(accepter("faux", &dossier).unwrap_err().code, Code::ProfilLigneRefusee);
    fs::write(dossier.join("profils").join("vide.profil"), "").unwrap();
    assert_eq!(accepter("vide", &dossier).unwrap_err().code, Code::ProfilIncomplet);
    assert!(!dossier.join("profils").join("faux.empreinte").exists());
    assert_eq!(accepter("../veille", &dossier).unwrap_err().code, Code::ProfilNomRefuse);
    // Une empreinte qui ne s'écrit pas, ou ne se lit pas (un dossier à sa place) : le refus 6006, qui la nomme.
    fs::remove_file(&garde).unwrap();
    fs::create_dir(&garde).unwrap();
    for refus in
        [accepter("veille", &dossier).unwrap_err(), charger_dans("veille", &dossier).unwrap().garder().unwrap_err()]
    {
        assert_eq!(refus.code, Code::EntreeSortie);
        assert!(refus.preuve.contains(&garde.display().to_string()), "{refus}");
    }
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn le_profil_integre_s_accepte_comme_un_fichier_dans_un_dossier_neuf() {
    let parent = racine("integre-accord");
    // Un dossier d'état neuf : ni lui ni `profils/` n'existent.
    let dossier = parent.join("kraken");
    let garde = dossier.join("profils").join("claude.empreinte");
    let texte_integre = integre("claude").unwrap();
    let attendue = hex(&sha256(texte_integre.as_bytes()));
    // Avant l'accord : 6011, dont la preuve nomme le profil intégré et le chemin de l'empreinte, et rien n'est écrit.
    let refus = charger_dans("claude", &dossier).unwrap().garder().unwrap_err();
    assert_eq!(refus.code, Code::ProfilNonAccepte);
    assert!(refus.preuve.contains("built-in profile"), "{refus}");
    assert!(refus.preuve.contains(&garde.display().to_string()), "{refus}");
    assert_eq!(
        refus.correction,
        "Run `lydite accept claude`: it accepts the built-in profile at once, then prints it. Accept it again when a \
         new Lydite version changes it."
    );
    assert!(!dossier.exists(), "charger et garder n'écrivent rien : {}", dossier.display());
    // L'accord rend le texte intégré et son empreinte, crée `profils/` et y écrit l'empreinte, comme pour un fichier.
    let (texte, empreinte_acceptee) = accepter("claude", &dossier).unwrap();
    assert_eq!((texte.as_str(), &empreinte_acceptee), (texte_integre, &attendue));
    assert_eq!(fs::read_to_string(&garde).unwrap(), attendue);
    assert!(dossier.join("profils").is_dir());
    assert!(!dossier.join("profils").join("claude.profil").exists(), "aucun fichier de profil n'est écrit");
    // Il passe, et garde sa provenance : le profil intégré, non un fichier.
    let profil = charger_dans("claude", &dossier).unwrap();
    assert_eq!(profil.garder(), Ok(()));
    assert_eq!(profil.rangees()[0], "profile: claude (built-in)");
    // Une empreinte gardée autre que celle du texte intégré de ce binaire : 6012, qui dit les deux.
    fs::write(&garde, "0".repeat(64)).unwrap();
    let refus = charger_dans("claude", &dossier).unwrap().garder().unwrap_err();
    assert_eq!(refus.code, Code::ProfilChange);
    assert!(refus.preuve.contains(&"0".repeat(64)) && refus.preuve.contains(&attendue), "{refus}");
    assert!(refus.preuve.contains(&garde.display().to_string()), "{refus}");
    assert!(refus.correction.starts_with("Run `lydite accept claude`"), "{refus}");
    // Réaccepté, il repasse.
    accepter("claude", &dossier).unwrap();
    assert_eq!(charger_dans("claude", &dossier).unwrap().garder(), Ok(()));
    // Un `claude.profil` présent reprend la règle d'un fichier : son texte, son empreinte, la correction d'un fichier.
    let fichier_claude = dossier.join("profils").join("claude.profil");
    fs::write(&fichier_claude, "sorte = claude\nmodele = haiku\n").unwrap();
    let refus = charger_dans("claude", &dossier).unwrap().garder().unwrap_err();
    assert_eq!(refus.code, Code::ProfilChange, "l'empreinte gardée est celle de l'intégré, non du fichier");
    assert!(refus.preuve.contains("claude.profil"), "{refus}");
    assert!(refus.correction.contains("lydite accepter claude") && !refus.correction.contains("built-in"), "{refus}");
    let (texte, fichier_empreinte) = accepter("claude", &dossier).unwrap();
    assert_eq!(texte, "sorte = claude\nmodele = haiku\n");
    assert_ne!(fichier_empreinte, attendue);
    assert_eq!(charger_dans("claude", &dossier).unwrap().garder(), Ok(()));
    effacer(&parent);
}

#[test]
fn accepter_le_profil_integre_dont_l_ecriture_rate_est_le_refus_6006() {
    let parent = racine("integre-ecriture");
    // `profils` est un fichier : le dossier ne se crée pas, et l'empreinte ne s'écrit pas.
    let dossier = parent.join("kraken");
    fs::create_dir_all(&dossier).unwrap();
    fs::write(dossier.join("profils"), "pas un dossier").unwrap();
    let refus = accepter("claude", &dossier).unwrap_err();
    assert_eq!(refus.code, Code::EntreeSortie);
    assert!(refus.preuve.contains(&dossier.join("profils").display().to_string()), "{refus}");
    effacer(&parent);
}

#[test]
fn le_fichier_de_connexion_est_la_ou_il_existe() {
    let racine = racine("profil-presente");
    let claude = racine.join(".claude");
    assert!(!connexion_presente(&claude), "ni le dossier ni le fichier");
    fs::create_dir_all(&claude).unwrap();
    assert!(!connexion_presente(&claude), "le dossier sans le fichier");
    fs::write(claude.join(".credentials.json"), [0xFF, 0xFE, 0x00]).unwrap();
    assert!(connexion_presente(&claude), "le fichier, quel que soit son contenu");
    // Un fichier à la place du dossier : rien dessous.
    let fichier = racine.join("fichier");
    fs::write(&fichier, "x").unwrap();
    assert!(!connexion_presente(&fichier));
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_empreinte_acceptee_est_celle_d_un_texte_entier_en_minuscules() {
    let dossier = kraken("garde-stricte");
    let garde = dossier.join("profils").join("veille.empreinte");
    fs::write(dossier.join("profils").join("veille.profil"), "sorte = claude\n").unwrap();
    let (_, empreinte) = accepter("veille", &dossier).unwrap();
    assert_eq!(empreinte, hex(&sha256(b"sorte = claude\n")));
    // En majuscules, tronquée, vide ou rallongée : ce n'est pas l'empreinte lue, le refus 6012 (le fichier est là, ce
    // n'est pas le 6011).
    for fausse in [empreinte.to_uppercase(), empreinte[..63].to_string(), String::new(), format!("{empreinte}0")] {
        fs::write(&garde, &fausse).unwrap();
        let refus = charger_dans("veille", &dossier).unwrap().garder().unwrap_err();
        assert_eq!(refus.code, Code::ProfilChange, "{fausse:?}");
    }
    // Les blancs et la fin de ligne autour de la bonne ne la changent pas.
    fs::write(&garde, format!("  {empreinte} \r\n")).unwrap();
    assert_eq!(charger_dans("veille", &dossier).unwrap().garder(), Ok(()));
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn le_quota_se_lit_en_micro_dollars() {
    for (texte, attendu) in [
        ("5", Some(5_000_000)),
        ("5\n", Some(5_000_000)),
        ("12.50\r\n", Some(12_500_000)),
        ("\u{feff}0.01\n", Some(10_000)),
        ("  3.5  \n", Some(3_500_000)),
        ("0", None),
        ("0.00", None),
        ("", None),
        ("\n", None),
        ("-1", None),
        ("+1", None),
        ("1,5", None),
        ("1e2", None),
        ("1.234", None),
        (".5", None),
        ("5.", None),
        ("abc", None),
        ("5 $", None),
        ("5\n6\n", None),
        ("99999999999999999999", None),
    ] {
        assert_eq!(quota_de(texte), attendu, "{texte:?}");
    }
}

#[test]
fn un_quota_absent_ne_borne_rien_et_un_quota_mal_forme_est_refuse() {
    let dossier = kraken("quota");
    let chemin = dossier.join("profils").join("quota");
    assert_eq!(lire_quota(&dossier), Ok(None), "absent : rien ne se vérifie");
    fs::write(&chemin, "2.50\n").unwrap();
    assert_eq!(lire_quota(&dossier), Ok(Some(2_500_000)));
    for mauvais in [&b"beaucoup\n"[..], b"0\n", b"1.001\n", b"\xff\xfe", b""] {
        fs::write(&chemin, mauvais).unwrap();
        let refus = lire_quota(&dossier).unwrap_err();
        assert_eq!(refus.code, Code::Quota, "{mauvais:?}");
        assert!(refus.preuve.contains(&chemin.display().to_string()), "la preuve nomme le fichier : {refus}");
    }
    // Un dossier à sa place : il ne se lit pas, et le refus nomme le quota.
    fs::remove_file(&chemin).unwrap();
    fs::create_dir(&chemin).unwrap();
    assert_eq!(lire_quota(&dossier).unwrap_err().code, Code::Quota);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn la_depense_du_jour_somme_les_usages_estimes_de_ce_jour_seulement() {
    let dossier = kraken("depense");
    let usage = |modele: &str, micro_dollars: u64, base: Base| Evenement::Usage {
        vague: "v".into(),
        main: 1,
        tentative: 1,
        modele: modele.into(),
        entree: 1,
        sortie: 1,
        cache_ecrit: 0,
        cache_lu: 0,
        reflexion: 0,
        micro_dollars,
        base,
        au_plafond: false,
    };
    let seance = Fil::seance(&dossier, "humain");
    for evenement in [
        usage("a", 100, Base::Estime),
        usage("b", 20, Base::Estime),
        usage("c", 5_000, Base::Forfait),
        usage("d", 0, Base::Inconnu),
    ] {
        seance.noter(&evenement).unwrap();
    }
    let jour = &instant(maintenant())[..10];
    assert_eq!(depense_du_jour(&dossier, jour), Ok(120), "le forfait et l'inconnu ne comptent pas");
    assert_eq!(depense_du_jour(&dossier, "2001-01-01"), Ok(0), "un autre jour ne compte pas");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn lire_avec_lignes_rend_ce_que_rend_lire_avec_sceaux_les_lignes_et_les_octets_lus() {
    let dossier = kraken("avec-lignes");
    let seance = Fil::seance(&dossier, "humain");
    seance.noter(&crate::essais::ouverture("v", 1, "premier")).unwrap();
    seance.sceller("v").unwrap();
    seance.noter(&crate::essais::ouverture("v", 1, "dernier")).unwrap();
    let octets = fs::read(dossier.join(FICHIER)).unwrap();
    let (scelle, lignes, lus) = lire_avec_lignes(&dossier).unwrap();
    assert_eq!(lus, octets);
    assert_eq!(scelle, lire_avec_sceaux(&dossier).unwrap());
    // Une ligne lue par note, issue ou sceau, et chacune se retrouve dans les octets lus.
    assert_eq!(lignes.len(), 3);
    let genres: Vec<&str> = lignes.iter().map(|ligne| ligne.genre.as_str()).collect();
    assert_eq!(genres, ["vague.ouverte", "vague.sceau", "vague.ouverte"]);
    let texte = String::from_utf8(octets).unwrap();
    for (ligne, attendue) in lignes.iter().zip(texte.lines()) {
        assert_eq!(&texte[ligne.debut..ligne.fin], attendue);
    }
    // Un sceau rompu se dit avec les lignes, comme `lire_avec_sceaux` le dit.
    fs::write(dossier.join(FICHIER), texte.replace("premier", "premiex")).unwrap();
    let (rompu, lignes, _) = lire_avec_lignes(&dossier).unwrap();
    assert_eq!(rompu.3.map(|sceau| sceau.vague), Some("v".to_string()));
    assert_eq!(lignes.len(), 3);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn lire_avec_lignes_d_un_fil_absent_est_un_fil_vide_et_ne_cree_rien() {
    let dossier = kraken("avec-lignes-absent");
    let absent = dossier.join("pas-encore");
    let (scelle, lignes, octets) = lire_avec_lignes(&absent).unwrap();
    assert_eq!(scelle, (Lecture::default(), Vec::new(), Vec::new(), None));
    assert!((lignes.is_empty() && octets.is_empty()), "{lignes:?}");
    assert!(!absent.exists(), "{} a été créé", absent.display());
    // Un dossier sans fil : de même, sans que le fil se crée.
    assert!(lire_avec_lignes(&dossier).unwrap().1.is_empty());
    assert!(!dossier.join(FICHIER).exists());
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn la_fin_se_note_pour_la_vague_et_le_code_donnes_et_se_relit() {
    let dossier = kraken("fin-notee");
    let lancement = LancementVague {
        vague: "v".into(),
        version: "1.2.3".into(),
        plan: Some("a".repeat(64)),
        trouvee: None,
        essayee: None,
    };
    Fil::seance(&dossier, "humain").noter_lancement(&lancement).unwrap();
    Fil::seance(&dossier, "humain").sceller("v").unwrap();
    // La fin prend une séance à elle : son `seq` est 1, et le fil reste lisible sans écart.
    noter_la_fin_de(Some((&dossier, "v")), 2).unwrap();
    let (scelle, lancements) = lire_avec_lancements(&dossier).unwrap();
    assert!(scelle.0.ecarts.is_empty(), "{:?}", scelle.0.ecarts);
    assert_eq!(
        lancements,
        [LancementLu::Ouvert(lancement), LancementLu::Sorti(FinVague { vague: "v".into(), code: 2 })]
    );
    // Un autre code et une autre vague : ce qui est donné est ce qui est noté.
    noter_la_fin_de(Some((&dossier, "w")), 0).unwrap();
    let (_, lancements) = lire_avec_lancements(&dossier).unwrap();
    assert_eq!(lancements.last(), Some(&LancementLu::Sorti(FinVague { vague: "w".into(), code: 0 })));
    // `lire_avec_sceaux` rend ce que rend `lire_avec_lancements`, sans les lancements.
    assert_eq!(lire_avec_sceaux(&dossier).unwrap(), lire_avec_lancements(&dossier).unwrap().0);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn la_fin_ne_se_note_pas_quand_aucune_vague_n_est_retenue() {
    let dossier = kraken("fin-sans-vague");
    noter_la_fin_de(None, 1).unwrap();
    assert!(!dossier.join(FICHIER).exists(), "le fil a été créé");
    // Le même fil, une vague retenue : le fichier, lui, se crée.
    noter_la_fin_de(Some((&dossier, "v")), 1).unwrap();
    assert!(dossier.join(FICHIER).exists(), "la fin ne s'est pas écrite avec une vague retenue");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn lire_avec_lancements_d_un_fil_absent_est_un_fil_vide_et_ne_cree_rien() {
    let dossier = kraken("lancements-absent");
    let absent = dossier.join("pas-encore");
    let (scelle, lancements) = lire_avec_lancements(&absent).unwrap();
    assert_eq!(scelle, (Lecture::default(), Vec::new(), Vec::new(), None));
    assert!(lancements.is_empty());
    assert!(!absent.exists(), "{} a été créé", absent.display());
    let _ = fs::remove_dir_all(&dossier);
}

/// Un chemin absolu pour le système qui joue le test ; il n'est jamais lu, ni créé.
fn absolu(chemin: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" }).join(chemin)
}

fn valeur(chemin: &str) -> Option<OsString> {
    Some(absolu(chemin).into_os_string())
}

// Les tests du fil de ce dossier, à part : `dossier` y nomme l'aide des tests (un dossier neuf), pas `dossier()`.
mod fil;

#[test]
fn la_sortie_des_preuves_d_un_lancement_tue_s_efface_quand_un_autre_prend_le_dossier() {
    let racine = racine("sorties-d-avant");
    let dir = racine.join("kraken");
    let vague = lot();
    let laisses = ["1-1.tmp", "1-1.filtre.tmp", "1-1-rouge.tmp", "base.tmp", "fusion-1.tmp"]
        .map(|fin| format!("verif-{vague}-{fin}"));
    // Une épreuve et l'épreuve d'un mur se jouent sans tenir le dossier : les leurs peuvent servir encore. Le reste
    // n'est pas la sortie d'une preuve.
    let gardes = [
        format!("verif-main-rehearsal-{vague}-1.tmp"),
        format!("verif-rehearsal-{vague}-base.tmp"),
        format!("verif-{vague}-mur.tmp"),
        format!("verif-{vague}-mur.filtre.tmp"),
        format!("verif-{vague}-1-1.reseau"),
        "fil.jsonl".to_string(),
    ];
    fs::create_dir(&dir).unwrap();
    let poser = || laisses.iter().chain(&gardes).for_each(|nom| fs::write(dir.join(nom), "la clé").unwrap());
    let restent = |noms: &[String]| noms.iter().filter(|nom| dir.join(nom).exists()).count();
    poser();
    // Un seul qui ne s'efface pas (un dossier de ce nom) n'arrête ni les autres, ni le lancement.
    fs::create_dir(dir.join(format!("verif-{vague}-2-1.tmp"))).unwrap();
    tenir(&dir).unwrap();
    assert_eq!((restent(&laisses), restent(&gardes)), (0, gardes.len()));
    // Ses vagues d'après redemandent le dossier : ce qui s'y écrit est alors à ce lancement.
    poser();
    tenir(&dir).unwrap();
    assert_eq!(restent(&laisses), laisses.len());
    lacher_sous(&racine);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_ordre_d_arret_d_avant_s_oublie_quand_un_lancement_prend_le_dossier() {
    let racine = racine("arret");
    let dir = racine.join("kraken");
    assert!(!arret_demande(&dir), "sans dossier, aucun ordre");
    demander_l_arret(&dir).unwrap();
    demander_l_arret(&dir).unwrap();
    assert!(arret_demande(&dir));
    tenir(&dir).unwrap();
    assert!(!arret_demande(&dir), "l'ordre n'était pas pour ce lancement");
    // Le sien reste : ses vagues d'après redemandent le dossier.
    demander_l_arret(&dir).unwrap();
    tenir(&dir).unwrap();
    assert!(arret_demande(&dir));
    lacher_sous(&racine);
    // Un ordre qui ne s'efface pas arrêterait un lancement que personne n'arrête : il se dit, et rien ne part.
    fs::remove_file(chemin_de_l_arret(&dir)).unwrap();
    fs::create_dir(chemin_de_l_arret(&dir)).unwrap();
    let refus = tenir(&dir).unwrap_err();
    assert!(refus.code == Code::EntreeSortie && refus.preuve.contains("removing the stop order"), "{refus}");
    let _ = fs::remove_dir_all(&racine);
}
