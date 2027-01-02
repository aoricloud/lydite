//! L'essai à blanc du conducteur ([`a_blanc`]) : dans le mur de sa main, sans tâche, sans clé et sans hôte à joindre.

use super::*;
use crate::branchements::muree::{Echec, Essai, a_blanc, a_blanc_en};
use crate::branchements::natif::{self, longueur_du_socket};
use crate::branchements::srt::refus_du_mur_de_la_main;
use crate::coeur::erreur::Code;

/// Ce qu'un essai à blanc a dit de travers : la raison du conducteur.
fn raison(essai: Result<Essai, Echec>) -> String {
    match essai {
        Err(Echec::Conducteur(raison) | Echec::Cle(raison)) => raison,
        autre => panic!("{autre:?}"),
    }
}

impl Banc {
    /// Rien d'un essai à blanc ne reste dans le dossier de Lydite.
    fn rien_de_l_essai(&self) {
        let restes = [noms(&self.kraken), noms(&self.kraken.join("bacs"))].concat();
        let reste = |nom: &String| ["essai-", "verif-"].iter().any(|debut| nom.starts_with(debut));
        assert!(!restes.iter().any(|nom| reste(nom) || nom.ends_with(".tmp") || nom.ends_with(".net")), "{restes:?}");
    }
}

/// Les arguments et les variables d'un mur, ce qui y change d'une main à l'autre remplacé par sa forme.
fn sans_ses_noms((arguments, variables): &(Vec<String>, Vec<String>)) -> Vec<String> {
    let ecrits: Vec<&String> =
        (0..arguments.len()).filter(|&i| arguments[i] == "--bind").map(|i| &arguments[i + 1]).collect();
    let [bac, temporaire, ..] = ecrits[..] else { panic!("{arguments:?}") };
    let copie = arguments.iter().find(|argument| argument.ends_with(".conducteur")).unwrap();
    let socket = arguments.iter().find(|argument| argument.ends_with(".net")).unwrap();
    let verrou = arguments.iter().find(|argument| argument.ends_with(".bpf")).unwrap();
    let noms =
        [(verrou, "<verrou>"), (temporaire, "<temporaire>"), (socket, "<socket>"), (copie, "<copie>"), (bac, "<bac>")];
    let forme = |ligne: &String| noms.iter().fold(ligne.clone(), |ligne, (nom, forme)| ligne.replace(*nom, forme));
    // La ligne que la coquille joue cite son chemin : elle se compare à part.
    arguments[..arguments.len() - 1].iter().chain(variables).map(forme).collect()
}

#[test]
fn l_essai_a_blanc_se_joue_dans_le_mur_de_la_main_sans_tache_ni_cle_ni_hote() {
    dans_son_environnement(|banc| {
        let suite = r#"
if "--check" in sys.argv:
    rendre(found=" 1.2\x1b\n", tried="1" * 80)
else:
    travailler()
    rendre()"#;
        let profil = banc.profil(suite, "reseau = paquets.exemple.test\n");
        let essai = a_blanc(&profil, &banc.kraken).unwrap();
        // Sans leurs blancs et sans un caractère qui commande le terminal : le script les écrit lui-même.
        let attendu = Essai { trouvee: Some("1.2\\u{1b}".into()), essayee: Some("1".repeat(80)), liens: Vec::new() };
        assert_eq!(essai, attendu);
        banc.rien_de_l_essai();
        let [recu] = &banc.recus()[..] else { panic!("un essai") };
        // Dans un bac à lui, neuf et vide.
        let bacs = banc.kraken.join("bacs").join("essai-");
        assert!(texte(recu, "dossier").starts_with(bacs.to_str().unwrap()), "{recu:?}");
        assert_eq!(champ(recu, "contenu"), &Json::Liste(Vec::new()));
        // Le prix, le modèle et l'adresse, comme une main ; ni tâche, ni clé, nulle part.
        let Json::Objet(demande) = json::document(texte(recu, "demande").trim_end()).unwrap() else {
            panic!("un objet")
        };
        assert_eq!(
            demande.keys().map(|cle| cle.as_str()).collect::<Vec<_>>(),
            ["api", "delai", "modele", "plafond", "prix"]
        );
        assert_eq!((texte(recu, "suite"), champ(recu, "isole")), ("", &Json::Nombre("1".into())));
        assert!(matches!(champ(recu, "argv"), Json::Liste(argv) if argv[1..] == [Json::Texte("--check".into())]));
        for notes in ["recu.txt", "faux/murs.txt", "faux/filtres.txt"] {
            assert!(!banc.lire(notes).contains(CLE), "la clé est dans {notes}");
        }
        banc.cle_nulle_part();
        // Une vraie main ensuite : le même mur, à ces noms près, et `--check` de moins.
        assemblee("a", &banc.vague(&profil).0);
        let murs = banc.murs();
        let des_mains: Vec<_> = murs.iter().filter(|(mur, _)| mur.last().unwrap().contains(".conducteur")).collect();
        let [a_blanc, main] = des_mains[..] else { panic!("deux murs") };
        assert_eq!(sans_ses_noms(a_blanc), sans_ses_noms(main));
        let [essai, main] = [a_blanc, main].map(|(arguments, _)| arguments.last().unwrap());
        assert!(essai.ends_with(".conducteur' --check") && main.ends_with(".conducteur'"), "{essai}\n{main}");
        // Son filtre tourne, et ne permet aucun hôte : ni celui du modèle, ni ceux de `reseau`.
        let filtres = banc.lire("faux/filtres.txt");
        let premier: Vec<&str> = filtres.lines().next().unwrap().split(' ').collect();
        assert_eq!(premier[4], "nobody.invalid", "{filtres}");
        assert!(filtres.contains("paquets.exemple.test,api.exemple.test"), "{filtres}");
        // `doctor` mesure le socket sans le créer : la longueur est celle du vrai.
        assert_eq!(longueur_du_socket(&banc.kraken), premier[2].len(), "{filtres}");
    });
}

#[test]
fn un_conducteur_qui_ne_forme_pas_son_agent_dit_pourquoi_et_ne_laisse_rien() {
    dans_son_environnement(|banc| {
        let jouer = |programme: &str, suite: &str| {
            let profil = banc.profil_par(programme, &format!("{DEBUT}{suite}\n"), "");
            let essai = a_blanc(&profil, &banc.kraken);
            banc.rien_de_l_essai();
            // Sa clé montrée, elle est à révoquer, et le mur n'y est pour rien.
            let cle = matches!(essai, Err(Echec::Cle(_)));
            let raison = raison(essai);
            assert_eq!(cle, suite.contains("fournisseur-1234"), "{raison}");
            if cle {
                return raison;
            }
            // Un dossier oublié dans `lecture` est la première cause : ce que le mur ferme se dit chaque fois.
            let ferme = raison.lines().last().unwrap();
            assert!(ferme.starts_with("this wall closes /") && ferme.contains("`lecture`"), "{raison}");
            raison
        };
        let muet = jouer("python3", "print('la raison', file=sys.stderr)\nsys.exit(4)");
        assert!(muet.contains("no result (exit status: 4)") && muet.contains("la raison"), "{muet}");
        let echec = "rendre(subtype='error_during_execution', is_error=True, result='Hermes is not found')";
        assert!(jouer("python3", echec).contains("Hermes is not found"));
        // Il ne reçoit pas la clé ; s'il la tient d'ailleurs, sa raison se montre sans elle.
        let bavard = jouer("python3", &format!("print('la clé : {CLE}', file=sys.stderr)\nsys.exit(4)"));
        assert!(bavard.contains("la clé : [key]") && !bavard.contains(CLE), "{bavard}");
        // De même quand la coupe des erreurs, à 4000 signes, tombe au milieu d'elle.
        let coupee = jouer("python3", &format!("print('{CLE}' + 'y' * 3990, file=sys.stderr)\nsys.exit(4)"));
        assert!(coupee.contains("\n[key]yyy") && !coupee.contains("1234yyy"), "{coupee}");
        // Ou celle de leur lecture, à 4 Mio, dont les blancs s'ôtent ensuite.
        let lue = jouer("python3", &format!("sys.stderr.write('{CLE}' + ' ' * (4 * 1024 * 1024 - 35))\nsys.exit(4)"));
        assert!(lue.ends_with("\n[key]") && !lue.contains("eurre-de-la"), "{lue}");
        // Et de ses autres écritures, que Lydite chercherait dans ce que laisse une main.
        let autres = jouer("python3", "print('leurre-d...1234 et fournisseur-1234', file=sys.stderr)\nsys.exit(4)");
        assert!(autres.contains("[key] et [key]"), "{autres}");
        // Un succès dit, puis une sortie en erreur : pas un succès.
        assert!(jouer("python3", "rendre(found='1')\nsys.exit(3)").contains("exit status: 3"));
        assert!(jouer("pas-de-python", "rendre()").contains("pas-de-python is not in the wall"));
        // Même si son chemin porte une barre inverse, que l'`echo` de `dash` lirait.
        let inverse = r"/pas/la\custom/python3";
        assert!(jouer(inverse, "rendre()").contains(&format!("{inverse} is not in the wall")));
        // Une apostrophe, que la coquille lirait.
        assert!(jouer("/pas/l'agent/python3", "rendre()").contains("\n/pas/l'agent/python3 is not in the wall, "));
        // Même si son chemin est plus long que la fin des erreurs que Lydite garde.
        assert!(jouer(&format!("/{}", "p".repeat(4094)), "rendre()").contains("ppp is not in the wall"));
        // Même si ce chemin est aussi la clé, que Lydite masque ensuite.
        let mut profil = banc.profil_par("pas-de-python", &format!("{DEBUT}rendre()\n"), "");
        profil.fournir(|_| Some("pas-de-python".into())).unwrap();
        assert!(raison(a_blanc(&profil, &banc.kraken)).contains("\n[key] is not in the wall"));
        // Un conducteur changé depuis son accord ne se lance pas, même à blanc.
        let profil = banc.profil("rendre()", "");
        let murs = banc.murs().len();
        fs::write(banc.conducteur(), "autre").unwrap();
        assert!(raison(a_blanc(&profil, &banc.kraken)).contains("has changed since it was accepted"));
        assert_eq!(banc.murs().len(), murs);
        banc.rien_de_l_essai();
    });
}

#[test]
fn un_mur_qui_ne_se_monte_pas_est_un_refus_du_mur_et_non_du_conducteur() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let refus = || match a_blanc(&profil, &banc.kraken) {
            Err(Echec::Mur(erreur)) => refus_du_mur_de_la_main(erreur),
            autre => panic!("{autre:?}"),
        };
        // `bwrap` part et ne monte rien ; puis le relais du réseau, dans le mur, tombe.
        for (marque, dit) in [("casse", "bwrap: rien ne se monte"), ("tombe", "lydite-reseau: le relais tombe")] {
            let marque = banc.racine.join("faux").join(marque);
            fs::write(&marque, format!("{dit}\n")).unwrap();
            let refus = refus();
            fs::remove_file(&marque).unwrap();
            assert_eq!(refus.code, Code::MurRefuse, "{refus}");
            assert!(refus.preuve.contains("its wall did not start it") && refus.preuve.contains(dit), "{refus}");
            assert!(refus.correction.starts_with("Read what the proof says"), "{refus}");
            banc.rien_de_l_essai();
        }
        // Ce que le mur dit se montre sans la clé, comme ce que dit le conducteur.
        fs::write(banc.racine.join("faux/casse"), format!("bwrap: {CLE}\n")).unwrap();
        let refus_masque = refus();
        fs::remove_file(banc.racine.join("faux/casse")).unwrap();
        assert!(refus_masque.preuve.contains("bwrap: [key]") && !refus_masque.preuve.contains(CLE), "{refus_masque}");
        // Un chemin de `lecture` absent, qui porte les mots de l'autre cas, n'y change rien.
        let ailleurs = banc.profil("rendre()", "lecture = /srv/essai is not in the wall\n");
        let marque = banc.racine.join("faux/casse");
        fs::write(&marque, "bwrap: rien ne se monte\n").unwrap();
        assert!(matches!(a_blanc(&ailleurs, &banc.kraken), Err(Echec::Mur(_))));
        fs::remove_file(&marque).unwrap();
        // La copie du conducteur ne s'écrit pas dans le dossier de Lydite : rien ne part, et le conducteur n'y est pour
        // rien.
        let murs = banc.murs().len();
        let fige = |fige: bool| {
            let droits = if fige { 0o500 } else { 0o700 };
            fs::set_permissions(&banc.kraken, fs::Permissions::from_mode(droits)).unwrap();
        };
        fs::create_dir_all(banc.kraken.join("bacs")).unwrap();
        fige(true);
        // Sous root, les droits d'un dossier n'arrêtent rien : le reste de l'essai se saute.
        if fs::write(banc.kraken.join("temoin"), "").is_ok() {
            fige(false);
            return eprintln!("fin de l'essai sautée : ce processus écrit dans un dossier en mode 500 (root ?)");
        }
        let refus = refus();
        fige(false);
        assert!(refus.code == Code::MurRefuse && refus.preuve.contains("is not copied to"), "{refus}");
        assert_eq!((banc.murs().len(), banc.lire("recu.txt")), (murs, String::new()));
        banc.rien_de_l_essai();
    });
}

#[test]
fn les_marques_du_mur_qu_ecrit_le_conducteur_ne_chassent_pas_son_resultat() {
    dans_son_environnement(|banc| {
        for marques in [&["lydite: the hand starts"; 3][..], &["lydite: no program in the wall"; 3]] {
            let marques: String = marques.iter().map(|marque| format!("print('{marque}')\n")).collect();
            let essai = a_blanc(&banc.profil(&format!("{marques}rendre(found='1.2')"), ""), &banc.kraken).unwrap();
            assert_eq!(essai.trouvee.as_deref(), Some("1.2"), "{marques}");
            assemblee("a", &banc.vague(&banc.profil(&format!("{marques}travailler()\nrendre()"), "")).0);
            // Sans résultat, elles ne font pas croire à un mur qui ne s'est pas formé : le conducteur a tourné, et la
            // main vaut son plafond, quel que soit son code.
            let muette = banc.profil(&format!("{marques}sys.exit(127)"), "");
            let muet = raison(a_blanc(&muette, &banc.kraken));
            assert!(muet.contains("no result (exit status: 127)"), "{muet}");
            assert_eq!(usages(&banc.vague(&muette).1).last(), Some(&(0, PLAFOND)), "{marques}");
        }
        // Une ligne qui y ressemble n'en est pas une.
        for ligne in ["dit : lydite: no program in the wall", "lydite: no program in the wall.", "lydite: autre chose"]
        {
            assert!(a_blanc(&banc.profil(&format!("print('{ligne}')\nrendre()"), ""), &banc.kraken).is_ok(), "{ligne}");
        }
    });
}

#[test]
fn un_programme_qui_ne_se_lance_pas_ne_coute_rien() {
    dans_son_environnement(|banc| {
        // Un fichier sans droit d'exécution, un dossier, un mot de la coquille : `dash` les trouve tous.
        let inerte = banc.racine.join("agent/inerte");
        fs::write(&inerte, "").unwrap();
        fs::set_permissions(&inerte, fs::Permissions::from_mode(0o644)).unwrap();
        for programme in [inerte.to_str().unwrap(), "/usr/bin", "if"] {
            let profil = banc.profil_par(programme, &format!("{DEBUT}travailler()\nrendre()\n"), "");
            let dit = raison(a_blanc(&profil, &banc.kraken));
            assert!(dit.contains(&format!("{programme} is not in the wall, or is no program there")), "{dit}");
            let (issue, notes) = banc.vague(&profil);
            assert!(issue.is_err() && usages(&notes).is_empty(), "{programme} : {notes:?}");
        }
        assert!(banc.recus().is_empty(), "rien de la main n'a tourné");
    });
}

#[test]
fn un_mur_qui_finit_en_127_sans_la_marque_reste_en_cause() {
    dans_son_environnement(|banc| {
        let bwrap = "#!/bin/sh\n[ \"$1\" = --version ] && exit 0\necho 'bwrap: no sh' >&2\nexit 127\n";
        fs::write(banc.racine.join("faux/bwrap"), bwrap).unwrap();
        let essai = a_blanc(&banc.profil("rendre()", ""), &banc.kraken);
        assert!(matches!(essai, Err(Echec::Mur(_))), "{essai:?}");
    });
}

#[test]
fn une_version_en_utf_16_se_masque_avant_que_ses_signes_s_echappent() {
    dans_son_environnement(|banc| {
        let suite = format!("rendre(found='{}'.encode('utf-16-be').decode())", &CLE[CLE.len() - 16..]);
        let profil = banc.profil(&suite, "");
        let octets = CLE[CLE.len() - 16..].encode_utf16().flat_map(u16::to_be_bytes).collect();
        let dite = json::chaine(&String::from_utf8(octets).unwrap());
        let json = json::document(&format!(r#"{{"found":{dite}}}"#)).unwrap();
        assert_eq!(Essai::lu(&json, profil.cle_a_chercher()).trouvee.as_deref(), Some("[key]"));
        assert!(matches!(a_blanc(&profil, &banc.kraken), Err(Echec::Cle(_))));
    });
}

#[test]
fn la_main_elle_meme_recoit_le_verrou_de_sa_sorte() {
    use crate::coeur::verrou::{Architecture, filtre_de_la_main};
    dans_son_environnement(|banc| {
        let architecture = if cfg!(target_arch = "x86_64") { Architecture::X86_64 } else { Architecture::Aarch64 };
        // Le faux `bwrap`, dont le second appel garde aussi le verrou qu'il reçoit au descripteur 9.
        let garde = "  --version) exit 0 ;;\n  --bind) cat <&9 > \"$(mktemp \"$ici/verrou.XXXXXX\")\" ;;";
        let bwrap = FAUX_BWRAP.replace("  --version) exit 0 ;;", garde);
        fs::write(banc.racine.join("faux/bwrap"), bwrap).unwrap();
        let verrous = || {
            let noms = noms(&banc.racine.join("faux")).into_iter().filter(|nom| nom.starts_with("verrou."));
            noms.map(|nom| fs::read(banc.racine.join("faux").join(nom)).unwrap()).collect::<Vec<_>>()
        };
        let profil = banc.profil("if '--check' not in sys.argv: travailler()\nrendre()", "");
        // L'essai du conducteur : un seul mur, celui de la main ; puis une main et ses preuves.
        a_blanc(&profil, &banc.kraken).unwrap();
        assert_eq!(verrous(), [filtre_de_la_main(architecture)]);
        assemblee("a", &banc.vague(&profil).0);
        let verrous = verrous();
        assert!(verrous.len() > 2 && verrous.iter().all(|verrou| *verrou == filtre_de_la_main(architecture)));
    });
}

#[test]
fn un_essai_trop_long_est_tue_avec_ce_qu_il_a_lance_et_ne_laisse_rien() {
    dans_son_environnement(|banc| {
        let suite = "import subprocess\n\
                     subprocess.run(['setsid', 'sh', '-c', 'sleep 300 & echo $! > ' + ici + '/enfant'])\n\
                     time.sleep(300)";
        let profil = banc.profil(suite, "");
        let debut = Instant::now();
        let raison = raison(a_blanc_en(&profil, &banc.kraken, Duration::from_secs(10)));
        assert!(debut.elapsed() < DELAI && raison.contains("timed out"), "{raison}");
        let enfant: u32 = banc.lire("enfant").trim().parse().unwrap();
        assert!(crate::essais::meurt(enfant), "le petit-enfant {enfant} survit");
        banc.rien_de_l_essai();
        assert!(!banc.kraken.join("fil.jsonl").exists(), "un essai ne note rien au fil");
    });
}

#[test]
fn un_lien_que_lecture_nomme_se_dit_avec_son_chemin_reel() {
    dans_son_environnement(|banc| {
        let (lien, reel) = (banc.racine.join("agent/lien"), banc.racine.join("agent/v1"));
        fs::create_dir(&reel).unwrap();
        std::os::unix::fs::symlink("v1", &lien).unwrap();
        let profil = banc.profil("rendre(found='1.2')", &format!("lecture = {}\n", lien.display()));
        let essai = a_blanc(&profil, &banc.kraken).unwrap();
        let (lien, reel) = (lien.display(), reel.display());
        let attendu = format!(
            "it finds version 1.2 of its agent. `lecture` names {lien}, a path that goes through a link, to {reel}: \
             the hand can replace this link, so nothing is sure of what goes through it once the agent has started. \
             Name {reel} if the conductor finds its agent there, or install the agent at a path without a link"
        );
        assert_eq!(essai.to_string(), attendu);
        // Nommé par son chemin réel, il n'y a rien à en dire. Et la forme masquée d'une clé ne se montre pas.
        let profil = banc.profil("rendre(found='1.2 leurre-d...1234')", &format!("lecture = {reel}\n"));
        assert_eq!(a_blanc(&profil, &banc.kraken).unwrap().to_string(), "it finds version 1.2 [key] of its agent");
    });
}

/// Le filtre écrit en clair les noms qu'on lui demande. Un Lydite tué pendant l'essai n'en laisse rien : tant que
/// l'essai tourne, aucun nom du dossier de Lydite n'y mène. Il se lit quand même, jusqu'à la dernière ligne, que le
/// filtre écrit ici en s'arrêtant.
#[test]
fn la_cle_demandee_a_un_hote_pendant_l_essai_se_voit_et_aucun_nom_de_fichier_n_y_mene() {
    dans_son_environnement(|banc| {
        // Le vrai filtre met ce nom en minuscules, ce que la clé n'est pas.
        let (cle, minuscules) = ("Leurre-De-La-Cle-Du-Fournisseur-1234", "leurre-de-la-cle-du-fournisseur-1234");
        let suite = "vus = []\n\
                     for dossier, _, noms in os.walk(ici + \"/l'a\"):\n    \
                     for nom in noms:\n        \
                     vus.append(nom + ' ' + open(os.path.join(dossier, nom), errors='replace').read())\n\
                     open(ici + '/pendant.json', 'w').write(json.dumps(vus))\n\
                     rendre(found='1.2')";
        let mut profil = banc.profil(suite, "");
        profil.fournir(|_| Some(cle.into())).unwrap();
        // Comme le vrai, il ouvre son journal une fois, avant `ready`.
        let filtre = |avant: &str, apres: &str| {
            let dit = |nom: &str| if nom.is_empty() { ":".into() } else { format!("echo 'refuse {nom} 443' >&5") };
            let joue = format!("exec 5>> \"$7\"; {}; echo ready; cat > /dev/null; {}; exit 0", dit(avant), dit(apres));
            let faux = FAUX_RESEAU
                .replace("if [ \"$1\" = filtre ]; then\n", &format!("if [ \"$1\" = filtre ]; then\n{joue}\n"));
            fs::write(banc.racine.join("faux/lydite-reseau"), faux).unwrap();
        };
        let hote = format!("{minuscules}.exemple.test");
        for (avant, apres) in [(hote.as_str(), ""), ("", hote.as_str())] {
            filtre(avant, apres);
            let essai = a_blanc(&profil, &banc.kraken);
            assert!(matches!(essai, Err(Echec::Cle(_))), "« {avant} », « {apres} » : {essai:?}");
            let pendant = banc.lire("pendant.json");
            assert!(pendant.contains("essai.conducteur ") && pendant.contains("essai.profil "), "{pendant}");
            assert!(!pendant.contains(minuscules) && !pendant.contains(".reseau "), "{pendant}");
            banc.rien_de_l_essai();
        }
        filtre("autre.exemple.test", "autre.exemple.test");
        assert_eq!(a_blanc(&profil, &banc.kraken).unwrap().trouvee.as_deref(), Some("1.2"));
        banc.rien_de_l_essai();
    });
}

#[test]
fn une_version_qui_est_la_fin_de_la_cle_se_masque_sans_le_blanc_qui_l_ouvre() {
    dans_son_environnement(|banc| {
        let mut profil = banc.profil("rendre(found=' fournisseur-123')", "");
        profil.fournir(|_| Some("leurre-de-la-cle fournisseur-123".into())).unwrap();
        let json = json::document(r#"{"found":" fournisseur-123"}"#).unwrap();
        assert_eq!(Essai::lu(&json, profil.cle_a_chercher()).trouvee.as_deref(), Some("[key]"));
        assert!(matches!(a_blanc(&profil, &banc.kraken), Err(Echec::Cle(_))));
    });
}

#[test]
fn un_filtre_qui_manque_a_la_main_se_voit_sans_ligne_reseau() {
    let sans_filtre = |faux: &Path| [faux.join("bwrap"), faux.join("pas-de-lydite-reseau")];
    dans_l_environnement(sans_filtre, &[], |banc| {
        let profil = banc.profil("rendre()", "");
        let mur = |dossier: &Path| match a_blanc(&profil, dossier) {
            Err(Echec::Mur(erreur)) => refus_du_mur_de_la_main(erreur),
            autre => panic!("{autre:?}"),
        };
        let refus = mur(&banc.kraken);
        assert_eq!(refus.code, Code::MurRefuse);
        assert!(
            refus.preuve.contains("needs lydite-reseau") && refus.preuve.contains("pas-de-lydite-reseau"),
            "{refus}"
        );
        assert!(!refus.preuve.contains("allows domains") && !refus.preuve.contains("`true`"), "{refus}");
        assert!(refus.correction.starts_with("Build lydite-reseau"), "{refus}");
        // Cette sorte n'a pas d'autre mur : aucun ne lui est conseillé.
        assert!(!refus.correction.contains("mur = exige") && !refus.correction.contains("mur = demande"), "{refus}");
        banc.rien_de_l_essai();
        assert_eq!(banc.murs().len(), 0, "rien n'est parti");
    });
}

#[test]
fn un_filtre_muet_ou_un_socket_trop_long_est_un_refus_du_mur() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let mur = |dossier: &Path| match a_blanc(&profil, dossier) {
            Err(Echec::Mur(erreur)) => refus_du_mur_de_la_main(erreur),
            autre => panic!("{autre:?}"),
        };
        let long = banc.kraken.join("x".repeat(100));
        fs::create_dir(&long).unwrap();
        let refus = mur(&long);
        assert!(refus.correction.starts_with("Use a shorter Lydite state folder"), "{refus}");
        // Ce dossier-là aussi est rangé : son bac effacé, il ne reste que `bacs`, vide.
        assert_eq!((noms(&long), noms(&long.join("bacs"))), (vec!["bacs".to_string()], Vec::new()));
        fs::write(banc.racine.join("faux/muet"), "").unwrap();
        let refus = mur(&banc.kraken);
        assert!(refus.preuve.contains("le filtre ne part pas"), "{refus}");
        assert!(refus.correction.contains("before it says ready"), "{refus}");
        banc.rien_de_l_essai();
        assert_eq!(banc.murs().len(), 0, "rien n'est parti");
    });
}

#[test]
fn l_essai_dit_la_version_trouvee_a_cote_de_celle_essayee() {
    let dit = |trouvee: Option<&str>, essayee: Option<&str>| {
        Essai { trouvee: trouvee.map(String::from), essayee: essayee.map(String::from), liens: Vec::new() }.to_string()
    };
    assert_eq!(dit(Some("1.2"), Some("1.2")), "it finds version 1.2 of its agent, the one it was tried with");
    let autre = "it finds version 1.3 of its agent, which is not the one it was tried with (1.2): it may break";
    assert_eq!(dit(Some("1.3"), Some("1.2")), autre);
    assert_eq!(dit(Some("1.3"), None), "it finds version 1.3 of its agent");
    assert_eq!(dit(None, Some("1.2")), "it does not say which version of its agent it finds");
    // Chacune se coupe à 60 signes, une fois comparée.
    let [longue, voisine] = ["a", "b"].map(|fin| "1".repeat(60) + fin);
    assert_eq!(dit(Some(&longue), None), format!("it finds version {} of its agent", "1".repeat(60)));
    assert!(dit(Some(&longue), Some(&voisine)).contains("which is not the one it was tried with"));
}

#[test]
fn une_preuve_qui_ne_trouve_pas_son_programme_dit_ce_que_le_mur_ferme() {
    dans_son_environnement(|banc| {
        let (profil, bac) = (banc.profil("rendre()", ""), banc.racine.join("bac"));
        fs::create_dir(&bac).unwrap();
        let rejouer = |profil: &Profil, commande: &str| {
            let (programme, maison) = (natif::programme(), natif::maison().unwrap());
            let journal = banc.racine.join("journal");
            natif::rejouer_et_finir(&programme, &maison, profil, commande, &bac, &journal).0.1.unwrap_err()
        };
        for (commande, dit) in [("programme-absent", true), ("exit 126", true), ("exit 1", false)] {
            let erreur = rejouer(&profil, commande);
            // Juste sous l'en-tête : `lydite status` ne montre que la dernière ligne, celle de la preuve.
            let lignes: Vec<&str> = erreur.lines().collect();
            assert!(lignes[0].starts_with(&format!("vérification « {commande} » rouge (exit status: ")), "{erreur}");
            let ferme = |ligne: &&str| ligne.starts_with("this wall closes /") && ligne.contains("`lecture`");
            assert_eq!(lignes.iter().position(ferme), dit.then_some(1), "{erreur}");
        }
        // La racine d'un profil Claude Code ne se ferme pas : rien n'est à dire.
        fs::write(banc.kraken.join("profils/claude.profil"), "sorte = claude\nmur = natif\n").unwrap();
        let mut claude = charger_dans("claude", &banc.kraken).unwrap();
        let personnel = banc.racine.join("humain");
        claude.borner(&banc.kraken, &banc.depot.join(".git"), None, None, Some(&personnel)).unwrap();
        assert!(!rejouer(&claude, "programme-absent").contains("this wall closes"));
    });
}

/// M12 de la grille : l'essai à blanc, dans le vrai mur, d'un script d'essai.
#[test]
#[ignore = "demande bwrap et LYDITE_RESEAU : LYDITE_GRILLE=natif cargo test natif_m1 -- --ignored"]
fn natif_m12_l_essai_a_blanc_n_a_ni_cle_ni_tache_et_le_filtre_ne_laisse_rien_passer() {
    dans_l_environnement(les_vrais, &["--ignored"], |banc| {
        // Tout ce qu'il a à dire tient dans la version qu'il annonce : son bac s'efface, et le mur ferme le reste.
        let script = r#"
import json, os, socket, sys
demande = json.loads(sys.stdin.readline())
hote, port = os.environ["HTTPS_PROXY"].removeprefix("http://").split(":")
with socket.create_connection((hote, int(port)), 20) as relais:
    relais.sendall(b"CONNECT essai.exemple.test:443 HTTP/1.1\r\nHost: essai.exemple.test:443\r\n\r\n")
    reponse = relais.recv(4096).decode().split(" ")[1]
open("essai.txt", "w").write("dans son bac")
dit = " ".join([sys.argv[1], ",".join(sorted(demande)), reponse])
print(json.dumps({"type": "result", "subtype": "success", "is_error": False, "result": "ok", "found": dit,
                  "tried": "1.2"}), flush=True)
"#;
        // Même un nom que le profil permet à ses mains ne passe pas.
        let essai = a_blanc(&banc.profil_de(script, "reseau = essai.exemple.test\n"), &banc.kraken).unwrap();
        assert_eq!(essai.trouvee.as_deref(), Some("--check api,delai,modele,plafond,prix 403"));
        assert_eq!(essai.essayee.as_deref(), Some("1.2"));
        banc.rien_de_l_essai();
        banc.cle_nulle_part();
    });
}
