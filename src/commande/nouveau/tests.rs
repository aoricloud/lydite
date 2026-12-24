use super::*;
use crate::essais::racine;
use std::collections::BTreeSet;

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
        assert_eq!(changes, [0, 4], "seuls AGENTS.md et la vérification portent la preuve");
        let [consignes, verification] = [&remplis[0], &remplis[4]];
        assert!(verification.ends_with(&format!("\n        run: |\n          {preuve}\n")), "{verification}");
        // Le crochet remis à la place de la preuve rend le texte du kit, à l'octet : rien d'autre n'a bougé.
        assert_eq!(consignes.replace(&format!("`{preuve}`"), CROCHET_DES_CONSIGNES[langue]), KIT[0].texte[langue]);
        assert_eq!(verification.replace(preuve, CROCHET_DE_LA_VERIFICATION[langue]), KIT[4].texte[langue]);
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
    // Le relevé voit quelque chose : quatre crochets et six titres dans AGENTS.md ; la vérification se joue à chaque
    // demande de fusion, par `sh`, la coquille de Lydite sans mur et sous le mur natif : `bash`, que GitHub prend
    // d'office, peut passer où Lydite rougit.
    assert_eq!(KIT[0].texte[0].matches(OUVRE[0]).count(), 4);
    assert_eq!(titres(KIT[0].texte[0]).len(), 6);
    let jouees = lignes_jouees(KIT[4].texte[0]);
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
