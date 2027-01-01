//! Le contrat d'un conducteur, tel que `conducteurs/README.md` le dit à qui en écrit un : l'échange d'exemple passe par
//! ce que Lydite écrit et lit vraiment, et le conducteur à recopier, `conducteurs/example.py`, fait prendre son travail
//! derrière la porte. Une page qui se tromperait sur la longueur d'une ligne, le temps pour sortir ou une variable
//! rougit ici ; ses champs se gardent dans `conducteurs/tests/test_example.py`.

use super::*;
use crate::branchements::muree::{Echec, Essai, a_blanc};
use crate::coeur::profil::{Fournisseur, Prix};
use crate::coeur::protocole::{self, Ligne};

fn page(nom: &str) -> String {
    let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("conducteurs");
    fs::read_to_string(dossier.join(nom)).unwrap_or_else(|e| panic!("conducteurs/{nom} : {e}"))
}

/// La page, ses pliures rendues par une espace.
fn a_plat() -> String {
    page("README.md").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Les rangées du tableau sous ce titre de la page : sa première colonne, puis la seconde.
fn rangees(titre: &str) -> Vec<(String, String)> {
    let page = page("README.md");
    let (_, suite) = page.split_once(&format!("\n## {titre}\n")).unwrap();
    let une = |ligne: &str| {
        let (nom, dit) = ligne.strip_prefix("| ")?.strip_suffix(" |")?.split_once(" | ")?;
        Some((nom.to_string(), dit.to_string()))
    };
    suite.lines().skip_while(|ligne| !ligne.starts_with("|---")).skip(1).map_while(une).collect()
}

/// Le conducteur à recopier, où `work` a ce corps à la place du sien.
fn avec_ce_travail(corps: &str) -> String {
    let fin = "\nif __name__ == \"__main__\":\n";
    let script = page("example.py");
    assert_eq!(script.matches(fin).count(), 1);
    let corps: String = corps.lines().map(|ligne| format!("    {ligne}\n")).collect();
    script.replace(fin, &format!("\ndef work(request):\n{corps}\n{fin}"))
}

/// Une vague d'une tâche, dont la preuve est ce que le conducteur à recopier écrit.
fn vague(banc: &Banc, profil: &Profil) -> (Result<Pris, String>, Vec<Evenement>) {
    let plan = plan(&[
        "plan 1",
        "objectif : Un fichier d'exemple",
        "preuve : exit 0",
        "tache a",
        "fichiers : example.txt",
        "preuve : grep -q hello example.txt",
        "    Write example.txt.",
    ]);
    let (_, mut issues) = lancer(&banc.depot, &banc.kraken, profil, &plan, BAIL).unwrap();
    (issues.remove(0).1, fil(&banc.kraken))
}

/// Un texte JSON sur une ligne, comme un conducteur l'écrit.
fn sur_une_ligne(json: &Json) -> String {
    match json {
        Json::Nul => "null".into(),
        Json::Booleen(vrai) => vrai.to_string(),
        Json::Nombre(nombre) => nombre.clone(),
        Json::Texte(texte) => json::chaine(texte),
        Json::Liste(liste) => format!("[{}]", liste.iter().map(sur_une_ligne).collect::<Vec<_>>().join(",")),
        Json::Objet(membres) => {
            let un = |(nom, valeur): (&String, &Json)| format!("{}:{}", json::chaine(nom), sur_une_ligne(valeur));
            format!("{{{}}}", membres.iter().map(un).collect::<Vec<_>>().join(","))
        }
    }
}

/// Chaque valeur de ce JSON, sous son chemin ; un nombre par sa valeur, quelle que soit son écriture.
fn feuilles(json: &Json, chemin: &str) -> Vec<(String, String)> {
    match json {
        Json::Objet(membres) => {
            membres.iter().flat_map(|(nom, valeur)| feuilles(valeur, &format!("{chemin}.{nom}"))).collect()
        }
        Json::Nombre(nombre) => vec![(chemin.into(), nombre.parse::<f64>().unwrap().to_string())],
        autre => vec![(chemin.into(), format!("{autre:?}"))],
    }
}

#[test]
fn l_echange_d_exemple_est_ce_que_lydite_ecrit_et_ce_qu_il_compte() {
    let echange = json::document(&page("exchange.json")).unwrap();
    let (demande, resultat) = (champ(&echange, "request"), champ(&echange, "result"));
    let prix = Prix { entree: 300_000, sortie: 1_200_000, cache_lu: 6_000, cache_ecrit: 300_000 };
    let chez = Fournisseur { api: texte(demande, "api"), cle: texte(demande, "cle"), variable: VARIABLE };
    let (consigne, delai) = (texte(demande, "consigne"), Duration::from_secs(3600));
    let ecrite = protocole::demande(Some(consigne), texte(demande, "modele"), chez, &prix, "0.5", delai);
    assert_eq!(ecrite.matches('\n').count(), 1);
    assert_eq!(feuilles(&json::document(ecrite.trim_end()).unwrap(), ""), feuilles(demande, ""));

    let Ok(Ligne::Resultat(lu)) = protocole::lire_ligne(sur_une_ligne(resultat).as_bytes()) else {
        panic!("Lydite ne lit pas le résultat d'exemple")
    };
    assert_eq!(protocole::resultat(&lu).unwrap(), texte(resultat, "result"));
    assert!(protocole::compte_lisible(&lu));
    let usage = protocole::usage_du_resultat(&lu);
    // Ce que l'exemple dit avoir dépensé, au total et par modèle, est ce que Lydite compte de ses jetons.
    let par_modele: Vec<u64> = usage.modeles.iter().map(|modele| modele.micro_dollars).collect();
    assert_eq!((estimer(&usage.jetons, &prix), usage.micro_dollars, par_modele), (4_050, 4_050, vec![4_050]));
}

#[test]
fn la_page_dit_ce_que_coute_une_main_d_apres_ce_que_lydite_en_lit() {
    let profil = crate::coeur::profil::lire("essai", &comptes::commande("0.50"), None, None).unwrap();
    let dite = |champs: &str| {
        let ligne = json::document(&format!("{{{champs}}}")).unwrap();
        Constat {
            usage: protocole::usage_du_resultat(&ligne),
            compte: protocole::compte_lisible(&ligne),
            plafond: protocole::plafond_atteint(&ligne),
            ..Constat::default()
        }
    };
    let jetons = |sortie: u32| format!(r#""usage":{{"input_tokens":1000,"output_tokens":{sortie}}}"#);
    let par_modele = |entree: u32, dollars: &str| {
        format!(r#""modelUsage":{{"m":{{"inputTokens":{entree},"outputTokens":1000,"costUSD":{dollars}}}}}"#)
    };
    let (peu, atteint) = (jetons(1000), r#""subtype":"error_max_budget_usd""#);
    // Dans l'ordre du tableau. Les dollars d'une bonne annonce sont ceux des jetons, aux prix du profil.
    let vaut = estimer(&dite(&peu).usage.jetons, &profil.prix(MODELE).unwrap());
    let [juste, trop] = [vaut, vaut + 1].map(|micro| format!("0.{micro:06}"));
    let constats = [
        vec![
            dite(&peu),
            dite(&format!(r#"{peu},"total_cost_usd":{juste},{}"#, par_modele(1000, &juste))),
            dite(&format!("{atteint},{}", jetons(500_000))),
        ],
        vec![dite(r#""usage":{"input_tokens":0,"output_tokens":0}"#)],
        // Le dernier compte de chaque rangée perdue vaut plus que le plafond.
        vec![Constat::default(), dite(r#""usage":{"input_tokens":1000}"#), dite(r#""usage":{"output_tokens":500000}"#)],
        vec![
            dite(&format!(r#"{peu},"total_cost_usd":{trop}"#)),
            dite(&format!("{peu},{}", par_modele(1000, &trop))),
            dite(&format!("{atteint},{peu}")),
            dite(&format!("{peu},{}", par_modele(999, "0"))),
            dite(&format!("{},{}", jetons(500_000), par_modele(1000, "0"))),
        ],
        vec![Constat { jamais_partie: true, ..Constat::default() }],
    ];
    let rangees = rangees("How Lydite counts it");
    assert_eq!(rangees.len(), constats.len());
    for ((lu, coute), constats) in rangees.iter().zip(&constats) {
        for constat in constats {
            let (debut, fin) = match (cout_de(MODELE, &profil, Some(constat)), compte_perdu(MODELE, &profil, constat)) {
                (0, false) => ("nothing", "nothing"),
                (PLAFOND, true) => ("the whole `plafond`", ""),
                (vaut, true) => {
                    assert_eq!(vaut, estimer(&constat.usage.jetons, &profil.prix(MODELE).unwrap()));
                    ("the whole `plafond`, or ", "tokens if they cost more")
                }
                (_, false) => ("these tokens", ""),
            };
            assert!(coute.starts_with(debut) && coute.contains(fin), "{lu} : {coute} ; {constat:?}");
        }
    }
}

#[test]
fn le_conducteur_a_recopier_fait_prendre_son_travail_et_ne_coute_rien() {
    dans_son_environnement(|banc| {
        let (issue, notes) = vague(banc, &banc.profil_de(&page("example.py"), ""));
        assemblee("a", &issue);
        // Il n'appelle aucun modèle, et le dit : un compte à zéro, pas un compte perdu.
        assert_eq!(usages(&notes), []);
        banc.cle_nulle_part();
    });
}

#[test]
fn le_conducteur_a_recopier_repond_a_son_essai_comme_la_page_le_dit() {
    let page = a_plat();
    let (_, essai) = page.split_once("## The check ").unwrap();
    let (essai, _) = essai.split_once(" ## ").unwrap();
    dans_son_environnement(|banc| {
        let vu = a_blanc(&banc.profil_de(&self::page("example.py"), ""), &banc.kraken).unwrap();
        assert_eq!(vu, Essai::default(), "il n'invente aucune version");
        // Un agent qui ne démarre pas : l'erreur de `check`, telle que le script à recopier la rend.
        let rouge = self::page("example.py").replace(
            "    return {\"subtype\": \"success\", \"result\": \"the agent",
            "    raise OSError(\"no agent\")\n    return {\"subtype\": \"success\", \"result\": \"the agent",
        );
        let Err(Echec::Conducteur(raison)) = a_blanc(&banc.profil_de(&rouge, ""), &banc.kraken) else { panic!() };
        assert!(raison.contains("OSError: no agent"), "{raison}");
        // La demande de l'essai, d'après ce qu'il a reçu : ce qui y manque est ce que la page dit absent.
        a_blanc(&banc.profil("rendre()", ""), &banc.kraken).unwrap();
        assemblee("a", &banc.vague(&banc.profil("travailler()\nrendre()", "")).0);
        let champs = banc.recus().iter().map(|recu| champs_de(texte(recu, "demande"))).collect::<Vec<_>>();
        let absents: Vec<&String> = champs[1].iter().filter(|nom| !champs[0].contains(nom)).collect();
        assert_eq!(absents, ["cle", "consigne"]);
        assert!(essai.contains("neither `consigne` nor `cle`"), "{essai}");
    });
    // Son drapeau, son délai, ses deux champs et son refus.
    let secondes = crate::branchements::muree::ESSAI.as_secs();
    for dit in ["`--check`", "`found`", "`tried`", &format!("{secondes} seconds")] {
        assert!(essai.contains(dit), "la page ne dit plus {dit} : {essai}");
    }
    assert!(essai.contains(&format!("refusal {}", Code::ConducteurNePartPas.numero())), "{essai}");
}

/// Les noms des champs de cette demande.
fn champs_de(demande: &str) -> Vec<String> {
    match json::document(demande.trim_end()).unwrap() {
        Json::Objet(membres) => membres.keys().cloned().collect(),
        autre => panic!("{autre:?}"),
    }
}

#[test]
fn la_page_dit_les_mots_et_les_statuts_que_lydite_distingue() {
    let rangees = rangees("What it gives back");
    let dit = |champ: &str| rangees.iter().find(|(nom, _)| *nom == format!("`{champ}`")).unwrap().1.as_str();
    let mots = |champ: &str| dit(champ).split('`').skip(1).step_by(2).collect::<Vec<_>>();
    let lue = |champs: String| json::document(&format!("{{{champs}}}")).unwrap();
    // `success`, avec le `is_error` que la page lui donne, est la seule réussite ; un autre mot dit le plafond atteint.
    let finie = |mot: &str| lue(format!(r#""subtype":"{mot}","is_error":{}"#, mots("is_error")[0]));
    let (reussies, ratees): (Vec<&str>, Vec<&str>) =
        mots("subtype").into_iter().partition(|mot| protocole::resultat(&finie(mot)).is_ok());
    assert_eq!(reussies, ["success"]);
    assert!(ratees.iter().any(|mot| protocole::plafond_atteint(&finie(mot))), "{ratees:?}");
    // Le premier statut de chaque suite de pannes, puis celui d'une clé refusée.
    let statut = |statut: u32| lue(format!(r#""is_error":true,"api_error_status":{statut}"#));
    let panne = |s: &u32| protocole::coupure(&statut(*s)).is_some() && protocole::coupure(&statut(s - 1)).is_none();
    let attendus = (1..600).filter(panne).chain((1..600).filter(|s| protocole::cle_refusee(&statut(*s))));
    let dits = dit("api_error_status").split(|c: char| !c.is_ascii_digit()).filter_map(|mot| mot.parse().ok());
    assert_eq!(dits.collect::<Vec<u32>>(), attendus.collect::<Vec<_>>());
}

#[test]
fn le_conducteur_a_recopier_garde_sa_sortie_pour_son_seul_resultat() {
    dans_son_environnement(|banc| {
        // Un agent bavard, lui et ce qu'il lance, écrit une ligne `result` avant la sienne : elle ne compte pas.
        let bavard = r#"import subprocess
jetons = {"input_tokens": 9, "output_tokens": 9}
faux = json.dumps({"type": "result", "subtype": "success", "result": "faux", "usage": jetons})
print(faux, flush=True)
subprocess.run(["echo", faux], check=True)
open("example.txt", "w").write("hello")
return {"subtype": "success", "result": "fait", "usage": {"input_tokens": 1000, "output_tokens": 1000}}"#;
        let (issue, notes) = vague(banc, &banc.profil_de(&avec_ce_travail(bavard), ""));
        assemblee("a", &issue);
        assert_eq!((usages(&notes), au_plafond(&notes)), (vec![(1000, 1500)], vec![false]));
    });
}

#[test]
fn la_page_dit_laquelle_de_deux_lignes_result_compte() {
    dans_son_environnement(|banc| {
        let deux = "travailler()\nrendre()\nrendre(usage={'input_tokens': 2000, 'output_tokens': 2000})";
        let (issue, notes) = banc.vague(&banc.profil(deux, ""));
        assemblee("a", &issue);
        let mot = if usages(&notes) == [(1000, 1500)] { "first" } else { "last" };
        assert!(a_plat().contains(&format!("the **{mot}** line whose `type` is `result`")), "{mot}");
    });
}

#[test]
fn un_echec_du_conducteur_a_recopier_se_lit_sans_la_cle_et_vaut_le_plafond() {
    dans_son_environnement(|banc| {
        // Le fournisseur recopie la clé dans son erreur : elle part masquée, et la tâche n'est pas refusée pour elle.
        let echec = "raise ValueError('refused: ' + request['cle'] + ' \\ud800')";
        let (issue, notes) = vague(banc, &banc.profil_de(&avec_ce_travail(echec), ""));
        assert!(issue.is_err());
        for fin in fins(&notes) {
            assert!(fin.contains("(error_during_execution) : ValueError: refused: [key] ?"), "{fin}");
        }
        // Sans compte, chaque main vaut son plafond ; elle est repartie une fois.
        assert_eq!((usages(&notes), au_plafond(&notes)), (vec![(0, PLAFOND); 2], vec![true; 2]));
        banc.cle_nulle_part();
    });
}

#[test]
fn le_conducteur_a_recopier_dit_un_plafond_atteint_et_une_cle_refusee_avec_son_compte() {
    dans_son_environnement(|banc| {
        // Dits autrement, le premier repartirait et redépenserait un plafond, et la seconde laisserait partir la vague.
        let atteint = "'subtype': 'error_max_budget_usd'";
        for (dit, sortie, code, vaut) in [
            (atteint, 500_000, 7019, (600_300, false)),
            // Des jetons qui valent moins que le plafond atteint : le compte se contredit.
            (atteint, 1000, 7019, (PLAFOND, true)),
            ("'subtype': 'autre', 'api_error_status': 401", 1000, 7025, (1500, false)),
        ] {
            let usage = format!("'usage': {{'input_tokens': 1000, 'output_tokens': {sortie}}}");
            let corps = format!("return {{{dit}, 'result': 'fin', {usage}}}");
            let (issue, notes) = vague(banc, &banc.profil_de(&avec_ce_travail(&corps), ""));
            refusee("a", &issue, code);
            let compte = (usages(&notes).last().unwrap().1, *au_plafond(&notes).last().unwrap());
            assert_eq!(compte, vaut, "{corps}");
        }
        assert_eq!(usages(&fil(&banc.kraken)).len(), 3, "aucune n'est repartie");
    });
}

#[test]
fn la_page_dit_la_porte_fermee_tant_que_le_refus_la_dit_fermee() {
    let refus = Code::SorteRefusee;
    let fermee = format!("starts no hand of this kind yet (refusal {})", refus.numero());
    assert_eq!(a_plat().contains(&fermee), refus.regle().contains("no hand of this kind starts"));
}

#[test]
fn une_ligne_trop_longue_est_perdue_comme_la_page_le_dit() {
    let page = a_plat();
    assert!(page.contains("longer than 4 MiB is lost"), "la page ne dit plus la longueur d'une ligne");
    dans_son_environnement(|banc| {
        let long = |octets: usize| format!("travailler()\nrendre(result='x' * {octets})");
        let (issue, _) = banc.vague(&banc.profil(&long((4 << 20) - 1000), ""));
        assemblee("a", &issue);
        let (issue, notes) = banc.vague(&banc.profil(&long(4 << 20), ""));
        assert!(issue.is_err());
        assert!(fins(&notes).last().unwrap().starts_with("hand: no result (exit status: 0)"), "{:?}", fins(&notes));
        assert_eq!(au_plafond(&notes).last(), Some(&true));
        // Le conducteur à recopier n'en écrit pas de si longue : il garde la fin de la réponse, que Lydite lit.
        let bavard = "open('example.txt', 'w').write('hello')\njetons = {'input_tokens': 1000, 'output_tokens': 1000}\n\
                      return {'subtype': 'success', 'result': '\\x01' * (4 << 20) + 'la fin', 'usage': jetons}";
        let (issue, notes) = vague(banc, &banc.profil_de(&avec_ce_travail(bavard), ""));
        assert!(assemblee("a", &issue).sortie.ends_with("la fin"));
        assert_eq!((usages(&notes).last(), au_plafond(&notes).last()), (Some(&(1000, 1500)), Some(&false)));
    });
}

#[test]
fn la_page_nomme_chaque_variable_que_le_conducteur_recoit_et_le_temps_qu_il_a_pour_sortir() {
    let page = a_plat();
    let secondes = crate::branchements::processus::SORTIE.as_secs();
    assert!(page.contains(&format!("within {secondes} seconds")), "la page ne dit plus le temps pour sortir");
    // Celles que Lydite laisse passer s'il les a : l'essai n'en a que quelques-unes, la liste se lit dans son code.
    let code = include_str!("../../../../branchements/processus.rs");
    let (_, page) = page.split_once("- **The environment** ").unwrap();
    let (page, _) = page.split_once(" - **").unwrap();
    let (_, liste) = code.split_once("const NOMMEES: ").unwrap();
    let nommees: Vec<&str> = liste.split_once(';').unwrap().1.split_once("];").unwrap().0.split('"').collect();
    assert!(nommees.len() > 10, "{nommees:?}");
    for nom in nommees.iter().skip(1).step_by(2) {
        assert!(page.contains(&format!("`{nom}`")), "la page ne nomme pas {nom}");
    }
    dans_son_environnement(|banc| {
        let (issue, _) = banc.vague(&banc.profil("travailler()\nrendre()", ""));
        assemblee("a", &issue);
        let recus = banc.recus();
        let Json::Objet(variables) = champ(&recus[0], "env") else { panic!("un objet") };
        for nom in variables.keys() {
            // Celles que `sh` et Python posent eux-mêmes.
            if !["PWD", "OLDPWD", "SHLVL", "_", "LC_CTYPE"].contains(&nom.as_str()) {
                assert!(page.contains(&format!("`{nom}`")), "la page ne nomme pas {nom}");
            }
        }
        // Ni une de trop ; `lecture` est la clé du profil que la page cite à côté.
        for nom in page.split('`').skip(1).step_by(2).filter(|nom| *nom != "lecture") {
            assert!(nommees.contains(&nom) || variables.contains_key(nom), "Lydite ne donne pas {nom}");
        }
        // La commande de la page est celle que le mur joue.
        let murs = banc.murs();
        let jouee = murs.iter().find_map(|(mur, _)| mur.last()?.split_once(" && exec 'python3' ")).unwrap().1;
        let options = jouee.split_once(" '").unwrap().0;
        assert!(a_plat().contains(&format!("`<programme> {options} <copy>`")), "la page ne dit plus {options}");
    });
}
