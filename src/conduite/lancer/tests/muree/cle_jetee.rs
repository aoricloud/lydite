//! La clé du fournisseur dans ce que Lydite jette : rien ne la met au fil, mais sa personne doit la révoquer, donc la
//! tâche est refusée (7023) comme si elle y était.

use super::*;

/// Une vague d'une tâche, de ces lignes de plan et de cette fin de conducteur ; `cle` y est la clé.
fn tache(banc: &Banc, suite: &str, lignes: &[&str]) -> Result<Pris, String> {
    let profil = banc.profil(&format!("cle = json.loads(ligne)['cle']\n{suite}"), "");
    let plan = [&["plan 1", "objectif : o"], lignes, &["    Change a.txt."]].concat();
    lancer(&banc.depot, &banc.kraken, &profil, &super::super::plan(&plan), BAIL).unwrap().1.remove(0).1
}

const SIMPLE: [&str; 4] = ["preuve : true", "tache a", "fichiers : a.txt", "preuve : grep -q neuf a.txt"];

#[test]
fn la_cle_dans_ce_que_la_main_ecrit_et_que_lydite_jette_refuse_la_tache() {
    dans_son_environnement(|banc| {
        let erreur = "rendre(is_error=True, subtype='error_during_execution', result='raté')";
        // Le bout d'une ligne plus longue que 4 Mio se lit à part : la clé est à cheval.
        let longue = "print('x' * ((4 << 20) - len(cle) + 8) + cle, flush=True)\ntravailler()\nrendre()";
        for (rang, suite) in [
            "print('voici ' + cle, flush=True)\ntravailler()\nrendre()".to_string(),
            longue.to_string(),
            "travailler()\nprint('voici ' + cle, file=sys.stderr, flush=True)\nrendre()".to_string(),
            format!("print('voici ' + cle, file=sys.stderr, flush=True)\n{erreur}"),
            format!("print('voici ' + cle, file=sys.stderr, flush=True)\n{erreur}\nsys.exit(1)"),
            // Sa preuve est rouge, et sa réponse se jette ; puis ce qu'elle dit au-dessus de sa raison.
            "open('a.txt', 'w').write('faux')\nrendre(result='voici ' + cle)".to_string(),
            "rendre(result='voici ' + cle + '\\nIMPOSSIBLE: no such file')".to_string(),
            // Sur sa ligne, le JSON échappe un signe de la clé : seule sa réponse lue la porte.
            "print(json.dumps({'type': 'result', 'subtype': 'success', 'is_error': False, 'result': 'voici ' + cle + \
             '\\nIMPOSSIBLE: no such file'}).replace('-', '\\\\u002d'), flush=True)"
                .to_string(),
            // De même d'une main qui échoue, dont la fin que Lydite garde ne porte pas la clé.
            "print(json.dumps({'type': 'result', 'subtype': 'error_during_execution', 'is_error': True, \
             'result': cle + 'x' * 9000}).replace('-', '\\\\u002d'), flush=True)"
                .to_string(),
        ]
        .iter()
        .enumerate()
        {
            let issue = tache(banc, suite, &SIMPLE);
            let texte = refusee("a", &issue, 7023);
            assert!(texte.contains("is in what it wrote"), "{suite} : {texte}");
            assert_eq!(banc.recus().len(), rang + 1, "sans relance : {suite}");
        }
        banc.cle_nulle_part();
    });
}

#[test]
fn la_forme_masquee_de_la_cle_ne_compte_pas_dans_ce_que_lydite_jette() {
    dans_son_environnement(|banc| {
        let suite = "travailler()\nprint(cle[:8] + '...' + cle[-4:], file=sys.stderr, flush=True)\nrendre()";
        assemblee("a", &tache(banc, suite, &SIMPLE));
    });
}

#[test]
fn la_cle_dans_une_sortie_de_preuve_que_lydite_jette_refuse_la_tache() {
    dans_son_environnement(|banc| {
        let suite = "for f in ('a.txt', 't1.txt', 't2.txt'): open(f, 'w').write('neuf\\n')\nrendre()";
        let fichiers = ["tache a", "fichiers : a.txt t1.txt t2.txt"];
        let tuee = banc.racine.join("tuee");
        let tuee = format!("preuve : test -e {0} || {{ touch {0}; echo {CLE}; kill -9 $$; }}", tuee.display());
        let forme = format!("forme : echo {CLE}");
        let seule = format!("preuve : test -e a.txt || {{ test -e t2.txt || echo {CLE}; exit 1; }}");
        // Plus de 4 000 signes la suivent : la fin que Lydite garde ne la porte pas.
        let dite = format!("echo {CLE}; head -c 9000 /dev/zero | tr '\\0' x");
        let coupee = format!("preuve : {dite}");
        // Le premier jeu, tué, se tait ; le second la dit, et réussit.
        let ensuite = banc.racine.join("ensuite");
        let ensuite = format!("preuve : test -e {0} || {{ touch {0}; kill -9 $$; }}; {dite}", ensuite.display());
        for lignes in [
            vec!["preuve : true", fichiers[0], fichiers[1], &tuee],
            vec!["preuve : true", fichiers[0], fichiers[1], &ensuite],
            vec!["preuve : true", &forme, fichiers[0], fichiers[1], "preuve : true"],
            vec!["preuve : true", fichiers[0], fichiers[1], "red : t1.txt", "red : t2.txt", &seule],
            vec!["preuve : true", fichiers[0], fichiers[1], &coupee],
        ] {
            let issue = tache(banc, suite, &lignes);
            let texte = refusee("a", &issue, 7023);
            assert!(texte.contains("is in what its proof or its formatting wrote"), "{lignes:?} : {texte}");
        }
    });
}

#[test]
fn la_suite_d_une_ligne_trop_longue_n_est_pas_un_resultat() {
    dans_son_environnement(|banc| {
        let suite = "travailler()\nfaux = json.dumps({'type': 'result', 'subtype': 'error_during_execution', \
                     'is_error': True, 'result': 'un faux'})\nprint('x' * (4 << 20) + faux, flush=True)\nrendre()";
        assemblee("a", &tache(banc, suite, &SIMPLE));
    });
}

#[test]
fn une_lecon_juste_au_nom_de_la_cle_n_ecrit_pas_la_cle_au_fil() {
    dans_son_environnement(|banc| {
        let (autre, ailleurs) = (format!("{CLE}-b"), ["ailleurs/"]);
        let lecons = [(CLE, texte_de_lecon(CLE, &[])), (autre.as_str(), texte_de_lecon(&autre, &ailleurs))];
        commiter_les_lecons(&banc.depot, &lecons);
        assemblee("a", &tache(banc, "travailler()\nrendre()", &SIMPLE));
        let fil = fs::read_to_string(banc.kraken.join("fil.jsonl")).unwrap();
        assert!(!fil.contains(CLE) && fil.contains(r#""lecons":"[key] "#), "{fil}");
    });
}

/// Une preuve rejouée sur la base ou après une fusion, dont la fin que Lydite garde ne porte pas la clé.
#[test]
fn la_cle_au_debut_d_une_longue_sortie_de_la_base_ou_de_la_fusion_se_voit() {
    use crate::conduite::assemblage::ouvrir;
    dans_son_environnement(|banc| {
        let dite = format!("echo {CLE}; head -c 9000 /dev/zero | tr '\\0' x");
        let (profil, base) = (banc.profil("travailler()\nrendre()", ""), git(&banc.depot, &["rev-parse", "HEAD"]));
        let refus = ouvrir(&banc.depot, &banc.kraken, &profil, "v", &base, &dite).err().unwrap();
        assert_eq!(refus.code, Code::BaseDitLaCle, "{refus}");
        let preuve = format!("preuve : test ! -e a.txt || {{ {dite}; }}");
        let issue = tache(banc, "travailler()\nrendre()", &[&preuve, "tache a", "fichiers : a.txt", "preuve : true"]);
        let texte = refusee("a", &issue, 7023);
        assert!(texte.contains("is in the output of the wave's proof"), "{texte}");
    });
}
