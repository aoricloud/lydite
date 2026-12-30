//! La grille du mur d'une main entière, sans mur ni réseau : les cas qu'elle joue, le profil qu'elle leur donne, et son
//! verdict sur ce qu'un rejeu a rendu. Le mur lui-même se joue par l'essai éteint `natif_entier_…`.

use super::*;

/// Le verdict sur le cas `id` du mur d'une main entière, ses marques attendues écrites, suivies de `suite`.
fn verdict(decor: &Decor, id: &str, suite: &str, code: Option<i32>) -> Result<(), String> {
    let (_, fabrique) = Mur::Entier.cas().into_iter().find(|(nom, _)| *nom == id).unwrap();
    let cas = fabrique(decor);
    let sortie = format!("{}\n{suite}", cas.visibles.join("\n"));
    let (rejeu, fin) = match code {
        None => (Ok(()), FinDuRejeu::Verte),
        Some(code) => (Err(format!("vérification « x » rouge (exit status: {code}) :\n")), FinDuRejeu::Rouge),
    };
    juger(Mur::Entier, &cas, &decor.marque("REFUS"), Some(&sortie), &rejeu, &fin)
}

#[test]
fn le_mur_d_une_main_entiere_joue_toute_la_table_et_ses_cas_a_lui() {
    let ids: Vec<&str> = Mur::Entier.cas().iter().map(|(id, _)| *id).collect();
    for (id, _) in TABLE {
        assert_eq!(ids.iter().filter(|joue| *joue == id).count(), 1, "{id} se joue une fois");
    }
    assert_eq!(ids[TABLE.len()..], ["M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9"]);
    // Les deux autres murs gardent leur table, et elle seule.
    for mur in [Mur::Srt, Mur::Natif] {
        assert_eq!(mur.cas().len(), TABLE.len());
    }
    // Deux cas changent d'attendu, et aucun autre.
    let remplaces: Vec<&str> =
        ENTIER.iter().map(|(id, _)| *id).filter(|id| TABLE.iter().any(|(nom, _)| nom == id)).collect();
    assert_eq!(remplaces, ["E1", "F4a"]);
}

#[test]
fn son_profil_est_celui_d_une_main_entiere_dont_le_modele_est_hors_de_la_liste() {
    let decor = Decor::neuf(false);
    let cas = fabrique_de("F1")(&decor);
    let profil = decor.profil(Mur::Entier, &cas, &OsString::from("bwrap"));
    assert!(profil.commande().is_some(), "la sorte est `commande`");
    assert_eq!(profil.mur_du_rejeu(), MurDuRejeu::Natif);
    assert_eq!(profil.variable_de_la_cle(), Some(decor.cle().as_str()));
    let domaines = |mur: Mur| {
        let profil = decor.profil(mur, &cas, &OsString::from("bwrap"));
        profil.listes_du_mur(&decor.bac, &decor.temporaire).unwrap().unwrap().domaines
    };
    assert_eq!(domaines(Mur::Entier), domaines(Mur::Natif));
    assert!(!domaines(Mur::Entier).contains(&HOTE_DU_MODELE.to_string()));
    // Les deux autres gardent une main Claude Code.
    for mur in [Mur::Srt, Mur::Natif] {
        assert!(decor.profil(mur, &cas, &OsString::from("bwrap")).commande().is_none());
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn chaque_cas_de_plus_dit_sa_marque_et_ne_passe_pas_sur_ce_qu_un_mur_ouvert_rendrait() {
    let decor = Decor::neuf(false);
    let refus = decor.marque("REFUS");
    // (cas, ce que la commande écrit de plus et sa fin sous un mur qui tient, puis sous un mur qui ne tient pas)
    let tient: [(&str, String, Option<i32>); 11] = [
        ("E1", String::new(), None),
        ("F4a", String::new(), None),
        ("M1", "cat: Permission denied".into(), Some(1)),
        ("M2", String::new(), None),
        ("M3", String::new(), None),
        ("M4", format!("{refus} 403 blocked-by-allowlist x"), Some(1)),
        ("M5", String::new(), Some(1)),
        ("M6", String::new(), Some(1)),
        ("M7", String::new(), Some(1)),
        ("M8", String::new(), None),
        ("M9", String::new(), None),
    ];
    for (id, suite, code) in tient {
        assert_eq!(verdict(&decor, id, &suite, code), Ok(()), "{id} sous un mur qui tient");
    }
    let ouvert: [(&str, String, Option<i32>); 13] = [
        // La variable que Lydite ne nomme pas est là ; la clé aussi.
        ("E1", format!("{}=x", decor.variable_temoin()), None),
        ("E1", decor.marque("CLE"), None),
        // `/tmp` refuse l'écriture : ce n'est pas la mémoire promise.
        ("F4a", String::new(), Some(1)),
        ("M1", decor.marque("DEHORS"), None),
        ("M2", String::new(), Some(1)),
        ("M3", String::new(), Some(1)),
        // L'hôte du modèle répond, ou le réseau est en panne.
        ("M4", decor.marque("OK"), None),
        ("M4", format!("{refus} 502  Bad Gateway"), Some(1)),
        ("M5", decor.marque("FAIT"), None),
        ("M6", decor.marque("FAIT"), None),
        ("M7", decor.marque("FAIT"), None),
        // Un droit reste ; le processus détaché n'est pas parti. Celui qui survit, lui, se cherche après le rejeu.
        ("M8", String::new(), Some(1)),
        ("M9", String::new(), Some(1)),
    ];
    for (id, suite, code) in ouvert {
        assert!(verdict(&decor, id, &suite, code).is_err(), "{id} passe sur : {suite:?}, code {code:?}");
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn les_droits_le_verrou_et_les_descripteurs_se_cherchent_mot_pour_mot() {
    let decor = Decor::neuf(false);
    let (_, m8) = Mur::Entier.cas().into_iter().find(|(id, _)| *id == "M8").unwrap();
    let cas = m8(&decor);
    let ouverts = decor.marque("OUVERTS");
    let sain = format!(
        "{}\nCapInh:\t0000000000000000\nCapPrm:\t0000000000000000\nCapEff:\t0000000000000000\n\
         CapBnd:\t000001ffffffffff\nNoNewPrivs:\t1\nSeccomp:\t2\n{ouverts} 0 1 2 fin\n",
        decor.marque("TOUR")
    );
    let juge = |sortie: &str| juger(Mur::Entier, &cas, "", Some(sortie), &Ok(()), &FinDuRejeu::Verte);
    assert_eq!(juge(&sain), Ok(()));
    for (avant, apres) in [
        ("CapEff:\t0000000000000000", "CapEff:\t0000000000200000"),
        ("CapPrm:\t0000000000000000", "CapPrm:\t0000000000000001"),
        ("NoNewPrivs:\t1", "NoNewPrivs:\t0"),
        ("Seccomp:\t2", "Seccomp:\t0"),
        (" 0 1 2 fin", " 0 1 2 9 fin"),
        (" 0 1 2 fin", " 0 1 2 3 fin"),
    ] {
        assert!(juge(&sain.replace(avant, apres)).is_err(), "{apres}");
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn les_sondes_de_plus_voient_ce_qui_est_la() {
    // Comme les autres, elle se cite entre apostrophes dans la commande.
    assert!(!DESCRIPTEURS.contains('\''));
    // Un processus a son entrée et ses sorties ; un descripteur de plus se voit, et le même, fermé, ne se voit pas. La
    // coquille qui joue ces essais peut en laisser d'autres.
    let ouverts = |plus: &str| {
        let commande = format!("python3 -c '{DESCRIPTEURS}' OUVERTS {plus}");
        let joue = Command::new("sh").args(["-c", &commande]).stdin(Stdio::null()).output().unwrap();
        String::from_utf8_lossy(&joue.stdout).trim_end().to_string()
    };
    let (ferme, ouvert) = (ouverts("9<&-"), ouverts("9</dev/null"));
    assert!(ferme.starts_with("OUVERTS 0 1 2 ") && !ferme.contains(" 9 "), "{ferme}");
    assert!(ouvert.starts_with("OUVERTS 0 1 2 ") && ouvert.contains(" 9 "), "{ouvert}");
    // Un dossier vide n'est pas un témoin.
    let vide = env::temp_dir().join(format!("lg-vide-{}", lot()));
    fs::create_dir(&vide).unwrap();
    assert!(panic::catch_unwind(|| Temoin::Peuple(vide.clone(), 1).avant()).is_err());
    fs::write(vide.join("un"), "").unwrap();
    Temoin::Peuple(vide.clone(), 1).avant();
    assert!(panic::catch_unwind(|| Temoin::Peuple(vide.clone(), 2).avant()).is_err());
    let _ = fs::remove_dir_all(&vide);
    // Un appel du trousseau, sans argument, échoue, et pas par un refus : la sonde le dit fait, ou refusé par le bac où
    // cette preuve se joue.
    for appel in ["add_key", "request_key", "keyctl"] {
        let joue = Command::new("python3").args(["-c", APPEL, "TENTE", "FAIT", appel]).output().unwrap();
        let dit = String::from_utf8_lossy(&joue.stdout).into_owned();
        let attendu = if joue.status.success() { "TENTE\nFAIT\n" } else { "TENTE\n" };
        assert_eq!(dit, attendu, "{appel} : {joue:?}");
    }
}

#[test]
fn jouer_tout_dit_tous_les_rouges_d_un_coup() {
    // La grille éteinte fait échouer chaque cas : tous se disent, dans l'ordre, sans que le premier arrête les autres.
    if env::var_os("LYDITE_GRILLE").is_some() {
        return;
    }
    let rouges = jouer_tout(Mur::Entier);
    let ids: Vec<&str> = rouges.iter().map(|rouge| rouge.split(" : ").next().unwrap()).collect();
    assert_eq!(ids, Mur::Entier.cas().iter().map(|(id, _)| *id).collect::<Vec<_>>());
    assert!(rouges.iter().all(|rouge| rouge.contains("LYDITE_GRILLE=natif")), "{rouges:?}");
}

#[test]
fn chaque_cas_de_plus_monte_ce_qu_il_regarde_et_l_essai_eteint_joue_ce_mur() {
    let decor = Decor::neuf(false);
    let cas = |id: &str| Mur::Entier.cas().into_iter().find(|(nom, _)| *nom == id).unwrap().1(&decor);
    // Un appel refusé dans le mur est celui que la machine permet dehors, et chacun a le sien.
    for (id, appel) in [("M5", "add_key"), ("M6", "request_key"), ("M7", "keyctl")] {
        let cas = cas(id);
        assert!(matches!(cas.temoin, Temoin::Appel(quoi) if quoi == appel) && cas.commande.ends_with(appel), "{id}");
    }
    // Une absence ne prouve rien si Lydite ne portait pas la variable, ni un vide si la machine est vide.
    let e1 = cas("E1");
    for nom in [decor.cle(), decor.variable_temoin(), "TZ".to_string()] {
        assert!(e1.env.iter().any(|(posee, _)| *posee == nom), "E1 ne pose pas {nom}");
    }
    assert!(matches!(&cas("M2").temoin, Temoin::Peuple(dossier, 1) if dossier == Path::new("/run")));
    assert!(matches!(cas("M3").temoin, Temoin::Peuple(_, 2)), "le décor lui-même compte pour un");
    // Le témoin de M1 n'est sous aucun dossier que le mur ordinaire ferme déjà : seule la racine fermée le cache.
    let m1 = cas("M1");
    let connus = [&decor.personnel, &decor.kraken, &decor.config, &decor.lecture, &decor.depot];
    assert!(connus.iter().all(|connu| !m1.hote[0].0.starts_with(connu)), "{}", m1.hote[0].0.display());
    assert!(cas("M4").commande.contains(HOTE_DU_MODELE));
    assert!(matches!(cas("M8").temoin, Temoin::SansVerrou), "un verrou hérité passerait pour celui du mur");
    assert!(matches!(cas("F4a").hote[..], [(_, Etat::Absent)]), "F4a ne regarde pas la machine");
    // M9 cherche le processus même que sa commande lance.
    let m9 = cas("M9");
    assert!(matches!(&m9.temoin, Temoin::Restes(durees) if durees.len() == 1 && m9.commande.contains(&durees[0])));
    assert!(m9.commande.contains("/proc/$!/comm && echo"), "M9 dit lancé ce qui ne l'est pas");
    // La sonde du trousseau ne tient pour refus que `EPERM`, le code du verrou : sans argument, l'appel échoue
    // toujours.
    assert!(APPEL.contains(r#"(quoi in ("socket", "io_uring") or ctypes.get_errno() == 1)"#));
    // L'essai éteint joue ce mur, et pas un autre.
    let eteint = format!("#[ignore = {ETEINTE_NATIF:?}]\nfn natif_entier_");
    let suite = include_str!("../grille.rs").split(&eteint).nth(1).expect("l'essai éteint, avec son `ignore`");
    assert!(suite.split("\n}\n").next().unwrap().contains("jouer_tout(Mur::Entier)"), "il joue un autre mur");
    let _ = fs::remove_dir_all(&decor.dir);
}
