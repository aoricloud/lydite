//! La clé du fournisseur à l'assemblage : ce que laisse un refus 7023 après une fusion, ses formes dans la sortie d'une
//! preuve rejouée, ce que git et les preuves disent dans tout autre refus, et les noms d'hôtes demandés au filtre.

use super::*;
use crate::conduite::assemblage::{Assemblage, Jouees, citer_l_echec, eprouver_la_base, ouvrir, ouvrir_une_suite};

/// La forme masquée que Hermes Agent écrit de la fausse clé.
const MASQUEE: &str = "leurre-d...1234";
/// Une preuve qui rassemble les deux morceaux de la clé, là où ils sont tous deux.
const DIRE: &str = "cat p1.txt p2.txt 2> /dev/null || true";

/// Les seize derniers signes de la clé dans les deux ordres d'octets de l'UTF-16, tels que Lydite les lit.
fn bout_en_utf_16() -> [String; 2] {
    let bout = CLE[CLE.len() - 16..].encode_utf16();
    [u16::to_le_bytes, u16::to_be_bytes]
        .map(|octets| String::from_utf8(bout.clone().flat_map(octets).collect()).unwrap())
}

/// Fusionne le bac neuf de la tâche `id`, qui y a écrit ces fichiers, avec ces preuves propres.
fn fusionner(
    banc: &Banc,
    assemblage: &mut Assemblage<'_>,
    (id, k): (&str, usize),
    fichiers: &[(&str, &str)],
    propres: &[(&str, &str)],
) -> (Jouees, Result<String, Refus>) {
    let tete = assemblage.tete().to_string();
    let bac = bac(&banc.depot, &banc.kraken, id, &tete).unwrap();
    fichiers.iter().for_each(|(chemin, contenu)| ecrire(&bac, chemin, contenu));
    let propres: Vec<_> = propres.iter().map(|(qui, preuve)| (qui.to_string(), preuve.to_string())).collect();
    let noter = |_: &str, _: &str| Ok(());
    assemblage.fusionner_et_noter_le_gel(&bac, &tete, id, None, k, &[], &propres, |_| Ok(()), |_, _| Ok(()), noter)
}

/// Le dossier de la vague est revenu à cette tête, sans rien de plus, et sa branche n'a pas bougé.
fn a_sa_tete(banc: &Banc, vague: &str, tete: &str) {
    let dossier = banc.kraken.join("bacs").join(format!("vague-{vague}"));
    assert_eq!(git(&dossier, &["rev-parse", "HEAD"]), tete, "la fusion n'est pas défaite");
    assert_eq!(git(&dossier, &["status", "--porcelain", "--untracked-files=all"]), "");
    assert_eq!(git(&banc.depot, &["rev-parse", &format!("lydite/vague-{vague}")]), tete);
}

/// La preuve de ce refus montre la clé masquée, et rien d'elle.
fn masque(refus: &Refus) {
    let bout = &CLE[CLE.len() - 16..];
    assert!(refus.preuve.contains("[key]"), "{refus}");
    assert!(!refus.preuve.contains(bout) && !refus.preuve.contains(MASQUEE), "{refus}");
}

#[test]
fn la_cle_dite_a_la_fusion_la_defait_garde_les_heures_et_dit_de_la_revoquer() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let morceaux = [("p1.txt", &CLE[..20]), ("p2.txt", &CLE[20..])];
        for (vague, preuve, propres, jeux) in [("v", DIRE, &[][..], 1), ("w", "echo vague", &[("a", DIRE)][..], 2)] {
            let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, vague, &base, preuve).unwrap();
            let (jouees, issue) = fusionner(banc, &mut assemblage, (&format!("a{vague}"), 1), &morceaux, propres);
            let refus = issue.unwrap_err();
            assert_eq!(refus.code, Code::CleTrouvee, "{refus}");
            a_sa_tete(banc, vague, &base);
            // Aucune sortie, et les heures de chaque preuve jouée.
            assert_eq!((&jouees.verif, jouees.heures.len()), (&None, jeux), "{preuve}");
            assert!(refus.correction.starts_with("Revoke this key at your provider"), "{refus}");
        }
    });
}

#[test]
fn la_preuve_d_une_tache_deja_entree_qui_dit_la_cle_refuse_celle_qui_entre() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, "exit 0").unwrap();
        let tete = fusionner(banc, &mut assemblage, ("a", 1), &[("p1.txt", &CLE[..20])], &[("a", DIRE)]).1.unwrap();
        let refus = fusionner(banc, &mut assemblage, ("b", 2), &[("p2.txt", &CLE[20..])], &[]).1.unwrap_err();
        assert_eq!(refus.code, Code::CleTrouvee, "{refus}");
        assert!(refus.preuve.contains("the proof of task a, replayed after the merge of b"), "{refus}");
        a_sa_tete(banc, "v", &tete);
    });
}

#[test]
fn un_7023_dont_le_retour_rate_ferme_l_assemblage_meme_si_l_obstacle_s_en_va() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        // Après la fusion, elle dit la clé, et laisse un dossier que git ne peut pas retirer.
        let preuve = "test ! -e p1.txt || { cat p1.txt; mkdir d; touch d/f; chmod 555 d; }";
        let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, preuve).unwrap();
        let vues = ["a", "b"].map(|id| {
            let refus = fusionner(banc, &mut assemblage, (id, 1), &[("p1.txt", CLE)], &[]).1.unwrap_err();
            let ferme = banc.kraken.join("bacs/vague-v/d");
            if ferme.exists() {
                fs::set_permissions(ferme, fs::Permissions::from_mode(0o755)).unwrap();
            }
            (refus.code, refus.preuve.contains("does not return to its head"))
        });
        // Sous root, git retire tout, et rien ne se ferme.
        if !vues[0].1 {
            return eprintln!("le retour n'a pas raté : cet essai n'en prouve rien (root ?)");
        }
        assert_eq!(vues.map(|(code, _)| code), [Code::CleTrouvee, Code::AssemblageFerme]);
    });
}

#[test]
fn chaque_trace_de_la_cle_dite_a_la_fusion_refuse_la_tache() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, DIRE).unwrap();
        let [petit, grand] = bout_en_utf_16();
        for (k, trace) in [MASQUEE, &petit, &grand].into_iter().enumerate() {
            let morceaux = [("p1.txt", &trace[..10]), ("p2.txt", &trace[10..])];
            let issue = fusionner(banc, &mut assemblage, (&format!("a{k}"), k + 1), &morceaux, &[]).1;
            assert_eq!(issue.unwrap_err().code, Code::CleTrouvee, "{trace:?}");
        }
    });
}

#[test]
fn la_cle_que_seule_l_erreur_de_la_preuve_dit_refuse_la_tache() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        // L'erreur cite la commande, que sa sortie ne dit pas.
        let preuve = format!("test ! -e neuf.txt # {CLE}");
        let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, "exit 0").unwrap();
        let (jouees, issue) = fusionner(banc, &mut assemblage, ("a", 1), &[("neuf.txt", "x")], &[("a", &preuve)]);
        let refus = issue.unwrap_err();
        assert!(refus.code == Code::CleTrouvee && !refus.preuve.contains(CLE), "{refus}");
        assert_eq!(jouees.verif, None);
    });
}

#[test]
fn une_base_qui_dit_la_cle_est_un_refus_a_elle_avant_les_mains_comme_avant_le_decoupeur() {
    dans_son_environnement(|banc| {
        let (profil, base) = (banc.profil("rendre()", ""), git(&banc.depot, &["rev-parse", "HEAD"]));
        let masquee = format!("echo {} | tr _ .", MASQUEE.replace('.', "_"));
        let bout = format!("echo {} | rev", CLE[CLE.len() - 16..].chars().rev().collect::<String>());
        // Verte, la preuve ne montre rien de plus ; rouge, le refus dit aussi pourquoi, la clé masquée.
        for (preuve, rouge, entiere) in
            [(&masquee, false, false), (&bout, false, true), (&format!("{masquee}; {bout}; exit 1"), true, true)]
        {
            let refus = [
                ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, preuve).err().unwrap(),
                eprouver_la_base(&banc.depot, &banc.kraken, &profil, &base, preuve).unwrap_err(),
            ];
            for refus in refus {
                assert_eq!(refus.code, Code::BaseDitLaCle, "{refus}");
                assert!(
                    refus.preuve.contains(&format!("prints the provider's key, which {VARIABLE} holds")),
                    "{refus}"
                );
                // La fin de la clé vue dans sa sortie, elle n'est pas « masquée ».
                assert_eq!(!refus.preuve.contains(", whole or masked"), entiere, "{refus}");
                assert!(refus.correction.starts_with("No hand started. Revoke this key at your provider"), "{refus}");
                assert_eq!(refus.preuve.contains("is also red there"), rouge, "{refus}");
                assert_eq!(refus.preuve.contains("[key]\n[key]"), rouge, "{refus}");
                assert!(!refus.preuve.contains(MASQUEE) && !refus.preuve.contains(&CLE[CLE.len() - 16..]), "{refus}");
            }
        }
        // Ni branche, ni dossier, ni fil : un lancement s'arrête là, et aucune main ne part.
        let preuve = format!("preuve : {bout}");
        let plan = ["plan 1", "objectif : o", &preuve, "tache a", "fichiers : a.txt", "    Change."];
        let issue = lancer(&banc.depot, &banc.kraken, &profil, &super::super::plan(&plan), BAIL);
        assert_eq!(issue.err().unwrap().code, Code::BaseDitLaCle);
        assert!(banc.recus().is_empty() && !banc.kraken.join("fil.jsonl").exists());
        assert_eq!(git(&banc.depot, &["branch", "--list", "lydite/*"]), "");
    });
}

#[test]
fn une_preuve_qui_dit_la_cle_retient_les_autres_mains_et_la_poussee() {
    dans_son_environnement(|banc| {
        // Deux tâches laissent chacune un morceau de la clé, où rien ne la reconnaît ; la dernière attend la seconde.
        let suite = "demande = json.loads(ligne)\ncle = demande['cle']\nun = 'Write p1' in demande['consigne']\n\
                     open('p1.txt' if un else 'p2.txt', 'w').write(cle[:28] if un else cle[28:])\nrendre()";
        let profil = banc.profil(suite, "");
        let de_la_vague = format!("preuve : {DIRE}");
        // La preuve de `b` rassemble les morceaux dans son bac, parti de la tête où `a` est fusionnée ; ou elle se
        // tait, et c'est celle de la vague qui les dit, après la fusion.
        for (de_b, lieu) in [
            ("preuve : cat p1.txt p2.txt", "is in the output of its proof"),
            ("preuve : exit 0", "is in the output of the wave's proof, replayed after the merge of b"),
        ] {
            let plan = [
                "plan 1",
                "objectif : o",
                &de_la_vague,
                "tache a",
                "fichiers : p1.txt",
                "    Write p1.",
                "tache b",
                "depend : a",
                "fichiers : p2.txt",
                de_b,
                "    Write p2.",
                "tache c",
                "depend : b",
                "fichiers : p3.txt",
                "    Write p3.",
            ];
            let base = git(&banc.depot, &["rev-parse", "HEAD"]);
            let (plan, liens) = (super::super::plan(&plan), Liens { sans_essai: true, ..Liens::default() });
            let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &base, liens).unwrap();
            assemblee("a", &menee.issues[0].1);
            let b = refusee("b", &menee.issues[1].1, 7023);
            assert!(b.contains(lieu) && b.contains("nothing of it is pushed"), "{b}");
            // `c` ne part pas, pour la clé et non pour sa dépendance perdue.
            let c = refusee("c", &menee.issues[2].1, 7023);
            assert!(c.contains("does not start: ") && c.contains("the provider's key"), "{c}");
            // La vague le dit à la forge, qui ne pousse alors rien.
            assert_eq!(menee.cle_refusee.unwrap().code, Code::CleTrouvee);
        }
    });
}

#[test]
fn une_cle_que_rust_ou_git_echappe_se_masque_dans_le_nom_d_un_fichier() {
    dans_son_environnement(|banc| {
        for cle in ["leurre-de-la-cle-du-fournisseur-12\"34", "leurre-de-la-cle-du-fournisseur-12\\34"] {
            fs::write(banc.depot.join("p.txt"), cle).unwrap();
            git(&banc.depot, &["add", "p.txt"]);
            git(&banc.depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "une clé"]);
            let mut profil = banc.profil("rendre()", "");
            profil.fournir(|_| Some(cle.into())).unwrap();
            let base = git(&banc.depot, &["rev-parse", "HEAD"]);
            // Verte sur la base, la preuve y laisse un fichier de ce nom.
            let preuve = "touch \"$(cat p.txt)\"";
            for refus in [
                ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, preuve).err().unwrap(),
                eprouver_la_base(&banc.depot, &banc.kraken, &profil, &base, preuve).unwrap_err(),
            ] {
                assert!(refus.code == Code::BaseRouge && refus.preuve.contains("\"[key]\""), "{refus}");
                assert!(!refus.preuve.contains("leurre"), "{refus}");
            }
        }
    });
}

#[test]
fn ce_que_git_dit_avant_toute_fusion_ne_montre_pas_la_cle() {
    dans_son_environnement(|banc| {
        let (profil, base) = (banc.profil("rendre()", ""), git(&banc.depot, &["rev-parse", "HEAD"]));
        // Git redit la base qu'il ne connaît pas, à la branche de la vague comme au dossier du découpeur.
        let refus = [
            ouvrir(&banc.depot, &banc.kraken, &profil, "v", CLE, "exit 0").err().unwrap(),
            eprouver_la_base(&banc.depot, &banc.kraken, &profil, CLE, "exit 0").unwrap_err(),
        ];
        for refus in refus {
            assert_eq!(refus.code, Code::EntreeSortie, "{refus}");
            masque(&refus);
        }
        // Un fichier de `.claude` au nom de la clé, vu juste avant la fusion.
        let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, "w", &base, "exit 0").unwrap();
        let claude = format!(".claude/{CLE}");
        let refus = fusionner(banc, &mut assemblage, ("a", 1), &[(&claude, "x")], &[]).1.unwrap_err();
        assert_eq!(refus.code.numero(), 7006, "{refus}");
        masque(&refus);
    });
}

#[test]
fn un_refus_qui_vient_avant_la_fusion_ne_montre_pas_la_cle() {
    dans_son_environnement(|banc| {
        // Le refus d'une main tuée nomme sa tâche.
        let profil = banc.profil("time.sleep(300)", "delai_main = 2\n");
        let tache = format!("tache {CLE}");
        let plan = ["plan 1", "objectif : o", "preuve : exit 0", &tache, "fichiers : a.txt", "    Change."];
        let (_, issues) = lancer(&banc.depot, &banc.kraken, &profil, &super::super::plan(&plan), BAIL).unwrap();
        let texte = refusee("a", &issues[0].1, 7005);
        assert!(texte.contains("([key])") && !texte.contains(CLE), "{texte}");
        let au_fil = fil(&banc.kraken).into_iter().find_map(|evenement| match evenement {
            Evenement::Refus { preuve, .. } => Some(preuve),
            _ => None,
        });
        assert!(au_fil.unwrap().contains("([key])"));
    });
}

#[test]
fn la_cle_dans_un_nom_d_hote_demande_se_masque_au_journal_et_refuse_la_tache() {
    dans_son_environnement(|banc| {
        // Le vrai filtre met ce nom en minuscules, ce que la clé n'est pas.
        let cle = "Leurre-De-La-Cle-Du-Fournisseur-1234";
        let mut profil = banc.profil("travailler()\nrendre()", "reseau = paquets.exemple.test\n");
        profil.fournir(|_| Some(cle.into())).unwrap();
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        // Qui la demande, par les arguments de son filtre : la main, que le filtre laisse aller chez son modèle, sa
        // preuve, celle de la vague après la fusion, puis la même sur la base, avant toute main.
        let demande = |qui: &str| {
            fs::write(banc.racine.join("faux/hote"), format!("{}.exemple.test {qui}\n", cle.to_lowercase())).unwrap();
        };
        for (qui, lieu) in [
            ("api.exemple.test", "is in the name of a host that it asked for"),
            ("domaines?paquets.exemple.test?--journal*-1-1.", "is in the name of a host that its proof asked for"),
            ("-fusion-1.", "is in the name of a host asked for by the wave's proof"),
        ] {
            demande(qui);
            let texte = banc.vague(&profil).0.unwrap_err();
            assert!(texte.starts_with("refused (7023)") && texte.contains(lieu), "{qui} : {texte}");
        }
        demande("-base.");
        let refus = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, "exit 0").err().unwrap();
        assert_eq!(refus.code, Code::BaseDitLaCle, "{refus}");
        assert!(refus.preuve.contains("asks for a host whose name holds the provider's key"), "{refus}");
        // Rouge, et sa sortie redit l'hôte comme un client l'écrit.
        let preuve = format!("echo refuse : {}.exemple.test; exit 1", cle.to_lowercase());
        let rouge = ouvrir(&banc.depot, &banc.kraken, &profil, "w", &base, &preuve).err().unwrap();
        assert!(rouge.code == Code::BaseDitLaCle && rouge.preuve.contains("refuse : [key].exemple.test"), "{rouge}");
        assert!(!rouge.to_string().to_lowercase().contains("fournisseur-1234"), "{rouge}");
        assert!(!refus.to_string().to_lowercase().contains("fournisseur-1234"), "{refus}");
        // Les noms demandés se lisent encore, sans elle, et aucun fichier de Lydite ne la garde.
        let note = |chemin: &Path| fs::read_to_string(chemin).unwrap().matches("refuse [key] 443 hors-liste\n").count();
        let des_mains = trouves(&banc.kraken, &|nom| nom.ends_with("-1-1.reseau"));
        assert_eq!(des_mains.iter().map(|chemin| note(chemin)).sum::<usize>(), 1, "{des_mains:?}");
        assert_eq!(note(&banc.kraken.join("reseau.journal")), 4);
        for fichier in trouves(&banc.kraken, &|_| true) {
            let lu = String::from_utf8_lossy(&fs::read(&fichier).unwrap_or_default()).to_lowercase();
            assert!(!lu.contains("fournisseur-1234"), "la clé est dans {}", fichier.display());
        }
    });
}

/// La preuve propre d'une tâche, rejouée après la fusion, comme celle de la vague : au début d'une longue sortie, dont
/// Lydite ne garde que la fin, ou dans le nom d'un hôte.
#[test]
fn la_cle_que_lydite_jette_d_une_preuve_propre_rejouee_apres_la_fusion_se_voit() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("rendre()", "reseau = paquets.exemple.test\n");
        let base = git(&banc.depot, &["rev-parse", "HEAD"]);
        let hote = banc.racine.join("faux/hote");
        // La preuve de la vague pose, une fois le travail fusionné, l'ordre que le filtre de la suivante lit.
        let pose = format!("test ! -e b.txt || echo '{CLE}.exemple.test -fusion-' > {}", hote.display());
        let longue = format!("echo {CLE}; head -c 9000 /dev/zero | tr '\\0' x");
        for (vague, preuve, propre, lieu) in [
            ("v", "exit 0", longue.as_str(), "is in the output of the proof of task a"),
            ("w", pose.as_str(), "exit 0", "is in the name of a host asked for by the proof of task a"),
        ] {
            let mut assemblage = ouvrir(&banc.depot, &banc.kraken, &profil, vague, &base, preuve).unwrap();
            let fichiers = [("b.txt", "b")];
            let (_, issue) = fusionner(banc, &mut assemblage, (&format!("a{vague}"), 1), &fichiers, &[("a", propre)]);
            let refus = issue.unwrap_err();
            assert!(refus.code == Code::CleTrouvee && refus.preuve.contains(lieu), "{vague} : {refus}");
            a_sa_tete(banc, vague, &base);
        }
    });
}

/// Le premier jeu d'une preuve tuée et une mise en forme qui réussit se jettent : l'hôte qu'ils demandent est vu quand
/// même.
#[test]
fn la_cle_demandee_par_un_jeu_dont_la_sortie_se_jette_refuse_la_tache() {
    dans_son_environnement(|banc| {
        let profil = banc.profil("travailler()\nrendre()", "reseau = paquets.exemple.test\n");
        let (hote, tuee) = (banc.racine.join("faux/hote"), banc.racine.join("tuee"));
        let (oter, tuee) = (format!("rm -f {}", hote.display()), tuee.display());
        let une_fois = format!("preuve : test -e {tuee} || {{ touch {tuee}; {oter}; kill -9 $$; }}");
        let cas = [("forme : true".to_string(), une_fois), (format!("forme : {oter}"), "preuve : true".to_string())];
        for (forme, preuve) in cas {
            // Le premier filtre qui part pour une preuve de la tâche note la clé ; ce que ce jeu fait ôte l'ordre.
            let filtre = "domaines?paquets.exemple.test?--journal*-1-1.";
            fs::write(&hote, format!("{CLE}.exemple.test {filtre}\n")).unwrap();
            let plan =
                ["plan 1", "objectif : o", "preuve : true", &forme, "tache a", "fichiers : a.txt", &preuve, "    C."];
            let (_, issues) = lancer(&banc.depot, &banc.kraken, &profil, &super::super::plan(&plan), BAIL).unwrap();
            assert!(!hote.exists(), "{preuve} : l'ordre a servi une fois");
            let texte = refusee("a", &issues[0].1, 7023);
            assert!(texte.contains("is in the name of a host that its proof asked for"), "{preuve} : {texte}");
        }
    });
}

#[test]
fn une_suite_qui_dit_la_cle_le_dit_sans_nier_les_mains_d_avant() {
    dans_son_environnement(|banc| {
        let (profil, base) = (banc.profil("rendre()", ""), git(&banc.depot, &["rev-parse", "HEAD"]));
        let refus = ouvrir_une_suite(&banc.depot, &banc.kraken, &profil, "v", &base, &format!("echo {CLE}"));
        let refus = refus.err().unwrap();
        assert_eq!(refus.code, Code::BaseDitLaCle, "{refus}");
        let conseil = &refus.correction;
        assert!(conseil.contains("Revoke this key") && conseil.contains("pull request"), "{conseil}");
        assert!(!conseil.contains("No hand started"), "{conseil}");
        // La vague qui ne se corrige pas, ou la PR dont la CI ne se relance pas, le dit aussi.
        assert!(citer_l_echec(&refus).ends_with(conseil), "{}", citer_l_echec(&refus));
        let autre = Refus::new(Code::BaseRouge, "rouge", "conseil");
        assert_eq!(citer_l_echec(&autre), format!("{}: rouge", Code::BaseRouge));
    });
}

#[test]
fn une_lecon_au_nom_de_la_cle_ne_la_montre_pas() {
    dans_son_environnement(|banc| {
        ecrire(&banc.depot, &format!(".agents/skills/{CLE}/SKILL.md"), "pas une lecon\n");
        git(&banc.depot, &["add", "-A"]);
        git(&banc.depot, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "une leçon"]);
        let plan = ["plan 1", "objectif : o", "preuve : true", "tache a", "fichiers : a.txt", "    C."];
        let issue = lancer(&banc.depot, &banc.kraken, &banc.profil("rendre()", ""), &super::super::plan(&plan), BAIL);
        let refus = issue.err().unwrap();
        assert_eq!(refus.code.numero(), 6031, "{refus}");
        masque(&refus);
    });
}

/// La clé trouvée pendant la correction d'une relecture : son refus reste le sien, dont le conseil ne dit pas de
/// travailler dans la branche, qui peut la porter.
#[test]
fn la_cle_trouvee_pendant_une_correction_garde_son_refus() {
    use crate::conduite::relecture::{Relue, relire};
    dans_son_environnement(|banc| {
        let profil = banc.profil(
            "demande = json.loads(ligne)\ncle, consigne = demande['cle'], demande['consigne']\n\
             if 'Relis le travail' in consigne:\n    open('REMARQUES.lydite', 'w').write('remarques 2\\n\\nremarque \
             1\\nfichier : p1.txt\\nbloquante : oui\\n    Faux.\\n\\nrejoue\\n    Verte.\\n\\nnon rejoue\\n    \
             Rien.\\n')\n    rendre(result='PREUVE: vert')\n\
             elif 'Corrige au plus petit' in consigne:\n    open('p1.txt', 'a').write(cle[28:])\n    rendre()\n\
             else:\n    open('p1.txt', 'w').write(cle[:28])\n    rendre()",
            "",
        );
        let (base, dite) = (git(&banc.depot, &["rev-parse", "HEAD"]), banc.racine.join("dite"));
        // La preuve de la vague dit ce fichier, s'il est là : la tête que la correction reprend.
        let preuve = format!("preuve : cat {} 2> /dev/null || true", dite.display());
        let plan =
            ["plan 1", "objectif : o", &preuve, "tache a", "fichiers : p1.txt", "critique : oui", "    Write p1."];
        let plan = super::super::plan(&plan);
        for (code, conseil) in
            [(Code::CleTrouvee, "nothing of it is pushed"), (Code::BaseDitLaCle, "the work of earlier hands")]
        {
            let liens = Liens { sans_essai: true, ..Liens::default() };
            let menee = lancer_avec(&banc.depot, &banc.kraken, &profil, &plan, BAIL, &base, liens).unwrap();
            assemblee("a", &menee.issues[0].1);
            if code == Code::BaseDitLaCle {
                fs::write(&dite, CLE).unwrap();
            }
            let Relue::Dehors(refus) = relire(&banc.depot, &banc.kraken, &profil, &plan, &menee, &base, BAIL) else {
                panic!("{code} : rien de cette vague ne se pousse")
            };
            assert_eq!(refus.code, code, "{refus}");
            assert!(refus.correction.contains("Revoke this key") && refus.correction.contains(conseil), "{refus}");
            assert!(!refus.to_string().contains(CLE), "{refus}");
        }
    });
}
