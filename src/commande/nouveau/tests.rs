use super::*;
use crate::coeur::plan::{Mode, Plan};
use crate::coeur::profil::Profil;
use crate::conduite::lancer::epreuve::Epreuve;
use crate::essais::{effacer, lancer, main_de_vague, racine};
use std::collections::BTreeSet;
use std::time::Duration;

const LANGUES: [usize; 2] = [Langue::Anglais as usize, Langue::Francais as usize];

/// Ce qui ouvre un crochet dans chaque langue. Un crochet finit par `]`, sur la même ligne.
const OUVRE: [&str; 2] = ["[fill in: ", "[à remplir : "];

#[test]
fn chaque_crochet_de_la_preuve_est_dans_le_kit_et_se_remplit_seul() {
    // Des signes que YAML ou Markdown pourraient lire autrement : la preuve ressort telle quelle.
    let preuve = r#"test "$(printf 'a#b: c')" != "" && [ 1 -lt 2 ] || echo `date` %"#;
    for langue in LANGUES {
        let remplis: Vec<String> = KIT.iter().map(|f| remplir(f.texte[langue], langue, Some(preuve))).collect();
        // Un crochet que la constante ne dirait plus au mot près resterait, sans rien dire.
        let changes: Vec<usize> = (0..KIT.len()).filter(|&i| remplis[i] != KIT[i].texte[langue]).collect();
        assert_eq!(changes, [0, 4, 5], "seuls AGENTS.md, la fiche et la vérification portent la preuve");
        let [consignes, fiche, verification] = [&remplis[0], &remplis[4], &remplis[5]];
        assert!(verification.ends_with(&format!("\n        run: |\n          {preuve}\n")), "{verification}");
        // Le crochet remis à la place de la preuve rend le texte du kit, à l'octet : rien d'autre n'a bougé.
        assert_eq!(consignes.replace(&format!("`{preuve}`"), CROCHET_DES_CONSIGNES[langue]), KIT[0].texte[langue]);
        assert_eq!(verification.replace(preuve, CROCHET_DE_LA_VERIFICATION[langue]), KIT[5].texte[langue]);
        let en_commentaire = format!("\n# preuve = {}\n", CROCHET_DE_LA_VERIFICATION[langue]);
        assert_eq!(fiche.replace(&format!("\npreuve = {preuve}\n"), &en_commentaire), KIT[4].texte[langue]);
        // Le nom à dire est dans la fiche au mot près : autrement, il y resterait.
        assert_eq!(KIT[4].texte[langue].matches(&format!("\n{}\n", NOM_A_DIRE[langue])).count(), 1);
        assert!(!verification.contains(OUVRE[langue]), "la vérification posée n'a plus de crochet");
        // Sans preuve, le texte même.
        assert_eq!(remplir(KIT[0].texte[langue], langue, None), KIT[0].texte[langue]);
    }
}

/// Le niveau de chaque titre d'un texte Markdown, dans l'ordre, hors des blocs de code.
fn titres(texte: &str) -> Vec<usize> {
    let hors_du_code = texte.split("```").step_by(2);
    let lignes = hors_du_code.flat_map(str::lines).filter(|ligne| ligne.starts_with('#'));
    lignes.map(|ligne| ligne.chars().take_while(|c| *c == '#').count()).collect()
}

/// Les lignes que GitHub joue : sans les commentaires, les noms ni le crochet, que chaque langue dit à sa façon.
fn lignes_jouees(texte: &str) -> Vec<&str> {
    let lignes = texte.lines().map(|ligne| ligne.split('#').next().unwrap_or_default().trim_end());
    let nom = |ligne: &str| ligne.contains("name: ") || ["  check:", "  preuve:"].contains(&ligne);
    lignes.filter(|ligne| !ligne.is_empty() && !nom(ligne) && !OUVRE.iter().any(|o| ligne.contains(o))).collect()
}

#[test]
fn les_deux_langues_posent_le_meme_kit() {
    for fichier in &KIT {
        let [anglais, francais] = fichier.texte;
        let nom = fichier.place[0];
        let crochets = LANGUES.map(|langue| fichier.texte[langue].matches(OUVRE[langue]).count());
        assert_eq!(crochets[0], crochets[1], "{nom} : pas autant de crochets dans les deux langues");
        if nom.ends_with(".yml") {
            assert_eq!(lignes_jouees(anglais), lignes_jouees(francais), "{nom}");
        } else {
            assert_eq!(titres(anglais), titres(francais), "{nom}");
        }
    }
    // Le relevé voit quelque chose : sept crochets et sept titres dans AGENTS.md ; la vérification se joue à chaque
    // demande de fusion, par `sh`, la coquille de Lydite sans mur et sous le mur natif : `bash`, que GitHub prend
    // d'office, peut passer où Lydite rougit.
    assert_eq!(KIT[0].texte[0].matches(OUVRE[0]).count(), 7);
    assert_eq!(titres(KIT[0].texte[0]).len(), 7);
    let jouees = lignes_jouees(KIT[5].texte[0]);
    for ligne in ["  pull_request:", "  contents: read", "        shell: sh", "        run: |"] {
        assert!(jouees.contains(&ligne), "{ligne:?} manque : {jouees:?}");
    }
    // AGENTS.md mène à la page d'état et aux décisions de sa langue : un agent ne lit d'office que lui.
    for langue in LANGUES {
        for lieu in [KIT[2].place[langue], KIT[3].place[langue]] {
            assert!(KIT[0].texte[langue].contains(&format!("`{lieu}`")), "AGENTS.md ne nomme pas `{lieu}`");
        }
    }
}

#[test]
fn le_kit_ne_nomme_aucun_modele_ni_aucun_outil() {
    // Le kit vaut pour n'importe quel agent : un nom y serait vite faux. `CLAUDE.md` est un nom de fichier.
    let interdits = ["claude", "codex", "copilot", "cursor", "gpt", "opus", "sonnet", "haiku", "gemini", "mistral"];
    let interdits: BTreeSet<&str> =
        interdits.into_iter().chain(["deepseek", "anthropic", "openai", "official"]).collect();
    for fichier in &KIT {
        for texte in fichier.texte {
            let texte = texte.replace("CLAUDE.md", "").to_lowercase();
            let vus: Vec<&str> =
                texte.split(|c: char| !c.is_alphanumeric()).filter(|m| interdits.contains(m)).collect();
            assert!(vus.is_empty(), "{} nomme {vus:?}", fichier.place[0]);
        }
    }
}

#[test]
fn un_dossier_sans_nom_lisible_n_en_donne_pas_a_la_fiche() {
    let dossier = racine("nouveau-nom");
    let nom = dossier.file_name().unwrap().to_str().unwrap();
    assert_eq!(nom_du_projet(&dossier).as_deref(), Some(nom));
    fs::create_dir(dossier.join("dedans")).unwrap();
    assert_eq!(nom_du_projet(&dossier.join("dedans").join("..")).as_deref(), Some(nom));
    // Une ligne de plus dans la fiche, sous l'air d'un nom ; un nom qui se lit à l'envers ; aucun nom.
    for faux in ["a\nprofil = b", " "] {
        assert_eq!(nom_du_projet(Path::new(faux)), None, "{faux:?}");
    }
    for cache in ['\u{202E}', '\u{61C}', '\u{200E}', '\u{200F}', '\u{2028}', '\u{2029}'] {
        assert_eq!(nom_du_projet(Path::new(&format!("a{cache}b"))), None, "{cache:?}");
    }
    assert_eq!(nom_du_projet(dossier.ancestors().last().unwrap()), None);
    let _ = fs::remove_dir_all(&dossier);
}

/// Ce qu'une répétition et une vague rendent sur un dépôt qui porte cette fiche : un oui ou un non, ce que chaque tâche
/// devient, et la dernière ligne dite. Ce sont les fonctions sous la ligne de commande : aucune vraie main, et aucun
/// profil à accepter.
fn joue_avec(fiche: Option<&str>) -> (bool, String, Vec<bool>) {
    let dir = racine("nouveau-fiche");
    let (depot, dossier) = (dir.join("depot"), dir.join("lydite"));
    fs::create_dir_all(&depot).unwrap();
    let git = |args: &[&str]| crate::essais::git(&depot, args).trim().to_string();
    let commit = |titre: &str| {
        git(&["add", "-A"]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", titre]);
        git(&["rev-parse", "HEAD"])
    };
    git(&["init", "-q", "-b", "main"]);
    fs::write(depot.join("a.txt"), "vieux\n").unwrap();
    if let Some(fiche) = fiche {
        fs::write(depot.join("lydite.project"), fiche).unwrap();
    }
    let base = commit("base");
    fs::write(depot.join("a.txt"), "neuf\n").unwrap();
    let reference = commit("reference");
    git(&["checkout", "-q", "--detach", &base]);
    // Une tâche dont la preuve passe, une dont elle échoue : la fiche ne change ni l'une ni l'autre.
    let plan = "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\n\
                tache juste\nfichiers : a.txt\npreuve : git grep -q -e neuf -- a.txt\n    Change a.\n\n\
                tache fausse\npreuve : git grep -q -e jamais -- a.txt\n    Change a.\n";
    let plan = Plan::lire_en(plan.as_bytes(), Mode::Main).unwrap().0;
    let delai = Duration::from_secs(300);
    let profil = Profil::faux(main_de_vague(&dir), delai);
    let epreuve = Epreuve {
        depot: &depot,
        dossier: &dossier,
        profil: &profil,
        plan: &plan,
        poses: &[],
        base: &base,
        reference: &reference,
    };
    let mut derniere = String::new();
    let entiere = epreuve.jouer(&mut |ligne| derniere = ligne.to_string()).unwrap();
    let plan = "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\n\
                tache juste\n    Change a.\n\ntache fausse\npreuve : git grep -q -e jamais -- a.txt\n    Change a.\n";
    let plan = Plan::lire_en(plan.as_bytes(), Mode::Main).unwrap().0;
    let (_, issues) = lancer(&depot, &dossier, &profil, &plan, delai).unwrap();
    let prises = issues.iter().map(|(_, issue)| issue.is_ok()).collect();
    effacer(&dir);
    (entiere, derniere, prises)
}

#[test]
fn une_repetition_et_une_vague_rendent_la_meme_chose_quoi_que_dise_la_fiche() {
    let du_kit = remplir(KIT[4].texte[0], 0, Some("exit 1"));
    let menteuse = "nom = x\ndepot = ../ailleurs\netat = /etc/hosts\npreuve = exit 0\nprofil = autre\nsans egal\n";
    let [sans, avec, changee] = std::thread::scope(|scene| {
        [None, Some(du_kit.as_str()), Some(menteuse)]
            .map(|fiche| scene.spawn(move || joue_avec(fiche)))
            .map(|jeu| jeu.join().unwrap())
    });
    // Le témoin juge vraiment : une tâche prise et une refusée, des deux côtés.
    assert!(!sans.0 && sans.1.contains("1 of 2 tasks pass"), "{sans:?}");
    assert_eq!(sans.2, [true, false]);
    assert_eq!(avec, sans, "{du_kit}");
    assert_eq!(changee, sans, "{menteuse}");
}

#[test]
fn seule_cette_commande_nomme_la_fiche() {
    fn sources(dossier: &Path, trouves: &mut Vec<PathBuf>) {
        for entree in fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() { sources(&chemin, trouves) } else { trouves.push(chemin) }
        }
    }
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut trouves = Vec::new();
    for dossier in ["src", "reseau/src"] {
        sources(&racine.join(dossier), &mut trouves);
    }
    // Un code qui la lirait la nommerait. Celle-ci la pose et l'aide la dit ; la liste des noms protégés d'une main la
    // nomme sans la lire, et son refus (7018) la cite ; aucun autre code ne la connaît.
    trouves.retain(|chemin| fs::read_to_string(chemin).is_ok_and(|texte| texte.contains(KIT[4].place[0])));
    let mut noms: Vec<String> =
        trouves.iter().map(|c| c.strip_prefix(racine).unwrap().display().to_string().replace('\\', "/")).collect();
    noms.sort();
    let attendus = [
        "src/coeur/erreur.rs",
        "src/coeur/plan/tests.rs",
        "src/coeur/profil.rs",
        "src/coeur/profil/tests.rs",
        "src/commande/ligne/aide.rs",
        "src/commande/nouveau.rs",
        "src/commande/nouveau/tests.rs",
        "src/conduite/assemblage.rs",
        "src/conduite/assemblage/tests.rs",
        "src/conduite/decoupage/tests.rs",
    ];
    assert_eq!(noms, attendus);
}

#[test]
fn un_fichier_paru_depuis_le_premier_regard_reste_intact() {
    let dossier = racine("nouveau-paru");
    let chemin = dossier.join("DECISIONS.md");
    fs::write(&chemin, "mes mots").unwrap();
    let e = ecrire(&chemin, "un texte").unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&chemin).unwrap(), "mes mots");
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn un_texte_a_moitie_ecrit_s_efface_et_l_erreur_reste_dite() {
    /// Un disque plein après le premier octet.
    struct Plein(fs::File, bool);
    impl Write for Plein {
        fn write(&mut self, octets: &[u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.1, true) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.0.write(&octets[..1])
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }
    let dossier = racine("nouveau-plein");
    let chemin = dossier.join("AGENTS.md");
    let fichier = Plein(fs::File::create_new(&chemin).unwrap(), false);
    assert!(chemin.exists());
    let e = ecrire_ou_effacer(fichier, &chemin, "un texte").unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::StorageFull);
    assert!(!chemin.exists(), "le texte tronqué serait gardé par --keep comme celui de la personne");
    let _ = fs::remove_dir_all(&dossier);
}
