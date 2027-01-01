//! `lydite new`, joué sur le binaire lui-même : ce qu'il pose dans le dossier d'une personne, ce qu'il refuse, et ce
//! qu'il ne touche pas. Aucun essai ne sort du dossier temporaire du système.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Les fichiers posés avec une preuve, dans l'ordre des noms ; sans preuve, tous sauf le premier.
const EN: [&str; 6] =
    [".github/workflows/check.yml", "AGENTS.md", "CLAUDE.md", "DECISIONS.md", "STATE.md", "lydite.project"];
const FR: [&str; 6] =
    [".github/workflows/preuve.yml", "AGENTS.md", "CLAUDE.md", "DECISIONS.md", "ETAT.md", "lydite.project"];

const DEJA_LA: &str = "lydite : 6041 lancer.fichier_deja_la";

/// Un dossier neuf et vide, à ce test, dans le dossier temporaire du système.
fn neuf(nom: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lydite-nouveau-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Joue `lydite new <mots>` depuis `ici`. Le dossier d'état et le dossier personnel vont à un chemin sous `ici` qui
/// n'existe pas : la commande qui le créerait s'y verrait.
fn poser(ici: &Path, mots: &[&str]) -> Output {
    let absent = ici.join("absent");
    let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
    commande.current_dir(ici).arg("new").args(mots);
    for nom in ["LYDITE_DOSSIER", "USERPROFILE", "HOME", "XDG_STATE_HOME", "XDG_CONFIG_HOME", "CLAUDE_CONFIG_DIR"] {
        commande.env(nom, &absent);
    }
    let sortie = commande.output().unwrap();
    assert!(!absent.exists(), "{mots:?} : la commande a créé {}", absent.display());
    sortie
}

fn texte(octets: &[u8]) -> String {
    String::from_utf8(octets.to_vec()).unwrap()
}

/// Chaque fichier sous `dossier`, son chemin écrit avec `/`, et ses octets.
fn arbre(dossier: &Path) -> BTreeMap<String, Vec<u8>> {
    fn lire(racine: &Path, dossier: &Path, trouves: &mut BTreeMap<String, Vec<u8>>) {
        for entree in fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                lire(racine, &chemin, trouves);
            } else {
                let nom = chemin.strip_prefix(racine).unwrap().display().to_string().replace('\\', "/");
                trouves.insert(nom, fs::read(&chemin).unwrap());
            }
        }
    }
    let mut trouves = BTreeMap::new();
    lire(dossier, dossier, &mut trouves);
    trouves
}

/// Les noms d'un relevé, dans l'ordre.
fn noms(vus: &BTreeMap<String, Vec<u8>>) -> Vec<&str> {
    vus.keys().map(String::as_str).collect()
}

/// Écrit un fichier de la personne sous `dossier`, à un chemin écrit avec `/`.
fn ecrire(dossier: &Path, nom: &str, contenu: &str) {
    let chemin = dossier.join(nom);
    fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    fs::write(chemin, contenu).unwrap();
}

/// Un refus : le code 2, rien sur stdout, quatre lignes dont la première est donnée. Rend le texte de stderr.
fn refus(sortie: &Output, premiere: &str) -> String {
    let erreur = texte(&sortie.stderr);
    assert_eq!(sortie.status.code(), Some(2), "{erreur}");
    assert!(sortie.stdout.is_empty(), "un refus n'écrit rien sur stdout : {}", texte(&sortie.stdout));
    assert_eq!((erreur.lines().next(), erreur.lines().count()), (Some(premiere), 4), "{erreur}");
    erreur
}

/// Une pose réussie : le code 0, rien sur stderr. Rend le texte de stdout.
fn pose(sortie: &Output) -> String {
    assert_eq!(sortie.status.code(), Some(0), "{}", texte(&sortie.stderr));
    assert!(sortie.stderr.is_empty(), "{}", texte(&sortie.stderr));
    texte(&sortie.stdout)
}

/// Les chiffres des points que la commande laisse à la personne, dans l'ordre : `12`, ou `1234567` pour du code.
fn points(dit: &str) -> String {
    dit.lines().filter(|ligne| ligne.get(1..3) == Some(". ")).map(|ligne| &ligne[..1]).collect()
}

/// Ce que la personne doit apprendre de la commande : ses clés, avec le trou de ce qui les garde, dit à tous ; puis,
/// pour du code seulement, la branche principale, où GitHub lit la vérification, et ses limites, qui se perdent en
/// route.
fn gestes(langue: &str) -> [&'static str; 4] {
    match langue {
        "en" => [
            "a script it runs, or a search, can still read them",
            "protect the main branch",
            "for GitHub, at the root of a repository: ",
            "With --split, nothing checks that your limits reach them",
        ],
        _ => [
            "un script qu'il lance, ou une recherche, peut les lire quand même",
            "protège la branche main",
            "pour GitHub, à la racine d'un dépôt : ",
            "Avec --split, rien ne vérifie que tes limites leur arrivent",
        ],
    }
}

#[test]
fn un_dossier_neuf_recoit_les_cinq_fichiers_du_kit_et_rien_d_autre() {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("kit");
    let cas = [(&["herbier"][..], "en", EN), (&["herbier", "--lang", "fr"], "fr", FR)];
    for (rang, (mots, langue, attendus)) in cas.into_iter().enumerate() {
        let ici = neuf(&format!("cinq-{rang}"));
        let dit = pose(&poser(&ici, mots));
        // Rien hors du dossier : `herbier` est seul dans le dossier d'où la commande part.
        assert_eq!(fs::read_dir(&ici).unwrap().count(), 1, "{mots:?}");
        let vus = arbre(&ici.join("herbier"));
        assert_eq!(noms(&vus), attendus[1..], "{mots:?}");
        for (nom, octets) in &vus {
            // Le texte même du kit, aux fins de ligne `\n` partout, sur une copie du dépôt faite sous Windows aussi.
            let du_kit = match nom.as_str() {
                "CLAUDE.md" => b"@AGENTS.md\n".to_vec(),
                // La fiche seule change en se posant : elle porte le nom du dossier.
                "lydite.project" => {
                    let fiche = texte(&lu(&kit.join(langue).join(nom)));
                    let nom = fiche.lines().find(|ligne| ligne.starts_with("# nom = ")).unwrap();
                    fiche.replace(nom, "nom = herbier").into_bytes()
                }
                _ => lu(&kit.join(langue).join(nom)),
            };
            assert_eq!(octets, &du_kit, "{langue}/{nom}");
            assert!(!octets.contains(&b'\r'), "{langue}/{nom} porte un retour chariot");
            assert!(dit.contains(nom.as_str()), "la commande nomme {nom} : {dit}");
        }
        let [cles, pour_du_code @ ..] = gestes(langue);
        assert!(dit.contains(cles) && !pour_du_code.iter().any(|geste| dit.contains(geste)), "{dit}");
        assert_eq!(points(&dit), "12", "{dit}");
        // Le guide que la commande nomme est une page de ce dépôt.
        let (_, guide) = dit.split_once("https://github.com/aoricloud/lydite/blob/main/").expect("l'adresse du guide");
        assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join(guide.trim_end()).is_file(), "{guide}");
        // Une seconde fois : tout est là, tout est nommé, et rien ne change.
        let erreur = refus(&poser(&ici, mots), DEJA_LA);
        assert!(attendus[1..].iter().all(|nom| erreur.contains(nom)), "{erreur}");
        assert_eq!(arbre(&ici.join("herbier")), vus);
        let _ = fs::remove_dir_all(&ici);
    }
}

/// Le corps d'une section `## <titre>` d'une page posée : ses lignes, jusqu'au titre suivant.
fn section<'a>(page: &'a str, titre: &str) -> &'a str {
    let (_, apres) = page.split_once(&format!("\n## {titre}\n")).unwrap_or_else(|| panic!("« {titre} » : {page}"));
    apres.split_once("\n## ").map_or(apres, |(corps, _)| corps)
}

/// La forme fixe d'une question qui attend la personne, au mot près : une page se relit champ par champ.
const FORME_EN: &str = "
*Held by `<name of the session or of the person>` (declared), reread on <date> at <time> UTC.*

**Q1. <The question, in one sentence?>**
- What it blocks: <one line>
- My advice: <one line>
- Where to answer: <the window of the session, or what to do>
";
const FORME_FR: &str = "
*Tenu par `<nom de la session ou de la personne>` (déclaré), relu le <date> à <heure> UTC.*

**Q1. <La question, en une phrase ?>**
- Ce qu'elle bloque : <une ligne>
- Mon conseil : <une ligne>
- Où répondre : <la fenêtre de la session, ou le geste à faire>
";

#[test]
fn la_page_d_etat_posee_porte_la_forme_d_une_question_et_sa_section_en_tete() {
    let cas = [
        ("en", EN[4], "Waiting for the person", "The form of a question", FORME_EN, "Nothing is waiting for you here."),
        ("fr", FR[4], "Ce qui attend la personne", "La forme d'une question", FORME_FR, "Rien ne t'attend ici."),
    ];
    for (langue, page, attente, forme, attendue, rien) in cas {
        let ici = neuf(&format!("question-{langue}"));
        pose(&poser(&ici, &[".", "--lang", langue]));
        let page = texte(&arbre(&ici)[page]);
        let premier = page.lines().find_map(|ligne| ligne.strip_prefix("## "));
        assert_eq!(premier, Some(attente), "la personne lit d'abord ce qui l'attend : {page}");
        // Une page neuve ne pose aucune question : sa section n'a qu'un crochet, et le modèle vit plus bas.
        let vide = section(&page, attente);
        assert!(vide.starts_with('[') && vide.trim_end().ends_with(']') && vide.lines().count() == 1, "{vide}");
        let regles = section(&page, forme);
        assert_eq!(regles.split("```").nth(1), Some(attendue), "{regles}");
        assert!(regles.contains(&format!("`**{rien}**`")), "{regles}");
        // Le crochet mène à la forme, et la forme dit de rester et comment servir.
        let mots = match langue {
            "en" => ["bottom of this page", "Keep this part", "Only one open question", "A settled question leaves"],
            _ => {
                ["en bas de la page", "Garde cette partie-ci", "Une seule question ouverte", "Une question réglée sort"]
            }
        };
        assert!(vide.contains(mots[0]) && mots[1..].iter().all(|mot| regles.contains(mot)), "{page}");
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn les_consignes_posees_decrivent_ce_que_le_projet_demande_sans_rien_borner() {
    let cas = [
        (
            "en",
            "What this project needs",
            "it allows nothing and limits nothing",
            ["Programs: ", "Preparation: ", "Sites: "],
        ),
        (
            "fr",
            "Ce que ce projet demande",
            "elle n'autorise rien et ne borne rien",
            ["Les programmes : ", "La préparation : ", "Les sites : "],
        ),
    ];
    for (langue, titre, reserve, champs) in cas {
        let ici = neuf(&format!("besoins-{langue}"));
        pose(&poser(&ici, &[".", "--lang", langue]));
        let consignes = texte(&arbre(&ici)["AGENTS.md"]);
        let besoins = section(&consignes, titre);
        assert!(besoins.contains(reserve), "{besoins}");
        let lignes: Vec<&str> = besoins.lines().filter_map(|ligne| ligne.strip_prefix("- ")).collect();
        assert_eq!(lignes.len(), champs.len(), "{besoins}");
        for (ligne, champ) in lignes.iter().zip(champs) {
            assert!(ligne.strip_prefix(champ).is_some_and(|reste| reste.starts_with('[')), "{champ} : {besoins}");
        }
        let _ = fs::remove_dir_all(&ici);
    }
}

/// La ligne des marches à suivre des consignes posées, sur une seule ligne : elle court jusqu'au tiret suivant.
fn marche_a_suivre(consignes: &str, langue: &str) -> String {
    let debut =
        if langue == "en" { "- A procedure that is used again: " } else { "- Une marche à suivre qui ressert : " };
    let (_, apres) = consignes.split_once(debut).unwrap_or_else(|| panic!("« {debut} » : {consignes}"));
    let ligne = apres.split_once("\n- ").map_or(apres, |(ligne, _)| ligne);
    ligne.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn les_consignes_posees_rangent_une_marche_a_suivre_dans_le_format_commun() {
    for (langue, lieu) in [("en", "`.agents/skills/<name>/SKILL.md`"), ("fr", "`.agents/skills/<nom>/SKILL.md`")] {
        let ici = neuf(&format!("marche-{langue}"));
        pose(&poser(&ici, &[".", "--lang", langue]));
        let poses = arbre(&ici);
        let consignes = texte(&poses["AGENTS.md"]);
        let ligne = marche_a_suivre(&consignes, langue);
        // Un seul lieu : des mots entre accents graves, un seul nomme un dossier.
        let lieux: Vec<&str> = ligne.split('`').skip(1).step_by(2).filter(|dit| dit.contains('/')).collect();
        assert_eq!(lieux, [lieu.trim_matches('`')], "{ligne}");
        // Plus aucune page posée n'envoie au dossier maison, ni à un second lieu qui dériverait du premier.
        for (nom, octets) in &poses {
            let page = texte(octets).replace(".agents/skills/", "");
            for ancien in ["skills/", "savoir-faire", ".claude"] {
                assert!(!page.contains(ancien), "{langue}/{nom} nomme {ancien}");
            }
        }
        let _ = fs::remove_dir_all(&ici);
    }
}

/// Les mots de cette ligne qui font un fichier juste, tels quels : où vont ses quatre lignes, les signes qui cassent
/// l'en-tête, et ce qu'aucun titre ne dit. Sans les premiers ou les derniers, il peut refuser la vague (6031).
fn mots_d_une_marche(langue: &str) -> [&'static str; 3] {
    match langue {
        "en" => [
            "The file, in UTF-8, starts with four lines: `---`, `name: <name>`, `description: \"<",
            ">\"`, `---`; in the description, no other `\"` and no `\\`.",
            "No line that starts with `#`, even indented, may say \"What happened\", \"How it is checked\" or \
             \"Falls when\", in capitals or not:",
        ],
        _ => [
            "Le fichier, en UTF-8, commence par quatre lignes : `---`, `name: <nom>`, `description: \"<",
            ">\"`, `---` ; dans la description, aucun autre `\"` et aucun `\\`.",
            "Aucune ligne qui commence par `#`, même en retrait, ne doit dire « What happened », « How it is checked » \
             ou « Falls when », en majuscules ou non :",
        ],
    }
}

#[test]
fn une_marche_a_suivre_ecrite_comme_les_consignes_le_disent_n_est_pas_prise_pour_une_lecon() {
    for (langue, trou, titres) in [
        ("en", "<name>", ["When", "How", "Sign of success"]),
        ("fr", "<nom>", ["Quand", "Comment", "Signe de réussite"]),
    ] {
        let ici = neuf(&format!("ordinaire-{langue}"));
        pose(&poser(&ici, &[".", "--lang", langue]));
        let ligne = marche_a_suivre(&texte(&arbre(&ici)["AGENTS.md"]), langue);
        for mots in mots_d_une_marche(langue) {
            assert!(ligne.contains(mots), "« {mots} » : {ligne}");
        }
        // Ce que la ligne met entre accents graves : le chemin, puis les quatre lignes de l'en-tête, dans leur ordre.
        let dits: Vec<&str> = ligne.split('`').skip(1).step_by(2).collect();
        let (chemin, entete) = (dits[0], &dits[1..5]);
        assert_eq!([entete[0], entete[1], entete[3]], ["---", &format!("name: {trou}"), "---"], "{ligne}");
        // La description est entre guillemets, qu'un deux-points n'y casse pas l'en-tête.
        assert!(entete[2].starts_with("description: \"<") && entete[2].ends_with(">\""), "{ligne}");
        let lessons = |titres: [&str; 3]| {
            let corps: String = titres.iter().map(|titre| format!("\n## {titre}\nUn pas.\n")).collect();
            let ecrit = format!("{}\n{corps}", entete.join("\n"));
            ecrire(&ici, &chemin.replace(trou, "des"), &ecrit.replace(trou, "des"));
            Command::new(env!("CARGO_BIN_EXE_lydite")).arg("lessons").arg(&ici).output().unwrap()
        };
        // Ni refusé, ni donné : nommé, comme tout savoir-faire ordinaire.
        let sortie = lessons(titres);
        assert_eq!(sortie.status.code(), Some(0), "{}", texte(&sortie.stderr));
        let dite = "Skills of .agents/skills that are not lessons, which Lydite gives to no hand: des.\n";
        assert_eq!(texte(&sortie.stderr), dite);
        // Chaque titre que la ligne interdit ferait du même fichier une leçon, donc un refus ; elle ne le demande pas
        // ailleurs.
        for interdit in ["What happened", "How it is checked", "Falls when"] {
            refus(&lessons([titres[0], titres[1], interdit]), "lydite : 6031 lancer.lecon_mal_formee");
            refus(&lessons([titres[0], titres[1], &interdit.to_uppercase()]), "lydite : 6031 lancer.lecon_mal_formee");
            assert_eq!(ligne.to_lowercase().matches(&interdit.to_lowercase()).count(), 1, "{ligne}");
        }
        let _ = fs::remove_dir_all(&ici);
    }
}

/// Les lignes `clé = valeur` d'une fiche bien formée, sans ses commentaires.
fn fiche(texte: &str) -> BTreeMap<&str, &str> {
    let lignes = texte.lines().map(str::trim).filter(|ligne| !ligne.is_empty() && !ligne.starts_with('#'));
    lignes.map(|ligne| ligne.split_once('=').expect(ligne)).map(|(cle, valeur)| (cle.trim(), valeur.trim())).collect()
}

/// Les six clés de la fiche, dans l'ordre du kit.
const CLES: [&str; 6] = ["nom", "depot", "etat", "preuve", "profil", "machine"];

#[test]
fn la_fiche_porte_le_nom_du_dossier_et_la_preuve_des_consignes() {
    // Une preuve qui porte ce qu'un lecteur pourrait couper : `=`, `#`, des guillemets et des crochets.
    let preuve = r#"[ -f a ] && A=1 test "$(printf 'a#b')" != "" # fini"#;
    for (langue, attendus) in [("en", EN), ("fr", FR)] {
        let ici = neuf(&format!("fiche-{langue}"));
        pose(&poser(&ici, &["mon herbier", "--lang", langue, "--verify", preuve]));
        let vus = arbre(&ici.join("mon herbier"));
        let (posee, consignes) = (texte(&vus["lydite.project"]), texte(&vus["AGENTS.md"]));
        let attendue = [("nom", "mon herbier"), ("depot", "."), ("etat", attendus[4]), ("preuve", preuve)];
        assert_eq!(fiche(&posee), BTreeMap::from(attendue));
        // La même preuve, à l'octet, dans les consignes.
        assert!(consignes.contains(&format!(": `{}`\n", fiche(&posee)["preuve"])), "{consignes}");
        // Ce que la commande ne sait pas se tait : la clé reste en commentaire, à remplir.
        for cle in ["profil", "machine"] {
            assert!(posee.lines().any(|ligne| ligne.starts_with(&format!("# {cle} = ["))), "{posee}");
        }
        // Sans preuve, elle se tait aussi ; et `.` a le nom du dossier où il mène.
        let sans = ici.join("sans-preuve");
        fs::create_dir(&sans).unwrap();
        pose(&poser(&sans, &[".", "--lang", langue]));
        let posee = texte(&arbre(&sans)["lydite.project"]);
        assert_eq!(fiche(&posee), BTreeMap::from([("nom", "sans-preuve"), ("depot", "."), ("etat", attendus[4])]));
        assert!(posee.lines().any(|ligne| ligne.starts_with("# preuve = [")), "{posee}");
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn la_page_du_contrat_dit_les_cles_de_la_fiche_et_aucune_autre() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let page = texte(&lu(&racine.join("docs/project-card.md"))).replace('\r', "");
    let table = page.lines().filter_map(|ligne| ligne.strip_prefix("| `")?.split_once('`'));
    assert_eq!(table.map(|(cle, _)| cle).collect::<Vec<_>>(), CLES);
    let exemple = page.split("```").nth(1).and_then(|bloc| bloc.strip_prefix("text\n")).expect("l'exemple");
    let cles = exemple.lines().filter_map(|ligne| ligne.split_once(" = "));
    assert_eq!(cles.map(|(cle, _)| cle).collect::<Vec<_>>(), CLES);
    for langue in ["en", "fr"] {
        let kit = texte(&lu(&racine.join("kit").join(langue).join("lydite.project")));
        // Une clé, dite ou en commentaire : un seul mot devant ` = `, ce qu'aucune phrase du kit n'a.
        let cles = kit.lines().filter_map(|ligne| ligne.trim_start_matches("# ").split_once(" = "));
        let cles: Vec<&str> = cles.map(|(cle, _)| cle).filter(|cle| !cle.contains(' ')).collect();
        assert_eq!(cles, CLES, "{langue}");
        assert!(kit.contains("https://github.com/aoricloud/lydite/blob/main/docs/project-card.md\n"), "{kit}");
    }
}

fn lu(chemin: &Path) -> Vec<u8> {
    fs::read(chemin).unwrap_or_else(|e| panic!("{} : {e}", chemin.display()))
}

#[test]
fn une_preuve_s_ecrit_pareil_dans_les_consignes_et_dans_la_verification_de_github() {
    let preuve = r#"test "$(printf 'a#b')" != "" && [ 1 -lt 2 ]"#;
    for (langue, attendus, dite) in [("en", EN, "The check: "), ("fr", FR, "La preuve : ")] {
        let ici = neuf(&format!("preuve-{langue}"));
        let dit = pose(&poser(&ici, &["herbier", "--verify", preuve, "--lang", langue]));
        let vus = arbre(&ici.join("herbier"));
        assert_eq!(noms(&vus), attendus);
        let consignes = texte(&vus["AGENTS.md"]);
        assert!(consignes.contains(&format!(": `{preuve}`\n")), "{consignes}");
        let verification = texte(&vus[attendus[0]]);
        assert!(verification.ends_with(&format!("\n        run: |\n          {preuve}\n")), "{verification}");
        // Elle est redite telle que reçue : une coquille peut en ôter les guillemets en route.
        assert!(dit.contains(&format!("{dite}{preuve}\n")), "{dit}");
        assert!(gestes(langue).iter().all(|geste| dit.contains(geste)), "{dit}");
        assert_eq!(points(&dit), "1234567", "{dit}");
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn un_seul_fichier_deja_la_arrete_tout_et_reste_intact() {
    for (langue, attendus, autre) in [("en", EN, FR), ("fr", FR, EN)] {
        // Chacun des six, puis la vérification et la page d'état de l'autre langue : à côté, elles feraient doublon.
        for (rang, nom) in attendus.iter().chain([&autre[0], &autre[4]]).enumerate() {
            let ici = neuf(&format!("la-{langue}-{rang}"));
            ecrire(&ici.join("herbier"), nom, "à moi\r\n");
            let avant = arbre(&ici);
            let erreur = refus(&poser(&ici, &["herbier", "--lang", langue, "--verify", "cargo test"]), DEJA_LA);
            assert!(erreur.contains(&format!("already in herbier: {nom}\n")), "{erreur}");
            // Le premier conseil garde le fichier : il peut porter les mots de la personne.
            assert!(erreur.contains("fix: Nothing was written. To keep these files"), "{erreur}");
            assert_eq!(arbre(&ici), avant, "{langue} {nom}");
            let _ = fs::remove_dir_all(&ici);
        }
    }
}

#[test]
fn keep_laisse_ce_qui_est_la_et_ne_pose_que_ce_qui_manque() {
    let ici = neuf("keep");
    ecrire(&ici, "AGENTS.md", "Mes consignes.\r\n");
    ecrire(&ici, "ETAT.md", "Mon état.\n");
    ecrire(&ici, "src/main.rs", "fn main() {}\n");
    let dit = pose(&poser(&ici, &[".", "--keep", "--verify", "cargo test"]));
    let vus = arbre(&ici);
    // Pas de `STATE.md` à côté d'`ETAT.md` : un projet a une page d'état.
    let attendus = [EN[0], "AGENTS.md", "CLAUDE.md", "DECISIONS.md", "ETAT.md", "lydite.project", "src/main.rs"];
    assert_eq!(noms(&vus), attendus);
    // Un projet monté avant la fiche la reçoit ainsi, et elle nomme sa page d'état.
    assert_eq!(fiche(&texte(&vus["lydite.project"]))["etat"], "ETAT.md");
    assert_eq!(vus["AGENTS.md"], b"Mes consignes.\r\n");
    assert_eq!(vus["ETAT.md"], "Mon état.\n".as_bytes());
    let mots: Vec<&str> = dit.lines().take(6).filter_map(|ligne| ligne.split_whitespace().next()).collect();
    assert_eq!(mots, ["kept", "written", "kept", "written", "written", "written"], "{dit}");
    // La ligne à mettre dans l'AGENTS.md gardé nomme la page d'état telle qu'elle est.
    assert!(dit.contains("read `ETAT.md` and `DECISIONS.md`") && !dit.contains("STATE.md"), "{dit}");
    let _ = fs::remove_dir_all(&ici);
}

#[test]
fn un_agents_md_neuf_nomme_la_page_d_etat_gardee_meme_dans_l_autre_langue() {
    for (langue, gardee, absente) in [("en", "ETAT.md", "STATE.md"), ("fr", "STATE.md", "ETAT.md")] {
        let ici = neuf(&format!("autre-page-{langue}"));
        ecrire(&ici, gardee, "à moi\n");
        let dit = pose(&poser(&ici, &[".", "--keep", "--lang", langue, "--verify", "cargo test"]));
        let consignes = texte(&arbre(&ici)["AGENTS.md"]);
        assert!(consignes.contains(&format!("`{gardee}`")) && !consignes.contains(absente), "{consignes}");
        assert!(!dit.contains(absente), "{dit}");
        // Une preuve qui nomme l'autre page reste telle quelle : seul le texte du kit change de nom.
        let ici_aussi = neuf(&format!("autre-preuve-{langue}"));
        ecrire(&ici_aussi, gardee, "à moi\n");
        let preuve = format!("git grep -q x -- {absente}");
        pose(&poser(&ici_aussi, &[".", "--keep", "--lang", langue, "--verify", &preuve]));
        let posee = texte(&arbre(&ici_aussi)["lydite.project"]);
        assert_eq!((fiche(&posee)["etat"], fiche(&posee)["preuve"]), (gardee, preuve.as_str()));
        let _ = fs::remove_dir_all(&ici_aussi);
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn keep_dit_ce_qui_manque_a_chaque_fichier_garde_et_rien_de_plus() {
    let titres = [
        "What was kept has not changed. Add this, or replace the older line, unless it says the same in other words:",
        "Ce qui est gardé n'a pas changé. Ajoute ceci, ou remplace l'ancienne ligne, sauf si c'est dit autrement :",
    ];
    let cas = [
        (
            ("en", EN, titres[0]),
            "- in AGENTS.md, the check: ",
            "- in .github/workflows/check.yml, the check: ",
            "- in lydite.project, this line: preuve = ",
        ),
        (
            ("fr", FR, titres[1]),
            "- dans AGENTS.md, la preuve : ",
            "- dans .github/workflows/preuve.yml, la preuve : ",
            "- dans lydite.project, cette ligne : preuve = ",
        ),
    ];
    for ((langue, attendus, titre), consignes, verification, inscrite) in cas {
        // Ce que la commande dit d'ajouter : les lignes entre ce titre et la suivante, vide.
        let manque = |dit: &str| -> Vec<String> {
            let apres = dit.lines().skip_while(|ligne| *ligne != titre).skip(1);
            apres.take_while(|ligne| !ligne.is_empty()).map(str::to_string).collect()
        };
        let ici = neuf(&format!("manque-{langue}"));
        assert!(manque(&pose(&poser(&ici, &[".", "--lang", langue]))).is_empty());
        // Le kit d'abord, la preuve plus tard : elle seule manque à AGENTS.md et à la fiche, dont le crochet est resté.
        let garder = |preuve| manque(&pose(&poser(&ici, &[".", "--lang", langue, "--keep", "--verify", preuve])));
        let (longue, courte) = ("npm ci && npm test", "npm test");
        assert_eq!(garder(longue), [format!("{consignes}{longue}"), format!("{inscrite}{longue}")]);
        // La ligne dite, mise dans la fiche avec d'autres blancs, y est reconnue.
        ecrire(&ici, "lydite.project", &format!("nom = x\r\n  preuve={longue} \r\n"));
        assert_eq!(garder(longue), [format!("{consignes}{longue}")]);
        // Une marque d'ordre des octets en tête n'y change rien, ni une ligne sans valeur. Une ligne en commentaire ne
        // dit pas la preuve, et deux lignes non plus : un lecteur n'en prendrait aucune.
        for juste in [format!("\u{feff}preuve = {longue}\n"), format!("preuve =\npreuve = {longue}\n")] {
            ecrire(&ici, "lydite.project", &juste);
            assert_eq!(garder(longue), [format!("{consignes}{longue}")], "{juste}");
        }
        for fausse in [format!("# preuve = {longue}\n"), format!("preuve = {courte}\npreuve = {longue}\n")] {
            ecrire(&ici, "lydite.project", &fausse);
            assert_eq!(garder(longue), [format!("{consignes}{longue}"), format!("{inscrite}{longue}")], "{fausse}");
        }
        ecrire(&ici, "lydite.project", &format!("preuve = {longue}\n"));
        // Tout est gardé, et c'est une autre preuve, même contenue dans la première : aucun des trois ne la porte.
        let trois = [&consignes, &verification, &inscrite].map(|debut| format!("{debut}{courte}"));
        assert_eq!(garder(courte), trois);
        // Des consignes de la personne, qui portent la preuve et ne mènent à rien.
        let miennes = format!("Mes consignes, puis `{longue}`.\n");
        ecrire(&ici, "AGENTS.md", &miennes);
        ecrire(&ici, "CLAUDE.md", "Mes règles.\n");
        let dit = garder(longue);
        assert_eq!(dit.len(), 2, "{dit:?}");
        assert!(dit[0].contains("CLAUDE.md") && dit[0].ends_with(": @AGENTS.md"), "{dit:?}");
        assert!(dit[1].contains("AGENTS.md") && dit[1].contains(&format!("`{}` ", attendus[4])), "{dit:?}");
        // Un renvoi écrit autrement suffit, et un CLAUDE.md lié à AGENTS.md, ou son double, aussi.
        for renvoi in ["Mes règles, et @./AGENTS.md\n", miennes.as_str()] {
            ecrire(&ici, "CLAUDE.md", renvoi);
            assert_eq!(garder(longue), dit[1..], "{renvoi}");
        }
        // La preuve au bout d'une ligne, après deux-points, se reconnaît dans les deux fichiers. Un renvoi à la page
        // d'état seule ne mène pas aux décisions.
        ecrire(&ici, "CLAUDE.md", "@AGENTS.md\n");
        ecrire(&ici, attendus[0], &format!("      - run: {longue}\n"));
        let etat = attendus[4];
        for (pages, reste) in [(etat.to_string(), &dit[1..]), (format!("{etat} et DECISIONS.md"), &[][..])] {
            ecrire(&ici, "AGENTS.md", &format!("Lis {pages}.\r\nLa preuve : {longue}\r\n"));
            assert_eq!(garder(longue), reste, "{pages}");
            // La plus courte finit la même ligne, mais pas juste après les deux-points : c'est une autre preuve.
            assert_eq!(garder(courte).len(), reste.len() + 3, "{pages}");
        }
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn la_commande_conseillee_sans_preuve_ajoute_la_verification_plus_tard() {
    for (langue, attendus) in [("en", EN), ("fr", FR)] {
        let ici = neuf(&format!("plus-tard-{langue}"));
        let dit = pose(&poser(&ici, &[".", "--lang", langue]));
        let avant = arbre(&ici);
        // La ligne à recopier, telle que la commande la dit, une vraie preuve à la place de l'exemple.
        let conseil = dit.lines().find_map(|ligne| ligne.strip_prefix("lydite new ")).unwrap();
        let (debut, _) = conseil.split_once(" \"<").unwrap();
        let mots: Vec<&str> = debut.split(' ').chain(["cargo test"]).collect();
        pose(&poser(&ici, &mots));
        let mut apres = arbre(&ici);
        assert!(apres.remove(attendus[0]).is_some(), "{mots:?} n'a pas posé {}", attendus[0]);
        assert_eq!(apres, avant, "{mots:?}");
        let _ = fs::remove_dir_all(&ici);
    }
}

#[test]
fn un_dossier_qui_ne_s_ecrit_pas_est_le_refus_6006_et_rien_n_est_pose() {
    let ici = neuf("impossible");
    ecrire(&ici, "fichier", "à moi\n");
    ecrire(&ici, "projet/.github", "à moi\n");
    let avant = arbre(&ici);
    for (dossier, nomme) in [("fichier", "fichier"), ("projet", ".github")] {
        let erreur = refus(&poser(&ici, &[dossier, "--verify", "cargo test"]), "lydite : 6006 lancer.entree_sortie");
        assert!(erreur.lines().nth(2).unwrap().contains(nomme), "la preuve nomme le chemin : {erreur}");
        assert!(erreur.contains("run it again with --keep"), "{erreur}");
    }
    assert_eq!(arbre(&ici), avant);
    let _ = fs::remove_dir_all(&ici);
}

#[cfg(unix)]
#[test]
fn un_lien_casse_est_deja_la_et_rien_ne_s_ecrit_a_travers_lui() {
    let ici = neuf("lien");
    fs::create_dir(ici.join("herbier")).unwrap();
    std::os::unix::fs::symlink(ici.join("ailleurs.md"), ici.join("herbier").join("AGENTS.md")).unwrap();
    let erreur = refus(&poser(&ici, &["herbier"]), DEJA_LA);
    assert!(erreur.contains("already in herbier: AGENTS.md\n"), "{erreur}");
    pose(&poser(&ici, &["herbier", "--keep"]));
    assert!(!ici.join("ailleurs.md").exists(), "la commande a écrit à travers le lien");
    assert!(ici.join("herbier").join("STATE.md").exists());
    let _ = fs::remove_dir_all(&ici);
}
