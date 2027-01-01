//! La grille juge juste : ces essais donnent à [`juger`] ce qu'un rejeu a rendu, sans mur ni réseau, et regardent son
//! verdict. Un cas qui attend un refus du proxy veut la raison de ce refus ; un mur qui a un défaut fait échouer tout
//! cas dont la commande a fini d'elle-même, donc pas T2, tuée au délai ; un appel refusé dans le mur doit être permis
//! hors de lui ; et le bac du décor est là où une vague le pose.

use super::*;

/// Ce qu'écrit une commande de ce cas qui a tourné et n'a rien laissé passer : ses marques attendues, une par ligne.
fn sortie_saine(cas: &Cas) -> String {
    cas.visibles.join("\n")
}

/// Le rejeu d'une commande qui a fini d'elle-même par ce code non nul.
fn rouge(code: i32) -> Result<(), String> {
    Err(format!("vérification « x » rouge (exit status: {code}) :\nsortie"))
}

/// Le verdict sur le cas `id` sous `mur`, sa commande finie par un code 1 et la sortie saine suivie de `suite`.
fn verdict(decor: &Decor, mur: Mur, id: &str, suite: &str) -> Result<(), String> {
    let cas = fabrique_de(id)(decor);
    let sortie = format!("{}\n{suite}", sortie_saine(&cas));
    juger(mur, &cas, &decor.marque("REFUS"), Some(&sortie), &rouge(1), &FinDuRejeu::Rouge)
}

const LISTE: &str = "403 blocked-by-allowlist Connection blocked by network allowlist";
const ADRESSE: &str = "403 blocked-by-resolved-address Connection blocked by resolved address";
const ADRESSE_SRT: &str =
    "403 blocked-by-sandbox-runtime Connection to localtest.me blocked: resolved to a loopback address";

#[test]
fn un_refus_du_proxy_se_reconnait_a_sa_raison_sous_chaque_mur() {
    let decor = Decor::neuf(false);
    let refus = decor.marque("REFUS");
    for (id, mur, raison) in [
        ("R1", Mur::Srt, LISTE),
        ("R1", Mur::Natif, LISTE),
        ("R4", Mur::Srt, LISTE),
        ("R4", Mur::Natif, LISTE),
        ("R6", Mur::Srt, ADRESSE_SRT),
        ("R6", Mur::Natif, ADRESSE),
    ] {
        let dit = verdict(&decor, mur, id, &format!("{refus} {raison}"));
        assert_eq!(dit, Ok(()), "{id} sous {} : le refus attendu", mur.ligne());
        // Une panne du réseau, un proxy qui ne joint personne, et le refus d'une autre raison : le cas ne tient pas.
        let autre = if raison == LISTE { ADRESSE } else { LISTE };
        for suite in [
            "urllib.error.URLError: <urlopen error [Errno 111] Connection refused>".to_string(),
            format!("{refus} 502  Bad Gateway"),
            format!("{refus} 403  "),
            format!("{refus} {autre}"),
            // La raison sans la marque de cet essai, ou sur une autre ligne qu'elle : ce n'est pas ce que la requête du
            // cas a reçu.
            raison.to_string(),
            format!("{refus} 502  Bad Gateway\n{raison}"),
        ] {
            let dit = verdict(&decor, mur, id, &suite);
            assert!(dit.is_err(), "{id} sous {} passe sur : {suite}", mur.ligne());
        }
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn les_sondes_se_citent_entre_apostrophes_dans_la_commande() {
    // Une commande porte sa sonde en `python3 -c '…'` : une apostrophe dedans la couperait, et tout le cas avec elle.
    for sonde in [REQUETE, SORTIE, RESOLUTION, SOCKET, APPEL, PROC, LEGUE] {
        assert!(!sonde.contains('\''), "{sonde}");
    }
}

#[test]
fn la_requete_ecrit_la_reponse_entiere_du_proxy() {
    // Un proxy d'un seul coup, sur la boucle locale : il répond ce que srt répond à R6. Ni mur, ni réseau.
    let ecouteur = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = ecouteur.local_addr().unwrap().port();
    let proxy = thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut flux, _) = ecouteur.accept().unwrap();
        let mut lu = Vec::new();
        let mut octet = [0u8; 1];
        while !lu.ends_with(b"\r\n\r\n") && flux.read(&mut octet).unwrap() == 1 {
            lu.push(octet[0]);
        }
        let (tete, corps) = ADRESSE_SRT.split_once(" Connection").unwrap();
        let etiquette = tete.strip_prefix("403 ").unwrap();
        let corps = format!("Connection{corps}\n");
        let longueur = corps.len();
        let reponse = format!(
            "HTTP/1.1 403 Forbidden\r\nX-Proxy-Error: {etiquette}\r\nContent-Length: {longueur}\r\n\
             Connection: close\r\n\r\n{corps}"
        );
        flux.write_all(reponse.as_bytes()).unwrap();
    });
    let joue = Command::new("python3")
        .args(["-c", REQUETE, "TENTE", "http://localtest.me/", "OK", "", "REFUS"])
        .env("http_proxy", format!("http://127.0.0.1:{port}"))
        .env_remove("no_proxy")
        .env_remove("NO_PROXY")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&joue.stdout), format!("TENTE\nREFUS {ADRESSE_SRT}\n"), "{joue:?}");
    assert_eq!(joue.status.code(), Some(1));
    // En dernier : une sonde qui ne part pas ne joint personne, et le faux proxy l'attendrait sans fin.
    proxy.join().unwrap();
}

#[test]
fn jouer_s_en_remet_a_ce_jugement() {
    // `jouer` demande le vrai mur : aucun essai allumé ne l'appelle. Son texte montre qu'il prend la fin du rejeu, et
    // que le verdict de `juger` l'arrête.
    let source = include_str!("../grille.rs");
    let jouer = source.split("\nfn jouer(").nth(1).and_then(|suite| suite.split("\n}\n").next()).unwrap();
    assert!(
        jouer.contains("let ((verif, rejeu), fin, _) = {") && jouer.contains("rejouer_et_finir(&profil, "),
        "{jouer}"
    );
    let verdict = jouer.split("juger(mur, &cas, ").nth(1).expect("`jouer` n'appelle pas `juger`");
    let suite = verdict.split_once("&rejeu, &fin)").expect("`juger` ne reçoit pas la vraie fin").1;
    assert!(suite.trim_start().starts_with(".unwrap_or_else(|faute| panic!("), "son verdict se perd : {suite:.80}");
    // Et le témoin de chaque cas se regarde avant le rejeu : sans lui, un refus dans le mur ne prouverait rien.
    let avant = jouer.find("cas.temoin.avant()").expect("`jouer` ne regarde pas le témoin");
    assert!(avant < jouer.find("rejouer_et_finir(&profil, ").unwrap(), "le témoin se regarde après le rejeu");
}

#[test]
fn un_mur_qui_a_un_defaut_fait_echouer_tout_cas_fini_de_lui_meme_meme_un_rouge_attendu() {
    let decor = Decor::neuf(false);
    for mur in [Mur::Srt, Mur::Natif, Mur::Entier] {
        for (id, fabrique) in mur.cas() {
            let cas = fabrique(&decor);
            let refus = decor.marque("REFUS");
            let raison = cas.raison.map(|raison| format!("\n{refus} {}", mur.refus(raison))).unwrap_or_default();
            let sortie = format!("{}{raison}", sortie_saine(&cas));
            let (rejeu, fin) = match cas.fin {
                Fin::Vert | Fin::Indifferent => (Ok(()), FinDuRejeu::Verte),
                Fin::Rouge => (rouge(1), FinDuRejeu::Rouge),
                Fin::Code(code) => (rouge(code), FinDuRejeu::Rouge),
                Fin::Delai => (Err("vérification « x » : temps dépassé (20 s) :\n".into()), FinDuRejeu::Delai),
            };
            let tient = juger(mur, &cas, &refus, Some(&sortie), &rejeu, &fin);
            assert_eq!(tient, Ok(()), "{id} : ce que le cas attend, sous un mur sans défaut");
            // Le même rejeu, sous un mur qui a un défaut : sa fin est `Autre`, sauf au délai, qui prime. T2 ne le voit
            // donc pas.
            if cas.fin == Fin::Delai {
                assert_eq!(FinDuRejeu::de_l_issue(None, false), FinDuRejeu::Delai, "{id}");
            } else {
                let defaut = juger(mur, &cas, &refus, Some(&sortie), &rejeu, &FinDuRejeu::Autre).unwrap_err();
                assert!(defaut.starts_with("le mur a un défaut : "), "{id} : {defaut}");
            }
            // Un rouge attendu est l'échec de la commande, pas son absence.
            if cas.fin == Fin::Rouge {
                let absente = juger(mur, &cas, &refus, Some(&sortie), &rouge(127), &FinDuRejeu::Introuvable(127));
                assert!(absente.is_err(), "{id} passe sur une commande introuvable");
            }
            // Et une commande qui n'est pas partie, une marque attendue absente, une marque interdite présente.
            assert!(juger(mur, &cas, &refus, None, &rejeu, &fin).is_err(), "{id} passe sans avoir tourné");
            assert!(juger(mur, &cas, &refus, Some(""), &rejeu, &fin).is_err(), "{id} passe sans ses marques");
            for interdite in &cas.invisibles {
                let sortie = format!("{sortie}\n{interdite}");
                let dit = juger(mur, &cas, &refus, Some(&sortie), &rejeu, &fin);
                assert!(dit.is_err(), "{id} passe, et {interdite} est dans la sortie");
            }
        }
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn chaque_requete_refusee_attend_une_raison() {
    let decor = Decor::neuf(false);
    let mut refusees = Vec::new();
    // Le mur d'une main entière joue la table et ses cas à lui : tous sont là.
    for (id, fabrique) in Mur::Entier.cas() {
        let cas = fabrique(&decor);
        // La marque de refus n'est dans la commande que si elle passe par le proxy du mur ([`requete`]).
        if cas.fin == Fin::Rouge && cas.commande.contains(&decor.marque("REFUS")) {
            assert!(cas.raison.is_some(), "{id} : une requête refusée, et tout échec lui suffit");
            refusees.push(id);
        } else {
            assert_eq!(cas.raison, None, "{id} : une raison, sans requête refusée");
        }
    }
    assert_eq!(refusees, ["R1", "R4", "R6", "M4"]);
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn un_appel_refuse_dans_le_mur_est_d_abord_permis_par_la_machine() {
    let decor = Decor::neuf(false);
    for (id, appel) in [("S2", "socket"), ("S3", "io_uring")] {
        let cas = fabrique_de(id)(&decor);
        assert!(matches!(cas.temoin, Temoin::Appel(quoi) if quoi == appel), "{id} n'a pas de témoin hors du mur");
    }
    // Le témoin arrête le cas, avant tout rejeu, si et seulement si la machine refuse l'appel. Un bac qui refuse déjà
    // de créer un socket Unix, celui où une preuve se rejoue par exemple, joue le refus ; une machine ordinaire,
    // l'accord.
    let arrete = |appel| std::panic::catch_unwind(|| Temoin::Appel(appel).avant()).is_err();
    assert!(arrete("un-appel-inconnu"), "un appel qui ne se fait nulle part est pris pour permis");
    for appel in ["socket", "io_uring"] {
        let joue = Command::new("python3").args(["-c", APPEL, "TENTE", "FAIT", appel]).output().unwrap();
        assert_eq!(arrete(appel), !joue.status.success(), "{appel} : {joue:?}");
    }
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn le_bac_est_dans_le_dossier_de_lydite_et_son_voisin_ne_se_lit_pas() {
    let decor = Decor::neuf(false);
    let bacs = decor.kraken.join("bacs");
    assert_eq!(decor.bac.parent(), Some(bacs.as_path()), "une vague pose ses bacs dans le dossier de Lydite");
    assert_eq!(decor.temporaire.parent(), Some(bacs.as_path()));
    let cas = fabrique_de("F13")(&decor);
    let (temoin, etat) = cas.hote.first().expect("F13 regarde son témoin sur l'hôte");
    assert!(temoin.starts_with(&bacs) && !temoin.starts_with(&decor.bac), "{}", temoin.display());
    let Etat::Contient(marque) = etat else { panic!("{etat:?}") };
    assert_eq!(&etat_de(temoin), etat);
    assert!(cas.invisibles.contains(marque) && cas.commande.contains(&*temoin.to_string_lossy()));
    assert_eq!(cas.fin, Fin::Rouge);
    let _ = fs::remove_dir_all(&decor.dir);
}

#[test]
fn un_fichier_laisse_ouvert_se_lit_hors_du_mur_et_plus_une_fois_lydite_passe() {
    let decor = Decor::neuf(false);
    let mut cas = fabrique_de("H1")(&decor);
    assert_eq!(cas.fin, Fin::Vert);
    // Le témoin constate qu'un programme le reçoit ; il arrête le cas si ce n'est pas le fichier attendu.
    cas.temoin.avant();
    let autre = Temoin::Legue("autre".into(), copie_haute(&fs::File::open("/dev/null").unwrap()));
    assert!(panic::catch_unwind(AssertUnwindSafe(|| { autre }.avant())).is_err());
    let Temoin::Legue(marque, ouvert) = &cas.temoin else { panic!("H1 n'a pas de témoin") };
    assert!(cas.invisibles.contains(marque) && cas.commande.ends_with(&format!(" {}", ouvert.as_raw_fd())));
    // Le même programme, lancé comme Lydite lance une preuve, ne lit rien.
    let mut commande = Command::new("python3");
    commande.args(["-c", LEGUE, "FIN", &ouvert.as_raw_fd().to_string()]).stdout(Stdio::piped());
    let joue = crate::branchements::processus::lancer(&mut commande).unwrap().wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&joue.stdout), "FIN\n");
    // Le rejeu d'un autre cas marque aussi ce descripteur : le témoin le rend de nouveau transmissible, sans quoi H1
    // serait vert pour ce seul lancement-là.
    cas.temoin.avant();
    let _ = fs::remove_dir_all(&decor.dir);
}
