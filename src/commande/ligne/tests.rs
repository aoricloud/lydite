use super::aide::{PAGES, Page};
use super::*;
use crate::branchements::dossier::{self, Fil};
use crate::branchements::github::ATTENTE_DE_LA_CI;
use crate::coeur::fil::{Evenement, Lecture, etat, lot};
use crate::coeur::profil;
use crate::commande::etat::{DELAI_D_OUVERTURE, Forme, PAUSE_DE_L_ATTENTE, rendu};
use crate::essais::{MAINTENANT, V1, l_aide_dit, ouverture};
use std::env;
use std::fs;

fn args(s: &[&str]) -> Vec<OsString> {
    s.iter().map(OsString::from).collect()
}

/// La correction d'un refus dont la ligne ne commence pas par une commande : les quinze noms, et aucune forme.
const SANS_COMMANDE: &str = "For help, type `lydite --help`. The commands are: doctor, new, accept, profile, launch, \
                             status, wait, stop, plan, rehearse, lessons, findings, remarks, memory, skill.";

/// La correction due à une ligne refusée qui commence par ce mot : les formes de sa commande, et elles seules.
fn correction_due(premier: &str) -> String {
    let nom = anglais(premier, &ALIAS_COMMANDES);
    if !PAGES.iter().any(|page| page.nom == nom) {
        return SANS_COMMANDE.into();
    }
    let siennes = |forme: &&str| *forme == format!("lydite {nom}") || forme.starts_with(&format!("lydite {nom} "));
    let formes: Vec<&str> = USAGE.split(" or ").filter(siennes).collect();
    format!("For help, type `lydite {nom} --help`. Write the command as its usage shows: {}.", formes.join(" or "))
}

/// Le code du refus que la ligne de commande reçoit : elle doit être refusée.
fn code(s: &[&str]) -> Code {
    options(&args(s)).unwrap_err().code
}

#[test]
fn une_faute_de_frappe_sur_un_drapeau_ne_devient_ni_l_objectif_ni_la_preuve_d_une_main() {
    for (mots, vu) in [
        (&["launch", "p", "--plan=plan.txt"][..], "« --plan=plan.txt » is not an objective"),
        (&["launch", "p", "--dryrun", "--split", "--verify", "make"], "« --dryrun » is not an objective"),
        (&["launch", "p", "-dry-run"], "« -dry-run » is not an objective"),
        // Une vraie phrase aussi : le refus ne coûte rien, et dit de commencer par un autre mot.
        (&["launch", "p", "--json should print the plan"], "begin the objective with another word"),
        (
            &["launch", "p", "obj", "--verify", "--dryrun"],
            "--verify wants a command, and « --dryrun » looks like a flag",
        ),
        (&["launch", "p", "obj", "--verify", "--split"], "flag without a value: --verify"),
        (&["launch", "p", "obj", "--verifier", "--decouper"], "flag without a value: --verify"),
        (&["launch", "p", "obj", "--repo", "--n", "2"], "flag without a value: --repo"),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(vu), "{mots:?} : {refus}");
    }
    // Un seul tiret reste un objectif : `- a` commence une liste.
    assert!(matches!(options(&args(&["launch", "p", "- a"])), Ok(Commande::Lancer(o)) if o.objectif == "- a"));
}

#[test]
fn une_preuve_de_plusieurs_lignes_est_refusee_avant_toute_main() {
    // `sh -c` rend le code de la dernière ligne : `false` puis `true` seraient verts.
    for preuve in ["false\ntrue", "false\r\ntrue"] {
        for reste in [&[][..], &["--split"]] {
            let refus = options(&args(&[&["launch", "p", "obj", "--verify", preuve], reste].concat())).unwrap_err();
            assert_eq!(refus.code, Code::CommandeMalFormee, "{refus}");
            assert!(refus.preuve.contains("--verify wants one line") && refus.preuve.contains("&&"), "{refus}");
            assert!(refus.preuve.contains("stops at its first failure"), "un script de deux lignes a le même défaut");
        }
    }
    // Un saut de ligne final, celui d'un texte lu dans un fichier, n'est pas une seconde ligne.
    let lue = options(&args(&["launch", "p", "obj", "--verify", "cargo test\n"]));
    assert!(matches!(lue, Ok(Commande::Lancer(o)) if o.verifier.as_deref() == Some("cargo test\n")));
}

/// Un argument qui n'est pas de l'UTF-8 : un substitut seul sous Windows, l'octet 0xFF ailleurs.
fn non_utf8() -> OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xD800])
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![0xFF])
    }
}

/// Une ligne de commande en mots séparés par des blancs, où `?` est un argument qui n'est pas de l'UTF-8.
fn ligne(mots: &str) -> Vec<OsString> {
    mots.split_whitespace().map(|mot| if mot == "?" { non_utf8() } else { mot.into() }).collect()
}

#[test]
fn options_lues() {
    let o = options(&args(&["lancer", "claude", "obj", "--n", "10", "--verifier", "cargo test", "--depot", "d"]));
    assert_eq!(
        o,
        Ok(Commande::Lancer(Options {
            profil: "claude".into(),
            objectif: "obj".into(),
            n: 10,
            verifier: Some("cargo test".into()),
            depot: Some("d".into()),
            decouper: false,
            observer: false,
            pr: None,
            issue: None,
            seuil: None,
        }))
    );
    assert!(matches!(options(&args(&["lancer", "claude", "obj"])), Ok(Commande::Lancer(Options { n: 1, .. }))));
    // Ce qui valait None est le refus 1006 : un entier nul, un drapeau sans valeur, un drapeau inconnu ou redit.
    let mal_formee = Code::CommandeMalFormee;
    assert_eq!(code(&["lancer", "claude", "obj", "--n", "0"]), mal_formee);
    assert_eq!(code(&["lancer", "claude", "obj", "--n"]), mal_formee);
    assert_eq!(code(&["lancer", "claude", "obj", "--x", "1"]), mal_formee);
    assert_eq!(code(&["lancer", "claude", "obj", "--n", "1", "--n", "2"]), mal_formee);
    // Un drapeau à la place de l'objectif, ou du profil, est le refus 1006, qui dit ce qui manque : l'objectif
    // « --verifier » n'est jamais lancé.
    let manque = |mots: &[&str]| options(&args(mots)).unwrap_err();
    for (mots, dit) in [
        (&["lancer", "claude", "--verifier", "x"][..], "`launch`: the objective is missing"),
        (&["lancer", "claude", "--n", "3"], "`launch`: the objective is missing"),
        (&["lancer", "claude", "--depot", "d", "--n", "3"], "`launch`: the objective is missing"),
        (&["lancer", "--n", "3", "obj"], "`launch`: the profile and the objective are missing"),
        (&["lancer", "--verifier", "x", "--n", "3"], "`launch`: the profile and the objective are missing"),
        (&["lancer", "--depot", "--n"], "`launch`: the profile and the objective are missing"),
        (&["lancer", "--n", "--n"], "`launch`: the profile and the objective are missing"),
        (&["launch", "claude", "--verify", "x"], "`launch`: the objective is missing"),
        (&["launch", "--repo", "--n"], "`launch`: the profile and the objective are missing"),
    ] {
        let refus = manque(mots);
        assert_eq!((refus.code, refus.preuve.as_str()), (mal_formee, dit), "{mots:?}");
        assert_eq!(refus.correction, correction_due("launch"), "{refus}");
    }
    // `--help` ne se lit que seul ou juste après la commande : à la place de l'objectif, il est le refus 1006, non un
    // objectif.
    assert_eq!(code(&["lancer", "claude", "--help"]), mal_formee);
    // `--verifier` vide ou blanc est le refus 6014 : rejouée, une commande blanche réussirait toujours et ferait
    // prendre toute main pour prouvée. La preuve montre ce qui a été vu.
    for (blanc, vu) in [("", r#""""#), (" ", r#"" ""#), ("\t \r\n", r#""\t \r\n""#)] {
        let refus = options(&args(&["lancer", "claude", "obj", "--verifier", blanc])).unwrap_err();
        assert_eq!(refus.code, Code::PreuveVide, "{blanc:?}");
        assert_eq!(refus.preuve, format!("--verify is {vu}, a blank command"));
        assert!(refus.correction.contains("--verify"), "{refus}");
        assert!(!refus.correction.contains("--verifier"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Le premier refus l'emporte : le drapeau inconnu qui suit un --verifier blanc n'est pas lu.
    let refus = options(&args(&["lancer", "claude", "obj", "--n", "2", "--verifier", " ", "--x"])).unwrap_err();
    assert_eq!(refus.code, Code::PreuveVide);
    // Une commande qui n'est pas blanche passe, blancs autour compris : Kraken la rejoue telle qu'elle est.
    let lue = options(&args(&["lancer", "claude", "obj", "--verifier", " exit 0 "]));
    assert!(matches!(lue, Ok(Commande::Lancer(Options { verifier: Some(v), .. })) if v == " exit 0 "));
}

#[test]
fn options_accepter() {
    // Un nom, rien d'autre : le nom n'est lu qu'à l'acceptation (6007 s'il est faux), pas à la ligne de commande.
    assert_eq!(options(&args(&["accepter", "veille"])), Ok(Commande::Accepter("veille".into())));
    assert_eq!(options(&args(&["accepter", "../x"])), Ok(Commande::Accepter("../x".into())));
    let mal_formee = Code::CommandeMalFormee;
    for (mots, dit) in [
        (&["accepter"][..], "`accept`: the profile is missing"),
        (&["accepter", "a", "b"], "`accept` takes only the profile name, and « b » follows it"),
        (&["accepter", "a", "--n", "1"], "and « --n » follows it"),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, mal_formee, "{mots:?}");
        assert!(refus.preuve.contains(dit), "{mots:?} : {refus}");
        assert_eq!(refus.correction, correction_due("accept"), "{refus}");
    }
    // Un nom qui n'est pas de l'UTF-8 est une ligne mal formée, sans panique.
    let refus = options(&ligne("accepter ?")).unwrap_err();
    assert_eq!(refus.code, mal_formee);
    assert!(refus.preuve.contains("the profile must be UTF-8 text"), "{refus}");
    // La commande est dans l'usage, et dans la liste que la correction du refus 1005 donne.
    assert!(USAGE.contains("lydite accept <profile>"), "{USAGE}");
    let inconnue = options(&args(&["Accepter", "veille"])).unwrap_err();
    assert_eq!(inconnue.code, Code::CommandeInconnue);
    assert_eq!(inconnue.correction, SANS_COMMANDE);
}

#[test]
fn options_profil() {
    assert_eq!(options(&args(&["profil", "veille"])), Ok(Commande::Profil("veille".into())));
    for (mots, dit) in [
        (&["profil"][..], "`profile`: the profile is missing"),
        (&["profil", "a", "b"], "`profile` takes only the profile name, and « b » follows it"),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(dit), "{mots:?} : {refus}");
        assert_eq!(refus.correction, correction_due("profile"), "{refus}");
    }
    assert!(USAGE.contains("lydite profile <profile>"), "{USAGE}");
}

#[test]
fn options_plan_seul() {
    // `plan <fichier>`, ou `plan --decoupe <fichier>` : le chemin garde son `OsString`.
    let lu = |fichier: &str, decoupe| Ok(Commande::LirePlan { fichier: fichier.into(), decoupe });
    assert_eq!(options(&args(&["plan", "p.txt"])), lu("p.txt", false));
    assert_eq!(options(&args(&["plan", "--decoupe", "PLAN.lydite"])), lu("PLAN.lydite", true));
    let mauvais = non_utf8();
    let complete = [args(&["plan", "--decoupe"]), vec![mauvais.clone()]].concat();
    assert_eq!(options(&complete), Ok(Commande::LirePlan { fichier: PathBuf::from(mauvais), decoupe: true }));
    // Chaque faute : 1006, dont la preuve dit ce qui a été vu, et la correction donne l'usage. Un drapeau n'est pas
    // un fichier, et rien ne suit le fichier, pas même `--decoupe`.
    for (mots, vu) in [
        ("plan", "`plan`: the plan file is missing"),
        ("plan --decoupe", "`plan`: the plan file is missing"),
        ("plan --n 1", "« --n » is a flag"),
        ("plan --decoupe --decoupe p", "« --decoupe » is a flag"),
        ("plan --plan p", "« --plan » is a flag"),
        ("plan p q", "`plan` takes only `[--split] <file>`, and « q » follows it"),
        ("plan p --decoupe", "and « --decoupe » follows it"),
        ("plan --decoupe p ?", "follows it"),
    ] {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("plan"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // `lancer --plan` reste la vague d'un plan, et `Plan` sa commande.
    assert!(matches!(options(&args(&["lancer", "claude", "--plan", "plan"])), Ok(Commande::Plan { .. })));
}

#[test]
fn options_remarques_seul() {
    // `remarques <fichier>` : le chemin garde son `OsString`.
    let lu = |fichier: &str| Ok(Commande::LireRemarques { fichier: fichier.into() });
    assert_eq!(options(&args(&["remarques", "REMARQUES.lydite"])), lu("REMARQUES.lydite"));
    let mauvais = non_utf8();
    let complete = [args(&["remarques"]), vec![mauvais.clone()]].concat();
    assert_eq!(options(&complete), Ok(Commande::LireRemarques { fichier: PathBuf::from(mauvais) }));
    // Chaque faute : 1006, dont la preuve dit ce qui a été vu, et la correction donne l'usage. Un drapeau n'est pas
    // un fichier, et rien ne suit le fichier.
    for (mots, vu) in [
        ("remarques", "`remarks`: the remarks file is missing"),
        ("remarques --n 1", "« --n » is a flag"),
        ("remarques --decoupe p", "« --decoupe » is a flag"),
        ("remarques -", "« - » is a flag"),
        ("remarques p q", "`remarks` takes only `<file>`, and « q » follows it"),
        ("remarques p --decoupe", "and « --decoupe » follows it"),
        ("remarques p ?", "follows it"),
    ] {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("remarks"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Le mot est dans l'usage et dans la liste fermée que le refus 1005 donne.
    assert!(USAGE.contains("lydite remarks <file>"), "{USAGE}");
}

#[test]
fn options_constats_seul() {
    // `constats <rapport>` : la liste ; avec `--plan <id> --verify "<preuve>"`, dans l'ordre qu'on veut, le plan d'un
    // constat. Le chemin garde son `OsString`.
    let lire = |rapport: &str, plan: Option<(&str, &str)>| {
        let plan = plan.map(|(identite, preuve)| (identite.to_string(), preuve.to_string()));
        Ok(Commande::LireConstats { rapport: rapport.into(), plan })
    };
    assert_eq!(options(&args(&["constats", "r.json"])), lire("r.json", None));
    assert_eq!(options(&args(&["findings", "r.json"])), lire("r.json", None));
    let plan = Some(("hsf_a1a1a1a1a1a1a1a1a1a1a1a1", "cargo test --all"));
    let mots = ["findings", "r.json", "--plan", "hsf_a1a1a1a1a1a1a1a1a1a1a1a1", "--verify", "cargo test --all"];
    assert_eq!(options(&args(&mots)), lire("r.json", plan));
    // `--verifier` est le double français de `--verify`, et l'ordre des deux drapeaux est libre ; la preuve peut
    // commencer par `-`, et la valeur de `--plan` est lue telle quelle (c'est le plan qui la juge).
    let mots = ["constats", "r.json", "--verifier", "cargo test --all", "--plan", "hsf_a1a1a1a1a1a1a1a1a1a1a1a1"];
    assert_eq!(options(&args(&mots)), lire("r.json", plan));
    let mots = ["findings", "r.json", "--verify", "-x", "--plan", "?"];
    assert_eq!(options(&args(&mots)), lire("r.json", Some(("?", "-x"))));
    let mauvais = non_utf8();
    let complete = [args(&["findings"]), vec![mauvais.clone()]].concat();
    assert_eq!(options(&complete), Ok(Commande::LireConstats { rapport: PathBuf::from(mauvais), plan: None }));
    // Chaque faute : 1006, dont la preuve dit ce qui a été vu, et la correction donne l'usage.
    for (mots, vu) in [
        ("constats", "`findings`: the report file is missing"),
        ("constats --plan x", "« --plan » is a flag"),
        ("constats -", "« - » is a flag"),
        ("constats r --n 1", "and « --n » follows the report"),
        ("constats r x", "and « x » follows the report"),
        ("constats r --plan", "flag without a value: --plan"),
        ("constats r --plan --verify x", "flag without a value: --plan"),
        ("constats r --verifier --plan x", "flag without a value: --verify"),
        ("constats r --plan x --plan y", "flag repeated: --plan"),
        ("constats r --verify x --verifier y", "flag repeated: --verify, seen as « --verify » and « --verifier »"),
        ("constats r --plan x", "--plan <id> and --verify \"<proof>\" go together, or neither"),
        ("constats r --verifier x", "go together, or neither"),
    ] {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("findings"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Une valeur qui n'est pas de l'UTF-8 est refusée, nommée.
    for rang in [3, 5] {
        let mut mots = args(&["findings", "r.json", "--plan", "x", "--verify", "y"]);
        mots[rang] = non_utf8();
        assert_eq!(options(&mots).unwrap_err().code, Code::CommandeMalFormee, "{mots:?}");
    }
    // Le mot est dans l'usage.
    assert!(USAGE.contains("lydite findings <report> [--plan <id> --verify \"<proof>\"]"), "{USAGE}");
}

#[test]
fn options_lecons_seul() {
    let lu = |dossier: &str| Ok(Commande::LireLecons { dossier: dossier.into() });
    assert_eq!(options(&args(&["lecons", "depot"])), lu("depot"));
    let mauvais = non_utf8();
    let complete = [args(&["lecons"]), vec![mauvais.clone()]].concat();
    assert_eq!(options(&complete), Ok(Commande::LireLecons { dossier: PathBuf::from(mauvais) }));
    for (mots, vu) in [
        ("lecons", "`lessons`: the repository folder is missing"),
        ("lecons --n 1", "« --n » is a flag"),
        ("lecons -", "« - » is a flag"),
        ("lecons p q", "`lessons` takes only `<folder>`, and « q » follows it"),
    ] {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("lessons"), "{refus}");
    }
    assert!(USAGE.contains("lydite lessons <folder>"), "{USAGE}");
}

#[test]
fn options_attendre_seul() {
    assert_eq!(options(&args(&["attendre"])), Ok(Commande::Attendre(Forme::Texte)));
    // Un mot de plus est le refus 1006, qui nomme ce mot, comme pour `etat`.
    for mots in [&["attendre", "x"][..], &["attendre", "--n", "1"], &["attendre", "x", "y"]] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(&format!("« {} » follows it", mots[1])), "{refus}");
    }
    assert!(USAGE.contains("lydite wait"), "{USAGE}");
}

#[test]
fn options_skill_seul() {
    // Le mot est le même dans les deux langues, et un mot de plus est le refus 1006, qui le nomme.
    assert_eq!(options(&args(&["skill"])), Ok(Commande::Skill));
    for mots in [&["skill", "x"][..], &["skill", "--n", "1"], &["skill", "x", "y"]] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(&format!("« {} » follows it", mots[1])), "{refus}");
        assert_eq!(refus.correction, correction_due("skill"), "{refus}");
    }
    // La dernière forme de l'usage, après toutes les autres.
    assert!(USAGE.ends_with(" or lydite skill"), "{USAGE}");
}

#[test]
fn options_memory_seul_ou_avec_recall_et_une_adresse() {
    assert_eq!(options(&args(&["memory"])), Ok(Commande::Memoire));
    for adresse in ["s/1", &"a".repeat(64), "-x", "x y"] {
        assert_eq!(options(&args(&["memory", "recall", adresse])), Ok(Commande::Rappel(adresse.to_string())));
    }
    // Tout autre mot, un mot de plus, une adresse qui manque : le refus 1006, qui nomme le mot vu.
    for (mots, vu) in [
        (&["memory", "x"][..], Some("x")),
        (&["memory", "x", "y"], Some("x")),
        (&["memory", "recall", "s/1", "y"], Some("y")),
        (&["memory", "recall", "s/1", "y", "z"], Some("y")),
        (&["memory", "--n", "1"], Some("--n")),
        (&["memory", "rappel", "s/1"], Some("rappel")),
        (&["memory", "recall"], None),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        match vu {
            Some(vu) => assert!(refus.preuve.contains(&format!("« {vu} » follows it")), "{refus}"),
            None => assert!(refus.preuve.contains("the address is missing"), "{refus}"),
        }
        assert_eq!(refus.correction, correction_due("memory"), "{refus}");
    }
    // Les mots sont anglais, sans double français : `memoire` n'est pas une commande.
    assert_eq!(code(&["memoire"]), Code::CommandeInconnue);
    // Une adresse qui n'est pas de l'UTF-8 est le refus 1006.
    let refus = options(&ligne("memory recall ?")).unwrap_err();
    assert_eq!(refus.code, Code::CommandeMalFormee, "{refus}");
    assert!(refus.preuve.contains("the address must be UTF-8 text"), "{refus}");
    // Les deux formes de l'usage, juste avant `lydite skill`, qui reste la dernière.
    assert!(USAGE.contains(" or lydite --version or lydite memory or lydite memory recall <address> or lydite skill"));
}

#[test]
fn options_etat_seul() {
    assert_eq!(options(&args(&["etat"])), Ok(Commande::Etat(Forme::Texte)));
    // Ce qui valait None est le refus 1006.
    for mots in [&["etat", "x"][..], &["etat", "--n", "1"], &["etat", "x", "y"], &["lancer"]] {
        assert_eq!(code(mots), Code::CommandeMalFormee, "{mots:?}");
    }
    // Un mot qui n'est pas une commande est le refus 1005.
    assert_eq!(code(&["bonjour"]), Code::CommandeInconnue);
}

#[test]
fn options_nouveau_lues() {
    let lu = |dossier: &str, langue, preuve: Option<&str>, garder| {
        let preuve = preuve.map(String::from);
        Ok(Commande::Nouveau(Demande { dossier: dossier.into(), langue, preuve, garder }))
    };
    let (anglais, francais) = (Langue::Anglais, Langue::Francais);
    assert_eq!(options(&args(&["new", "."])), lu(".", anglais, None, false));
    let tout = ["new", "mon projet", "--keep", "--verify", " cargo test ", "--lang", "fr"];
    assert_eq!(options(&args(&tout)), lu("mon projet", francais, Some("cargo test"), true));
    // `--verifier` est le double français de `--verify`, comme pour `launch` ; `--lang en` dit ce qui vaut d'office.
    let mots = ["new", "p", "--lang", "en", "--verifier", "make -C x"];
    assert_eq!(options(&args(&mots)), lu("p", anglais, Some("make -C x"), false));
    // Le dossier garde son `OsString`.
    let complete = [args(&["new"]), vec![non_utf8()]].concat();
    let Ok(Commande::Nouveau(demande)) = options(&complete) else { panic!("{complete:?}") };
    assert_eq!(demande.dossier, PathBuf::from(non_utf8()));
    // Chaque faute : 1006, dont la preuve dit ce qui a été vu, et la correction donne l'usage.
    for (mots, vu) in [
        (&["new"][..], "`new`: the folder is missing"),
        (&["new", ""], "`new`: the folder is missing"),
        // Le dossier est là, mais pas à sa place : le dire absent enverrait chercher ailleurs.
        (&["new", "--lang", "fr", "p"], "`new`: the folder comes first, right after `new`, and « --lang » is a flag"),
        (&["new", "--keep"], "right after `new`, and « --keep » is a flag"),
        (&["new", "p", "q"], "and « q » is not one of them"),
        (&["new", "p", "--pr", "main"], "and « --pr » is not one of them"),
        (&["new", "p", "--lang"], "flag without a value: --lang"),
        (&["new", "p", "--verify", "--keep"], "flag without a value: --verify"),
        (&["new", "p", "--keep", "--keep"], "flag repeated: --keep"),
        (&["new", "p", "--verify", "a", "--verifier", "b"], "flag repeated: --verify"),
        (&["new", "p", "--lang", "de"], "--lang wants en or fr, not « de »"),
        (&["new", "p", "--verify", "a\nb"], r#"wants one line, with no control character"#),
        (&["new", "p", "--verify", "a\u{1b}[31m"], r#"not "a\u{1b}[31m""#),
        // YAML coupe la ligne à U+2028 et U+2029 ; U+202E retourne ce qu'une personne lit.
        (&["new", "p", "--verify", "a\u{2028}b"], r#"not "a\u{2028}b""#),
        (&["new", "p", "--verify", "a\u{2029}b"], r#"not "a\u{2029}b""#),
        (&["new", "p", "--verify", "a\u{202e}b"], r#"not "a\u{202e}b""#),
        (&["new", "p", "--verify", "echo ${{ x }}"], "no `${{`, which GitHub replaces"),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("new"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Une preuve blanche est le refus 6014, comme pour `launch` : GitHub la jouerait, toujours verte.
    for blanc in ["", " \t", "\n"] {
        assert_eq!(code(&["new", "p", "--verify", blanc]), Code::PreuveVide, "{blanc:?}");
    }
    // La première forme de l'usage : ce que tape une personne qui commence.
    assert!(USAGE.starts_with("lydite new <folder> "), "{USAGE}");
}

#[test]
fn options_version_seul() {
    assert_eq!(options(&args(&["--version"])), Ok(Commande::Version));
    assert_eq!(options(&args(&["-V"])), Ok(Commande::Version));
    // Un mot de plus : le premier mot reste `--version`, qui n'est plus reconnu seul avec un suivant.
    for mots in [&["--version", "x"][..], &["-V", "x"], &["--version", "-V"]] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeInconnue, "{mots:?}");
    }
    assert!(USAGE.contains("lydite --version"), "{USAGE}");
}

/// Le texte que cette ligne fait écrire : l'accueil, la liste ou une page. Il est en ASCII, que toute console de
/// Windows écrit juste, et, hors les lignes de commande qu'il montre, il tient dans un terminal de 80 colonnes.
fn aide_de(mots: &[&str]) -> String {
    let Ok(Commande::Aide(texte)) = options(&args(mots)) else { panic!("{mots:?} n'est pas une aide") };
    assert!(texte.is_ascii(), "{texte}");
    for ligne in texte.lines().filter(|ligne| !ligne.starts_with("  lydite ")) {
        assert!(ligne.chars().count() <= 80, "{mots:?}, plus de 80 colonnes : {ligne}");
    }
    texte
}

/// Les mots d'une ligne de commande qu'une aide montre, sans `lydite` : ceux que Lydite recevrait d'une coquille, un
/// texte entre guillemets n'en faisant qu'un.
fn montree(ligne: &str) -> Vec<OsString> {
    let mots = ligne.split('"').enumerate().flat_map(|(rang, morceau)| match rang % 2 {
        0 => morceau.split_whitespace().collect(),
        _ => vec![morceau],
    });
    mots.skip(1).map(OsString::from).collect()
}

#[test]
fn une_ligne_vide_accueille_en_douze_lignes_dont_chaque_commande_se_lit() {
    let texte = aide_de(&[]);
    assert!(texte.lines().count() <= 12, "{texte}");
    let commandes: Vec<&str> = texte.lines().filter(|ligne| ligne.starts_with("  lydite ")).collect();
    assert_eq!(commandes.len(), 4, "{texte}");
    for ligne in commandes {
        // Deux espaces séparent la commande de ce qu'elle fait.
        let (commande, _) = ligne.trim_start().split_once("  ").unwrap();
        assert!(options(&montree(commande)).is_ok(), "{commande}");
        assert!(ligne.len() <= 80, "{ligne}");
    }
    assert!(texte.contains("lydite --help") && texte.contains("lydite <command> --help"), "{texte}");
}

#[test]
fn chaque_commande_de_l_usage_a_sa_page_sa_phrase_dans_la_liste_et_un_exemple_qui_se_lit() {
    // `--version` est un drapeau : l'usage le donne, et il n'a pas de page.
    let mut attendues: Vec<&str> = USAGE.split(" or ").filter_map(|forme| forme.split(' ').nth(1)).collect();
    attendues.retain(|nom| !nom.starts_with('-'));
    attendues.sort_unstable();
    attendues.dedup();
    let mut noms: Vec<&str> = PAGES.iter().map(|page| page.nom).collect();
    noms.sort_unstable();
    assert_eq!(noms, attendues);
    let liste = aide_de(&["--help"]);
    assert_eq!(aide_de(&["-h"]), liste);
    for Page { nom, phrase, detail, exige, exemple } in &PAGES {
        assert!(liste.lines().any(|ligne| ligne.starts_with(&format!("  {nom} ")) && ligne.ends_with(phrase)), "{nom}");
        let page = aide_de(&[nom, "--help"]);
        assert_eq!(aide_de(&[nom, "-h"]), page);
        assert!(page.starts_with(&format!("{phrase}\n\n{detail}\n\nUsage:\n")), "{page}");
        assert!(page.ends_with(&format!("\n\nNeeds:\n  {exige}\n\nExample:\n  {exemple}\n")), "{page}");
        assert_eq!(exemple.split(' ').nth(1), Some(*nom), "l'exemple est celui de sa commande");
        let lu = options(&montree(exemple));
        assert!(lu.is_ok() && !matches!(lu, Ok(Commande::Aide(_))), "{exemple} : {lu:?}");
    }
    for (francais, anglais) in ALIAS_COMMANDES {
        assert_eq!(aide_de(&[francais, "--help"]), aide_de(&[anglais, "--help"]), "{francais}");
    }
}

/// Les nombres des pages qui sont une valeur du code. Ceux qui sont un comportement (une relance, une correction, un
/// code de sortie) se lient là où il se joue, par [`l_aide_dit`] aussi.
#[test]
fn les_nombres_de_l_aide_sont_ceux_du_code() {
    let Ok(Commande::Lancer(lancement)) = options(&args(&["launch", "p", "objectif"])) else { panic!("un lancement") };
    l_aide_dit("launch", &format!("tried by N hands ({} by default)", lancement.n));
    // Le plafond d'un fichier qui ne le dit pas, et celui du profil intégré, qui ne le dit pas non plus.
    let fichier = profil::lire("essai", "sorte = claude\n", None, None).unwrap();
    let integre = dossier::charger_dans("claude", &env::temp_dir().join(format!("lydite-sans-profil-{}", lot())));
    for profil in [fichier, integre.unwrap()] {
        let dit = format!("a hand that reaches the profile's `plafond`, ${} by default;", profil.plafond());
        l_aide_dit("launch", &dit);
    }
    // Des minutes et des secondes entières : une fraction s'écrirait dans la phrase, et la page ne la porte pas.
    let minutes = ATTENTE_DE_LA_CI.1.as_secs_f64() / 60.0;
    l_aide_dit("launch", &format!("waits for its CI, up to {minutes} minutes."));
    let secondes = DELAI_D_OUVERTURE.as_secs_f64();
    l_aide_dit("wait", &format!("it waits {secondes} seconds for one to start;"));
    // `wait` compte ce délai en pauses entières : il en tient un nombre juste, ou l'attente serait plus courte.
    assert_eq!(DELAI_D_OUVERTURE.as_nanos() % PAUSE_DE_L_ATTENTE.as_nanos(), 0);
}

#[test]
fn les_formes_que_la_page_de_launch_numerote_sont_celles_de_l_usage_dans_leur_ordre() {
    let formes: Vec<&str> = USAGE.split(" or ").filter(|forme| forme.starts_with("lydite launch ")).collect();
    // Le rang de la seule forme qui a ces mots, et pas celui-là.
    let rang = |avec: &[&str], sans: &str| {
        let a = |forme: &&str| avec.iter().all(|mot| forme.contains(mot)) && !forme.contains(sans);
        assert_eq!(formes.iter().filter(|forme| a(forme)).count(), 1, "{avec:?} : {formes:?}");
        formes.iter().position(a).unwrap() + 1
    };
    let objectif = rang(&["<objective>"], "--split");
    let plan = rang(&["--plan"], "<objective>");
    let decoupe = rang(&["<objective>", "--split"], "--issue");
    let issue = rang(&["--issue"], "<objective>");
    let texte = aide_de(&["launch", "--help"]);
    let numerotees = texte.lines().filter(|ligne| ligne.starts_with(|c: char| c.is_ascii_digit())).count();
    assert_eq!(numerotees, formes.len(), "{texte}");
    for phrase in [
        format!("{objectif}. an objective, tried by N hands"),
        format!("{plan}. a plan that you wrote,"),
        format!("{decoupe}. an objective that a hand first splits into a plan."),
        format!("save it as UTF-8 and use form {plan}:"),
        format!("{issue}. an open issue on GitHub,"),
        format!("From {plan} to {issue}, a task that passes is merged"),
        format!("critical (all in form {issue});"),
        format!("from {plan} to {issue}, a proof that already passes"),
    ] {
        l_aide_dit("launch", &phrase);
    }
}

#[test]
fn l_aide_d_un_mot_qui_n_est_pas_une_commande_est_le_refus_1005_qui_le_nomme() {
    // Une faute de frappe : dire que `--help` est mal placé enverrait chercher ailleurs. Un drapeau n'a pas de page.
    for mot in ["lunch", "LAUNCH", "--version", ""] {
        let refus = options(&args(&[mot, "--help"])).unwrap_err();
        assert_eq!(refus.code, Code::CommandeInconnue, "{mot:?}");
        assert_eq!(refus.preuve, format!("« {mot} » is not a command"));
    }
    assert_eq!(options(&ligne("? --help")).unwrap_err().code, Code::CommandeInconnue);
}

#[test]
fn la_correction_d_un_refus_de_la_ligne_dit_l_aide_puis_les_noms_ou_les_formes_de_la_commande() {
    let correction = |mots: &str| {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
        refus.correction
    };
    // Le premier mot n'est pas une commande, en 1005 ou en 1006, même s'il lui ressemble : les noms, et eux seuls.
    for mots in ["foo", "lunch", "help", "LAUNCH x", "--help launch", "bonjour x -h", "? x"] {
        assert_eq!(correction(mots), SANS_COMMANDE, "{mots}");
    }
    for mots in ["LAUNCH x --help", "lau x --help", "launcher x --help"] {
        assert_eq!(options(&ligne(mots)).unwrap_err().code, Code::CommandeMalFormee, "{mots}");
        assert_eq!(correction(mots), SANS_COMMANDE, "{mots}");
    }
    // `--version` n'est pas dans les noms : la correction dit la ligne à taper, en 1005 comme en 1006.
    let version =
        "For help, type `lydite --help`. To print the version, type `lydite --version`, with nothing after it.";
    for mots in ["--version x", "-V x", "--version -V", "--version --help", "--version x --help", "-V x --help"] {
        assert_eq!(correction(mots), version, "{mots}");
    }
    // Une commande mal écrite, dans les deux langues : ses quatre formes, écrites ici en entier, et aucune autre.
    let launch = concat!(
        "For help, type `lydite launch --help`. Write the command as its usage shows: ",
        r#"lydite launch <profile> "<objective>" [--n N] [--verify "<command>"] [--repo <path>] "#,
        "[--ceiling <dollars> --review-reserve <dollars>] or ",
        "lydite launch <profile> --plan <file> [--repo <path>] [--pr <branch>] ",
        "[--ceiling <dollars> --review-reserve <dollars>] or ",
        r#"lydite launch <profile> "<objective>" --split --verify "<proof>" [--dry-run] [--repo <path>] "#,
        "[--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>] or ",
        r#"lydite launch <profile> --issue <n> --split --verify "<proof>" [--dry-run] [--repo <path>] "#,
        "[--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>].",
    );
    for mots in ["launch", "lancer", "launch claude --help"] {
        assert_eq!(correction(mots), launch, "{mots}");
    }
    for Page { nom, .. } in &PAGES {
        assert_eq!(correction(&format!("{nom} x --help")), correction_due(nom));
    }
    for (francais, anglais) in ALIAS_COMMANDES {
        assert_eq!(correction(&format!("{francais} x --help")), correction_due(anglais));
    }
    // Une preuve blanche (6014) a sa propre correction, qui dit quoi donner.
    let blanche = options(&args(&["launch", "p", "obj", "--verify", " "])).unwrap_err();
    assert!(blanche.correction.starts_with("Give --verify a command"), "{blanche}");
}

#[test]
fn l_aide_avec_un_mot_de_plus_est_le_refus_1006_qui_le_nomme() {
    for mots in [&["--help", "x"][..], &["-h", "x"], &["--help", "-h"], &["-h", "--n", "1"]] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
        assert!(refus.preuve.contains(&format!("« {} » follows it", mots[1])), "{refus}");
        assert!(refus.preuve.contains(&format!("« {} » takes no argument", mots[0])), "{refus}");
        assert_eq!(refus.correction, correction_due(mots[0]), "{refus}");
    }
}

#[test]
fn l_aide_ailleurs_sur_la_ligne_est_le_refus_1006_qui_la_nomme() {
    for aide in ["--help", "-h"] {
        for mots in [
            vec!["launch", "claude", aide],
            vec!["launch", aide, "obj"],
            vec!["launch", "claude", "obj", "--verify", aide],
            vec!["launch", "claude", "--plan", aide],
            vec!["launch", "claude", "--plan", "p.txt", aide],
            vec!["lancer", "claude", aide],
            vec!["launch", "claude", "obj", "--split", "--verify", "x", aide],
            vec!["accept", "claude", aide],
            vec!["accept", aide, "claude"],
            vec!["memory", "recall", aide],
            vec!["status", "--json", aide],
            vec!["bonjour", "x", aide],
        ] {
            let refus = options(&args(&mots)).unwrap_err();
            // Lu avant toute autre lecture : sur une ligne plus longue, même le mot inconnu n'est pas le refus 1005.
            assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
            let vu = format!("« {aide} » is read only alone, or right after a command with nothing more");
            assert_eq!(refus.preuve, vu, "{mots:?}");
            assert_eq!(refus.correction, correction_due(mots[0]), "{refus}");
        }
    }
    // Seul le mot entier compte : un objectif qui contient `--help` dans son texte reste un objectif.
    let lue = options(&args(&["launch", "claude", "fix the --help output"]));
    assert!(matches!(lue, Ok(Commande::Lancer(Options { objectif, .. })) if objectif == "fix the --help output"));
}

#[test]
fn options_plan_lu() {
    let attendu = |depot: Option<&str>, pr: Option<&str>| {
        let (depot, pr) = (depot.map(PathBuf::from), pr.map(String::from));
        Ok(Commande::Plan { profil: "claude".into(), plan: "p.txt".into(), depot, pr, seuil: None })
    };
    assert_eq!(options(&args(&["lancer", "claude", "--plan", "p.txt"])), attendu(None, None));
    // `--depot` vient avant ou après `--plan`.
    assert_eq!(options(&args(&["lancer", "claude", "--plan", "p.txt", "--depot", "d"])), attendu(Some("d"), None));
    assert_eq!(options(&args(&["lancer", "claude", "--depot", "d", "--plan", "p.txt"])), attendu(Some("d"), None));
    // `--pr <branche>` aussi, seul ou avec `--depot`, où qu'il vienne : la branche est lue telle quelle.
    assert_eq!(options(&args(&["lancer", "claude", "--plan", "p.txt", "--pr", "main"])), attendu(None, Some("main")));
    let pr_au_milieu = ["lancer", "claude", "--depot", "d", "--pr", "release/1.2", "--plan", "p.txt"];
    assert_eq!(options(&args(&pr_au_milieu)), attendu(Some("d"), Some("release/1.2")));
    let pr_en_tete = ["lancer", "claude", "--pr", "dev", "--plan", "p.txt", "--depot", "d"];
    assert_eq!(options(&args(&pr_en_tete)), attendu(Some("d"), Some("dev")));
    // Un tiret au milieu d'un nom de branche passe : seul un tiret en tête est refusé.
    let tiret = options(&args(&["lancer", "claude", "--plan", "p.txt", "--pr", "a-b"]));
    assert_eq!(tiret, attendu(None, Some("a-b")));
    // Les deux chemins gardent leur `OsString` : un chemin n'est pas forcément de l'UTF-8.
    let mauvais = non_utf8();
    let (plan, depot) = (vec![mauvais.clone()], vec![mauvais.clone()]);
    let complete = [args(&["lancer", "claude", "--plan"]), plan, args(&["--depot"]), depot].concat();
    let Ok(Commande::Plan { plan, depot, .. }) = options(&complete) else { panic!("{complete:?}") };
    assert_eq!((plan, depot), (PathBuf::from(&mauvais), Some(PathBuf::from(mauvais))));
    // Sans `--plan` après `lancer`, la ligne est celle de M3a, inchangée.
    assert!(matches!(options(&args(&["lancer", "claude", "obj", "--depot", "d"])), Ok(Commande::Lancer(_))));
}

#[test]
fn options_plan_refuse_ce_qui_ne_va_pas_avec_lui() {
    // Chaque faute de la ligne : le mot que la preuve montre de ce qui a été vu. Aucun drapeau n'est ignoré en
    // silence, car la ligne ferait croire à n copies, ou à une autre preuve.
    let cas = [
        ("lancer claude --plan p --n 3", "« --n »"),
        ("lancer claude --n 3 --plan p", "« --n »"),
        ("lancer claude --plan p --verifier x", "« --verifier »"),
        ("lancer claude objectif --plan p", "« objectif »"),
        ("lancer claude --plan p objectif", "« objectif »"),
        ("lancer claude --plan p --x 1", "« --x »"),
        ("lancer claude --plan p --plan q", "repeated: --plan"),
        ("lancer claude --plan p --depot d --depot e", "repeated: --repo"),
        ("lancer claude --plan p --depot d --plan", "repeated: --plan"),
        ("lancer claude --plan", "without a value: --plan"),
        ("lancer claude --plan p --depot", "without a value: --repo"),
        // Une valeur n'est jamais l'un des deux drapeaux : l'oublier se dit, au lieu de manger le suivant.
        ("lancer claude --plan --depot d", "without a value: --plan"),
        ("lancer claude --depot --plan p", "without a value: --repo"),
        ("lancer claude --depot d --plan", "without a value: --plan"),
        // Le profil est le premier mot, et n'est pas un drapeau.
        ("lancer --plan p", "« --plan »"),
        ("lancer --depot d --plan p", "« --depot »"),
        ("lancer --n 3 --plan p", "« --n »"),
        ("lancer ? --plan p", "the profile"),
        ("lancer --pr main --plan p", "« --pr »"),
        // `--pr` veut une branche : une valeur qui commence par `-` n'en est pas une (git la lirait comme une
        // option), un drapeau n'est pas une valeur, et il se donne une fois.
        ("lancer claude --plan p --pr -x", "« -x »"),
        ("lancer claude --plan p --pr --force", "« --force »"),
        ("lancer claude --pr - --plan p", "« - »"),
        ("lancer claude --plan p --pr a --pr b", "repeated: --pr"),
        ("lancer claude --plan p --pr", "without a value: --pr"),
        ("lancer claude --pr --plan p", "without a value: --pr"),
        ("lancer claude --plan p --pr --depot d", "without a value: --pr"),
        // Les mêmes fautes en anglais, et en mêlant les deux langues : le mot anglais est nommé, et les deux mots vus
        // quand l'humain a mêlé les deux langues.
        ("launch claude --plan p --verify x", "« --verify »"),
        ("launch claude --plan p --repo d --repo e", "repeated: --repo"),
        ("launch claude --plan p --repo d --depot e", "repeated: --repo, seen as « --repo » and « --depot »"),
        ("launch claude --plan p --depot d --repo e", "repeated: --repo, seen as « --depot » and « --repo »"),
        ("launch claude --repo --plan p", "without a value: --repo"),
        ("launch --repo d --plan p", "« --repo »"),
        ("lancer claude --plan p --pr ?", "the branch of --pr"),
    ];
    for (mots, vu) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("launch"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Un mot qui n'est pas de l'UTF-8, là où un drapeau est attendu, est nommé sans panique.
    let refus = options(&ligne("lancer claude ? --plan p")).unwrap_err();
    assert_eq!(refus.code, Code::CommandeMalFormee);
    assert!(refus.preuve.contains(&format!("{:?}", non_utf8())), "{refus}");
    // `--plan` manque : `options` ne passe à `options_plan` que si le mot paraît, mais la lecture ne s'y fie pas.
    let refus = options_plan(&args(&["claude", "--depot", "d"])).unwrap_err();
    assert_eq!(refus.code, Code::CommandeMalFormee);
    assert!(refus.preuve.contains("--plan <file>"), "{refus}");
    let refus = options_plan(&[]).unwrap_err();
    assert!(refus.preuve.contains("the profile is missing"), "{refus}");
}

#[test]
fn un_pr_sans_plan_ni_decouper_est_refuse() {
    // `--pr` ne va qu'avec `--plan` ou `--decouper` : sans l'un d'eux, la ligne est celle de M3a, qui ne le connaît
    // pas. Où qu'il paraisse, même à la place de l'objectif (que la ligne ne prendrait pas pour un drapeau), c'est
    // le refus 1006 qui le dit.
    let cas = [
        "lancer claude obj --pr main",
        "lancer claude --pr main",
        "lancer claude --pr",
        "lancer --pr main",
        "lancer claude obj --n 2 --verifier x --depot d --pr main",
        "lancer claude obj --pr",
        "lancer ? obj --pr main",
        // `--observer` ne suffit pas : il ne va qu'avec `--decouper`, qui seul ouvre `--pr`.
        "lancer claude obj --observer --pr main",
    ];
    for mots in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert_eq!(refus.preuve, "`launch`: --pr goes only with --plan <file> or --split", "{mots}");
        assert_eq!(refus.correction, correction_due("launch"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Avec `--plan` ou `--decouper`, il passe ; sans `--pr`, rien ne change.
    assert!(matches!(options(&args(&["lancer", "claude", "--plan", "p", "--pr", "main"])), Ok(Commande::Plan { .. })));
    let decouper = ["lancer", "claude", "obj", "--decouper", "--verifier", "x", "--pr", "main"];
    assert!(matches!(options(&args(&decouper)), Ok(Commande::Lancer(Options { decouper: true, .. }))));
    assert!(matches!(options(&args(&["lancer", "claude", "obj", "--depot", "d"])), Ok(Commande::Lancer(_))));
}

#[test]
fn options_decouper_lues() {
    let attendu = |observer: bool, depot: Option<&str>, pr: Option<&str>| {
        Ok(Commande::Lancer(Options {
            profil: "claude".into(),
            objectif: "obj".into(),
            n: 1,
            verifier: Some("cargo test".into()),
            depot: depot.map(PathBuf::from),
            decouper: true,
            observer,
            pr: pr.map(String::from),
            issue: None,
            seuil: None,
        }))
    };
    // `--decouper` ne prend pas de valeur : il se lit où qu'il vienne, avant ou après `--verifier`.
    let seul = ["lancer", "claude", "obj", "--decouper", "--verifier", "cargo test"];
    assert_eq!(options(&args(&seul)), attendu(false, None, None));
    let apres = ["lancer", "claude", "obj", "--verifier", "cargo test", "--decouper"];
    assert_eq!(options(&args(&apres)), attendu(false, None, None));
    // Un objectif d'une ligne passe, quel que soit son texte.
    let une_ligne = ["lancer", "claude", "faire a, puis b", "--decouper", "--verifier", "cargo test"];
    let Ok(Commande::Lancer(o)) = options(&args(&une_ligne)) else { panic!("{une_ligne:?}") };
    assert_eq!(o.objectif, "faire a, puis b");
    // `--observer`, `--depot` et `--pr` vont avec lui, dans l'ordre qu'on veut, seuls ou ensemble.
    let observe = ["lancer", "claude", "obj", "--decouper", "--observer", "--verifier", "cargo test"];
    assert_eq!(options(&args(&observe)), attendu(true, None, None));
    let observe_apres = ["lancer", "claude", "obj", "--observer", "--verifier", "cargo test", "--decouper"];
    assert_eq!(options(&args(&observe_apres)), attendu(true, None, None));
    let pr = ["lancer", "claude", "obj", "--decouper", "--verifier", "cargo test", "--pr", "main"];
    assert_eq!(options(&args(&pr)), attendu(false, None, Some("main")));
    let tout = ["lancer", "claude", "obj", "--pr", "dev", "--depot", "d", "--verifier", "cargo test"];
    let tout = [&tout[..], &["--decouper", "--observer"]].concat();
    assert_eq!(options(&args(&tout)), attendu(true, Some("d"), Some("dev")));
    // Sans `--decouper`, la ligne de M3a n'a ni l'un ni l'autre.
    let m3a = options(&args(&["lancer", "claude", "obj", "--verifier", "cargo test"]));
    assert!(matches!(m3a, Ok(Commande::Lancer(Options { decouper: false, observer: false, pr: None, .. }))));
    // Un tiret au milieu d'une branche passe, comme avec `--plan` ; la valeur de `--pr` n'est pas `--split`.
    let tiret = ["lancer", "claude", "obj", "--decouper", "--verifier", "cargo test", "--pr", "a-b"];
    assert_eq!(options(&args(&tiret)), attendu(false, None, Some("a-b")));
    // Le chemin de `--depot` garde son `OsString`, avec `--decouper` aussi.
    let mauvais = non_utf8();
    let complete =
        [args(&["lancer", "claude", "obj", "--decouper", "--verifier", "x", "--depot"]), vec![mauvais.clone()]];
    let Ok(Commande::Lancer(o)) = options(&complete.concat()) else { panic!("{complete:?}") };
    assert_eq!(o.depot, Some(PathBuf::from(mauvais)));
}

/// Le plafond d'un lancement que ces mots demandent.
fn seuil_lu(mots: &[&str]) -> Option<crate::conduite::seuil::Seuil> {
    match options(&args(mots)) {
        Ok(Commande::Lancer(Options { seuil, .. }) | Commande::Plan { seuil, .. }) => seuil,
        autre => panic!("{mots:?} : {autre:?}"),
    }
}

#[test]
fn le_plafond_et_la_reserve_se_lisent_ensemble_sous_les_quatre_formes_de_launch() {
    let formes = [
        &["launch", "claude", "--plan", "p.txt", "--pr", "main"][..],
        &["launch", "claude", "obj", "--n", "2"],
        &["launch", "claude", "obj", "--split", "--verify", "cargo test", "--dry-run"],
        &["launch", "claude", "--issue", "7", "--split", "--verify", "cargo test"],
    ];
    let attendu = crate::conduite::seuil::Seuil { plafond: 60_000_000, reserve: 12_500_000 };
    for forme in formes {
        assert_eq!(seuil_lu(forme), None, "{forme:?}");
        for ordre in
            [["--ceiling", "60", "--review-reserve", "12.50"], ["--review-reserve", "12.5", "--ceiling", "60.00"]]
        {
            assert_eq!(seuil_lu(&[forme, &ordre].concat()), Some(attendu), "{forme:?} {ordre:?}");
        }
        let refus = |suite: &[&str]| {
            let refus = options(&args(&[forme, suite].concat())).unwrap_err();
            assert_eq!(refus.code, Code::CommandeMalFormee, "{forme:?} {suite:?} : {refus}");
            assert_eq!(refus.correction, correction_due("launch"), "{refus}");
            refus.preuve
        };
        // L'un sans l'autre, sans valeur, ou redit.
        let ensemble = "`launch`: --ceiling <dollars> and --review-reserve <dollars> go together, or neither";
        assert_eq!(refus(&["--ceiling", "60"]), ensemble);
        assert_eq!(refus(&["--review-reserve", "20"]), ensemble);
        assert_eq!(refus(&["--ceiling", "--review-reserve", "20"]), "flag without a value: --ceiling");
        assert_eq!(refus(&["--ceiling", "60", "--review-reserve"]), "flag without a value: --review-reserve");
        let redit = ["--ceiling", "60", "--review-reserve", "20", "--ceiling", "70"];
        assert_eq!(refus(&redit), "flag repeated: --ceiling");
        // Un montant est un nombre positif de dollars, deux décimales au plus, sans signe ni devise.
        for faux in
            ["0", "0.00", "-5", "+5", "1.234", "1.", ".5", "1,5", "$60", "1e2", "", "60 ", "99999999999999999999"]
        {
            for (nom, suite) in [
                ("--ceiling", ["--ceiling", faux, "--review-reserve", "20"]),
                ("--review-reserve", ["--ceiling", "60", "--review-reserve", faux]),
            ] {
                let attendu =
                    format!("{nom} wants a positive number of dollars, two decimals at most (12.50), not « {faux} »");
                assert_eq!(refus(&suite), attendu);
            }
        }
    }
    // Ils ne vont qu'avec `launch`.
    assert_eq!(
        code(&["rehearse", "claude", "--plan", "p", "--reference", "r", "--ceiling", "60"]),
        Code::CommandeMalFormee
    );
}

#[test]
fn options_issue_lues() {
    // `--issue <n>` remplace l'objectif : le profil est suivi des seuls drapeaux, dans l'ordre qu'on veut.
    let attendu = |observer: bool, pr: Option<&str>| {
        Ok(Commande::Lancer(Options {
            profil: "claude".into(),
            objectif: String::new(),
            n: 1,
            verifier: Some("cargo test".into()),
            depot: Some("d".into()),
            decouper: true,
            observer,
            pr: pr.map(String::from),
            issue: Some(42),
            seuil: None,
        }))
    };
    let seule = ["lancer", "claude", "--issue", "42", "--decouper", "--verifier", "cargo test", "--depot", "d"];
    assert_eq!(options(&args(&seule)), attendu(false, None));
    let tout = ["lancer", "claude", "--decouper", "--depot", "d", "--verifier", "cargo test", "--pr", "main"];
    let tout = [&tout[..], &["--observer", "--issue", "42"]].concat();
    assert_eq!(options(&args(&tout)), attendu(true, Some("main")));
    // Le plus grand entier positif passe.
    let max = u64::MAX.to_string();
    let grande = ["lancer", "claude", "--issue", &max, "--decouper", "--verifier", "x"];
    assert!(matches!(options(&args(&grande)), Ok(Commande::Lancer(Options { issue: Some(u64::MAX), .. }))));
}

#[test]
fn options_issue_refuse_ce_qui_ne_va_pas_avec_lui() {
    let cas = [
        // Sans `--decouper`.
        ("lancer claude --issue 3", "--issue goes only with --split"),
        ("lancer claude --issue 3 --verifier x", "--issue goes only with --split"),
        ("lancer claude --issue 3 --verifier x --pr main", "--pr goes only with"),
        // Avec un objectif, avant ou après.
        ("lancer claude obj --issue 3 --decouper --verifier x", "--issue replaces the objective"),
        ("lancer claude --issue 3 obj --decouper --verifier x", "unknown flag: « obj »"),
        // Un numéro nul, négatif, non entier, ou absent.
        ("lancer claude --issue 0 --decouper --verifier x", "a positive integer, not « 0 »"),
        ("lancer claude --issue -3 --decouper --verifier x", "a positive integer, not « -3 »"),
        ("lancer claude --issue 3.5 --decouper --verifier x", "a positive integer, not « 3.5 »"),
        ("lancer claude --issue douze --decouper --verifier x", "a positive integer, not « douze »"),
        ("lancer claude --issue 18446744073709551616 --decouper --verifier x", "a positive integer"),
        ("lancer claude --issue ? --decouper --verifier x", "a positive integer"),
        ("lancer claude --decouper --verifier x --issue", "flag without a value: --issue"),
        ("lancer claude --issue 3 --issue 4 --decouper --verifier x", "flag repeated: --issue"),
        // Il exclut `--n` et `--plan`, et demande `--verifier` comme `--decouper`.
        ("lancer claude --issue 3 --decouper --verifier x --n 1", "--split excludes --n"),
        ("lancer claude --issue 3 --plan p", "is not one of them"),
        ("lancer claude --issue 3 --decouper --plan p", "--split excludes --plan"),
        ("lancer claude --issue 3 --decouper", "--split requires --verify"),
        // Pas de profil.
        ("lancer --issue 3 --decouper --verifier x", "the profile is missing"),
        // Un drapeau n'est jamais la valeur d'un autre.
        ("lancer claude --verifier --issue --decouper", "flag without a value: --verify"),
    ];
    for (mots, vu) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("launch"), "{refus}");
    }
}

#[test]
fn options_decouper_refuse_ce_qui_ne_va_pas_avec_lui() {
    // Chaque faute de la ligne : le refus 1006, le mot que la preuve montre de ce qui a été vu, l'usage en correction.
    let cas = [
        // `--decouper` demande `--verifier`, la preuve de la vague, que seul l'humain donne.
        ("lancer claude obj --decouper", "--split requires --verify"),
        ("lancer claude obj --decouper --depot d", "--split requires --verify"),
        ("lancer claude obj --decouper --observer", "--split requires --verify"),
        // Il exclut `--n`, même à 1, et `--plan`, où qu'ils paraissent.
        ("lancer claude obj --decouper --verifier x --n 3", "--split excludes --n"),
        ("lancer claude obj --n 1 --verifier x --decouper", "--split excludes --n"),
        ("lancer claude obj --n 3 --decouper", "--split excludes --n"),
        ("lancer claude --plan p --decouper", "--split excludes --plan"),
        ("lancer claude obj --decouper --verifier x --plan p", "--split excludes --plan"),
        ("lancer claude --decouper --plan p --depot d --pr main", "--split excludes --plan"),
        // `--observer` ne va qu'avec lui.
        ("lancer claude obj --observer", "--dry-run goes only with --split"),
        ("lancer claude obj --verifier x --observer", "--dry-run goes only with --split"),
        ("lancer claude obj --observer --n 2", "--dry-run goes only with --split"),
        // Un drapeau sans valeur ne se dit qu'une fois.
        ("lancer claude obj --decouper --decouper --verifier x", "flag repeated: --split"),
        ("lancer claude obj --decouper --verifier x --observer --observer", "flag repeated: --dry-run"),
        // Un drapeau à la place du profil ou de l'objectif : il manque l'un ou l'autre.
        ("lancer claude --decouper --verifier x", "`launch`: the objective is missing"),
        ("lancer claude --observer --decouper --verifier x", "`launch`: the objective is missing"),
        ("lancer claude --pr main --decouper --verifier x", "`launch`: the objective is missing"),
        ("lancer --decouper obj --verifier x", "`launch`: the profile and the objective are missing"),
        ("lancer --observer --decouper", "`launch`: the profile and the objective are missing"),
        // `--pr` veut le nom d'une branche, comme avec `--plan`.
        ("lancer claude obj --decouper --verifier x --pr", "without a value: --pr"),
        ("lancer claude obj --decouper --verifier x --pr -x", "« -x »"),
        ("lancer claude obj --decouper --verifier x --pr a --pr b", "repeated: --pr"),
        ("lancer claude obj --decouper --verifier x --pr ?", "the branch of --pr"),
        // Un drapeau inconnu l'est avec `--decouper` aussi.
        ("lancer claude obj --decouper --verifier x --x 1", "unknown flag: « --x »"),
        // Un drapeau n'est jamais la valeur d'un autre.
        ("lancer claude obj --verifier --decouper --pr main", "flag without a value: --verify"),
    ];
    for (mots, vu) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due("launch"), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
    // Une preuve blanche est le refus 6014, comme sans `--decouper` : rejouée, elle réussirait toujours.
    for blanche in ["", " ", "\t"] {
        let refus = options(&args(&["lancer", "claude", "obj", "--decouper", "--verifier", blanche])).unwrap_err();
        assert_eq!(refus.code, Code::PreuveVide, "{blanche:?}");
        // Retirer `--verify` n'est un remède que sans `--split`, qui le demande.
        assert!(refus.correction.contains("Without --split, you can also drop --verify"), "{refus}");
    }
    // Le premier refus d'une lecture gauche à droite l'emporte sur ceux d'après la ligne entière.
    let refus = options(&args(&["lancer", "claude", "obj", "--decouper", "--verifier", " ", "--n", "2"])).unwrap_err();
    assert_eq!(refus.code, Code::PreuveVide);
    let refus = options(&args(&["lancer", "claude", "obj", "--x", "--decouper"])).unwrap_err();
    assert!(refus.preuve.contains("unknown flag: « --x »"), "{refus}");
    // Un objectif sur plusieurs lignes : l'en-tête du plan n'en tient qu'une, `--decouper` lu avant ou après
    // `--verifier`.
    for (objectif, vu) in [("a\nb", r#""a\nb""#), ("a\r\nb", r#""a\r\nb""#), ("a\rb", r#""a\rb""#)] {
        let avant = ["lancer", "claude", objectif, "--decouper", "--verifier", "x"];
        let apres = ["lancer", "claude", objectif, "--verifier", "x", "--decouper"];
        for mots in [avant, apres] {
            let refus = options(&args(&mots)).unwrap_err();
            assert_eq!(refus.code, Code::CommandeMalFormee, "{mots:?}");
            assert!(refus.preuve.contains("`launch`: --split wants a one-line objective"), "{refus}");
            assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
            assert_eq!(refus.correction, correction_due("launch"), "{refus}");
            assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
        }
    }
    // Sans `--decouper`, un objectif sur plusieurs lignes passe comme avant.
    assert!(options(&args(&["lancer", "claude", "a\nb", "--verifier", "x"])).is_ok());
}

#[test]
fn l_usage_donne_les_deux_formes_de_lancer() {
    // La forme de M3a, telle quelle (tests/contrat.rs la lit), et la forme de `--plan` à côté, avec ses deux
    // drapeaux facultatifs.
    let m3a = r#"lydite launch <profile> "<objective>" [--n N] [--verify "<command>"] [--repo <path>]"#;
    let plan = "lydite launch <profile> --plan <file> [--repo <path>] [--pr <branch>]";
    for forme in [m3a, plan, "lydite status"] {
        assert!(USAGE.contains(forme), "{forme}");
    }
}

#[test]
fn l_usage_dit_le_decoupage_et_les_commandes_de_m5() {
    // La forme du découpage, entière, avec `--dry-run`, `--repo` et `--pr` facultatifs, et les deux commandes que
    // d'autres pièces lisent.
    let decouper = concat!(
        r#"lydite launch <profile> "<objective>" --split --verify "<proof>" [--dry-run] [--repo <path>] "#,
        r#"[--pr <branch>]"#,
    );
    for forme in [decouper, "lydite plan [--split] <file>", "lydite remarks <file>"] {
        assert!(USAGE.contains(forme), "{forme}");
    }
}

#[test]
fn l_usage_est_en_anglais() {
    // L'humain lit l'usage dans l'aide et dans le refus d'une ligne mal écrite : il est en anglais. Les commandes et
    // leurs drapeaux restent ce qu'ils sont, et les mots qui nomment les arguments aussi.
    let francais =
        [" ou ", "<profil>", "<objectif>", "<fichier>", "<dossier>", "<chemin>", "<branche>", "<preuve>", "<commande>"];
    let anglais =
        [" or ", "<profile>", "<objective>", "<file>", "<folder>", "<path>", "<branch>", "<proof>", "<command>"];
    for (francais, anglais) in francais.iter().zip(anglais.iter()) {
        assert!(!USAGE.contains(francais), "l'usage dit encore {francais} : {USAGE}");
        assert!(USAGE.contains(anglais), "l'usage ne dit pas {anglais} : {USAGE}");
    }
}

#[test]
fn l_usage_ne_montre_aucun_mot_francais_de_la_table() {
    // Chaque mot français qui a un double anglais est absent de l'usage.
    let francais = ["lancer", "etat", "attendre", "accepter", "profil ", "remarques", "constats", "lecons"];
    let drapeaux = ["--verifier", "--depot", "--decouper", "--decoupe", "--observer"];
    for mot in francais.iter().chain(drapeaux.iter()) {
        assert!(!USAGE.contains(mot), "l'usage dit encore {mot} : {USAGE}");
    }
}

#[test]
fn chaque_mot_anglais_est_lu_comme_son_double_francais() {
    // Pour chaque paire de lignes, l'une en français, l'autre en anglais, puis des lignes qui mêlent les deux
    // langues : `options` rend la même valeur, ou le même code de refus, avec la même correction.
    let paires = [
        // Commandes sans drapeau.
        ("etat", "status"),
        ("attendre", "wait"),
        ("etat x", "status x"),
        ("attendre x y", "wait x y"),
        ("accepter veille", "accept veille"),
        ("accepter", "accept"),
        ("accepter a b", "accept a b"),
        ("accepter ?", "accept ?"),
        ("profil veille", "profile veille"),
        ("profil", "profile"),
        ("profil a b", "profile a b"),
        ("remarques r.txt", "remarks r.txt"),
        ("remarques", "remarks"),
        ("remarques -x", "remarks -x"),
        ("remarques p q", "remarks p q"),
        ("constats r.json", "findings r.json"),
        ("constats", "findings"),
        ("constats -x", "findings -x"),
        ("constats r --plan x --verifier y", "findings r --plan x --verify y"),
        ("constats r --verifier y --plan x", "findings r --verify y --plan x"),
        ("constats r --verifier y --verifier z", "findings r --verify y --verify z"),
        ("constats r --verifier y", "findings r --verify y"),
        ("constats r --verifier --plan x", "findings r --verify --plan x"),
        ("lecons depot", "lessons depot"),
        ("lecons", "lessons"),
        ("lecons -x", "lessons -x"),
        ("lecons p q", "lessons p q"),
        // `plan` : son seul drapeau.
        ("plan p.txt", "plan p.txt"),
        ("plan --decoupe p.txt", "plan --split p.txt"),
        ("plan --decoupe", "plan --split"),
        ("plan p --decoupe", "plan p --split"),
        ("plan --decoupe --decoupe p", "plan --split --split p"),
        // `launch` : chaque forme de l'usage.
        ("lancer claude obj", "launch claude obj"),
        ("lancer claude obj --n 3 --verifier cargo --depot d", "launch claude obj --n 3 --verify cargo --repo d"),
        ("lancer claude obj --verifier", "launch claude obj --verify"),
        ("lancer claude obj --verifier ?", "launch claude obj --verify ?"),
        ("lancer claude obj --verifier x --verifier y", "launch claude obj --verify x --verify y"),
        ("lancer claude obj --depot d --depot e", "launch claude obj --repo d --repo e"),
        ("lancer claude --verifier x", "launch claude --verify x"),
        ("lancer --depot d", "launch --repo d"),
        ("lancer claude --plan p --depot d --pr main", "launch claude --plan p --repo d --pr main"),
        ("lancer claude --depot d --plan p", "launch claude --repo d --plan p"),
        ("lancer claude --plan p --verifier x", "launch claude --plan p --verify x"),
        ("lancer claude --plan p --depot d --depot e", "launch claude --plan p --repo d --repo e"),
        ("lancer claude --plan p --depot", "launch claude --plan p --repo"),
        ("lancer claude --plan p --decouper", "launch claude --plan p --split"),
        ("lancer claude obj --decouper --verifier x", "launch claude obj --split --verify x"),
        ("lancer claude obj --decouper --verifier x --observer", "launch claude obj --split --verify x --dry-run"),
        ("lancer claude obj --decouper --verifier x --pr dev", "launch claude obj --split --verify x --pr dev"),
        ("lancer claude obj --decouper --verifier x --depot d", "launch claude obj --split --verify x --repo d"),
        ("lancer claude obj --decouper", "launch claude obj --split"),
        ("lancer claude obj --decouper --verifier x --n 2", "launch claude obj --split --verify x --n 2"),
        ("lancer claude obj --observer", "launch claude obj --dry-run"),
        ("lancer claude obj --decouper --decouper --verifier x", "launch claude obj --split --split --verify x"),
        (
            "lancer claude obj --decouper --verifier x --observer --observer",
            "launch claude obj --split --verify x --dry-run --dry-run",
        ),
        ("lancer claude obj --pr main", "launch claude obj --pr main"),
        ("lancer claude --issue 3 --decouper --verifier x", "launch claude --issue 3 --split --verify x"),
        ("lancer claude --issue 3 --verifier x", "launch claude --issue 3 --verify x"),
        ("lancer claude --issue 3 --decouper", "launch claude --issue 3 --split"),
        ("lancer claude obj --issue 3 --decouper --verifier x", "launch claude obj --issue 3 --split --verify x"),
        // Une valeur qui est le mot de l'autre langue est une valeur, ou un drapeau, comme chez l'autre.
        ("lancer claude obj --verifier --decouper --pr main", "launch claude obj --verify --split --pr main"),
        ("lancer claude obj --depot --n", "launch claude obj --repo --n"),
        // Des lignes qui mêlent les deux langues.
        ("lancer claude obj --verify cargo --depot d", "launch claude obj --verifier cargo --repo d"),
        ("lancer claude obj --split --verifier x --dry-run", "launch claude obj --decouper --verify x --observer"),
        ("lancer claude --plan p --repo d", "launch claude --plan p --depot d"),
        ("launch claude obj --decouper --verifier x --dry-run", "lancer claude obj --split --verify x --observer"),
        ("lancer claude obj --verify x --verifier y", "launch claude obj --verifier x --verify y"),
        ("lancer claude obj --repo d --depot e", "launch claude obj --depot d --repo e"),
        ("lancer claude obj --decouper --split --verify x", "launch claude obj --split --decouper --verify x"),
        ("lancer claude --plan p --repo d --depot e", "launch claude --plan p --depot d --repo e"),
        ("lancer claude obj --split --verify x --pr", "launch claude obj --decouper --verifier x --pr"),
    ];
    for (francais, anglais) in paires {
        let (f, a) = (options(&ligne(francais)), options(&ligne(anglais)));
        match (&f, &a) {
            (Ok(_), Ok(_)) => assert_eq!(f, a, "{francais} / {anglais}"),
            (Err(f), Err(a)) => {
                assert_eq!(f.code, a.code, "{francais} / {anglais}");
                assert_eq!(f.correction, a.correction, "{francais} / {anglais}");
            }
            _ => panic!("{francais} / {anglais} : {f:?} / {a:?}"),
        }
    }
    // Les lignes d'une paire ne se lisent pas toutes pareil : un refus et une valeur existent dans la table.
    assert!(options(&ligne("lancer claude obj --verifier x")).is_ok());
    assert!(options(&ligne("launch claude obj --split")).is_err());
}

#[test]
fn les_deux_formes_d_un_drapeau_sont_un_drapeau_redit() {
    // `--verify x --verifier y` : le refus 1006 d'un drapeau redit, dont la preuve nomme les deux mots vus.
    let cas = [
        ("launch claude obj --verify x --verifier y", "--verify", "--verifier"),
        ("launch claude obj --verifier x --verify y", "--verifier", "--verify"),
        ("launch claude obj --repo d --depot e", "--repo", "--depot"),
        ("launch claude obj --split --decouper --verify x", "--split", "--decouper"),
        ("launch claude obj --dry-run --observer", "--dry-run", "--observer"),
        ("launch claude --plan p --depot d --repo e", "--depot", "--repo"),
    ];
    for (mots, premier, second) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        let (premier, second) = (format!("« {premier} »"), format!("« {second} »"));
        assert!(refus.preuve.starts_with("flag repeated: --"), "{refus}");
        assert!(refus.preuve.contains(&premier) && refus.preuve.contains(&second), "{mots} : {refus}");
    }
    // Un même mot redit nomme le mot anglais, et lui seul, même s'il est tapé en français.
    for (mots, preuve) in [
        ("lancer claude obj --verifier x --verifier y", "flag repeated: --verify"),
        ("launch claude obj --verify x --verify y", "flag repeated: --verify"),
        ("lancer claude obj --decouper --decouper", "flag repeated: --split"),
    ] {
        assert_eq!(options(&ligne(mots)).unwrap_err().preuve, preuve, "{mots}");
    }
}

#[test]
fn la_casse_compte_pour_les_mots_anglais_comme_pour_les_francais() {
    for mot in ["Launch", "LAUNCH", "STATUS", "Status", "Wait", "Accept", "Profile", "Remarks", "Lessons", "Lancer"] {
        assert_eq!(code(&[mot]), Code::CommandeInconnue, "{mot}");
    }
    // Un drapeau en majuscules n'est pas un drapeau : il est inconnu, ou il est l'objectif manquant.
    let refus = options(&args(&["launch", "claude", "obj", "--Verify", "x"])).unwrap_err();
    assert!(refus.preuve.contains("unknown flag: « --Verify »"), "{refus}");
}

#[test]
fn les_preuves_nomment_le_mot_anglais_meme_tape_en_francais() {
    // Aucun mot français de la table ne paraît dans ce que Lydite écrit, à part ceux que l'humain a tapés et que la
    // preuve cite entre « ».
    let mots_francais = [
        "`lancer`",
        "`etat`",
        "`attendre`",
        "`accepter`",
        "`profil`",
        "`remarques`",
        "`constats`",
        "`lecons`",
        "--verifier",
        "--depot",
        "--decouper",
        "--decoupe",
        "--observer",
        "lydite lancer",
        "lydite etat",
    ];
    for ligne_ in [
        "lancer",
        "lancer claude",
        "lancer ? obj",
        "lancer claude obj --verifier",
        "lancer claude obj --depot",
        "lancer claude obj --decouper",
        "lancer claude obj --observer",
        "lancer claude obj --pr main",
        "lancer claude --issue 3",
        "lancer claude obj --decouper --verifier x --n 2",
        "lancer claude --plan p --decouper",
        "lancer claude --plan p --depot",
        "lancer claude --plan p --depot d --depot e",
        "lancer claude --plan",
        "etat x",
        "attendre x",
        "accepter",
        "accepter a b",
        "profil",
        "profil a b",
        "remarques",
        "remarques a b",
        "constats",
        "constats a b",
        "constats a --plan b",
        "constats a --verifier b --verifier c",
        "lecons",
        "lecons a b",
        "plan",
        "plan a b",
        "bonjour",
    ] {
        let refus = options(&ligne(ligne_)).unwrap_err();
        // Les mots tapés sont cités entre « » : on les retire avant de chercher un mot français.
        let sans_cites = refus
            .to_string()
            .split('«')
            .map(|reste| reste.split_once('»').map_or(reste, |(_, fin)| fin))
            .collect::<String>();
        for francais in mots_francais {
            assert!(!sans_cites.contains(francais), "{ligne_} : {francais} dans {refus}");
        }
    }
}

#[test]
fn les_preuves_de_mot_en_trop_sont_en_anglais() {
    for (mots, mot_anglais) in [("lecons p q", "<folder>"), ("remarques p q", "<file>"), ("plan p q", "<file>")] {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee, "{mots}");
        assert!(!refus.preuve.contains("<dossier>") && !refus.preuve.contains("<fichier>"), "{refus}");
        assert!(refus.preuve.contains(mot_anglais), "{refus}");
    }
}

#[test]
fn un_argument_non_utf8_est_refuse_sans_panique() {
    // Comme mot de commande, ce n'est pas une commande (1005) ; là où il faut un texte, la ligne est mal formée
    // (1006). Un drapeau qui n'est pas de l'UTF-8 est un drapeau inconnu.
    let cas = [
        ("?", Code::CommandeInconnue),
        ("lancer ? obj", Code::CommandeMalFormee),
        ("lancer claude ?", Code::CommandeMalFormee),
        ("lancer claude obj ?", Code::CommandeMalFormee),
        ("lancer claude obj --n ?", Code::CommandeMalFormee),
        ("lancer claude obj --verifier ?", Code::CommandeMalFormee),
        ("lancer claude obj --decouper ?", Code::CommandeMalFormee),
        ("lancer claude obj --decouper --verifier ?", Code::CommandeMalFormee),
        ("lancer claude obj --decouper --verifier x --pr ?", Code::CommandeMalFormee),
        ("etat ?", Code::CommandeMalFormee),
        ("accepter ?", Code::CommandeMalFormee),
        ("accepter claude ?", Code::CommandeMalFormee),
    ];
    for (mots, attendu) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, attendu, "{mots}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
}

#[test]
fn un_depot_non_utf8_est_garde() {
    // `--depot` est un chemin, pas un texte : il traverse sans perdre un octet.
    let depot = non_utf8();
    let complete = [args(&["lancer", "claude", "obj", "--depot"]), vec![depot.clone()]].concat();
    let Ok(Commande::Lancer(o)) = options(&complete) else { panic!("{complete:?}") };
    assert_eq!(o.depot, Some(PathBuf::from(depot)));
}

#[test]
fn chaque_refus_de_la_ligne_de_commande_enseigne() {
    // Chaque faute de la ligne : son code, et le mot que la preuve montre de ce qui a été vu.
    let (inconnue, mal_formee) = (Code::CommandeInconnue, Code::CommandeMalFormee);
    let cas = [
        ("bonjour", inconnue, "bonjour"),
        ("etat x", mal_formee, "x"),
        ("lancer", mal_formee, "the profile and the objective"),
        ("lancer claude", mal_formee, "the objective"),
        ("lancer ? obj", mal_formee, "the profile"),
        ("lancer claude obj --x 1", mal_formee, "--x"),
        ("lancer claude obj --n 1 --n 2", mal_formee, "repeated: --n"),
        ("lancer claude obj --n", mal_formee, "without a value: --n"),
        ("lancer claude obj --n 0", mal_formee, "« 0 »"),
        ("lancer claude obj --n deux", mal_formee, "« deux »"),
        ("lancer claude obj --verifier", mal_formee, "without a value: --verify"),
        ("lancer claude obj --depot", mal_formee, "without a value: --repo"),
        ("launch claude obj --verify", mal_formee, "without a value: --verify"),
        ("launch claude obj --repo", mal_formee, "without a value: --repo"),
        ("lancer claude --verifier x", mal_formee, "the objective is missing"),
        ("lancer --n 3 obj", mal_formee, "the profile and the objective are missing"),
        ("accepter", mal_formee, "the profile is missing"),
        ("accepter claude veille", mal_formee, "« veille » follows it"),
    ];
    for (mots, code, vu) in cas {
        let refus = options(&ligne(mots)).unwrap_err();
        assert_eq!(refus.code, code, "{mots}");
        assert!(refus.preuve.contains(vu), "la preuve dit ce qui a été vu ({vu}) : {refus}");
        assert_eq!(refus.correction, correction_due(mots.split(' ').next().unwrap()), "{refus}");
        assert_eq!(refus.to_string().lines().count(), 4, "{refus}");
    }
}

#[test]
fn n_va_de_1_a_la_borne_du_lecteur() {
    // La borne du contrat, écrite ici à la main : la changer change le contrat, et l'en-tête de fil.rs avec lui.
    const BORNE: usize = 10_000;
    // `--n` ne passe pas ce que le fil lit : Kraken n'écrit pas de vague que son lecteur refuserait.
    let ligne = |n: usize| options(&args(&["lancer", "claude", "obj", "--n", &n.to_string()]));
    assert!(matches!(ligne(BORNE), Ok(Commande::Lancer(Options { n: BORNE, .. }))));
    for hors in [BORNE + 1, usize::MAX] {
        let refus = ligne(hors).unwrap_err();
        assert_eq!(refus.code, Code::CommandeMalFormee);
        assert!(refus.preuve.contains(&format!("from 1 to 10000, not « {hors} »")), "{refus}");
    }
    // La vague de BORNE mains s'écrit, se relit sans écart, et se dit en une ligne par main, entre son objectif et ses
    // trois lignes de reçu (le coût, les jetons, l'effort).
    let dossier = env::temp_dir().join(format!("lydite-test-borne-{}", lot()));
    fs::create_dir_all(&dossier).unwrap();
    Fil::seance(&dossier, "humain").noter(&ouverture(V1, BORNE, "o")).unwrap();
    let Lecture { notes, ecarts } = crate::branchements::dossier::lire(&dossier).unwrap();
    assert!(ecarts.is_empty(), "{ecarts:?}");
    let evenements: Vec<Evenement> = notes.into_iter().map(|note| note.evenement).collect();
    assert_eq!(rendu(&etat(&evenements), MAINTENANT).lines().count(), 4 + BORNE);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn live_se_lit_seul_apres_status_et_nulle_part_ailleurs() {
    for mot in ["status", "etat"] {
        assert_eq!(options(&args(&[mot, "--live"])), Ok(Commande::Direct));
    }
    for (mots, attendu) in [
        (&["status", "--live", "--json"][..], "`status` takes only `--json` or `--live`, not both, and « --json »"),
        (&["status", "--json", "--live"], "`status` takes only `--json` or `--live`, not both, and « --live »"),
        (&["status", "--lives"], "`status` takes only `--json` or `--live`, not both, and « --lives »"),
        (&["wait", "--live"], "`wait` takes no argument but `--json`, and « --live »"),
        (&["wait", "--live", "x"], "`wait` takes no argument but `--json`, and « --live »"),
    ] {
        let refus = options(&args(mots)).unwrap_err();
        assert_eq!((refus.code, refus.preuve), (Code::CommandeMalFormee, format!("{attendu} follows it")), "{mots:?}");
    }
}

#[test]
fn stop_se_lit_sans_rien_derriere() {
    assert_eq!(options(&args(&["stop"])), Ok(Commande::Arreter));
    for mots in [&["stop", "--now"][..], &["stop", "claude"]] {
        let refus = options(&args(mots)).unwrap_err();
        let attendu = format!("`stop` takes no argument, and « {} » follows it", mots[1]);
        assert_eq!((refus.code, refus.preuve), (Code::CommandeMalFormee, attendu));
    }
}
