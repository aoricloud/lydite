//! Ce que Lydite compte d'une main de la sorte `commande`, et les modèles qu'un plan lui demande sous elle. La porte de
//! `preparer` cache tout cela au programme, sauf l'épreuve d'un plan (`tests/refus_de_la_sorte.rs`). Un conducteur rend
//! la ligne `result` que Lydite lit déjà de Claude Code : une fausse main la dit ici, et Lydite la lit par son vrai
//! chemin.

use super::*;
use crate::branchements::claude::jouer;
use crate::coeur::profil;
use crate::coeur::protocole::Attendu;
use crate::essais::mains::bac_jetable;
use std::ffi::OsString;

/// Le modèle du profil, celui de la tentative.
const MODELE: &str = "Vendeur/Modele-1";

/// Un profil de cette sorte, à ce plafond en dollars, qui donne aussi un prix à `autre`.
fn commande(plafond: &str) -> String {
    let conducteur = if cfg!(windows) { r"C:\conducteur.py" } else { "/conducteur.py" };
    format!(
        "sorte = commande\nprogramme = python\nconducteur = {conducteur}\napi = https://api.exemple.test/v1\n\
         cle = CLE_ESSAI\nmodele = {MODELE}\nprix = {MODELE} 0.30 1.20 0.006, autre 1 2\nplafond = {plafond}\n\
         mur = natif\n"
    )
}

/// Un profil Claude Code chez un autre fournisseur, qui donne un prix à `flash`.
const CLAUDE_AILLEURS: &str = "sorte = claude\nmodele = flash\nrelance = flash\nprogramme = lydite-claude-introuvable\n\
                               api = https://api.exemple.test/anthropic\ncle = CLE_ESSAI\nprix = flash 1 2\n";

fn lu(texte: &str) -> Profil {
    profil::lire("essai", texte, None, None).unwrap()
}

/// Ce que Lydite attend d'une main avant son résultat, sous des réglages vides et le modèle `m`.
const OUVERTURE: [&str; 5] = [
    concat!(
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_settings","response":"#,
        r#"{"applied":{"model":"m"},"effective":{"disableAllHooks":true,"autoMemoryEnabled":false},"#,
        r#""sources":[{"source":"flagSettings"}]}}}"#,
    ),
    concat!(
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"list_permission_rules","#,
        r#""response":{"state":{"rules":[]}}}}"#,
    ),
    concat!(
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_hooks_listing","#,
        r#""response":{"policy":{"allDisabled":true}}}}"#,
    ),
    concat!(
        r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_sandbox_dialog","#,
        r#""response":{"enabled":false}}}"#,
    ),
    r#"{"type":"system","subtype":"init","permissionMode":"acceptEdits","tools":[],"mcp_servers":[]}"#,
];

/// Ce que Lydite garde d'une main partie qui finit sur ce résultat, ou, sans lui, qui sort sans un mot.
fn constat(resultat: Option<&str>) -> Constat {
    let (dir, bac) = bac_jetable("compte");
    let lignes = OUVERTURE.into_iter().chain(resultat);
    let argv = if cfg!(windows) {
        let script = dir.join("main.bat");
        let dites: String = lignes.map(|ligne| format!("echo {ligne}\r\n")).collect();
        fs::write(&script, format!("@echo off\r\n{dites}")).unwrap();
        vec![script.to_string_lossy().into_owned()]
    } else {
        let script = dir.join("main.sh");
        fs::write(&script, lignes.map(|ligne| format!("printf '%s\\n' '{ligne}'\n")).collect::<String>()).unwrap();
        vec!["sh".into(), script.to_string_lossy().into_owned()]
    };
    let attendu = Attendu { reglages: "{}", modele: "m", effort: None, mcp: None };
    let (constat, issue) = jouer(&argv, &bac, "consigne", DELAI, Some(&attendu), false, None);
    assert_eq!(issue.is_ok(), resultat.is_some(), "{issue:?}");
    let _ = fs::remove_dir_all(&dir);
    constat.expect("une main partie a un constat")
}

/// Un résultat qui finit bien, avec ce compte : ses clés, chacune après une virgule.
fn resultat(compte: &str) -> String {
    format!(r#"{{"type":"result","subtype":"success","is_error":false,"result":"fait","duration_ms":900{compte}}}"#)
}

/// Le total d'un compte : ses jetons d'entrée, de sortie et de cache lu.
fn total([entree, sortie, cache_lu]: [u64; 3]) -> String {
    format!(
        concat!(
            r#","total_cost_usd":0,"usage":{{"input_tokens":{},"output_tokens":{},"cache_read_input_tokens":{},"#,
            r#""cache_creation_input_tokens":0}}"#,
        ),
        entree, sortie, cache_lu
    )
}

/// Le détail d'un compte : les jetons d'un seul modèle, de ce nom.
fn detail(nom: &str, [entree, sortie, cache_lu]: [u64; 3]) -> String {
    format!(
        concat!(
            r#","modelUsage":{{"{}":{{"inputTokens":{},"outputTokens":{},"cacheReadInputTokens":{},"#,
            r#""cacheCreationInputTokens":0,"costUSD":0}}}}"#,
        ),
        nom, entree, sortie, cache_lu
    )
}

/// Ce que coûte une main partie, d'après ce constat, une ligne du fil à la fois : le modèle, les jetons d'entrée, de
/// sortie et de cache lu, la dépense et la base.
fn lignes(profil: &Profil, modele: &str, constat: &Constat) -> Vec<(String, [u64; 3], u64, Base)> {
    let mots = |ligne: Evenement| match ligne {
        Evenement::Usage { modele, entree, sortie, cache_lu, micro_dollars, base, .. } => {
            (modele, [entree, sortie, cache_lu], micro_dollars, base)
        }
        autre => panic!("une ligne d'usage : {autre:?}"),
    };
    usages_de("v", 1, 1, modele, profil, constat).into_iter().map(mots).collect()
}

/// Les résultats qui ne disent aucun compte : aucun nombre, ou des nombres que Lydite ne lit pas.
fn sans_compte() -> [String; 8] {
    let jetons = [3000, 1500, 0];
    [
        String::new(),
        r#","usage":null,"modelUsage":null"#.into(),
        r#","usage":{},"modelUsage":{}"#.into(),
        r#","usage":{"input_tokens":"3000","output_tokens":"1500"}"#.into(),
        r#","usage":{"input_tokens":-1,"output_tokens":1500}"#.into(),
        // La moitié du total manque ; puis le total manque, et seul le détail se lit, à zéro.
        format!(r#","usage":{{"input_tokens":3000}}{}"#, detail("m", jetons)),
        detail("m", [0, 0, 0]),
        // Le total se lit, mais pas le détail, que Lydite préfère : ses jetons y portent un autre nom.
        format!(r#"{},"modelUsage":{{"m":{{"input_tokens":3000,"output_tokens":1500}}}}"#, total(jetons)),
    ]
    .map(|compte| resultat(&compte))
}

#[test]
fn une_main_partie_sans_compte_lisible_vaut_son_plafond_entier() {
    let demi = lu(&commande("0.50"));
    let au_plafond = |micro_dollars| [(MODELE.to_string(), [0, 0, 0], micro_dollars, Base::Estime)];
    for ligne in sans_compte() {
        assert_eq!(lignes(&demi, MODELE, &constat(Some(&ligne))), au_plafond(500_000), "{ligne}");
    }
    // Une main muette, tuée ou sortie sans résultat, de même ; et c'est le plafond du profil, au centime.
    let muette = constat(None);
    assert_eq!(lignes(&demi, MODELE, &muette), au_plafond(500_000));
    assert_eq!(lignes(&lu(&commande("7.25")), MODELE, &muette), au_plafond(7_250_000));
    // Le fil relit cette ligne, et le quota du jour la compte.
    let racine = racine("comptes-quota");
    let kraken = racine.join("lydite");
    fs::create_dir_all(&kraken).unwrap();
    for ligne in usages_de("v", 1, 1, MODELE, &demi, &muette) {
        Fil::seance(&kraken, "humain").noter(&ligne).unwrap();
    }
    assert_eq!(histoire(&fil(&kraken)), [format!("usage 1 {MODELE} Estime")]);
    assert_eq!(depense_du_jour(&kraken, &instant(maintenant())[..10]).unwrap(), 500_000);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_compte_lisible_se_paie_au_prix_du_profil_et_a_zero_il_ne_coute_rien() {
    let profil = lu(&commande("0.50"));
    let jetons = [3000, 1500, 100_000];
    let avec = |detail: String| constat(Some(&resultat(&format!("{}{detail}", total(jetons)))));
    // 3 000 jetons d'entrée à 0,30 $ le million, 1 500 de sortie à 1,20 $, 100 000 de cache lu à 0,006 $ : le total
    // seul, puis son détail.
    let attendue = [(MODELE.to_string(), jetons, 3_300, Base::Estime)];
    assert_eq!(lignes(&profil, MODELE, &avec(String::new())), attendue);
    assert_eq!(lignes(&profil, MODELE, &avec(detail(MODELE, jetons))), attendue);
    // La main écrit elle-même les noms du détail : un nom que le profil ne connaît pas n'entre pas au fil, et se paie
    // comme le modèle demandé ; un autre modèle du profil garde son nom et son prix.
    assert_eq!(lignes(&profil, MODELE, &avec(detail("un-mot-de-la-main", jetons))), attendue);
    let autre = [("autre".to_string(), jetons, 106_000, Base::Estime)];
    assert_eq!(lignes(&profil, MODELE, &avec(detail("autre", jetons))), autre);
    // Une main qui n'a rien appelé le dit, avec son détail ou sans : elle ne coûte rien, et n'est pas au plafond.
    for detail in [detail(MODELE, [0, 0, 0]), String::new()] {
        let zero = lignes(&profil, MODELE, &constat(Some(&resultat(&format!("{}{detail}", total([0, 0, 0]))))));
        assert!(zero.iter().all(|(_, jetons, depense, _)| *jetons == [0, 0, 0] && *depense == 0), "{zero:?}");
    }
}

#[test]
fn une_main_partie_se_compte_dans_sa_vague_sous_le_modele_de_sa_tentative() {
    // Cette sorte ne déclare pas son modèle : il se lit à son profil, celui de la relance à la seconde tentative.
    let (racine, depot, kraken, profil) = banc(&commande("0.50"), None);
    let (base, plan) = (base_du_depot(&depot).unwrap(), copie(None, Some("autre")));
    let mut vague = vague_d_une_copie("v", &depot, &kraken, &profil, &plan, &base);
    for (precedente, modele) in [(None, MODELE), (Some("rouge"), "autre")] {
        vague.precedentes = vec![precedente.map(String::from)];
        let usages = vague.usages(1, 1, &depot, &constat(None));
        assert_eq!(histoire(&usages), [format!("usage 1 {modele} Estime")]);
    }
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn sous_claude_code_une_main_sans_compte_ne_coute_rien_comme_avant() {
    let (chez_anthropic, ailleurs) = (lu("sorte = claude\n"), lu(CLAUDE_AILLEURS));
    let [rien, nul, vide, ..] = sans_compte();
    for constat in [constat(None), constat(Some(&rien)), constat(Some(&nul)), constat(Some(&vide))] {
        assert_eq!(lignes(&chez_anthropic, "sonnet", &constat), []);
        assert_eq!(lignes(&ailleurs, "flash", &constat), []);
    }
}

/// Un dossier de Lydite, un dépôt et ce profil, dont la clé est lue, avec ce quota s'il y en a un.
fn banc(texte: &str, quota: Option<&str>) -> (PathBuf, PathBuf, PathBuf, Profil) {
    let racine = racine("comptes-vague");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    if let Some(quota) = quota {
        ecrire(&kraken, "profils/quota", quota);
    }
    let mut profil = profil_declare(texte, &kraken, &depot);
    profil.fournir(|_| Some(OsString::from("leurre"))).unwrap();
    (racine, depot, kraken, profil)
}

/// Le plan d'une copie dont la tâche demande ces modèles.
fn copie(modele: Option<&str>, relance: Option<&str>) -> Plan {
    let mut plan = Plan::copies("objectif", None, 1);
    (plan.taches[0].modele, plan.taches[0].relance) = (modele.map(String::from), relance.map(String::from));
    plan
}

/// Lance ce plan d'une copie : ce que `lancer` en rend, et l'histoire que raconte le fil, vide si rien n'y est noté.
fn lancer_une_copie(
    texte: &str,
    plan: &Plan,
    quota: Option<&str>,
) -> (Result<Result<Pris, String>, Refus>, Vec<String>) {
    let (racine, depot, kraken, profil) = banc(texte, quota);
    let issue = lancer(&depot, &kraken, &profil, plan, BAIL).map(|(_, mut issues)| issues.remove(0).1);
    let histoire = if kraken.join("fil.jsonl").exists() { histoire(&fil(&kraken)) } else { Vec::new() };
    let _ = fs::remove_dir_all(&racine);
    (issue, histoire)
}

#[test]
fn une_main_jamais_partie_ne_coute_rien() {
    // Aucune ligne de commande ne se forme encore pour cette sorte : la main ne part pas, deux fois, sous un quota
    // comme sans lui, et rien ne se compte.
    for quota in [None, Some("1\n")] {
        let (issue, histoire) = lancer_une_copie(&commande("0.50"), &copie(None, Some("autre")), quota);
        assert!(issue.unwrap().unwrap_err().starts_with("hand: no program to start"));
        let attendu = [
            "vague 1",
            "bail 1",
            "début 1",
            "fin 1 Rouge Constate",
            "bail 2",
            "début 2",
            "fin 2 Rouge Constate",
            "verdict Classee Constate",
        ];
        assert_eq!(histoire, attendu, "{quota:?}");
    }
}

#[test]
fn un_modele_de_plan_sans_prix_refuse_la_vague_avant_toute_main_quota_ou_non() {
    let cher = Some("Vendeur/Cher");
    let mut seconde = Plan::copies("objectif", None, 2);
    seconde.taches[1].modele = cher.map(String::from);
    let cas = [
        ("task 1 names the model Vendeur/Cher (`modele`)", copie(cher, None)),
        ("task 1 names the model Vendeur/Cher (`relance`)", copie(Some(MODELE), cher)),
        ("task 2 names the model Vendeur/Cher (`modele`)", seconde),
    ];
    for quota in [None, Some("100\n")] {
        for (vu, plan) in &cas {
            let (issue, histoire) = lancer_une_copie(&commande("0.50"), plan, quota);
            let refus = issue.expect_err("un modèle sans prix ne part pas");
            assert_eq!(refus.code.numero(), 6010, "{refus}");
            assert!(refus.preuve.starts_with(vu), "{refus}");
            assert_eq!(histoire, Vec::<String>::new(), "rien n'est noté : aucune main n'est partie");
        }
    }
}

#[test]
fn sous_claude_code_ailleurs_un_modele_sans_prix_n_est_retenu_que_sous_un_quota_comme_avant() {
    let sans_prix = copie(Some("cher"), None);
    let vu = "the profile names the provider api.exemple.test, with no `prix` for the hand's model cher, under a set \
              quota";
    for (quota, attendu) in [(None, "cannot start lydite-claude-introuvable"), (Some("100\n"), vu)] {
        let (issue, _) = lancer_une_copie(CLAUDE_AILLEURS, &sans_prix, quota);
        let texte = issue.unwrap().unwrap_err();
        assert!(texte.contains(attendu) && texte.starts_with("refused (6030): ") == quota.is_some(), "{texte}");
    }
}

#[test]
fn sous_un_quota_un_modele_sans_prix_est_retenu_a_son_depart_meme() {
    // `lancer` juge le plan avant la vague : ici, la vague fait partir la main sans lui. Cette sorte ne déclare rien,
    // et le contrôle du quota ne se tait pas pour autant, à la première tentative comme à la relance.
    let (racine, depot, kraken, profil) = banc(&commande("0.50"), Some("100\n"));
    let (base, cher) = (base_du_depot(&depot).unwrap(), Some("Vendeur/Cher"));
    for (precedente, plan) in [(None, copie(cher, Some(MODELE))), (Some("rouge"), copie(Some(MODELE), cher))] {
        let id = lot();
        let mut vague = vague_d_une_copie(&id, &depot, &kraken, &profil, &plan, &base);
        let (envoi, _recu) = mpsc::channel();
        thread::scope(|s| vague.depart(s, &envoi, 1, precedente.map(String::from), false));
        let Etat::Finie(issue) = &vague.taches[0] else { panic!("la main est partie : {precedente:?}") };
        let vu = "the profile names the provider api.exemple.test, with no `prix` for the hand's model Vendeur/Cher";
        assert!(refusee(&id, issue, 6030).contains(vu), "{issue:?}");
    }
    let _ = fs::remove_dir_all(&racine);
}
